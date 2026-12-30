//! A nonactivating banner. Hover never hands the surface back to Windows.
//! Keep even the transparent shadow from passing clicks to the desktop.
use super::{Action, HWND, visible::Card};
use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    menubar::paint::{add_rounded_box, add_visual, rgba},
};
use anyhow::Result;
use muelle_shell::icons::IconImage;
use std::{cell::RefCell, collections::BTreeMap};
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{ContainerVisual, Desktop::DesktopWindowTarget},
    },
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::*,
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

const INSET: f32 = 5.;
const PAD: f32 = 14.;
const RADIUS: f32 = 21.;
const BUTTON: f32 = 40.;
const HEADER: f32 = 43.;

// Only the creating UI thread dispatches these messages. No pointers into
// the movable Overlay and no borrowed notification text in the window proc.
thread_local! {
    static INPUTS: RefCell<BTreeMap<isize, Input>> = const { RefCell::new(BTreeMap::new()) };
}

struct Input {
    width: i32,
    height: i32,
    scale: f32,
    pressed: Option<(Action, bool)>,
    pending: Option<Action>,
}

impl Input {
    fn hit(&self, x: i32, y: i32) -> Option<Action> {
        let px = |v: f32| (v * self.scale).round() as i32;
        let (pad, d, radius) = (px(PAD), px(INSET), px(RADIUS));
        let (w, h) = (self.width - 2 * pad, self.height - 2 * pad);
        let (x, y) = (x - pad, y - pad);
        if !(0..w).contains(&x) || !(0..h).contains(&y) {
            return None;
        }
        let dx = (radius - x.min(w - 1 - x)).max(0);
        let dy = (radius - y.min(h - 1 - y)).max(0);
        if dx * dx + dy * dy > radius * radius {
            return None;
        }
        if y < d + px(HEADER) && x >= w - d - px(2. * BUTTON) {
            return Some(if x >= w - d - px(BUTTON) {
                Action::Dismiss
            } else {
                Action::Options
            });
        }
        Some(Action::Open)
    }

    fn event(&mut self, msg: u32, x: i32, y: i32) {
        if self.pending.is_some() {
            return;
        }
        match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                self.pressed = self.hit(x, y).map(|a| (a, msg == WM_RBUTTONDOWN));
            }
            WM_MOUSEMOVE => {
                if self.pressed.is_some_and(|(a, _)| self.hit(x, y) != Some(a)) {
                    self.pressed = None;
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some((action, right)) = self.pressed.take()
                    && right == (msg == WM_RBUTTONUP)
                    && self.hit(x, y) == Some(action)
                {
                    self.pending = Some(if right { Action::Native } else { action });
                }
            }
            _ => self.pressed = None,
        }
    }
}

pub(super) struct Overlay {
    pub(super) hwnd: HWND,
    commit: Option<windows_future::IAsyncAction>,
    target: Option<DesktopWindowTarget>,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: This UI thread owns the nonactivating surface.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCDESTROY => {
            INPUTS.with_borrow_mut(|inputs| inputs.remove(&key));
        }
        WM_MOUSEMOVE
        | WM_LBUTTONDOWN
        | WM_LBUTTONUP
        | WM_RBUTTONDOWN
        | WM_RBUTTONUP
        | crate::app::WM_MOUSELEAVE
        | WM_CANCELMODE
        | WM_CAPTURECHANGED
        | WM_KILLFOCUS => {
            if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: Track this press only. A drag off the window must
                // cancel even when the pointer comes back before button-up.
                if unsafe { TrackMouseEvent(&mut track) }.is_err() {
                    return LRESULT(0);
                }
            }
            INPUTS.with_borrow_mut(|inputs| {
                if let Some(input) = inputs.get_mut(&key) {
                    input.event(msg, l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
                }
            });
            return LRESULT(0);
        }
        _ => (),
    }
    // SAFETY: Keep default handling of WM_POINTER* so Windows promotes a
    // primary touch tap to a single mouse gesture.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

impl Overlay {
    pub(super) fn take_action(&self) -> Option<Action> {
        INPUTS.with_borrow_mut(|inputs| inputs.get_mut(&(self.hwnd.0 as isize))?.pending.take())
    }
    pub(super) fn alive(&self) -> bool {
        super::visible_rect(self.hwnd, std::process::id()).is_some()
    }
    pub(super) fn status(&self) -> Option<windows_future::AsyncStatus> {
        self.commit.as_ref()?.Status().ok()
    }

