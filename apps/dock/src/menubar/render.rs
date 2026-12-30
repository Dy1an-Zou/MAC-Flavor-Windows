//! Building the bar's visuals from its look, and the island (notch or
//! bubbles) on it.

mod labels;
pub(super) use labels::Labels;

#[cfg(test)]
#[path = "status_strip_tests.rs"]
mod status_strip_tests;

use anyhow::{Context, Result};
use crate::gfx::liquid_symbols::Symbol;
use muelle_config::{IslandPosition, IslandStyle, MenuBarIcon, PlayerStyle, UsageGauge};
use muelle_shell::{accessories::Kind as AccessoryKind, status::Network, system};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Right-side status refreshes must not shape every menu title again.
pub(super) struct Headings {
    names: Vec<String>,
    scale: f32,
    ink: Ink,
    brushes: Vec<LabelBrush>,
    more: LabelBrush,
}
impl Headings {
    fn new(
        gfx: &Gfx,
        model: &crate::app::global_menu::Model,
        scale: f32,
        ink: Ink,
    ) -> Result<Self> {
        let names: Vec<_> = model.headings().skip(1).map(str::to_owned).collect();
        let brushes = names
            .iter()
            .map(|s| gfx.text_brush_fitted(s, scale, 13., false, ink, 140. * scale))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            names,
            scale,
            ink,
            brushes,
            more: gfx.text_brush_sized("»", scale, 15., true, ink)?,
        })
    }
}
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        CompositionSpriteShape, CompositionSurfaceBrush, ContainerVisual, SpriteVisual,
        VisualCollection,
    },
    Win32::Foundation::RECT,
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance,
    gfx::{Gfx, Ink, LabelBrush},
    scene::Theme,
};

use super::{
    Action, CIRCLE_GAP, CIRCLE_LINE, HIT_SLOP, ICON_DIP, ICON_MARGIN, ICON_PRESSED_INSET,
    ISLAND_EXPANDED_WIDTH, ITEM_GAP, Island, IslandAction, IslandHit, Look, MONITOR_COLUMN_GAP,
    MONITOR_FONT, MONITOR_TUCK, MenuBar, PANEL_GAP, PANEL_RADIUS, PANEL_SHADOW_MARGIN,
    PLAYER_CARD_WIDTH, SIDE_MARGIN, SQUARES_GAP, Span, animate_scale,
    controls::volume_popover_layout,
    glyph, icon_side, icon_time,
    island::{
        IslandGeometry, bubble_panel_span, bubble_surface, bubble_trigger_layout,
        draw_bubble_player, draw_bubble_usage, draw_compact_player, draw_compact_usage,
        island_providers, island_surface, move_triggers, panel_span, popup_surface,
        prepare_bubble_music, prepare_notch_music_width, track_title, trigger_layout_sized,
    },
    merged::{MergedClip, Reveal, content_span, merged_span, merged_surface, tint_of, tint_panel},
    paint::{add_rounded_box, add_visual, retained_rounded_box, rgba},
    pressed_fill,
    usage_capsules::{draw_groups, draw_ring_usage, groups_width, resize_usage, usage_groups},
    volume_mixer,
    window::{HitZones, set_hit_zones},
};

/// The widest a phrase of the user gets, and the least room worth showing it
/// in, in DIPs.
const QUOTE_WIDTH: f32 = 420.0;
const QUOTE_LEAST: f32 = 90.0;
/// How far the app's name rises above the middle of the bar, in DIPs: the
/// letters sit about this low in their line box at the bar's 13 DIP size.
const NAME_LIFT: f32 = 1.2;
/// How long the grown notch takes to open.
const OPENING: Duration = Duration::from_millis(280);

/// Prefer the stretch already in use when its neighbour becomes a little
/// wider. Overlapping capsules form one obstacle, never a new walking lane.
fn walk_gap<const N: usize>(
    previous: Span,
    start: f32,
    finish: f32,
    mut obstacles: [Span; N],
    clear: f32,
    minimum: f32,
) -> Span {
    obstacles.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut best = Span::default();
    let mut rank = (0., 0.);
    let mut from = start;
    for obstacle in obstacles
        .into_iter()
        .filter(|s| s.width() > 0.)
        .chain([Span {
            left: finish,
            right: finish,
        }])
    {
        let span = Span {
            left: from + clear,
            right: obstacle.left.min(finish) - clear,
        };
        from = from.max(obstacle.right);
        if span.width() < minimum {
            continue;
        }
        let overlap = (span.right.min(previous.right) - span.left.max(previous.left)).max(0.);
        let score = (overlap, span.width());
        if score > rank {
            rank = score;
            best = span;
        }
    }
    best
}

/// One set of live status brushes per bar. Reuse the surfaces already on the
/// screen, but recompute layout and hit regions whenever the bar is rebuilt.
/// Keeping the complete input here also prevents reuse across themes or DPI.
#[derive(PartialEq)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct StatusKey {
    layout: super::layout::Layout,
    liquid: bool,
    size: f32,
    clock_scale: f32,
    ink: Ink,
    notifications: bool,
    unread: bool,
    silenced: bool,
    status: super::Status,
    battery: Option<system::Battery>,
    accessories: [Option<super::AccessoryReading>; 3],
    weather: Option<Arc<super::BarWeather>>,
    input: Option<String>,
    tray: crate::tray::Snapshot,
}

impl StatusKey {
    fn new(look: &Look, size: f32, ink: Ink) -> Self {
        Self {
            size,
            layout: look.widgets.layout,
            liquid: look.material == muelle_config::Material::LiquidGlass && look.contrast.is_none(),
            clock_scale: look.scale * f32::from(look.widgets.clock_size) / 13.0,
            ink,
            notifications: look.widgets.notifications,
            unread: look.widgets.notifications && look.unread_notifications,
            silenced: look.widgets.notifications && look.notifications_silenced,
            status: look.status,
            battery: look.battery,
            accessories: look.accessories,
            weather: look.weather.clone(),
            input: look.input.clone(),
            tray: look.tray.clone(),
        }
    }
}

pub(super) struct StatusStrip {
    key: StatusKey,
    clock: String,
    clock_index: Option<usize>,
    items: Vec<(LabelBrush, Action)>,
    labels: Vec<(Action, LabelBrush)>,
}

struct StripFit {
    gap: f32,
    labels: bool,
    collapsed: Vec<Action>,
}

// Status items are placed right to left. Keep individual labels and user
// ordering, but give adjacent battery readings a single button and anchor.
fn push_status_zone(zones: &mut Vec<(f32, f32, Action)>, left: f32, right: f32, action: Action) {
    if matches!(action, Action::Accessory(_))
        && let Some((start, _, last @ Action::Accessory(_))) = zones.last_mut()
    {
        *start = left;
        *last = Action::Accessory(None);
    } else {
        zones.push((left, right, action));
    }
}

impl StatusStrip {
    /// Shrink gaps first, then omit secondary labels. On a narrow screen,
    /// move low-priority actions into the same organizer as tray overflow.
    /// The common case doesn't allocate or measure text on a clock tick.
    fn fit(&self, space: f32, gap: f32, min_gap: f32, inner: f32) -> StripFit {
        let mut fit = StripFit {
            gap,
            labels: true,
            collapsed: Vec::new(),
        };
        let n = self.items.len() as f32;
        if n == 0. {
            return fit;
        }
        let icons = self.items.iter().map(|(b, _)| b.width).sum::<f32>();
        let labels = self
            .labels
            .iter()
            .map(|(_, b)| b.width + inner)
            .sum::<f32>();
        let min_gap = min_gap.min(gap);
        let available = (space - icons - labels) / n;
        fit.gap = gap.min(available.floor().max(min_gap));
        if icons + labels + n * fit.gap <= space {
            return fit;
        }
        fit.labels = false;
        fit.gap = gap.min(((space - icons) / n).floor().max(min_gap));
        let mut total = icons + n * fit.gap;
        if total <= space {
            return fit;
        }
        let priority = |a: &Action| match a {
            Action::TrayIcon(_) => 0,
            Action::Widgets | Action::TaskView => 1,
            Action::Accessory(_) => 2,
            Action::Search | Action::Display | Action::Notifications | Action::Power => 3,
            Action::InputLanguage | Action::Bluetooth | Action::Network | Action::Sound => 4,
            Action::Clock | Action::Weather => 5,
            Action::Microphone | Action::Camera => 6,
            Action::HiddenIcons => 7,
            _ => 8,
        };
        let mut candidates = self.items.iter().collect::<Vec<_>>();
        candidates.sort_by_key(|(_, a)| priority(a));
        for (item, a) in candidates {
            if total <= space {
                break;
            }
            fit.collapsed.push(*a);
            total -= item.width + fit.gap;
        }
        fit
    }

