#[cfg(feature = "motion-lab")]
use super::director::Frame;
use super::director::{Scene, TRIP};
use super::model::{Action, Activity, Choice, Member, Selection, State};
use super::*;
#[cfg(feature = "motion-lab")]
use anyhow::Context;

fn sample() -> Snapshot {
    let now = chrono::Utc::now().timestamp();
    let mut members = Vec::new();
    for (i, name) in ["蜂后", "蓝莓", "小葵", "三叶草"].into_iter().enumerate() {
        members.push(Member {
            id: i.to_string(),
            queen: i == 0,
            path: if i == 0 {
                "/root".into()
            } else {
                format!("/root/worker{i}")
            },
            name: name.into(),
            start: now - 750 + i as i64 * 119,
            end: if i == 3 { now - 52 } else { 0 },
            state: if i == 3 { State::Done } else { State::Working },
            updated: now * 1000 - 2000,
            activity: ["协调蜂群", "更新项目文件", "运行本地命令", "已交付"][i],
        });
    }
    Snapshot {
        online: true,
        choices: vec![
            Choice {
                id: "0".into(),
                name: "小蜜蜂组件设计".into(),
                workers: 3,
            },
            Choice {
                id: "4".into(),
                name: "花田背景 · 图层与配色".into(),
                workers: 0,
            },
            Choice {
                id: "5".into(),
                name: "MAC-Flavor Windows · 检查拖放和滚动".into(),
                workers: 2,
            },
        ]
        .into(),
        automatic: false,
        members,
        focus: 1,
        locked: true,
        events: vec![
            Activity::new(
                now * 1000 - 12000,
                Action::Message,
                "/root/worker1",
                "/root",
            ),
            Activity::new(
                now * 1000 - 52000,
                Action::Deliver,
                "/root/worker3",
                "/root",
            ),
            Activity::new(
                now * 1000 - 145000,
                Action::Assign,
                "/root",
                "/root/worker2",
            ),
        ],
        ..Snapshot::default()
    }
}

#[test]
fn lock_survives_parallel_reports_and_switches() {
    let mut s = sample();
    let mut selection = Selection::default();
    selection.pins.insert("0".into(), "1".into());
    s.reconcile(&mut selection);
    assert!(s.locked && s.focus == 1);
    let mut camera = Director::default();
    let t = chrono::Utc::now().timestamp_millis();
    assert_eq!(camera.frame(&s, t, true).scene, Scene::Cruise);
    s.events.insert(
        0,
        Activity::new(t, Action::Message, "/root/worker2", "/root"),
    );
    let other = camera.frame(&s, t + 20, true);
    assert!(other.mail && other.scene == Scene::Cruise);
    s.events.insert(
        0,
        Activity::new(t + 22, Action::Message, "/root/worker1", "/root"),
    );
    let start = camera.frame(&s, t + 40, true);
    assert_eq!(start.scene, Scene::Report { delivery: false });
    assert_eq!(camera.frame(&s, t + 80, true).serial, start.serial);
    let outbound = camera.frame(&s, t + 40 + TRIP, true);
    assert!(start.right && !outbound.right && outbound.scene == Scene::Cruise);
    s.members[1].state = State::Done;
    assert_eq!(
        camera.frame(&s, t + 5000, true).scene,
        Scene::Report { delivery: true }
    );
    let nap = camera.frame(&s, t + 9000, true);
    assert_eq!(nap.scene, Scene::Nap);
    assert!(nap.right);
    assert_eq!(camera.frame(&s, t + 10000, true), nap);
    // A reconnect or switch is not a delivery. Interrupted work does not nap.
    s.members[1].state = State::Stopped;
    assert_eq!(
        camera.frame(&s, t + 9100, true).scene,
        Scene::Signal(State::Stopped)
    );
    s.online = false;
    assert_eq!(
        camera.frame(&s, t + 9200, true).scene,
        Scene::Signal(State::Offline)
    );
    s.online = true;
    s.members[1].state = State::Working;
    s.focus = 0;
    assert!(camera.frame(&s, t + 9300, true).queen);
    s.reconcile(&mut selection);
    assert_eq!(s.focus, 1);
    assert_eq!(camera.frame(&s, t + 9400, true).scene, Scene::Cruise);
}

