//! Dock fan measured on a bottom Dock, in units of a 64 pt icon. The
//! position and the slope belong to the whole row, not just its picture.
use super::{HitTarget, StackPlacement, v2, v3};
use anyhow::Result;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{Compositor, ContainerVisual, SpriteVisual},
    Win32::Foundation::{POINT, RECT},
    core::h,
};

const X: [f32; 17] = [
    0., 2., 3.5, 8., 13., 20.5, 28., 36.5, 48., 60.5, 74.5, 89., 106.5, 124., 144.5, 164.5, 188.,
];
const Y: [f32; 17] = [
    0., 64., 128.5, 192., 256., 319.5, 384., 448.5, 512., 576.5, 639.5, 704., 767.5, 832., 895.5,
    960.5, 1024.,
];
pub(super) const MAX_ROWS: usize = X.len() - 1;
pub(super) const SECONDS: f32 = 0.25;

fn interpolate(points: &[f32], q: f32) -> f32 {
    let lo = (q as usize).min(points.len() - 2);
    points[lo] + (points[lo + 1] - points[lo]) * (q - lo as f32).clamp(0., 1.)
}
fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn ease(t: f32) -> f32 {
    // Solve the x component of cubic-bezier(.42,0,.58,1).
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..16 {
        let u = (lo + hi) * 0.5;
        if u * (1.26 + u * (-0.78 + 0.52 * u)) < t {
            lo = u
        } else {
            hi = u
        }
    }
    smooth((lo + hi) * 0.5)
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    start: f32,
    stretch: f32,
    pub closing: bool,
}
impl Motion {
    pub fn opening() -> Self {
        Self {
            start: 0.,
            stretch: 4.,
            closing: false,
        }
    }
    pub fn duration(self) -> f32 {
        SECONDS
            * if self.closing {
                self.start
            } else {
                1. - self.start
            }
    }
    fn state(self, delta: f32) -> (f32, f32) {
        let dt = delta / SECONDS;
        let t = (self.start + if self.closing { -dt } else { dt }).clamp(0., 1.);
        let goal = if self.closing { 1. } else { 4. };
        (t, self.stretch + (goal - self.stretch) * smooth(dt / 0.20))
    }
    pub fn reverse(self, elapsed: f32) -> Self {
        let (start, stretch) = self.state(elapsed);
        let stretch = if start == 1. {
            1.
        } else if start == 0. {
            4.
        } else {
            stretch
        };
        Self {
            start,
            stretch,
            closing: !self.closing,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pose {
    x: f32,
    y: f32,
    angle: f32,
    label: f32,
    opacity: f32,
    scale: f32,
}

pub(super) struct Metrics {
    pub bounds: RECT,
    pub side: f32,
    pub count: usize,
    pub label_max: f32,
    pub gap: f32,
    pub mirror: bool,
    origin: (f32, f32),
    anchor_side: f32,
    bend: f32,
    targets: Vec<(f32, f32, HitTarget)>,
}
impl Metrics {
    #[cfg(all(test, feature = "motion-lab"))]
    pub(super) fn center(&self, i: usize) -> POINT {
        let pose = self.pose(i, Motion::opening(), SECONDS);
        POINT {
            x: pose.x.round() as i32,
            y: pose.y.round() as i32,
        }
    }
    pub fn fit(place: &StackPlacement, requested: usize) -> Option<Self> {
        if place.edge.is_vertical() || requested == 0 {
            return None;
        }
        let s = place.scale;
        let scr = place.screen;
        let a = place.anchor;
        let x = (a.left + a.right) as f32 / 2.;
        let y = (a.top + a.bottom) as f32 / 2.;
        let side = place
            .icon
            .clamp(48. * s, 64. * s)
            .max((a.bottom - a.top) as f32 * 0.70);
        let room = [x - scr.left as f32, scr.right as f32 - x];
        let mirror = room[0] < 268. * s && room[1] > room[0];
        let label_space = room[usize::from(mirror)];
        let curve_space = room[usize::from(!mirror)];
        let gap = (9. * s).round();
        let label_max = (label_space - side * 0.5 - gap - 14. * s).min(220. * s);
        if label_max < 80. * s {
            return None;
        }
        let mut count = requested.min(MAX_ROWS);
        let radius = 0.80 * side;
        let (bend, height) = loop {
            if count == 0 {
                return None;
            }
            let bend = ((curve_space - radius) / (X[count] * side / 64.)).clamp(0., 1.);
            let angle = slope(count as f32, bend);
            let above = ((label_max + side * 0.5 + gap) * angle.sin() + 20. * s).max(radius);
            let height = (Y[count] + 16.) * side / 64. + above + 6. * s;
            // Keep the highest tilted label clear of the menu bar.
            if y - height >= scr.top as f32 + 32. * s {
                break (bend, height);
            }
            count -= 1;
        };
        let label_extent = label_max + gap + side * 0.5 + 14. * s;
        let curve_extent = X[count] * side / 64. * bend + radius;
        let (l, r) = if mirror {
            (curve_extent, label_extent)
        } else {
            (label_extent, curve_extent)
        };
        let bounds = RECT {
            left: ((x - l).floor() as i32).max(scr.left),
            top: (y - height).floor() as i32,
            right: ((x + r).ceil() as i32).min(scr.right),
            bottom: ((y + radius).ceil() as i32).min(scr.bottom),
        };
        Some(Self {
            bounds,
            side,
            count,
            label_max,
            gap,
            mirror,
            bend,
            origin: (x - bounds.left as f32, y - bounds.top as f32),
            anchor_side: (a.right - a.left) as f32,
            targets: Vec::with_capacity(count),
        })
    }
    fn pose(&self, index: usize, motion: Motion, delta: f32) -> Pose {
        let (time, stretch) = motion.state(delta);
        let p = ease(time);
        let n = (index + 1) as f32;
        let q = n * p + (n - 10.) * stretch * p * (1. - p) / 64.;
        let rise = smooth(p / 0.26);
        let sign = if self.mirror { -1. } else { 1. };
        let unit = self.side / 64.;
        let (size, center) = super::sources::pile_geometry(index);
        let folded = self.anchor_side / 64.;
        Pose {
            x: self.origin.0 + sign * interpolate(&X, q) * unit * self.bend,
            y: self.origin.1 - (interpolate(&Y, q) + 16. * rise) * unit
                + (center - 32.) * folded * (1. - rise),
            angle: sign * slope(q, self.bend) * rise,
            label: smooth((p - 0.1) / 0.84),
            opacity: if index < 3 { 1. } else { smooth(p / 0.13) },
            scale: rise + size * folded / self.side * (1. - rise),
        }
    }
    pub fn add_target(&mut self, width: f32, height: f32, target: HitTarget) {
        self.targets.push((width, height, target));
    }
    pub fn hit(&self, point: POINT) -> Option<HitTarget> {
        self.hit_at(point, Motion::opening(), SECONDS)
    }
    pub fn hit_at(&self, point: POINT, motion: Motion, elapsed: f32) -> Option<HitTarget> {
        let half = self.side * 0.5;
        self.targets
            .iter()
            .enumerate()
            .find_map(|(i, &(width, height, target))| {
                let pose = self.pose(i, motion, elapsed);
                // Reject the folded pile. Once the rows separate use exactly
                // the pose being painted, without waiting for the last frame.
                if pose.label < 0.67 {
                    return None;
                }
                let (sin, cos) = pose.angle.sin_cos();
                let (dx, dy) = (point.x as f32 - pose.x, point.y as f32 - pose.y);
                // Bring the point into the rotated row before testing. Blank
                // space above/below a pill must not launch an adjacent file.
                let x = (dx * cos + dy * sin) * if self.mirror { -1. } else { 1. };
                let y = dy * cos - dx * sin;
                let icon = x.abs() <= half && y.abs() <= half;
                let label = x <= -half - self.gap
                    && x >= -half - self.gap - width
                    && y.abs() <= height * 0.5;
                (icon || label).then_some(target)
            })
    }
    pub fn place_label(&self, visual: &SpriteVisual, width: f32, height: f32) -> Result<()> {
        visual.SetSize(v2(width, height))?;
        let x = if self.mirror {
            self.side + self.gap
        } else {
            -self.gap - width
        };
        visual.SetOffset(v3(x, (self.side - height) * 0.5))?;
        Ok(())
    }

    // Composition samples the path at display refresh rate. A delayed UI
    // timer never pauses the fan or starts another row late.
    pub fn animate(
        &self,
        c: &Compositor,
        index: usize,
        root: &ContainerVisual,
        label: &SpriteVisual,
        motion: Motion,
        animated: bool,
    ) -> Result<()> {
        let half = self.side * 0.5;
        root.SetSize(v2(self.side, self.side))?;
        root.SetCenterPoint(v3(half, half))?;
        let seconds = motion.duration();
        let offset = |pose: Pose| v3(pose.x - half, pose.y - half);
        let scale = |pose: Pose| windows_numerics::Vector3::new(pose.scale, pose.scale, 1.);
        if !animated || seconds < 0.005 {
            let end = self.pose(index, motion, seconds);
            root.SetOffset(offset(end))?;
            root.SetRotationAngle(end.angle)?;
            root.SetScale(scale(end))?;
            root.SetOpacity(end.opacity)?;
            label.SetOpacity(end.label)?;
            return Ok(());
        }
        let duration = TimeSpan {
            Duration: (seconds * 1e7).round() as i64,
        };
        let linear = c.CreateLinearEasingFunction()?;
        let offsets = c.CreateVector3KeyFrameAnimation()?;
        let tilt = c.CreateScalarKeyFrameAnimation()?;
        let alpha = c.CreateScalarKeyFrameAnimation()?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        let sizes = c.CreateVector3KeyFrameAnimation()?;
        offsets.SetDuration(duration)?;
        sizes.SetDuration(duration)?;
        tilt.SetDuration(duration)?;
        alpha.SetDuration(duration)?;
        fade.SetDuration(duration)?;
        let steps = (seconds * 144.).ceil().max(2.) as usize;
        for i in 0..=steps {
            let fraction = i as f32 / steps as f32;
            let pose = self.pose(index, motion, seconds * fraction);
            offsets.InsertKeyFrameWithEasingFunction(fraction, offset(pose), &linear)?;
            sizes.InsertKeyFrameWithEasingFunction(fraction, scale(pose), &linear)?;
            tilt.InsertKeyFrameWithEasingFunction(fraction, pose.angle, &linear)?;
            alpha.InsertKeyFrameWithEasingFunction(fraction, pose.opacity, &linear)?;
            fade.InsertKeyFrameWithEasingFunction(fraction, pose.label, &linear)?;
        }
        root.StartAnimation(h!("Offset"), &offsets)?;
        root.StartAnimation(h!("Scale"), &sizes)?;
        root.StartAnimation(h!("RotationAngle"), &tilt)?;
        root.StartAnimation(h!("Opacity"), &alpha)?;
        label.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }
}
fn slope(q: f32, bend: f32) -> f32 {
    ((0.0922269 + 1.445378 * q) * bend / 63.98824).atan()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Theme;
    use muelle_core::frame::DockEdge;

    fn place(x: i32, height: i32, scale: f32) -> StackPlacement {
        let edge = (32. * scale) as i32;
        StackPlacement {
            anchor: RECT {
                left: x - edge,
                top: height - 2 * edge - 20,
                right: x + edge,
                bottom: height - 20,
            },
            screen: RECT {
                left: -960,
                top: 0,
                right: 1600,
                bottom: height,
            },
            edge: DockEdge::Bottom,
            scale,
            icon: 64. * scale,
            theme: Theme::new(crate::appearance::current()),
            dock: Default::default(),
        }
    }
    #[test]
    fn mac_sample_has_shared_motion_rotated_labels_and_no_late_rows() -> Result<(), &'static str> {
        let m =
            Metrics::fit(&place(900, 1440, 1.), 16).ok_or("fan must fit the fixture display")?;
        assert_eq!(m.count, 16);
        for (i, x, y) in [(0, 2., 80.), (7, 48., 528.), (15, 188., 1040.)] {
            let last = m.pose(i, Motion::opening(), 0.25);
            assert!(
                (last.x - m.origin.0 - x).abs() < 0.01 && (m.origin.1 - last.y - y).abs() < 0.01
            );
            assert!((last.label - 1.).abs() < 0.001);
            let early = m.pose(i, Motion::opening(), 0.05);
            assert!(early.y < m.pose(i, Motion::opening(), 0.).y);
        }
        // A linear ramp and the fitted ease both pass through the midpoint.
        // Sample each shoulder of the curve to distinguish them.
        for (seconds, x) in [(0.0625, 3.99), (0.1875, 144.)] {
            let pose = m.pose(15, Motion::opening(), seconds);
            assert!((pose.x - m.origin.0 - x).abs() < 0.15);
        }
        let mid = m.pose(15, Motion::opening(), 0.125);
        assert!((mid.x - m.origin.0 - 49.17).abs() < 0.15);
        assert!((mid.angle.to_degrees() - 10.44).abs() < 0.2);
        assert!((m.pose(15, Motion::opening(), 0.25).angle.to_degrees() - 19.94).abs() < 0.1);
        Ok(())
    }
    #[test]
    fn reversal_is_continuous_over_the_entire_arc() -> Result<(), &'static str> {
        let m =
            Metrics::fit(&place(900, 1440, 1.), 16).ok_or("fan must fit the fixture display")?;
        for i in 0..16 {
            for sample in 0..=50 {
                let t = sample as f32 * 0.005;
                let opening = Motion::opening();
                let closing = opening.reverse(t);
                assert!(closing.closing);
                for (a, b) in [
                    (m.pose(i, opening, t), m.pose(i, closing, 0.)),
                    (
                        m.pose(i, closing, t * 0.38),
                        m.pose(i, closing.reverse(t * 0.38), 0.),
                    ),
                ] {
                    assert!(
                        (a.x - b.x).abs() < 0.01
                            && (a.y - b.y).abs() < 0.01
                            && (a.angle - b.angle).abs() < 0.0001
                    );
                }
                let end = m.pose(i, closing, closing.duration());
                assert!((end.x - m.origin.0).abs() < 0.01);
                assert!(end.label == 0.);
            }
        }
        Ok(())
    }

    #[test]
    fn folded_origin_matches_a_magnified_stack_exactly() -> Result<(), &'static str> {
        let mut p = place(850, 2160, 2.);
        p.icon = 112.;
        p.anchor.right = p.anchor.left + 152;
        p.anchor.bottom = p.anchor.top + 152;
        let m = Metrics::fit(&p, 15).ok_or("fan must fit the fixture display")?;
        for index in 0..3 {
            let (side, center) = super::super::sources::pile_geometry(index);
            let first = m.pose(index, Motion::opening(), 0.);
            assert!((first.scale * m.side - side * 152. / 64.).abs() < 0.001);
            assert!(
                (first.y + m.bounds.top as f32 - p.anchor.top as f32 - center * 152. / 64.).abs()
                    < 0.001
            );
        }
        Ok(())
    }
    #[test]
    fn anchors_at_both_edges_keep_tilted_names_and_targets_on_screen() -> Result<(), &'static str> {
        for (x, height, s) in [
            (-900, 1080, 1.),
            (1500, 2160, 2.),
            (-400, 900, 1.25),
            (900, 1440, 1.),
        ] {
            let p = place(x, height, s);
            let mut m = Metrics::fit(&p, 30).ok_or("fan must fit the fixture display")?;
            assert!((2..=16).contains(&m.count));
            assert!(
                m.bounds.top >= p.screen.top
                    && m.bounds.right <= p.screen.right
                    && m.bounds.left >= p.screen.left
            );
            for i in 0..m.count {
                m.add_target(
                    m.label_max,
                    24. * s,
                    if i + 1 == m.count {
                        HitTarget::OpenExplorer
                    } else {
                        HitTarget::Item(i)
                    },
                );
            }
            for (i, &(_, _, target)) in m.targets.iter().enumerate() {
                let end = m.pose(i, Motion::opening(), SECONDS);
                let (sin, cos) = end.angle.sin_cos();
                let start = (m.side / 2. + m.gap) * if m.mirror { 1. } else { -1. };
                let gap = start - start.signum() * m.gap * 0.5;
                assert_eq!(
                    m.hit(POINT {
                        x: (end.x + gap * cos).round() as i32,
                        y: (end.y + gap * sin).round() as i32,
                    }),
                    None
                );
                for d in [0., start * 1.2, start + start.signum() * (m.label_max - 2.)] {
                    let point = POINT {
                        x: (end.x + d * cos).round() as i32,
                        y: (end.y + d * sin).round() as i32,
                    };
                    assert!(
                        point.x >= 0
                            && point.y >= 0
                            && point.x < m.bounds.right - m.bounds.left
                            && point.y < m.bounds.bottom - m.bounds.top
                    );
                    assert_eq!(m.hit(point), Some(target));
                    assert_eq!(m.hit_at(point, Motion::opening(), 0.), None);
                    let press = super::super::Pressed {
                        target: m.hit(point).ok_or("missing target under the pointer")?,
                        at: point,
                        async_observable: false,
                    };
                    assert!(press.moved(POINT { x: -20, y: -50 }, 5, 7));
                    assert_eq!(press.target, target);
                }
            }
            assert_eq!(m.hit(POINT { x: 1, y: 1 }), None);
        }
        Ok(())
    }
}
