//! Retain compositor clocks and fit the existing motion into a changed bar gap.
use super::*;
use windows::{
    UI::Composition::{AnimationController, Visual},
    Win32::Foundation::{E_NOINTERFACE, E_POINTER},
};

struct Fit {
    width: f32,
    left: f32,
    right: f32,
    insets: (f32, f32),
}

pub(super) struct Playback {
    pub(super) stage: ContainerVisual,
    root: ContainerVisual,
    pub(super) adjustment: Option<Completion>,
    paused: Option<Vec<AnimationController>>,
    fit: Option<Fit>,
}

impl Playback {
    pub fn new(
        root: ContainerVisual,
        path: &ContainerVisual,
        width: f32,
        body: f32,
        insets: (f32, f32),
        bar: bool,
    ) -> Result<Self> {
        let fit = bar.then_some(Fit {
            width,
            left: insets.0,
            right: width - body - insets.1,
            insets,
        });
        let stage = if let Some(fit) = &fit {
            let bounds = root.Properties()?;
            bounds.InsertScalar(h!("Left"), fit.left)?;
            bounds.InsertScalar(h!("Right"), fit.right)?;
            let expression = root.Compositor()?.CreateExpressionAnimationWithExpression(h!(
                "Vector3(Clamp(mover.Offset.X, bounds.Left, bounds.Right) - mover.Offset.X, 0, 0)"
            ))?;
            expression.SetReferenceParameter(h!("mover"), path)?;
            expression.SetReferenceParameter(h!("bounds"), &bounds)?;
            root.StartAnimation(h!("Offset"), &expression)?;
            let stage = root.Compositor()?.CreateContainerVisual()?;
            stage.SetRelativeSizeAdjustment(Vector2::new(1., 1.))?;
            stage.Children()?.InsertAtTop(&root)?;
            stage
        } else {
            root.clone()
        };
        Ok(Self {
            root,
            stage,
            adjustment: None,
            paused: None,
            fit,
        })
    }

    pub fn fit_x(&self, x: f32) -> f32 {
        self.fit
            .as_ref()
            .map_or(x, |fit| x.clamp(fit.left, fit.right))
    }

    pub(super) fn adjusting(&self) -> bool {
        self.adjustment.as_ref().is_some_and(|a| !a.finished())
    }
}

