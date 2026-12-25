//! A retained 140 x 23 camera. Windows Composition advances the wing strip,
//! parallax and reply bubbles. Neither the bar nor Rust runs a frame timer.
use super::{
    art::{Art, Part},
    director::{Frame, Scene, TRIP},
    model::State,
};
use crate::gfx::Gfx;
use anyhow::Result;
use std::time::Instant;
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{
            AnimationIterationBehavior, Compositor, ContainerVisual, Visual, VisualCollection,
        },
    },
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

fn position(x: f32, y: f32) -> Vector3 {
    Vector3::new(x, y, 0.)
}
fn time(ms: i64) -> TimeSpan {
    TimeSpan {
        Duration: ms * 10000,
    }
}

fn drift(
    c: &Compositor,
    visual: &Visual,
    ms: i64,
    steps: i32,
    repeat_after: Option<i64>,
    points: &[(f32, f32, f32)],
) -> Result<()> {
    let anim = c.CreateVector3KeyFrameAnimation()?;
    if steps > 0 {
        let step = c.CreateStepEasingFunctionWithStepCount(steps)?;
        step.SetIsFinalStepSingleFrame(true)?;
        for &(t, x, y) in points {
            anim.InsertKeyFrameWithEasingFunction(t, position(x, y), &step)?
        }
    } else {
        let linear = c.CreateLinearEasingFunction()?;
        for &(t, x, y) in points {
            anim.InsertKeyFrameWithEasingFunction(t, position(x, y), &linear)?
        }
    }
    anim.SetDuration(time(ms))?;
    if let Some(delay) = repeat_after {
        anim.SetDelayTime(time(delay))?;
        anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?
    }
    visual.StartAnimation(h!("Offset"), &anim)?;
    Ok(())
}
fn show(
    c: &Compositor,
    visual: &Visual,
    ms: i64,
    repeat_after: Option<i64>,
    points: &[(f32, f32)],
) -> Result<()> {
    let anim = c.CreateScalarKeyFrameAnimation()?;
    let linear = c.CreateLinearEasingFunction()?;
    for &(t, v) in points {
        anim.InsertKeyFrameWithEasingFunction(t, v, &linear)?
    }
    anim.SetDuration(time(ms))?;
    if let Some(delay) = repeat_after {
        anim.SetDelayTime(time(delay))?;
        anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?
    }
    visual.StartAnimation(h!("Opacity"), &anim)?;
    Ok(())
}

// One turn of the nearest loop is 20 seconds. Keep the phase of each
// layer at scene boundaries so a visit never jumps back to the first flower.
struct Scroll {
    start: Instant,
    origin: f32,
    right: bool,
    motion: Motion,
}
#[derive(Clone, Copy)]
enum Motion {
    Flying,
    Visiting,
    Landing,
    Still,
}
const VISIT: [(f32, f32); 8] = [
    (0., 0.),
    (0.1, 0.55),
    (0.21, 0.93),
    (0.3, 1.),
    (0.72, 1.),
    (0.81, 0.9),
    (0.91, 0.55),
    (1., 0.),
];
const BRAKE: [(f32, f32); 6] = [
    (0., 0.),
    (0.2, 0.36),
    (0.4, 0.64),
    (0.6, 0.84),
    (0.8, 0.96),
    (1., 1.),
];

fn sample(keys: &[(f32, f32)], t: f32) -> f32 {
    for pair in keys.windows(2) {
        let ((p, a), (q, b)) = (pair[0], pair[1]);
        if t <= q {
            return a + (b - a) * ((t - p) / (q - p)).max(0.);
        }
    }
    keys.last().map_or(0., |k| k.1)
}

