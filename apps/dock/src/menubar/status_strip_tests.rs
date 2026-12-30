//! Off-screen compositor tests. No HWND, input, accounts or provider traffic.
use super::*;
use crate::menubar::{AccessoryReading, Status};
use anyhow::Context as _;
use muelle_shell::status::{Privacy, TaskbarButtons, Volume};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};

#[test]
fn adjacent_batteries_have_one_hit_box_without_swallowing_other_buttons() {
    let mut zones = vec![];
    let mouse = Action::Accessory(Some(AccessoryKind::Mouse));
    let keyboard = Action::Accessory(Some(AccessoryKind::Keyboard));
    push_status_zone(&mut zones, 130., 192., keyboard);
    push_status_zone(&mut zones, 62., 122., mouse);
    assert_eq!(zones, vec![(62., 192., Action::Accessory(None))]);
    push_status_zone(&mut zones, 35., 60., Action::Sound);
    push_status_zone(&mut zones, 0., 34., mouse);
    assert_eq!(zones.len(), 3);
    assert_eq!(zones[1].2, Action::Sound);
}

fn fixture() -> StatusKey {
    // The live key copies the already normalized Layout from Look. Parsing
    // configuration per draw here would measure work neither path performs.
    static LAYOUT: std::sync::LazyLock<super::super::layout::Layout> =
        std::sync::LazyLock::new(Default::default);
    StatusKey {
        layout: *LAYOUT,
        liquid: false,
        size: 1.0,
        clock_scale: 1.0,
        ink: Ink::Light,
        notifications: true,
        unread: false,
        silenced: false,
        status: Status {
            bluetooth_on: true,
            network: Network::Ethernet,
            volume: Some(Volume {
                muted: false,
                level: 2,
                percent: 50,
            }),
            buttons: TaskbarButtons {
                search: true,
                task_view: false,
                widgets: false,
            },
            privacy: Privacy {
                microphone: false,
                camera: false,
            },
            battery_percentage: false,
            clock_seconds: true,
        },
        battery: None,
        weather: None,
        accessories: [
            Some(AccessoryReading {
                last_known: false,
                charging: false,
                kind: AccessoryKind::Mouse,
                percent: Some(66),
            }),
            None,
            None,
        ],
        input: Some("中".to_owned()),
        tray: Default::default(),
    }
}

