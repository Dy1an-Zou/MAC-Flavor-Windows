//! Real compositor contracts; offscreen owned windows, no focus or input changes.
use super::*;
use windows::{
    System::DispatcherQueueController,
    Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible},
    },
};

fn queue() -> Result<DispatcherQueueController> {
    Ok(unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    })
}

fn place(scale: f32) -> Place {
    Place::Bar {
        left: -32000,
        right: -31500,
        top: -32000,
        bottom: -32000 + (28.0 * scale) as i32,
    }
}

// Measure the face in real compositor pixels. The tail, lifted paw and
// barbell are deliberately outside the forehead band used for this check.
fn face_x(gfx: &Gfx, view: &Companion) -> Result<i32> {
    use crate::gfx::visual_test::{pixels, pump};
    let commit = gfx.compositor.RequestCommitAsync()?;
    let start = Instant::now();
    while commit.Status()? == windows_future::AsyncStatus::Started {
        anyhow::ensure!(
            start.elapsed() < Duration::from_secs(3),
            "visual commit timed out"
        );
        pump();
        std::thread::sleep(Duration::from_millis(3));
    }
    commit.GetResults()?;
    let (width, height, image) = pixels(gfx, &view.playback.stage)?;
    assert_eq!((width, height), (1543, 56));
    let mut head = Vec::new();
    for y in 18..25 {
        for x in 0..width {
            if image[((y * width + x) * 4 + 3) as usize] > 160 {
                head.push(x as i32);
            }
        }
    }
    head.sort_unstable();
    anyhow::ensure!(
        head.len() > 90,
        "missing Xiatiao, {} lit pixels",
        head.len()
    );
    assert!(head[head.len() - 1] - head[0] < 60);
    Ok(head[head.len() / 2])
}

