//! Fit to the local monitor, including the leftmost negative-origin display.
//! Position and hit-testing share the same physical-pixel anchor.
use super::super::{
    Span,
    island::{IslandGeometry, popup_surface},
};
use super::{Flyout, Frame, Gfx, Look, MenuBar, Motion, Page};
use anyhow::{Context, Result};
use muelle_shell::system;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{ContainerVisual, VisualCollection},
    core::h,
};
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height_limit: f32,
}
pub(super) fn fit(screen: (f32, f32), scale: f32, anchor: f32, top: f32, desired: f32) -> Fit {
    let margin = (8. * scale).round().min((screen.0 * 0.05).floor()).max(0.);
    let width = (desired * scale)
        .round()
        .min(screen.0 - 2. * margin)
        .max(1.);
    let left = (anchor - width * 0.5)
        .round()
        .clamp(margin, (screen.0 - margin - width).max(margin));
    let top = top.min((screen.1 - 1.).max(0.));
    let height_limit = (screen.1 - top - (14. * scale).round()).max(1.);
    Fit {
        left,
        top,
        width,
        height_limit,
    }
}

pub(super) fn desired_width(page: Page) -> f32 {
    match page {
        Page::Search => 400.,
        Page::Center => 312.,
        Page::Network
        | Page::Sound
        | Page::Focus
        | Page::Bluetooth
        | Page::Display
        | Page::Power
        | Page::Input
        | Page::Privacy
        | Page::Details
        | Page::Vpn => 308.,
        _ => 324.,
    }
}

