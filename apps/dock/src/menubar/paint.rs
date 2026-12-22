//! Composition primitives shared by the bar and its popups: colors, boxes,
//! text and usage rows.

use anyhow::Result;
use windows::{
    UI::{
        Color,
        Composition::{
            CompositionBrush, CompositionRoundedRectangleGeometry, Compositor, ShapeVisual,
            SpriteVisual, VisualCollection,
        },
    },
    core::Interface,
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    strings,
    usage::{self, Provider, ProviderUsage, State},
};

use super::ISLAND_ROW_HEIGHT;

/// What each limit after the current one takes in a panel row.
const SECONDARY_HEIGHT: f32 = 40.0;

pub(crate) fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

pub(crate) fn add_visual(
    compositor: &Compositor,
    layers: &VisualCollection,
    brush: &CompositionBrush,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Result<SpriteVisual> {
    let visual = compositor.CreateSpriteVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    visual.SetOffset(Vector3 {
        X: x.round(),
        Y: y.round(),
        Z: 0.0,
    })?;
    visual.SetBrush(brush)?;
    layers.InsertAtTop(&visual)?;
    Ok(visual)
}

#[expect(
    clippy::too_many_arguments,
    reason = "A rounded shape needs its rectangle, radius and two colors"
)]
pub(crate) fn add_rounded_box(
    compositor: &Compositor,
    layers: &VisualCollection,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    fill: Color,
    border: Option<Color>,
) -> Result<()> {
    retained_rounded_box(
        compositor, layers, x, y, width, height, radius, fill, border,
    )
    .map(|_| ())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Same rectangle/color inputs as add_rounded_box; retain geometry for small UI updates"
)]
pub(super) fn retained_rounded_box(
    compositor: &Compositor,
    layers: &VisualCollection,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    fill: Color,
    border: Option<Color>,
) -> Result<(ShapeVisual, CompositionRoundedRectangleGeometry)> {
    let geometry = compositor.CreateRoundedRectangleGeometry()?;
    let inset = if border.is_some() { 0.5 } else { 0.0 };
    geometry.SetOffset(Vector2 { X: inset, Y: inset })?;
    geometry.SetSize(Vector2 {
        X: (width - inset * 2.0).max(0.0),
        Y: (height - inset * 2.0).max(0.0),
    })?;
    geometry.SetCornerRadius(Vector2 {
        X: radius.min(width / 2.0),
        Y: radius.min(height / 2.0),
    })?;
    let shape = compositor.CreateSpriteShapeWithGeometry(&geometry)?;
    shape.SetFillBrush(&compositor.CreateColorBrushWithColor(fill)?)?;
    if let Some(border) = border {
        shape.SetStrokeBrush(&compositor.CreateColorBrushWithColor(border)?)?;
        shape.SetStrokeThickness(1.0)?;
    }
    let visual = compositor.CreateShapeVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    visual.SetOffset(Vector3 {
        X: x.round(),
        Y: y.round(),
        Z: 0.0,
    })?;
    visual.Shapes()?.Append(&shape)?;
    layers.InsertAtTop(&visual)?;
    Ok((visual, geometry))
}

#[expect(
    clippy::too_many_arguments,
    reason = "Typography and placement are chosen together for panel labels"
)]
pub(super) fn add_panel_text(
    gfx: &Gfx,
    layers: &VisualCollection,
    value: &str,
    x: f32,
    y: f32,
    scale: f32,
    font_size: f32,
    bold: bool,
    ink: Ink,
    opacity: f32,
) -> Result<LabelBrush> {
    let label = gfx.text_brush_sized(value, scale, font_size, bold, ink)?;
    add_visual(
        &gfx.compositor,
        layers,
        &label.brush.cast()?,
        x,
        y,
        label.width,
        label.height,
    )?
    .SetOpacity(opacity)?;
    Ok(label)
}

