//! A single compositor-owned progress dial travels with the Downloads stack.
use super::{
    Gfx, Progress, ProgressState, Rect, Result, TimeSpan, animations_enabled, h, rgba, v2, v3,
};
use std::cell::Cell;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionEllipseGeometry, CompositionSpriteShape,
    CompositionStrokeCap, ScalarKeyFrameAnimation, ShapeVisual,
};
use windows_numerics::Vector3;

pub(super) struct Dial {
    pub visual: ShapeVisual,
    arc: CompositionEllipseGeometry,
    stroke: CompositionSpriteShape,
    spin: ScalarKeyFrameAnimation,
    spinning: Cell<bool>,
    shown: Option<Progress>,
    animated: bool,
}

impl Dial {
    pub fn new(gfx: &Gfx) -> Result<Self> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(48., 48.))?;
        visual.SetOpacity(0.)?;
        let disk = c.CreateEllipseGeometry()?;
        disk.SetCenter(v2(24., 24.))?;
        disk.SetRadius(v2(23.5, 23.5))?;
        let shade = c.CreateSpriteShapeWithGeometry(&disk)?;
        shade.SetFillBrush(&c.CreateColorBrushWithColor(rgba(14, 17, 22, 202))?)?;
        visual.Shapes()?.Append(&shade)?;
        let circle = || -> Result<_> {
            let geometry = c.CreateEllipseGeometry()?;
            geometry.SetCenter(v2(24., 24.))?;
            geometry.SetRadius(v2(17.5, 17.5))?;
            let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
            shape.SetStrokeThickness(4.)?;
            visual.Shapes()?.Append(&shape)?;
            Ok((geometry, shape))
        };
        let (_, track) = circle()?;
        track.SetStrokeBrush(&c.CreateColorBrushWithColor(rgba(255, 255, 255, 75))?)?;
        let (arc, stroke) = circle()?;
        stroke.SetCenterPoint(v2(24., 24.))?;
        // EllipseGeometry already starts at twelve o'clock, clockwise.
        stroke.SetRotationAngleInDegrees(0.)?;
        stroke.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        stroke.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        let spin = c.CreateScalarKeyFrameAnimation()?;
        spin.InsertKeyFrame(0., 0.)?;
        spin.InsertKeyFrameWithEasingFunction(1., 360., &c.CreateLinearEasingFunction()?)?;
        spin.SetDuration(TimeSpan {
            Duration: 9_000_000,
        })?;
        spin.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        Ok(Self {
            visual,
            arc,
            stroke,
            spin,
            spinning: Cell::new(false),
            shown: None,
            animated: animations_enabled(),
        })
    }

    pub fn show(&mut self, gfx: &Gfx, value: Progress) -> Result<()> {
        if self.shown == Some(value) {
            return Ok(());
        }
        if self.shown.is_none_or(|old| old.state != value.state) {
            let ink = match value.state {
                ProgressState::Error => rgba(255, 108, 93, 255),
                ProgressState::Paused => rgba(255, 207, 80, 255),
                _ => rgba(255, 255, 255, 255),
            };
            self.stroke
                .SetStrokeBrush(&gfx.compositor.CreateColorBrushWithColor(ink)?)?;
        }
        let end = match value.state {
            ProgressState::Indeterminate => 0.29,
            _ => value.fraction.clamp(0., 1.),
        };
        self.arc.SetTrimEnd(end)?;
        self.shown = Some(value);
        Ok(())
    }

    pub fn stop(&self) -> Result<()> {
        if self.spinning.get() {
            self.stroke.StopAnimation(h!("RotationAngleInDegrees"))?;
            self.stroke.SetRotationAngleInDegrees(0.)?;
            self.spinning.set(false);
        }
        Ok(())
    }

    pub fn place(&self, icon: Rect, visible: bool, opacity: f32) -> Result<()> {
        let spin = visible
            && self.animated
            && self
                .shown
                .is_some_and(|p| p.state == ProgressState::Indeterminate);
        if spin && !self.spinning.get() {
            self.stroke
                .StartAnimation(h!("RotationAngleInDegrees"), &self.spin)?;
            self.spinning.set(true);
        } else if !spin {
            self.stop()?;
        }
        let side = icon.width.min(icon.height) * 0.60;
        self.visual.SetOffset(v3(
            icon.x + (icon.width - side) * 0.5,
            icon.y + (icon.height - side) * 0.5,
        ))?;
        self.visual
            .SetScale(Vector3::new(side / 48., side / 48., 1.))?;
        self.visual.SetOpacity(opacity)?;
        Ok(())
    }
}

