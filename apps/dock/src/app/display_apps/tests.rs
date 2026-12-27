use super::*;
use crate::app::visibility::tests::{Fixture, queue};
use muelle_shell::tracker::TrackedWindow;

fn screen(x: i32) -> RECT {
    RECT {
        left: x,
        top: -100,
        right: x + 1920,
        bottom: 980,
    }
}
fn app(id: &str, running: bool) -> Entry {
    Entry {
        kind: ItemKind::Icon,
        id: Some(id.into()),
        role: Role::App,
        running,
        members: Vec::new(),
    }
}

#[test]
fn per_display_filter_preserves_pins_groups_recents_and_clean_separators() {
    let mut group = app("group", true);
    group.role = Role::Group;
    group.members = vec!["local".into(), "remote".into()];
    let divider = Entry {
        kind: ItemKind::Separator,
        id: None,
        role: Role::Folder,
        running: false,
        members: Vec::new(),
    };
    let mut minimized = app(&super::super::window_id(9), false);
    minimized.role = Role::Window;
    let entries = vec![
        app("pin", true),
        group,
        divider.clone(),
        app("remote", true),
        divider.clone(),
        minimized,
        divider,
        app("local", true),
        app("recent", false),
    ];
    let result = filter_entries(
        entries,
        &Roster::new(vec!["pin".into(), "group".into()], vec![]),
        &HashSet::from(["pin", "local", "remote"]),
        &HashSet::from(["local"]),
        |_| false,
    );
    assert_eq!(
        result
            .iter()
            .filter_map(|e| e.id.as_deref())
            .collect::<Vec<_>>(),
        ["pin", "group", "local", "recent"]
    );
    assert!(!result[0].running);
    assert!(result[1].running);
    assert_eq!(
        result
            .iter()
            .filter(|e| e.kind == ItemKind::Separator)
            .count(),
        1
    );
}

#[test]
fn tray_only_app_and_group_keep_their_dots_until_exit_or_a_window_returns() {
    let mut roster = Roster::new(vec!["wechat".into()], vec![]);
    let mut group = app("group", true);
    group.role = Role::Group;
    group.members = vec!["steam".into(), "remote".into()];
    let entries = vec![app("wechat", true), group, app("recent", false)];
    let dots = |roster: &Roster, all: &[&str], local: &[&str]| {
        filter_entries(
            entries.clone(),
            roster,
            &all.iter().copied().collect(),
            &local.iter().copied().collect(),
            |_| false,
        )
        .iter()
        .map(|entry| entry.running)
        .collect::<Vec<_>>()
    };
    roster.sync_with_tray(["remote"], &["wechat", "steam"], |_| true);
    assert_eq!(dots(&roster, &["remote"], &[]), [true, true, false]);
    let visible = ["steam", "wechat", "remote"];
    roster.sync(visible);
    assert_eq!(dots(&roster, &visible, &[]), [false, false, false]);
    assert_eq!(dots(&roster, &visible, &["wechat"]), [true, false, false]);
    roster.sync(["remote"]);
    assert_eq!(dots(&roster, &["remote"], &[]), [false, false, false]);
}