    pub(super) fn create(
        gfx: &Gfx,
        card: &Card,
        icon: Option<&IconImage>,
        s: f32,
        light: bool,
    ) -> Result<Self> {
        // Match the two independently rounded insets in art() even at
        // fractional DPI, keeping the native controls pixel aligned.
        let margin = (INSET * s).round() as i32 + (PAD * s).round() as i32;
        let width = card.rect.right - card.rect.left + margin * 2;
        let height = card.rect.bottom - card.rect.top + margin * 2;
        // SAFETY: Own popup only. No redirection, no activation, no focus, no
        // owner transfer or changes to the source's chrome.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("MacFlavor.Banner.Surface");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class,
                w!(""),
                WS_POPUP,
                card.rect.left - margin,
                card.rect.top - margin,
                width,
                height,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let mut visual = Self {
                hwnd,
                target: None,
                commit: None,
            };
            // Like the dock's own visual-only HWND, this has no redirection
            // bitmap. The compositor supplies the pixels and the per-pixel alpha.
            muelle_shell::system::set_window_transitions(hwnd.0 as isize, false);
            let blur = crate::appearance::menu_bar().glass.has_backdrop()
                && muelle_shell::system::enable_host_backdrop(hwnd.0 as isize);
            let root = art(
                gfx,
                card,
                icon,
                s,
                light,
                muelle_shell::system::animations_enabled(),
                blur,
            )?;
            let target = gfx
                .compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)?;
            target.SetRoot(&root)?;
            visual.target = Some(target);
            visual.commit = Some(gfx.compositor.RequestCommitAsync()?);
            INPUTS.with_borrow_mut(|inputs| {
                inputs.insert(
                    hwnd.0 as isize,
                    Input {
                        width,
                        height,
                        scale: s,
                        pressed: None,
                        pending: None,
                    },
                );
            });
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
            )?;
            Ok(visual)
        }
    }
}