fn controllers(visual: &Visual, out: &mut Vec<AnimationController>) -> Result<()> {
    for property in [
        h!("Offset"),
        h!("Opacity"),
        h!("Scale"),
        h!("RotationAngleInDegrees"),
    ] {
        match visual.TryGetAnimationController(property) {
            Ok(controller) => out.push(controller),
            // WinRT returns null for a missing keyframe animation or an expression.
            Err(error) if error.code().is_ok() || error.code() == E_POINTER => {}
            Err(error) => return Err(error.into()),
        }
    }
    match visual.cast::<ContainerVisual>() {
        Ok(container) => {
            let children = container.Children()?.First()?;
            while children.HasCurrent()? {
                controllers(&children.Current()?, out)?;
                children.MoveNext()?;
            }
        }
        Err(error) if error.code() == E_NOINTERFACE => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

impl Companion {
    /// A transient sliver of the current lane may recover during a layout.
    /// A valid lane on the other side of a module is a different visit.
    pub fn same_bar_stretch(&self, place: Place) -> bool {
        let Place::Bar {
            left, right, top, ..
        } = place
        else {
            return false;
        };
        self.playback.fit.as_ref().is_some_and(|fit| {
            top == self.origin.1 && right > self.origin.0 && left < self.origin.0 + fit.width as i32
        })
    }

    pub fn is_paused(&self) -> bool {
        self.playback.paused.is_some()
    }

    /// Idempotent; no animations are stopped or regenerated, including workouts.
    pub fn pause(&mut self) -> Result<()> {
        if self.is_paused() {
            return Ok(());
        }
        let mut paused = Vec::new();
        controllers(&self.playback.root.cast()?, &mut paused)?;
        for controller in &paused {
            controller.Pause()?;
        }
        self.playback.paused = Some(paused);
        // Hide the hit window without forgetting whether the current act is still.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if let Some(hit) = self.hit {
                let _ = ShowWindow(hit, SW_HIDE);
                let _ = TRACKING.compare_exchange(
                    hit.0 as isize,
                    0,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                );
            }
        }
        Ok(())
    }

    pub fn resume(&mut self) -> Result<()> {
        let Some(paused) = self.playback.paused.take() else {
            return Ok(());
        };
        for controller in paused {
            controller.Resume()?;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.place_hit(self.still);
        Ok(())
    }

    /// Keep the HWND fixed for the whole visit. Moving it while Composition
    /// applies an opposite translation can expose either transform for a frame.
    /// A larger lane is available next visit; a narrower one may stop this act
    /// earlier, but cannot transfer the companion across a module.
    pub fn reflow_bar(&mut self, place: Place) -> Result<bool> {
        if self.place == place {
            return Ok(true);
        }
        let Place::Bar {
            left, right, top, ..
        } = place
        else {
            return Ok(false);
        };
        let Some(fit) = self.playback.fit.as_ref() else {
            return Ok(false);
        };
        let x0 = (left - self.origin.0).max(0) as f32;
        let x1 = ((right - self.origin.0) as f32).min(fit.width);
        let minimum = x0 + fit.insets.0;
        let maximum = x1 - self.size.0 - fit.insets.1;
        if maximum < minimum || top != self.origin.1 {
            return Ok(false);
        }
        let next = (
            fit.left.clamp(minimum, maximum),
            fit.right.clamp(minimum, maximum),
        );
        let c = self.playback.root.Compositor()?;
        let clip = c.CreateInsetClip()?;
        clip.SetLeftInset(x0)?;
        clip.SetRightInset(fit.width - x1)?;
        self.playback.stage.SetClip(&clip)?;
        let distance = (next.0 - fit.left).abs().max((next.1 - fit.right).abs());
        if distance > 0. {
            let bounds = self.playback.root.Properties()?;
            let animate = self.motion && !self.is_paused();
            if animate {
                let duration =
                    Duration::from_secs_f32((distance / (180. * self.scale)).clamp(0.08, 0.65));
                let (_, completion) = Completion::run(&c, || {
                    let ease = c.CreateLinearEasingFunction()?;
                    for (key, value) in [(h!("Left"), next.0), (h!("Right"), next.1)] {
                        // Implicit starting value is the current presentation
                        // value, including an interrupted layout transition.
                        let anim = c.CreateScalarKeyFrameAnimation()?;
                        anim.SetDuration(span(duration))?;
                        anim.InsertKeyFrameWithEasingFunction(1., value, &ease)?;
                        bounds.StartAnimation(key, &anim)?;
                    }
                    Ok(())
                })?;
                self.playback.adjustment = Some(completion);
            } else {
                self.playback.adjustment = None;
                bounds.StopAnimation(h!("Left"))?;
                bounds.StopAnimation(h!("Right"))?;
                bounds.InsertScalar(h!("Left"), next.0)?;
                bounds.InsertScalar(h!("Right"), next.1)?;
            }
            if let Some(fit) = self.playback.fit.as_mut() {
                (fit.left, fit.right) = next;
            }
        }
        self.place = place;
        if !self.is_paused() {
            self.place_hit(self.still);
        }
        Ok(true)
    }

    /// At an act boundary both the live path and any moving limit have
    /// settled. Opening up space cannot pull an earlier pose back across it.
    pub(super) fn settle_bar(&mut self) -> Result<()> {
        let Place::Bar { left, right, .. } = self.place else {
            return Ok(());
        };
        let Some(fit) = self.playback.fit.as_ref() else {
            return Ok(());
        };
        self.x = self.playback.fit_x(self.x);
        self.home = (left - self.origin.0).max(0) as f32 + fit.insets.0;
        self.away = ((right - self.origin.0) as f32).min(fit.width) - self.size.0 - fit.insets.1;
        let adjusted = self.playback.adjustment.take().is_some();
        if !adjusted && fit.left == self.home && fit.right == self.away {
            return Ok(());
        }
        let bounds = self.playback.root.Properties()?;
        if adjusted {
            bounds.StopAnimation(h!("Left"))?;
            bounds.StopAnimation(h!("Right"))?;
        }
        bounds.InsertScalar(h!("Left"), self.home)?;
        bounds.InsertScalar(h!("Right"), self.away)?;
        if let Some(fit) = self.playback.fit.as_mut() {
            fit.left = self.home;
            fit.right = self.away;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "playback/tests.rs"]
mod tests;
