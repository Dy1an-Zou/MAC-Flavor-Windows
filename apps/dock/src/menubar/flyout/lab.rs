//! Exercises the actual MenuBar, Win32 hidden HWND, Composition, display
//! list, menu commands and teardown. No input, real app bars or live actions.
use super::super::*;
use super::{fixture, look};
use anyhow::Context;
use windows::{
    UI::Color,
    Win32::{
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::{GetCurrentProcess, GetProcessHandleCount},
            WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
            },
        },
        UI::WindowsAndMessaging::IsWindowVisible,
    },
};
use windows_numerics::Vector2;

pub(super) struct Queue(windows::System::DispatcherQueueController);
impl Drop for Queue {
    fn drop(&mut self) {
        let _ = self.0.ShutdownQueueAsync();
        crate::gfx::visual_test::pump();
        unsafe { windows::Win32::System::Ole::OleUninitialize() };
    }
}

pub(super) fn queue() -> Result<Queue> {
    let controller = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    Ok(Queue(controller))
}
pub(super) fn hidden(gfx: &Gfx, mut view: Look) -> Result<MenuBar> {
    view.held = None;
    view.panel = None;
    view.widgets.layout.animations = false;
    let mut bar = MenuBar::create_mirror(gfx, view.screen, true, view.widgets)?;
    bar.set_visible(false)?;
    bar.mirror.as_mut().context("test menu bar mirror")?.source = Some(view.clone());
    bar.status = view.status;
    bar.apply_look(gfx, view)?;
    assert!(!bar.visible && !unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    Ok(bar)
}

fn usage() -> Result<(u32, usize)> {
    let mut handles = 0;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    unsafe {
        let process = GetCurrentProcess();
        GetProcessHandleCount(process, &mut handles)?;
        K32GetProcessMemoryInfo(process, (&raw mut counters).cast(), counters.cb).ok()?;
    }
    Ok((handles, counters.PrivateUsage))
}
fn settle(gfx: &Gfx) -> Result<()> {
    let commit = gfx.compositor.RequestCommitAsync()?;
    let start = Instant::now();
    while start.elapsed().as_millis() < 1500
        && commit.Status()? == windows_future::AsyncStatus::Started
    {
        crate::gfx::visual_test::pump();
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    commit.GetResults()?;
    Ok(())
}
const CORE: [Action; 4] = [
    Action::Network,
    Action::Bluetooth,
    Action::Sound,
    Action::QuickSettings,
];

#[test]
fn tray_wheel_move_and_escape_run_on_the_hidden_bar_without_injecting_input() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let (_, mut v) = super::tray_tests::menu(17, 3, 1.5, 720.);
    v.scale = 1.5;
    let mut bar = hidden(&gfx, v)?;
    assert!(bar.show_status(&gfx, Action::HiddenIcons, false)?);
    let f = bar.flyout.as_ref().context("open flyout")?;
    let x = f.x + 25. * f.scale;
    let y = f.y + (f.frame.panes[0].top + 9.) * f.scale;
    let dest = f.y + (f.frame.panes[1].top + 20.) * f.scale;
    assert!(bar.status_wheel(&gfx, x, y, -120)?);
    let f = bar.flyout.as_mut().context("open flyout")?;
    assert_eq!(f.frame.panes[0].offset, 62.);
    f.begin_press(bar.look.as_ref(), x, y);
    assert_eq!(
        f.pressed.as_ref().context("pressed tray entry")?.command,
        Command::Tray(2)
    );
    assert!(bar.status_move(&gfx, x, dest)?);
    let f = bar.flyout.as_ref().context("open flyout")?;
    let drag = f.ui.tray_drag.as_ref().context("tray drag")?;
    assert!(matches!(
        f.frame.tray_drop(drag),
        Some(Command::Arrange(crate::tray::Arrange::Place {
            id: 2,
            to_bar: true,
            ..
        }))
    ));
    bar.status_key(&gfx, 0x1b)?;
    let f = bar.flyout.as_ref().context("open flyout")?;
    assert!(f.ui.tray_drag.is_none() && f.pressed.is_none() && f.feedback.is_none());
    assert_eq!(f.frame.panes[0].offset, 62.);
    assert!(bar.panel_exit.is_none());
    bar.status_key(&gfx, 0x1b)?;
    assert!(bar.flyout.is_none());
    Ok(())
}

#[test]
fn rapid_switching_and_close_are_bound_to_one_hidden_bar() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for (x, y, dpi, width, height) in [
        (-2560, -400, 1.25, 2560, 32),
        (0, 0, 1., 1280, 24),
        (-3840, 120, 2., 3840, 28),
        (1680, -900, 1.5, 1920, 40),
    ] {
        let mut v = look(false);
        v.screen = windows::Win32::Foundation::RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + 1100,
        };
        v.scale = dpi;
        v.widgets.icon_size = 18;
        v.widgets.layout.height = height;
        let mut bar = hidden(&gfx, v)?;
        let expected_height = (f32::from(height) * dpi).round() as i32;
        assert_eq!(bar.bounds.bottom, y + expected_height);
        for a in CORE {
            let (l, r, _) = bar
                .zones
                .iter()
                .copied()
                .find(|(_, _, k)| *k == a)
                .context("button hit box")?;
            let mid = (l + r) / 2.;
            assert_eq!(bar.status_at(mid, 9.), Some(a));
            assert!(bar.show_status(&gfx, a, true)?);
            assert_eq!(bar.panel, Some(Island::Status));
            assert_eq!(bar.held, Some(a));
            assert!(bar.panel_exit.is_none());
            let f = bar.flyout.as_ref().context("open flyout")?;
            assert_eq!(f.owner, a);
            assert!(f.group.is_some() && f.sprite.is_some());
            assert_eq!(
                f.page,
                Page::from_button(a).context("page for this button")?
            );
            assert!(
                (f.y - (expected_height as f32 + (super::super::super::PANEL_GAP * dpi).round()))
                    .abs()
                    <= 1.
            );
            assert!(f.y + f.frame.h * dpi <= 1100.1);
            assert!(f.x >= 0. && f.x + f.frame.w * dpi <= width as f32 + 0.1);
            let half = f.frame.w * dpi * 0.5;
            let margin = (8. * dpi).round();
            let center = mid.clamp(margin + half, width as f32 - margin - half);
            assert!((center - f.x - half).abs() <= 1.);
            assert!(bar.keyboard.is_none());
        }
        bar.show_status(&gfx, Action::QuickSettings, true)?;
        assert!(bar.flyout.is_none() && bar.panel.is_none() && bar.held.is_none());
        assert_eq!(bar.visual_height, expected_height);
        bar.show_status(&gfx, Action::QuickSettings, true)?;
        bar.status_command(&gfx, Command::Push(Page::Sound))?;
        assert_eq!(bar.flyout.as_ref().context("open flyout")?.stack.len(), 1);
        bar.status_event(&gfx, super::super::super::StatusEvent::Key(0x1b))?;
        assert_eq!(
            bar.flyout.as_ref().context("open flyout")?.page,
            Page::Center
        );
        bar.status_event(&gfx, super::super::super::StatusEvent::Key(0x1b))?;
        assert!(bar.flyout.is_none() && bar.panel_span.width() == 0.);
        assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        assert_ne!(unsafe { GetForegroundWindow() }, bar.hwnd);
    }
    Ok(())
}