    fn prepare<'a>(
        slot: &'a mut Option<Self>,
        gfx: &Gfx,
        key: StatusKey,
        clock: &str,
    ) -> Result<&'a Self> {
        if slot.as_ref().is_none_or(|old| old.key != key) {
            return Ok(slot.insert(Self::draw(gfx, key, clock)?));
        }
        let strip = slot.as_mut().context("missing status strip")?;
        if let Some(i) = strip.clock_index
            && strip.clock != clock
        {
            let label = gfx.text_brush(clock, key.clock_scale, false, key.ink)?;
            strip.items[i].0 = label;
            clock.clone_into(&mut strip.clock);
        }
        Ok(strip)
    }

    fn draw(gfx: &Gfx, key: StatusKey, clock: &str) -> Result<Self> {
        let (status, size, ink) = (key.status, key.size, key.ink);
        let symbol = |layers: &[(char, f32)]| gfx.glyph_brush(layers, size, ink);
        // The bell, the headphones and the switches fill more of their box
        // than the other glyphs, and a tray bitmap less: evened out.
        let tall = |glyph: char| gfx.glyph_brush(&[(glyph, 1.0)], size * 0.87, ink);
        let mut items: Vec<(LabelBrush, Action)> = Vec::with_capacity(12 + key.tray.icons().len());
        // The notification bell, when chosen, takes the very end of the bar.
        if key.notifications {
            items.push((
                gfx.notification_bell_brush(
                    glyph::bell(key.silenced),
                    size * 0.87,
                    ink,
                    key.unread,
                )?,
                Action::Notifications,
            ));
        }
        if key.layout.visible(Action::Clock) {
            items.push((
                gfx.text_brush(clock, key.clock_scale, false, ink)?,
                Action::Clock,
            ));
        }
        items.push((
            if key.liquid {
                gfx.liquid_symbol(Symbol::Controls, size, ink)?
            } else {
                gfx.control_center_brush(size * 0.82, ink)?
            },
            Action::QuickSettings,
        ));
        // Privacy indicators, as the Windows tray shows them: something is
        // using the microphone or camera right now.
        let privacy = status.privacy;
        for (on, glyph, action) in [
            (privacy.microphone, glyph::MICROPHONE, Action::Microphone),
            (privacy.camera, glyph::CAMERA, Action::Camera),
        ] {
            if on {
                let color = if action == Action::Camera {
                    Ink::Rgb(36, 202, 98)
                } else {
                    Ink::Rgb(255, 149, 31)
                };
                items.push((gfx.indicator_brush(glyph, size, ink, color)?, action));
            }
        }
        if key.layout.visible(Action::Search) {
            let search = if key.liquid {
                gfx.liquid_symbol(Symbol::Search, size, ink)?
            } else {
                symbol(&[(glyph::SEARCH, 1.0)])?
            };
            items.push((search, Action::Search));
        }
        // A disabled radio and an absent output still need an accessible
        // way back in. A hidden icon can also be reached in Control Center.
        items.push((symbol(&[(glyph::BLUETOOTH, 1.0)])?, Action::Bluetooth));
        match status.network {
            Network::Wifi { bars, has_internet } => {
                items.push((
                    gfx.wifi_brush(bars, has_internet, size, ink)?,
                    Action::Network,
                ));
            }
            Network::Ethernet => {
                items.push((symbol(&[(glyph::ETHERNET, 1.0)])?, Action::Network));
            }
            Network::Offline => {
                items.push((symbol(&[(glyph::OFFLINE, 1.0)])?, Action::Network));
            }
            Network::Airplane => {
                items.push((symbol(&[(glyph::AIRPLANE, 1.0)])?, Action::Network));
            }
        }
        if key.liquid {
            let level = status.volume.filter(|v| !v.muted).map(|v| v.level.min(3));
            items.push((gfx.liquid_symbol(Symbol::Speaker(level), size, ink)?, Action::Sound));
        } else if let Some(volume) = status.volume {
            let speaker = if volume.muted {
                glyph::MUTE
            } else {
                glyph::VOLUME[usize::from(volume.level.min(3))]
            };
            items.push((symbol(&[(speaker, 1.0)])?, Action::Sound));
        } else {
            items.push((symbol(&[(glyph::MUTE, 1.)])?, Action::Sound));
        }
        items.push((symbol(&[('\u{e7f4}', 1.)])?, Action::Display));
        let mut labels = Vec::new();
        if let Some(battery) = key.battery {
            if key.layout.percent
                && key
                    .layout
                    .battery_percent
                    .unwrap_or(status.battery_percentage)
            {
                labels.push((
                    Action::Power,
                    gfx.text_brush(&format!("{}%", battery.percent), size, false, ink)?,
                ));
            }
            items.push((
                gfx.battery_brush(battery.percent, battery.charging, battery.saver, size, ink)?,
                Action::Power,
            ));
        }
        if key.layout.combined && key.accessories.iter().any(Option::is_some) {
            let combined = if key.accessories.iter().flatten().any(|d| d.charging) {
                gfx.charge_brush('\u{e772}', size, ink)?
            } else {
                symbol(&[('\u{e772}', 1.)])?
            };
            items.push((combined, Action::Accessory(None)));
        }
        for device in
            key.accessories.into_iter().flatten().rev().filter(|d| {
                !key.layout.combined && key.layout.visible(Action::Accessory(Some(d.kind)))
            })
        {
            let value = device.figure();
            if key.layout.percent {
                labels.push((
                    Action::Accessory(Some(device.kind)),
                    gfx.text_brush(&value, size, false, ink)?,
                ));
            }
            let icon = match device.kind {
                AccessoryKind::Mouse => glyph::MOUSE,
                AccessoryKind::Keyboard => glyph::KEYBOARD,
                AccessoryKind::Headset => glyph::HEADSET,
            };
            let item = match device.kind {
                _ if device.charging => gfx.charge_brush(icon, size, ink)?,
                AccessoryKind::Headset => tall(icon)?,
                AccessoryKind::Mouse | AccessoryKind::Keyboard => symbol(&[(icon, 1.0)])?,
            };
            items.push((item, Action::Accessory(Some(device.kind))));
        }
        if let Some(language) = &key.input {
            let image = if key.layout.labels {
                gfx.input_brush(language, size, ink)?
            } else {
                symbol(&[(glyph::KEYBOARD, 1.)])?
            };
            items.push((image, Action::InputLanguage));
        }
        for icon in key
            .tray
            .icons()
            .iter()
            .rev()
            .filter(|_| key.layout.visible(Action::TrayIcon(0)))
        {
            let side = (15.0 * size).round();
            items.push((
                LabelBrush {
                    brush: gfx.icon_brush(&icon.image, side as u32)?,
                    width: side,
                    height: side,
                },
                Action::TrayIcon(icon.id),
            ));
        }
        // The tray organizer is another top-bar page.
        items.push((symbol(&[(glyph::HIDDEN_ICONS, 1.0)])?, Action::HiddenIcons));
        if key
            .layout
            .enabled(Action::TaskView, status.buttons.task_view)
        {
            items.push((symbol(&[(glyph::TASK_VIEW, 1.0)])?, Action::TaskView));
        }
        if key.layout.enabled(Action::Widgets, status.buttons.widgets) {
            items.push((symbol(&[(glyph::WIDGETS, 1.0)])?, Action::Widgets));
        }
        // Both visuals share one hit target. The temperature yields first
        // on a narrow bar; its tooltip still includes the full reading.
        if let Some(weather) = &key.weather {
            let side = (21.0 * size).round();
            labels.push((
                Action::Weather,
                gfx.text_brush(&weather.degrees, size, false, ink)?,
            ));
            items.push((
                LabelBrush {
                    brush: gfx.weather_icon(weather.glyph, side / 40.0)?,
                    width: side,
                    height: side,
                },
                Action::Weather,
            ));
        }
        items.retain(|(_, a)| key.layout.visible(*a));
        labels.retain(|(a, _)| key.layout.visible(*a));
        // Draw right to left. A stable sort preserves the user's tray order.
        items.sort_by_key(|(_, a)| std::cmp::Reverse(key.layout.order(*a)));
        let clock_index = items.iter().position(|(_, a)| *a == Action::Clock);
        Ok(Self {
            key,
            clock: clock.to_owned(),
            clock_index,
            items,
            labels,
        })
    }
}

