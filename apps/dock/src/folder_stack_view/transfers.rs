//! Downloads feedback, independent of thumbnail refreshes. Watch names, not
//! writes: a multi-GB transfer should cost about as much as a small one.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, File},
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM},
    Storage::FileSystem::{
        FILE_ACTION, FILE_ACTION_ADDED, FILE_ACTION_REMOVED, FILE_ACTION_RENAMED_NEW_NAME,
        FILE_ACTION_RENAMED_OLD_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
        FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME, ReadDirectoryChangesW,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
    },
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub(crate) const CHANGED: u32 = WM_APP + 143;
const STALE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Chromium,
    Gecko,
    Other,
    Mixed,
}

fn family(name: &OsStr) -> Option<Family> {
    let ext = Path::new(name).extension()?.to_str()?;
    match ext.to_ascii_lowercase().as_str() {
        "crdownload" | "opdownload" => Some(Family::Chromium),
        "part" => Some(Family::Gecko),
        "download" | "partial" | "aria2" => Some(Family::Other),
        _ => None,
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Activity {
    pub active: Option<Family>,
    pub finished: bool,
}

#[derive(Default)]
struct Transfers {
    active: HashMap<OsString, (Family, Instant, u64)>,
    renamed: Option<OsString>,
}

impl Transfers {
    fn current(&self) -> Option<Family> {
        self.active
            .values()
            .map(|v| v.0)
            .reduce(|a, b| if a == b { a } else { Family::Mixed })
    }

    fn seed(&mut self, dir: &Path) {
        // Old, abandoned .part files must not start an endless animation at login.
        self.active.clear();
        self.renamed = None;
        let Ok(files) = fs::read_dir(dir) else { return };
        for file in files.flatten() {
            let name = file.file_name();
            if let Some(kind) = family(&name)
                && let Ok(meta) = file.metadata()
                && meta.is_file()
                && meta
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age < Duration::from_secs(30))
            {
                self.active.insert(name, (kind, Instant::now(), meta.len()));
            }
        }
    }

    fn prune(&mut self, dir: &Path) {
        self.active.retain(|name, (_, seen, size)| {
            if seen.elapsed() < STALE {
                return true;
            }
            // Only metadata of currently active partials, never file contents.
            let Ok(meta) = fs::symlink_metadata(dir.join(name)) else {
                return false;
            };
            if meta.len() == *size
                && meta
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_none_or(|age| age >= STALE)
            {
                return false;
            }
            *size = meta.len();
            *seen = Instant::now();
            true
        });
    }

    fn change(&mut self, action: FILE_ACTION, name: OsString) -> bool {
        let old = self.renamed.take();
        match action {
            FILE_ACTION_RENAMED_OLD_NAME => self.renamed = Some(name),
            FILE_ACTION_REMOVED => {
                self.active.remove(&name);
            }
            FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME => {
                let before = old.filter(|_| action == FILE_ACTION_RENAMED_NEW_NAME);
                if let Some(old) = &before {
                    self.active.remove(old);
                }
                if let Some(kind) = family(&name) {
                    self.active.insert(name, (kind, Instant::now(), 0));
                } else if let Some(old) = before
                    && family(&old).is_some()
                {
                    // Only a rename from a download marker to a real final name.
                    // A delete on cancel, a normal copy and an intermediate .tmp
                    // must never make the icon jump.
                    return !Path::new(&name)
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("tmp"));
                }
            }
            _ => {}
        }
        false
    }

    // FILE_NOTIFY_INFORMATION has a 12-byte header followed by a variable-length
    // UTF-16 name. Pairs can span reads; never infer completion on overflow.
    fn read(&mut self, mut bytes: &[u8]) -> Option<bool> {
        let mut finished = false;
        loop {
            let word = |i| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
            let next = word(0)? as usize;
            let action = FILE_ACTION(word(4)?);
            let len = word(8)? as usize;
            if len == 0 || !len.is_multiple_of(2) || (next != 0 && next < 12 + len) {
                return None;
            }
            let wide: Vec<_> = bytes
                .get(12..12 + len)?
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            finished |= self.change(action, OsString::from_wide(&wide));
            if next == 0 {
                return Some(finished);
            }
            bytes = bytes.get(next..)?;
        }
    }
}

