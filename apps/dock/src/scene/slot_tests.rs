//! Same inputs as the production renderer. The oracle writes every property.
use super::*;
use muelle_core::{
    layout::{Metrics, layout},
    magnify::{Magnifier, magnify},
};
use std::time::{Duration, Instant};

const FRAMES: usize = 240;

fn strip(count: usize, scale: f32) -> (Layout, Metrics, Magnifier) {
    let config = muelle_config::Config {
        icon_size: 56,
        magnified_size: 76,
        magnification: true,
        ..Default::default()
    };
    let (gap, padding) = muelle_config::DockDensity::Normal.spacing();
    let metrics = Metrics {
        icon: config.effective_icon_size() as f32,
        gap,
        padding,
        ..Metrics::DEFAULT
    }
    .scaled(scale);
    let mag = Magnifier {
        range: 3.0 * (metrics.icon + metrics.gap),
        max_scale: config.max_scale(),
    };
    (layout(&vec![ItemKind::Icon; count], &metrics), metrics, mag)
}

fn trajectory(
    dock: &Layout,
    metrics: Metrics,
    mag: &Magnifier,
    i: usize,
    motion: &str,
) -> (Magnified, f32, f32) {
    let t = i as f32 / (FRAMES - 1) as f32;
    let step = metrics.icon + metrics.gap;
    let first = metrics.padding + metrics.icon * 0.5;
    let cursor = match motion {
        "sweep" => first + (dock.slots.len() - 1) as f32 * step * t,
        _ => dock.width * 0.5 + (2.0 * t - 1.0) * step,
    };
    let (strength, lift) = if motion == "bounce" {
        (
            0.0,
            20.0 * metrics.icon / 56.0 * (std::f32::consts::TAU * t).sin(),
        )
    } else {
        (1.0, 0.0)
    };
    (magnify(dock, cursor, strength, mag), cursor, lift)
}

fn change(slot: &mut SlotValues, write: SlotWrite, calls: &mut [usize; 3]) {
    match write {
        SlotWrite::Offset(x, y) => {
            slot.offset = (x, y);
            calls[0] += 1;
        }
        SlotWrite::Size(w, h) => {
            slot.size = (w, h);
            calls[1] += 1;
        }
        SlotWrite::Opacity(a) => {
            slot.opacity = a;
            calls[2] += 1;
        }
    }
}

const BLANK: SlotValues = SlotValues {
    offset: (0., 0.),
    size: (0., 0.),
    opacity: 0.,
};

#[test]
fn mfw7_all_24_trajectories_match_every_property_and_hit() -> Result<()> {
    let mut groups = 0;
    for count in [10, 24, 100, 1000] {
        for scale in [1., 1.5] {
            let (dock, metrics, mag) = strip(count, scale);
            for motion in ["sweep", "middle", "bounce"] {
                let cache = vec![Cell::new(None); count];
                let mut displayed = vec![BLANK; count];
                let mut calls = [0; 3];
                let mut expected = [0; 3];
                let mut time = Duration::ZERO;
                for i in 0..FRAMES {
                    let (state, cursor, lift) = trajectory(&dock, metrics, &mag, i, motion);
                    let target: Vec<_> = state
                        .rects
                        .iter()
                        .enumerate()
                        .map(|(j, r)| SlotValues {
                            offset: (r.x, r.y - if j == count / 2 { lift } else { 0. }),
                            size: (r.width, r.height),
                            opacity: 1.,
                        })
                        .collect();
                    for (old, next) in displayed.iter().zip(&target) {
                        expected[0] += usize::from(i == 0 || old.offset != next.offset);
                        expected[1] += usize::from(i == 0 || old.size != next.size);
                        expected[2] += usize::from(i == 0 || old.opacity != next.opacity);
                    }
                    let start = Instant::now();
                    for ((next, saved), shown) in target.iter().zip(&cache).zip(&mut displayed) {
                        next.submit(saved, |write| {
                            change(shown, write, &mut calls);
                            Ok(())
                        })?;
                    }
                    time += start.elapsed();
                    assert_eq!(displayed, target, "{count} {scale} {motion} frame {i}");
                    assert_eq!(calls, expected, "missing or redundant property, frame {i}");
                    let hit = displayed.iter().position(|slot| {
                        cursor >= slot.offset.0 - metrics.gap / 2.0
                            && cursor < slot.offset.0 + slot.size.0 + metrics.gap / 2.0
                    });
                    assert_eq!(state.icon_at(&dock, cursor, metrics.gap), hit);
                }
                let before = count * FRAMES * 3;
                let after = calls.iter().sum::<usize>();
                assert!(after < before);
                assert_eq!(calls[2], count);
                if motion == "bounce" {
                    assert_eq!(calls[1], count);
                    assert!(calls[0] <= count + FRAMES - 1);
                }
                eprintln!(
                    "slots={count} scale={scale} {motion} before={before} after={after} writes={calls:?} compare_and_record={time:?} extra_bytes_per_slot={}",
                    size_of::<Cell<Option<SlotValues>>>()
                );
                groups += 1;
            }
        }
    }
    assert_eq!(groups, 24);
    Ok(())
}

