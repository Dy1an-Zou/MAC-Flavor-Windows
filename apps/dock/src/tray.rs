//! Native icons and a per-Muelle visibility override. No taskbar reveal.
//! All UIA, icon decoding and configuration writes happen on the worker.
#[path = "tray/binding.rs"]
mod binding;
#[cfg(test)]
#[path = "tray/fixture.rs"]
mod fixture;
#[path = "tray/native.rs"]
mod native;
#[path = "tray/registry.rs"]
mod registry;
pub fn registry_path() -> windows::core::PCWSTR {
    registry::PATH
}

use muelle_shell::icons::IconImage;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, PostMessageW},
};

#[derive(Clone)]
pub struct Icon {
    pub id: u64,
    pub name: String,
    pub image: Arc<IconImage>,
    pub plate: [bool; 2],
    pub actionable: bool,
    pub on_bar: bool,
    png: Arc<[u8]>,
}
#[derive(Clone, Default)]
pub struct Snapshot(Arc<Vec<Icon>>, Arc<Vec<Icon>>);
impl Snapshot {
    pub fn icons(&self) -> &[Icon] {
        &self.0
    }
    pub fn all(&self) -> &[Icon] {
        &self.1
    }
    #[cfg(all(test, feature = "tray-lab"))]
    pub(crate) fn native_artwork(&self) -> usize {
        self.all()
            .iter()
            .filter(|v| decode(&v.png).is_some())
            .count()
    }
    fn new(all: Vec<Icon>) -> Self {
        Self(
            Arc::new(all.iter().filter(|v| v.on_bar).cloned().collect()),
            Arc::new(all),
        )
    }
    #[cfg(test)]
    pub(crate) fn sample(data: Vec<(u64, String, Arc<IconImage>, bool, bool)>) -> Self {
        Self::new(
            data.into_iter()
                .map(|(id, name, image, on_bar, actionable)| Icon {
                    id,
                    name,
                    plate: [contrast_plate(&image, false), contrast_plate(&image, true)],
                    image,
                    on_bar,
                    actionable,
                    png: Arc::from([]),
                })
                .collect(),
        )
    }
}
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.1, &other.1) || (self.1.is_empty() && other.1.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Activate,
    Context,
    DefaultAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// The anchor is a stable icon ID, never an index into a stale provider list.
    Place {
        id: u64,
        from_bar: bool,
        to_bar: bool,
        at: Slot,
    },
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Before(u64),
    After(u64),
    Empty,
}