#[test]
fn verified_radio_moves_the_thumb_and_contrast_disables_glass() -> Result<()> {
    let _queue = queue().context("switch test STA")?;
    let gfx = Gfx::new()?;
    let mut bar = hidden(&gfx, look(false))?;
    bar.show_status(&gfx, Action::Network, true)?;
    let mut popup = fixture(Page::Network);
    popup.motion = Motion::Still;
    bar.flyout = Some(Box::new(popup));
    bar.status_redraw(&gfx).context("bind initial switch")?;
    let f = bar.flyout.as_mut().context("open flyout")?;
    assert!(f.thumb.is_some() && f.ui.separate_thumb.is_some());
    assert!(f.frame.visible_switch().context("visible radio switch")?.1);
    f.bus.data.wifi.as_mut().context("Wi-Fi fixture")?.radio = native::RadioStatus::Off;
    let mut v = bar.look.clone().context("bar appearance")?;
    v.widgets.layout.animations = true;
    let sprite = f.sprite.clone().context("composited radio sprite")?;
    bar.apply_look(&gfx, v.clone())
        .context("update verified state")?;
    let f = bar.flyout.as_ref().context("open flyout")?;
    assert!(f.sprite.as_ref() == Some(&sprite));
    assert!(f.thumb.is_some() && !f.frame.visible_switch().context("visible radio switch")?.1);
    v.contrast = Some([252, 252, 252]);
    bar.apply_look(&gfx, v.clone())
        .context("enable high contrast")?;
    let actual = bar.look.as_ref().context("bar appearance")?;
    assert!(actual.light && !actual.widgets.layout.animations && !actual.glass.is_translucent());
    let f = bar.flyout.as_ref().context("open flyout")?;
    assert!(f.frame.palette.strong && f.thumb.is_none() && f.ui.separate_thumb.is_none());
    v.contrast = None;
    bar.apply_look(&gfx, v).context("restore normal contrast")?;
    assert!(
        !bar.flyout
            .as_ref()
            .context("open flyout")?
            .frame
            .palette
            .strong
    );
    assert!(
        bar.look
            .as_ref()
            .context("bar appearance")?
            .widgets
            .layout
            .animations
    );
    settle(&gfx)
}

