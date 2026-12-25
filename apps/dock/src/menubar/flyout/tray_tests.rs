//! The same hit testing, layout and button-up decision as the native window.
//! No mouse capture, real applications or user preferences in these tests.
use super::*;
use crate::tray::{Arrange, Slot, Snapshot};

pub(super) fn menu(hidden: u64, pinned: u64, scale: f32, limit: f32) -> (Flyout, Look) {
    let mut v = look(false);
    let mark = Arc::new(muelle_shell::icons::IconImage {
        width: 1,
        height: 1,
        bgra: vec![40, 100, 200, 255],
    });
    v.tray = Snapshot::sample(
        (0..hidden + pinned)
            .map(|id| (id, format!("App {id}"), mark.clone(), id >= hidden, true))
            .collect(),
    );
    let mut f = fixture(Page::Tray);
    f.owner = Action::HiddenIcons;
    f.collapsed.clear();
    f.x = 70.;
    f.y = 42.;
    f.scale = scale;
    f.frame = f.layout(&v, 324., limit, 0.);
    (f, v)
}

fn point(f: &Flyout, pane: usize, row: f32) -> (f32, f32) {
    (
        f.x + 36. * f.scale,
        f.y + (f.frame.panes[pane].top - f.frame.scroll + 31. * row) * f.scale,
    )
}
fn hit(f: &Flyout, pane: usize, row: f32) -> Option<Command> {
    let (x, y) = point(f, pane, row);
    f.at(x, y).map(|i| f.frame.hits[i].command.clone())
}
fn press(f: &mut Flyout, v: &Look, pane: usize, row: f32) -> (f32, f32) {
    let (x, y) = point(f, pane, row);
    f.begin_press(Some(v), x, y);
    assert!(f.ui.tray_drag.is_some());
    (x, y)
}
fn moved(id: u64, from_bar: bool, to_bar: bool, at: Slot) -> Option<Command> {
    Some(Command::Arrange(Arrange::Place {
        id,
        from_bar,
        to_bar,
        at,
    }))
}

#[test]
fn screenshot_size_list_is_bounded_and_hit_testing_tracks_only_visible_rows()
-> std::result::Result<(), &'static str> {
    for dpi in [1., 1.25, 1.5, 2., 2.5] {
        let (mut f, v) = menu(17, 3, dpi, 1020.);
        // Header, two sections, nine rows, dividers, footer, bottom padding.
        assert_eq!(f.frame.h, 42. + 2. * 29. + 9. * 31. + 2. * 11. + 32. + 8.);
        assert_eq!(f.frame.max_scroll(), 0.);
        assert_eq!(f.frame.panes[0].height, 6. * 31.);
        assert_eq!(f.frame.panes[1].height, 3. * 31.);
        assert!(
            !f.frame
                .hits
                .iter()
                .any(|h| matches!(h.command, Command::Arrange(_)))
        );
        let (y, pinned) = (f.frame.panes[0].top + 7., point(&f, 1, 0.5));
        assert_eq!(hit(&f, 0, 0.5), Some(Command::Tray(0)));
        assert_eq!(hit(&f, 1, 0.5), Some(Command::Tray(17)));
        assert_eq!(hit(&f, 0, 6.1), None);
        assert!(f.frame.tray_wheel(y, -120));
        assert_eq!(hit(&f, 0, 0.5), Some(Command::Tray(2)));
        assert!(f.frame.tray_wheel(y, -30));
        assert_eq!(hit(&f, 0, 0.1), Some(Command::Tray(2)));
        assert_eq!(hit(&f, 0, 0.9), Some(Command::Tray(3)));
        f.frame = f.layout(&v, 324., 1020., 0.);
        assert_eq!(hit(&f, 0, 0.9), Some(Command::Tray(3)));
        assert!(f.frame.tray_wheel(y, -2400));
        assert!(!f.frame.tray_wheel(y, -120));
        assert_eq!(hit(&f, 0, 5.5), Some(Command::Tray(16)));
        assert_eq!(hit(&f, 0, -0.1), None);
        assert_eq!(hit(&f, 1, 0.5), Some(Command::Tray(17)));
        assert_eq!(point(&f, 1, 0.5), pinned);
        assert!(matches!(
            f.frame.hits[f
                .frame
                .at(46., f.frame.h - 21.)
                .ok_or("missing taskbar settings row")?]
            .command,
            Command::Open("ms-settings:taskbar")
        ));
        assert!(f.frame.tray_wheel(y, 2400));
        assert_eq!(hit(&f, 0, 0.5), Some(Command::Tray(0)));
    }
    Ok(())
}

