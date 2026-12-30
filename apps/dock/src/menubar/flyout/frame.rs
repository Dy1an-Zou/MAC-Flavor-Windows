//! The display list and hit targets are produced together, in logical pixels.
//! Both pointer and keyboard dispatch the same Commands.
use super::super::glyph;
use super::{
    Command as Cmd, Look, Slider,
    native::{Fault, RadioStatus},
};
use crate::gfx::menu_canvas::{Canvas, Font, Rect, Tone};
use anyhow::Result;
use muelle_shell::icons::IconImage;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
    pub fg: Tone,
    pub sub: Tone,
    pub quiet: Tone,
    pub line: Tone,
    pub blue: Tone,
    pub tile: Tone,
    pub rim: Tone,
    pub hover: Tone,
    pub press: Tone,
    pub rail: Tone,
    pub on: Tone,
    pub warn: Tone,
    pub base: Tone,
    pub strong: bool,
    pub liquid: bool,
}
impl Palette {
    pub fn for_menu(look: &Look, high_contrast: bool) -> Self {
        let mut p = Self::new(look.light, high_contrast || look.contrast.is_some());
        if !p.strong
            && look.material == muelle_config::Material::LiquidGlass
            && look.glass.is_translucent()
        {
            p.liquid = true;
            // A lightly toned surface separates controls from the common
            // glass. Give the panel edge, not each individual tile, the light.
            (p.tile, p.rim) = if look.light {
                (0x8bfafcff, 0x57ffffff)
            } else {
                (0x70484d56, 0x16ffffff)
            };
        }
        p
    }

    pub fn new(light: bool, strong: bool) -> Self {
        if strong {
            use windows::Win32::Graphics::Gdi::{
                COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
            };
            let read = |i| {
                let c = unsafe { GetSysColor(i) };
                0xff000000 | (c & 255) << 16 | (c & 0xff00) | (c >> 16 & 255)
            };
            let (fg, bg, highlight) = (
                read(COLOR_WINDOWTEXT),
                read(COLOR_WINDOW),
                read(COLOR_HIGHLIGHT),
            );
            return Self {
                fg,
                sub: fg,
                quiet: read(COLOR_GRAYTEXT),
                line: fg,
                blue: highlight,
                tile: bg,
                rim: fg,
                hover: bg,
                press: bg,
                rail: fg,
                on: highlight,
                warn: fg,
                base: bg,
                strong: true,
                liquid: false,
            };
        }
        if light {
            Self {
                fg: 0xff1d1d1f,
                sub: 0xff68696d,
                quiet: 0xff6a707a,
                line: 0x243c3c43,
                blue: 0xff0065d6,
                tile: 0x77ffffff,
                rim: 0xafffffff,
                hover: 0x15202b3c,
                press: 0x24202b3c,
                rail: 0x303c3c43,
                on: 0xff0088ff,
                warn: 0xffae4619,
                base: 0xfff8f9fa,
                strong: false,
                liquid: false,
            }
        } else {
            Self {
                fg: 0xfff8f9fb,
                sub: 0xffc2c6ce,
                quiet: 0xffb2b7c1,
                line: 0x29ffffff,
                blue: 0xff72b8ff,
                tile: 0x19ffffff,
                rim: 0x2bffffff,
                hover: 0x22ffffff,
                press: 0x3affffff,
                rail: 0x42ffffff,
                on: 0xff3395ff,
                warn: 0xffffb180,
                base: 0xff23262d,
                strong: false,
                liquid: false,
            }
        }
    }
}
enum Draw {
    Fill(f32, Tone),
    Rim(f32, Tone),
    Text(String, Font, Tone),
    Edit(muelle_search::textfield::TextField),
    Image(Arc<IconImage>),
    Hot(usize, f32),
    Slide(Slider, u8, bool),
    Switch(char, bool),
    Speaker(bool, Tone),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hit {
    pub rect: Rect,
    pub command: Cmd,
    pub slider: Option<(Rect, u8)>,
}
impl Hit {
    pub fn level(&self, x: f32, y: f32) -> Option<u8> {
        let (track, _) = self.slider?;
        let ratio = if matches!(self.command, Cmd::Slide(Slider::Session(_))) {
            1. - (y - track.y) / track.h.max(1.)
        } else {
            (x - track.x) / track.w.max(1.)
        };
        Some((ratio.clamp(0., 1.) * 100.).round() as u8)
    }
}
/// A scrollable part of the tray menu. Its rows and hit targets share
/// one transform and a clip, independent of the title and the other list.
pub(super) struct Pane {
    pub hits: std::ops::Range<usize>,
    items: std::ops::Range<usize>,
    pub top: f32,
    pub height: f32,
    pub extent: f32,
    pub offset: f32,
}
impl Pane {
    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }
    pub fn max(&self) -> f32 {
        (self.extent - self.height).max(0.)
    }
    pub fn scroll(&mut self, by: f32) -> bool {
        let old = self.offset;
        self.offset = (old + by).clamp(0., self.max());
        old != self.offset
    }
}

