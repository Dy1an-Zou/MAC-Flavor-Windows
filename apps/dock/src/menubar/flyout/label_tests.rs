//! STA-only fixtures. No ShowWindow, desktop capture, input injection,
//! focus changes or system actions. Each side has its own real hidden HWND.
use super::super::{Action, Motion, Page};
use super::{
    fixture,
    lab::{hidden, queue},
    look,
};
use crate::{
    gfx::Gfx,
    menubar::{Look, MenuBar, input_feed::UNKNOWN, window::hit_zones},
};
use anyhow::{Context, Result};
use windows::{
    UI::Composition::SpriteVisual,
    Win32::UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::IsWindowVisible},
    core::Interface,
};
use windows_numerics::{Vector2, Vector3};

fn sta(test: fn() -> Result<()>) -> Result<()> {
    // A prior compositor fixture may still be shutting down its dispatcher.
    std::thread::Builder::new()
        .name("mfw4-hidden".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(test)?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn plan() -> Look {
    let mut v = look(false);
    v.track = None;
    v.widgets.island = false;
    v.widgets.layout.labels = true;
    v.widgets.layout.animations = false;
    v.widgets.notifications = false;
    v.widgets.icon_size = 15;
    v.widgets.clock_size = 13;
    v.glass = muelle_config::Glass::Solid;
    v.input = Some("ZH:A".into());
    v.tray = Default::default();
    v.accessories = [None; 3];
    v
}

// Group by actual DirectWrite pixel width. A different installed system
// font must not accidentally turn a constant-width trial into a resize.
fn stamps(gfx: &Gfx, count: usize) -> Result<Vec<String>> {
    let mut widths = std::collections::BTreeMap::<u32, Vec<String>>::new();
    for second in 0..86400 {
        let label = format!(
            "{:02}:{:02}:{:02}",
            second / 3600,
            second / 60 % 60,
            second % 60
        );
        let width = gfx
            .text_brush(&label, 1., false, crate::gfx::Ink::Light)?
            .width as u32;
        let slot = widths.entry(width).or_default();
        slot.push(label);
        if slot.len() == count {
            return Ok(std::mem::take(slot));
        }
        if second % 100 == 0 {
            crate::gfx::visual_test::pump();
        }
    }
    anyhow::bail!("insufficient distinct constant-width clock readings")
}

// The native bar has no custom UIA provider. Ask Windows for its existing
// client MSAA contract rather than deriving accessibility from hit zones.
fn accessible(bar: &MenuBar) -> Result<(i32, Option<String>, i32, i32)> {
    use windows::Win32::{
        System::Variant::VARIANT,
        UI::{
            Accessibility::{AccessibleObjectFromWindow, IAccessible},
            WindowsAndMessaging::{CHILDID_SELF, OBJID_CLIENT},
        },
    };
    let mut raw = std::ptr::null_mut();
    // SAFETY: The fixture owns this HWND and its STA, and from_raw takes
    // exactly one successful IAccessible reference.
    unsafe {
        AccessibleObjectFromWindow(bar.hwnd, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw)?;
        anyhow::ensure!(!raw.is_null());
        let obj = IAccessible::from_raw(raw);
        let this = VARIANT::from(CHILDID_SELF as i32);
        Ok((
            obj.accChildCount()?,
            obj.get_accName(&this).ok().map(|s| s.to_string()),
            i32::try_from(&obj.get_accRole(&this)?)?,
            i32::try_from(&obj.get_accState(&this)?)?,
        ))
    }
}

fn verify_bar(bar: &MenuBar, expected: &Look, reference: &MenuBar) -> Result<()> {
    let actual = bar.look.as_ref().context("missing committed look")?;
    assert_eq!(actual.clock, expected.clock);
    assert_eq!(actual.input, expected.input);
    assert_eq!(bar.zones, reference.zones);
    assert_eq!(accessible(bar)?, accessible(reference)?);
    assert_eq!(bar.heading_hits, reference.heading_hits);
    assert_eq!(bar.bounds, reference.bounds);
    assert_eq!(bar.status_pressed, reference.status_pressed);
    assert_eq!(bar.held, reference.held);
    assert_eq!(bar.keyboard.is_some(), reference.keyboard.is_some());
    assert_eq!(bar.status_focus(), reference.status_focus());
    assert_eq!(bar.status_high_contrast(), reference.status_high_contrast());
    assert_eq!(
        actual.contrast,
        reference.look.as_ref().context("reference look")?.contrast
    );
    assert_eq!(
        actual.library_search_focused,
        expected.library_search_focused
    );
    let hits = hit_zones(bar.hwnd.0 as isize);
    let other = hit_zones(reference.hwnd.0 as isize);
    assert_eq!(
        (hits.bar_top, hits.bar_bottom, hits.panel, hits.panel_bottom),
        (
            other.bar_top,
            other.bar_bottom,
            other.panel,
            other.panel_bottom
        )
    );
    for &(l, r, action) in &bar.zones {
        let mid = (l + r) / 2.;
        assert_eq!(bar.status_at(mid, 9.), Some(action));
        for x in [l - 0.25, l, mid, r - 0.25, r] {
            for y in [-1., 0., 9., (bar.bounds.bottom - bar.bounds.top) as f32] {
                assert_eq!(bar.status_at(x, y), reference.status_at(x, y));
                let sx = bar.bounds.left + x as i32;
                let sy = bar.bounds.top + y as i32;
                assert_eq!(hits.passes(sx, sy), other.passes(sx, sy));
            }
        }
    }
    if let Some(p) = &bar.flyout {
        let q = reference.flyout.as_ref().context("reference popup")?;
        assert_eq!(p.frame.palette.strong, q.frame.palette.strong);
        assert_eq!(p.frame.hits, q.frame.hits);
        assert_eq!(p.ui.focus, q.ui.focus);
    }
    // SAFETY: Read visibility and calling thread's focus only.
    assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    Ok(())
}

fn labels(bar: &MenuBar) -> Result<(&SpriteVisual, &SpriteVisual)> {
    Ok((
        bar.labels.clock.as_ref().context("clock sprite")?,
        bar.labels.input.as_ref().context("IME sprite")?,
    ))
}

fn pair_pixels(gfx: &Gfx, left: &MenuBar, right: &MenuBar) -> Result<Vec<u8>> {
    let scene = gfx.compositor.CreateContainerVisual()?;
    let w = (left.bounds.right - left.bounds.left) as f32;
    let h = (left.bounds.bottom - left.bounds.top) as f32;
    scene.SetSize(Vector2::new(w, 2. * h))?;
    let children = scene.Children()?;
    let a = left.surface.Children()?.First()?.Current()?;
    let b = right.surface.Children()?.First()?.Current()?;
    left.surface.Children()?.Remove(&a)?;
    right.surface.Children()?.Remove(&b)?;
    b.SetOffset(Vector3::new(0., h, 0.))?;
    children.InsertAtTop(&a)?;
    children.InsertAtTop(&b)?;
    let (width, height, mut rgba) = crate::gfx::visual_test::pixels(gfx, &scene)?;
    children.RemoveAll()?;
    b.SetOffset(Vector3::new(0., 0., 0.))?;
    left.surface.Children()?.InsertAtTop(&a)?;
    right.surface.Children()?.InsertAtTop(&b)?;
    assert_eq!((width, height), (w as u32, (2. * h) as u32));
    let half = rgba.len() / 2;
    anyhow::ensure!(rgba[..half] == rgba[half..], "full and local pixels differ");
    rgba.truncate(half);
    anyhow::ensure!(rgba.chunks_exact(4).any(|p| p[3] > 128), "empty frame");
    Ok(rgba)
}

#[test]
fn mfw4_slow_hidden_window_marker_hit_and_sample_ready_p95() -> Result<()> {
    sta(slow_queue)
}

fn slow_queue() -> Result<()> {
    use std::cell::RefCell;
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let mut initial = plan();
    initial.input = Some(UNKNOWN.into());
    let bar = RefCell::new(hidden(&gfx, initial)?);
    let hwnd = bar.borrow().hwnd;
    let (l, r, _) = bar
        .borrow()
        .zones
        .iter()
        .copied()
        .find(|z| z.2 == Action::Clock)
        .context("clock zone")?;
    crate::menubar::input_feed::slow::compare(
        hwnd,
        || {
            anyhow::ensure!(bar.borrow().status_at((l + r) / 2., 9.) == Some(Action::Clock));
            Ok(())
        },
        |input| {
            let mut bar = bar.borrow_mut();
            let mut view = bar.look.clone().context("probe view")?;
            view.input = input;
            bar.apply_look(&gfx, view)
        },
    )
}

fn replay(capture: bool) -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let mut times = stamps(&gfx, 1001)?.into_iter();
    let mut v = plan();
    v.clock = times.next().context("first clock")?;
    v.contrast = Some([24, 24, 24]);
    let mut full = hidden(&gfx, v.clone())?;
    let mut local = hidden(&gfx, v)?;
    full.labels.force_full = true;
    local.labels.force_full = false;
    let mut view = local.look.clone().context("initial frame")?;
    let original_clock = labels(&local)?.0.clone();
    let original_input = labels(&local)?.1.clone();
    let before = (
        local.metrics.full,
        local.metrics.requests,
        local.metrics.local,
        full.metrics.full,
    );
    let focus = unsafe { GetFocus() };
    let mut previous = Vec::new();
    let mut changed_roots = [0usize; 2];
    for (n, time) in times.enumerate() {
        let old = local.surface.Children()?.First()?.Current()?;
        let baseline = full.surface.Children()?.First()?.Current()?;
        let (clock, input) = labels(&local)?;
        let (old_clock, old_input) = (clock.Brush()?, input.Brush()?);
        view.clock = time;
        view.input = Some(if n % 2 == 0 { "ZH:中" } else { "ZH:A" }.into());
        // Alternate order to avoid bias from always doing baseline work first.
        if n % 2 == 0 {
            full.apply_look(&gfx, view.clone())?;
        }
        local.apply_look(&gfx, view.clone())?;
        if n % 2 != 0 {
            full.apply_look(&gfx, view.clone())?;
        }
        changed_roots[0] += usize::from(baseline != full.surface.Children()?.First()?.Current()?);
        changed_roots[1] += usize::from(old != local.surface.Children()?.First()?.Current()?);
        let (clock, input) = labels(&local)?;
        assert_ne!(clock.Brush()?, old_clock);
        assert_ne!(input.Brush()?, old_input);
        assert_eq!(clock.Size()?, original_clock.Size()?);
        assert_eq!(input.Size()?, original_input.Size()?);
        assert_eq!(clock.Offset()?, labels(&full)?.0.Offset()?);
        assert_eq!(input.Offset()?, labels(&full)?.1.Offset()?);
        verify_bar(&local, &view, &full)?;
        assert_eq!(unsafe { GetFocus() }, focus);
        if capture {
            let frame = pair_pixels(&gfx, &full, &local).with_context(|| format!("frame {n}"))?;
            anyhow::ensure!(frame != previous, "unchanged visible frame {n}");
            previous = frame;
        } else if n % 25 == 0 {
            crate::gfx::visual_test::pump();
        }
    }
    let requests = local.metrics.requests - before.1;
    let replaced = local.metrics.full - before.0;
    let baseline = full.metrics.full - before.3;
    let patched = local.metrics.local - before.2;
    eprintln!(
        "MFW4 pixel_check={capture} requests={requests} baseline_full={baseline} local={patched} full={replaced} root_changes={changed_roots:?}"
    );
    assert_eq!((requests, baseline), (1000, 1000));
    assert_eq!(changed_roots, [baseline as usize, replaced as usize]);
    assert!(replaced <= 10 && patched + replaced == 1000);
    gfx.check_device()
}

#[test]
fn mfw4_equal_width_1000_hidden_bar_updates_match_forced_full() -> Result<()> {
    sta(|| replay(false))
}

#[test]
#[ignore = "1000 paired in-memory GraphicsCaptureItem snapshots of the two detached test visuals"]
fn mfw4_visible_pixels_1000_hidden_bar_updates_match_forced_full() -> Result<()> {
    sta(|| replay(true))
}

#[test]
fn mfw4_independent_sprites_unknown_guard_and_relayout_on_two_hidden_displays() -> Result<()> {
    sta(display_cases)
}

fn display_cases() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for (left, scale) in [(-2560, 1.), (0, 1.5)] {
        let mut v = plan();
        v.scale = scale;
        v.screen.left = left;
        v.screen.right = left + 2560;
        v.clock = "12:00:00".into();
        v.material = muelle_config::Material::LiquidGlass;
        v.glass = muelle_config::Glass::Blurred;
        v.widgets.layout.opacity = Some(70);
        let mut bar = hidden(&gfx, v)?;
        bar.labels.force_full = false;
        let mut view = bar.look.clone().context("initial view")?;
        let (l, r, _) = bar
            .zones
            .iter()
            .copied()
            .find(|z| z.2 == Action::InputLanguage)
            .context("input zone")?;
        let root = bar.surface.Children()?.First()?.Current()?;
        let (clock, badge) = labels(&bar)?;
        let (clock, badge) = (clock.Brush()?, badge.Brush()?);
        view.input = Some(UNKNOWN.into());
        bar.apply_look(&gfx, view.clone())?;
        assert_eq!(bar.status_at((l + r) / 2., 9.), None);
        // The inert path must return before Win32 capture or input is touched.
        assert!(bar.press_status(&gfx, (l + r) / 2., 9.)?);
        assert!(bar.pending_input_press && bar.status_pressed.is_none());
        assert!(bar.show_status(&gfx, Action::InputLanguage, false)? && bar.flyout.is_none());
        assert_eq!(labels(&bar)?.0.Brush()?, clock);
        assert_ne!(labels(&bar)?.1.Brush()?, badge);
        view.input = Some("JA:あ".into());
        bar.apply_look(&gfx, view.clone())?;
        assert_eq!(bar.status_at((l + r) / 2., 9.), Some(Action::InputLanguage));
        assert!(bar.release_status(&gfx, Some(((l + r) / 2., 9.)))?);
        assert!(bar.flyout.is_none());
        let badge = labels(&bar)?.1.Brush()?;
        let shadow: windows::UI::Composition::DropShadow = labels(&bar)?.1.Shadow()?.cast()?;
        assert_eq!(shadow.Mask()?, badge);
        assert_eq!(root, bar.surface.Children()?.First()?.Current()?);
        view.unread_notifications = true;
        bar.apply_look(&gfx, view.clone())?;
        assert_eq!(root, bar.surface.Children()?.First()?.Current()?);
        assert_eq!(labels(&bar)?.1.Brush()?, badge);
        // The live sprite is no longer retained, as after resource loss.
        bar.labels.input = None;
        view.input = Some("JA:A".into());
        bar.apply_look(&gfx, view.clone())?;
        assert_ne!(root, bar.surface.Children()?.First()?.Current()?);
        assert!(bar.labels.input.is_some());
        for change in 0..7 {
            let previous = bar.surface.Children()?.First()?.Current()?;
            match change {
                0 => view.clock = "Wednesday September 30 23:59:59".into(),
                1 => view.scale += 0.25,
                2 => view.light = !view.light,
                3 => view.contrast = Some([250, 250, 250]),
                4 => view.global_marked = Some(1),
                5 => view.input = None,
                _ => view.screen.right -= 400,
            }
            bar.apply_look(&gfx, view.clone())?;
            assert_ne!(
                previous,
                bar.surface.Children()?.First()?.Current()?,
                "fallback {change}"
            );
        }
        assert!(bar.labels.input.is_none());
        assert!(!bar.input_timer_active);
        view.widgets.layout = (&muelle_config::MenuBarLayout {
            hidden: vec!["clock".into(), "input".into()],
            ..Default::default()
        })
            .into();
        bar.apply_look(&gfx, view.clone())?;
        let root = bar.surface.Children()?.First()?.Current()?;
        view.clock = "11:53".into();
        view.input = Some("KO:한".into());
        bar.apply_look(&gfx, view.clone())?;
        assert_eq!(root, bar.surface.Children()?.First()?.Current()?);
        assert!(bar.labels.clock.is_none() && bar.labels.input.is_none());
    }
    gfx.check_device()
}