impl MenuBar {
    /// The icon before the app's name, `side` pixels square, as it is while
    /// its menu is `open` or closed; if it `moves`, it gets there from the
    /// other state. The ring fills, Windows' squares turn, and all dip.
    fn menu_icon(
        &self,
        gfx: &Gfx,
        look: &Look,
        shown: MenuBarIcon,
        side: f32,
        open: bool,
        moves: bool,
    ) -> Result<ContainerVisual> {
        let c = &gfx.compositor;
        let scale = look.scale;
        let left = self.wallpaper.ends(look).left;
        let ink = if left.light {
            rgba(0, 0, 0, 220)
        } else {
            rgba(255, 255, 255, 240)
        };
        let middle = Vector3::new(side / 2.0, side / 2.0, 0.0);
        let icon = c.CreateContainerVisual()?;
        icon.SetSize(Vector2::new(side, side))?;
        icon.SetCenterPoint(middle)?;
        let parts = icon.Children()?;
        match shown {
            MenuBarIcon::Windows => {
                let gap = (SQUARES_GAP * scale).round().max(1.0);
                let square = ((side - gap) / 2.0).floor();
                for column in 0..2u8 {
                    for row in 0..2u8 {
                        add_rounded_box(
                            c,
                            &parts,
                            f32::from(column) * (square + gap),
                            f32::from(row) * (square + gap),
                            square,
                            square,
                            0.0,
                            ink,
                            None,
                        )?;
                    }
                }
                // A quarter turn lands on the same squares.
                if moves {
                    let turn = c.CreateScalarKeyFrameAnimation()?;
                    turn.InsertKeyFrame(0.0, if open { 0.0 } else { 90.0 })?;
                    turn.InsertKeyFrame(1.0, if open { 90.0 } else { 0.0 })?;
                    turn.SetDuration(icon_time())?;
                    icon.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
                }
            }
            MenuBarIcon::Macos => {
                let brush = gfx.macos_icon_brush(side, left.ink())?;
                add_visual(c, &parts, &brush.cast()?, 0.0, 0.0, side, side)?;
            }
            MenuBarIcon::Custom => {
                if let Some((_, image)) = &self.picture {
                    let brush = gfx.icon_brush(image, side as u32)?;
                    add_visual(c, &parts, &brush.cast()?, 0.0, 0.0, side, side)?;
                }
            }
            MenuBarIcon::Ring => {
                let line = CIRCLE_LINE * scale;
                let (ring, outline) = retained_rounded_box(
                    c,
                    &parts,
                    0.0,
                    0.0,
                    side,
                    side,
                    side / 2.0,
                    rgba(0, 0, 0, 0),
                    Some(ink),
                )?;
                // A line thicker than a border's, kept inside the circle.
                outline.SetOffset(Vector2::new(line / 2.0, line / 2.0))?;
                outline.SetSize(Vector2::new(side - line, side - line))?;
                outline.SetCornerRadius(Vector2::new((side - line) / 2.0, (side - line) / 2.0))?;
                ring.Shapes()?
                    .GetAt(0)?
                    .cast::<CompositionSpriteShape>()?
                    .SetStrokeThickness(line)?;
                // Solid while open: a disc that grows from its middle.
                let (disc, _) =
                    retained_rounded_box(c, &parts, 0.0, 0.0, side, side, side / 2.0, ink, None)?;
                disc.SetCenterPoint(middle)?;
                let rest = if open { 1.0 } else { 0.0 };
                disc.SetScale(Vector3::new(rest, rest, 1.0))?;
                if moves {
                    animate_scale(c, &disc.cast()?, &[(0.0, 1.0 - rest), (1.0, rest)])?;
                }
            }
        }
        if moves {
            animate_scale(c, &icon.cast()?, &[(0.0, 1.0), (0.4, ICON_DIP), (1.0, 1.0)])?;
        }
        Ok(icon)
    }

    pub(super) fn build(&mut self, gfx: &Gfx, look: &Look) -> Result<()> {
        self.metrics.requests += 1;
        self.rebuild(gfx, look)
    }