#[cfg(all(test, feature = "motion-lab"))]
#[test]
fn native_dial_renders_known_levels_and_only_spins_while_visible() -> Result<()> {
    use crate::gfx::visual_test;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: A separate UI queue for this test thread, with no desktop window.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let root = gfx.compositor.CreateContainerVisual()?;
    root.SetSize(v2(600., 120.))?;
    let mut all = Vec::new();
    let mut rect = Rect {
        x: 4.,
        y: 4.,
        width: 112.,
        height: 112.,
    };
    for (i, (state, fraction)) in [
        (ProgressState::Normal, 0.25),
        (ProgressState::Normal, 0.65),
        (ProgressState::Paused, 0.50),
        (ProgressState::Error, 0.80),
        (ProgressState::Indeterminate, 0.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut dial = Dial::new(&gfx)?;
        dial.show(&gfx, Progress { state, fraction })?;
        rect.x = i as f32 * 120. + 4.;
        root.Children()?.InsertAtTop(&dial.visual)?;
        dial.place(rect, true, 1.)?;
        assert!((dial.arc.TrimEnd()? - if i == 4 { 0.29 } else { fraction }).abs() < 0.001);
        assert_eq!(dial.spinning.get(), i == 4 && dial.animated);
        all.push(dial);
    }
    let (w, h, rgba) = visual_test::pixels(&gfx, &root)?;
    if let Some(dir) = std::env::var_os("MUELLE_STACK_PREVIEW") {
        let file = std::path::PathBuf::from(dir).join("Downloads-progress.png");
        std::fs::create_dir_all(file.parent().unwrap())?;
        let mut encoder = png::Encoder::new(std::fs::File::create(file)?, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&rgba)?;
    }
    let lit = |slot: usize| {
        rgba.chunks_exact(4)
            .enumerate()
            .filter(|(i, p)| {
                i % w as usize / 120 == slot && p[0] > 210 && p[1] > 210 && p[2] > 210 && p[3] > 210
            })
            .count()
    };
    assert!(lit(0) > 40 && lit(1) > lit(0) * 2);
    // A quarter complete must light the top-right quadrant. Counting pixels
    // alone cannot catch a backwards or quarter-turn-shifted arc.
    let bright = |x: usize, y: usize| {
        let at = (y * w as usize + x) * 4;
        rgba[at..at + 3].iter().all(|channel| *channel > 205)
    };
    assert!(bright(77, 42));
    assert!(!bright(42, 42) && !bright(77, 77) && !bright(42, 77));
    let busy = &mut all[4];
    if busy.animated {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let (_, _, later) = visual_test::pixels(&gfx, &root)?;
        let changed = later
            .chunks_exact(4)
            .zip(rgba.chunks_exact(4))
            .enumerate()
            .filter(|(i, (a, b))| i % w as usize >= 480 && a != b)
            .count();
        assert!(changed > 30);
    }
    busy.place(rect, false, 1.)?;
    assert!(!busy.spinning.get());
    busy.show(
        &gfx,
        Progress {
            state: ProgressState::Normal,
            fraction: 0.8,
        },
    )?;
    busy.place(rect, true, 1.)?;
    assert!(!busy.spinning.get());
    Ok(())
}
