//! Shell work for Downloads. No window, GPU or COM objects
//! cross the apartment boundary. A visible stack keeps its snapshot until it
//! closes, so a new arrival can never change the target under a pressed mouse.
use muelle_shell::{
    folder::{self, StackEntry},
    icons::{self, IconImage},
    recycle_bin,
};
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::{KillTimer, SetTimer, WM_APP},
};

use crate::gfx::{
    Gfx,
    menu_canvas::{Rect, Texture},
};
use windows::UI::Composition::CompositionSurfaceBrush;

pub(crate) const DOWNLOADS_CHANGED: u32 = WM_APP + 141;
pub(crate) const REFRESH: usize = 26;
pub(crate) const READY: usize = 27;

// Shared by the resting Dock brush and the first/last Composition keyframe.
// The front file sits on the baseline; two smaller sheets peek out above it.
pub(super) fn pile_geometry(depth: usize) -> (f32, f32) {
    let d = depth.min(2) as f32;
    (52. - 3. * d, 37. - 6.9 * d)
}

pub(super) fn stack_pixels(mut image: IconImage) -> Arc<IconImage> {
    // Some shell handlers leave white RGB in transparent pixels. Direct2D
    // expects premultiplied BGRA. Never premultiply a correct edge twice.
    for px in image.bgra.chunks_exact_mut(4) {
        let alpha = px[3];
        if px[..3].iter().any(|&v| v > alpha) {
            for v in &mut px[..3] {
                *v = ((u16::from(*v) * u16::from(alpha) + 127) / 255) as u8;
            }
        }
    }
    Arc::new(image)
}

#[test]
fn transparent_shell_pixels_cannot_bleed_through_cubic_filtering() {
    let image = stack_pixels(IconImage {
        width: 3,
        height: 1,
        bgra: vec![255, 255, 255, 0, 60, 30, 15, 64, 255, 200, 100, 32],
    });
    assert_eq!(image.bgra, [0, 0, 0, 0, 60, 30, 15, 64, 32, 25, 13, 32]);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Pinned,
    Downloads,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(super) entries: Vec<StackEntry>,
    pub(super) images: Vec<Option<Arc<IconImage>>>,
    pub(super) unavailable: bool,
    // An associated app icon is useful immediately, but isn't a finished preview.
    pub(super) missing: Vec<usize>,
}

impl Snapshot {
    pub(super) fn failed() -> Self {
        Self {
            unavailable: true,
            ..Self::default()
        }
    }

    fn downloads(path: &str, previous: Option<&Self>) -> Self {
        let Ok(entries) = folder::recent_downloads(path, super::fan::MAX_ROWS - 1) else {
            return Self::failed();
        };
        let mut missing = Vec::new();
        let images = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let fallback = previous.and_then(|old| {
                    let i = old.entries.iter().position(|e| e == entry)?;
                    Some((old.images.get(i)?.clone(), old.missing.contains(&i)))
                });
                if let Some((Some(image), false)) = &fallback {
                    return Some(image.clone());
                }
                if let Some(image) = icons::cached_thumbnail(&entry.path, 128) {
                    return Some(stack_pixels(image));
                }
                if !entry.is_folder && icons::is_picture_path(&entry.path) {
                    missing.push(index);
                }
                fallback
                    .and_then(|(image, _)| image)
                    .or_else(|| folder::load_stack_icon(&entry.path, 128).map(stack_pixels))
            })
            .collect();
        Self {
            entries,
            images,
            missing,
            unavailable: false,
        }
    }

    // Rear layers are smaller and slightly higher. Render once per asset
    // replacement, not every time the user magnifies the Dock.
    pub(crate) fn pile(&self, gfx: &Gfx, side: u32) -> Option<CompositionSurfaceBrush> {
        self.images.first()?.as_ref()?;
        Texture::default()
            .update(gfx, (side, side), side as f32 / 64., |canvas| {
                for (depth, image) in self.images.iter().take(3).enumerate().rev() {
                    let Some(image) = image else { continue };
                    let (size, center) = pile_geometry(depth);
                    let y = center - size / 2.;
                    let area = Rect::new((64. - size) / 2., y, size, size);
                    canvas.image(area, image)?;
                }
                Ok(())
            })
            .ok()
    }
}

enum Update {
    Icons(Snapshot),
    Complete(Snapshot),
}

fn read_async(path: String, previous: Option<Arc<Snapshot>>) -> Receiver<Update> {
    // One bounded job for the most recent downloads. Publish the cheap pass
    // before calling any thumbnail handlers, then replace placeholders in place.
    let (tx, rx) = mpsc::sync_channel(2);
    let _ = std::thread::Builder::new()
        .name("dock-stack".into())
        .spawn(move || {
            // SAFETY: Only this thread uses this COM apartment. All shell
            // interfaces are dropped by read() before the matching uninitialize.
            if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok() {
                let mut result = Snapshot::downloads(&path, previous.as_deref());
                if !result.missing.is_empty() && tx.send(Update::Icons(result.clone())).is_ok() {
                    result.missing.retain(|&i| {
                        let path = &result.entries[i].path;
                        let Some(image) = icons::local_picture_thumbnail(path, 128) else {
                            return true;
                        };
                        result.images[i] = Some(stack_pixels(image));
                        false
                    });
                }
                unsafe { CoUninitialize() };
                let _ = tx.send(Update::Complete(result));
            }
        });
    rx
}