#[test]
fn mfw4_nonempty_keyboard_navigation_and_high_contrast_hit_targets_survive_clock_updates()
-> Result<()> {
    sta(popup_focus)
}

fn popup_focus() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let mut view = plan();
    view.contrast = Some([22, 22, 22]);
    view.clock = "12:00:00".into();
    let mut local = hidden(&gfx, view.clone())?;
    let mut full = hidden(&gfx, view)?;
    for bar in [&mut local, &mut full] {
        bar.show_status(&gfx, Action::Network, true)?;
        let mut popup = fixture(Page::Network);
        popup.motion = Motion::Still;
        bar.flyout = Some(Box::new(popup));
        bar.status_redraw(&gfx)?;
        let p = bar.flyout.as_mut().context("network fixture")?;
        p.step(1);
        assert!(p.ui.focus.is_some());
        bar.status_redraw(&gfx)?;
    }
    local.labels.force_full = false;
    full.labels.force_full = true;
    let mut v = local.look.clone().context("popup look")?;
    let input = labels(&local)?.1.Brush()?;
    let prior = local.status_focus();
    v.clock = "12:00:01".into();
    local.apply_look(&gfx, v.clone())?;
    full.apply_look(&gfx, v.clone())?;
    verify_bar(&local, &v, &full)?;
    assert_eq!(local.status_focus(), prior);
    assert_eq!(labels(&local)?.1.Brush()?, input);
    assert!(
        local
            .flyout
            .as_ref()
            .context("network page")?
            .frame
            .palette
            .strong
    );
    Ok(())
}
