use super::*;

#[test]
fn home_moves_the_camera_and_back_moves_the_bee() {
    let mut l = Life::default();
    l.step(7.);
    let origin = l.hero();
    l.act(Act::Place(Place::Neighbor), true);
    assert_eq!(l.trip.expect("leaving").origin, origin);
    assert_eq!(l.frame_ms(), 16);
    l.step(DOOR - 0.01);
    assert_eq!(l.showing(), Place::Home);
    l.step(0.1);
    assert_eq!(l.showing(), Place::Hall);
    l.act(Act::Home, true);
    assert!(!l.follow && l.away());
    assert_eq!(l.showing(), Place::Home);
    let before = l.time;
    l.act(Act::Decorate, true);
    l.step(LAND);
    assert_eq!(l.time, before);
    l.act(Act::Finish(false), true);
    l.act(Act::Track, true);
    assert_eq!(l.showing(), Place::Hall);
    l.step(LAND);
    assert_eq!(l.loc, Place::Neighbor);
    l.act(Act::Back, true);
    assert_eq!(l.heading(), Some(Place::Home));
    l.step(HALL);
    assert_eq!(l.showing(), Place::Hall);
    l.step(LAND);
    assert!(l.follow && !l.away());
    assert_eq!(l.loc, Place::Home);
}

#[test]
fn pause_redirect_and_queue_a_return_after_entering() {
    let mut l = Life::default();
    l.act(Act::Place(Place::Cafe), true);
    l.step(HALL);
    l.act(Act::Pause, true);
    assert_eq!(l.frame_ms(), 0);
    l.step(100.);
    assert_eq!(l.time, HALL);
    l.act(Act::Place(Place::Cinema), true);
    assert!(!l.paused);
    assert_eq!(l.heading(), Some(Place::Cinema));
    l.step(EXIT - HALL + 0.1);
    l.act(Act::Place(Place::Pub), true);
    assert_eq!(l.heading(), Some(Place::Cinema));
    l.act(Act::Back, true);
    assert!(l.returning());
    l.step(LAND - EXIT);
    assert_eq!(l.loc, Place::Cinema);
    assert_eq!(l.heading(), Some(Place::Home));
    l.step(LAND + 0.1);
    assert!(!l.away() && !l.returning());
}

#[test]
fn decoration_rolls_back_lost_capture_and_cancel_and_clamps_the_floor() {
    let mut l = Life::default();
    let original = l.prefs;
    assert!(!l.press(166., 165.));
    l.act(Act::Decorate, true);
    assert_eq!(l.frame_ms(), 0);
    assert!(l.press(166., 165.));
    assert!(l.drag(200., 133.));
    assert!(!l.drag(f32::NAN, 10.));
    assert_eq!(l.decor().floor[0], Some((211, 168)));
    assert!(l.release(None));
    assert!(!l.dragging());
    assert_eq!(l.decor(), &original.decor);
    l.act(Act::Scene(50., 117.), true);
    assert_eq!(l.decor().look[0], 1);
    l.act(Act::Item(6), true);
    l.act(Act::Option(0), true);
    assert!(l.press(70., 132.));
    assert!(l.release(Some((999., 999.))));
    assert_eq!(l.decor().floor[1], Some((326, 182)));
    assert_eq!(l.prefs, original);
    l.act(Act::Finish(false), true);
    assert_eq!(l.prefs, original);
    l.act(Act::Decorate, true);
    for i in 0..6 {
        l.act(Act::Item(i), true);
        l.act(Act::Option(2), true);
    }
    l.act(Act::Item(6), true);
    for i in 0..3 {
        l.act(Act::Option(i), true);
    }
    assert!(l.press(71., 145.));
    assert!(l.drag(204., 148.));
    assert!(l.release(Some((206., 149.))));
    assert_eq!(
        l.decor().look[1],
        2,
        "a drag over the rug must not cycle its color"
    );
    assert_eq!(l.decor().floor[1], Some((206, 168)));
    l.act(Act::Finish(true), true);
    assert!(l.editor.is_none());
    assert_eq!(l.prefs.decor.look, [2; 6]);
    assert_eq!(
        l.prefs.decor.floor,
        [
            Some((177, 177)),
            Some((206, 168)),
            Some((231, 167)),
            Some((269, 160))
        ]
    );
    assert!(l.prefs.decor.validate());
}

#[test]
fn a_guest_first_flies_by_the_window_then_leaves_and_the_bee_explores() {
    let mut l = Life::default();
    l.step(11.99);
    assert!(!l.visiting());
    l.step(0.1);
    assert_eq!(l.status(), "快看窗外");
    l.step(5.);
    assert_eq!(l.status(), "朋友来串门啦");
    l.step(10.);
    assert!(!l.visiting());
    l.step(10.);
    for place in [
        Place::Cafe,
        Place::Neighbor,
        Place::Pub,
        Place::Cinema,
        Place::Home,
    ] {
        assert_eq!(l.heading(), Some(place));
        l.step(LAND + 0.01);
        assert_eq!(l.showing(), place);
        assert_eq!(l.loc, place);
        l.step(24.1);
    }
}

#[test]
fn settling_and_waking_have_real_transitions_even_with_an_empty_feed() {
    let mut l = Life::default();
    l.act(Act::Scene(65., 106.), true);
    assert_eq!(l.pose, Pose::Settling);
    assert!(l.hero().0 > 160.);
    l.step(0.9);
    let before = l.hero();
    l.act(Act::Nap, true);
    assert_eq!(
        l.hero(),
        before,
        "a second tap must not restart the approach"
    );
    l.step(1.1);
    assert_eq!(l.pose, Pose::Settling);
    assert!((l.hero().0 - 68.).abs() < 0.01);
    l.step(0.5);
    assert_eq!(l.pose, Pose::Sleeping);
    assert_eq!(l.frame_ms(), 90);
    l.act(Act::Invite, true);
    assert!(!l.visiting());
    l.act(Act::Nap, true);
    assert_eq!(l.pose, Pose::Waking);
    l.step(1.9);
    assert_eq!(l.pose, Pose::Awake);
    l.act(Act::Nap, false);
    assert_eq!(l.pose, Pose::Sleeping);
    assert!(l.time - l.since > 0.35);
    l.act(Act::Place(Place::Cinema), false);
    assert_eq!(l.showing(), Place::Cinema);
    assert!(!l.film);
    l.act(Act::Scene(165., 55.), false);
    assert!(l.film);
    l.act(Act::Back, false);
    assert!(!l.away());
}