#[derive(Default)]
pub(crate) struct Downloads {
    path: Option<String>,
    watch: Option<recycle_bin::BinWatch>,
    transfers: Option<super::transfers::Watch>,
    pub(crate) active: Option<super::transfers::Family>,
    pub(crate) current: Option<Arc<Snapshot>>,
    reader: Option<Receiver<Update>>,
    again: bool,
}
impl Downloads {
    pub(crate) fn sync(&mut self, hwnd: HWND, path: Option<&str>) {
        if self.path.as_deref() == path {
            return;
        }
        // SAFETY: Timers are private to the Dock's input HWND.
        unsafe {
            let _ = KillTimer(Some(hwnd), REFRESH);
            let _ = KillTimer(Some(hwnd), READY);
        }
        *self = Self::default();
        if let Some(path) = path {
            self.path = Some(path.to_owned());
            self.watch = recycle_bin::BinWatch::downloads(hwnd, DOWNLOADS_CHANGED);
            self.transfers = super::transfers::Watch::start(path, hwnd);
            self.refresh(hwnd);
        }
    }

    pub(crate) fn activity(&mut self) -> Option<super::transfers::Activity> {
        let activity = self.transfers.as_ref()?.take()?;
        self.active = activity.active;
        Some(activity)
    }

    pub(crate) fn refresh(&mut self, hwnd: HWND) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.reader.is_some() {
            self.again = true;
            return;
        }
        self.reader = Some(read_async(path, self.current.clone()));
        // Poll only during a read. There is no idle timer.
        unsafe { SetTimer(Some(hwnd), READY, 40, None) };
    }

    pub(crate) fn snapshot(&mut self, hwnd: HWND) -> Option<Arc<Snapshot>> {
        if self.reader.is_none()
            && (self.watch.is_none()
                || self
                    .current
                    .as_ref()
                    .is_none_or(|s| s.unavailable || !s.missing.is_empty()))
        {
            self.refresh(hwnd);
        }
        self.current.clone()
    }

    pub(crate) fn receive(&mut self, hwnd: HWND) -> bool {
        let Some(reader) = &self.reader else {
            return false;
        };
        // If both passes completed within one timer tick, skip the icon-only frame.
        let (snapshot, done) = match reader.try_recv() {
            Ok(Update::Icons(first)) => match reader.try_recv() {
                Ok(Update::Complete(full)) => (full, true),
                Err(mpsc::TryRecvError::Disconnected) => (first, true),
                _ => (first, false),
            },
            Ok(Update::Complete(full)) => (full, true),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => (Snapshot::failed(), true),
        };
        if done {
            self.reader = None;
            unsafe {
                let _ = KillTimer(Some(hwnd), READY);
            }
        }
        let changed = self.current.as_deref() != Some(&snapshot);
        if changed {
            self.current = Some(Arc::new(snapshot));
        }
        if done && std::mem::take(&mut self.again) {
            self.refresh(hwnd);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    #[test]
    fn missing_picture_is_upgraded_then_reused() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("dock-thumbs-{}", std::process::id()));
        fs::create_dir(&dir)?;
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _fixture = Fixture(dir.clone());
        fs::write(
            dir.join("wide.PNG"),
            include_bytes!("../menubar/hive/art/life/morning.png"),
        )?;
        fs::write(dir.join("plain.txt"), b"text")?;
        fs::write(dir.join("broken.jpg"), b"not a picture")?;
        // Optional local samples are copied under fresh names to exercise
        // cold shell lookups. Do not render or log private file contents.
        let samples = std::env::var_os("MUELLE_STACK_PICTURE_SAMPLES").unwrap_or_default();
        let mut count = 0;
        for path in std::env::split_paths(&samples).filter(|p| !p.as_os_str().is_empty()) {
            let mut sample = dir.join(format!("sample-{count}"));
            sample.set_extension(path.extension().unwrap());
            fs::copy(path, sample)?;
            count += 1;
        }
        let root = dir.to_string_lossy().into_owned();
        let rx = read_async(root.clone(), None);
        let wait = Duration::from_secs(20);
        let Update::Icons(first) = rx.recv_timeout(wait)? else {
            anyhow::bail!("Missing initial download icons")
        };
        let Update::Complete(full) = rx.recv_timeout(wait)? else {
            anyhow::bail!("Missing completed download previews")
        };
        assert_eq!(first.entries, full.entries);
        assert_eq!(full.entries.len(), count + 3);
        let index = |name| first.entries.iter().position(|e| e.name == name).unwrap();
        let wide = index("wide.PNG");
        let bad = index("broken.jpg");
        assert!(first.missing.contains(&wide));
        assert_eq!(full.missing, [bad]);
        for (i, entry) in full.entries.iter().enumerate() {
            if entry.name.starts_with("sample-") {
                assert!(first.missing.contains(&i));
                assert!(first.images[i] != full.images[i]);
                let image = full.images[i].as_ref().unwrap();
                assert!(image.bgra.chunks_exact(4).any(|p| p[3] > 0));
                println!("sample {i}: {}x{} thumbnail", image.width, image.height);
            }
        }
        assert!(full.images[bad].is_some());
        assert_eq!(first.images[bad], full.images[bad]);
        assert!(first != full);
        assert_ne!(first.images[wide], full.images[wide]);
        let picture = full.images[wide].as_ref().unwrap().clone();
        assert_eq!(picture.width, picture.height);
        assert!(picture.bgra.chunks_exact(4).any(|p| p[3] > 0));
        let again = read_async(root, Some(Arc::new(full)));
        let Update::Icons(next) = again.recv_timeout(wait)? else {
            anyhow::bail!("The failed file must stay eligible for retry")
        };
        assert!(Arc::ptr_eq(&picture, next.images[wide].as_ref().unwrap()));
        assert!(matches!(again.recv_timeout(wait)?, Update::Complete(_)));
        Ok(())
    }
}
