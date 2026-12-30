use super::*;
use crate::gfx::{Gfx, visual_test};
use anyhow::{Context, ensure};
use windows::{
    Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{FindWindowExW, WindowFromPoint},
    },
    core::w,
};

#[test]
fn frame_uses_its_own_display_and_counts_the_top_bar_once() {
    let mut m = Monitor {
        screen: RECT {
            left: -3840,
            top: -200,
            right: 0,
            bottom: 1960,
        },
        work_left: -3840,
        work_right: 0,
        work_top: -200,
        work_bottom: 1864,
        scale: 2.,
    };
    let r = RECT {
        left: -792,
        top: 1560,
        right: 0,
        bottom: 1864,
    };
    assert_eq!(position(&m, r, true), Some(POINT { x: -792, y: -172 }));
    assert_eq!(position(&m, r, false), Some(POINT { x: -792, y: -200 }));
    m.work_top += 56;
    assert_eq!(position(&m, r, true), Some(POINT { x: -792, y: -172 }));
    assert!(position(&m, m.screen, true).is_none());
    assert!(position(&m, RECT { top: r.bottom, ..r }, true).is_none());
}
#[test]
fn rejects_lookalikes_partial_slide_and_unrelated_views() {
    let sys = Path::new(r"C:\Windows");
    assert!(shell_binary(
        r"C:\WINDOWS\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe",
        sys
    ));
    assert!(!shell_binary(
        r"C:\Users\Public\ShellExperienceHost.exe",
        sys
    ));
    assert!(!shell_binary(
        r"C:\WINDOWS\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe.old",
        sys
    ));
    let mut c = fixture();
    let r = RECT {
        left: 0,
        right: 792,
        top: 0,
        bottom: 304,
    };
    assert!(c.fits(r, 2.));
    c.rect.left += 84;
    assert!(!c.fits(r, 2.));
    c = fixture();
    c.sender.clear();
    assert!(!c.fits(r, 2.));
}
#[test]
fn approach_hover_and_leave_keep_the_skin_unless_native_access_is_needed() {
    for (x, y) in [
        (-885, 28),
        (-884, 28),
        (32, 60),
        (400, 150),
        (720, 104),
        (720, 104),
        (640, 104),
        (760, 278),
        (880, 380),
    ] {
        let pt = Some(POINT { x, y });
        assert!(!handoff::native_for(false, pt, false));
        assert!(handoff::native_for(true, pt, false));
        assert!(handoff::native_for(false, pt, true));
    }
    assert!(handoff::native_for(false, None, false));
}

fn fixture() -> visible::Card {
    visible::Card {
        rect: RECT {
            left: 32,
            top: 60,
            right: 760,
            bottom: 278,
        },
        sender: "MAC-Flavor Windows".into(),
        title: "通知预览 · MAC-Flavor".into(),
        message: "一封来自花田的消息。这是一条无声的样例通知。".into(),
    }
}

#[test]
#[ignore = "Renders fixture data only. No capture of any desktop or window."]
fn banner_pixels() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let save = |name: &str, w, h, bytes: &[u8]| -> Result<()> {
        if let Some(dir) = std::env::var_os("MAC_FLAVOR_FIXTURES") {
            let mut png =
                png::Encoder::new(std::fs::File::create(Path::new(&dir).join(name))?, w, h);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()?.write_image_data(bytes)?;
        }
        Ok(())
    };
    for light in [true, false] {
        let card = fixture();
        let visual = skin::art(&gfx, &card, None, 2., light, false, false)?;
        let (w, h, rgba) = visual_test::pixels(&gfx, &visual)?;
        ensure!(
            w >= 748 && h >= 232 && rgba.chunks_exact(4).filter(|b| b[3] > 240).count() > 116000
        );
        save(
            if light {
                "banner-light.png"
            } else {
                "banner-dark.png"
            },
            w,
            h,
            &rgba,
        )?;
    }
    for (dpi, h, body) in [
        (100, 86, true),
        (125, 96, false),
        (150, 109, true),
        (175, 146, true),
    ] {
        let s = dpi as f32 / 100.;
        let px = |v: f32| (v * s).round() as i32;
        let mut card = fixture();
        card.rect = RECT {
            left: 0,
            top: 0,
            right: px(364.),
            bottom: px(h as f32),
        };
        card.sender = "MAC-Flavor Windows · 右上角通知与键盘快捷键".into();
        card.title = "工作进度 · 来自花田的小蜜蜂有一条新消息，飞回宿舍了".into();
        card.message = if body {
            "今天的花蜜已收好，路过了向日葵花田和远处的风车，准备回宿舍休息。".repeat(3)
        } else {
            String::new()
        };
        let visual = skin::art(&gfx, &card, None, s, dpi % 50 == 0, false, false)?;
        let (w, h, rgba) = visual_test::pixels(&gfx, &visual)?;
        let inset = px(14.) + px(5.);
        ensure!(
            w as i32 == card.rect.right + 2 * inset && h as i32 == card.rect.bottom + 2 * inset
        );
        for corner in [0, w - 1, w * (h - 1), w * h - 1] {
            ensure!(
                rgba[corner as usize * 4 + 3] < 32,
                "opaque corner at {dpi}%"
            );
        }
        save(&format!("type-{dpi}.png"), w, h, &rgba)?;
    }
    Ok(())
}