fn handle(owner: &impl AsRawHandle) -> HANDLE {
    HANDLE(owner.as_raw_handle())
}

fn event() -> windows::core::Result<OwnedHandle> {
    // SAFETY: This unnamed manual-reset event is new and owned exactly once.
    unsafe {
        Ok(OwnedHandle::from_raw_handle(
            CreateEventW(None, true, false, None)?.0,
        ))
    }
}

#[derive(Default)]
struct Inbox {
    pending: Mutex<Option<Activity>>,
}

pub(crate) struct Watch {
    stop: Arc<OwnedHandle>,
    inbox: Arc<Inbox>,
}

impl Watch {
    pub fn start(path: &str, hwnd: HWND) -> Option<Self> {
        let stop = Arc::new(event().ok()?);
        let inbox = Arc::new(Inbox::default());
        let owner = Self {
            stop: stop.clone(),
            inbox: inbox.clone(),
        };
        let dir = PathBuf::from(path);
        let window = hwnd.0 as isize;
        std::thread::Builder::new()
            .name("downloads-events".into())
            .spawn(move || {
                let mut last = None;
                let mut publish = |next: Activity| {
                    if next.active == last && !next.finished {
                        return;
                    }
                    last = next.active;
                    let mut pending = inbox.pending.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(activity) = pending.as_mut() {
                        activity.active = next.active;
                        activity.finished |= next.finished;
                        return;
                    }
                    *pending = Some(next);
                    // SAFETY: No borrowed pointers cross the thread boundary.
                    unsafe {
                        if PostMessageW(Some(HWND(window as *mut _)), CHANGED, WPARAM(0), LPARAM(0))
                            .is_err()
                        {
                            *pending = None;
                        }
                    }
                };
                if observe(&dir, &stop, &mut publish).is_err() {
                    // Shell thumbnail notifications remain independently available.
                    publish(Activity::default());
                }
            })
            .ok()?;
        Some(owner)
    }

    pub fn take(&self) -> Option<Activity> {
        self.inbox
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: The worker keeps its own reference until cancellation drains.
        unsafe {
            let _ = SetEvent(handle(self.stop.as_ref()));
        }
    }
}

// Also drain on unwinding: Windows must never retain a stack buffer.
struct Pending {
    watch: HANDLE,
    io: *const OVERLAPPED,
    done: bool,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.done {
            let mut count = 0;
            // SAFETY: Local guard is dropped before the event, buffer and OVERLAPPED.
            unsafe {
                let _ = CancelIoEx(self.watch, Some(self.io));
                let _ = GetOverlappedResult(self.watch, self.io, &mut count, true);
            }
        }
    }
}