#[test]
#[cfg_attr(
    not(feature = "motion-lab"),
    ignore = "Capture only our offscreen Xiatiao visual; no desktop, input or device changes"
)]
fn native_xiatiao_both_walks_reach_the_last_frame_before_a_pose_change() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let lane = Place::Bar {
        left: -32000,
        right: -30457,
        top: -32000,
        bottom: -31944,
    };
    let mut view = Companion::new(&gfx, Character::Xiatiao, lane, 2., Entrance::Quiet, None)?;
    view.playback
        .stage
        .SetRelativeSizeAdjustment(Vector2::new(0., 0.))?;
    view.playback.stage.SetSize(Vector2::new(1543., 56.))?;
    view.set_motion(true)?;
    let home = face_x(&gfx, &view)?;
    for spot in [Spot::Away, Spot::Home] {
        let origin = view.x;
        view.script = VecDeque::from([Act::Walk(spot), Act::Smile]);
        assert_eq!(view.advance(&gfx)?, Next::Wait(Duration::from_secs(8)));
        assert!(view.waiting_for_animation());
        let clock = view.path.TryGetAnimationController(h!("Offset"))?;
        view.pause()?;
        let mut samples = Vec::new();
        for n in 192..200 {
            let t = n as f32 / 200.;
            for c in view
                .playback
                .paused
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("animation clocks should be paused"))?
            {
                c.SetProgress(t)?;
            }
            assert!((clock.Progress()? - t).abs() < 0.0001);
            assert!(view.waiting_for_animation());
            let x = face_x(&gfx, &view)?;
            assert_eq!(view.x, origin, "walking must not commit its target early");
            let expected = home as f32 + origin - view.home
                + (view
                    .destination
                    .ok_or_else(|| anyhow::anyhow!("missing destination"))?
                    - origin)
                    * t;
            anyhow::ensure!(
                (x as f32 - expected).abs() <= 2.,
                "t={t} x={x} expected={expected}"
            );
            samples.push(x);
        }
        view.resume()?;
        let start = Instant::now();
        while view.waiting_for_animation() {
            crate::gfx::visual_test::pump();
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(3),
                "missing Completed"
            );
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(view.animation_finished());
        samples.push(face_x(&gfx, &view)?);
        assert_eq!(view.advance(&gfx)?, Next::Wait(SMILE));
        samples.push(face_x(&gfx, &view)?);
        eprintln!("XIATIAO_END {spot:?} pixels={samples:?}");
        let sign = if spot == Spot::Home { -1 } else { 1 };
        assert!(
            samples
                .windows(2)
                .all(|s| (-1..=10).contains(&(sign * (s[1] - s[0]))))
        );
        assert!((samples[8] - samples[9]).abs() <= 1);
    }
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "motion-lab"),
    ignore = "Readback from a test-owned compositor, no desktop capture"
)]
fn native_xiatiao_never_changes_sides_when_a_module_moves() -> Result<()> {
    use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    let lane = |lo, hi| Place::Bar {
        left: -32000 + lo,
        right: -32000 + hi,
        top: -32000,
        bottom: -31944,
    };
    let mut view = Companion::new(
        &gfx,
        Character::Xiatiao,
        lane(0, 1543),
        2.,
        Entrance::Quiet,
        None,
    )?;
    view.playback
        .stage
        .SetRelativeSizeAdjustment(Vector2::new(0., 0.))?;
    view.playback.stage.SetSize(Vector2::new(1543., 56.))?;
    view.set_motion(true)?;
    let rect = |view: &Companion| -> Result<RECT> {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(view.hwnd, &mut r)?;
        }
        Ok(r)
    };
    let host = rect(&view)?;
    let home = face_x(&gfx, &view)?;
    // Active relayout, independent of all timers and walking keyframes.
    assert!(view.reflow_bar(lane(16, 1543))?);
    let bound = view
        .playback
        .root
        .Properties()?
        .TryGetAnimationController(h!("Left"))?;
    bound.Pause()?;
    let mut nudges = vec![];
    for i in 0..=4 {
        bound.SetProgress(i as f32 / 4.)?;
        nudges.push(face_x(&gfx, &view)?);
    }
    assert!(
        nudges.windows(2).all(|p| (-1..=6).contains(&(p[1] - p[0]))),
        "{nudges:?}"
    );
    assert!((nudges[4] - home - 16).abs() <= 2, "{nudges:?}");
    bound.Resume()?;
    let wait = |view: &Companion| -> Result<()> {
        let start = Instant::now();
        while view.waiting_for_animation() {
            crate::gfx::visual_test::pump();
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(3),
                "missing layout completion"
            );
            std::thread::sleep(Duration::from_millis(4));
        }
        Ok(())
    };
    wait(&view)?;
    assert!(view.reflow_bar(lane(0, 1543))?);
    view.script = VecDeque::from([
        Act::Walk(Spot::Away),
        Act::Smile,
        Act::Walk(Spot::Home),
        Act::Smile,
    ]);
    let far_margin = 1543 - (home + (view.away - view.home).round() as i32);
    for (lo, hi, expected) in [(140, 1260, 1260 - far_margin), (260, 1380, 260 + home)] {
        view.advance(&gfx)?;
        view.pause()?;
        let progress = |view: &Companion, t| -> Result<()> {
            for clock in view
                .playback
                .paused
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("animation clocks should be paused"))?
            {
                clock.SetProgress(t)?;
            }
            Ok(())
        };
        progress(&view, 0.5)?;
        let before = face_x(&gfx, &view)?;
        assert!(view.reflow_bar(lane(lo, hi))?);
        let middle = face_x(&gfx, &view)?;
        assert!((before - middle).abs() <= 1);
        progress(&view, 0.96)?;
        let edge = face_x(&gfx, &view)?;
        assert!((edge - expected).abs() <= 3, "{edge} {expected}");
        assert!(view.reflow_bar(lane(0, 1543))?);
        progress(&view, 0.995)?;
        assert!((face_x(&gfx, &view)? - edge).abs() <= 1);
        assert!(
            !view.reflow_bar(lane(1840, 2800))?,
            "cannot cross the capsule"
        );
        assert_eq!(rect(&view)?, host);
        view.resume()?;
        wait(&view)?;
        assert_eq!(view.advance(&gfx)?, Next::Wait(SMILE));
        let settled = face_x(&gfx, &view)?;
        assert!((settled - edge).abs() <= 1, "{settled} {edge}");
        eprintln!(
            "XIATIAO_REFLOW nudges={nudges:?} middle=[{before},{middle}] edge=[{edge},{settled}] host=fixed disjoint=refused"
        );
    }
    Ok(())
}

const CHARACTERS: [Character; 8] = [
    Character::Crab,
    Character::Cat,
    Character::Xiatiao,
    Character::Fox,
    Character::Capybara,
    Character::Mochi,
    Character::Girl,
    Character::Santa,
];