#[test]
fn mfw7_failed_setter_replays_the_slot_even_when_the_next_target_reverts() -> Result<()> {
    let original = SlotValues {
        offset: (1., 2.),
        size: (56., 56.),
        opacity: 1.,
    };
    let changed = SlotValues {
        offset: (1.000001, 2.),
        size: (57., 57.),
        opacity: 0.35,
    };
    for fail in 0..3 {
        for recover in [original, changed] {
            let saved = Cell::new(Some(original));
            let mut shown = original;
            let mut attempts = 0;
            let error = changed.submit(&saved, |write| {
                let index = attempts;
                attempts += 1;
                anyhow::ensure!(index != fail, "injected failure");
                change(&mut shown, write, &mut [0; 3]);
                Ok(())
            });
            assert!(error.is_err());
            assert_eq!(attempts, fail + 1);
            assert_eq!(saved.get(), None);
            let mut writes = [0; 3];
            recover.submit(&saved, |write| {
                change(&mut shown, write, &mut writes);
                Ok(())
            })?;
            assert_eq!(writes, [1; 3]);
            assert_eq!(shown, recover);
            recover.submit(&saved, |_| anyhow::bail!("stable frame wrote again"))?;
        }
    }
    Ok(())
}

fn values(visual: &SpriteVisual) -> Result<SlotValues> {
    let pos = visual.Offset()?;
    let size = visual.Size()?;
    Ok(SlotValues {
        offset: (pos.X, pos.Y),
        size: (size.X, size.Y),
        opacity: visual.Opacity()?,
    })
}

fn build(gfx: &Gfx, dock: &Layout, frame: DockFrame, scale: f32) -> Result<Scene> {
    Scene::build(
        gfx,
        &SceneInput {
            layout: dock,
            contents: &vec![SlotContent::default(); dock.slots.len()],
            theme: Theme::new(Look {
                material: Material::Standard,
                light: false,
                glass: Glass::Solid,
            }),
            scale,
            frame,
            shimmer_enabled: false,
            holiday_theme: false,
            remove_label: None,
        },
    )
}