fn observe(
    dir: &Path,
    stop: &OwnedHandle,
    mut publish: impl FnMut(Activity),
) -> anyhow::Result<()> {
    let folder = File::options()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED).0)
        .open(dir)?;
    let ready = event()?;
    let mut buffer = [0u32; 4096];
    let mut transfers = Transfers::default();
    let mut seed = true;
    let watch = handle(&folder);
    loop {
        let mut io = OVERLAPPED {
            hEvent: handle(&ready),
            ..Default::default()
        };
        let mut count = 0;
        // SAFETY: One pending operation, with DWORD-aligned storage. No early
        // exit or reuse before GetOverlappedResult has drained the operation.
        unsafe {
            ReadDirectoryChangesW(
                watch,
                buffer.as_mut_ptr().cast(),
                std::mem::size_of_val(&buffer) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME,
                None,
                Some(&mut io),
                None,
            )?;
            let mut pending = Pending {
                watch,
                io: &raw const io,
                done: false,
            };
            if seed {
                transfers.seed(dir);
                seed = false;
                publish(Activity {
                    active: transfers.current(),
                    finished: false,
                });
            }
            loop {
                let timeout = if transfers.active.is_empty() {
                    INFINITE
                } else {
                    30_000
                };
                let result =
                    WaitForMultipleObjects(&[handle(stop), handle(&ready)], false, timeout);
                if result == WAIT_TIMEOUT {
                    transfers.prune(dir);
                    publish(Activity {
                        active: transfers.current(),
                        finished: false,
                    });
                    continue;
                }
                if result.0 != WAIT_OBJECT_0.0 + 1 {
                    return Ok(());
                }
                break;
            }
            GetOverlappedResult(watch, pending.io, &mut count, true)?;
            pending.done = true;
        }
        // SAFETY: Read-only view of completed, initialized words, bounded to the buffer.
        let bytes = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), std::mem::size_of_val(&buffer))
        };
        let finished = transfers.read(&bytes[..count as usize]).unwrap_or_else(|| {
            transfers.seed(dir);
            false
        });
        publish(Activity {
            active: transfers.current(),
            finished,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_transfers_keep_the_ring_on_and_cancelling_is_silent() {
        let mut t = Transfers::default();
        assert!(!t.change(FILE_ACTION_ADDED, "one.CRDOWNLOAD".into()));
        assert_eq!(t.current(), Some(Family::Chromium));
        assert!(!t.change(FILE_ACTION_ADDED, "two.part".into()));
        assert_eq!(t.current(), Some(Family::Mixed));
        assert!(!t.change(FILE_ACTION_RENAMED_OLD_NAME, "one.CRDOWNLOAD".into()));
        assert!(t.change(FILE_ACTION_RENAMED_NEW_NAME, "报告.pdf".into()));
        assert_eq!(t.current(), Some(Family::Gecko));
        assert!(!t.change(FILE_ACTION_REMOVED, "two.part".into()));
        assert_eq!(t.current(), None);
        for (from, to) in [
            ("note.tmp", "note.txt"),
            ("old.png", "new.png"),
            ("one.part", "again.part"),
            ("two.part", "save.tmp"),
        ] {
            assert!(!t.change(FILE_ACTION_RENAMED_OLD_NAME, from.into()));
            assert!(!t.change(FILE_ACTION_RENAMED_NEW_NAME, to.into()));
        }
        assert_eq!(t.current(), Some(Family::Gecko));
        assert!(t.read(&[0; 16]).is_none());
    }

    #[test]
    fn native_directory_events_keep_fast_renames_and_do_not_count_copies() -> anyhow::Result<()> {
        use std::sync::mpsc;
        let root = std::env::temp_dir().join(format!("muelle-watch-{}", std::process::id()));
        fs::create_dir(&root)?;
        let stop = Arc::new(event()?);
        let (tx, rx) = mpsc::channel();
        let worker = {
            let stop = stop.clone();
            let root = root.clone();
            std::thread::spawn(move || {
                observe(&root, &stop, |value| {
                    let _ = tx.send(value);
                })
            })
        };
        let next = || rx.recv_timeout(Duration::from_secs(3));
        let check = (|| -> anyhow::Result<()> {
            assert_eq!(next()?, Activity::default());
            let partial = root.join("样片.mp4.crdownload");
            let released = root.join("样片.mp4");
            File::create_new(&partial)?;
            assert_eq!(
                next()?,
                Activity {
                    active: Some(Family::Chromium),
                    finished: false
                }
            );
            fs::rename(&partial, &released)?;
            let mut event = next()?;
            if !event.finished && event.active.is_some() {
                event = next()?;
            }
            assert_eq!(
                event,
                Activity {
                    active: None,
                    finished: true
                }
            );
            fs::rename(&released, &partial)?;
            let mut event = next()?;
            if event.active.is_none() {
                event = next()?;
            }
            assert_eq!(
                event,
                Activity {
                    active: Some(Family::Chromium),
                    finished: false
                }
            );
            fs::remove_file(&partial)?;
            assert_eq!(next()?, Activity::default());
            File::create_new(&released)?;
            assert_eq!(next()?, Activity::default());
            fs::remove_file(&released)?;
            Ok(())
        })();
        unsafe {
            SetEvent(handle(stop.as_ref()))?;
        }
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("directory watcher panicked"))??;
        fs::remove_dir(&root)?;
        check
    }
}