impl Scroll {
    fn phase(&self) -> f32 {
        let seconds = self.start.elapsed().as_secs_f32();
        let distance = match self.motion {
            Motion::Still => 0.,
            Motion::Flying => seconds * 28.,
            Motion::Visiting => 32. * sample(&VISIT, seconds * 1000. / TRIP as f32),
            Motion::Landing => 109. * sample(&BRAKE, seconds / 2.),
        };
        (self.origin + if self.right { distance } else { -distance }).rem_euclid(2240.)
    }
    fn draw(&self, line: &mut Line<'_>) -> Result<()> {
        let c = &line.gfx.compositor;
        for (i, duration) in [80000, 40000, 20000].into_iter().enumerate() {
            let scale = [0.25, 0.5, 1.][i];
            // Two meadow periods plus one visible window. Always give
            // the direction of travel a full period of available space.
            let x = -(self.origin * scale).round().rem_euclid(560.)
                - if self.right { 0. } else { 560. };
            let sign = if self.right { -1. } else { 1. };
            let field = line.add(Part::Field(i), x, 0.)?;
            match self.motion {
                Motion::Still => {}
                Motion::Flying => drift(
                    c,
                    &field,
                    duration,
                    560,
                    Some(0),
                    &[(0., x, 0.), (1., x + sign * 560., 0.)],
                )?,
                Motion::Visiting => drift(
                    c,
                    &field,
                    TRIP,
                    0,
                    None,
                    &VISIT.map(|(p, v)| (p, x + sign * (32. * scale * v).round(), 0.)),
                )?,
                Motion::Landing => drift(
                    c,
                    &field,
                    2000,
                    0,
                    None,
                    &BRAKE.map(|(p, v)| (p, x + sign * (109. * scale * v).round(), 0.)),
                )?,
            }
        }
        Ok(())
    }
}

// The entrance travels in front of the actor. The bed and wall travel
// behind it. Three visuals share the same camera path through the door.
#[derive(Clone, Copy)]
enum RoomMove {
    Arrive,
    Leave,
    Still,
}
impl RoomMove {
    fn track(self, c: &Compositor, visual: &Visual, right: bool, x: f32, y: f32) -> Result<()> {
        let d = if right { 1. } else { -1. };
        match self {
            Self::Still => Ok(()),
            Self::Arrive => drift(
                c,
                visual,
                2000,
                0,
                None,
                &[
                    (0., 164.),
                    (0.15, 148.),
                    (0.35, 107.),
                    (0.55, 58.),
                    (0.75, 20.),
                    (0.9, 4.),
                    (1., 0.),
                ]
                .map(|(t, v)| (t, x + d * v, y)),
            ),
            Self::Leave => drift(
                c,
                visual,
                2500,
                0,
                None,
                &[
                    (0., 0.),
                    (0.18, 0.),
                    (0.28, 5.),
                    (0.44, 27.),
                    (0.68, 90.),
                    (0.9, 148.),
                    (1., 164.),
                ]
                .map(|(t, v)| (t, x + d * v, y)),
            ),
        }
    }
}