#[test]
#[ignore = "Hidden native fixture; synthetic monitor map, no window movement or desktop settings"]
fn display_scopes_use_distinct_entry_lists_and_do_not_filter_the_shared_tracker()
-> anyhow::Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.dock_apps = DockApps::Display;
    app.config.show_start = false;
    app.config.show_downloads = false;
    app.config.show_trash = false;
    app.config.show_recents = false;
    app.config.show_minimized = true;
    app.roster = Roster::new(vec!["pin".into()], vec![]);
    app.windows = vec![
        TrackedWindow {
            hwnd: 1,
            app_id: "left".into(),
            minimized: false,
        },
        TrackedWindow {
            hwnd: 2,
            app_id: "right".into(),
            minimized: true,
        },
        TrackedWindow {
            hwnd: 3,
            app_id: "pin".into(),
            minimized: false,
        },
    ];
    // A minimized window still counts even when the same app has a hidden
    // window. An app with only a tray window belongs on neither display.
    app.roster.sync(["left", "right", "tray", "pin"]);
    assert!(app.roster.sync_with_tray(
        app.windows.iter().map(|w| w.app_id.as_str()),
        &["tray", "right"],
        |_| true,
    ));
    assert!(app.roster.recent().is_empty());
    app.minimized = vec![2];
    app.display_apps.screens = HashMap::from([(1, screen(-1920)), (2, screen(0)), (3, screen(0))]);
    let ids = |entries: Vec<Entry>| entries.into_iter().filter_map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(
        ids(app.current_entries()),
        ["pin", "left", "right", &super::super::window_id(2)]
    );
    assert_eq!(ids(app.entries_on_display(screen(-1920))), ["pin", "left"]);
    assert_eq!(
        ids(app.entries_on_display(screen(0))),
        ["pin", "right", &super::super::window_id(2)]
    );
    assert_eq!(
        app.windows_of_on("right", Some(screen(-1920))),
        Vec::<isize>::new()
    );
    assert_eq!(app.windows_of_on("right", Some(screen(0))), [2]);
    assert!(!app.entries_on_display(screen(-1920))[0].running);
    assert!(app.entries_on_display(screen(0))[0].running);
    assert_eq!(app.windows.len(), 3);
    app.config.dock_all_displays = true;
    app.entries = app.entries_on_display(screen(-1920));
    app.prepare_assets(
        48,
        1.0,
        crate::appearance::resolve(muelle_config::Appearance::Dark, false, true),
        muelle_core::frame::DockEdge::Bottom,
    );
    assert!(
        app.assets.contains_key("right"),
        "a mirror needs icons absent from the primary Dock"
    );
    // Moving a minimized window changes only the monitor's presentation.
    app.display_apps.screens.insert(2, screen(-1920));
    assert_eq!(ids(app.entries_on_display(screen(0))), ["pin"]);
    assert_eq!(app.windows_of_on("right", Some(screen(-1920))), [2]);
    assert_eq!(app.roster.pinned(), &[String::from("pin")]);
    app.windows.push(TrackedWindow {
        hwnd: 4,
        app_id: "right".into(),
        minimized: false,
    });
    app.display_apps.screens.insert(4, screen(0));
    assert_eq!(app.windows_of_on("right", Some(screen(-1920))), [2]);
    assert_eq!(app.windows_of_on("right", Some(screen(0))), [4]);
    // Simulate the pin hiding in the tray, with its running state retained.
    app.windows.retain(|window| window.app_id != "pin");
    for display in [screen(-1920), screen(0)] {
        assert!(app.entries_on_display(display)[0].running);
    }
    app.roster
        .sync(app.windows.iter().map(|window| window.app_id.as_str()));
    for display in [screen(-1920), screen(0)] {
        assert!(!app.entries_on_display(display)[0].running);
    }
    // Disabled mode does not even enqueue native monitor reads.
    app.config.dock_apps = DockApps::All;
    assert_eq!(app.windows_of_on("right", Some(screen(-1920))), [2, 4]);
    assert!(!app.queue_display_app(1));
    assert!(app.sync_display_apps());
    assert!(app.display_apps.screens.is_empty());
    assert_eq!(
        ids(app.entries_on_display(screen(-1920))),
        ids(app.entries_on_display(screen(0)))
    );
    Ok(())
}

#[test]
#[ignore = "Owned hidden test window only; no user window, taskbar or display settings changes"]
fn native_window_display_changes_are_coalesced_and_minimized_windows_keep_their_display()
-> anyhow::Result<()> {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            SW_HIDE, SW_SHOWMINNOACTIVE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
        },
    };
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.dock_apps = DockApps::Display;
    let hwnd = app.input;
    let raw = hwnd.0 as isize;
    app.windows = vec![TrackedWindow {
        hwnd: raw,
        app_id: "test".into(),
        minimized: false,
    }];
    let displays = system::monitor_rects();
    assert!(!displays.is_empty());
    for display in &displays {
        unsafe {
            SetWindowPos(
                hwnd,
                None::<HWND>,
                display.left + 50,
                display.top + 50,
                64,
                64,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?;
        }
        app.display_apps = DisplayApps::default();
        assert!(app.sync_display_apps());
        assert_eq!(app.display_apps.screens.get(&raw), Some(display));
        // A stale assignment is corrected by one coalesced event query.
        app.display_apps.screens.insert(raw, screen(500_000));
        assert!(app.queue_display_app(raw));
        for _ in 0..100 {
            assert!(!app.queue_display_app(raw));
        }
        assert!(!app.queue_display_app(0));
        assert_eq!(app.display_apps.pending.len(), 1);
        assert!(app.flush_display_apps());
        assert_eq!(app.display_apps.screens.get(&raw), Some(display));
        assert!(!app.flush_display_apps());
        // A move reported while the app state was busy is kept, not dropped:
        // the next flush corrects the stale assignment the same way.
        app.display_apps.screens.insert(raw, screen(500_000));
        defer_display_app(raw);
        defer_display_app(0);
        assert!(app.display_apps.pending.is_empty());
        assert!(app.flush_display_apps());
        assert_eq!(app.display_apps.screens.get(&raw), Some(display));
        assert!(!app.flush_display_apps());
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        assert_eq!(system::window_screen(raw), Some(*display));
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    assert_eq!(system::window_screen(0), None);
    eprintln!(
        "validated monitor lookup and minimized restore placement on {} connected display(s)",
        displays.len()
    );
    Ok(())
}
