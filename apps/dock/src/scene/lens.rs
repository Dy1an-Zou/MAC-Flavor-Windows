//! DWM explicitly forbids transforming host backdrops. Concentrate their
//! live colour at the rim and bend only the local wallpaper reflection.

use super::{DockEdge, Gfx, Result, SpriteVisual, Vector2, rgba, v2, v3};
use std::cell::Cell;
use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{
        IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
    },
    UI::Composition::{
        CompositionEffectFactoryLoadStatus, CompositionEffectSourceParameter,
        CompositionMappingMode, Compositor, ContainerVisual,
    },
    Win32::{
        Foundation::{E_BOUNDS, E_INVALIDARG, E_NOTIMPL},
        Graphics::Direct2D::CLSID_D2D1Saturation,
        System::WinRT::Graphics::Direct2D::{
            GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop,
            IGraphicsEffectD2D1Interop_Impl,
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, Result as WinResult, h, implement},
};

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct RimColor {
    source: IGraphicsEffectSource,
}

impl IGraphicsEffectSource_Impl for RimColor_Impl {}

impl IGraphicsEffect_Impl for RimColor_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(HSTRING::from("Rim"))
    }

    fn SetName(&self, _: &HSTRING) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for RimColor_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(CLSID_D2D1Saturation)
    }

    fn GetNamedPropertyMapping(
        &self,
        _: &PCWSTR,
        _: *mut u32,
        _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        // No animated properties.
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(1)
    }

    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(1.52)?,
            _ => return Err(E_BOUNDS.into()),
        }
        .cast()
    }

    fn GetSource(&self, index: u32) -> WinResult<IGraphicsEffectSource> {
        if index != 0 {
            return Err(E_BOUNDS.into());
        }
        Ok(self.source.clone())
    }

    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(1)
    }
}

pub(super) fn edges(c: &Compositor, scale: f32) -> Result<ContainerVisual> {
    let group = c.CreateContainerVisual()?;
    group.SetRelativeSizeAdjustment(v2(1., 1.))?;
    let depth = (9. * scale).round();
    let source = CompositionEffectSourceParameter::Create(h!("LensBackdrop"))?;
    let host = c.CreateHostBackdropBrush()?;
    let effect: IGraphicsEffect = RimColor {
        source: source.cast()?,
    }
    .into();
    let factory = c.CreateEffectFactory(&effect)?;
    if matches!(
        factory.LoadStatus()?,
        CompositionEffectFactoryLoadStatus::Other
            | CompositionEffectFactoryLoadStatus::EffectTooComplex
    ) {
        anyhow::bail!("DWM rim effect: {:?}", factory.ExtendedError()?);
    }
    for (side, far) in [(false, false), (false, true), (true, false), (true, true)] {
        let color = factory.CreateBrush()?;
        color.SetSourceParameter(h!("LensBackdrop"), &host)?;
        let alpha = c.CreateLinearGradientBrush()?;
        let normal = if side { v2(1., 0.) } else { v2(0., 1.) };
        let zero = v2(0., 0.);
        alpha.SetStartPoint(if far { normal } else { zero })?;
        alpha.SetEndPoint(if far { zero } else { normal })?;
        for (pos, weight) in [(0., 232), (0.32, 200), (0.72, 65), (1., 0)] {
            alpha.ColorStops()?.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(pos, rgba(255, 255, 255, weight))?,
            )?;
        }
        let mask = c.CreateMaskBrush()?;
        mask.SetSource(&color)?;
        mask.SetMask(&alpha)?;
        let strip = c.CreateSpriteVisual()?;
        strip.SetBrush(&mask)?;
        strip.SetRelativeSizeAdjustment(v2(normal.Y, normal.X))?;
        strip.SetSize(v2(normal.X * depth, normal.Y * depth))?;
        if far {
            strip.SetRelativeOffsetAdjustment(v3(normal.X, normal.Y))?;
            strip.SetOffset(v3(-normal.X * depth, -normal.Y * depth))?;
        }
        group.Children()?.InsertAtTop(&strip)?;
    }
    Ok(group)
}

/// A stationary window gets a stationary glint. Its only input is the
/// existing magnification spring. No new frame timer or mouse hook.
pub(super) struct Glint {
    sprite: SpriteVisual,
    pub(super) enabled: Cell<bool>,
    edge: DockEdge,
    span: f32,
}