    pub(super) fn rebuild(&mut self, gfx: &Gfx, look: &Look) -> Result<()> {
        self.music_bars.clear();
        let c = &gfx.compositor;
        if self.labels.device_changed(gfx) {
            self.status_strip = None;
            self.heading_labels = None;
        }
        self.labels.clear();
        let scale = look.scale;
        let px = |logical: f32| (logical * scale).round();
        let screen = look.screen;
        let (width, height) = (
            (screen.right - screen.left) as f32,
            px(f32::from(look.widgets.layout.height)),
        );
        let mut panel_bottom = height + px(PANEL_GAP) + px(look.panel_height());
        let mut visual_height = if look.panel.is_some() {
            panel_bottom + px(PANEL_SHADOW_MARGIN)
        } else {
            height
        };
        let ends = self.wallpaper.ends(look);
        let ink = ends.left.ink();
        let protect = look.material == muelle_config::Material::LiquidGlass
            && look.glass.has_backdrop()
            && look.tint.is_none()
            && look.contrast.is_none();

        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: width,
            Y: visual_height,
        })?;
        let layers = root.Children()?;
        // Without transparency the bar is solid, as macOS draws it with
        // "Reduce transparency".
        let theme = Theme::for_bar(appearance::Look {
            material: look.material,
            light: look.light,
            glass: look.glass,
        });
        let theme = theme.menu_surface(look.widgets.layout.opacity, look.widgets.layout.blur);
        let theme = look.tint.map_or(theme, |color| theme.tinted(color));
        let fills = theme.fills(gfx)?;
        for (index, brush) in fills.iter().enumerate() {
            let fill = c.CreateSpriteVisual()?;
            fill.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            fill.SetBrush(brush)?;
            theme.apply_backdrop_strength(&fill, index)?;
            layers.InsertAtTop(&fill)?;
        }
        ends.draw(c, &layers, Vector2::new(width, height))?;

        // `lift` raises an item above the middle of the bar.
        let place = |layers: &windows::UI::Composition::VisualCollection,
                     item: &LabelBrush,
                     left: f32,
                     lift: f32,
                     side: super::wallpaper::Side|
         -> Result<SpriteVisual> {
            let visual = c.CreateSpriteVisual()?;
            visual.SetSize(Vector2 {
                X: item.width,
                Y: item.height,
            })?;
            visual.SetOffset(Vector3 {
                X: left.round(),
                Y: ((height - item.height) / 2.0 - lift).round(),
                Z: 0.0,
            })?;
            visual.SetBrush(&item.brush)?;
            if protect {
                side.shadow(c, &visual, item, scale)?;
            }
            layers.InsertAtTop(&visual)?;
            Ok(visual)
        };

        self.zones.clear();
        self.heading_hits.clear();
        let mut left_end = px(if look.widgets.circle {
            ICON_MARGIN
        } else {
            SIDE_MARGIN
        });
        let slop = px(HIT_SLOP);
        // The right edge of the icon, while it shows.
        let mut icon_end = None;
        self.icon_center = None;
        if look.widgets.circle {
            let shown = if look.widgets.icon == MenuBarIcon::Custom && self.picture.is_none() {
                MenuBarIcon::Ring
            } else {
                look.widgets.icon
            };
            let side = px(icon_side(shown));
            if look.held == Some(Action::SystemMenu) {
                let inset = px(ICON_PRESSED_INSET);
                add_rounded_box(
                    c,
                    &layers,
                    left_end - inset,
                    px(3.0),
                    side + inset * 2.0,
                    height - px(6.0),
                    (height - px(6.0)) / 2.0,
                    pressed_fill(ends.left.light),
                    None,
                )?;
            }
            let open = look.held == Some(Action::SystemMenu);
            let was_open = self
                .look
                .as_ref()
                .is_some_and(|old| old.held == Some(Action::SystemMenu));
            let moves =
                open != was_open && look.widgets.layout.animations && system::animations_enabled();
            let top = ((height - side) / 2.0).round();
            let icon = self.menu_icon(gfx, look, shown, side, open, moves)?;
            icon.SetOffset(Vector3::new(left_end, top, 0.0))?;
            layers.InsertAtTop(&icon)?;
            self.icon_center = Some((left_end + side / 2.0, top + side / 2.0));
            left_end += side;
            icon_end = Some(left_end);
            if look.widgets.layout.labels && !look.app_name.is_empty() {
                left_end += px(CIRCLE_GAP);
            }
        }
        if !look.app_name.is_empty() {
            let name = gfx.text_brush_fitted(
                &look.app_name,
                scale,
                13.0,
                true,
                ink,
                px(220.0).min(width * 0.22),
            )?;
            // Centring the line box leaves the letters low, under the tall
            // ascent of Segoe UI: this centres the capitals on the icon.
            if look.global.is_some() {
                let x = (left_end - px(6.))
                    .max(icon_end.map_or(0., |end| end + px(ICON_PRESSED_INSET).max(slop)));
                let edge = left_end + name.width + px(8.);
                if look.global_marked == Some(0) {
                    add_rounded_box(
                        c,
                        &layers,
                        x,
                        px(2.),
                        edge - x,
                        height - px(4.),
                        px(6.),
                        pressed_fill(ends.left.light),
                        None,
                    )?;
                }
                self.heading_hits.push((0, x, edge));
            }
            let visual = place(&layers, &name, left_end, px(NAME_LIFT), ends.left)?;
            if look.dim_app {
                visual.SetOpacity(0.45)?;
            }
            left_end += name.width;
        }

        if let Some(lines) = &look.monitor {
            let brushes = lines
                .iter()
                .map(|line| gfx.text_brush_sized(line, scale, MONITOR_FONT, false, ink))
                .collect::<Result<Vec<_>>>()?;
            if self.monitor_widths.0 != scale {
                self.monitor_widths = (scale, [0.0; 2]);
            }
            for (column, pair) in brushes.chunks(2).enumerate() {
                let widest = pair.iter().map(|brush| brush.width).fold(0.0, f32::max);
                self.monitor_widths.1[column] = self.monitor_widths.1[column].max(widest);
            }
            let widths = self.monitor_widths.1;
            let zone_left = left_end + px(ITEM_GAP);
            let mut left = zone_left;
            for column in 0..2 {
                for (row, brush) in brushes[column * 2..column * 2 + 2].iter().enumerate() {
                    let top = if row == 0 {
                        height / 2.0 - brush.height + px(MONITOR_TUCK)
                    } else {
                        height / 2.0 - px(MONITOR_TUCK)
                    };
                    let visual = c.CreateSpriteVisual()?;
                    visual.SetSize(Vector2 {
                        X: brush.width,
                        Y: brush.height,
                    })?;
                    visual.SetOffset(Vector3 {
                        X: left.round(),
                        Y: top.round(),
                        Z: 0.0,
                    })?;
                    visual.SetBrush(&brush.brush)?;
                    if protect {
                        ends.left.shadow(c, &visual, brush, scale)?;
                    }
                    layers.InsertAtTop(&visual)?;
                }
                left += widths[column];
                if column == 0 {
                    left += px(MONITOR_COLUMN_GAP);
                }
            }
            self.zones
                .push((zone_left - slop, left + slop, Action::SystemMonitor));
            left_end = left + px(ITEM_GAP);
        }

        // Right side, from the edge inward.
        let mut right = width - px(SIDE_MARGIN);
        // One chosen size for everything here, text included.
        let size = scale * f32::from(look.widgets.icon_size) / 15.0;
        let spacing = f32::from(look.widgets.icon_spacing);

        let strip = StatusStrip::prepare(
            &mut self.status_strip,
            gfx,
            StatusKey::new(look, size, ends.right.ink()),
            &look.clock,
        )?;
        let reserve = if look.widgets.island && (look.track.is_some() || look.usage_enabled) {
            px(144.)
        } else {
            0.
        };
        // Under pressure reserve room for one overflow button. Keep the
        // central island and the right-hand indicators independently usable.
        let minimum = if look.global.is_some() { px(46.) } else { 0. };
        let space = (right - left_end - px(10.) - reserve - minimum).max(0.);
        let fit = strip.fit(space, px(spacing), px(5.), (5. * size).round());
        let gap = fit.gap;
        let reach = slop.min((gap / 2.).floor());
        let highlight = c.CreateContainerVisual()?;
        layers.InsertAtTop(&highlight)?;
        if let Some(f) = &mut self.flyout {
            f.set_collapsed(&fit.collapsed);
        }
        let first_status = self.zones.len();
        for (item, action) in &strip.items {
            if fit.collapsed.contains(action) {
                continue;
            }
            let zone_right = right;
            if fit.labels
                && let Some((_, label)) = strip.labels.iter().find(|(a, _)| a == action)
            {
                right -= label.width;
                place(&layers, label, right, 0., ends.right)?;
                right -= (5. * size).round();
            }
            let left = right - item.width;
            if let Action::TrayIcon(id) = *action
                && look
                    .tray
                    .icons()
                    .iter()
                    .any(|i| i.id == id && i.plate[usize::from(ends.right.light)])
            {
                let pad = px(1.6);
                let fill = if ends.right.light {
                    rgba(37, 41, 49, 241)
                } else {
                    rgba(246, 247, 251, 242)
                };
                add_rounded_box(
                    c,
                    &layers,
                    left - pad,
                    ((height - item.height) / 2.).round() - pad,
                    item.width + 2. * pad,
                    item.height + 2. * pad,
                    px(5.),
                    fill,
                    None,
                )?;
            }
            let sprite = place(&layers, item, left, 0.0, ends.right)?;
            match action {
                Action::Clock => self.labels.clock = Some(sprite),
                Action::InputLanguage => self.labels.input = Some(sprite),
                _ => {}
            }
            push_status_zone(&mut self.zones, left - reach, zone_right + reach, *action);
            right = left - gap;
        }
        for &(left, end, action) in &self.zones[first_status..] {
            if let Action::TrayIcon(id) = action
                && let Some(target) = self.bar_tray_drag.as_ref().and_then(|d| d.target)
            {
                use crate::tray::Slot;
                let edge = match target {
                    Slot::Before(n) if n == id => Some(left),
                    Slot::After(n) if n == id => Some(end),
                    _ => None,
                };
                if let Some(edge) = edge {
                    let ink = if ends.right.light {
                        rgba(0, 83, 188, 255)
                    } else {
                        rgba(128, 206, 255, 255)
                    };
                    add_rounded_box(
                        c,
                        &highlight.Children()?,
                        edge - px(1.),
                        px(4.),
                        px(2.),
                        height - px(8.),
                        px(1.),
                        ink,
                        None,
                    )?;
                }
            }
            if self.status_pressed.or(look.held) == Some(action) {
                let inset = reach - px(6.).min(reach);
                add_rounded_box(
                    c,
                    &highlight.Children()?,
                    left + inset,
                    px(2.),
                    end - left - inset * 2.,
                    height - px(4.),
                    px(7.),
                    pressed_fill(ends.right.light),
                    None,
                )?;
            }
        }

        // From the screen's edge, as macOS's Apple menu, so a flick of the
        // pointer into the corner finds it.
        if let Some(end) = icon_end.filter(|_| look.widgets.circle_menu) {
            self.zones.push((
                0.0,
                end + px(ICON_PRESSED_INSET).max(slop),
                Action::SystemMenu,
            ));
        }

        if let Some(model) = look.global.as_ref() {
            if self.heading_labels.as_ref().is_none_or(|cached| {
                cached.scale != scale
                    || cached.ink != ink
                    || !cached
                        .names
                        .iter()
                        .map(String::as_str)
                        .eq(model.headings().skip(1))
            }) {
                self.heading_labels = Some(Headings::new(gfx, model, scale, ink)?);
            }
            if let Some(cached) = &self.heading_labels {
                let limit = (right - px(8.)).min(if look.widgets.island {
                    width * 0.5 - px(108.)
                } else {
                    width
                });
                let mut x = (left_end + px(8.)).max(self.heading_hits.last().map_or(0., |h| h.2));
                let padding = px(8.);
                let more_width = cached.more.width + padding * 2.;
                for (idx, label) in cached.brushes.iter().enumerate() {
                    let step = label.width + padding * 2.;
                    let rest = if idx + 1 < cached.brushes.len() {
                        more_width
                    } else {
                        0.
                    };
                    let folded = x + step + rest > limit;
                    let (index, label, span) = if folded {
                        (crate::app::global_menu::OVERFLOW, &cached.more, more_width)
                    } else {
                        (idx + 1, label, step)
                    };
                    if x + span > limit {
                        break;
                    }
                    if look.global_marked == Some(index) {
                        add_rounded_box(
                            c,
                            &layers,
                            x,
                            px(2.),
                            span,
                            height - px(4.),
                            px(6.),
                            pressed_fill(ends.left.light),
                            None,
                        )?;
                    }
                    let item = place(&layers, label, x + padding, px(NAME_LIFT), ends.left)?;
                    if look.dim_app {
                        item.SetOpacity(0.55)?;
                    }
                    self.heading_hits.push((index, x, x + span));
                    x += span;
                    left_end = x;
                    if folded {
                        break;
                    }
                }
            }
        } else {
            self.heading_labels = None;
        }
        // Under the island: a grown notch covers the phrase, never the reverse.
        let quote_layer = c.CreateContainerVisual()?;
        layers.InsertAtTop(&quote_layer)?;

        self.island_hits.clear();
        self.volume_controls = None;
        self.app_volume_controls.clear();
        self.app_tip_zones.clear();
        self.progress_controls = None;
        self.usage_viewport = None;
        self.library_viewport = None;
        self.library_list_hit = None;
        self.library_search_hit = None;
        self.panel_visual = None;
        self.triggers_span = Span::default();
        self.usage_span = Span::default();
        // Where an open grown notch stands, to move on from there.
        self.previous_reveal = self.merged_clip.take().map(|clip| clip.open);
        self.panel_span = Span::default();
        self.draw_island(gfx, look, &layers, width, height, left_end, right)?;
        // Without an island to grow from, the notice hangs from the middle.
        if look.panel == Some(Island::Notice) && self.panel_span.width() <= 0.0 {
            let middle = Span {
                left: width / 2.0 - px(60.0),
                right: width / 2.0 + px(60.0),
            };
            self.closed_island = middle;
            self.draw_notice(gfx, look, &layers, width, height, middle)?;
            self.triggers_span = self.panel_span;
        }
        // The shelf's capsule beside the island, and its popup.
        self.draw_shelf(gfx, look, &layers, width, height, left_end, right)?;
        self.draw_hive(
            gfx,
            look,
            &layers,
            width,
            height,
            Span {
                left: left_end + px(8.),
                right,
            },
        )?;
        // The free stretches either side of the island, or the whole middle
        // without one: the widest, kept clear of the items, is the mascot's.
        let clear = px(16.0);
        let mut taken = [self.triggers_span, self.usage_span, self.shelf_span, self.hive.span];
        taken.sort_by(|a, b| a.left.total_cmp(&b.left));
        let mut gaps = Vec::with_capacity(4);
        let mut from = left_end;
        for span in taken.into_iter().filter(|span| span.width() > 0.0) {
            gaps.push((from, span.left));
            from = span.right;
        }
        gaps.push((from, right));
        // The phrase goes beside the status icons, or in the next stretch
        // where it fits whole; only when none is long enough is it cut short.
        if let Some(quote) = &look.quote {
            let text = |widest: f32| {
                gfx.text_brush_fitted(
                    quote,
                    scale * f32::from(look.widgets.clock_size) / 13.0,
                    13.0,
                    false,
                    ink,
                    widest,
                )
            };
            // `right` already keeps the icons' gap; the other ends need one.
            let edge = |to: f32| if to == right { to } else { to - clear };
            let room = |&(from, to): &(f32, f32)| edge(to) - from - clear;
            let whole = text(px(QUOTE_WIDTH))?;
            let place_at = gaps
                .iter()
                .rposition(|gap| room(gap) >= whole.width)
                .or_else(|| {
                    (0..gaps.len())
                        .max_by(|&a, &b| room(&gaps[a]).total_cmp(&room(&gaps[b])))
                        .filter(|&widest| room(&gaps[widest]) >= px(QUOTE_LEAST))
                });
            if let Some(index) = place_at {
                let space = room(&gaps[index]);
                let label = if whole.width > space {
                    text(space)?
                } else {
                    whole
                };
                let end = edge(gaps[index].1);
                let left = end - label.width;
                place(&quote_layer.Children()?, &label, left, 0.0, ends.right)?;
                self.zones.push((left - reach, end + reach, Action::Quote));
                gaps[index].1 = left;
            }
        }
        self.walk_span = gaps
            .into_iter()
            .map(|(from, to)| Span {
                left: from + clear,
                right: to - clear,
            })
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .filter(|span| span.width() >= px(120.0))
            .unwrap_or_default();
        // The icon the open panel hangs from, if it is one of the icons'.
        let icon_zone = match look.panel {
            Some(Island::Volume) => self.zones.iter().find(|z| z.2 == Action::Sound).map(|z| (z.0,z.1)).filter(|_| look.status.volume.is_some()),
            _ => None,
        };
        self.icon_row_span = Span::default();
        if let Some((left, right)) = icon_zone {
            let center = (left + right) / 2.0;
            let layout = volume_mixer::vertical_volume_layout(
                center,
                width,
                look.scale,
                look.app_sessions.len(),
                look.volume_mixer_expanded,
            );
            let panel_top = height + px(PANEL_GAP);
            let panel_h = px(look.panel_height());
            let theme = look.popup_theme();
            let panel_group = c.CreateContainerVisual()?;
            let panel_layers = panel_group.Children()?;

            // Master capsule stays 100% original (44x180).
            let master_geometry = IslandGeometry::new(layout.master, panel_top, look);
            let master_content = popup_surface(
                gfx,
                theme,
                &panel_layers,
                master_geometry,
                panel_h,
                layout.master.width() / 2.0,
            )?;
            self.draw_volume_capsule(gfx, &master_content, master_geometry)?;
            let mut bounding_span = layout.master;

            let prev_panel = self.look.as_ref().and_then(|prev| prev.panel);
            let prev_volume = self
                .look
                .as_ref()
                .filter(|prev| prev.panel == Some(Island::Volume));
            let prev_had_apps = prev_volume.map(|prev| !prev.app_sessions.is_empty());
            let prev_expanded = prev_volume.map(|prev| prev.volume_mixer_expanded);

            // Detached side tab or expanded per-app mixer surface.
            if !look.app_sessions.is_empty() {
                let mixer_group = c.CreateContainerVisual()?;
                let mixer_layers = mixer_group.Children()?;
                if let Some(mixer_span) = layout.mixer {
                    let mixer_geometry = IslandGeometry::new(mixer_span, panel_top, look);
                    let mixer_radius = px(22.0);
                    let mixer_content = popup_surface(
                        gfx,
                        theme,
                        &mixer_layers,
                        mixer_geometry,
                        panel_h,
                        mixer_radius,
                    )?;
                    let animate_apps = prev_expanded == Some(false) && look.volume_mixer_expanded;
                    self.draw_detached_app_mixer(
                        gfx,
                        &mixer_content,
                        mixer_geometry,
                        look,
                        layout.side,
                        animate_apps,
                    )?;
                    bounding_span.left = bounding_span.left.min(mixer_span.left);
                    bounding_span.right = bounding_span.right.max(mixer_span.right);
                    if system::animations_enabled()
                        && prev_panel == look.panel
                        && prev_expanded == Some(false)
                    {
                        let _ = animate_detached_mixer_expand(
                            gfx,
                            &mixer_group,
                            layout,
                            panel_top,
                            panel_h,
                            mixer_radius,
                            look.scale,
                        );
                    }
                } else {
                    let tab_top = panel_top + layout.tab_top_offset;
                    let tab_geometry = IslandGeometry::new(layout.tab, tab_top, look);
                    let tab_content = popup_surface(
                        gfx,
                        theme,
                        &mixer_layers,
                        tab_geometry,
                        layout.tab_height,
                        layout.tab.width() / 2.0,
                    )?;
                    self.draw_detached_mixer_tab(gfx, &tab_content, tab_geometry, layout.side)?;
                    bounding_span.left = bounding_span.left.min(layout.tab.left);
                    bounding_span.right = bounding_span.right.max(layout.tab.right);
                    if system::animations_enabled() && prev_panel == look.panel {
                        if prev_had_apps == Some(false) {
                            let _ = animate_detached_tab_appear(
                                gfx,
                                &mixer_group,
                                layout.side,
                                px(6.0),
                            );
                        } else if prev_expanded == Some(true) {
                            let _ = animate_detached_tab_settle(gfx, &mixer_group);
                        }
                    }
                }
                panel_layers.InsertAtTop(&mixer_group)?;
            }

            layers.InsertAtTop(&panel_group)?;
            if system::animations_enabled() && prev_panel != look.panel {
                let anchor_x = center.clamp(
                    bounding_span.left + px(16.0),
                    bounding_span.right - px(16.0),
                );
                let _ = animate_volume_enter(
                    gfx,
                    &panel_group,
                    anchor_x,
                    height,
                    px(6.0),
                    layout.mixer.is_none(),
                );
            }
            self.panel_visual = Some(panel_group);
            self.panel_span = bounding_span;
            self.icon_row_span = Span {
                left: bounding_span.left.min(left),
                right: bounding_span.right.max(right),
            };
        }
        // While the slider is open, a click on the speaker reaches the bar
        // (to close it) instead of dismissing it first from the hook.
        let (speaker_left, speaker_right) = if look.panel == Some(Island::Status)
            && let Some(bottom) =
                self.draw_status_panel(gfx, look, &layers, height + px(PANEL_GAP))?
        {
            panel_bottom = bottom;
            visual_height =
                (panel_bottom + px(PANEL_SHADOW_MARGIN)).min((screen.bottom - screen.top) as f32);
            root.SetSize(Vector2::new(width, visual_height))?;
            // A switch to any bar item is handled as one gesture. An outside
            // dismissal must not race the following button-up.
            (0., width)
        } else {
            if look.panel == Some(Island::Status) {
                self.detach_status();
            }
            icon_zone.unwrap_or_default()
        };

        if let Some(drag) = self.volume_drag {
            let new_span = self.island_hits.iter().find_map(|hit| match hit.action {
                IslandAction::Volume(span) => Some(span),
                _ => None,
            });
            if new_span != Some(drag) {
                self.release_volume(None)?;
            }
        }
        if let Some((drag_idx, drag_track)) = self.app_volume_drag {
            let new_track = self.island_hits.iter().find_map(|hit| match hit.action {
                IslandAction::AppVolume(idx, track) if idx == drag_idx => Some(track),
                _ => None,
            });
            if new_track != Some(drag_track) {
                self.release_app_volume(None);
            }
        }
        if let Some(gesture) = &self.seek_gesture
            && !self
                .island_hits
                .iter()
                .any(|hit| matches!(hit.action, IslandAction::Seek(span) if span == gesture.span))
        {
            self.cancel_progress();
        }
        self.surface.SetSize(Vector2 {
            X: width,
            Y: visual_height,
        })?;
        let contents = self.surface.Children()?;
        contents.RemoveAll()?;
        contents.InsertAtTop(&root)?;
        self.metrics.full += 1;
        self.visual_height = if self.panel_span.width() > 0.0 {
            visual_height
        } else {
            height
        } as i32;
        self.bounds = RECT {
            bottom: screen.top + height as i32,
            ..screen
        };
        self.scale = scale;
        let clickable_height = if self.panel_span.width() > 0.0 {
            panel_bottom
        } else {
            height
        };
        let span = |left: f32, right: f32| (screen.left + left as i32, screen.left + right as i32);
        set_hit_zones(
            self.hwnd.0 as isize,
            Some(HitZones {
                bar_top: screen.top,
                bar_bottom: screen.top + height as i32,
                triggers: span(self.triggers_span.left, self.triggers_span.right),
                usage: span(self.usage_span.left, self.usage_span.right),
                hive: span(self.hive.span.left, self.hive.span.right),
                panel: span(self.panel_span.left, self.panel_span.right),
                panel_bottom: screen.top + clickable_height as i32,
                speaker: span(speaker_left, speaker_right),
                shelf: span(self.shelf_span.left, self.shelf_span.right),
            }),
        );
        self.place()?;
        self.retain_labels(gfx, protect);
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The island is laid out between the measured bar items"
    )]
    pub(super) fn draw_island(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        bar_height: f32,
        left_end: f32,
        right_start: f32,
    ) -> Result<()> {
        let px = |logical: f32| (logical * look.scale).round();
        let (cover, _) = if let Some(track) = &look.track {
            let trigger_side = px(18.0).max(1.0) as u32;
            let popup_side = px(34.0).max(1.0) as u32;
            let palette = crate::gfx::media::cover_palette_index(track_title(track), &track.artist);
            let make_key = |side: u32| match &track.artwork {
                Some(image) => super::CoverKey::Artwork(Arc::clone(image)),
                None => super::CoverKey::Gradient { palette, side },
            };
            let trigger_key = make_key(trigger_side);
            if !self
                .cover
                .as_ref()
                .is_some_and(|(cached, _)| cached.matches(&trigger_key))
            {
                let brush = match &track.artwork {
                    Some(image) => {
                        let surface = gfx.image_surface(image)?;
                        gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?
                    }
                    None => gfx.gradient_cover_brush(
                        track_title(track),
                        &track.artist,
                        trigger_side,
                        trigger_side as f32 / 2.0,
                    )?,
                };
                self.cover = Some((trigger_key, brush));
            }
            let popup_key = make_key(popup_side);
            if !self
                .popup_cover
                .as_ref()
                .is_some_and(|(cached, _)| cached.matches(&popup_key))
            {
                let brush = match &track.artwork {
                    Some(image) => {
                        let surface = gfx.image_surface(image)?;
                        gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?
                    }
                    None => gfx.gradient_cover_brush(
                        track_title(track),
                        &track.artist,
                        popup_side,
                        px(8.0),
                    )?,
                };
                self.popup_cover = Some((popup_key, brush));
            }
            (
                self.cover.as_ref().map(|(_, brush)| brush.clone()),
                self.popup_cover.as_ref().map(|(_, brush)| brush.clone()),
            )
        } else {
            self.cover = None;
            self.popup_cover = None;
            (None, None)
        };
        let separate = look.widgets.usage_separate && look.active_providers.any();
        let room = Span {
            left: left_end + px(8.0),
            right: right_start,
        };
        if look.widgets.island {
            self.draw_triggers(gfx, look, layers, width, bar_height, room, separate, cover)?;
        }
        if separate {
            self.draw_separate_usage(gfx, look, layers, width, bar_height, room)?;
        }
        Ok(())
    }

    /// The island itself: music, and AI usage unless it is `separate`.
    #[expect(
        clippy::too_many_arguments,
        reason = "The island is laid out between the measured bar items"
    )]
    fn draw_triggers(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        bar_height: f32,
        room: Span,
        separate: bool,
        cover: Option<CompositionSurfaceBrush>,
    ) -> Result<()> {
        let px = |logical: f32| (logical * look.scale).round();
        let style = look.widgets.island_style;
        let popup_cover = self.popup_cover.as_ref().map(|(_, brush)| brush.clone());
        let count = if separate {
            0
        } else {
            look.active_providers.count()
        };
        let prepared_music = if style == IslandStyle::Bubble
            && let Some(track) = &look.track
        {
            Some(prepare_bubble_music(gfx, look, track)?)
        } else {
            None
        };
        let has_usage = count > 0;
        let notch_music_width = if style == IslandStyle::Notch
            && let Some(track) = &look.track
        {
            Some(prepare_notch_music_width(gfx, look, track, has_usage)?)
        } else {
            None
        };
        let position = look.widgets.island_position;
        let triggers = match style {
            IslandStyle::Notch => trigger_layout_sized(
                Span {
                    left: room.left,
                    right: room.right - px(8.0),
                },
                // The layout keeps it within the free room, so an end of the
                // bar means as far that way as it fits.
                match position {
                    IslandPosition::Left => 0.0,
                    IslandPosition::Right => width,
                    IslandPosition::Center | IslandPosition::Auto => width / 2.0,
                },
                look.scale,
                notch_music_width,
                count,
            ),
            IslandStyle::Bubble => bubble_trigger_layout(
                room,
                look.scale,
                prepared_music.as_ref().map(|music| music.width),
                count,
            ),
        };
        // Spacing set by hand sizes the usage by what it shows.
        let groups = match look.widgets.usage_spacing {
            Some((_, inner)) if count > 0 => Some(usage_groups(
                gfx,
                look,
                &island_providers(look),
                style == IslandStyle::Notch,
                px(f32::from(inner)),
            )?),
            _ => None,
        };
        let between = px(look
            .widgets
            .usage_spacing
            .map_or(0.0, |(between, _)| between.into()));
        let triggers = match &groups {
            Some(groups) => {
                let pad = if style == IslandStyle::Notch {
                    18.0
                } else {
                    10.0
                };
                let wide = groups_width(groups, between) + 2.0 * px(pad);
                let (end, middle) = match (style, position) {
                    (IslandStyle::Notch, IslandPosition::Left) => (room.right - px(8.0), 0.0),
                    (IslandStyle::Notch, IslandPosition::Right) => (room.right - px(8.0), width),
                    (IslandStyle::Notch, _) => (room.right - px(8.0), width / 2.0),
                    // As far right as it fits, by the status icons.
                    (IslandStyle::Bubble, _) => (room.right, f32::MAX),
                };
                move_triggers(
                    resize_usage(triggers, wide, (end - room.left).max(0.0)),
                    room.left,
                    end,
                    middle,
                )
            }
            None => triggers,
        };
        // The bubble is laid out against the status icons; move it from there.
        let triggers = match (style, position) {
            (IslandStyle::Bubble, IslandPosition::Left) => {
                move_triggers(triggers, room.left, room.right, 0.0)
            }
            (IslandStyle::Bubble, IslandPosition::Center) => {
                move_triggers(triggers, room.left, room.right, width / 2.0)
            }
            _ => triggers,
        };
        let [(_, music), (_, usage)] = triggers;
        let (Some(first), Some(last)) = (music.or(usage), usage.or(music)) else {
            return Ok(());
        };
        self.triggers_span = Span {
            left: first.left,
            right: last.right,
        };
        let geometry = IslandGeometry::new(self.triggers_span, 0.0, look);
        let (compact, compact_height, divider_inset) = match style {
            IslandStyle::Notch => (
                island_surface(gfx, look, layers, geometry, bar_height)?,
                bar_height,
                px(7.0),
            ),
            IslandStyle::Bubble => {
                let (surface, pill_height) =
                    bubble_surface(gfx, look, layers, geometry, bar_height)?;
                (surface, pill_height, px(5.0))
            }
        };
        // An open popup the notch grows into: the row of figures goes in a
        // layer of its own, above the grown shape.
        let merged = look.widgets.island_merged
            && style == IslandStyle::Notch
            && match look.panel {
                Some(Island::Music) => music.is_some() && look.track.is_some(),
                Some(Island::Usage) => usage.is_some(),
                _ => false,
            };
        let noticing = look.panel == Some(Island::Notice);
        let merged = merged || noticing;
        let row = if merged {
            let row = gfx.compositor.CreateContainerVisual()?;
            row.SetOffset(Vector3::new(self.triggers_span.left, 0.0, 0.0))?;
            Some(row)
        } else {
            None
        };
        let compact = match &row {
            Some(row) => row.Children()?,
            None => compact,
        };
        let row_left = self.triggers_span.left;
        self.closed_island = self.triggers_span;
        let divider = music
            .zip(usage)
            .map(|(music, usage)| ((music.right + usage.left) / 2.0).round());
        let c = &gfx.compositor;
        if let Some(x) = divider {
            add_visual(
                c,
                &compact,
                &c.CreateColorBrushWithColor(geometry.border())?.cast()?,
                x - row_left,
                divider_inset,
                px(1.0).max(1.0),
                (compact_height - 2.0 * divider_inset).max(1.0),
            )?;
        }
        let providers = island_providers(look);
        let row_span = self.triggers_span;
        let closed = Reveal {
            left: row_span.left,
            width: row_span.width(),
            height: bar_height,
        };
        for (kind, span) in triggers {
            let Some(span) = span else {
                continue;
            };
            let geometry = IslandGeometry::new(span, 0.0, look);
            let segment = c.CreateContainerVisual()?;
            segment.SetSize(Vector2::new(geometry.width, compact_height))?;
            segment.SetOffset(Vector3::new(span.left - row_left, 0.0, 0.0))?;
            let content = segment.Children()?;
            compact.InsertAtTop(&segment)?;
            match kind {
                Island::Music => {
                    if let Some(track) = &look.track {
                        match style {
                            IslandStyle::Notch => {
                                self.music_bars = draw_compact_player(
                                    gfx,
                                    &content,
                                    geometry,
                                    compact_height,
                                    track,
                                    cover.as_ref(),
                                    look,
                                )?;
                            }
                            IslandStyle::Bubble => {
                                if let Some(prepared) = &prepared_music {
                                    self.music_bars = draw_bubble_player(
                                        gfx,
                                        &content,
                                        geometry,
                                        compact_height,
                                        track,
                                        prepared,
                                        cover.as_ref(),
                                    )?;
                                }
                            }
                        }
                    }
                }
                Island::Status | Island::Volume | Island::Notice | Island::Shelf | Island::Hive => {}
                Island::Usage => {
                    let anchors = match style {
                        _ if groups.is_some() => draw_groups(
                            gfx,
                            &content,
                            geometry.width,
                            compact_height,
                            groups.as_deref().unwrap_or_default(),
                            between,
                        )?,
                        _ if look.widgets.usage_gauge == UsageGauge::Ring => draw_ring_usage(
                            gfx,
                            &content,
                            geometry,
                            compact_height,
                            &providers,
                            look.widgets.usage_percent,
                        )?,
                        IslandStyle::Notch => {
                            draw_compact_usage(gfx, &content, geometry, compact_height, &providers)?
                        }
                        IslandStyle::Bubble => {
                            draw_bubble_usage(gfx, &content, geometry, compact_height, &providers)?
                        }
                    };
                    self.usage_anchors = anchors
                        .into_iter()
                        .map(|(provider, x)| (provider, look.screen.left + (span.left + x) as i32))
                        .collect();
                }
            }
            let (left, right) = match kind {
                Island::Music => (span.left, divider.unwrap_or(span.right)),
                Island::Usage => (divider.unwrap_or(span.left), span.right),
                Island::Status | Island::Volume | Island::Notice | Island::Shelf | Island::Hive => {
                    (span.left, span.right)
                }
            };
            self.island_hits.push(IslandHit {
                bounds: (left, 0.0, right, bar_height),
                action: IslandAction::Toggle(kind),
            });
            if look.panel != Some(kind) {
                continue;
            }
            let card = kind == Island::Music && look.widgets.player_style == PlayerStyle::Card;
            let desired = px(match kind {
                Island::Music if card => PLAYER_CARD_WIDTH,
                Island::Music => 360.0,
                Island::Usage | Island::Status | Island::Volume | Island::Notice | Island::Shelf | Island::Hive => {
                    ISLAND_EXPANDED_WIDTH
                }
            });
            if merged {
                let height = px(look.panel_height());
                self.panel_span = merged_span(row_span, desired, width, look.scale);
                let panel_group = c.CreateContainerVisual()?;
                let popup_light = look.island_popup_light();
                let (content, group, clip) = merged_surface(
                    gfx,
                    look,
                    look.island_popup_theme(),
                    &panel_group.Children()?,
                    self.panel_span,
                    bar_height,
                    height,
                    // Only the player takes the cover's colour; the AI usage keeps
                    // the chosen theme.
                    (look.widgets.island_cover_tint && kind == Island::Music)
                        .then(|| track_cover_tint(look.track.as_ref(), popup_light)),
                )?;
                let inner = content_span(self.panel_span, look.scale);
                let geometry = IslandGeometry::for_island_popup(inner, bar_height, look);
                match kind {
                    Island::Music => {
                        if let Some(track) = &look.track {
                            let cover = self.popup_cover.as_ref().map(|(_, brush)| brush.clone());
                            if card {
                                self.draw_player_card(
                                    gfx,
                                    &content,
                                    geometry,
                                    height,
                                    look,
                                    track,
                                    cover.as_ref(),
                                )?;
                            } else {
                                self.draw_player(
                                    gfx,
                                    &content,
                                    geometry,
                                    height,
                                    look,
                                    track,
                                    cover.as_ref(),
                                )?;
                            }
                        }
                    }
                    Island::Usage => {
                        self.draw_usage_panel(gfx, &content, geometry, height, look, &providers)?
                    }
                    Island::Status | Island::Volume | Island::Notice | Island::Shelf | Island::Hive => {}
                }
                layers.InsertAtTop(&panel_group)?;
                self.animate_merged(gfx, look, &group, &clip, closed)?;
                self.merged_clip = Some(clip);
                self.panel_visual = Some(panel_group);
                continue;
            }
            self.panel_span = match style {
                IslandStyle::Notch => panel_span(span, width, desired),
                // Away from the status icons its panel opens under it.
                IslandStyle::Bubble
                    if matches!(
                        look.widgets.island_position,
                        IslandPosition::Left | IslandPosition::Center
                    ) =>
                {
                    panel_span(self.triggers_span, width, desired)
                }
                IslandStyle::Bubble => bubble_panel_span(self.triggers_span, width, desired),
            };
            let volume_span = if kind == Island::Music && !card && look.status.volume.is_some() {
                let (music, volume) = volume_popover_layout(self.panel_span, width, look.scale);
                self.panel_span = music;
                Some(volume)
            } else {
                None
            };
            let geometry =
                IslandGeometry::for_island_popup(self.panel_span, bar_height + px(PANEL_GAP), look);
            let height = px(look.panel_height());
            let theme = look.island_popup_theme();
            let panel_group = c.CreateContainerVisual()?;
            let panel_layers = panel_group.Children()?;
            let content = popup_surface(
                gfx,
                theme,
                &panel_layers,
                geometry,
                height,
                px(if card { 22.0 } else { PANEL_RADIUS }),
            )?;
            if look.widgets.island_cover_tint && kind == Island::Music {
                tint_panel(
                    gfx,
                    look,
                    geometry.light,
                    &content,
                    Vector2::new(geometry.width, height),
                    px(if card { 22.0 } else { PANEL_RADIUS }),
                    track_cover_tint(look.track.as_ref(), geometry.light),
                )?;
            }
            match kind {
                Island::Music => {
                    if let Some(track) = &look.track {
                        if card {
                            self.draw_player_card(
                                gfx,
                                &content,
                                geometry,
                                height,
                                look,
                                track,
                                popup_cover.as_ref(),
                            )?;
                        } else {
                            self.draw_player(
                                gfx,
                                &content,
                                geometry,
                                height,
                                look,
                                track,
                                popup_cover.as_ref(),
                            )?;
                        }
                    }
                    if let Some(span) = volume_span {
                        let volume_geometry =
                            IslandGeometry::for_island_popup(span, geometry.top, look);
                        let volume_height = px(180.0).min(height);
                        let volume_content = popup_surface(
                            gfx,
                            theme,
                            &panel_layers,
                            volume_geometry,
                            volume_height,
                            span.width() / 2.0,
                        )?;
                        self.draw_volume_capsule(gfx, &volume_content, volume_geometry)?;
                        // Keep the small bridge between surfaces interactive,
                        // so moving towards the volume does not dismiss it.
                        self.panel_span.left = self.panel_span.left.min(span.left);
                        self.panel_span.right = self.panel_span.right.max(span.right);
                    }
                }
                Island::Usage => {
                    self.draw_usage_panel(gfx, &content, geometry, height, look, &providers)?
                }
                Island::Status | Island::Volume | Island::Notice | Island::Shelf | Island::Hive => {}
            }
            layers.InsertAtTop(&panel_group)?;
            let prev_panel = self.look.as_ref().and_then(|prev| prev.panel);
            if prev_panel != look.panel
                && look.widgets.layout.animations
                && system::animations_enabled()
            {
                let anchor_x = (self.panel_span.left + self.panel_span.right) * 0.5;
                let _ = animate_island_enter(
                    gfx,
                    &panel_group,
                    anchor_x,
                    bar_height,
                    px(12.0),
                    prev_panel.is_some(),
                    false,
                );
            }
            self.panel_visual = Some(panel_group);
        }
        if noticing {
            self.draw_notice(gfx, look, layers, width, bar_height, row_span)?;
        }
        if let Some(row) = row {
            layers.InsertAtTop(&row)?;
            // The whole grown shape keeps the popup open and takes the clicks.
            self.triggers_span = self.panel_span;
        }
        Ok(())
    }

    /// Grows the notch downwards out of the island, or from the popup that
    /// was open. A redraw while it grows (the player's progress arrives right
    /// after opening) carries the movement on from where it was.
    pub(super) fn animate_merged(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        group: &ContainerVisual,
        clip: &MergedClip,
        closed: Reveal,
    ) -> Result<()> {
        if !look.widgets.layout.animations || !system::animations_enabled() {
            return Ok(());
        }
        let previous = self.look.as_ref().and_then(|previous| previous.panel);
        let shown = self
            .look
            .as_ref()
            .and_then(|previous| previous.notice.as_ref());
        let fresh = previous != look.panel || shown != look.notice.as_ref();
        if fresh {
            let from = self.previous_reveal.unwrap_or(closed);
            self.opening = Some((Instant::now(), from));
        }
        let Some((started, from)) = self.opening else {
            return Ok(());
        };
        let passed = started.elapsed().as_secs_f32() / OPENING.as_secs_f32();
        if passed >= 1.0 {
            self.opening = None;
            return Ok(());
        }
        // Close to the easing curve below, to resume from the same place.
        let done = 1.0 - (1.0 - passed).powi(3);
        let c = &gfx.compositor;
        let ease =
            c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 0.7), Vector2::new(0.3, 1.0))?;
        clip.animate(
            gfx,
            Some(from.towards(clip.open, done)),
            clip.open,
            TimeSpan {
                Duration: (OPENING.as_secs_f32() * (1.0 - passed) * 10_000_000.0) as i64,
            },
            &ease.cast()?,
        )?;
        if fresh && self.previous_reveal.is_none() {
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.SetDuration(TimeSpan {
                Duration: 90 * 10_000,
            })?;
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            group.StartAnimation(h!("Opacity"), &fade)?;
        }
        Ok(())
    }
}