#[test]
fn drag_reorders_both_groups_crosses_in_both_directions_and_accepts_an_empty_group() {
    for dpi in [1., 1.25, 1.5, 2.] {
        let (mut f, v) = menu(17, 3, dpi, 800.);
        press(&mut f, &v, 0, 0.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 0, 3.8))),
            moved(0, false, false, Slot::After(3))
        );
        press(&mut f, &v, 1, 2.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 1, 0.1))),
            moved(19, true, true, Slot::Before(17))
        );
        press(&mut f, &v, 0, 1.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 1, 1.2))),
            moved(1, false, true, Slot::Before(18))
        );
        press(&mut f, &v, 1, 0.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 0, 5.9))),
            moved(17, true, false, Slot::After(5))
        );
        let (mut f, v) = menu(5, 0, dpi, 700.);
        press(&mut f, &v, 0, 0.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 1, 0.5))),
            moved(0, false, true, Slot::Empty)
        );
        let (mut f, v) = menu(0, 2, dpi, 700.);
        press(&mut f, &v, 1, 0.5);
        assert_eq!(
            f.finish_press(Some(point(&f, 0, 0.5))),
            moved(0, true, false, Slot::Empty)
        );
    }
}

#[test]
fn click_is_distinct_from_returned_drag_capture_loss_outside_release_and_removed_source()
-> std::result::Result<(), &'static str> {
    let (mut f, mut v) = menu(17, 3, 2., 600.);
    let p = press(&mut f, &v, 0, 1.5);
    assert_eq!(f.finish_press(Some(p)), Some(Command::Tray(1)));
    let p = press(&mut f, &v, 0, 1.5);
    let row = f.ui.tray_drag.as_mut().ok_or("missing tray drag")?;
    assert!(row.moved((p.0 + 100., p.1), (136., 115.)));
    assert_eq!(f.finish_press(Some(p)), None);
    press(&mut f, &v, 0, 1.5);
    assert_eq!(f.finish_press(None), None);
    assert!(f.ui.tray_drag.is_none() && f.pressed.is_none() && f.ui.press.is_none());
    press(&mut f, &v, 0, 1.5);
    assert_eq!(f.finish_press(Some((f.x - 4., p.1 + 125.))), None);
    press(&mut f, &v, 0, 1.5);
    assert_eq!(
        f.finish_press(Some((f.x + 19., f.y + (f.frame.h - 22.) * f.scale))),
        None
    );
    press(&mut f, &v, 0, 1.5);
    v.tray = Snapshot::sample(
        v.tray
            .all()
            .iter()
            .filter(|i| i.id != 1)
            .map(|i| (i.id, i.name.clone(), i.image.clone(), i.on_bar, true))
            .collect(),
    );
    f.frame = f.layout(&v, 324., 600., 0.);
    assert_eq!(f.finish_press(Some(point(&f, 1, 0.5))), None);
    Ok(())
}

#[test]
fn small_screen_wheel_and_drag_edges_are_local_to_each_group() {
    let (mut f, v) = menu(40, 30, 1.5, 311.);
    assert!(f.frame.h <= 311. && f.frame.max_scroll() == 0.);
    let y = f.frame.panes[1].top + 1.;
    assert!(f.frame.tray_wheel(y, -120));
    assert_eq!(f.frame.panes[0].offset, 0.);
    assert_eq!(hit(&f, 1, 0.5), Some(Command::Tray(42)));
    press(&mut f, &v, 1, 0.5);
    let bottom = f.frame.panes[0].bottom();
    assert!(!f.frame.tray_edge_scroll((-1., bottom - 1.)));
    assert!(f.frame.tray_edge_scroll((21., bottom - 1.)));
    assert_eq!(f.frame.panes[1].offset, 62.);
    assert_eq!(hit(&f, 0, 0.5), Some(Command::Tray(1)));
    assert_eq!(
        f.finish_press(Some(point(&f, 0, 0.2))),
        moved(42, true, false, Slot::Before(1))
    );
    f.ui.focus = f
        .frame
        .hits
        .iter()
        .position(|h| h.command == Command::Tray(38));
    f.step(1);
    let last = f.frame.panes[0].height / 31. - 0.5;
    assert_eq!(hit(&f, 0, last), Some(Command::Tray(39)));
    assert_eq!(
        f.tray_key_move(0x26),
        Some(Arrange::Place {
            id: 39,
            from_bar: false,
            to_bar: false,
            at: Slot::Before(38)
        })
    );
    assert_eq!(
        f.tray_key_move(0x27),
        Some(Arrange::Place {
            id: 39,
            from_bar: false,
            to_bar: true,
            at: Slot::After(69)
        })
    );
}

#[test]
fn context_handoff_is_scoped_to_the_tray_and_releases_on_an_unrelated_switch() {
    let (mut f, _) = menu(17, 3, 2., 720.);
    let previous = f.foreground;
    assert!(!f.tray_handoff(42));
    let mut handoff = tray_page::ContextMenu::new();
    assert!(handoff.accepts(0, previous, false));
    assert!(handoff.accepts(42, previous, false));
    assert!(handoff.accepts(42, previous, false));
    assert!(handoff.accepts(52, previous, true));
    assert!(handoff.accepts(52, previous, false));
    assert!(!handoff.accepts(62, previous, false));
    f.tray_context = Some(handoff);
    assert!(f.tray_handoff(52));
    f.go(Page::Accessories, 0.);
    assert!(f.tray_context.is_none());
    assert!(!f.tray_handoff(52));
}