#[test]
#[cfg_attr(
    not(feature = "motion-lab"),
    ignore = "Offscreen owned compositor windows; no focus, pointer, settings or real Dock changes"
)]
fn native_alt_tab_retains_clocks_poses_workouts_and_windows_for_every_mascot() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for character in CHARACTERS {
        for scale in [1.0, 1.5, 2.0] {
            let mut view =
                Companion::new(&gfx, character, place(scale), scale, Entrance::Quiet, None)?;
            let hwnd = view.hwnd;
            let art = view.neutral.Brush()?;
            view.set_motion(true)?;
            for act in [
                Act::Walk(Spot::Away),
                Act::Hop(2),
                Act::Workout,
                Act::Rest(Duration::from_secs(3)),
            ] {
                view.script = VecDeque::from([act, Act::Smile]);
                view.advance(&gfx)?;
                let script = view.script.clone();
                let x = view.x;
                let still = view.still;
                let workout = view.workout.as_ref().map(|view| view.root.clone());
                view.pause()?;
                assert_ne!(unsafe { GetForegroundWindow() }, view.hwnd);
                let clocks = view
                    .playback
                    .paused
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("paused clocks"))?
                    .clone();
                assert!(view.is_paused());
                assert!(!unsafe { IsWindowVisible(view.hwnd) }.as_bool());
                for clock in &clocks {
                    clock.SetProgress(0.37)?;
                }
                assert_eq!(view.react(&gfx, Poke::Click)?, None);
                view.pause()?;
                assert_eq!(view.playback.paused.as_ref(), Some(&clocks));
                assert_eq!(view.script, script);
                assert!(view.reflow_bar(place(scale))?);
                view.resume()?;
                let foreground = unsafe { GetForegroundWindow() };
                assert_ne!(foreground, view.hwnd);
                assert_ne!(Some(foreground), view.hit);
                assert!(!view.is_paused());
                assert!(unsafe { IsWindowVisible(view.hwnd) }.as_bool());
                for clock in clocks {
                    assert!(
                        (clock.Progress()? - 0.37).abs() < 0.04,
                        "the clock must not restart"
                    );
                }
                assert_eq!(view.hwnd, hwnd);
                assert_eq!(view.neutral.Brush()?, art);
                assert_eq!(
                    view.workout.as_ref().map(|view| &view.root),
                    workout.as_ref()
                );
                assert_eq!(view.script, script);
                assert_eq!(view.x, x);
                assert_eq!(view.still, still);
            }
        }
    }
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "motion-lab"),
    ignore = "Offscreen owned compositor windows; only their geometry and clocks are changed"
)]
fn native_resumed_bar_motion_preserves_position_and_clamps_only_when_needed() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for character in CHARACTERS {
        let scale = 1.5;
        let original = place(scale);
        let mut view = Companion::new(&gfx, character, original, scale, Entrance::Quiet, None)?;
        view.set_motion(true)?;
        view.script = VecDeque::from([Act::Walk(Spot::Away), Act::Workout]);
        view.advance(&gfx)?;
        let clock = view.path.TryGetAnimationController(h!("Offset"))?;
        view.pause()?;
        clock.SetProgress(0.5)?;
        // Sample the WHOLE trajectory, not a guessed live progress. A reflow
        // must preserve each possible compositor position unless it no longer fits.
        let samples: Vec<_> = (0..=100)
            .map(|i| view.home + (view.away - view.home) * i as f32 / 100.0)
            .collect();
        let screen_positions = |view: &Companion| -> Vec<f32> {
            samples
                .iter()
                .map(|x| view.origin.0 as f32 + view.playback.fit_x(*x))
                .collect()
        };
        let mut previous = screen_positions(&view);
        let moved = Place::Bar {
            left: -31960,
            right: -31500,
            top: -32000,
            bottom: -31958,
        };
        assert!(view.reflow_bar(moved)?);
        let check_clamp = |view: &Companion, previous: &[f32]| -> Result<Vec<f32>> {
            let fit = view
                .playback
                .fit
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("bar fit"))?;
            let Place::Bar { left, right, .. } = view.place else {
                unreachable!()
            };
            let minimum = left as f32 + fit.insets.0;
            let maximum = right as f32 - view.size.0 - fit.insets.1;
            let current = screen_positions(view);
            for (old, new) in previous.iter().zip(&current) {
                assert!((old.clamp(minimum, maximum) - new).abs() < 0.01);
            }
            Ok(current)
        };
        previous = check_clamp(&view, &previous)?;
        let fit = view
            .playback
            .fit
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("bar fit"))?;
        let width = (view.size.0 + fit.insets.0 + fit.insets.1 + 20.0).ceil() as i32;
        let narrow = Place::Bar {
            left: -31990,
            right: -31990 + width,
            top: -32000,
            bottom: -31958,
        };
        assert!(view.reflow_bar(narrow)?);
        previous = check_clamp(&view, &previous)?;
        assert!(view.reflow_bar(original)?);
        let expanded = check_clamp(&view, &previous)?;
        assert_eq!(expanded, previous, "growing the gap must not teleport back");
        assert!(!view.reflow_bar(Place::Bar {
            left: -32000,
            right: -31999,
            top: -32000,
            bottom: -31958
        })?);
        assert!(view.is_paused());
        assert_eq!(clock, view.path.TryGetAnimationController(h!("Offset"))?);
        assert_eq!(clock.Progress()?, 0.5);
        view.resume()?;
        assert_eq!(view.script, VecDeque::from([Act::Workout]));
        let endpoint = view.playback.fit_x(
            view.destination
                .ok_or_else(|| anyhow::anyhow!("missing destination"))?,
        );
        view.advance(&gfx)?;
        assert!(
            (view.x - endpoint).abs() < 0.01,
            "act boundary must preserve its fitted endpoint"
        );
        assert_eq!(view.origin, (-32000, -32000), "the host must stay fixed");
        assert_eq!(view.destination, None);
    }
    Ok(())
}