/// One rounded host backdrop, a restrained tint and two fine edge highlights.
/// Use a solid, palette-matched base when transparency is unavailable.
pub(super) fn art(
    gfx: &Gfx,
    card: &Card,
    icon: Option<&IconImage>,
    s: f32,
    light: bool,
    motion: bool,
    blur: bool,
) -> Result<ContainerVisual> {
    let c = &gfx.compositor;
    let px = |v: f32| (v * s).round();
    let pad = px(PAD);
    let d = px(INSET);
    let w = (card.rect.right - card.rect.left) as f32 + 2. * d;
    let height = (card.rect.bottom - card.rect.top) as f32 + 2. * d;
    let rad = px(RADIUS);
    let root = c.CreateContainerVisual()?;
    root.SetSize(Vector2::new(w + 2. * pad, height + 2. * pad))?;
    let surface = c.CreateContainerVisual()?;
    let size = Vector2::new(w, height);
    surface.SetSize(size)?;
    surface.SetOffset(Vector3::new(pad, pad, 0.))?;
    root.Children()?.InsertAtTop(&surface)?;
    let layers = surface.Children()?;
    let mask = c.CreateNineGridBrush()?;
    mask.SetSource(&gfx.rounded_mask(rad)?)?;
    mask.SetInsets(rad.ceil() + 1.)?;
    let shadow = c.CreateDropShadow()?;
    shadow.SetMask(&mask)?;
    shadow.SetBlurRadius(px(12.))?;
    shadow.SetOffset(Vector3::new(0., px(4.), 0.))?;
    shadow.SetColor(rgba(0, 0, 0, if light { 50 } else { 90 }))?;
    let base = c.CreateSpriteVisual()?;
    base.SetSize(size)?;
    base.SetShadow(&shadow)?;
    layers.InsertAtTop(&base)?;
    let gradient =
        |x: f32, y: f32, width: f32, h: f32, radius: f32, stops: &[(f32, Color)]| -> Result<()> {
            let shape = c.CreateRoundedRectangleGeometry()?;
            shape.SetSize(Vector2::new(width, h))?;
            shape.SetCornerRadius(Vector2::new(radius, radius))?;
            let brush = c.CreateLinearGradientBrush()?;
            brush.SetStartPoint(Vector2::new(0., 0.))?;
            brush.SetEndPoint(Vector2::new(0.82, 1.))?;
            for &(at, color) in stops {
                brush
                    .ColorStops()?
                    .Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
            }
            let path = c.CreateSpriteShapeWithGeometry(&shape)?;
            path.SetFillBrush(&brush)?;
            let visual = c.CreateShapeVisual()?;
            visual.SetSize(Vector2::new(width, h))?;
            visual.SetOffset(Vector3::new(x, y, 0.))?;
            visual.Shapes()?.Append(&path)?;
            layers.InsertAtTop(&visual)?;
            Ok(())
        };
    let tint = if blur {
        let outline = c.CreateRoundedRectangleGeometry()?;
        outline.SetSize(size)?;
        outline.SetCornerRadius(Vector2::new(rad, rad))?;
        let frost = c.CreateSpriteVisual()?;
        frost.SetSize(size)?;
        frost.SetBrush(&c.CreateHostBackdropBrush()?)?;
        frost.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
        layers.InsertAtTop(&frost)?;
        if light { 221 } else { 217 }
    } else {
        255
    };
    let glass = if light {
        [
            (0., rgba(254, 254, 255, tint)),
            (0.53, rgba(244, 246, 249, tint)),
            (1., rgba(234, 237, 244, tint)),
        ]
    } else {
        [
            (0., rgba(63, 66, 74, tint)),
            (0.53, rgba(47, 49, 56, tint)),
            (1., rgba(39, 41, 48, tint)),
        ]
    };
    gradient(0., 0., w, height, rad, &glass)?;
    add_rounded_box(
        c,
        &layers,
        0.,
        0.,
        w,
        height,
        rad,
        rgba(0, 0, 0, 0),
        Some(if light {
            rgba(24, 33, 49, 48)
        } else {
            rgba(255, 255, 255, 62)
        }),
    )?;
    add_rounded_box(
        c,
        &layers,
        1.,
        1.,
        w - 2.,
        height - 2.,
        rad - 1.,
        rgba(0, 0, 0, 0),
        Some(rgba(255, 255, 255, if light { 200 } else { 14 })),
    )?;

    let content = c.CreateContainerVisual()?;
    content.SetSize(size)?;
    let labels = content.Children()?;
    let title_ink = if light {
        Ink::Rgb(20, 22, 26)
    } else {
        Ink::Rgb(251, 252, 255)
    };
    let detail = if light {
        Ink::Rgb(52, 56, 66)
    } else {
        Ink::Rgb(231, 232, 238)
    };
    let meta = if light {
        Ink::Rgb(93, 99, 112)
    } else {
        Ink::Rgb(193, 198, 209)
    };
    let line = |label: &LabelBrush, x: f32, y: f32| -> Result<()> {
        add_visual(
            c,
            &labels,
            &label.brush.cast()?,
            x,
            y,
            label.width,
            label.height,
        )?;
        Ok(())
    };
    let side = px(43.);
    let ix = px(17.);
    let iy = ((height - side) * 0.5).round();
    if let Some(icon) = icon {
        add_visual(
            c,
            &labels,
            &gfx.icon_brush(icon, side as u32)?.cast()?,
            ix,
            iy,
            side,
            side,
        )?;
    } else {
        gradient(
            ix,
            iy,
            side,
            side,
            px(11.),
            &[
                (0., rgba(76, 188, 255, 255)),
                (0.53, rgba(29, 132, 249, 255)),
                (1., rgba(25, 91, 225, 255)),
            ],
        )?;
        add_rounded_box(
            c,
            &layers,
            ix,
            iy,
            side,
            side,
            px(11.),
            rgba(0, 0, 0, 0),
            Some(rgba(255, 255, 255, 64)),
        )?;
        let bell = gfx.notification_bell_brush('\u{EA8F}', s * 1.48, Ink::Light, false)?;
        line(
            &bell,
            ix + (side - bell.width) * 0.5,
            iy + (side - bell.height) * 0.5,
        )?;
    }
    let left = ix + side + px(13.);
    let width = w - left - px(19.);
    let top = px(15.);
    let label = gfx.text_brush_fitted(&card.sender, s, 11.8, true, meta, width - px(65.))?;
    line(&label, left, top + (px(18.) - label.height) * 0.5)?;
    let heading = gfx.text_brush_fitted(&card.title, s, 14.7, true, title_ink, width)?;
    let header_y = if card.message.is_empty() {
        height * 0.5 - heading.height * 0.25
    } else {
        top + px(22.)
    };
    line(&heading, left, header_y)?;
    if !card.message.is_empty() {
        let y = header_y + heading.height + px(3.);
        let body = gfx.message_brush(
            &card.message,
            s,
            detail,
            width,
            (height - y - px(10.)).max(px(19.)),
        )?;
        line(&body, left, y)?;
    }
    for (offset, txt, fs) in [(1.5 * BUTTON, "•••", 9.0), (0.5 * BUTTON, "×", 18.0)] {
        let mark = gfx.text_brush_sized(txt, s, fs, false, meta)?;
        line(
            &mark,
            w - d - px(offset) - mark.width * 0.5,
            d + px(HEADER * 0.5) - mark.height * 0.5,
        )?;
    }
    // Insert the glyphs last, above the rounded tile and its sheen.
    layers.InsertAtTop(&content)?;
    if motion {
        let ease =
            c.CreateCubicBezierEasingFunction(Vector2::new(0.16, 0.74), Vector2::new(0.2, 1.))?;
        let enter = c.CreateVector3KeyFrameAnimation()?;
        enter.InsertKeyFrame(0., Vector3::new(pad + px(36.), pad, 0.))?;
        enter.InsertKeyFrameWithEasingFunction(1., Vector3::new(pad, pad, 0.), &ease)?;
        enter.SetDuration(TimeSpan {
            Duration: 2_550_000,
        })?;
        surface.StartAnimation(h!("Offset"), &enter)?;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn banner(scale: f32) -> Input {
        let px = |v: f32| (v * scale).round() as i32;
        let margin = px(14.) + px(5.);
        Input {
            width: px(360.) + 2 * margin,
            height: px(104.) + 2 * margin,
            scale,
            pressed: None,
            pending: None,
        }
    }

    #[test]
    fn targets_follow_the_painted_card_and_ignore_its_shadow() {
        for s in [1., 1.25, 1.5, 1.75, 2.] {
            let b = banner(s);
            let px = |v: f32| (v * s).round() as i32;
            let left = px(14.) + px(5.);
            let y = left + px(21.5);
            let right = b.width - left;
            assert_eq!(b.hit(left + px(30.), y), Some(Action::Open));
            assert_eq!(b.hit(right - px(60.), y), Some(Action::Options));
            assert_eq!(b.hit(right - px(20.), y), Some(Action::Dismiss));
            assert_eq!(b.hit(right - px(20.), left + px(55.)), Some(Action::Open));
            assert_eq!(b.hit(px(14.), px(14.)), None);
            assert_eq!(b.hit(b.width - 1, y), None);
            assert_eq!(b.hit(-1, y), None);
        }
    }

    #[test]
    fn only_a_complete_click_on_the_same_target_produces_an_action() {
        let mut b = banner(1.);
        let mut other = banner(1.);
        for x in [80, 319, 359, 398] {
            b.event(WM_MOUSEMOVE, x, 40);
            b.event(WM_LBUTTONUP, x, 40);
            assert_eq!(b.pending, None);
        }
        for (msg, x) in [
            (WM_MOUSEMOVE, 80),
            (WM_MOUSEMOVE, 1),
            (WM_CANCELMODE, 359),
            (WM_CAPTURECHANGED, 359),
            (crate::app::WM_MOUSELEAVE, 359),
        ] {
            b.event(WM_LBUTTONDOWN, 359, 40);
            b.event(msg, x, 40);
            b.event(WM_LBUTTONUP, 359, 40);
            assert_eq!(b.pending, None);
        }
        b.event(WM_LBUTTONDOWN, 359, 40);
        other.event(WM_LBUTTONUP, 359, 40);
        assert_eq!(other.pending, None);
        b.event(WM_LBUTTONUP, 319, 40);
        assert_eq!(b.pending, None);
        for (x, action) in [
            (80, Action::Open),
            (319, Action::Options),
            (359, Action::Dismiss),
        ] {
            b.event(WM_LBUTTONDOWN, x, 40);
            assert_eq!(b.pending, None);
            b.event(WM_MOUSEMOVE, x + 1, 41);
            b.event(WM_LBUTTONUP, x + 1, 41);
            assert_eq!(b.pending.take(), Some(action));
        }
        b.event(WM_RBUTTONDOWN, 359, 40);
        b.event(WM_RBUTTONUP, 359, 40);
        assert_eq!(b.pending, Some(Action::Native));
    }
}