pub(super) struct Thumb {
    glyph: char,
    visual: windows::UI::Composition::ShapeVisual,
    scale: f32,
    pos: Vector2,
    extent: Vector2,
}
impl Flyout {
    /// Rasterize only the rail. The compositor moves the thumb from its
    /// current value after a verified change, with no UI animation timer.
    fn sync_thumb(&mut self, gfx: &Gfx) -> Result<()> {
        use super::super::paint::{retained_rounded_box, rgba};
        self.ui.separate_thumb = None;
        let Some(sprite) = self.sprite.as_ref() else {
            return Ok(());
        };
        let next = self.frame.visible_switch();
        let extent = next.map(|(_, on, r)| {
            let k = super::frame::switch_thumb(r, on);
            Vector2::new((k.w * self.scale).round(), (k.h * self.scale).round())
        });
        let layers = sprite.Children()?;
        if self.thumb.as_ref().is_some_and(|t| {
            t.scale != self.scale
                || Some(t.extent) != extent
                || next.is_none_or(|(g, _, _)| g != t.glyph)
        }) && let Some(last) = self.thumb.take()
        {
            layers.Remove(&last.visual).context("detach switch thumb")?;
        }
        let Some((glyph, on, r)) = next else {
            return Ok(());
        };
        let thumb = super::frame::switch_thumb(r, on);
        let extent = extent.context("missing thumb dimensions")?;
        let pos = Vector2::new(
            (thumb.x * self.scale).round(),
            (thumb.y * self.scale).round(),
        );
        let visual = if let Some(last) = self.thumb.take() {
            let visual = last.visual;
            if last.pos != pos {
                if self.motion == Motion::Still
                    && self.layout.animations
                    && last.pos.Y == pos.Y
                    && system::animations_enabled()
                {
                    let c = &gfx.compositor;
                    let ease = c.CreateCubicBezierEasingFunction(
                        Vector2::new(0.22, 0.78),
                        Vector2::new(0.22, 1.),
                    )?;
                    let slide = c.CreateScalarKeyFrameAnimation()?;
                    slide.SetDuration(TimeSpan {
                        Duration: 135 * 10_000,
                    })?;
                    slide.InsertExpressionKeyFrame(0., h!("this.StartingValue"))?;
                    slide.InsertKeyFrameWithEasingFunction(1., pos.X, &ease)?;
                    visual
                        .StartAnimation(h!("Offset.X"), &slide)
                        .context("slide switch thumb")?;
                } else {
                    visual.StopAnimation(h!("Offset.X"))?;
                    visual.SetOffset(Vector3::new(pos.X, pos.Y, 0.))?;
                }
            }
            visual
        } else {
            retained_rounded_box(
                &gfx.compositor,
                &layers,
                pos.X,
                pos.Y,
                extent.X,
                extent.Y,
                extent.Y / 2.,
                rgba(255, 255, 255, 255),
                Some(rgba(0, 0, 0, 38)),
            )?
            .0
        };
        self.ui.separate_thumb = Some(glyph);
        self.thumb = Some(Thumb {
            glyph,
            visual,
            scale: self.scale,
            pos,
            extent,
        });
        Ok(())
    }
    pub(super) fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(layer) = &self.tile_layer {
            layer.SetOffset(Vector3::new(0., -self.frame.scroll * self.scale, 0.))?;
        }
        self.sync_thumb(gfx)
            .context("update retained menu switch")?;
        let (w, h) = (
            (self.frame.w * self.scale).round().max(1.) as u32,
            (self.frame.h * self.scale).round().max(1.) as u32,
        );
        let brush = self
            .texture
            .update(gfx, (w, h), self.scale, |c| self.frame.paint(c, &self.ui))?;
        if let Some(sprite) = &self.sprite {
            sprite.SetBrush(&brush)?;
        }
        Ok(())
    }
    fn reflow(&mut self, next: Frame) {
        // Hover and focus follow a command identity across device reorders.
        let map = |index: Option<usize>| {
            let old = self.frame.hits.get(index?)?;
            next.hits.iter().position(|h| h.command == old.command)
        };
        self.ui.focus = map(self.ui.focus).or_else(|| {
            if self.page == Page::Search {
                return next.hits.iter().position(|h| {
                    matches!(
                        h.command,
                        super::Command::Launch(_) | super::Command::Calculate(_)
                    )
                });
            }
            None
        });
        self.ui.press = map(self.ui.press);
        self.ui.hover = map(self.ui.hover);
        self.frame = next;
        if self.page == Page::Tray
            && let Some(index) = self.ui.focus
        {
            self.frame.reveal(index);
        }
    }
}
impl MenuBar {
    pub(in crate::menubar) fn status_repaint(&mut self, gfx: &Gfx, reflow: bool) -> Result<()> {
        let (Some(look), Some(popup)) = (&self.look, &mut self.flyout) else {
            return Ok(());
        };
        if self.panel_exit.is_some() {
            return Ok(());
        }
        if reflow {
            let limit = ((look.screen.bottom - look.screen.top) as f32
                - popup.y
                - (14. * popup.scale).round())
            .max(1.)
                / popup.scale;
            let next = popup.layout(look, popup.frame.w, limit, popup.frame.scroll);
            if (next.h - popup.frame.h).abs() > 0.1 || next.islands != popup.frame.islands {
                return self.status_redraw(gfx);
            }
            popup.reflow(next);
        }
        popup.draw(gfx)
    }
    pub(in crate::menubar) fn draw_status_panel(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        top: f32,
    ) -> Result<Option<f32>> {
        let Some(popup) = &mut self.flyout else {
            return Ok(None);
        };
        let Some((left, right, _)) = self.zones.iter().find(|(_, _, a)| *a == popup.owner) else {
            return Ok(None);
        };
        let anchor = (left + right) * 0.5;
        let scale = look.scale;
        let screen = (
            (look.screen.right - look.screen.left) as f32,
            (look.screen.bottom - look.screen.top) as f32,
        );
        let desired = desired_width(popup.page);
        let fit = fit(screen, scale, anchor, top, desired);
        let old_height = popup.frame.h;
        popup.x = fit.left;
        popup.y = fit.top;
        popup.scale = scale;
        popup.high_contrast = look.contrast.is_some();
        popup.layout = look.widgets.layout;
        let frame = popup.layout(
            look,
            fit.width / scale,
            fit.height_limit / scale,
            popup.frame.scroll,
        );
        popup.reflow(frame);
        let size = (popup.frame.h * scale).round().max(1.);
        let span = Span {
            left: fit.left,
            right: fit.left + fit.width,
        };
        let geometry = IslandGeometry::new(span, fit.top, look);
        let c = &gfx.compositor;
        // Keep the existing visual through media events and worker replies,
        // so an arriving device list cannot restart the entrance animation.
        // A visual's Parent is a weak reference. Detach the painted sprite
        // before releasing the old surface, keeping its thumb and in-flight
        // animation alive across a layout/size change.
        let sprite = if let Some(sprite) = popup.sprite.as_ref() {
            if let Ok(parent) = sprite.Parent() {
                parent
                    .Children()?
                    .Remove(sprite)
                    .context("detach painted menu")?;
            }
            sprite.clone()
        } else {
            c.CreateSpriteVisual()?
        };
        let group = if let Some(group) = popup.group.take() {
            if let Ok(parent) = group.Parent() {
                parent.Children()?.Remove(&group)?;
            }
            group.Children()?.RemoveAll()?;
            group
        } else {
            c.CreateContainerVisual()?
        };
        group.SetSize(Vector2::new(screen.0, fit.top + size))?;
        group.SetCenterPoint(Vector3::new(anchor, fit.top, 0.))?;
        popup.tile_layer = None;
        let tiles = popup.page == Page::Center && !popup.frame.palette.strong;
        let theme = crate::scene::Theme::for_menu_bar_list(muelle_config::Look {
            light: look.light && !tiles,
            material: look.material,
            glass: look.glass,
        })
        .menu_surface(look.widgets.layout.opacity, look.widgets.layout.blur);
        let content = if tiles {
            // One backdrop per control. Keep the glass and the painted
            // foreground in sync on wheel, keyboard reveal and page changes.
            let panel = c.CreateContainerVisual()?;
            panel.SetSize(Vector2::new(fit.width, size))?;
            panel.SetOffset(Vector3::new(fit.left.round(), fit.top, 0.))?;
            panel.SetClip(&c.CreateInsetClip()?)?;
            group.Children()?.InsertAtTop(&panel)?;
            let tile_layer = c.CreateContainerVisual()?;
            tile_layer.SetSize(Vector2::new(fit.width, popup.frame.y * scale))?;
            let layers = tile_layer.Children()?;
            for &(r, radius) in &popup.frame.islands {
                if r.w <= 0. || r.h <= 0. {
                    continue;
                }
                let tile = IslandGeometry {
                    left: r.x * scale,
                    top: r.y * scale,
                    width: r.w * scale,
                    light: false,
                    ..geometry
                };
                popup_surface(gfx, theme, &layers, tile, r.h * scale, radius * scale)?;
            }
            panel.Children()?.InsertAtTop(&tile_layer)?;
            popup.tile_layer = Some(tile_layer);
            panel.Children()?
        } else {
            popup_surface(
                gfx,
                theme,
                &group.Children()?,
                geometry,
                size,
                (popup.panel_radius() * scale)
                    .min(size / 2.)
                    .min(fit.width / 2.),
            )?
        };
        sprite.SetSize(Vector2::new(fit.width, size))?;
        content.InsertAtTop(&sprite)?;
        popup.sprite = Some(sprite);
        popup.draw(gfx).context("paint menu content")?;
        layers.InsertAtTop(&group)?;
        if look.widgets.layout.animations
            && !popup.high_contrast
            && system::animations_enabled()
            && self.panel_exit.is_none()
        {
            if popup.motion != Motion::Still {
                animate(gfx, &group, popup.motion, old_height, popup)?;
            } else if old_height > 0.
                && (old_height - popup.frame.h).abs() > 1.
                && popup.drag.is_none()
                && popup.ui.tray_drag.is_none()
            {
                animate(gfx, &group, Motion::Detail, old_height, popup)?;
            }
        }
        popup.motion = Motion::Still;
        popup.group = Some(group.clone());
        self.panel_visual = Some(group);
        self.panel_span = span;
        self.icon_row_span = Span {
            left: span.left.min(*left),
            right: span.right.max(*right),
        };
        Ok(Some(fit.top + size))
    }
}