impl Glint {
    pub(super) fn new(gfx: &Gfx, edge: DockEdge, scale: f32, enabled: bool) -> Result<Self> {
        let c = &gfx.compositor;
        let span = 126. * scale;
        let radius = 22. * scale;
        let center = match edge {
            DockEdge::Bottom => v2(span, 0.),
            DockEdge::Left => v2(radius, span),
            DockEdge::Right => v2(0., span),
        };
        let gradient = c.CreateRadialGradientBrush()?;
        gradient.SetMappingMode(CompositionMappingMode::Absolute)?;
        gradient.SetEllipseCenter(center)?;
        gradient.SetEllipseRadius(if edge.is_vertical() {
            v2(radius, span)
        } else {
            v2(span, radius)
        })?;
        for (pos, weight) in [(0., 100), (0.24, 52), (0.58, 16), (1., 0)] {
            gradient.ColorStops()?.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(pos, rgba(250, 253, 255, weight))?,
            )?;
        }
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetSize(if edge.is_vertical() {
            v2(radius, 2. * span)
        } else {
            v2(2. * span, radius)
        })?;
        sprite.SetOpacity(0.)?;
        sprite.SetBrush(&gradient)?;
        Ok(Self {
            sprite,
            enabled: Cell::new(enabled),
            edge,
            span,
        })
    }

    pub(super) fn attach(&self, parent: &ContainerVisual) -> Result<()> {
        Ok(parent.Children()?.InsertAtTop(&self.sprite)?)
    }

    pub(super) fn apply(
        &self,
        cursor: f32,
        amount: f32,
        size: Vector2,
        animate: bool,
    ) -> Result<()> {
        if !animate || !self.enabled.get() || amount <= 0. {
            return self.hide();
        }
        let offset = cursor - self.span;
        self.sprite.SetOffset(match self.edge {
            DockEdge::Bottom => v3(offset, 0.),
            DockEdge::Left => v3(size.X - self.sprite.Size()?.X, offset),
            DockEdge::Right => v3(0., offset),
        })?;
        Ok(self.sprite.SetOpacity(amount.clamp(0., 1.))?)
    }

    pub(super) fn hide(&self) -> Result<()> {
        Ok(self.sprite.SetOpacity(0.)?)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        DockFrame, Frame, Glass, Look, Material, Scene, SceneInput, SlotContent, Theme,
    };
    use super::*;
    use muelle_core::{
        layout::{ItemKind, Metrics, layout},
        magnify::{Magnifier, magnify},
    };
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };

    /// A fixed set of public system icons. The scene receives a scripted
    /// position, never a real input event. No HWND, desktop or app roster.
    #[cfg(feature = "motion-lab")]
    #[test]
    #[ignore = "Offscreen release footage with a synthetic backdrop"]
    fn native_hover_showcase() -> Result<()> {
        use muelle_shell::{
            icon_cache::IconCache,
            tiles::{self, Glyph, Style},
        };
        use std::{fs::File, path::PathBuf};
        let Some(dir) = std::env::var_os("MUELLE_DOCK_SEQUENCE").map(PathBuf::from) else {
            return Ok(());
        };
        // SAFETY: test thread owns its dispatcher, no window is opened.
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let cache = IconCache::new(std::env::temp_dir().join("showcase-icons"));
        let mut icons = Vec::new();
        for id in [
            r"C:\Windows\explorer.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Windows\System32\notepad.exe",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            r"C:\Windows\System32\Taskmgr.exe",
            r"C:\Windows\System32\cmd.exe",
            muelle_shell::recycle_bin::PARSING_NAME,
        ] {
            if let Ok(app) = cache.get(id, 256)
                && let Some(glyph) = Glyph::measure(&app.icon)
            {
                let tile = tiles::compose_scaled(&app.icon, &glyph, 192, None, Style::Light, 114);
                icons.push(gfx.icon_brush(&tile, 192)?);
            }
        }
        anyhow::ensure!(icons.len() >= 4, "missing demo system icons");
        let items: Vec<_> = icons
            .iter()
            .enumerate()
            .map(|(i, brush)| SlotContent {
                icon: Some(brush),
                running: matches!(i, 0 | 1 | 4),
                ..Default::default()
            })
            .collect();
        let layout = layout(
            &vec![ItemKind::Icon; items.len()],
            &Metrics {
                icon: 56.,
                ..Metrics::DEFAULT
            }
            .scaled(2.),
        );
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let width = layout.width + 224.;
        root.SetSize(v2(width, 288.))?;
        let paper = c.CreateSpriteVisual()?;
        paper.SetSize(root.Size()?)?;
        let gradient = c.CreateLinearGradientBrush()?;
        gradient.SetStartPoint(v2(0., 0.))?;
        gradient.SetEndPoint(v2(1., 0.38))?;
        for (at, color) in [
            (0., rgba(76, 32, 48, 255)),
            (0.29, rgba(223, 79, 39, 255)),
            (0.47, rgba(255, 167, 26, 255)),
            (0.70, rgba(255, 212, 114, 255)),
            (1., rgba(246, 104, 40, 255)),
        ] {
            gradient
                .ColorStops()?
                .Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
        }
        paper.SetBrush(&gradient)?;
        root.Children()?.InsertAtTop(&paper)?;
        let scene = Scene::build(
            &gfx,
            &SceneInput {
                layout: &layout,
                contents: &items,
                scale: 2.,
                // A private composition tree has no real DWM host.
                theme: Theme::new(Look {
                    material: Material::LiquidGlass,
                    light: true,
                    glass: Glass::Translucent,
                }),
                frame: DockFrame::new(DockEdge::Bottom, (112., 110.), layout.height),
                shimmer_enabled: true,
                holiday_theme: false,
                remove_label: None,
            },
        )?;
        root.Children()?.InsertAtTop(&scene.root)?;
        let mag = Magnifier {
            range: 274.,
            max_scale: 1.47,
        };
        let smooth = |v: f32| {
            let u = v.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let mut still = Vec::new();
        for i in 0..72 {
            let time = i as f32 / 71.;
            let amount = smooth((time - 0.05) * 8.) * smooth((0.95 - time) * 8.);
            let cursor = 84. + (layout.width - 168.) * smooth((time - 0.12) / 0.76);
            let state = magnify(&layout, cursor, amount, &mag);
            scene.apply(&Frame {
                state: &state,
                light: (cursor, amount),
                hovered: None,
                lifts: &[0.; 7],
                drag: None,
                target: None,
                slide: 0.,
                snap: amount == 0.,
                visible: true,
            })?;
            let (w, h, pixels) = crate::gfx::visual_test::pixels(&gfx, &root)?;
            if i == 0 {
                still = pixels.clone();
            }
            if i == 36 {
                assert!(
                    pixels
                        .iter()
                        .zip(&still)
                        .filter(|(a, b)| a.abs_diff(**b) > 16)
                        .count()
                        > 10000
                );
            }
            let mut png =
                png::Encoder::new(File::create(dir.join(format!("Hover-{i:03}.png")))?, w, h);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()?.write_image_data(&pixels)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "Private composition tree only. No visible window or desktop capture."]
    fn liquid_dock_native_layers_and_rebind() -> Result<()> {
        // SAFETY: A new STA and dispatcher owned by this test thread.
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        for (edge, scale) in [
            (DockEdge::Bottom, 1.),
            (DockEdge::Left, 1.25),
            (DockEdge::Right, 1.5),
            (DockEdge::Bottom, 2.),
        ] {
            let layout = layout(&[ItemKind::Icon; 4], &Metrics::DEFAULT.scaled(scale));
            let state = magnify(
                &layout,
                104. * scale,
                0.7,
                &Magnifier {
                    range: 144. * scale,
                    max_scale: 1.4,
                },
            );
            for glass in [Glass::Blurred, Glass::Translucent, Glass::Solid] {
                let scene = Scene::build(
                    &gfx,
                    &SceneInput {
                        layout: &layout,
                        contents: &[SlotContent::default(); 4],
                        theme: Theme::new(Look {
                            material: Material::LiquidGlass,
                            light: false,
                            glass,
                        }),
                        scale,
                        frame: DockFrame::new(edge, (0., 0.), layout.height),
                        shimmer_enabled: true,
                        holiday_theme: false,
                        remove_label: None,
                    },
                )?;
                assert!(scene.shimmer.is_none());
                assert_eq!(
                    scene.frames.len(),
                    if glass.is_translucent() { 4 } else { 3 }
                );
                let frame = Frame {
                    state: &state,
                    light: (104. * scale, 0.7),
                    hovered: None,
                    lifts: &[0.; 4],
                    drag: None,
                    target: None,
                    slide: 0.,
                    snap: false,
                    visible: true,
                };
                scene.apply(&frame)?;
                assert_eq!(scene.reflection.is_some(), glass.has_backdrop());
                if glass.has_backdrop() {
                    scene.set_reflection(
                        &gfx,
                        &super::super::IconImage {
                            width: 2,
                            height: 2,
                            bgra: vec![48; 16],
                        },
                    )?;
                    assert!(scene.reflection.as_ref().unwrap().Brush().is_ok());
                }
                assert_eq!(
                    gfx.refresh_backdrops(&scene.root)?,
                    if glass.has_backdrop() { 5 } else { 0 }
                );
                assert_eq!(scene.glint.is_some(), glass.is_translucent());
                if let Some(glint) = &scene.glint {
                    glint.apply(104., 0.7, v2(200., 200.), true)?;
                    assert_eq!(glint.sprite.Opacity()?, 0.7);
                    scene.set_shimmer_visible(false)?;
                    assert_eq!(glint.sprite.Opacity()?, 0.);
                    scene.set_shimmer_enabled(false);
                    glint.apply(120., 1., v2(200., 200.), true)?;
                    assert_eq!(glint.sprite.Opacity()?, 0.);
                }
            }
        }
        Ok(())
    }
}