#[test]
fn liquid_symbols_keep_volume_states_and_status_hit_geometry() -> Result<()> {
    // The preceding menu preview can be shutting down its own dispatcher.
    // Give this native graphics fixture a private STA and drain it before exit.
    std::thread::Builder::new()
        .name("liquid-symbols".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(check_liquid_symbols)?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn check_liquid_symbols() -> Result<()> {
    eprintln!("liquid symbols: creating private dispatcher");
    // SAFETY: This is a new thread, used only for offscreen brushes.
    let queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let result = check_liquid_geometry(&gfx);
    eprintln!("liquid symbols: releasing compositor");
    drop(gfx);
    crate::gfx::visual_test::pump();
    let _shutdown = queue.ShutdownQueueAsync()?;
    crate::gfx::visual_test::pump();
    result
}

fn check_liquid_geometry(gfx: &Gfx) -> Result<()> {
    let geometry = |strip: StatusStrip| {
        strip
            .items
            .into_iter()
            .map(|(b, a)| (a, b.width, b.height))
            .collect::<Vec<_>>()
    };
    for size in [1., 1.5, 2.4] {
        let mut key = fixture();
        key.size = size;
        key.status.privacy.camera = true;
        check_weather_strip(gfx, key.clone())?;
        eprintln!("liquid symbols: reference at {size}");
        let original = geometry(StatusStrip::draw(gfx, key.clone(), "12:30")?);
        key.liquid = true;
        for level in 0..=5 {
            key.status.volume = (level < 5).then_some(Volume {
                muted: level == 4,
                level: level.min(3),
                percent: 50,
            });
            eprintln!("liquid symbols: size={size}, volume={level}");
            assert_eq!(geometry(StatusStrip::draw(gfx, key.clone(), "12:30")?), original);
        }
        gfx.flush_released_drawings()?;
        crate::gfx::visual_test::pump();
    }
    gfx.check_device()
}

fn check_weather_strip(gfx: &Gfx, mut key: StatusKey) -> Result<()> {
    let mut slot = None;
    let scale = key.size;
    let initial = StatusStrip::prepare(&mut slot, gfx, key.clone(), "12:30")?;
    assert!(!initial.items.iter().any(|(_, a)| *a == Action::Weather));
    let mut previous = None;
    for degrees in ["−12°", "10°"] {
        key.weather = Some(Arc::new(super::super::BarWeather {
            glyph: crate::gfx::WeatherGlyph::Snow,
            degrees: degrees.into(),
            tip: format!("Snow · {degrees}"),
        }));
        let strip = StatusStrip::prepare(&mut slot, gfx, key.clone(), "12:30")?;
        assert_eq!(strip.items.iter().filter(|(_, a)| *a == Action::Weather).count(), 1);
        let label = &strip.labels.iter().find(|(a, _)| *a == Action::Weather)
            .context("missing temperature")?.1;
        assert!(label.width > 0. && previous.as_ref() != Some(&label.brush));
        previous = Some(label.brush.clone());
        for width in [180., 320., 1050.] {
            let space = width * scale;
            let fit = strip.fit(space, 16. * scale, 5. * scale, 5. * scale);
            let mut used = 0.;
            for (icon, a) in &strip.items {
                if fit.collapsed.contains(a) {
                    continue;
                }
                used += icon.width + fit.gap;
                if fit.labels && let Some((_, label)) = strip.labels.iter().find(|(b, _)| b == a) {
                    used += label.width + 5. * scale;
                }
            }
            assert!(used <= space + 0.01);
            if width > 1000. {
                assert!(fit.labels && !fit.collapsed.contains(&Action::Weather));
            }
        }
    }
    key.weather = None;
    let off = StatusStrip::prepare(&mut slot, gfx, key, "12:30")?;
    assert!(!off.items.iter().any(|(_, a)| *a == Action::Weather));
    assert!(!off.labels.iter().any(|(a, _)| *a == Action::Weather));
    Ok(())
}

#[test]
fn status_strip_reuses_only_matching_artwork_and_clock() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut slot = None;
    let initial = StatusStrip::prepare(&mut slot, &gfx, fixture(), "09:30:00")?;
    let bell = initial.items[0].0.brush.clone();
    let time = initial.items[initial.clock_index.context("missing clock")?]
        .0
        .brush
        .clone();
    let original = initial
        .items
        .iter()
        .map(|(label, action)| (*action, label.width, label.height))
        .collect::<Vec<_>>();
    let unchanged = StatusStrip::prepare(&mut slot, &gfx, fixture(), "09:30:00")?;
    assert!(
        unchanged.items[unchanged.clock_index.context("missing clock")?]
            .0
            .brush
            == time
    );
    let next = StatusStrip::prepare(&mut slot, &gfx, fixture(), "09:30:01")?;
    assert!(next.items[0].0.brush == bell);
    assert!(
        next.items[next.clock_index.context("missing clock")?]
            .0
            .brush
            != time
    );
    let redrawn = StatusStrip::draw(&gfx, fixture(), "09:30:01")?;
    for ((a, action), (b, other)) in next.items.iter().zip(&redrawn.items) {
        assert_eq!((a.width, a.height, action), (b.width, b.height, other));
    }
    assert_eq!(next.items.len(), original.len());
    assert_eq!(next.labels.len(), 1);
    let mutations: [fn(&mut StatusKey); 12] = [
        |k| k.liquid = true,
        |k| k.size = 1.25,
        |k| k.ink = Ink::Dark,
        |k| k.unread = true,
        |k| k.clock_scale = 1.25,
        |k| k.status.network = Network::Offline,
        |k| k.input = Some("EN".into()),
        |k| k.accessories = [None; 3],
        |k| {
            k.battery = Some(system::Battery {
                percent: 9,
                charging: true,
                saver: false,
            })
        },
        |k| k.notifications = false,
        |k| k.status.privacy.microphone = true,
        |k| k.status.volume = None,
    ];
    for mutate in mutations {
        let old = StatusStrip::prepare(&mut slot, &gfx, fixture(), "09:30:00")?.items[0]
            .0
            .brush
            .clone();
        let mut key = fixture();
        mutate(&mut key);
        let updated = StatusStrip::prepare(&mut slot, &gfx, key, "09:30:00")?;
        assert!(updated.items[0].0.brush != old);
    }
    let mut key = fixture();
    let prefs = muelle_config::MenuBarLayout {
        hidden: vec!["clock".into(), "bluetooth".into()],
        order: vec!["center".into(), "sound".into(), "network".into()],
        combined: true,
        percent: false,
        ..Default::default()
    };
    key.layout = (&prefs).into();
    let compact = StatusStrip::prepare(&mut slot, &gfx, key.clone(), "12:31")?;
    assert!(compact.clock_index.is_none());
    assert!(compact.labels.is_empty());
    assert!(
        compact
            .items
            .iter()
            .any(|(_, a)| *a == Action::Accessory(None))
    );
    assert!(
        compact
            .items
            .iter()
            .all(|(_, a)| !matches!(a, Action::Clock | Action::Bluetooth))
    );
    assert_eq!(
        compact.items.last().context("missing quick settings")?.1,
        Action::QuickSettings
    );
    let next = StatusStrip::prepare(&mut slot, &gfx, key, "12:32")?;
    let fit = next.fit(105., 16., 5., 4.);
    assert!(!fit.collapsed.contains(&Action::QuickSettings));
    assert!(fit.collapsed.contains(&Action::Accessory(None)));
    let used: f32 = next
        .items
        .iter()
        .filter(|(_, a)| !fit.collapsed.contains(a))
        .map(|(b, _)| b.width + fit.gap)
        .sum();
    assert!(used <= 105.);
    if std::env::var_os("MUELLE_MEASURE_STRIP").is_some() {
        compare_redraws(&gfx)?;
    }
    Ok(())
}

/// Interleave rebuilding the original row and reusing it with identical clocks.
/// Includes key construction, visual creation and brush binding on both sides.
fn compare_redraws(gfx: &Gfx) -> Result<()> {
    let clocks = (0..60).map(|s| format!("09:30:{s:02}")).collect::<Vec<_>>();
    let root = gfx.compositor.CreateContainerVisual()?;
    let visuals = root.Children()?;
    let baseline = StatusStrip::draw(gfx, fixture(), &clocks[0])?;
    let brush_count = baseline.items.len() + baseline.labels.len();
    let bytes = baseline
        .items
        .iter()
        .map(|(b, _)| b)
        .chain(baseline.labels.iter().map(|(_, b)| b))
        .map(|b| (b.width * b.height) as u64 * 4)
        .sum::<u64>();
    let measure = |cached: bool, ticking: bool| -> Result<u128> {
        let mut slot = None;
        let start = Instant::now();
        for clock in &clocks {
            if !cached {
                slot = None;
            }
            let strip = StatusStrip::prepare(
                &mut slot,
                gfx,
                fixture(),
                if ticking { clock } else { &clocks[0] },
            )?;
            visuals.RemoveAll()?;
            for item in strip
                .items
                .iter()
                .map(|(b, _)| b)
                .chain(strip.labels.iter().map(|(_, b)| b))
            {
                let v = gfx.compositor.CreateSpriteVisual()?;
                v.SetSize(Vector2::new(item.width, item.height))?;
                v.SetBrush(&item.brush)?;
                visuals.InsertAtTop(&v)?;
            }
        }
        gfx.flush_released_drawings()?;
        Ok(start.elapsed().as_micros())
    };
    for ticking in [false, true] {
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..8 {
            for pass in 0..=1 {
                let i = (round + pass) % 2;
                let us = measure(i == 1, ticking)?;
                if round != 0 {
                    times[i].push(us);
                }
            }
        }
        eprintln!(
            "MUELLE_STRIP ticking={ticking} draws=60 brushes={brush_count} pixels_bytes={bytes} uncached_us={:?} cached_us={:?}",
            times[0], times[1]
        );
    }
    gfx.check_device()
}

#[test]
fn companion_keeps_its_side_of_the_quota_capsule_through_a_title_change() {
    use super::{Span, walk_gap};
    let obstacles = [
        Span {
            left: 1817.,
            right: 2050.,
        },
        Span {
            left: 1840.,
            right: 1940.,
        },
        Span::default(),
    ];
    let gap = |prev, start| walk_gap(prev, start, 3540., obstacles, 32., 240.);
    let first = gap(Span::default(), 210.);
    assert_eq!(
        first,
        Span {
            left: 242.,
            right: 1785.
        }
    );
    let shifted = gap(first, 355.);
    assert_eq!(
        shifted,
        Span {
            left: 387.,
            right: 1785.
        }
    );
    let blocked = gap(shifted, 1600.);
    assert_eq!(
        blocked,
        Span {
            left: 2082.,
            right: 3508.
        }
    );
    assert_eq!(gap(blocked, 210.), blocked);
    assert_eq!(gap(first, 3400.), Span::default());
}
