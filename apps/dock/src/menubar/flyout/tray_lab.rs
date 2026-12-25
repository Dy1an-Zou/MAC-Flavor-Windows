//! Opt-in readback. The separate context probe only invokes a test-owned icon.
use super::*;

#[test]
fn live_tray_buttons_have_distinct_targets_and_real_artwork() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let watch = crate::tray::Watch::new(0, 0).ok_or_else(|| anyhow::anyhow!("tray worker"))?;
    let start = std::time::Instant::now();
    let snapshot = loop {
        let current = watch.snapshot();
        if current.all().iter().any(|v| !v.on_bar) {
            break current;
        }
        anyhow::ensure!(
            start.elapsed().as_secs() < 10,
            "no accessible overflow controls"
        );
        crate::gfx::visual_test::pump();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let total = snapshot.all().len();
    let named = snapshot
        .all()
        .iter()
        .filter(|v| !v.name.is_empty() && v.actionable)
        .count();
    let native = snapshot.native_artwork();
    let pinned = snapshot.icons().len();
    eprintln!(
        "MUELLE_TRAY live={total} overflow={} bar={pinned} named_actions={named} native_png={native}",
        total - pinned
    );
    assert_eq!(total, named);
    assert!(native > 0);
    for light in [false, true] {
        let mut config = look(light);
        config.tray = snapshot.clone();
        let mut f = fixture(Page::Tray);
        f.collapsed.clear();
        f.scale = 2.;
        f.frame = f.layout(&config, 324., 1020., 0.);
        for icon in snapshot.all() {
            assert_eq!(
                f.frame
                    .hits
                    .iter()
                    .filter(|h| h.command == Command::Tray(icon.id))
                    .count(),
                1
            );
        }
        let capture = |f: &mut Flyout, name: &str| -> Result<()> {
            f.draw(&gfx)?;
            let w = (f.frame.w * f.scale).round() as u32;
            let h = (f.frame.h * f.scale).round() as u32;
            let rgba = preview(&gfx, (w, h), f.scale, |canvas| {
                canvas.round(
                    Rect::new(0., 0., f.frame.w, f.frame.h),
                    15.,
                    f.frame.palette.base,
                );
                f.frame.paint(canvas, &f.ui)
            })?;
            if let Some(dir) = std::env::var_os("MUELLE_MENU_PREVIEW") {
                let file = std::fs::File::create(std::path::PathBuf::from(dir).join(name))?;
                let mut enc = png::Encoder::new(file, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()?.write_image_data(&rgba)?;
            }
            Ok(())
        };
        capture(
            &mut f,
            if light {
                "Tray-live-light.png"
            } else {
                "Tray-live-dark.png"
            },
        )?;
        if f.frame.panes[0].max() > 0. {
            let y = f.frame.panes[0].top + 12.;
            assert!(f.frame.tray_wheel(y, -120));
            f.begin_press(Some(&config), 38. * f.scale, y * f.scale);
            let y = f.frame.panes[1].top + 22.;
            let row = f.ui.tray_drag.as_mut().expect("drag from scrolled row");
            assert!(row.moved((210. * f.scale, y * f.scale), (210., y)));
            assert!(matches!(
                f.frame.tray_drop(row),
                Some(Command::Arrange(crate::tray::Arrange::Place {
                    from_bar: false,
                    to_bar: true,
                    ..
                }))
            ));
            capture(
                &mut f,
                if light {
                    "Tray-drag-light.png"
                } else {
                    "Tray-drag-dark.png"
                },
            )?;
            assert_eq!(f.finish_press(None), None);
        }
        // The scroll pane is virtual in hit space: every live icon is
        // reachable, and no off-screen row may intercept another group.
        for (index, hit) in f
            .frame
            .hits
            .iter()
            .enumerate()
            .filter(|(_, h)| matches!(h.command, Command::Tray(_)))
            .map(|(i, h)| (i, h.rect))
            .collect::<Vec<_>>()
        {
            f.frame.reveal(index);
            let pane = f
                .frame
                .panes
                .iter()
                .find(|p| p.hits.contains(&index))
                .unwrap();
            assert_eq!(
                f.frame.at(
                    hit.x + 24.,
                    hit.y + hit.h * 0.5 - pane.offset - f.frame.scroll
                ),
                Some(index)
            );
        }
        f.tray_tools = true;
        f.frame = f.layout(&config, 324., 1020., 0.);
        assert!(
            f.frame
                .hits
                .iter()
                .any(|h| h.command == Command::SyncOverflow)
        );
        assert!(
            f.frame
                .hits
                .iter()
                .any(|h| h.command == Command::Arrange(crate::tray::Arrange::Reset))
        );
        assert_eq!(
            f.frame
                .hits
                .iter()
                .filter(|h| matches!(h.command, Command::Tray(_)))
                .count(),
            total
        );
    }
    Ok(())
}

/// Explicitly enabled only on an interactive desktop. Dispatch to a known
/// test GUID (never to a live user's application), without synthetic input.
#[test]
fn native_context_keeps_the_scrolled_parent() -> Result<()> {
    if std::env::var_os("MUELLE_TRAY_CONTEXT_PROBE").is_none() {
        return Ok(());
    }
    use std::{
        os::windows::process::CommandExt,
        process::{Command as Process, Stdio},
        time::Duration,
    };
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    };
    fn wait(mut ok: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) {
            crate::gfx::visual_test::pump();
            if ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }
    struct Probe {
        process: std::process::Child,
        path: std::path::PathBuf,
        owner: HWND,
    }
    impl Drop for Probe {
        fn drop(&mut self) {
            let mut pid = 0;
            unsafe {
                if !self.owner.is_invalid()
                    && GetWindowThreadProcessId(self.owner, Some(&mut pid)) != 0
                    && pid == self.process.id()
                {
                    let _ = PostMessageW(Some(self.owner), WM_CANCELMODE, WPARAM(0), LPARAM(0));
                    let _ = PostMessageW(Some(self.owner), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            let _ = self.process.wait();
            let _ = std::fs::remove_file(&self.path);
        }
    }
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let path =
        std::env::temp_dir().join(format!("muelle-tray-{:?}.txt", windows::core::GUID::new()?));
    let process = Process::new(std::env::current_exe()?)
        .args([
            "--exact",
            "tray::fixture::native_context_menu_owner_process",
            "--ignored",
            "--test-threads=1",
        ])
        .creation_flags(0x08000000)
        .env("MUELLE_TRAY_MENU_OWNER", &path)
        .env("MUELLE_TRAY_PROBE_BACKGROUND_MENU", "1")
        .stdout(Stdio::null())
        .spawn()?;
    let mut child = Probe {
        process,
        path,
        owner: HWND::default(),
    };
    anyhow::ensure!(
        wait(|| std::fs::read_to_string(&child.path)
            .is_ok_and(|v| v.split_whitespace().count() == 2)),
        "test owner unavailable"
    );
    let info = std::fs::read_to_string(&child.path)?;
    let (id, hwnd) = info
        .split_once(' ')
        .ok_or_else(|| anyhow::anyhow!("owner record"))?;
    let id = id.parse::<u64>()?;
    child.owner = HWND(hwnd.parse::<isize>()? as _);
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(child.owner, Some(&mut pid)) };
    assert!(thread != 0 && pid == child.process.id());
    let watch = crate::tray::Watch::new(0, 0).ok_or_else(|| anyhow::anyhow!("tray worker"))?;
    let mut last = Instant::now();
    let name = "Muelle temporary integration probe";
    anyhow::ensure!(
        wait(|| {
            if last.elapsed() > Duration::from_millis(400) {
                watch.refresh();
                last = Instant::now();
            }
            watch
                .snapshot()
                .all()
                .iter()
                .any(|v| v.id == id && v.actionable && v.name == name)
        }),
        "test icon not accessible"
    );
    let mut v = look(false);
    v.tray = watch.snapshot();
    let mut bar = lab::hidden(&gfx, v)?;
    bar.tray = Some(watch);
    assert!(bar.show_status(&gfx, Action::HiddenIcons, false)?);
    let f = bar.flyout.as_mut().unwrap();
    let idx = f
        .frame
        .hits
        .iter()
        .position(|h| h.command == Command::Tray(id))
        .unwrap();
    f.frame.tray_wheel(f.frame.panes[0].top + 5., -120);
    f.frame.reveal(idx);
    let offsets: Vec<_> = f.frame.panes.iter().map(|p| p.offset).collect();
    let pane = f
        .frame
        .panes
        .iter()
        .find(|p| p.hits.contains(&idx))
        .unwrap();
    let r = f.frame.hits[idx].rect;
    let x = f.x + (r.x + 23.) * f.scale;
    let y = f.y + (r.y + r.h * 0.5 - pane.offset - f.frame.scroll) * f.scale;
    assert_eq!(f.at(x, y), Some(idx));
    assert!(
        bar.tray
            .as_ref()
            .unwrap()
            .snapshot()
            .all()
            .iter()
            .any(|i| i.id == id && i.name == name)
    );
    assert!(bar.status_menu_context(&gfx, x, y)?);
    let menu_open = || {
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetGUIThreadInfo(thread, &mut gui).is_ok() && gui.hwndMenuOwner == child.owner }
    };
    let observed = wait(menu_open);
    let mut status = 0;
    unsafe {
        let _ = SendMessageTimeoutW(
            child.owner,
            WM_APP + 115,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            300,
            Some(&mut status),
        );
    }
    let handoff = unsafe { GetForegroundWindow() == child.owner };
    anyhow::ensure!(
        observed && matches!(status, 2 | 3),
        "native menu absent: callback status {status}, live menu {observed}, foreground {handoff}, dispatch error {}",
        bar.tray.as_ref().unwrap().take_failed()
    );
    for _ in 0..4 {
        bar.music_focus_lost(&gfx)?;
        bar.check_status_pointer(&gfx, x, y)?;
        let f = bar.flyout.as_ref().unwrap();
        assert!(bar.panel_exit.is_none() && f.tray_context.is_some() && menu_open());
        assert_eq!(
            f.frame.panes.iter().map(|p| p.offset).collect::<Vec<_>>(),
            offsets
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    unsafe {
        PostMessageW(Some(child.owner), WM_CANCELMODE, WPARAM(0), LPARAM(0))?;
    }
    assert!(wait(|| !menu_open()));
    bar.check_status_pointer(&gfx, x, y)?;
    assert!(bar.flyout.is_some() && bar.panel_exit.is_none());
    bar.dismiss_island(&gfx)?;
    assert!(bar.flyout.is_none());
    drop(child);
    if let Some(dir) = std::env::var_os("MUELLE_MENU_PREVIEW") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("context-probe.txt"),
            format!(
                "native owner confirmed, callback {status}, foreground {handoff}, parent retained through 4 checks, offsets {offsets:?}, close ok"
            ),
        )?;
    }
    Ok(())
}