impl Arrange {
    fn change(self, layout: &mut muelle_config::TrayLayout, active: &[Icon]) {
        let Self::Place {
            id,
            from_bar,
            to_bar,
            at,
        } = self
        else {
            *layout = Default::default();
            return;
        };
        let Some(src) = active
            .iter()
            .position(|v| v.id == id && v.actionable && v.on_bar == from_bar)
        else {
            return;
        };
        let mut order: Vec<_> = active.iter().map(|v| v.id.to_string()).collect();
        let key = order.remove(src);
        // Validate both ends against the same worker snapshot. A program can
        // disappear, or move groups, between mouse-down and the config write.
        let dest = match at {
            Slot::Before(anchor) | Slot::After(anchor) => {
                let Some(index) = active
                    .iter()
                    .position(|v| v.id == anchor && v.on_bar == to_bar && v.id != id)
                else {
                    return;
                };
                index - usize::from(src < index) + usize::from(matches!(at, Slot::After(_)))
            }
            Slot::Empty if !active.iter().any(|v| v.on_bar == to_bar) => order.len(),
            Slot::Empty => return,
        };
        if from_bar == to_bar {
            let crossed = if dest > src {
                &active[src + 1..=dest]
            } else {
                &active[dest..src]
            };
            if !crossed.iter().any(|other| other.on_bar == to_bar) {
                return;
            }
        }
        if from_bar != to_bar {
            layout.hidden.retain(|n| n != &key);
            layout.pinned.retain(|n| n != &key);
            if to_bar {
                layout.pinned.insert(0, key.clone());
            } else {
                layout.hidden.insert(0, key.clone());
            }
        }
        order.insert(dest, key);
        // Leave closed programs beside their next known neighbor. Appending
        // every absent icon would undo the order when an app starts later.
        let mut anchor = order.len();
        for previous in layout.order.iter().rev() {
            if let Some(index) = order.iter().position(|n| n == previous) {
                anchor = index;
            } else {
                order.insert(anchor, previous.clone());
            }
        }
        layout.order = order;
        layout.normalize();
    }
}
/// Only a plate behind a very low-contrast monochrome icon. Do not recolor
/// a product mark or its partially transparent edges.
fn contrast_plate(image: &IconImage, light: bool) -> bool {
    let mut total = 0;
    let mut lost = 0;
    for pixel in image.bgra.chunks_exact(4).filter(|p| p[3] >= 100) {
        let bright =
            (u32::from(pixel[2]) * 54 + u32::from(pixel[1]) * 183 + u32::from(pixel[0]) * 19)
                / u32::from(pixel[3]);
        total += 1;
        if if light { bright > 194 } else { bright < 83 } {
            lost += 1;
        }
    }
    total > 0 && lost * 5 > total * 4
}
enum Command {
    Refresh,
    SyncOverflow,
    Arrange(Arrange),
    Preferences(muelle_config::TrayLayout),
    Invoke(u64, Gesture, String),
}
#[derive(Clone)]
struct Signal {
    sender: SyncSender<Command>,
    pending: Arc<AtomicBool>,
    hidden: Arc<AtomicBool>,
}
impl Signal {
    // This gates background scans only. Already accepted clicks and edits
    // still go to the worker, even when a game takes the screen in between.
    fn set_visible(&self, visible: bool) {
        if self.hidden.swap(!visible, Ordering::AcqRel) && visible {
            self.refresh();
        }
    }

