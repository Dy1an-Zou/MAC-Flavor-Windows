use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn reply(ticket: Ticket<u32>, value: &str) -> Reply<u32> {
    Reply {
        ticket,
        value: InputReading::Ready(Some(value.into())),
        elapsed: Duration::ZERO,
    }
}

#[test]
fn mfw4_only_one_active_and_latest_target_survives_a_b_a() -> anyhow::Result<()> {
    let mut lane = Latest::default();
    let t = Instant::now();
    lane.observe(Some(1), true);
    let a = lane
        .take(t)
        .ok_or_else(|| anyhow::anyhow!("missing first job"))?;
    for key in 2..=1_000 {
        lane.observe(Some(key), true);
        assert!(lane.take(t).is_none());
        assert_eq!(lane.label(t).as_deref(), Some(UNKNOWN));
    }
    lane.observe(Some(1), false);
    assert!(!lane.finish(reply(a, "ZH:中"), t));
    assert_eq!(lane.label(t).as_deref(), Some(UNKNOWN));
    let current = lane
        .take(t)
        .ok_or_else(|| anyhow::anyhow!("latest target lost"))?;
    assert_eq!(current.key, 1);
    assert_ne!(a.serial, current.serial);
    assert!(!lane.finish(reply(a, "ZH:中"), t));
    assert!(lane.finish(reply(current, "ZH:A"), t));
    assert!(lane.take(t).is_none());
    assert_eq!(lane.label(t).as_deref(), Some("ZH:A"));
    // A queued choice or a destroyed window revokes a same-layout result.
    lane.observe(Some(1), true);
    let old = lane
        .take(t)
        .ok_or_else(|| anyhow::anyhow!("missing poll"))?;
    lane.observe(None, false);
    assert!(!lane.finish(reply(old, "ZH:中"), t));
    assert_eq!(lane.label(t).as_deref(), Some(UNKNOWN));
    assert!(lane.take(t).is_none());
    Ok(())
}

#[test]
fn mfw4_failure_grace_is_short_and_never_crosses_identity() -> anyhow::Result<()> {
    let mut lane = Latest::default();
    let t = Instant::now();
    lane.observe(Some(1), true);
    let job = lane.take(t).ok_or_else(|| anyhow::anyhow!("first job"))?;
    assert!(lane.finish(reply(job, "ZH:中"), t));
    lane.observe(Some(1), true);
    let job = lane.take(t).ok_or_else(|| anyhow::anyhow!("retry job"))?;
    assert!(!lane.finish(
        Reply {
            ticket: job,
            value: InputReading::Unavailable,
            elapsed: Duration::ZERO
        },
        t
    ));
    assert!(!lane.ready);
    assert_eq!(lane.label(t).as_deref(), Some("ZH:中"));
    assert_eq!(lane.label(t + GRACE).as_deref(), Some(UNKNOWN));
    lane.observe(Some(2), true);
    assert_eq!(lane.label(t).as_deref(), Some(UNKNOWN));
    let job = lane.take(t).ok_or_else(|| anyhow::anyhow!("new job"))?;
    let late = t + MAX_AGE + Duration::from_millis(1);
    assert!(!lane.finish(reply(job, "KO:A"), late));
    assert_eq!(lane.label(late).as_deref(), Some(UNKNOWN));
    let retry = lane
        .take(late)
        .ok_or_else(|| anyhow::anyhow!("retry after stale read"))?;
    assert!(lane.finish(
        Reply {
            ticket: retry,
            value: InputReading::Ready(None),
            elapsed: Duration::ZERO
        },
        late
    ));
    assert_eq!(lane.label(late), None);
    assert!(lane.ready);
    Ok(())
}

#[test]
fn mfw4_regular_refresh_and_poll_do_not_starve_or_spin() -> anyhow::Result<()> {
    let mut state = Latest::default();
    let t = Instant::now();
    state.observe(Some(9), true);
    let job = state
        .take(t)
        .ok_or_else(|| anyhow::anyhow!("initial refresh"))?;
    for _ in 0..50 {
        state.observe(Some(9), true);
    }
    assert!(state.finish(reply(job, "JA:あ"), t));
    let recheck = state
        .take(t)
        .ok_or_else(|| anyhow::anyhow!("poll coalesced away"))?;
    state.observe(Some(9), false);
    assert!(state.finish(reply(recheck, "JA:A"), t));
    assert!(state.take(t).is_none());
    assert_eq!(state.label(t).as_deref(), Some("JA:A"));
    Ok(())
}

#[test]
fn mfw4_shutdown_drops_late_read_without_waiting_or_waking_ui() -> anyhow::Result<()> {
    let alive = Arc::new(());
    let calls = Arc::new(AtomicUsize::new(0));
    let woke = calls.clone();
    let (entered, begin) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let reader = Reader::start(
        &alive,
        move |_: u32| {
            let _ = entered.send(());
            let _ = wait.recv_timeout(Duration::from_secs(2));
            InputReading::Ready(Some("JA:A".into()))
        },
        move || {
            woke.fetch_add(1, Ordering::SeqCst);
        },
    )?;
    reader
        .submit
        .try_send(Ticket {
            key: 2,
            serial: 1,
            started: Instant::now(),
        })
        .map_err(|_| anyhow::anyhow!("reader failed to receive job"))?;
    begin.recv_timeout(Duration::from_secs(2))?;
    drop(alive);
    drop(reader.submit);
    release.send(())?;
    assert!(matches!(
        reader.done.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Ok(())
}