/// GPU-composited Dynamic Island style entrance animation:
/// - Opening from closed: springy bloom (`Scale` 0.84×0.68 → 1.0 with slight
///   overshoot + downward slide from `-lift_px` + crisp 140 ms fade).
/// - Switching between panels: snappy cross-scale + opacity transition with no
///   vertical jump.
pub(super) fn animate_island_enter(
    gfx: &Gfx,
    visual: &ContainerVisual,
    anchor_x: f32,
    anchor_y: f32,
    lift_px: f32,
    switching: bool,
    // The icons' popups move only up and down; the island's also widens.
    upright: bool,
) -> Result<()> {
    let c = &gfx.compositor;
    visual.SetCenterPoint(Vector3::new(anchor_x, anchor_y, 0.0))?;

    let ease_out =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?;
    let spring =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.18, 0.95), Vector2::new(0.28, 1.04))?;

    if switching {
        let scale = c.CreateVector3KeyFrameAnimation()?;
        scale.SetDuration(TimeSpan {
            Duration: 170 * 10_000,
        })?;
        scale.InsertKeyFrame(
            0.0,
            Vector3::new(if upright { 1.0 } else { 0.95 }, 0.94, 1.0),
        )?;
        scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &ease_out)?;

        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(TimeSpan {
            Duration: 130 * 10_000,
        })?;
        fade.InsertKeyFrame(0.0, 0.35)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease_out)?;

        visual.StartAnimation(h!("Scale"), &scale)?;
        visual.StartAnimation(h!("Opacity"), &fade)?;
        return Ok(());
    }

    let motion_duration = TimeSpan {
        Duration: 240 * 10_000,
    };
    let fade_duration = TimeSpan {
        Duration: 140 * 10_000,
    };

    let scale = c.CreateVector3KeyFrameAnimation()?;
    scale.SetDuration(motion_duration)?;
    scale.InsertKeyFrame(
        0.0,
        Vector3::new(if upright { 1.0 } else { 0.84 }, 0.68, 1.0),
    )?;
    scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &spring)?;

    let slide = c.CreateScalarKeyFrameAnimation()?;
    slide.SetDuration(motion_duration)?;
    slide.InsertKeyFrame(0.0, -lift_px)?;
    slide.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease_out)?;

    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(fade_duration)?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease_out)?;

    visual.StartAnimation(h!("Scale"), &scale)?;
    visual.StartAnimation(h!("Offset.Y"), &slide)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