fn animate(
    gfx: &Gfx,
    group: &ContainerVisual,
    motion: Motion,
    old_height: f32,
    popup: &Flyout,
) -> Result<()> {
    let c = &gfx.compositor;
    let height = popup.frame.h;
    let (ms, sx, sy, alpha) = match motion {
        Motion::Open => (184, 0.93, 0.89, 0.12),
        Motion::Switch => (85, 0.987, 0.975, 0.62),
        Motion::Detail => (
            136,
            1.,
            (old_height / height.max(1.)).clamp(0.87, 1.09),
            0.80,
        ),
        Motion::Still => return Ok(()),
    };
    let ease =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.18, 0.76), Vector2::new(0.26, 1.))?;
    let time = TimeSpan {
        Duration: ms * 10_000,
    };
    let scale = c.CreateVector3KeyFrameAnimation()?;
    scale.SetDuration(time)?;
    if popup.frame.palette.liquid {
        let linear = c.CreateLinearEasingFunction()?;
        for (at, size) in liquid_scale_keys(motion) {
            scale.InsertKeyFrameWithEasingFunction(at, size, &linear)?;
        }
    } else {
        scale.InsertKeyFrame(0., Vector3::new(sx, sy, 1.))?;
        scale.InsertKeyFrameWithEasingFunction(1., Vector3::new(1., 1., 1.), &ease)?;
    }
    group.StartAnimation(h!("Scale"), &scale)?;
    let opacity = c.CreateScalarKeyFrameAnimation()?;
    opacity.SetDuration(time)?;
    opacity.InsertKeyFrame(0., alpha)?;
    opacity.InsertKeyFrameWithEasingFunction(1., 1., &ease)?;
    group.StartAnimation(h!("Opacity"), &opacity)?;
    Ok(())
}

/// Sample the dock's critically damped spring once in normalized time.
/// The compositor owns playback. Never squash rendered text to fit a
/// different page height, or zoom when a device list changes on its own.
pub(super) fn liquid_scale_keys(motion: Motion) -> [(f32, Vector3); 13] {
    let start = match motion {
        Motion::Open => 0.954,
        Motion::Switch => 0.991,
        Motion::Detail | Motion::Still => 1.,
    };
    let mut spring = muelle_core::spring::Spring::at(start, 7.5);
    spring.target = 1.;
    std::array::from_fn(|i| {
        let scale = if i == 12 { 1. } else { spring.value };
        spring.step(1. / 12.);
        (i as f32 / 12., Vector3::new(scale, scale, 1.))
    })
}