#[expect(
    clippy::too_many_arguments,
    reason = "Right-aligned panel labels choose typography and placement together"
)]
pub(super) fn add_panel_text_right(
    gfx: &Gfx,
    layers: &VisualCollection,
    value: &str,
    right: f32,
    y: f32,
    scale: f32,
    font_size: f32,
    bold: bool,
    ink: Ink,
    opacity: f32,
) -> Result<LabelBrush> {
    let label = gfx.text_brush_sized(value, scale, font_size, bold, ink)?;
    add_visual(
        &gfx.compositor,
        layers,
        &label.brush.cast()?,
        right - label.width,
        y,
        label.width,
        label.height,
    )?
    .SetOpacity(opacity)?;
    Ok(label)
}

/// The number is always present when requested. Alert colour reinforces the
/// existing mascot thresholds; rings without logos retain the provider colour.
pub(super) fn quota_ink(remaining: Option<u8>, light: bool) -> Ink {
    match (remaining, light) {
        (Some(0), true) => Ink::Rgb(162, 26, 54),
        (Some(0), false) => Ink::Rgb(255, 132, 146),
        (Some(1..=10), true) => Ink::Rgb(128, 72, 0),
        (Some(1..=10), false) => Ink::Rgb(255, 199, 103),
        (_, true) => Ink::Dark,
        (_, false) => Ink::Light,
    }
}

pub(super) fn indicator_ink(usage: &ProviderUsage, light: bool) -> Ink {
    let current = usage.main_window().filter(|_| !usage.stale());
    quota_ink(current.map(usage::Window::remaining_percent), light)
}