#[test]
fn the_other_monitor_retires_its_menu_and_stale_worker_events_are_ignored() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let mut primary = hidden(&gfx, look(false))?;
    let mut other = look(true);
    other.screen.left = 0;
    other.screen.right = 2560;
    other.scale = 1.5;
    primary.mirrors.push(hidden(&gfx, other)?);
    primary.notifications.count = 7;
    primary.notifications.latest_id = 42;
    let first = primary.hwnd.0 as isize;
    let second = primary.mirrors[0].hwnd.0 as isize;
    primary.with_bar(&gfx, first, |bar| {
        bar.show_status(&gfx, Action::Network, true)
    })?;
    primary.with_bar(&gfx, second, |bar| {
        bar.show_status(&gfx, Action::Clock, true)?;
        assert_eq!(bar.flyout.as_ref().context("open flyout")?.count, 7);
        bar.status_command(&gfx, Command::Push(Page::Notifications))
    })?;
    assert_eq!(primary.notifications_seen, 42);
    assert!(primary.flyout.is_none() && primary.panel.is_none());
    primary.with_bar(&gfx, first, |bar| {
        bar.status_event(&gfx, super::super::super::StatusEvent::Changed)
    })?;
    assert_eq!(
        primary.mirrors[0]
            .flyout
            .as_ref()
            .context("open flyout")?
            .page,
        Page::Notifications
    );
    primary.with_bar(&gfx, first, |bar| {
        bar.show_status(&gfx, Action::Sound, true)
    })?;
    assert!(primary.mirrors[0].flyout.is_none());
    assert_eq!(primary.held, Some(Action::Sound));
    Ok(())
}