#[test]
fn layout_change_is_limited_to_the_observed_unlocked_toast() {
    let tracked = HWND(1234usize as _);
    let another = HWND(1236usize as _);
    HOST.set(tracked.0 as isize);
    assert!(!observe(EVENT_OBJECT_LOCATIONCHANGE, another));
    assert!(observe(EVENT_OBJECT_LOCATIONCHANGE, tracked));
    assert!(!observe(EVENT_OBJECT_CLOAKED, another));
    assert!(observe(EVENT_OBJECT_CLOAKED, tracked));
    assert!(!observe(EVENT_OBJECT_LOCATIONCHANGE, tracked));
    HOST.set(tracked.0 as isize);
    session_locked(true);
    assert!(!observe(EVENT_OBJECT_LOCATIONCHANGE, tracked));
    session_locked(false);
    assert!(!observe(EVENT_OBJECT_LOCATIONCHANGE, tracked));
}

thread_local! {
    static READY_ON: std::cell::Cell<u32>= const{std::cell::Cell::new(0)};
}
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
struct SampleEvents(HWINEVENTHOOK);
impl Drop for SampleEvents {
    fn drop(&mut self) {
        // SAFETY: the test installed this hook on the current thread.
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}
unsafe extern "system" fn sample_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object == 0
        && child == 0
        && observe(event, hwnd)
        && HOST.get() == hwnd.0 as isize
        && READY_ON.get() == 0
        && let Some(pid) = shell_identity(hwnd)
        && visible_rect(hwnd, pid).is_some()
    {
        READY_ON.set(event)
    }
}