fn animate_volume_enter(
    gfx: &Gfx,
    visual: &ContainerVisual,
    anchor_x: f32,
    anchor_y: f32,
    lift_px: f32,
    vertical_only: bool,
) -> Result<()> {
    let c = &gfx.compositor;
    visual.SetCenterPoint(Vector3::new(anchor_x, anchor_y, 0.0))?;
    let ease =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 1.0), Vector2::new(0.36, 1.0))?;

    let motion = TimeSpan {
        Duration: 210 * 10_000,
    };
    let scale = c.CreateVector3KeyFrameAnimation()?;
    scale.SetDuration(motion)?;
    scale.InsertKeyFrame(
        0.0,
        Vector3::new(if vertical_only { 1.0 } else { 0.92 }, 0.86, 1.0),
    )?;
    scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &ease)?;

    let slide = c.CreateScalarKeyFrameAnimation()?;
    slide.SetDuration(motion)?;
    slide.InsertKeyFrame(0.0, -lift_px)?;
    slide.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;

    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(TimeSpan {
        Duration: 130 * 10_000,
    })?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;

    visual.StartAnimation(h!("Scale"), &scale)?;
    visual.StartAnimation(h!("Offset.Y"), &slide)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

fn animate_detached_mixer_expand(
    gfx: &Gfx,
    visual: &ContainerVisual,
    layout: volume_mixer::VerticalVolumeLayout,
    panel_top: f32,
    panel_h: f32,
    radius: f32,
    scale: f32,
) -> Result<()> {
    let Some(mixer_span) = layout.mixer else {
        return Ok(());
    };
    let c = &gfx.compositor;
    let ease =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 1.0), Vector2::new(0.36, 1.0))?;
    let shadow_pad = (20.0 * scale).round();
    let clip_geom = c.CreateRoundedRectangleGeometry()?;
    let clip_radius = radius + shadow_pad;
    clip_geom.SetCornerRadius(Vector2::new(clip_radius, clip_radius))?;

    let start_offset = Vector2::new(
        layout.tab.left.round() - shadow_pad,
        panel_top + layout.tab_top_offset - shadow_pad,
    );
    let end_offset = Vector2::new(mixer_span.left.round() - shadow_pad, panel_top - shadow_pad);
    let start_size = Vector2::new(
        layout.tab.width() + 2.0 * shadow_pad,
        layout.tab_height + 2.0 * shadow_pad,
    );
    let end_size = Vector2::new(
        mixer_span.width() + 2.0 * shadow_pad,
        panel_h + 2.0 * shadow_pad,
    );
    clip_geom.SetOffset(end_offset)?;
    clip_geom.SetSize(end_size)?;
    visual.SetClip(&c.CreateGeometricClipWithGeometry(&clip_geom)?)?;

    let motion = TimeSpan {
        Duration: 220 * 10_000,
    };
    let offset_anim = c.CreateVector2KeyFrameAnimation()?;
    offset_anim.SetDuration(motion)?;
    offset_anim.InsertKeyFrame(0.0, start_offset)?;
    offset_anim.InsertKeyFrameWithEasingFunction(1.0, end_offset, &ease)?;
    clip_geom.StartAnimation(h!("Offset"), &offset_anim)?;

    let size_anim = c.CreateVector2KeyFrameAnimation()?;
    size_anim.SetDuration(motion)?;
    size_anim.InsertKeyFrame(0.0, start_size)?;
    size_anim.InsertKeyFrameWithEasingFunction(1.0, end_size, &ease)?;
    clip_geom.StartAnimation(h!("Size"), &size_anim)?;
    Ok(())
}