pub(super) struct Frame {
    pub w: f32,
    pub y: f32,
    pub h: f32,
    pub scroll: f32,
    pub palette: Palette,
    pub zh: bool,
    pub hits: Vec<Hit>,
    pub panes: Vec<Pane>,
    pub islands: Vec<(Rect, f32)>,
    list: Vec<(Rect, Draw)>,
}
#[derive(Default)]
pub(super) struct Interaction {
    pub hover: Option<usize>,
    pub press: Option<usize>,
    pub focus: Option<usize>,
    pub slide: Option<(Slider, u8)>,
    pub separate_thumb: Option<char>,
    pub tray_drag: Option<super::tray_page::TrayDrag>,
}
impl Frame {
    pub fn new(w: f32, zh: bool, palette: Palette) -> Self {
        Self {
            w,
            y: 8.,
            h: 0.,
            scroll: 0.,
            palette,
            zh,
            hits: Vec::new(),
            panes: Vec::new(),
            islands: Vec::new(),
            list: Vec::with_capacity(96),
        }
    }
    pub fn pane(&mut self, limit: f32, offset: f32, body: impl FnOnce(&mut Self)) {
        let (top, start, first) = (self.y, self.list.len(), self.hits.len());
        body(self);
        let extent = self.y - top;
        let height = extent.min(limit);
        self.panes.push(Pane {
            hits: first..self.hits.len(),
            items: start..self.list.len(),
            top,
            height,
            extent,
            offset: offset.clamp(0., extent - height),
        });
        self.y = top + height;
    }
    pub fn finish(&mut self, limit: f32, scroll: f32) {
        self.y += 8.;
        self.h = self.y.min(limit.max(1.));
        self.scroll = scroll.clamp(0., self.max_scroll());
    }
    pub fn max_scroll(&self) -> f32 {
        (self.y - self.h).max(0.)
    }
    pub fn reveal(&mut self, index: usize) {
        if let Some(hit) = self.hits.get(index) {
            let mut r = hit.rect;
            if let Some(p) = self.panes.iter_mut().find(|p| p.hits.contains(&index)) {
                p.offset = p
                    .offset
                    .min(r.y - p.top)
                    .max(r.y + r.h - p.bottom())
                    .clamp(0., p.max());
                r.y -= p.offset;
            }
            if r.y < self.scroll + 6. {
                self.scroll = (r.y - 6.).max(0.);
            }
            if r.y + r.h > self.scroll + self.h - 6. {
                self.scroll = (r.y + r.h + 6. - self.h).min(self.max_scroll()).max(0.);
            }
        }
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        if y < 0. || y >= self.h {
            return None;
        }
        let y = y + self.scroll;
        if let Some(p) = self.panes.iter().find(|p| y >= p.top && y < p.bottom()) {
            return p
                .hits
                .clone()
                .rev()
                .find(|i| self.hits[*i].rect.contains(x, y + p.offset));
        }
        self.hits.iter().enumerate().rev().find_map(|(i, h)| {
            (h.rect.contains(x, y) && !self.panes.iter().any(|p| p.hits.contains(&i))).then_some(i)
        })
    }
    pub fn t(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.zh { zh } else { en }
    }
    pub(super) fn island(&mut self, r: Rect, radius: f32) {
        self.islands.push((r, radius));
    }
    pub(super) fn switch(&mut self, r: Rect, g: char, on: bool) {
        self.list.push((r, Draw::Switch(g, on)));
    }
    pub(super) fn speaker_icon(&mut self, r: Rect, loud: bool, tone: Tone) {
        self.list.push((r, Draw::Speaker(loud, tone)));
    }
    pub fn fill(&mut self, r: Rect, radius: f32, col: Tone) {
        self.list.push((r, Draw::Fill(radius, col)));
    }
    pub fn rim(&mut self, r: Rect, radius: f32, col: Tone) {
        self.list.push((r, Draw::Rim(radius, col)));
    }
    pub fn edit(&mut self, r: Rect, field: &muelle_search::textfield::TextField) {
        self.list.push((r, Draw::Edit(field.clone())));
    }
    pub fn label(&mut self, r: Rect, s: impl Into<String>, font: Font, col: Tone) {
        self.list.push((r, Draw::Text(s.into(), font, col)));
    }
    pub fn icon(&mut self, r: Rect, g: char, size: u8, color: Tone) {
        self.label(r, g.to_string(), Font::symbol(size), color);
    }
    pub fn image(&mut self, r: Rect, source: Arc<IconImage>) {
        self.list.push((r, Draw::Image(source)));
    }
    pub fn hit(&mut self, rect: Rect, cmd: Cmd, radius: f32) {
        self.list.push((rect, Draw::Hot(self.hits.len(), radius)));
        self.hits.push(Hit {
            rect,
            command: cmd,
            slider: None,
        });
    }
    pub fn button(&mut self, rect: Rect, g: char, cmd: Cmd, size: u8) {
        self.hit(rect, cmd, 7.);
        self.icon(rect, g, size, self.palette.fg);
    }
    pub fn header(&mut self, title: &str, back: bool, tool: Option<(char, Cmd)>) {
        let y = self.y;
        if back {
            self.button(Rect::new(7., y, 30., 30.), '\u{e76b}', Cmd::Back, 15);
        }
        let x = if back { 40. } else { 14. };
        self.label(
            Rect::new(x, y, self.w - x - 44., 30.),
            title,
            Font::strong(13),
            self.palette.fg,
        );
        if let Some((g, cmd)) = tool {
            self.button(Rect::new(self.w - 39., y, 30., 30.), g, cmd, 15);
            self.y += 34.;
        } else {
            self.y += 28.;
        }
    }
    pub fn section(&mut self, s: &str) {
        // Toolbars and the tray's independent drop zones reserve their
        // full header space. Only compact status pickers omit this gap.
        self.y += 6.;
        self.compact_section(s);
    }
    pub(super) fn compact_section(&mut self, s: &str) {
        self.label(
            Rect::new(14., self.y, self.w - 28., 22.),
            s,
            Font::strong(12),
            self.palette.sub,
        );
        self.y += 23.;
    }
    pub fn divider(&mut self) {
        self.fill(
            Rect::new(14., self.y + 5., self.w - 28., 0.75),
            0.,
            self.palette.line,
        );
        self.y += 11.;
    }
    pub fn hint(&mut self, s: &str) {
        self.label(
            Rect::new(17., self.y, self.w - 34., 26.),
            s,
            Font::regular(12),
            self.palette.sub,
        );
        self.y += 26.;
    }
    pub fn fault(&mut self, fault: Fault) {
        let msg = match fault {
            Fault::Permission => self.t(
                "需要系统授权，请在设置中允许访问",
                "Permission required in Settings",
            ),
            Fault::Unavailable => self.t("设备或驱动不支持此操作", "Unavailable on this device"),
            Fault::Temporary => self.t(
                "暂时无法读取，请稍后刷新",
                "Temporarily unavailable. Refresh to retry.",
            ),
            Fault::Timeout => self.t("等待设备响应超时，请重试", "Device timed out. Try again."),
            Fault::Failed => self.t(
                "操作未完成，请重试或打开设置",
                "Action failed. Retry or open Settings.",
            ),
            Fault::Changed => self.t(
                "设备状态已变化，请重新选择",
                "Device changed. Select it again.",
            ),
        };
        self.label(
            Rect::new(17., self.y, self.w - 34., 28.),
            msg,
            Font::regular(12),
            self.palette.warn,
        );
        self.y += 28.;
    }
    pub fn row(&mut self, icon: char, name: &str, note: &str, cmd: Option<Cmd>, selected: bool) {
        let r = Rect::new(7., self.y, self.w - 14., 32.);
        let p = self.palette;
        let active = cmd.is_some();
        if let Some(cmd) = cmd {
            self.hit(r, cmd, 8.);
        }
        let has_icon = icon != ' ';
        let right = if !has_icon && selected {
            26.
        } else if note.is_empty() {
            0.
        } else {
            (note.chars().count() as f32 * 10. + 8.).min(self.w * 0.41)
        };
        let disc = Rect::new(14., self.y + 3., 26., 26.);
        if has_icon {
            let (background, ink) = match (selected, p.strong) {
                (true, true) => (p.on, p.base),
                (true, false) => (p.on, 0xffffffff),
                (false, true) => (p.base, p.fg),
                (false, false) => (p.hover, p.sub),
            };
            self.fill(disc, 13., background);
            if p.strong {
                self.rim(disc, 13., p.fg);
            }
            if icon == '\u{e950}' {
                let chip = Rect::new(disc.x + 4.5, disc.y + 9.5, 17., 7.);
                self.fill(chip, 1.75, ink);
                for x in [2., 4., 12., 14.] {
                    self.fill(
                        Rect::new(chip.x + x, chip.y + 3., 1., 1.4),
                        0.5,
                        if selected { background } else { p.base },
                    );
                }
            } else if icon == '\u{e7f4}' {
                self.fill(Rect::new(disc.x + 5., disc.y + 6.5, 16., 11.5), 2., ink);
                self.fill(
                    Rect::new(disc.x + 6.5, disc.y + 8., 13., 8.5),
                    0.8,
                    if selected { background } else { p.base },
                );
                self.fill(Rect::new(disc.x + 9., disc.y + 19., 8., 1.25), 0.6, ink);
            } else if icon == '\u{e767}' {
                self.speaker_icon(disc, true, ink);
            } else {
                self.icon(disc, icon, 15, ink);
            }
        }
        if selected && !has_icon {
            self.icon(
                Rect::new(self.w - 37., self.y, 24., 32.),
                '\u{e73e}',
                14,
                p.blue,
            );
        }
        let x = if has_icon { 48. } else { 14. };
        self.label(
            Rect::new(x, self.y, (self.w - x - right - 14.).max(1.), 32.),
            name,
            Font::regular(13),
            if active || selected { p.fg } else { p.sub },
        );
        if !(note.is_empty() || (selected && !has_icon)) {
            self.label(
                Rect::new(self.w - right - 14., self.y, right, 32.),
                note,
                Font::regular(12).end(),
                p.sub,
            );
        }
        self.y += 32.;
    }
    pub fn more(&mut self, g: char, name: &str, cmd: Cmd) {
        // Reserve the disclosure column before the text is measured.
        self.row(g, name, "  ", Some(cmd), false);
        self.icon(
            Rect::new(self.w - 36., self.y - 32., 22., 32.),
            '\u{e76c}',
            11,
            self.palette.sub,
        );
    }
    pub fn settings(&mut self, title: &str, url: &'static str) {
        self.divider();
        self.row(' ', title, "", Some(Cmd::Open(url)), false);
    }
    pub fn toggle(&mut self, g: char, name: &str, on: bool, cmd: Cmd) {
        let r = Rect::new(7., self.y, self.w - 14., 34.);
        self.hit(r, cmd, 8.);
        self.icon(
            Rect::new(12., self.y, 26., 34.),
            g,
            16,
            if on {
                self.palette.blue
            } else {
                self.palette.fg
            },
        );
        self.label(
            Rect::new(44., self.y, self.w - 104., 34.),
            name,
            Font::regular(13),
            self.palette.fg,
        );
        self.list.push((
            Rect::new(self.w - 51., self.y + 7., 34., 20.),
            Draw::Switch(g, on),
        ));
        self.y += 34.;
    }
    pub fn radio_text(&self, status: RadioStatus) -> &'static str {
        match status {
            RadioStatus::On => self.t("已开启", "On"),
            RadioStatus::Off => self.t("已关闭", "Off"),
            RadioStatus::Blocked => self.t("系统已禁用", "Disabled"),
            RadioStatus::Missing => self.t("无适配器", "No adapter"),
            RadioStatus::Unknown => self.t("暂不可用", "Unavailable"),
        }
    }
    pub fn slider(&mut self, key: Slider, percent: u8, muted: bool, g: char, mute: Option<Cmd>) {
        let p = self.palette;
        if key == Slider::Master {
            let tone = if muted { p.quiet } else { p.sub };
            let left = Rect::new(9., self.y - 2., 24., 26.);
            if let Some(action) = mute {
                self.hit(left, action, 8.);
            }
            if muted {
                self.icon(left, g, 14, tone);
            } else {
                self.speaker_icon(left, false, tone);
            }
            self.speaker_icon(Rect::new(self.w - 39., self.y - 2., 24., 26.), true, tone);
            self.track(
                key,
                Rect::new(34., self.y + 11., (self.w - 78.).max(6.), 6.),
                percent,
                muted,
            );
            self.y += 24.;
            return;
        }
        let r = Rect::new(12., self.y, 28., 30.);
        if let Some(action) = mute {
            self.hit(r, action, 8.);
        }
        self.icon(r, g, 16, if muted { p.sub } else { p.fg });
        let track = Rect::new(49., self.y + 15., (self.w - 116.).max(6.), 4.);
        self.track(key, track, percent, muted);
        self.label(
            Rect::new(self.w - 56., self.y, 41., 30.),
            format!("{percent}%"),
            Font::regular(12).end(),
            p.sub,
        );
        self.y += 32.;
    }
    pub fn track(&mut self, key: Slider, track: Rect, level: u8, muted: bool) {
        self.hits.push(Hit {
            rect: Rect::new(track.x - 8., track.y - 13., track.w + 16., 26.),
            command: Cmd::Slide(key.clone()),
            slider: Some((track, level)),
        });
        self.list.push((track, Draw::Slide(key, level, muted)));
    }
    /// Per-app faders use the same wheel, capture and keyboard routes as
    /// the master. The hit area extends to both sides of the visible rail.
    pub fn fader(&mut self, ids: &[String], x: f32, level: u8, muted: bool) {
        let track = Rect::new(x - 4., self.y + 58., 8., 86.);
        let key = Slider::Session(ids.to_vec());
        self.hits.push(Hit {
            rect: Rect::new(x - 21., track.y - 9., 42., track.h + 18.),
            command: Cmd::Slide(key.clone()),
            slider: Some((track, level)),
        });
        self.list.push((track, Draw::Slide(key, level, muted)));
    }
    pub(super) fn visible_switch(&self) -> Option<(char, bool, Rect)> {
        if self.palette.strong {
            return None;
        }
        let mut items = self.list.iter().filter_map(|(area, item)| {
            let Draw::Switch(g, on) = item else {
                return None;
            };
            let r = Rect {
                y: area.y - self.scroll,
                ..*area
            };
            (r.y >= 4. && r.y + r.h <= self.h - 4.).then_some((*g, *on, r))
        });
        let first = items.next()?;
        items.next().is_none().then_some(first)
    }
    fn paint_items(
        &self,
        c: &mut Canvas<'_>,
        ui: &Interaction,
        items: &[(Rect, Draw)],
        offset: f32,
    ) -> Result<()> {
        let p = self.palette;
        for (area, item) in items {
            let r = Rect {
                y: area.y - offset,
                ..*area
            };
            if r.y + r.h < -10. || r.y > self.h + 10. {
                continue;
            }
            match item {
                Draw::Fill(rad, col) => c.round(r, *rad, *col),
                Draw::Rim(rad, col) => c.shape(r, *rad, *col, if p.strong { 1. } else { 0.75 }),
                Draw::Edit(field) => c.edit(r, field, p.fg, p.blue, p.press)?,
                Draw::Text(s, f, col) => c.text(r, s, *f, *col)?,
                Draw::Image(icon) => c.image(r, icon)?,
                Draw::Hot(i, rad) => {
                    if ui.press == Some(*i) {
                        c.round(r, *rad, p.press);
                    } else if ui.hover == Some(*i) {
                        c.round(r, *rad, p.hover);
                    }
                    if ui.focus == Some(*i) || p.strong && ui.hover == Some(*i) {
                        c.shape(r.inset(1.), *rad, p.blue, 1.5);
                    }
                }
                Draw::Slide(key, v, muted) => {
                    let preview = ui.slide.as_ref().filter(|(k, _)| k == key).map(|(_, v)| *v);
                    let level = preview.unwrap_or(*v).min(100);
                    let fraction = f32::from(level) / 100.;
                    let hot = ui
                        .hover
                        .or(ui.focus)
                        .and_then(|i| self.hits.get(i))
                        .is_some_and(|h| matches!(&h.command,Cmd::Slide(k) if k==key));
                    if !p.strong && !matches!(key, Slider::Session(_)) {
                        paint_track(c, r, fraction, p, *muted, hot || preview.is_some())?;
                        continue;
                    }
                    let (x, y, rail, filled) = if matches!(key, Slider::Session(_)) {
                        let y = r.y + r.h * (1. - fraction);
                        (
                            r.x + r.w / 2.,
                            y,
                            r,
                            Rect {
                                y,
                                h: r.h * fraction,
                                ..r
                            },
                        )
                    } else {
                        let h = if preview.is_some() { 5. } else { 4. };
                        let rail = Rect::new(r.x, r.y - h / 2., r.w, h);
                        (
                            r.x + r.w * fraction,
                            r.y,
                            rail,
                            Rect {
                                w: r.w * fraction,
                                ..rail
                            },
                        )
                    };
                    let radius = rail.w.min(rail.h) / 2.;
                    c.round(rail, radius, p.rail);
                    if level > 0 {
                        c.round(filled, radius, if *muted { p.quiet } else { p.on });
                    }
                    let knob = if hot || preview.is_some() { 18. } else { 15. };
                    let a = Rect::new(x - knob / 2., y - knob / 2., knob, knob);
                    c.round(Rect { y: a.y + 1., ..a }.inset(-0.8), knob, 0x24000000);
                    c.round(a, knob, if p.strong { p.base } else { 0xffffffff });
                    c.shape(
                        a,
                        knob,
                        if hot || p.strong { p.on } else { 0x30000000 },
                        if hot { 1.5 } else { 0.65 },
                    );
                }
                Draw::Speaker(loud, tone) => paint_speaker(c, r, *loud, *tone)?,
                Draw::Switch(g, on) => {
                    c.round(r, r.h / 2., if *on { p.on } else { p.rail });
                    if ui.separate_thumb == Some(*g) {
                        continue;
                    }
                    let knob = switch_thumb(r, *on);
                    c.round(
                        Rect {
                            y: r.y + 2.8,
                            ..knob
                        },
                        knob.h / 2.,
                        0x23000000,
                    );
                    c.round(
                        knob,
                        knob.h / 2.,
                        if p.strong { p.base } else { 0xffffffff },
                    );
                    c.shape(knob, knob.h / 2., 0x28000000, 0.65);
                }
            }
        }
        Ok(())
    }
    pub fn paint(&self, c: &mut Canvas<'_>, ui: &Interaction) -> Result<()> {
        let p = self.palette;
        let bounds = Rect::new(0., 0., self.w, self.h);
        if p.strong {
            c.round(bounds, 15., p.base);
        }
        let viewport = Rect::new(0., 4., self.w, (self.h - 8.).max(1.));
        c.clip(viewport, |c| {
            let mut start = 0;
            for pane in &self.panes {
                self.paint_items(c, ui, &self.list[start..pane.items.start], self.scroll)?;
                let y = pane.top - self.scroll;
                c.clip(Rect::new(0., y, self.w, pane.height), |c| {
                    self.paint_items(
                        c,
                        ui,
                        &self.list[pane.items.clone()],
                        self.scroll + pane.offset,
                    )
                })?;
                if pane.max() > 0. {
                    let usable = (pane.height - 4.).max(1.);
                    let h = (usable * pane.height / pane.extent)
                        .clamp(14., usable.max(14.))
                        .min(usable);
                    let top = y + 2. + pane.offset / pane.max() * (usable - h);
                    c.round(Rect::new(self.w - 7., top, 3., h), 1.5, p.rail);
                }
                start = pane.items.end;
            }
            self.paint_items(c, ui, &self.list[start..], self.scroll)?;
            if let Some(drag) = &ui.tray_drag {
                self.paint_tray_drag(c, drag)?;
            }
            if self.max_scroll() > 0. {
                let usable = (self.h - 26.).max(1.);
                let h = (usable * self.h / self.y).max(18.).min(usable);
                c.round(
                    Rect::new(
                        self.w - 5.,
                        13. + self.scroll / self.max_scroll() * (usable - h),
                        2.7,
                        h,
                    ),
                    1.4,
                    p.rail,
                );
            }
            Ok(())
        })?;
        if p.strong {
            c.shape(bounds.inset(0.8), 15., p.fg, 1.5);
        }
        Ok(())
    }
}
pub(super) fn switch_thumb(r: Rect, on: bool) -> Rect {
    let width = if r.w >= 50. { 32. } else { r.h - 4. };
    Rect::new(
        r.x + if on { r.w - width - 2. } else { 2. },
        r.y + 2.,
        width,
        r.h - 4.,
    )
}