/// Opt-in manual harness. It won't move anything unless the only visible
/// toast exactly matches our own synthetic, silent preview.
#[test]
#[ignore = "Requires a simultaneously sent silent MAC-Flavor fixture and permission to display it."]
fn live_sample() -> Result<()> {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // This standalone harness does not call the production entry point.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let dir = std::env::var_os("MAC_FLAVOR_FIXTURES").context("no fixture directory")?;
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    use windows::Win32::UI::WindowsAndMessaging::{WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};
    let shell =
        unsafe { FindWindowExW(None, None, w!("Windows.UI.Core.CoreWindow"), w!("新通知")) }?;
    let shell_pid = shell_identity(shell).context("test host missing")?;
    READY_ON.set(0);
    let _events = SampleEvents(unsafe {
        SetWinEventHook(
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_UNCLOAKED,
            None,
            Some(sample_event),
            shell_pid,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    });
    ensure!(!_events.0.is_invalid(), "no shell event observation");
    let limit = Instant::now() + Duration::from_secs(15);
    std::fs::write(Path::new(&dir).join("waiting"), b"ready")?;
    let (hwnd, pid, frame) = loop {
        ensure!(Instant::now() < limit, "no matching silent test banner");
        visual_test::pump();
        std::thread::sleep(Duration::from_millis(65));
        let Ok(h) = (unsafe {
            FindWindowExW(None, None, w!("Windows.UI.Core.CoreWindow"), w!("新通知"))
        }) else {
            continue;
        };
        if HOST.get() != h.0 as isize || READY_ON.get() == 0 {
            continue;
        }
        let Some(pid) = shell_identity(h) else {
            continue;
        };
        let Some(r) = visible_rect(h, pid) else {
            continue;
        };
        if !known_banner(h) {
            continue;
        }
        let Some((_stop, rx)) = visible::reader(h, pid) else {
            continue;
        };
        let template = fixture();
        if let Ok(Some(card)) = rx.recv_timeout(Duration::from_millis(800))
            && card.sender == template.sender
            && card.title == template.title
            && card.message == template.message
            && system::monitor_at(POINT {
                x: r.right - 1,
                y: r.top + 1,
            })
            .is_some_and(|m| card.fits(r, m.scale))
        {
            break (h, pid, r);
        }
    };
    println!("First visible layout from event 0x{:x}", READY_ON.get());
    let (goal, scale) = place(hwnd, frame, true).context("no visible work area")?;
    let (_signal, rx) = visible::reader(hwnd, pid).context("start UIA reader")?;
    let card = rx
        .recv_timeout(Duration::from_millis(1500))?
        .context("sample unavailable")?;
    let r = visible_rect(hwnd, pid).context("hidden early")?;
    ensure!(
        card.title == fixture().title && card.message == fixture().message && card.fits(r, scale)
    );
    ensure!(
        goal.x == r.left && goal.y == r.top && goal.y < frame.top,
        "wrong position"
    );
    let hits = || {
        let pts = [
            POINT {
                x: (card.rect.left + card.rect.right) / 2,
                y: (card.rect.top + card.rect.bottom) / 2,
            },
            POINT {
                x: card.rect.right - (20. * scale) as i32,
                y: card.rect.top + (22. * scale) as i32,
            },
            POINT {
                x: card.rect.right - (60. * scale) as i32,
                y: card.rect.top + (22. * scale) as i32,
            },
        ];
        pts.map(|pt| unsafe { WindowFromPoint(pt) })
    };
    let before = hits();
    ensure!(
        before.iter().all(|&h| h == hwnd),
        "not our sample at selected coordinates"
    );
    // Sample only the two blue edges of our own synthetic bell. Reading the
    // presentation catches a transparent DesktopWindowTarget even if its
    // private Composition tree rendered correctly.
    let visible_bell = |surface: HWND| -> Result<usize> {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
            GetDC, GetPixel, ReleaseDC, SRCCOPY, SelectObject,
        };
        let mid = (card.rect.top + card.rect.bottom) / 2;
        let offsets = [(18., -5.), (18., 5.), (48., -5.), (48., 5.)];
        let points = offsets.map(|(x, y)| POINT {
            x: card.rect.left + (x * scale).round() as i32,
            y: mid + (y * scale).round() as i32,
        });
        ensure!(
            visible_rect(hwnd, pid).is_some()
                && hits() == [surface; 3]
                && points
                    .iter()
                    .all(|&pt| unsafe { WindowFromPoint(pt) } == surface),
            "sample no longer visible"
        );
        // SAFETY: The known test notification owns every point. No screen
        // capture or pixel data is saved. Release the borrowed DC immediately.
        unsafe {
            let dc = GetDC(None);
            ensure!(!dc.is_invalid(), "no sample surface");
            let direct = points.map(|pt| GetPixel(dc, pt.x, pt.y).0);
            let memory = CreateCompatibleDC(Some(dc));
            let pixel = CreateCompatibleBitmap(dc, 1, 1);
            let prev = SelectObject(memory, pixel.into());
            let colors = points.map(|pt| {
                BitBlt(
                    memory,
                    0,
                    0,
                    1,
                    1,
                    Some(dc),
                    pt.x,
                    pt.y,
                    SRCCOPY | CAPTUREBLT,
                )
                .map(|()| GetPixel(memory, 0, 0).0)
                .ok()
            });
            SelectObject(memory, prev);
            let _ = DeleteObject(pixel.into());
            let _ = DeleteDC(memory);
            let _ = ReleaseDC(None, dc);
            ensure!(colors.iter().all(Option::is_some), "missing layered sample");
            let colors = colors.map(Option::unwrap_or_default);
            println!("Synthetic bell, direct {direct:08x?}, including layered {colors:08x?}");
            Ok(colors
                .into_iter()
                .filter(|color| {
                    let [r, g, b, _] = color.to_le_bytes();
                    b >= 150 && b.saturating_sub(r) > 60 && b.saturating_sub(g) > 36
                })
                .count())
        }
    };
    let native_blue = visible_bell(hwnd)?;
    let _guard = watch(std::process::id()).context("sample recovery signal")?;
    let skin = skin::Overlay::create(
        &gfx,
        &card,
        None,
        scale,
        crate::appearance::menu_bar().light,
    )?;
    let overlay = skin.hwnd;
    let mut preview = handoff::Preview::new(skin, hwnd, pid, r);
    let until = Instant::now() + Duration::from_millis(805);
    let mut fresh = 0;
    let mut prev = None;
    while Instant::now() < until {
        visual_test::pump();
        std::thread::sleep(Duration::from_millis(20));
        let current = visible_rect(hwnd, pid).context("original closed")?;
        let target = hits();
        let stage = (
            current,
            target.map(|h| {
                if h == hwnd {
                    1
                } else if h == overlay {
                    2
                } else {
                    0
                }
            }),
        );
        if prev != Some(stage) {
            println!("Self sample (1=native, 2=preview) {stage:?}");
            prev = Some(stage);
        }
        ensure!(
            target.iter().all(|&h| h == hwnd || h == overlay),
            "unexpected hit"
        );
        ensure!(
            preview.advance(current, handoff::requires_native(hwnd)),
            "preview lost the shell or native access became necessary"
        );
        for item in rx.try_iter() {
            let mut sample = item.context("sample replaced or unavailable")?;
            sample.rect = preview.local_rect(sample.rect);
            ensure!(sample == card, "sample content changed");
            fresh += 1;
        }
    }
    ensure!(fresh >= 2, "missing fresh sample");
    let shown_blue = visible_bell(overlay)?;
    println!("Blue bell edge samples: {native_blue} before, {shown_blue} in presentation.");
    ensure!(
        shown_blue >= 3 && shown_blue > native_blue,
        "missing presented bell"
    );
    // Exercise the transition with fixture state only. No input is sent.
    let pt = Some(POINT {
        x: card.rect.left,
        y: card.rect.top,
    });
    let current = visible_rect(hwnd, pid).context("ended")?;
    ensure!(preview.advance(current, handoff::native_for(false, pt, false)));
    ensure!(!preview.advance(current, handoff::native_for(true, pt, false)));
    drop(preview);
    let wait_home = || -> Result<()> {
        let until = Instant::now() + Duration::from_millis(500);
        while Instant::now() < until {
            visual_test::pump();
            if visible_rect(hwnd, pid) == Some(r) && hits() == before {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        anyhow::bail!("Windows hit targets not returned")
    };
    wait_home()?;
    println!(
        "Own frame {:?} -> {:?}, card {:?}, {}x, body/settings/close hit Windows on approach",
        frame, r, card.rect, scale
    );
    // Repeat while the same fixture is live. Exercise the watchdog rescue
    // path with a real event but never terminate the user's dock or guard.
    let again = Instant::now() + Duration::from_millis(680);
    let sample = loop {
        let s = rx
            .recv_timeout(again.saturating_duration_since(Instant::now()))?
            .context("fixture ended")?;
        if s == card || Instant::now() >= again {
            break s;
        }
    };
    if sample == card && visible_rect(hwnd, pid) == Some(r) {
        let surface = skin::Overlay::create(&gfx, &card, None, scale, true)?;
        let mut test = handoff::Preview::new(surface, hwnd, pid, r);
        let due = Instant::now() + Duration::from_millis(620);
        loop {
            visual_test::pump();
            std::thread::sleep(Duration::from_millis(20));
            let now = visible_rect(hwnd, pid).context("recovery sample ended")?;
            ensure!(Instant::now() < due && test.advance(now, handoff::requires_native(hwnd)));
            if now.left > r.right {
                break;
            }
        }
        recover(std::process::id());
        let until = Instant::now() + Duration::from_millis(580);
        while visible_rect(hwnd, pid).is_some_and(|p| p.left != r.left) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(12));
        }
        ensure!(
            visible_rect(hwnd, pid).is_some_and(|p| p.left == r.left),
            "guard did not return banner"
        );
        drop(test);
        println!("Watchdog recovered the isolated sample.");
    } else {
        anyhow::bail!("need stable test before exercising recovery")
    }
    Ok(())
}
