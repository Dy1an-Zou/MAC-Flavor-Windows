//! Contrast for the two ends of the Liquid Glass menu bar only. Each HWND
//! owns its sample. No screen capture, desktop writes, or periodic polling.
use super::{Glass, Look, Material, paint::rgba};
use crate::gfx::{Ink, LabelBrush};
use anyhow::Result;
use muelle_shell::{icons::IconImage, imagery::wallpaper_preview};
use std::{
    cell::Cell,
    sync::{Arc, OnceLock},
};
use windows::{
    System::{DispatcherQueue, DispatcherQueueHandler},
    UI::{
        Color,
        Composition::{Compositor, SpriteVisual, VisualCollection},
    },
    Win32::{
        Foundation::{HWND, RECT},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
};
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    screen: RECT,
    height: i32,
}

fn automatic(
    material: Material,
    glass: Glass,
    tinted: bool,
    opacity: Option<u8>,
    blur: u8,
) -> bool {
    // A weak/absent DWM sample gets a dense theme-coloured fill in menu_surface.
    material == Material::LiquidGlass
        && glass.has_backdrop()
        && !tinted
        && opacity.is_none()
        && blur >= 35
}

fn region(look: &Look) -> Option<Region> {
    let layout = look.widgets.layout;
    automatic(
        look.material,
        look.glass,
        look.tint.is_some() || look.contrast.is_some(),
        layout.opacity,
        layout.blur,
    )
    .then(|| Region {
        screen: look.screen,
        height: (f32::from(layout.height) * look.scale).round() as i32,
    })
}

#[derive(Default)]
pub(super) struct Cache {
    region: Option<Region>,
    dirty: Cell<bool>,
    reading: Option<Arc<OnceLock<Option<Ends>>>>,
    colors: Option<Ends>,
}

impl Cache {
    /// Called by the existing coalesced wallpaper notification. Preserve the
    /// previous colours until the replacement arrives on the same monitor.
    pub(super) fn invalidate(&self) {
        if self.region.is_some()
            && !self.dirty.replace(true)
            && self.reading.is_none()
            && let Ok(queue) = DispatcherQueue::GetForCurrentThread()
        {
            let _ = queue.TryEnqueue(&DispatcherQueueHandler::new(|| {
                crate::app::menu_bar_refresh();
                Ok(())
            }));
        }
    }

    pub(super) fn update(&mut self, look: &Look) -> bool {
        self.collect(region(look))
    }

    fn collect(&mut self, region: Option<Region>) -> bool {
        let before = self.colors;
        if self.region != region {
            self.region = region;
            self.colors = None;
            self.dirty.set(region.is_some());
        }
        if let Some(done) = self.reading.as_ref().and_then(|r| r.get()).copied() {
            self.reading = None;
            if !self.dirty.get() && region.is_some() {
                self.colors = done;
            }
        }
        before != self.colors
    }

    /// At most one decode per bar in flight. A newer change makes its result
    /// stale and schedules exactly one replacement after it completes.
    pub(super) fn request(&mut self, hwnd: HWND) {
        let Some(region) = self.region else {
            return;
        };
        if self.reading.is_some() || !self.dirty.replace(false) {
            return;
        }
        let Ok(queue) = DispatcherQueue::GetForCurrentThread() else {
            return;
        };
        let slot = Arc::new(OnceLock::<Option<Ends>>::new());
        let weak = Arc::downgrade(&slot);
        let window = hwnd.0 as isize;
        let job = std::thread::Builder::new()
            .name("bar-wallpaper".into())
            .spawn(move || {
                // SAFETY: This short-lived worker owns its WinRT apartment.
                let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                let colors = wallpaper_preview(window).and_then(|image| sample(&image, region));
                if let Some(result) = weak.upgrade() {
                    let _ = result.set(colors);
                    // The UI dispatcher owns the callback. No messages to an
                    // HWND that could be destroyed or reused as the job ends.
                    let _ = queue.TryEnqueue(&DispatcherQueueHandler::new(move || {
                        if weak.upgrade().is_some() {
                            crate::app::menu_bar_refresh();
                        }
                        Ok(())
                    }));
                }
                drop(queue);
                if initialized {
                    // SAFETY: Balances this thread's successful RoInitialize.
                    unsafe { RoUninitialize() };
                }
            });
        if job.is_ok() {
            self.reading = Some(slot);
        }
    }

