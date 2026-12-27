//! A nonactivating preview aligned to the measured Windows action targets.
//! The native HWND takes over on approach. Never pass a fast tap through
//! to the unrelated desktop underneath.
use super::{HWND, visible::Card};
use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    menubar::paint::{add_rounded_box, add_visual, rgba},
};
use anyhow::Result;
use muelle_shell::icons::IconImage;
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{ContainerVisual, Desktop::DesktopWindowTarget},
    },
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

const INSET: f32 = 5.;
const PAD: f32 = 14.;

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
    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATEANDEAT as isize),
        WM_MOUSEMOVE | WM_POINTERENTER | WM_LBUTTONDOWN => {
            // A quick pointer jump can beat the approach timer. Wake the UI
            // thread and yield to the real notification, never replay clicks.
            let input = crate::app::lifecycle::main_window();
            if !input.is_invalid() {
                // SAFETY: Post only our existing, idempotent banner timer.
                unsafe {
                    let _ = PostMessageW(Some(input), WM_TIMER, WPARAM(super::TIMER), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        // SAFETY: All messages retain their original window parameters.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

impl Overlay {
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
        // input target, no owner transfer and no changes to the source's chrome.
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
    let rad = px(21.);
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
    for (offset, txt, fs) in [(60., "•••", 9.0), (20., "×", 18.0)] {
        let mark = gfx.text_brush_sized(txt, s, fs, false, meta)?;
        line(
            &mark,
            w - d - px(offset) - mark.width * 0.5,
            d + px(21.5) - mark.height * 0.5,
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