    fn refresh(&self) {
        if !self.hidden.load(Ordering::Acquire)
            && !self.pending.swap(true, Ordering::AcqRel)
            && self.sender.try_send(Command::Refresh).is_err()
        {
            self.pending.store(false, Ordering::Release);
        }
    }
}
pub struct Watch {
    signal: Signal,
    failed: Arc<AtomicBool>,
    snapshot: Arc<Mutex<Snapshot>>,
    target: Arc<AtomicIsize>,
    stopped: Arc<AtomicBool>,
    last: std::cell::Cell<Option<(u64, Instant)>>,
}
impl Watch {
    pub fn new(hwnd: isize, message: u32) -> Option<Self> {
        let (sender, receiver) = mpsc::sync_channel(16);
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let target = Arc::new(AtomicIsize::new(hwnd));
        let stopped = Arc::new(AtomicBool::new(false));
        let output = snapshot.clone();
        let window = target.clone();
        let stop = stopped.clone();
        let signal = Signal {
            sender,
            pending: Arc::new(AtomicBool::new(false)),
            hidden: Arc::new(AtomicBool::new(false)),
        };
        let events = signal.clone();
        let requeue = signal.clone();
        let failed = Arc::new(AtomicBool::new(false));
        let failure = failed.clone();
        std::thread::Builder::new()
            .name("tray-icons".into())
            .spawn(move || {
                // SAFETY: The worker owns the MTA and all UIA interfaces, destroyed
                // before CoUninitialize; no UI thread waits for a provider.
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.is_err() {
                    return;
                }
                if let Ok(mut client) = native::Client::new(events) {
                    let mut layout = muelle_config::load(&muelle_config::default_path())
                        .ok()
                        .flatten()
                        .map(|v| v.menu_bar_tray)
                        .unwrap_or_default();
                    let mut live_buttons: HashMap<u64, native::Button> = HashMap::new();
                    let mut last_scan = Instant::now() - Duration::from_secs(1);
                    let mut retry = None;
                    while !stop.load(Ordering::Acquire) {
                        let mut command = match retry {
                            Some(delay) => match receiver.recv_timeout(delay) {
                                Ok(command) => command,
                                Err(RecvTimeoutError::Timeout) => Command::Refresh,
                                Err(RecvTimeoutError::Disconnected) => break,
                            },
                            None => match receiver.recv() {
                                Ok(command) => command,
                                Err(_) => break,
                            },
                        };
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        // Coalesce provider bursts without delaying user actions.
                        let mut deferred_refresh = false;
                        if matches!(command, Command::Refresh) {
                            let wait =
                                Duration::from_millis(250).saturating_sub(last_scan.elapsed());
                            let until = Instant::now() + wait;
                            while Instant::now() < until {
                                match receiver
                                    .recv_timeout(until.saturating_duration_since(Instant::now()))
                                {
                                    Ok(
                                        next @ (Command::Invoke(..)
                                        | Command::SyncOverflow
                                        | Command::Arrange(_)
                                        | Command::Preferences(_)),
                                    ) => {
                                        command = next;
                                        deferred_refresh = true;
                                        break;
                                    }
                                    Ok(Command::Refresh) => {}
                                    Err(_) => break,
                                }
                            }
                            // Pair with the producer's swap. A reveal racing
                            // a queued refresh must get this scan or a new one.
                            requeue.pending.swap(false, Ordering::AcqRel);
                        }
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        // Fast path: invoke the live bound button immediately without
                        // paying for a full registry + EnumWindows + UIA rescan while
                        // the user's click foreground right is still active (#239).
                        if let Command::Invoke(id, context, ref expected) = command
                            && let Some(button) = live_buttons.get(&id)
                        {
                            if button.name == *expected
                                && native::Client::invoke(button, context).is_ok()
                            {
                                if deferred_refresh {
                                    requeue.refresh();
                                }
                                continue;
                            }
                            live_buttons.remove(&id);
                        }
                        let skipped = matches!(command, Command::Invoke(..))
                            || (matches!(command, Command::SyncOverflow)
                                && client.sync_overflow().is_err());
                        if skipped {
                            // The invocation could already have reached a slow provider.
                            // Refresh but never repeat an action after an ambiguous result.
                            failure.store(true, Ordering::Release);
                        }
                        let old = output.lock().map(|s| s.clone()).unwrap_or_default();
                        match &command {
                            Command::Arrange(op) => {
                                let result = muelle_config::update(
                                    &muelle_config::default_path(),
                                    |current| {
                                        let mut current = current.unwrap_or_default();
                                        op.change(&mut current.menu_bar_tray, old.all());
                                        Ok(current)
                                    },
                                );
                                if let Ok(config) = result {
                                    layout = config.menu_bar_tray;
                                } else {
                                    crate::shell_work::notify_not_started();
                                }
                            }
                            Command::Preferences(next) => {
                                if layout == *next && !deferred_refresh {
                                    continue;
                                }
                                layout = next.clone();
                            }
                            _ => {}
                        }
                        if matches!(command, Command::Refresh | Command::Preferences(_))
                            && requeue.hidden.load(Ordering::Acquire)
                        {
                            // Explorer may have disappeared while the bar was
                            // hidden. Reconnect once on reveal, not on a timer.
                            retry = None;
                            continue;
                        }
                        let records = registry::records();
                        let owners = registry::owners(&records);
                        let buttons = client.buttons().unwrap_or_default();
                        // Retry only a failed attachment (startup/Explorer restart).
                        // An attached, idle tray blocks on events without polling.
                        retry = if !records.is_empty() && !client.connected() {
                            Some(retry.map_or(Duration::from_secs(1), |d: Duration| {
                                (d * 2).min(Duration::from_secs(30))
                            }))
                        } else {
                            None
                        };
                        let locations: HashMap<_, _> = records
                            .iter()
                            .filter_map(|r| registry::location(r, &owners).map(|rect| (r.id, rect)))
                            .collect();
                        let (icons, next_buttons) =
                            collect_icons(buttons, &records, &locations, &layout, &old);
                        live_buttons = next_buttons;
                        let changed = icons.len() != old.all().len()
                            || icons.iter().zip(old.all()).any(|(a, b)| {
                                a.id != b.id
                                    || a.on_bar != b.on_bar
                                    || a.actionable != b.actionable
                                    || a.name != b.name
                                    || !Arc::ptr_eq(&a.image, &b.image)
                            });
                        if changed || skipped {
                            if let Ok(mut state) = output.lock() {
                                *state = Snapshot::new(icons);
                            }
                            let hwnd = window.load(Ordering::Acquire);
                            if hwnd != 0 {
                                // SAFETY: Target is cleared before Watch drops. Posting
                                // only; never wait on the UI thread from a provider.
                                unsafe {
                                    let _ = PostMessageW(
                                        Some(HWND(hwnd as _)),
                                        message,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        }
                        last_scan = Instant::now();
                        // Refresh signals are interchangeable; leave action commands
                        // ordered rather than draining and losing a click.
                    }
                }
                unsafe {
                    CoUninitialize();
                }
            })
            .ok()?;
        let watch = Self {
            signal,
            failed,
            snapshot,
            target,
            stopped,
            last: std::cell::Cell::new(None),
        };
        watch.refresh();
        Some(watch)
    }
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn set_visible(&self, visible: bool) {
        self.signal.set_visible(visible);
    }
    pub fn refresh(&self) {
        self.signal.refresh();
    }
    pub fn sync_overflow(&self) -> bool {
        self.signal.sender.try_send(Command::SyncOverflow).is_ok()
    }
    pub fn take_failed(&self) -> bool {
        self.failed.swap(false, Ordering::AcqRel)
    }
    pub fn preferences(&self, layout: &muelle_config::TrayLayout) {
        let _ = self
            .signal
            .sender
            .try_send(Command::Preferences(layout.clone()));
    }
    pub fn arrange(&self, op: Arrange) -> bool {
        self.signal.sender.try_send(Command::Arrange(op)).is_ok()
    }
    pub fn invoke(&self, id: u64, context: bool) -> bool {
        let Some(name) = self
            .snapshot()
            .all()
            .iter()
            .find(|v| v.id == id && v.actionable)
            .map(|v| v.name.clone())
        else {
            self.refresh();
            return false;
        };
        let now = Instant::now();
        let previous = self.last.replace((!context).then_some((id, now)));
        let deadline = Duration::from_millis(unsafe {
            windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime()
        } as u64);
        let gesture = if context {
            Gesture::Context
        } else if previous
            .is_some_and(|(key, when)| id == key && now.duration_since(when) <= deadline)
        {
            self.last.set(None);
            Gesture::DefaultAction
        } else {
            Gesture::Activate
        };
        // Grant foreground permission synchronously while the click event is
        // still the system's last input, before dispatching to the UIA worker
        // thread (#206, #239).
        // SAFETY: Process-wide foreground handoff with no pointer arguments.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        self.signal
            .sender
            .try_send(Command::Invoke(id, gesture, name))
            .is_ok()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.target.store(0, Ordering::Release);
        self.stopped.store(true, Ordering::Release);
        let _ = self.signal.sender.try_send(Command::Refresh);
        // No join on UI: bounded UIA transactions and COM teardown stay on worker.
    }
}

fn collect_icons(
    buttons: Vec<native::Button>,
    records: &[registry::Record],
    locations: &HashMap<u64, windows::Win32::Foundation::RECT>,
    layout: &muelle_config::TrayLayout,
    old: &Snapshot,
) -> (Vec<Icon>, HashMap<u64, native::Button>) {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use windows::Win32::UI::WindowsAndMessaging::{IDI_APPLICATION, LoadIconW};
    let info = buttons
        .iter()
        .map(|b| binding::ButtonInfo {
            name: &b.name,
            rect: b.rect,
            overflow: b.overflow,
        })
        .collect::<Vec<_>>();
    let artwork = binding::pair(&info, records, locations);
    let mut live = HashMap::new();
    let mut icons = Vec::new();
    let mut generic = None;
    for (button, index) in buttons.into_iter().zip(artwork) {
        // After NIM_DELETE the closed XAML fragment can outlive the icon.
        // Never expose a cached offscreen control with no live Shell identity.
        if button.name.is_empty() || (button.overflow && index.is_none()) {
            continue;
        }
        let record = index.map(|j| &records[j]);
        let id = match record {
            Some(r) => r.id,
            // A provider may appear before its PNG or Shell key. Retain a live,
            // named action without borrowing another program's identity.
            None => {
                let mut hasher = DefaultHasher::new();
                ("tray-provider", &button.name, button.overflow).hash(&mut hasher);
                let mut key = hasher.finish();
                while records.iter().any(|r| r.id == key) || live.contains_key(&key) {
                    key = key.wrapping_add(1);
                }
                key
            }
        };
        let png = record
            .and_then(|r| registry::snapshot(r.id))
            .unwrap_or_default();
        let previous = old
            .all()
            .iter()
            .find(|i| i.id == id && i.png.as_ref() == png);
        let image = previous
            .map(|i| i.image.clone())
            .or_else(|| decode(&png).map(Arc::new))
            .or_else(|| {
                if generic.is_none() {
                    // SAFETY: IDI_APPLICATION is shared and owned by the system.
                    generic = unsafe { LoadIconW(None, IDI_APPLICATION) }
                        .ok()
                        .and_then(muelle_shell::icons::icon_image)
                        .map(Arc::new);
                }
                generic.clone()
            });
        let Some(image) = image else { continue };
        let key = id.to_string();
        let on_bar = (!button.overflow
            && record.is_some_and(|r| r.promoted != Some(false))
            && !layout.hidden.contains(&key))
            || layout.pinned.contains(&key);
        let icon = Icon {
            id,
            on_bar,
            name: button.name.clone(),
            actionable: true,
            plate: previous.map_or_else(
                || [contrast_plate(&image, false), contrast_plate(&image, true)],
                |icon| icon.plate,
            ),
            image,
            png: previous.map_or_else(|| Arc::from(png), |i| i.png.clone()),
        };
        icons.push(icon);
        live.insert(id, button);
    }
    // Stable sort keeps the provider order for icons the user has not moved.
    icons.sort_by_key(|icon| {
        let key = icon.id.to_string();
        layout
            .order
            .iter()
            .position(|v| v == &key)
            .unwrap_or(usize::MAX)
    });
    (icons, live)
}

fn decode(bytes: &[u8]) -> Option<IconImage> {
    if bytes.is_empty() {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: 1024 * 1024 });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    if reader.info().width > 256 || reader.info().height > 256 {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    let channels = match frame.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    let mut bgra = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
    for pixel in pixels[..frame.buffer_size()].chunks_exact(channels) {
        let alpha = match channels {
            4 => pixel[3],
            2 => pixel[1],
            _ => 255,
        };
        let rgb = if channels <= 2 {
            [pixel[0]; 3]
        } else {
            [pixel[2], pixel[1], pixel[0]]
        };
        for c in rgb {
            bgra.push((u16::from(c) * u16::from(alpha) / 255) as u8);
        }
        bgra.push(alpha);
    }
    Some(IconImage {
        width: frame.width,
        height: frame.height,
        bgra,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_tray_coalesces_notifications_without_losing_user_actions() {
        let (sender, rx) = mpsc::sync_channel(4);
        let signal = Signal {
            sender,
            pending: Default::default(),
            hidden: Default::default(),
        };
        let provider = signal.clone();
        signal.set_visible(false);
        for _ in 0..1000 {
            provider.refresh();
        }
        assert!(rx.try_recv().is_err());
        assert!(signal.sender.try_send(Command::SyncOverflow).is_ok());
        signal.set_visible(true);
        assert!(matches!(rx.try_recv(), Ok(Command::SyncOverflow)));
        // No provider event is guaranteed on return from fullscreen.
        // The reveal itself must request exactly one fresh scan.
        assert!(matches!(rx.try_recv(), Ok(Command::Refresh)));
        signal.set_visible(true);
        provider.refresh();
        assert!(rx.try_recv().is_err());
        // An outstanding scan survives a rapid hide/show pair without duplication.
        signal.set_visible(false);
        signal.set_visible(true);
        assert!(rx.try_recv().is_err());
        signal.pending.swap(false, Ordering::AcqRel);
        provider.refresh();
        assert!(matches!(rx.try_recv(), Ok(Command::Refresh)));
    }

    #[test]
    fn tray_preferences_keep_large_ids_and_never_promote_an_ambiguous_button() {
        let big = u64::MAX - 1;
        let mark = Arc::new(IconImage {
            width: 1,
            height: 1,
            bgra: vec![0, 0, 0, 255],
        });
        let data = Snapshot::sample(vec![
            (big, "App".into(), mark.clone(), true, true),
            (123, "Shared".into(), mark, false, false),
        ]);
        assert_eq!(data.icons()[0].plate, [true, false]);
        let mut prefs = muelle_config::TrayLayout::default();
        Arrange::Place {
            id: 123,
            from_bar: false,
            to_bar: true,
            at: Slot::After(big),
        }
        .change(&mut prefs, data.all());
        assert_eq!(prefs, muelle_config::TrayLayout::default());
        Arrange::Place {
            id: big,
            from_bar: true,
            to_bar: false,
            at: Slot::After(123),
        }
        .change(&mut prefs, data.all());
        assert_eq!(prefs.hidden, [big.to_string()]);
        assert_eq!(prefs.order, ["123".into(), big.to_string()]);
        let mut unpinned = data.all().to_vec();
        unpinned[0].on_bar = false;
        Arrange::Place {
            id: big,
            from_bar: false,
            to_bar: true,
            at: Slot::Empty,
        }
        .change(&mut prefs, &unpinned);
        assert!(prefs.hidden.is_empty());
        assert_eq!(prefs.pinned, [big.to_string()]);
    }
    #[test]
    fn drop_is_atomic_across_groups_and_retains_closed_apps_when_serialized()
    -> serde_json::Result<()> {
        let art = Arc::new(IconImage {
            width: 1,
            height: 1,
            bgra: vec![18, 33, 90, 255],
        });
        let ids = [1, 5, u64::MAX, 3, 8, 4];
        let data = Snapshot::sample(
            ids.into_iter()
                .map(|id| {
                    (
                        id,
                        "same".to_string(),
                        art.clone(),
                        matches!(id, 5 | 8),
                        true,
                    )
                })
                .collect(),
        );
        let mut layout = muelle_config::TrayLayout {
            pinned: vec!["5".into()],
            hidden: vec![u64::MAX.to_string()],
            order: vec!["1".into(), "91".into(), "92".into()],
        };
        let op = Arrange::Place {
            id: u64::MAX,
            from_bar: false,
            to_bar: true,
            at: Slot::Before(8),
        };
        op.change(&mut layout, data.all());
        let bytes = serde_json::to_vec(&layout)?;
        let layout: muelle_config::TrayLayout = serde_json::from_slice(&bytes)?;
        assert_eq!(layout.pinned, [u64::MAX.to_string(), "5".into()]);
        assert!(layout.hidden.is_empty());
        assert_eq!(
            layout.order,
            [1, 5, 3, u64::MAX, 8, 4, 91, 92].map(|v| v.to_string())
        );
        for (src, from, to, at) in [
            (44, false, true, Slot::Before(5)),
            (1, true, true, Slot::Before(5)),
            (1, false, true, Slot::Before(80)),
            (1, false, true, Slot::Before(3)),
            (1, false, true, Slot::Empty),
            (1, false, false, Slot::After(1)),
        ] {
            let mut copy = layout.clone();
            Arrange::Place {
                id: src,
                from_bar: from,
                to_bar: to,
                at,
            }
            .change(&mut copy, data.all());
            assert_eq!(copy, layout);
        }
        Ok(())
    }
    #[test]
    fn reorder_uses_neighbors_in_the_same_group_without_changing_pin_overrides() {
        let art = Arc::new(IconImage {
            width: 1,
            height: 1,
            bgra: vec![18, 33, 90, 255],
        });
        let data = Snapshot::sample(
            (0..6)
                .map(|id| (id, "App".to_owned(), art.clone(), id % 2 == 1, true))
                .collect(),
        );
        // Icons 71 and 72 are not running while another icon is dragged.
        let mut saved = muelle_config::TrayLayout {
            order: [0, 1, 71, 72, 2, 3, 4, 5].map(|v| v.to_string()).to_vec(),
            ..Default::default()
        };
        Arrange::Place {
            id: 5,
            from_bar: true,
            to_bar: true,
            at: Slot::Before(1),
        }
        .change(&mut saved, data.all());
        assert_eq!(
            saved.order,
            [0, 5, 1, 71, 72, 2, 3, 4].map(|v| v.to_string())
        );
        let mut untouched = muelle_config::TrayLayout::default();
        Arrange::Place {
            id: 1,
            from_bar: true,
            to_bar: true,
            at: Slot::Before(3),
        }
        .change(&mut untouched, data.all());
        assert!(untouched.order.is_empty());
        for (id, to_bar, at, expected) in [
            (0, false, Slot::After(4), [1, 2, 3, 4, 0, 5]),
            (5, true, Slot::Before(1), [0, 5, 1, 2, 3, 4]),
            (5, true, Slot::After(1), [0, 1, 5, 2, 3, 4]),
            (0, false, Slot::Before(4), [1, 2, 3, 0, 4, 5]),
        ] {
            let mut layout = muelle_config::TrayLayout::default();
            Arrange::Place {
                id,
                from_bar: to_bar,
                to_bar,
                at,
            }
            .change(&mut layout, data.all());
            assert_eq!(layout.order, expected.map(|n| n.to_string()));
            assert!(layout.hidden.is_empty() && layout.pinned.is_empty());
        }
    }
    #[test]
    fn empty_snapshots_do_not_force_menu_bar_redraws() {
        assert!(Snapshot::default() == Snapshot::default());
    }

    #[test]
    fn rejects_invalid_icon_image() {
        assert!(decode(b"not a PNG icon").is_none());
    }

    #[test]
    fn grayscale_icons_keep_their_opacity_in_premultiplied_bgra() -> anyhow::Result<()> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::GrayscaleAlpha);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&[200, 128])?;
        let icon = decode(&bytes).ok_or_else(|| anyhow::anyhow!("PNG decode failed"))?;
        assert_eq!(icon.bgra, [100, 100, 100, 128]);
        Ok(())
    }

    #[test]
    #[ignore = "read-only probe against the signed-in Windows desktop"]
    fn live_hidden_taskbar_icons() -> anyhow::Result<()> {
        let watch = Watch::new(0, 0).ok_or_else(|| anyhow::anyhow!("worker could not start"))?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let snapshot = watch.snapshot();
            if !snapshot.icons().is_empty() {
                println!(
                    "{} live promoted icons; decoded image sizes: {:?}",
                    snapshot.icons().len(),
                    snapshot
                        .icons()
                        .iter()
                        .map(|i| (i.image.width, i.image.height))
                        .collect::<Vec<_>>()
                );
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        anyhow::bail!("no promoted icon bound to a live accessible button")
    }
}