pub(super) struct Stage {
    pub root: ContainerVisual,
    frame: Option<Frame>,
    scroll: Option<Scroll>,
    badge: Option<Visual>,
}
impl Stage {
    pub fn new(gfx: &Gfx) -> Result<Self> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let size = Vector2::new(140., 23.);
        root.SetSize(size)?;
        let pill = c.CreateRoundedRectangleGeometry()?;
        pill.SetSize(size)?;
        pill.SetCornerRadius(Vector2::new(11.5, 11.5))?;
        root.SetClip(&c.CreateGeometricClipWithGeometry(&pill)?)?;
        Ok(Self {
            root,
            frame: None,
            scroll: None,
            badge: None,
        })
    }
    pub fn attach(
        &self,
        layers: &VisualCollection,
        left: f32,
        y: f32,
        w: f32,
        height: f32,
    ) -> Result<()> {
        if let Ok(old) = self.root.Parent() {
            old.Children()?.Remove(&self.root)?
        }
        self.root
            .SetScale(Vector3::new(w / 140., height / 23., 1.))?;
        self.root.SetOffset(position(left, y))?;
        layers.InsertAtTop(&self.root)?;
        Ok(())
    }
    pub fn update(&mut self, gfx: &Gfx, art: &mut Art, frame: Frame) -> Result<bool> {
        if self.frame == Some(frame) {
            return Ok(false);
        }
        if let Some(previous) = self.frame
            && (Frame {
                mail: frame.mail,
                ..previous
            }) == frame
        {
            // A message from another bee must not restart or interrupt a
            // departure, landing or sleep cycle.
            if let Some(badge) = &self.badge {
                badge.SetIsVisible(frame.mail)?;
            }
            self.frame = Some(frame);
            return Ok(true);
        }
        let last = self
            .frame
            .filter(|p| {
                p.generation == frame.generation
                    && p.animate
                    && frame.animate
                    && p.queen == frame.queen
            })
            .map(|p| p.scene);
        let landing = matches!(last, Some(Scene::Cruise | Scene::Report { .. }));
        let scroll = Scroll {
            start: Instant::now(),
            origin: self.scroll.as_ref().map_or(0., Scroll::phase),
            right: frame.right,
            motion: match frame.scene {
                Scene::Cruise if frame.animate => Motion::Flying,
                Scene::Report { .. } => Motion::Visiting,
                Scene::Nap if landing => Motion::Landing,
                _ => Motion::Still,
            },
        };
        let c = &gfx.compositor;
        let next = c.CreateContainerVisual()?;
        next.SetSize(Vector2::new(140., 23.))?;
        let layers = next.Children()?;
        let sky = c.CreateSpriteVisual()?;
        sky.SetSize(Vector2::new(140., 23.))?;
        sky.SetBrush(&c.CreateColorBrushWithColor(Color {
            A: 255,
            R: 183,
            G: 222,
            B: 229,
        })?)?;
        layers.InsertAtTop(&sky)?;
        let mut stage = Line { gfx, layers, art };
        if landing || frame.scene != Scene::Nap {
            scroll.draw(&mut stage)?;
        }
        match frame.scene {
            Scene::Cruise => {
                if !frame.animate {
                    stage.add(Part::Pose(frame.queen, frame.right, 0), 60., 1.)?;
                } else if last == Some(Scene::Nap) {
                    stage.wake(frame.queen, frame.right)?;
                } else {
                    stage.fly(frame.queen, frame.right, 60., 1.)?;
                }
            }
            Scene::Nap => stage.nap(frame, landing)?,
            Scene::Report { delivery } => {
                let group = c.CreateContainerVisual()?;
                group.SetSize(Vector2::new(140., 23.))?;
                if !frame.right {
                    group.SetOffset(position(140., 0.))?;
                    group.SetScale(Vector3::new(-1., 1., 1.))?;
                }
                stage.layers.InsertAtTop(&group)?;
                Line {
                    gfx,
                    layers: group.Children()?,
                    art: &mut *stage.art,
                }
                .trip(delivery)?;
            }
            Scene::Signal(status) => {
                stage.add(Part::Pose(frame.queen, true, 0), 51., 1.)?;
                stage.add(
                    Part::Item(match status {
                        State::Stopped => 5,
                        State::Offline => 7,
                        _ => 6,
                    }),
                    74.,
                    3.,
                )?;
            }
        }
        let badge = stage.add(Part::Item(4), 111., 1.)?;
        badge.SetIsVisible(frame.mail)?;
        let children = self.root.Children()?;
        children.RemoveAll()?;
        children.InsertAtTop(&next)?;
        self.frame = Some(frame);
        self.badge = Some(badge);
        self.scroll = Some(scroll);
        Ok(true)
    }
}
struct Line<'a> {
    gfx: &'a Gfx,
    layers: VisualCollection,
    art: &'a mut Art,
}
impl Line<'_> {
    fn add(&mut self, part: Part, x: f32, y: f32) -> Result<Visual> {
        let sprite = self.art.sprite(self.gfx, part)?;
        sprite.SetOffset(position(x, y))?;
        self.layers.InsertAtTop(&sprite)?;
        Ok(sprite.cast()?)
    }
    fn fly(&mut self, queen: bool, right: bool, x: f32, y: f32) -> Result<Visual> {
        self.strip(Part::Flight(queen, right), x, y, true)
    }
    fn strip(&mut self, part: Part, x: f32, y: f32, looping: bool) -> Result<Visual> {
        let c = &self.gfx.compositor;
        let actor = c.CreateContainerVisual()?;
        actor.SetSize(Vector2::new(20., 20.))?;
        actor.SetOffset(position(x, y))?;
        actor.SetClip(&c.CreateInsetClip()?)?;
        let strip = self.art.sprite(self.gfx, part)?;
        actor.Children()?.InsertAtTop(&strip)?;
        let steps = (strip.Size()?.X / 20.) as i32 - 1;
        drift(
            c,
            &strip.cast()?,
            i64::from(steps) * 50,
            steps,
            looping.then_some(0),
            &[(0., 0., 0.), (1., -20. * steps as f32, 0.)],
        )?;
        self.layers.InsertAtTop(&actor)?;
        Ok(actor.cast()?)
    }
    fn room(&mut self, right: bool, path: RoomMove) -> Result<()> {
        let wall = self.add(Part::Dorm(right), 0., 0.)?;
        path.track(&self.gfx.compositor, &wall, right, 0., 0.)
    }
    fn tuck(&mut self, queen: bool, right: bool, path: RoomMove) -> Result<()> {
        let c = &self.gfx.compositor;
        let x = if right { 52. } else { 48. };
        let clip = c.CreateContainerVisual()?;
        clip.SetSize(Vector2::new(40., 10.))?;
        clip.SetOffset(position(x, 10.))?;
        clip.SetClip(&c.CreateInsetClip()?)?;
        let quilt = self.art.sprite(self.gfx, Part::Quilt(queen, right))?;
        clip.Children()?.InsertAtTop(&quilt)?;
        self.layers.InsertAtTop(&clip)?;
        path.track(c, &clip.cast()?, right, x, 10.)?;
        let cloth = quilt.cast::<Visual>()?;
        match path {
            RoomMove::Still => {}
            RoomMove::Arrive => drift(
                c,
                &cloth,
                3200,
                0,
                None,
                &[
                    (0., 0., 8.),
                    (46. / 64., 0., 8.),
                    (50. / 64., 0., 5.),
                    (57. / 64., 0., 2.),
                    (1., 0., 0.),
                ],
            )?,
            RoomMove::Leave => drift(c, &cloth, 400, 8, None, &[(0., 0., 0.), (1., 0., 8.)])?,
        }
        let x = if right { -24. } else { 128. };
        let doorway = self.add(Part::Door(right), x, 0.)?;
        path.track(c, &doorway, right, x, 0.)
    }
    fn nap(&mut self, frame: Frame, landing: bool) -> Result<()> {
        let c = &self.gfx.compositor;
        let sign = if frame.right { 1. } else { -1. };
        let x = 60. + 6. * sign;
        let room = if landing {
            RoomMove::Arrive
        } else {
            RoomMove::Still
        };
        self.room(frame.right, room)?;
        if landing {
            let bee = self.strip(Part::Settle(frame.queen, frame.right), 60., 1., false)?;
            drift(
                c,
                &bee,
                3200,
                0,
                None,
                &[
                    (0., 60., 1.),
                    (10. / 64., 60. + 2. * sign, 0.),
                    (21. / 64., 60. + 2. * sign, 1.),
                    (34. / 64., 60. + 7. * sign, 0.),
                    (46. / 64., x, 0.),
                    (50. / 64., x, 1.),
                    (53. / 64., x, -1.),
                    (61. / 64., x, -1.),
                    (1., x, 0.),
                ],
            )?;
        } else {
            self.add(Part::Pose(frame.queen, frame.right, 8), x, 0.)?;
        }
        self.tuck(frame.queen, frame.right, room)?;
        for (i, (offset, y)) in [(7., 8.), (15., 5.), (24., 1.)].into_iter().enumerate() {
            let x = if frame.right {
                x + 20. + offset - 6. - i as f32
            } else {
                x - offset
            };
            let z = self.add(Part::Z(i), x, y)?;
            if frame.animate {
                z.SetOpacity(0.)?;
                let t = i as f32 * 0.13;
                let wait = Some(if landing { 3700 } else { 0 });
                show(
                    c,
                    &z,
                    3200,
                    wait,
                    &[
                        (0., 0.),
                        (t + 0.02, 0.),
                        (t + 0.12, 1.),
                        (t + 0.46, 1.),
                        (t + 0.66, 0.),
                        (1., 0.),
                    ],
                )?;
                drift(
                    c,
                    &z,
                    3200,
                    3,
                    wait,
                    &[(0., x, y + 2.), (1., x + sign * 2., y - 1.)],
                )?;
            }
        }
        Ok(())
    }
    fn wake(&mut self, queen: bool, right: bool) -> Result<()> {
        let c = &self.gfx.compositor;
        let d = if right { 1. } else { -1. };
        let x = 60. - 6. * d;
        self.room(!right, RoomMove::Leave)?;
        let awake = self.add(Part::Pose(queen, !right, 11), x, 0.)?;
        show(c, &awake, 400, None, &[(0., 1.), (0.995, 1.), (1., 0.)])?;
        let fly = self.fly(queen, right, x, 1.)?;
        show(c, &fly, 400, None, &[(0., 0.), (0.995, 0.), (1., 1.)])?;
        drift(
            c,
            &fly,
            1300,
            0,
            None,
            &[
                (0., x, 1.),
                (0.31, x, 1.),
                (0.62, 60. - 3. * d, 0.),
                (1., 60., 1.),
            ],
        )?;
        self.tuck(queen, !right, RoomMove::Leave)
    }
    fn trip(&mut self, delivery: bool) -> Result<()> {
        let c = &self.gfx.compositor;
        let bee = self.fly(false, true, 60., 1.)?;
        drift(
            c,
            &bee,
            TRIP,
            0,
            None,
            &[
                (0., 60., 1.),
                (0.25, 45., 1.),
                (0.37, 46., 0.),
                (0.47, 45., 2.),
                (0.64, 45., 1.),
                (1., 45., 1.),
            ],
        )?;
        show(
            c,
            &bee,
            TRIP,
            None,
            &[(0., 1.), (0.729, 1.), (0.73, 0.), (1., 0.)],
        )?;
        let queen = self.fly(true, false, 141., 1.)?;
        drift(
            c,
            &queen,
            TRIP,
            0,
            None,
            &[
                (0., 141., 1.),
                (0.20, 91., 1.),
                (0.28, 84., 1.),
                (0.48, 84., 1.),
                (0.55, 83., 2.),
                (0.62, 84., 1.),
                (0.74, 84., 1.),
                (0.83, 94., 1.),
                (1., 144., 1.),
            ],
        )?;
        if delivery {
            let jar = self.add(Part::Item(0), 78., 6.)?;
            drift(
                c,
                &jar,
                TRIP,
                0,
                None,
                &[
                    (0., 78., 6.),
                    (0.26, 64., 6.),
                    (0.38, 65., 6.),
                    (0.49, 70., 4.),
                    (0.57, 70., 7.),
                    (1., 70., 7.),
                ],
            )?;
            show(
                c,
                &jar,
                TRIP,
                None,
                &[(0., 1.), (0.54, 1.), (0.6, 0.), (1., 0.)],
            )?;
        } else {
            let first = self.add(Part::Item(1), 64., 1.)?;
            show(
                c,
                &first,
                TRIP,
                None,
                &[
                    (0., 0.),
                    (0.25, 0.),
                    (0.28, 1.),
                    (0.46, 1.),
                    (0.5, 0.),
                    (1., 0.),
                ],
            )?;
        }
        let reply = self.add(Part::Item(if delivery { 3 } else { 2 }), 67., 1.)?;
        show(
            c,
            &reply,
            TRIP,
            None,
            &[
                (0., 0.),
                (0.51, 0.),
                (0.56, 1.),
                (0.7, 1.),
                (0.75, 0.),
                (1., 0.),
            ],
        )?;
        let away = self.fly(false, false, 45., 1.)?;
        show(
            c,
            &away,
            TRIP,
            None,
            &[(0., 0.), (0.729, 0.), (0.73, 1.), (1., 1.)],
        )?;
        let end = 60.;
        drift(
            c,
            &away,
            TRIP,
            0,
            None,
            &[
                (0., 45., 1.),
                (0.73, 45., 1.),
                (0.80, 42., 0.),
                (1., end, 1.),
            ],
        )?;
        Ok(())
    }
}