/// Opt in only on the machine being validated. No wireless discovery,
/// SSIDs, permission requests, notification content, changes or UI input.
/// Exercise the same workers and receipt channel as an actual open window.
#[test]
fn passive_device_readback_on_hidden_hwnd() -> Result<()> {
    if std::env::var_os("MUELLE_MENU_READBACK").is_none() {
        return Ok(());
    }
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let bar = hidden(&gfx, look(false))?;
    let mut bus = Bus::new(bar.hwnd.0 as isize);
    let start = Instant::now();
    let reads = [
        (Source::Network, false),
        (Source::Wifi, false),
        (Source::Audio, true),
        (Source::Display, false),
        (Source::Power, false),
        (Source::Bluetooth, true),
        (Source::Input, false),
    ];
    for (source, detail) in reads {
        bus.read(source, detail);
    }
    while reads.iter().any(|(source, _)| bus.loading(*source)) {
        crate::gfx::visual_test::pump();
        for (source, change, error) in bus.drain() {
            assert!(change.is_none());
            eprintln!(
                "MUELLE_READ source={source:?} ms={} error={error:?}",
                start.elapsed().as_millis()
            );
        }
        anyhow::ensure!(start.elapsed().as_secs() < 30, "device read timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let d = &bus.data;
    if let Some(a) = &d.audio {
        eprintln!(
            "MUELLE_AUDIO outputs={} inputs={} mixer={:?} default_outputs={} default_inputs={} input_level={}",
            a.outputs.len(),
            a.inputs.len(),
            a.sessions.as_ref().map(Vec::len),
            a.outputs.iter().filter(|v| v.default).count(),
            a.inputs.iter().filter(|v| v.default).count(),
            a.input.is_some()
        );
        assert!(a.input.as_ref().is_none_or(|v| v.percent <= 100));
    }
    if let Some(bt) = &d.bluetooth {
        eprintln!(
            "MUELLE_BT radio={:?} paired={} connected={} charge={} access={:?}",
            bt.radio,
            bt.devices.len(),
            bt.devices
                .iter()
                .filter(|d| d.connected == Some(true))
                .count(),
            bt.devices.iter().filter(|d| d.percent.is_some()).count(),
            bt.error
        );
        assert!(
            bt.devices
                .iter()
                .all(|d| d.paired && d.percent.is_none_or(|p| p <= 100))
        );
    }
    if let Some(v) = &d.displays {
        eprintln!(
            "MUELLE_SCREENS count={} brightness={} hdr_status={} hdr_control={}",
            v.len(),
            v.iter().filter(|d| d.brightness.is_some()).count(),
            v.iter().filter(|d| d.hdr.is_some()).count(),
            v.iter().filter(|d| d.can_hdr).count()
        );
    }
    eprintln!(
        "MUELLE_STATE wifi={:?} ethernet={:?} battery={:?} layouts={:?} errors={:?}",
        d.wifi.as_ref().map(|v| v.radio),
        d.network
            .as_ref()
            .and_then(|v| v.adapters.as_ref().ok())
            .map(|rows| rows.iter().filter(|a| a.up && a.wired).count()),
        d.power.as_ref().map(|v| v.percent.is_some()),
        d.inputs.as_ref().map(Vec::len),
        d.errors
    );
    assert!(d.nearby.is_none() && d.inbox.is_none());
    assert!(d.audio.is_some() || d.network.is_some() || d.displays.is_some());
    let before = Instant::now();
    let cached = std::thread::spawn(crate::accessories::paired_sample)
        .join()
        .map_err(|_| anyhow::anyhow!("paired sample worker"))??;
    let paired = cached.paired.as_ref().map(Vec::len);
    eprintln!(
        "MUELLE_AEP endpoints={paired:?} watcher_ms={}",
        before.elapsed().as_millis()
    );
    if paired.is_some() {
        let before = Instant::now();
        bus.accessories = Some(Arc::new(cached));
        bus.read(Source::Bluetooth, true);
        while bus.loading(Source::Bluetooth) {
            bus.drain();
            anyhow::ensure!(before.elapsed().as_secs() < 10, "cached radio readback");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let radio = bus.data.bluetooth.as_ref().context("Bluetooth readback")?;
        eprintln!(
            "MUELLE_PAIRED menu_ms={} devices={} connected={} audio_actions={} error={:?}",
            before.elapsed().as_millis(),
            radio.devices.len(),
            radio
                .devices
                .iter()
                .filter(|d| d.connected == Some(true))
                .count(),
            radio
                .devices
                .iter()
                .filter(|d| d.audio_action.is_some())
                .count(),
            radio.error
        );
        assert!(radio.error.is_none());
    }
    Ok(())
}

#[test]
fn measure_repeated_open_switch_and_release() -> Result<()> {
    if std::env::var_os("MUELLE_MEASURE_MENUS").is_none() {
        return Ok(());
    }
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let mut bar = hidden(&gfx, look(false))?;
    for batch in 0..=4 {
        let mut times = [const { Vec::<u128>::new() }; 4];
        for _ in 0..24 {
            for (i, a) in CORE.into_iter().enumerate() {
                let start = Instant::now();
                bar.show_status(&gfx, a, true)?;
                times[i].push(start.elapsed().as_micros());
                crate::gfx::visual_test::pump();
                assert_eq!(bar.flyout.as_ref().context("open flyout")?.owner, a);
            }
            bar.dismiss_island(&gfx)?;
            crate::gfx::visual_test::pump();
            assert!(bar.flyout.is_none() && bar.panel_visual.is_none() && bar.keyboard.is_none());
            assert!(bar.panel_exit.is_none() && bar.panel_span.width() == 0.);
        }
        settle(&gfx)?;
        for _ in 0..10 {
            crate::gfx::visual_test::pump();
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        settle(&gfx)?;
        let (handles, private) = usage()?;
        eprintln!(
            "MUELLE_MENU batch={batch} opens=96 handles={handles} private={private} us={times:?}"
        );
    }
    Ok(())
}

#[test]
fn compositor_images_show_the_actual_anchor_and_selection() -> Result<()> {
    let Some(dest) = std::env::var_os("MUELLE_MENU_COMPOSITION") else {
        return Ok(());
    };
    let output = std::path::PathBuf::from(dest);
    std::fs::create_dir_all(&output)?;
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for light in [false, true] {
        let mut v = look(light);
        v.screen.left = -2040;
        v.screen.top = -160;
        v.screen.bottom = 1040;
        v.scale = 1.5;
        v.widgets.icon_size = 18;
        v.glass = muelle_config::Glass::Translucent;
        let mut bar = hidden(&gfx, v)?;
        for a in CORE {
            bar.show_status(&gfx, a, true)?;
            let page = Page::from_button(a).context("page for this button")?;
            let mut f = fixture(page);
            f.owner = a;
            f.motion = Motion::Still;
            // Show both hardware paths. The light fixture has an adjustable
            // screen. The dark fixture represents a wired desktop.
            if page == Page::Center {
                let d = f
                    .bus
                    .data
                    .displays
                    .as_mut()
                    .and_then(|displays| displays.first_mut())
                    .context("missing display")?;
                d.screen = bar.look.as_ref().context("bar appearance")?.screen;
                if !light {
                    d.brightness = None;
                    f.bus.data.wifi.as_mut().context("Wi-Fi fixture")?.radio =
                        native::RadioStatus::Missing;
                }
            }
            bar.flyout = Some(Box::new(f));
            bar.status_redraw(&gfx)?;
            // Only the synthetic visual is detached, never the desktop.
            let content = bar.surface.Children()?.First()?.Current()?;
            bar.surface.Children()?.Remove(&content)?;
            let c = &gfx.compositor;
            let scene = c.CreateContainerVisual()?;
            let size = Vector2::new(2040., bar.visual_height as f32 + 25.);
            scene.SetSize(size)?;
            let back = c.CreateSpriteVisual()?;
            let fill = c.CreateLinearGradientBrush()?;
            let colors = if light {
                [(170, 185, 202), (230, 236, 245), (162, 178, 196)]
            } else {
                [(59, 72, 96), (39, 48, 76), (21, 28, 42)]
            };
            for (i, (r, g, b)) in colors.into_iter().enumerate() {
                fill.ColorStops()?
                    .Append(&c.CreateColorGradientStopWithOffsetAndColor(
                        i as f32 / 2.,
                        Color {
                            A: 255,
                            R: r,
                            G: g,
                            B: b,
                        },
                    )?)?;
            }
            back.SetSize(size)?;
            back.SetBrush(&fill)?;
            scene.Children()?.InsertAtTop(&back)?;
            scene.Children()?.InsertAtTop(&content)?;
            settle(&gfx)?;
            let (w, h, rgba) = crate::gfx::visual_test::pixels(&gfx, &scene)?;
            assert_eq!(w, 2040);
            assert!(
                rgba.chunks_exact(4).filter(|p| p[3] > 230).count() > w as usize * h as usize / 2
            );
            let file = std::fs::File::create(output.join(format!(
                "Bar-{page:?}-{}.png",
                if light { "light" } else { "dark" }
            )))?;
            let mut png = png::Encoder::new(file, w, h);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()?.write_image_data(&rgba)?;
            // This background is constant vertically. Compare against the
            // same column below the shadow, independently of desktop colour.
            if light && page == Page::Network {
                let menu = bar.flyout.as_ref().context("open flyout")?;
                let bottom = (menu.y + menu.frame.h * menu.scale).round() as u32;
                let x = (menu.x + menu.frame.w * menu.scale / 2.).round() as u32;
                let channel = |y: u32| rgba[((y * w + x) * 4) as usize];
                let edge = channel(bottom + 3);
                let base = channel(h - 2);
                eprintln!("MUELLE_SHADOW bottom={bottom} edge={edge} background={base}");
                assert!(
                    i16::from(base) - i16::from(edge) > 5,
                    "missing shadow at bottom edge"
                );
            }
            scene.Children()?.Remove(&content)?;
            bar.surface.Children()?.InsertAtTop(&content)?;
        }
    }
    Ok(())
}