#[test]
fn only_a_real_completion_delays_automatic_handoff() {
    let now = chrono::Utc::now().timestamp_millis();
    let mut s = sample();
    let mut selection = Selection::default();
    s.reconcile(&mut selection);
    assert_eq!(s.focus, 1);
    let current = &mut s.members[1];
    current.state = State::Done;
    current.end = now / 1000;
    current.updated = now - 500;
    assert!(current.resting_until(now + 10_299).is_some());
    assert!(current.resting_until(now + 10_300).is_none());
    assert!(current.resting_until(now - 501).is_none());
    s.reconcile(&mut selection);
    assert_eq!(s.focus, 1);
    s.members[1].updated = now - 12_000;
    s.reconcile(&mut selection);
    assert_eq!(s.focus, 2);
    s.members[2].state = State::Stopped;
    s.members[2].updated = now;
    s.members[1].state = State::Working;
    s.reconcile(&mut selection);
    assert_eq!(s.focus, 1);
    s.members[1].state = State::Done;
    s.members[1].updated = now;
    selection.pins.insert("0".into(), "0".into());
    s.reconcile(&mut selection);
    assert!(s.locked && s.focus == 0);
}

#[test]
fn no_historical_report_on_switch_reconnect_or_reduced_motion() {
    let t = chrono::Utc::now().timestamp_millis();
    let mut s = sample();
    let mut d = Director::default();
    s.events.insert(
        0,
        Activity::new(t, Action::Deliver, "/root/worker1", "/root"),
    );
    s.members[1].state = State::Done;
    assert_eq!(d.frame(&s, t, true).scene, Scene::Nap);
    s.online = false;
    assert_eq!(
        d.frame(&s, t + 1, true).scene,
        Scene::Signal(State::Offline)
    );
    s.online = true;
    s.events.insert(
        0,
        Activity::new(t + 2, Action::Message, "/root/worker1", "/root"),
    );
    assert_eq!(d.frame(&s, t + 3, true).scene, Scene::Nap);
    s.members[1].state = State::Working;
    let leaving = d.frame(&s, t + 4, true);
    assert_eq!(leaving.scene, Scene::Cruise);
    assert!(!leaving.right);
    s.events.insert(
        0,
        Activity::new(t + 5, Action::Message, "/root/worker1", "/root/worker2"),
    );
    assert_eq!(d.frame(&s, t + 6, true).scene, Scene::Cruise);
    s.members[1].state = State::Done;
    let still = d.frame(&s, t + 7, false);
    assert!(!still.animate && still.scene == Scene::Nap && d.deadline() == 0);
}

#[test]
fn site_avoids_shelf_usage_and_existing_controls() {
    let span = |left, right| Span { left, right };
    let used = [span(790., 930.), span(638., 778.), span(578., 632.)];
    let p = placement(span(30., 960.), used, 140., 6.);
    assert_eq!(p, Some(span(432., 572.)));
    assert!(placement(span(438., 960.), used, 140., 6.).is_none());
}