    pub(super) fn ends(&self, look: &Look) -> Ends {
        let adaptive = region(look).is_some();
        if adaptive && let Some(colors) = self.colors {
            return colors;
        }
        // Unknown wallpaper, including a solid desktop: keep a legible
        // theme-coloured strip at the two ends until a sample is available.
        let side = Side {
            light: look.light,
            alpha: if adaptive { 156 } else { 0 },
        };
        Ends {
            left: side,
            right: side,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    pub(super) light: bool,
    alpha: u8,
}

impl Side {
    pub(super) fn ink(self) -> Ink {
        if self.light { Ink::Dark } else { Ink::Light }
    }

    fn color(self, alpha: u8) -> Color {
        let tone = if self.light { 255 } else { 0 };
        rgba(tone, tone, tone, alpha)
    }

    /// A small, offset mask protects glyphs if a live wallpaper or an
    /// overlapping window differs from the static image Windows supplied.
    pub(super) fn shadow(
        self,
        c: &Compositor,
        visual: &SpriteVisual,
        item: &LabelBrush,
        scale: f32,
    ) -> Result<()> {
        let shadow = c.CreateDropShadow()?;
        shadow.SetMask(&item.brush)?;
        shadow.SetBlurRadius(1.45 * scale)?;
        shadow.SetOffset(Vector3::new(0., 0.55 * scale, 0.))?;
        shadow.SetColor(self.color(if self.light { 100 } else { 138 }))?;
        visual.SetShadow(&shadow)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ends {
    pub(super) left: Side,
    pub(super) right: Side,
}

impl Ends {
    pub(super) fn draw(
        self,
        c: &Compositor,
        layers: &VisualCollection,
        size: Vector2,
    ) -> Result<()> {
        if self.left.alpha == 0 && self.right.alpha == 0 {
            return Ok(());
        }
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2::new(0., 0.))?;
        brush.SetEndPoint(Vector2::new(1., 0.))?;
        let stops = brush.ColorStops()?;
        for (offset, side, alpha) in [
            (0., self.left, self.left.alpha),
            (0.32, self.left, self.left.alpha),
            (0.49, self.left, 0),
            (0.51, self.right, 0),
            (0.68, self.right, self.right.alpha),
            (1., self.right, self.right.alpha),
        ] {
            stops
                .Append(&c.CreateColorGradientStopWithOffsetAndColor(offset, side.color(alpha))?)?;
        }
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(size)?;
        visual.SetBrush(&brush)?;
        layers.InsertAtTop(&visual)?;
        Ok(())
    }
}

// Linear sRGB luminance. Model the actual 86% black or 94% white label
// brush over the candidate wash; comparing uncomposited endpoints overstates
// contrast, especially around middle grey.
fn luminance(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

fn contrast(rgb: [f32; 3], side: Side) -> f32 {
    let alpha = f32::from(side.alpha) / 255.;
    let paper = if side.light { 1. } else { 0. };
    // Account for the 16/255 bar tint even if the theme and this end of
    // the wallpaper disagree. Bound it by the less favourable endpoint.
    let tinted = rgb.map(|v| v + (1. - paper - v) * (16. / 255.));
    let bg = tinted.map(|v| v + alpha * (paper - v));
    let fg = bg.map(|v| {
        if side.light {
            v * 0.14
        } else {
            0.94 + v * 0.06
        }
    });
    let (a, b) = (luminance(bg) + 0.05, luminance(fg) + 0.05);
    a.max(b) / a.min(b)
}

fn choose(bands: &[[f32; 3]]) -> Side {
    // Choose the least wash that also covers the least readable patch.
    let mut best = Side {
        light: false,
        alpha: 160,
    };
    for alpha in [12, 24, 42, 64, 88, 112, 136, 160] {
        let mut score = 0.;
        for light in [false, true] {
            let candidate = Side { light, alpha };
            let worst = bands
                .iter()
                .map(|&rgb| contrast(rgb, candidate))
                .fold(21., f32::min);
            if worst > score {
                score = worst;
                best = candidate;
            }
        }
        if score >= 4.5 {
            break;
        }
    }
    best
}

fn sample(image: &IconImage, region: Region) -> Option<Ends> {
    let (w, h) = (image.width as usize, image.height as usize);
    let screen = region.screen;
    let (sw, sh) = (screen.right - screen.left, screen.bottom - screen.top);
    if sw <= 0
        || sh <= 0
        || w == 0
        || h == 0
        || image.bgra.len() != w.checked_mul(h)?.checked_mul(4)?
    {
        return None;
    }
    // Windows Fill, centred: a wide monitor can crop away much of the
    // image's sky. Sample the displayed top of the image, not file row zero.
    let ratio = (sw as f32 / w as f32).max(sh as f32 / h as f32);
    let left = ((w as f32 - sw as f32 / ratio) * 0.5).max(0.) as usize;
    let top = ((h as f32 - sh as f32 / ratio) * 0.5).max(0.) as usize;
    let rows = (region.height as f32 / ratio).ceil().max(1.) as usize;
    let span = (sw as f32 / ratio * 0.36).ceil().max(1.) as usize;
    let side = |start: usize| {
        let mut bands = Vec::with_capacity(10);
        let step = span.div_ceil(10);
        for x in (start..start + span).step_by(step) {
            let mut rgb = [0.; 3];
            let mut n = 0;
            for y in top..h.min(top + rows) {
                for i in x..w.min((x + step).min(start + span)) {
                    let p = (y * w + i) * 4;
                    if image.bgra[p + 3] < 250 {
                        continue;
                    }
                    for (k, sum) in rgb.iter_mut().enumerate() {
                        *sum += f32::from(image.bgra[p + 2 - k]);
                    }
                    n += 1;
                }
            }
            if n > 0 {
                bands.push(rgb.map(|sum| sum / (n as f32 * 255.)));
            }
        }
        (!bands.is_empty()).then(|| choose(&bands))
    };
    Some(Ends {
        left: side(left)?,
        right: side(w.checked_sub(left + span)?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32) -> Region {
        Region {
            screen: RECT {
                left,
                top: -100,
                right: left + 2000,
                bottom: 900,
            },
            height: 25,
        }
    }

    #[test]
    fn only_automatic_liquid_with_a_readable_host_uses_wallpaper() {
        use Glass::{Blurred, Solid, Translucent};
        use Material::LiquidGlass;
        assert!(automatic(LiquidGlass, Blurred, false, None, 35));
        assert!(!automatic(LiquidGlass, Blurred, false, None, 34));
        assert!(!automatic(LiquidGlass, Blurred, true, None, 100));
        assert!(!automatic(LiquidGlass, Blurred, false, Some(40), 100));
        for glass in [Solid, Translucent] {
            assert!(!automatic(LiquidGlass, glass, false, None, 100));
        }
        for material in [Material::Clear, Material::Frosted, Material::Standard] {
            assert!(!automatic(material, Blurred, false, None, 100));
        }
    }

    #[test]
    fn fill_samples_displayed_top_independently_at_negative_monitor_coordinates() {
        let mut image = IconImage {
            width: 80,
            height: 80,
            bgra: [0, 0, 0, 255].repeat(80 * 80),
        };
        // The wide display shows rows 20..60. Only the top left is white.
        image.bgra[20 * 80 * 4..(20 * 80 + 40) * 4].fill(255);
        let ends = sample(&image, monitor(-2000));
        assert!(ends.is_some_and(|e| e.left.ink() == Ink::Dark && e.right.ink() == Ink::Light));
        image.bgra.fill(0);
        assert!(sample(&image, monitor(-2000)).is_none());
        image.bgra.truncate(5);
        assert!(sample(&image, monitor(0)).is_none());
    }

    #[test]
    fn busy_and_mid_tone_regions_protect_the_weakest_patch() {
        let plain = choose(&[[0.; 3]]);
        for patches in [
            [[0.; 3], [1.; 3]],
            [[0.47; 3], [0.49; 3]],
            [[0., 0.9, 0.3], [0.9, 0., 0.3]],
        ] {
            let result = choose(&patches);
            assert!(patches.iter().all(|&rgb| contrast(rgb, result) >= 4.5));
        }
        assert!(plain.alpha < choose(&[[0.; 3], [1.; 3]]).alpha);
    }

    #[test]
    fn invalidation_and_monitor_changes_discard_stale_worker_results() {
        let white = choose(&[[1.; 3]]);
        let result = Ends {
            left: white,
            right: white,
        };
        let mut cache = Cache {
            region: Some(monitor(0)),
            reading: Some(Arc::new(OnceLock::from(Some(result)))),
            ..Default::default()
        };
        cache.invalidate();
        assert!(!cache.collect(Some(monitor(0))));
        assert!(cache.colors.is_none() && cache.reading.is_none() && cache.dirty.get());
        cache.dirty.set(false);
        cache.reading = Some(Arc::new(OnceLock::from(Some(result))));
        assert!(!cache.collect(Some(monitor(-2000))));
        assert!(cache.colors.is_none() && cache.dirty.get());
        cache.dirty.set(false);
        cache.reading = Some(Arc::new(OnceLock::from(Some(result))));
        assert!(cache.collect(Some(monitor(-2000))));
        assert_eq!(cache.colors, Some(result));
        assert!(!cache.collect(Some(monitor(-2000))));
        assert!(cache.collect(None));
        assert!(cache.colors.is_none() && !cache.dirty.get());
    }

    #[test]
    fn composition_uses_a_single_wash_and_a_glyph_mask_without_a_window() -> Result<()> {
        use windows::Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        };
        // SAFETY: This test owns its dispatcher and creates no HWND.
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = crate::gfx::Gfx::new()?;
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let layers = root.Children()?;
        let colors = Ends {
            left: choose(&[[0.; 3]]),
            right: choose(&[[1.; 3]]),
        };
        colors.draw(c, &layers, Vector2::new(1280., 28.))?;
        assert_eq!(layers.Count()?, 1);
        let text = gfx.text_brush("Finder", 1., false, colors.left.ink())?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetBrush(&text.brush)?;
        colors.left.shadow(c, &visual, &text, 1.)?;
        assert!(visual.Shadow().is_ok());
        Ok(())
    }
}