#[expect(
    clippy::too_many_arguments,
    reason = "Each provider row draws its own colors, data and measured rectangle"
)]
pub(super) fn draw_usage_row(
    gfx: &Gfx,
    layers: &VisualCollection,
    provider: Provider,
    usage: &ProviderUsage,
    accent: Color,
    scale: f32,
    light: bool,
    island_width: f32,
    y: f32,
) -> Result<()> {
    let c = &gfx.compositor;
    let px = |logical: f32| (logical * scale).round();
    let ink = if light { Ink::Dark } else { Ink::Light };
    let text = strings::text();
    let left = px(23.0);
    let width = island_width - px(46.0);
    let right = left + width;
    add_rounded_box(
        c,
        layers,
        left + px(12.0),
        y + px(11.0),
        px(32.0),
        px(32.0),
        px(10.0),
        rgba(accent.R, accent.G, accent.B, if light { 31 } else { 41 }),
        None,
    )?;
    if let Some(image) = usage::logo(provider) {
        let icon_size = px(20.0) as u32;
        let image_brush = gfx.icon_brush(image, icon_size)?;
        let brush: CompositionBrush =
            if !matches!(provider, Provider::Claude | Provider::Gemini) && light {
                let tinted = c.CreateMaskBrush()?;
                tinted.SetMask(&image_brush)?;
                tinted.SetSource(&c.CreateColorBrushWithColor(rgba(27, 34, 45, 255))?)?;
                tinted.cast()?
            } else {
                image_brush.cast()?
            };
        add_visual(
            c,
            layers,
            &brush,
            left + px(18.0),
            y + px(17.0),
            icon_size as f32,
            icon_size as f32,
        )?;
    }
    add_panel_text(
        gfx,
        layers,
        provider.name(),
        left + px(53.0),
        y + px(10.0),
        scale,
        14.0,
        true,
        ink,
        1.0,
    )?;
    if let Some(main) = usage.main_window() {
        let chinese = strings::language() == muelle_config::Language::Zh;
        let period = |window: &usage::Window| {
            if chinese {
                window.period(true)
            } else {
                window.title()
            }
        };
        let stale = usage.stale();
        let tone = |remaining| quota_ink((!stale).then_some(remaining), light);
        let track_left = left + px(14.0);
        let track_width = width - px(28.0);
        let end = right - px(14.0);
        let track = if light {
            rgba(29, 51, 77, 37)
        } else {
            rgba(207, 223, 246, 42)
        };
        let draw_bar = |top: f32, height: f32, remaining: u8| -> Result<()> {
            let height = px(height).max(1.0);
            add_rounded_box(
                c,
                layers,
                track_left,
                top,
                track_width,
                height,
                height / 2.0,
                track,
                None,
            )?;
            if remaining > 0 {
                let fill = (track_width * f32::from(remaining) / 100.0)
                    .max(1.0)
                    .min(track_width);
                let tint = match tone(remaining) {
                    Ink::Rgb(r, g, b) => rgba(r, g, b, 255),
                    _ if stale => {
                        if light {
                            rgba(70, 85, 106, 175)
                        } else {
                            rgba(184, 202, 224, 168)
                        }
                    }
                    _ if light => rgba(
                        accent.R - accent.R / 4,
                        accent.G - accent.G / 4,
                        accent.B - accent.B / 4,
                        255,
                    ),
                    _ => accent,
                };
                add_rounded_box(
                    c,
                    layers,
                    track_left,
                    top,
                    fill,
                    height,
                    height / 2.0,
                    tint,
                    None,
                )?;
            }
            Ok(())
        };
        let remaining = main.remaining_percent();
        add_panel_text(
            gfx,
            layers,
            &period(main),
            left + px(53.0),
            y + px(30.0),
            scale,
            11.5,
            false,
            ink,
            0.80,
        )?;
        add_panel_text_right(
            gfx,
            layers,
            &format!("{remaining}%"),
            end,
            y + px(4.0),
            scale,
            21.0,
            true,
            tone(remaining),
            1.0,
        )?;
        add_panel_text_right(
            gfx,
            layers,
            text.usage_remaining,
            end,
            y + px(31.0),
            scale,
            11.0,
            false,
            ink,
            0.8,
        )?;
        draw_bar(y + px(53.0), 6.0, remaining)?;
        if let Some(reset) = main.reset_text() {
            add_panel_text_right(
                gfx,
                layers,
                &format!("{} {reset}", text.usage_resets),
                end,
                y + px(64.0),
                scale,
                11.0,
                false,
                ink,
                0.82,
            )?;
        }
        if stale {
            add_panel_text(
                gfx,
                layers,
                text.usage_stale,
                track_left,
                y + px(64.0),
                scale,
                11.0,
                true,
                ink,
                0.84,
            )?;
        }
        for (index, secondary) in usage.windows.iter().skip(1).enumerate() {
            let row = 88.0 + index as f32 * SECONDARY_HEIGHT;
            let amount = secondary.remaining_percent();
            let reset_width = if let Some(reset) = secondary.reset_text() {
                add_panel_text_right(
                    gfx,
                    layers,
                    &format!("{} {reset}", text.usage_resets),
                    end,
                    y + px(row),
                    scale,
                    11.0,
                    false,
                    ink,
                    0.82,
                )?
                .width
                    + px(9.0)
            } else {
                0.0
            };
            let label = gfx.text_brush_fitted(
                &format!("{} · {amount}%", period(secondary)),
                scale,
                11.5,
                true,
                tone(amount),
                (track_width - reset_width).max(1.0),
            )?;
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                track_left,
                y + px(row),
                label.width,
                label.height,
            )?;
            draw_bar(y + px(row + 20.0), 4.0, amount)?;
        }
    } else {
        let message = match usage.state {
            State::Loading => text.usage_loading,
            State::SignIn if provider == Provider::Claude => text.usage_claude_sign_in,
            State::SignIn if provider == Provider::Gemini => text.usage_gemini_sign_in,
            State::SignIn => text.usage_sign_in,
            State::Ready | State::Unavailable if usage.local_account.is_some() => {
                text.usage_claude_sign_in
            }
            State::Ready | State::Unavailable => text.usage_unavailable,
        };
        for (index, line) in message.lines().take(2).enumerate() {
            let label =
                gfx.text_brush_fitted(line, scale, 12.0, false, ink, (width - px(67.0)).max(1.0))?;
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                left + px(53.0),
                y + px(43.0 + index as f32 * 18.0),
                label.width,
                label.height,
            )?
            .SetOpacity(0.72)?;
        }
    }
    Ok(())
}

pub(super) fn usage_row_height(usage: &ProviderUsage) -> f32 {
    // A row has room for the current limit and a line; each further limit
    // adds its text and bar.
    let more = usage.windows.len().saturating_sub(1);
    ISLAND_ROW_HEIGHT
        + if more == 0 {
            0.0
        } else {
            14.0 + (more - 1) as f32 * SECONDARY_HEIGHT
        }
}