fn paint_speaker(c: &mut Canvas<'_>, r: Rect, loud: bool, tone: Tone) -> Result<()> {
    let scale = (r.w.min(r.h) / 24.).min(1.);
    let x = r.x + r.w * 0.5 - if loud { 10. } else { 4.5 } * scale;
    let y = r.y + r.h * 0.5;
    let pt = |a: f32, b: f32| (x + a * scale, y + b * scale);
    c.polygon(
        &[
            pt(0., -2.4),
            pt(3., -2.4),
            pt(7.4, -6.4),
            pt(8.6, -6.4),
            pt(8.6, 6.4),
            pt(7.4, 6.4),
            pt(3., 2.4),
            pt(0., 2.4),
        ],
        tone,
        0.,
    )?;
    if loud {
        for radius in [5.0_f32, 8.5, 12.] {
            let points: [_; 13] = std::array::from_fn(|i| {
                let theta = (i as f32 - 6.) * 0.106;
                pt(8. + radius * theta.cos(), radius * theta.sin())
            });
            c.polyline(&points, tone, 1.38 * scale)?;
        }
    }
    Ok(())
}

// The thin track and the hit target are intentionally independent. The
// endpoints are always reachable; a thumb appears on hover or keyboard focus.
fn paint_track(
    c: &mut Canvas<'_>,
    track: Rect,
    fraction: f32,
    p: Palette,
    muted: bool,
    active: bool,
) -> Result<()> {
    let height = track.h.clamp(4., 6.);
    let radius = height / 2.;
    let rail = Rect::new(track.x, track.y - radius, track.w, height);
    let x = track.x + track.w * fraction;
    c.round(rail, radius, p.rail);
    if fraction > 0. {
        let fill = if muted {
            p.quiet
        } else if p.fg & 0xff > 150 {
            0xfaffffff
        } else {
            p.on
        };
        c.clip(
            Rect {
                w: x - rail.x,
                ..rail
            },
            |c| {
                c.round(rail, radius, fill);
                Ok(())
            },
        )?;
    }
    if active {
        let knob = Rect::new(x - 7., track.y - 7., 14., 14.);
        c.round(
            Rect {
                y: knob.y + 1.,
                ..knob
            }
            .inset(-0.65),
            8.,
            0x23000000,
        );
        c.round(knob, 7., 0xffffffff);
        c.shape(knob, 7., p.blue, 0.9);
    }
    Ok(())
}

pub(super) fn speaker(percent: u8, muted: bool) -> char {
    if muted {
        glyph::MUTE
    } else {
        glyph::VOLUME[match percent {
            0 => 0,
            1..=33 => 1,
            34..=66 => 2,
            _ => 3,
        }]
    }
}