#[test]
#[ignore = "Offscreen Composition visuals only, no HWND or input"]
fn mfw7_native_scene_matches_full_setters_across_drag_reorder_and_rebuild() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let mut groups = Vec::with_capacity(12);
    for scale in [1., 1.25, 1.5, 2.] {
        // No state from the previous compositor may suppress the first frame.
        let gfx = Gfx::new()?;
        let (dock, metrics, mag) = strip(10, scale);
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let frame = DockFrame::new(edge, (10.5, 15.75), dock.height);
            let mut scene = build(&gfx, &dock, frame, scale)?;
            let refs = (0..10)
                .map(|_| gfx.compositor.CreateSpriteVisual())
                .collect::<windows::core::Result<Vec<_>>>()?;
            let mut counts = [0; 3];
            let mut old = [BLANK; 10];
            let mut scene_times = Vec::new();
            let mut full_times = Vec::new();
            let mut delta_times = Vec::new();
            // Time the same three setters with and without comparison on
            // equivalent standalone visuals, separately from the whole scene.
            let deltas = (0..10)
                .map(|_| gfx.compositor.CreateSpriteVisual())
                .collect::<windows::core::Result<Vec<_>>>()?;
            let saved = [const { Cell::new(None) }; 10];
            for i in 0..FRAMES {
                let (mut state, cursor, lift) = trajectory(
                    &dock,
                    metrics,
                    &mag,
                    i,
                    if i < 160 { "sweep" } else { "bounce" },
                );
                let drag = match i {
                    33..=62 => Some(Drag {
                        index: 3,
                        center: (cursor, -18.),
                        removing: i >= 50,
                        ghost: false,
                    }),
                    63..=87 => Some(Drag {
                        index: 3,
                        center: (0., 0.),
                        removing: i == 87,
                        ghost: true,
                    }),
                    _ => None,
                };
                if (88..100).contains(&i) {
                    state.rects.swap(2, 3);
                }
                if i == 100 {
                    scene = build(&gfx, &dock, frame, scale)?;
                    counts = [0; 3];
                }
                let mut lifts = [0.; 10];
                lifts[5] = lift;
                let snap = i >= 226;
                let visible = !(178..189).contains(&i);
                let slide = if visible { 0. } else { dock.height + 42. };
                let start = Instant::now();
                scene.apply(&Frame {
                    state: &state,
                    light: (cursor, 0.),
                    hovered: None,
                    lifts: &lifts,
                    drag,
                    target: drag.map(|_| 4),
                    slide,
                    snap,
                    visible,
                })?;
                scene_times.push(start.elapsed());
                assert_eq!(scene.hidden_at(slide), !visible);
                let target: [SlotValues; 10] = std::array::from_fn(|j| {
                    let mut r = state.rects[j];
                    let mut opacity = 1.;
                    if let Some(d) = drag.filter(|d| d.index == j) {
                        if !d.ghost {
                            r.x = d.center.0 - r.width / 2.;
                            r.y = d.center.1 - r.height / 2.;
                        }
                        opacity = if d.removing {
                            0.55
                        } else if d.ghost {
                            0.35
                        } else {
                            1.
                        };
                    } else {
                        r.y -= lifts[j];
                    }
                    let r = frame.rect(r);
                    let fit = |v: f32| if snap { v.round() } else { v };
                    SlotValues {
                        offset: (fit(r.x), fit(r.y)),
                        size: (fit(r.width), fit(r.height)),
                        opacity,
                    }
                });
                let full = || -> Result<Duration> {
                    let now = Instant::now();
                    for (reference, v) in refs.iter().zip(&target) {
                        reference.SetOffset(v3(v.offset.0, v.offset.1))?;
                        reference.SetSize(v2(v.size.0, v.size.1))?;
                        reference.SetOpacity(v.opacity)?;
                    }
                    Ok(now.elapsed())
                };
                let delta = || -> Result<Duration> {
                    let now = Instant::now();
                    for ((visual, v), cache) in deltas.iter().zip(&target).zip(&saved) {
                        v.submit(cache, |write| {
                            match write {
                                SlotWrite::Offset(x, y) => visual.SetOffset(v3(x, y))?,
                                SlotWrite::Size(w, h) => visual.SetSize(v2(w, h))?,
                                SlotWrite::Opacity(a) => visual.SetOpacity(a)?,
                            }
                            Ok(())
                        })?;
                    }
                    Ok(now.elapsed())
                };
                if i % 2 == 0 {
                    full_times.push(full()?);
                    delta_times.push(delta()?);
                } else {
                    delta_times.push(delta()?);
                    full_times.push(full()?);
                }
                let mut observed = [0; 3];
                for j in 0..10 {
                    let slot = &scene.slots[j];
                    let r = values(&refs[j])?;
                    assert_eq!(values(&slot.visual)?, r, "frame {i} slot {j}");
                    assert_eq!(values(&deltas[j])?, r);
                    counts[0] += usize::from(i == 0 || i == 100 || old[j].offset != r.offset);
                    counts[1] += usize::from(i == 0 || i == 100 || old[j].size != r.size);
                    counts[2] += usize::from(i == 0 || i == 100 || old[j].opacity != r.opacity);
                    old[j] = r;
                    for (sum, n) in observed.iter_mut().zip(slot.writes.get()) {
                        *sum += n;
                    }
                }
                assert_eq!(observed, counts, "frame {i}");
            }
            // Preserve pairing before the existing per-group P95 sorts the samples.
            let pairs: Vec<_> = full_times
                .iter()
                .zip(&delta_times)
                .map(|(full, delta)| [full.as_nanos(), delta.as_nanos()])
                .collect();
            assert_eq!(pairs.len(), FRAMES);
            groups.push((edge, scale, pairs));
            let p95 = |mut samples: Vec<Duration>| {
                samples.sort_unstable();
                samples[(samples.len() * 95).div_ceil(100) - 1]
            };
            eprintln!(
                "{edge:?} scale={scale} scene_p95={:?} full_setters_p95={:?} delta_setters_p95={:?}",
                p95(scene_times),
                p95(full_times),
                p95(delta_times)
            );
        }
    }
    // Emit after every timed run. Each pair is [full, delta] in frame order.
    assert_eq!(groups.len(), 12);
    for (edge, scale, pairs) in &groups {
        eprintln!("mfw7_pairs edge={edge:?} scale={scale} full_delta_ns={pairs:?}");
    }
    for (column, method) in ["full", "delta"].into_iter().enumerate() {
        let mut ns: Vec<_> = groups
            .iter()
            .flat_map(|(_, _, pairs)| pairs.iter().map(|pair| pair[column]))
            .collect();
        assert_eq!(ns.len(), 2880);
        ns.sort_unstable();
        let n = ns.len();
        let total: u128 = ns.iter().sum();
        let median = (ns[n / 2 - 1] + ns[n / 2]) as f64 / 2.0;
        let p95 = ns[(n * 95).div_ceil(100) - 1];
        eprintln!(
            "mfw7_pooled method={method} frames={n} total_ns={total} median_ns={median:.1} p95_ns={p95}"
        );
    }
    Ok(())
}