fn animate_detached_tab_appear(
    gfx: &Gfx,
    visual: &ContainerVisual,
    side: volume_mixer::MixerSide,
    slide_px: f32,
) -> Result<()> {
    let c = &gfx.compositor;
    let ease =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 1.0), Vector2::new(0.36, 1.0))?;
    let motion = TimeSpan {
        Duration: 160 * 10_000,
    };
    let slide = c.CreateScalarKeyFrameAnimation()?;
    slide.SetDuration(motion)?;
    slide.InsertKeyFrame(
        0.0,
        if side == volume_mixer::MixerSide::Right {
            -slide_px
        } else {
            slide_px
        },
    )?;
    slide.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;

    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(motion)?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;

    visual.StartAnimation(h!("Offset.X"), &slide)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

fn animate_detached_tab_settle(gfx: &Gfx, visual: &ContainerVisual) -> Result<()> {
    let c = &gfx.compositor;
    let ease =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 1.0), Vector2::new(0.36, 1.0))?;
    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(TimeSpan {
        Duration: 140 * 10_000,
    })?;
    fade.InsertKeyFrame(0.0, 0.45)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

fn track_cover_tint(track: Option<&super::Track>, light: bool) -> [u8; 3] {
    let artwork = track.and_then(|track| track.artwork.as_deref());
    let fallback = track.map(|track| {
        let palette = crate::gfx::media::cover_palette_index(track_title(track), &track.artist);
        crate::gfx::media::cover_palette_color(palette)
    });
    tint_of(artwork, fallback, light)
}
