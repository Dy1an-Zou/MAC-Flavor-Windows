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

#[derive(Default)]
pub(crate) struct Snapshot {
    pub(super) entries: Vec<StackEntry>,
    pub(super) images: Vec<Option<Arc<IconImage>>>,
    pub(super) unavailable: bool,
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
        let images = entries
            .iter()
            .map(|entry| {
                let cached = previous.and_then(|old| {
                    let index = old.entries.iter().position(|e| e == entry)?;
                    old.images.get(index)?.clone()
                });
                cached.or_else(|| {
                    icons::cached_thumbnail(&entry.path, 128)
                        .or_else(|| folder::load_stack_icon(&entry.path, 128))
                        .map(stack_pixels)
                })
            })
            .collect();
        Self {
            entries,
            images,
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

fn read_async(read: impl FnOnce() -> Snapshot + Send + 'static) -> Receiver<Snapshot> {
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = std::thread::Builder::new()
        .name("dock-stack".into())
        .spawn(move || {
            // SAFETY: Only this thread uses this COM apartment. All shell
            // interfaces are dropped by read() before the matching uninitialize.
            if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok() {
                let result = read();
                unsafe { CoUninitialize() };
                let _ = tx.send(result);
            }
        });
    rx
}

fn collect(rx: &Receiver<Snapshot>) -> Option<Snapshot> {
    match rx.try_recv() {
        Ok(value) => Some(value),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Snapshot::failed()),
    }
}

#[derive(Default)]
pub(crate) struct Downloads {
    path: Option<String>,
    watch: Option<recycle_bin::BinWatch>,
    transfers: Option<super::transfers::Watch>,
    pub(crate) active: Option<super::transfers::Family>,
    pub(crate) current: Option<Arc<Snapshot>>,
    reader: Option<Receiver<Snapshot>>,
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
        let previous = self.current.clone();
        self.reader = Some(read_async(move || {
            Snapshot::downloads(&path, previous.as_deref())
        }));
        // Poll only during a read. There is no idle timer.
        unsafe { SetTimer(Some(hwnd), READY, 40, None) };
    }

    pub(crate) fn snapshot(&mut self, hwnd: HWND) -> Option<Arc<Snapshot>> {
        if self.reader.is_none()
            && (self.watch.is_none() || self.current.as_ref().is_none_or(|s| s.unavailable))
        {
            self.refresh(hwnd);
        }
        self.current.clone()
    }

    pub(crate) fn receive(&mut self, hwnd: HWND) -> bool {
        let Some(snapshot) = self.reader.as_ref().and_then(collect) else {
            return false;
        };
        self.reader = None;
        unsafe {
            let _ = KillTimer(Some(hwnd), READY);
        }
        let changed = self.current.as_ref().is_none_or(|old| {
            old.entries != snapshot.entries || old.unavailable != snapshot.unavailable
        });
        if changed {
            self.current = Some(Arc::new(snapshot));
        }
        if std::mem::take(&mut self.again) {
            self.refresh(hwnd);
        }
        changed
    }
}