#[test]
fn residents_preserve_the_silhouette_in_every_pose_and_the_queens_crown() -> Result<()> {
    let art = Art::load()?;
    let stride = art.bees.width as usize * 20 * 4;
    let rows: Vec<_> = art.residents.bgra.chunks_exact(stride).collect();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0], &art.bees.bgra[..stride]);
    assert_eq!(rows[5], &art.bees.bgra[stride..]);
    for i in 1..5 {
        assert!(!rows[..i].contains(&rows[i]));
        for (before, after) in rows[0].chunks_exact(4).zip(rows[i].chunks_exact(4)) {
            assert_eq!(before[3], after[3]);
            if before != after {
                assert!(matches!(
                    before,
                    [171, 122, 95, 255] | [205, 184, 147, 255] | [219, 213, 181, 255]
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn all_stages_fit_in_the_source_atlas() -> Result<()> {
    let art = Art::load()?;
    assert_eq!(art.worker.width, 20);
    assert_ne!(art.worker, art.queen);
    assert_ne!(art.worker, art.snooze);
    assert!(
        art.worker
            .bgra
            .chunks_exact(4)
            .filter(|p| p[3] != 0)
            .count()
            > 100
    );
    Ok(())
}

#[cfg(feature = "motion-lab")]
fn save(gfx: &Gfx, root: &windows::UI::Composition::ContainerVisual, id: &str) -> Result<Vec<u8>> {
    let (w, h, rgba) = crate::gfx::visual_test::pixels(gfx, root)?;
    if let Some(out) = std::env::var_os("MUELLE_HIVE_PREVIEW") {
        let path = std::path::PathBuf::from(out).join(format!("{id}.png"));
        let mut png = png::Encoder::new(std::fs::File::create(path)?, w, h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()?.write_image_data(&rgba)?;
    }
    Ok(rgba)
}

#[cfg(feature = "motion-lab")]
fn exercise_room(
    bar: &mut MenuBar,
    gfx: &Gfx,
    rx: &std::sync::mpsc::Receiver<Command>,
) -> Result<()> {
    use super::life::{Act, Place, Pose};
    fn board(bar: &MenuBar) -> &Board {
        bar.hive.board.as_ref().expect("room mounted")
    }
    fn step(bar: &mut MenuBar, gfx: &Gfx, dt: f32) -> Result<()> {
        let h = &mut bar.hive;
        h.board
            .as_mut()
            .context("room")?
            .advance(gfx, h.art.as_ref().context("art")?, dt)
    }
    let b = board(bar);
    let (x, y, s) = (b.x, b.y, b.scale);
    let point = |u: f32, v: f32| (x + u * s, y + v * s);
    let tap = |bar: &mut MenuBar, u: f32, v: f32, hit: Hit| -> Result<()> {
        let (u, v) = point(u, v);
        assert_eq!(board(bar).hit(u, v), Some(hit));
        bar.click(gfx, u, v)
    };
    let room = |bar: &mut MenuBar, u, v, a| tap(bar, u, v, Hit::Room(a));
    let capture = |bar: &MenuBar, label: &str| -> Result<()> {
        let pixels = save(gfx, &board(bar).root, label)?;
        // The room is opaque from the first frame, including the scene seams.
        let w = (panel::WIDTH * s).round() as usize;
        let top = (life::TOP * s).round() as usize + 1;
        let bottom = ((life::TOP + life::HEIGHT * 2.) * s).round() as usize - 1;
        let mut solid = 0;
        for row in pixels.chunks_exact(w * 4).take(bottom).skip(top) {
            solid += row
                .chunks_exact(4)
                .filter(|p| p[3] > 245 && p[0] > 10)
                .count();
        }
        assert!(solid > (bottom - top) * w * 9 / 10, "missing scene {label}");
        Ok(())
    };
    // Optional release footage uses only the synthetic hive above. Keep
    // the usual single-step path for the regular compositor regression.
    let advance = |bar: &mut MenuBar, label: &str, frames: usize| -> Result<()> {
        if std::env::var_os("MUELLE_HIVE_SEQUENCE").is_none() {
            return step(bar, gfx, frames as f32 / 10.);
        }
        for frame in 0..frames {
            step(bar, gfx, 0.1)?;
            capture(bar, &format!("{label}-{frame:03}"))?;
        }
        Ok(())
    };
    assert!(!b.life.prefs.bees);
    capture(bar, "Life")?;
    room(bar, 505., 24., Act::Day)?;
    assert!(board(bar).life.prefs.day);
    capture(bar, "Day")?;
    room(bar, 505., 24., Act::Day)?;
    // The hidden harness advances time explicitly, without desktop timers.
    bar.hive.motion = true;
    room(bar, 650., 441., Act::Decorate)?;
    assert!(board(bar).life.editor.is_some());
    let _ = rx.try_iter().count();
    room(bar, 348., 471., Act::Option(1))?;
    room(bar, 411., 435., Act::Item(6))?;
    room(bar, 120., 471., Act::Option(0))?;
    capture(bar, "Editing")?;
    let (u, v) = point(142., 338.);
    assert!(bar.press_hive(gfx, u, v)?);
    assert!(bar.hive_pinned());
    let (to_x, to_y) = point(396., 348.);
    bar.pointer_moved(gfx, to_x, to_y)?;
    assert_eq!(board(bar).life.decor().floor[1], Some((198, 169)));
    assert!(bar.release_hive(gfx, None)?);
    assert!(!bar.hive_pinned());
    assert_eq!(board(bar).life.decor().floor[1], Some((71, 164)));
    assert!(bar.press_hive(gfx, u, v)?);
    bar.pointer_moved(gfx, to_x, to_y)?;
    assert!(bar.release_hive(gfx, Some((to_x, to_y)))?);
    assert!(!rx.try_iter().any(|c| matches!(c, Command::SaveRoom)));
    room(bar, 657., 435., Act::Finish(true))?;
    assert_eq!(
        rx.try_iter()
            .filter(|c| matches!(c, Command::SaveRoom))
            .count(),
        1
    );
    let prefs = bar.hive.feed.as_ref().context("fixture")?.preferences().0;
    assert_eq!(prefs.decor.look[0], 1);
    assert_eq!(prefs.decor.floor[1], Some((198, 169)));
    capture(bar, "Furnished")?;
    room(bar, 494., 441., Act::Invite)?;
    step(bar, gfx, 1.5)?;
    capture(bar, "Window")?;
    advance(bar, "Visit", 61)?;
    capture(bar, "Guest")?;
    step(bar, gfx, 6.8)?;
    room(bar, 566., 441., Act::Nap)?;
    step(bar, gfx, 1.)?;
    assert_eq!(board(bar).life.pose, Pose::Settling);
    capture(bar, "Bedtime")?;
    advance(bar, "Doze", 30)?;
    assert_eq!(board(bar).life.pose, Pose::Sleeping);
    capture(bar, "Sleeping")?;
    room(bar, 566., 441., Act::Nap)?;
    step(bar, gfx, 2.)?;
    room(bar, 259., 441., Act::Place(Place::Cafe))?;
    step(bar, gfx, 1.2)?;
    capture(bar, "OutTheDoor")?;
    step(bar, gfx, 1.4)?;
    capture(bar, "Threshold")?;
    step(bar, gfx, 2.6)?;
    assert_eq!(board(bar).life.showing(), Place::Hall);
    capture(bar, "Hall")?;
    room(bar, 547., 24., Act::Home)?;
    assert_eq!(board(bar).life.showing(), Place::Home);
    assert!(board(bar).life.away());
    capture(bar, "HomeCamera")?;
    room(bar, 490., 441., Act::Track)?;
    let start = std::time::Instant::now();
    for _ in 0..120 {
        step(bar, gfx, 1. / 60.)?;
    }
    let elapsed = start.elapsed();
    eprintln!(
        "120 native hall updates (submission only) {} us",
        elapsed.as_micros()
    );
    assert_eq!(board(bar).life.showing(), Place::Hall);
    room(bar, 653., 479., Act::Pause)?;
    let fixed = board(bar).life.time;
    step(bar, gfx, 9.)?;
    assert_eq!(board(bar).life.time, fixed);
    room(bar, 653., 479., Act::Pause)?;
    step(bar, gfx, 6.)?;
    assert_eq!(board(bar).life.loc, Place::Cafe);
    capture(bar, "Cafe")?;
    for (x, where_to, name) in [
        (331., Place::Pub, "Bar"),
        (402., Place::Cinema, "Cinema"),
        (190., Place::Neighbor, "Neighbor"),
    ] {
        room(bar, x, 441., Act::Place(where_to))?;
        step(bar, gfx, 12.95)?;
        assert_eq!(board(bar).life.loc, where_to);
        capture(bar, name)?;
        if where_to == Place::Cinema {
            let (u, v) = point(340., 180.);
            bar.click(gfx, u, v)?;
            capture(bar, "Movie")?;
        }
    }
    room(bar, 645., 441., Act::Back)?;
    assert!(board(bar).life.returning());
    step(bar, gfx, 12.95)?;
    assert_eq!(board(bar).life.loc, Place::Home);
    tap(bar, 134., 479., Hit::Bees)?;
    let idle = board(bar).life.time;
    step(bar, gfx, 5.)?;
    assert_eq!(board(bar).life.time, idle);
    tap(bar, 611., 302., Hit::Log)?;
    tap(bar, 354., 155., Hit::Scrub(1))?;
    tap(bar, 158., 471., Hit::Scrub(2))?;
    capture(bar, "History")?;
    tap(bar, 562., 471., Hit::Speed)?;
    tap(bar, 75., 471., Hit::Play)?;
    step(bar, gfx, 0.92)?;
    capture(bar, "Playback")?;
    tap(bar, 640., 471., Hit::History(0))?;
    tap(bar, 312., 24., Hit::Living)?;
    assert_eq!(board(bar).life.prefs.decor, prefs.decor);
    tap(bar, 389., 24., Hit::Bees)?;
    bar.hive.motion = false;
    Ok(())
}

#[cfg(feature = "motion-lab")]
fn exercise_controller(bar: &mut MenuBar, gfx: &Gfx) -> Result<()> {
    let h = &mut bar.hive;
    let b = h.board.as_mut().context("controller")?;
    let art = h.art.as_ref().context("sprites")?;
    let now = chrono::Utc::now().timestamp();
    let mut s = sample();
    s.members.truncate(1);
    for (i, title) in [
        "场景布置",
        "动作导入",
        "程序回归",
        "镜头校对",
        "食材绘制",
        "音效整理",
        "review",
    ]
    .iter()
    .enumerate()
    {
        let id = format!("job{i}");
        let path = if i == 6 {
            "/task/job2/review".into()
        } else {
            format!("/task/{id}")
        };
        s.members.push(Member {
            id,
            path,
            name: if i == 6 {
                "校验工蜂".into()
            } else {
                format!("【实施】蜂巢开放日｜{title}")
            },
            state: if i == 3 {
                State::Stopped
            } else if i == 4 {
                State::Done
            } else {
                State::Working
            },
            start: now - 65 - i as i64 * 35,
            updated: now * 1000,
            end: now,
            activity: "更新项目文件",
            ..Member::default()
        });
    }
    s.choices = vec![Choice {
        id: "0".to_owned(),
        name: "【主控】蜂巢开放日｜任务调度与验收".into(),
        workers: 7,
    }]
    .into();
    s.events = vec![
        Activity::new(now * 1000, Action::Guide, "/root", "/task/job2"),
        Activity::new(now * 1000 - 15200, Action::Report, "/task/job2", "/root"),
        Activity::new(
            now * 1000 - 16200,
            Action::Assign,
            "/task/job2",
            "/task/job2/review",
        ),
        Activity::new(now * 1000 - 19500, Action::Assign, "/root", "/task/job2"),
    ];
    s.focus = 3;
    let s = Arc::new(s);
    b.navigate(Hit::Bees, true);
    b.update(gfx, art, s.clone(), true, now)?;
    let hit = |b: &Board, x: f32, y: f32| b.hit(b.x + b.scale * x, b.y + b.scale * y);
    assert_eq!(hit(b, 330., 68.), Some(Hit::Page(1)));
    assert_eq!(hit(b, 374., 279.), Some(Hit::Follow(6)));
    save(gfx, &b.root, "Dispatch")?;
    b.navigate(Hit::Scrub(1), true);
    b.update(gfx, art, s.clone(), true, now)?;
    save(gfx, &b.root, "ReportToLead")?;
    b.navigate(Hit::Page(1), true);
    b.update(gfx, art, s.clone(), true, now)?;
    assert_eq!(hit(b, 296., 272.), Some(Hit::Follow(7)));
    save(gfx, &b.root, "SecondPage")?;
    b.navigate(Hit::History(0), true);
    b.update(gfx, art, Arc::default(), true, now)?;
    save(gfx, &b.root, "Offline")?;
    b.update(
        gfx,
        art,
        h.feed.as_ref().context("fixture")?.snapshot(),
        true,
        now,
    )
}

#[cfg(feature = "motion-lab")]
#[test]
fn real_hover_bridge_member_click_switch_and_retained_animations() -> Result<()> {
    use super::super::{MenuBarWidgets, Mirror, window::hit_zones};
    use windows::Win32::{
        Foundation::{POINT, RECT},
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
    };
    // SAFETY: only a private dispatcher and the fixture's own hidden HWND.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    // The bar also registers a drop target, as it does in app::lifecycle.
    // SAFETY: the private dispatcher above initialized this thread as STA.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    struct Ole;
    impl Drop for Ole {
        fn drop(&mut self) {
            // SAFETY: paired with this thread's successful OleInitialize.
            unsafe { windows::Win32::System::Ole::OleUninitialize() };
        }
    }
    let _ole = Ole;
    let gfx = Gfx::new()?;
    let widgets = MenuBarWidgets {
        island_hover_expand: true,
        island_style: muelle_config::IslandStyle::Bubble,
        island_position: muelle_config::IslandPosition::Right,
        ..Default::default()
    };
    let mut bar = MenuBar::create(&gfx, false, true, widgets)?;
    bar.set_visible(false)?;
    bar.audio = None;
    let mut look = bar.look.clone().context("initial bar")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 2880,
        bottom: 1620,
    };
    look.scale = 2.;
    look.widgets = widgets;
    look.widgets.layout.animations = false;
    look.track = None;
    look.panel = None;
    look.usage_enabled = false;
    bar.mirror = Some(Mirror {
        display: look.screen,
        source: Some(look.clone()),
    });
    let (feed, rx) = Feed::fixture(sample());
    bar.hive.feed = Some(feed);
    bar.apply_look(&gfx, look.clone())?;
    let span = bar.hive.span;
    assert_eq!(span.width(), 280.);
    let x = (span.left + span.right) * 0.5;
    let y = 21.;
    bar.pointer_moved(&gfx, x, y)?;
    assert_eq!(bar.hover_island, Some(Island::Hive));
    bar.island_hover_expand_at(
        &gfx,
        Island::Hive,
        POINT {
            x: x as i32,
            y: y as i32,
        },
    )?;
    assert_eq!(bar.panel, Some(Island::Hive));
    let zones = hit_zones(bar.hwnd.0 as isize);
    assert!(zones.keeps(POINT {
        x: x as i32,
        y: y as i32
    }));
    assert!(zones.keeps(POINT {
        x: x as i32,
        y: zones.bar_bottom + 3
    }));
    bar.pointer_moved(&gfx, x, zones.bar_bottom as f32 + 2.)?;
    assert_eq!(bar.panel, Some(Island::Hive));
    exercise_room(&mut bar, &gfx, &rx)?;
    exercise_controller(&mut bar, &gfx)?;
    let board = bar.hive.board.as_ref().context("mounted")?;
    let (left, top, scale) = (board.x, board.y, board.scale);
    let point = |x: f32, y: f32| (left + x * scale, top + y * scale);
    let (u, v) = point(237., 170.);
    assert_eq!(board.hit(u, v), Some(Hit::Follow(1)));
    let (u, v) = point(380., 167.);
    assert_eq!(board.hit(u, v), Some(Hit::Follow(2)));
    let (u, v) = point(610., 306.);
    assert_eq!(board.hit(u, v), Some(Hit::Log));
    let (u, v) = point(393., 426.);
    assert_eq!(board.hit(u, v), Some(Hit::Replay(false)));
    let pixels = save(&gfx, &board.root, "Panel")?;
    assert!(
        pixels
            .chunks_exact(4)
            .any(|p| p[0] > 210 && p[1] > 155 && p[2] < 135)
    );
    let (u, v) = point(380., 167.);
    bar.click(&gfx, u, v)?;
    assert!(
        rx.try_iter()
            .any(|c| matches!(c,Command::Follow(root,Some(id)) if root=="0" && id=="2"))
    );
    let (u, v) = point(624., 25.);
    bar.click(&gfx, u, v)?;
    assert!(bar.hive_pinned());
    bar.dismiss_from_outside(&gfx)?;
    assert!(bar.hive_pinned());
    bar.hover(&gfx, false)?;
    assert_eq!(bar.panel, Some(Island::Hive));
    let (u, v) = point(58., 25.);
    bar.click(&gfx, u, v)?;
    let board = bar.hive.board.as_ref().context("task picker")?;
    let (u, v) = point(66., 156.);
    assert_eq!(board.hit(u, v), Some(Hit::Task(1)));
    save(&gfx, &board.root, "Picker")?;
    bar.click(&gfx, u, v)?;
    assert!(
        rx.try_iter()
            .any(|c| matches!(c,Command::Task(Some(id)) if id=="4"))
    );
    bar.retire_island(&gfx)?;
    assert!(bar.hive.board.is_none() && bar.hive.opened.is_none());
    let mut art = Art::load()?;
    let mut stage = Stage::new(&gfx)?;
    let root = gfx.compositor.CreateContainerVisual()?;
    root.SetSize(Vector2::new(560., 92.))?;
    stage.attach(&root.Children()?, 0., 0., 560., 92.)?;
    let mut f = Frame {
        queen: false,
        right: true,
        generation: 1,
        scene: Scene::Cruise,
        mail: false,
        animate: true,
        serial: 0,
    };
    assert!(stage.update(&gfx, &mut art, f)?);
    let a = save(&gfx, &root, "Flight")?;
    for _ in 0..1000 {
        assert!(!stage.update(&gfx, &mut art, f)?)
    }
    std::thread::sleep(std::time::Duration::from_millis(170));
    let b = save(&gfx, &root, "Flight2")?;
    assert_ne!(a, b);
    f.scene = Scene::Report { delivery: false };
    stage.update(&gfx, &mut art, f)?;
    let _ = gfx.compositor.RequestCommitAsync()?;
    crate::gfx::visual_test::pump();
    std::thread::sleep(std::time::Duration::from_millis(1350));
    save(&gfx, &root, "Report")?;
    f.scene = Scene::Report { delivery: true };
    stage.update(&gfx, &mut art, f)?;
    let _ = gfx.compositor.RequestCommitAsync()?;
    crate::gfx::visual_test::pump();
    std::thread::sleep(std::time::Duration::from_millis(1280));
    save(&gfx, &root, "Delivery")?;
    f.scene = Scene::Nap;
    f.right = false;
    stage.update(&gfx, &mut art, f)?;
    let _ = gfx.compositor.RequestCommitAsync()?;
    crate::gfx::visual_test::pump();
    let start = std::time::Instant::now();
    // Napping must start in the departing direction, with no Z glyphs.
    let capture = |ms: u64, label: &str| -> Result<Vec<u8>> {
        std::thread::sleep(std::time::Duration::from_millis(ms).saturating_sub(start.elapsed()));
        save(&gfx, &root, label)
    };
    let approach = capture(500, "Approach")?;
    let door = capture(1220, "Door")?;
    let inside = capture(2020, "Bed")?;
    assert_ne!(approach, door);
    assert_ne!(door, inside);
    let dive = capture(2310, "Dive")?;
    let hidden = capture(2600, "Turn")?;
    let peek = capture(2920, "Peek")?;
    let quiet = capture(3450, "Quiet")?;
    assert_ne!(inside, dive);
    assert_ne!(dive, hidden);
    assert_ne!(hidden, peek);
    // Badge changes must not restart the sleep animation.
    f.mail = true;
    stage.update(&gfx, &mut art, f)?;
    f.mail = false;
    stage.update(&gfx, &mut art, f)?;
    let napping = capture(5150, "Nap")?;
    let count_letters = |px: &[u8]| {
        px.chunks_exact(4)
            .enumerate()
            .filter(|(i, col)| {
                (344..452).contains(&(i % 560)) && i / 560 < 57 && col[..3] == [66, 69, 105]
            })
            .count()
    };
    assert_eq!(count_letters(&quiet), 0);
    assert!(count_letters(&napping) > 35);
    let actor = |px: &[u8]| -> Vec<u8> {
        px.chunks_exact(560 * 4)
            .flat_map(|row| row[264 * 4..344 * 4].iter().copied())
            .collect()
    };
    assert_eq!(actor(&napping), actor(&quiet));
    // Verify real room layers, not just a changed sky or the Z animation.
    let pixels_of = |px: &[u8], rgb: [u8; 3]| px.chunks_exact(4).filter(|p| p[..3] == rgb).count();
    assert!(pixels_of(&quiet, [59, 153, 147]) > 32); // teal quilt
    assert!(pixels_of(&quiet, [33, 38, 82]) > 64); // moonlit window
    assert_eq!(pixels_of(&quiet, [183, 222, 229]), 0);
    assert!(pixels_of(&approach, [183, 222, 229]) > 100);
    f.scene = Scene::Cruise;
    f.right = true;
    stage.update(&gfx, &mut art, f)?;
    let _ = gfx.compositor.RequestCommitAsync()?;
    crate::gfx::visual_test::pump();
    std::thread::sleep(std::time::Duration::from_millis(180));
    save(&gfx, &root, "Rise")?;
    std::thread::sleep(std::time::Duration::from_millis(1150));
    let exit = save(&gfx, &root, "Exit")?;
    assert!(pixels_of(&exit, [183, 222, 229]) > 100);
    std::thread::sleep(std::time::Duration::from_millis(1230));
    let sky = save(&gfx, &root, "Away")?;
    assert_eq!(pixels_of(&sky, [33, 38, 82]), 0);
    assert!(pixels_of(&sky, [183, 222, 229]) > 1000);
    f.animate = false;
    f.scene = Scene::Nap;
    f.queen = true;
    f.right = true;
    stage.update(&gfx, &mut art, f)?;
    let still = save(&gfx, &root, "QueenNap")?;
    assert!(pixels_of(&still, [234, 85, 113]) > 32); // berry quilt
    assert!(pixels_of(&still, [33, 38, 82]) > 64);
    assert!(!stage.update(&gfx, &mut art, f)?);
    assert_eq!(still, save(&gfx, &root, "Static")?);
    Ok(())
}
