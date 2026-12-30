//! Four tracks allow full-width sliders, two-line controls and the player to
//! keep their proportions as modules are added, removed or reordered.
use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Page, Slider,
    display_page::SUN,
    frame::{Frame, Palette},
    native::{Change, RadioStatus, Source},
};
use crate::{
    gfx::menu_canvas::{Font, Rect},
    media::Control,
};
use windows::Devices::Radios::RadioKind;

const GAP: f32 = 12.;
const UNIT: f32 = 64.;
const MARGIN: f32 = 10.;
const TILE_RADIUS: f32 = 32.;
const WIDE_RADIUS: f32 = 25.;
const DISC: f32 = 36.;
const MOON: char = '\u{e708}';

impl Flyout {
    pub(super) fn panel_radius(&self) -> f32 {
        if self.page == Page::Center && self.frame.palette.liquid {
            // Fallback clipping for hosts with a single panel background.
            27.
        } else {
            15.
        }
    }
}

#[derive(Default)]
struct Grid {
    rows: Vec<u8>,
    cursor: usize,
}
impl Grid {
    fn place(&mut self, width: f32, base: f32, cols: usize, height: usize) -> Rect {
        let step = (width - 2. * MARGIN + GAP) / 4.;
        loop {
            let y = self.cursor / 4;
            let x = self.cursor % 4;
            self.cursor += 1;
            if x + cols > 4 {
                continue;
            }
            let bits = (((1u16 << cols) - 1) << x) as u8;
            self.rows.resize(self.rows.len().max(y + height), 0);
            if self.rows[y..y + height].iter().any(|row| *row & bits != 0) {
                continue;
            }
            for row in &mut self.rows[y..y + height] {
                *row |= bits;
            }
            return Rect::new(
                MARGIN + step * x as f32,
                base + (UNIT + GAP) * y as f32,
                step * cols as f32 - GAP,
                (UNIT + GAP) * height as f32 - GAP,
            );
        }
    }
}

impl Flyout {
    pub(super) fn center(&self, f: &mut Frame, look: &Look) {
        // These controls float separately. They need light ink even when the
        // rest of the menu bar uses light surfaces and dark lettering.
        if !f.palette.strong {
            let liquid = f.palette.liquid;
            f.palette = Palette {
                liquid,
                tile: if look.glass.is_translucent() {
                    0x8c1c1c1e
                } else {
                    0xff1b1b1d
                },
                rim: if liquid { 0x36ffffff } else { 0x48ffffff },
                fg: 0xfff0f0f2,
                sub: 0xffb2b2b5,
                quiet: 0xff969698,
                rail: 0x26ffffff,
                ..Palette::new(false, false)
            };
        }
        f.y += 2.;
        let mut grid = Grid::default();
        let data = &self.bus.data;
        let p = f.palette;
        let privacy = look.status.privacy;
        if privacy.microphone || privacy.camera {
            let text = match (privacy.camera, privacy.microphone) {
                (true, true) => f.t("相机和麦克风使用中", "Camera and microphone in use"),
                (true, false) => f.t("相机使用中", "Camera in use"),
                _ => f.t("麦克风使用中", "Microphone in use"),
            };
            let advance = if f.zh { 12. } else { 6.5 };
            let width = (text.chars().count() as f32 * advance + 32.).min(f.w - 2. * MARGIN);
            let r = Rect::new((f.w - width) * 0.5, f.y, width, 24.);
            f.module_shell(r, 12.);
            f.hit(r, Cmd::Push(Page::Privacy), 12.);
            let color = if p.strong {
                p.fg
            } else if privacy.camera {
                0xff30be68
            } else {
                0xffff941f
            };
            f.fill(Rect::new(r.x + 10., r.y + 8., 8., 8.), 4., color);
            f.label(
                Rect::new(r.x + 22., r.y, r.w - 32., r.h),
                text,
                Font::strong(11).center(),
                p.fg,
            );
            f.y += 30.;
        }
        for key in look.widgets.layout.modules() {
            let (cols, rows) = match key {
                "wifi" | "bluetooth" | "nearby" | "focus" | "accessories" => (2, 1),
                "media" => (2, 2),
                "display" | "sound" => (4, 1),
                _ => (1, 1),
            };
            let r = grid.place(f.w, f.y, cols, rows);
            f.module_shell(r, if cols == 4 { WIDE_RADIUS } else { TILE_RADIUS });
            match key {
                "wifi" | "bluetooth" => {
                    let wifi = key == "wifi";
                    // Prefer the active cable on desktops with no Wi-Fi
                    // radio. The same target still opens the network page.
                    if wifi
                        && matches!(look.status.network, muelle_shell::status::Network::Ethernet)
                        && data
                            .wifi
                            .as_ref()
                            .is_some_and(|w| w.radio == RadioStatus::Missing)
                    {
                        f.tile(
                            r,
                            glyph::ETHERNET,
                            f.t("以太网", "Ethernet"),
                            f.t("已连接", "Connected"),
                            Cmd::Push(Page::Network),
                            None,
                            true,
                        );
                        continue;
                    }
                    let (name, icon, page, kind, state) = if wifi {
                        (
                            "Wi-Fi",
                            '\u{e701}',
                            Page::Network,
                            RadioKind::WiFi,
                            data.wifi.as_ref().map(|v| v.radio),
                        )
                    } else {
                        (
                            f.t("蓝牙", "Bluetooth"),
                            glyph::BLUETOOTH,
                            Page::Bluetooth,
                            RadioKind::Bluetooth,
                            data.bluetooth.as_ref().map(|v| v.radio),
                        )
                    };
                    let subtitle = if wifi
                        && matches!(
                            look.status.network,
                            muelle_shell::status::Network::Wifi { .. }
                        ) {
                        data.network
                            .as_ref()
                            .and_then(|n| n.profile.as_deref())
                            .unwrap_or(f.t("已连接", "Connected"))
                    } else {
                        match state {
                            Some(RadioStatus::On) => f.t("打开", "On"),
                            Some(RadioStatus::Off) => f.t("关闭", "Off"),
                            Some(v) => f.radio_text(v),
                            None => f.t("正在读取…", "Loading…"),
                        }
                    };
                    let toggle = state
                        .and_then(RadioStatus::enabled)
                        .map(|on| Cmd::Change(Change::Radio(kind, !on)));
                    f.tile(
                        r,
                        icon,
                        name,
                        subtitle,
                        Cmd::Push(page),
                        toggle,
                        state == Some(RadioStatus::On),
                    );
                }
                "media" => self.player(f, look, r),
                "nearby" => f.tile(
                    r,
                    '\u{e72d}',
                    f.t("附近共享", "Nearby"),
                    f.t("设置…", "Settings…"),
                    Cmd::Open("ms-settings:crossdevice"),
                    None,
                    false,
                ),
                "airplane" => f.shortcut(
                    r,
                    glyph::AIRPLANE,
                    f.t("飞行模式", "Airplane"),
                    Cmd::Open("ms-settings:network-airplanemode"),
                    data.wifi.as_ref().and_then(|v| v.airplane) == Some(true),
                ),
                "projection" => f.shortcut(
                    r,
                    '\u{e8b9}',
                    f.t("投影", "Project"),
                    Cmd::Push(Page::Display),
                    false,
                ),
                "focus" => {
                    let focus = data.focus.flatten();
                    let label = match focus {
                        Some(true) => f.t("打开", "On"),
                        Some(false) => f.t("关闭", "Off"),
                        None => f.t("专注设置", "Focus settings"),
                    };
                    f.tile(
                        r,
                        MOON,
                        f.t("勿扰模式", "Focus"),
                        label,
                        Cmd::Push(Page::Focus),
                        None,
                        focus == Some(true),
                    );
                }
                "privacy" => f.shortcut(
                    r,
                    '\u{e72e}',
                    f.t("隐私", "Privacy"),
                    Cmd::Push(Page::Privacy),
                    privacy.camera || privacy.microphone,
                ),
                "calendar" => f.shortcut(
                    r,
                    '\u{e787}',
                    f.t("日历", "Calendar"),
                    Cmd::Push(Page::Calendar),
                    false,
                ),
                "input" => f.shortcut(
                    r,
                    glyph::KEYBOARD,
                    f.t("输入法", "Input"),
                    Cmd::Push(Page::Input),
                    false,
                ),
                "accessibility" => f.shortcut(
                    r,
                    '\u{e776}',
                    f.t("辅助功能", "Access"),
                    Cmd::Open("ms-settings:easeofaccess-display"),
                    false,
                ),
                "audio" => f.shortcut(
                    r,
                    glyph::HEADSET,
                    f.t("音频设备", "Audio"),
                    Cmd::Push(Page::Sound),
                    false,
                ),
                "power" => f.shortcut(
                    r,
                    '\u{e7e8}',
                    f.t("电源", "Power"),
                    Cmd::Push(Page::Power),
                    false,
                ),
                "capture" => f.shortcut(
                    r,
                    '\u{e722}',
                    f.t("截屏", "Capture"),
                    Cmd::Open(
                        "ms-screenclip://capture/image?rectangle&user-agent=MAC-Flavor-Windows",
                    ),
                    false,
                ),
                "record" => f.shortcut(
                    r,
                    '\u{e7c8}',
                    f.t("录屏", "Record"),
                    Cmd::Open("ms-screenclip://capture/video?user-agent=MAC-Flavor-Windows"),
                    false,
                ),
                "accessories" => {
                    let values = look
                        .accessories
                        .iter()
                        .flatten()
                        .filter_map(|d| d.percent)
                        .map(|v| format!("{v}%"))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let note = if values.is_empty() {
                        f.t("设备详情", "Devices")
                    } else {
                        &values
                    };
                    f.tile(
                        r,
                        glyph::MOUSE,
                        f.t("外设", "Accessories"),
                        note,
                        Cmd::Push(Page::Accessories),
                        None,
                        false,
                    );
                }
                "display" | "sound" => {
                    let audio = key == "sound";
                    let title = if audio {
                        f.t("声音", "Sound")
                    } else {
                        f.t("显示器", "Display")
                    };
                    let page = if audio { Page::Sound } else { Page::Display };
                    let target = if audio {
                        look.status
                            .volume
                            .map(|v| (Slider::Master, v.percent, v.muted))
                    } else {
                        self.current_display(look).and_then(|d| {
                            Some((Slider::Brightness(d.id.clone()), d.brightness?, false))
                        })
                    };
                    // The whole module leads to details. The more specific
                    // targets are appended last and win reverse hit testing.
                    f.hit(r, Cmd::Push(page), WIDE_RADIUS);
                    f.label(
                        Rect::new(r.x + 16., r.y + 8., r.w - 32., 21.),
                        title,
                        Font::strong(12),
                        p.fg,
                    );
                    let cy = r.y + 42.;
                    let left = Rect::new(r.x + 8., cy - 13., 26., 26.);
                    let right = r.x + r.w;
                    let track = if audio {
                        let route = Rect::new(right - 40., cy - 13., 26., 26.);
                        f.fill(route, 13., if p.strong { p.base } else { 0x44ffffff });
                        f.icon(route, glyph::HEADSET, 15, p.fg);
                        if target.is_some() {
                            f.hit(left, Cmd::Mute, 13.);
                        }
                        f.speaker_icon(left, false, p.quiet);
                        f.speaker_icon(Rect::new(right - 74., cy - 13., 26., 26.), true, p.quiet);
                        Rect::new(r.x + 34., cy, (r.w - 112.).max(6.), 4.)
                    } else {
                        f.icon(left, SUN, 13, p.quiet);
                        f.icon(Rect::new(right - 37., cy - 13., 26., 26.), SUN, 17, p.quiet);
                        Rect::new(r.x + 37., cy, (r.w - 76.).max(6.), 4.)
                    };
                    if let Some((key, percent, muted)) = target {
                        let pct = self.preview(&key, percent);
                        f.track(key, track, pct, muted);
                    } else {
                        // Keep the panel usable on external monitors that
                        // expose no brightness control. No false slider hit.
                        f.fill(Rect::new(track.x, cy - 2., track.w, 4.), 2., p.rail);
                        let hint = if audio {
                            f.t("没有可用的输出", "No active output")
                        } else if self.bus.loading(Source::Display) {
                            f.t("正在读取亮度…", "Reading brightness…")
                        } else {
                            f.t("显示设置…", "Display settings…")
                        };
                        f.label(
                            Rect::new(r.x + 90., r.y + 8., r.w - 106., 21.),
                            hint,
                            Font::regular(11).end(),
                            p.sub,
                        );
                    }
                }
                _ => {}
            }
        }
        if grid.rows.is_empty() {
            f.module_shell(Rect::new(MARGIN, f.y, f.w - 2. * MARGIN, 26.), 13.);
            f.hint(f.t(
                "可在 MAC-Flavor Windows 设置中添加控制项",
                "Add controls in MAC-Flavor Windows settings",
            ));
        } else {
            f.y += grid.rows.len() as f32 * (UNIT + GAP) - GAP;
        }
        if !self.collapsed.is_empty()
            && (!look.widgets.layout.visible(super::Action::HiddenIcons)
                || self.collapsed.contains(&super::Action::HiddenIcons))
            && self
                .collapsed
                .iter()
                .any(|a| *a != super::Action::HiddenIcons)
        {
            f.y += GAP;
            f.module_shell(Rect::new(MARGIN, f.y, f.w - 2. * MARGIN, 32.), 16.);
            f.more(
                glyph::HIDDEN_ICONS,
                f.t("更多菜单栏图标", "More menu bar icons"),
                Cmd::Push(Page::Tray),
            );
        }
        f.y += 16.;
        let title = f.t("编辑控制", "Edit Controls");
        let width = if f.zh { 68. } else { 94. };
        let edit = Rect::new((f.w - width) * 0.5, f.y, width, 24.);
        f.module_shell(edit, 12.);
        f.hit(edit, Cmd::EditControls, 12.);
        f.label(edit, title, Font::strong(11).center(), p.sub);
        f.y += edit.h + 2.;
    }

    fn player(&self, f: &mut Frame, look: &Look, r: Rect) {
        let p = f.palette;
        let art = Rect::new(r.x + 14., r.y + 14., DISC, DISC);
        let track = look.track.as_ref();
        if let Some(image) = track.and_then(|t| t.artwork.clone()) {
            f.image(art, image);
        } else {
            f.fill(art, DISC / 2., p.hover);
            f.icon(art, '\u{e8d6}', 17, p.sub);
        }
        let name = track.map_or(f.t("未在播放", "Not playing"), |t| t.title.as_str());
        f.label(
            Rect::new(
                r.x + 14.,
                r.y + if track.is_some() { 55. } else { 88. },
                r.w - 28.,
                20.,
            ),
            name,
            Font::strong(12),
            p.fg,
        );
        if let Some(track) = track {
            f.label(
                Rect::new(r.x + 14., r.y + 73., r.w - 28., 18.),
                &track.artist,
                Font::regular(11),
                p.sub,
            );
            let center = r.x + r.w * 0.5;
            let step = (r.w - 22.) / 3.;
            for (dx, g, enabled, op) in [
                (-1., '\u{e892}', track.previous, Control::Previous),
                (
                    0.,
                    if track.playing {
                        '\u{e769}'
                    } else {
                        '\u{e768}'
                    },
                    track.toggle,
                    Control::PlayPause,
                ),
                (1., '\u{e893}', track.next, Control::Next),
            ] {
                let rect = Rect::new(center + dx * step - step / 2., r.y + 96., step, 30.);
                if enabled {
                    f.button(rect, g, Cmd::Media(op), if dx == 0. { 19 } else { 15 });
                }
            }
        } else {
            f.hit(r, Cmd::Open("ms-settings:apps-volume"), TILE_RADIUS);
            f.label(
                Rect::new(r.x + 14., r.y + 107., r.w - 28., 18.),
                f.t("音量合成器…", "Open mixer…"),
                Font::regular(11),
                p.sub,
            );
        }
    }
}
impl Frame {
    fn module_shell(&mut self, r: Rect, radius: f32) {
        let p = self.palette;
        let radius = radius.min(r.w.min(r.h) * 0.5);
        self.island(r, radius);
        self.fill(r, radius, p.tile);
        self.rim(r.inset(0.5), radius - 0.5, p.rim);
        if !p.strong {
            // One faint inner highlight over the independently clipped blur.
            self.rim(r.inset(1.25), radius - 1.25, 0x0fffffff);
        }
    }
    fn shortcut(&mut self, r: Rect, g: char, title: &str, cmd: Cmd, selected: bool) {
        let p = self.palette;
        let size = r.w.min(r.h);
        let disc = Rect::new(r.x + (r.w - size) / 2., r.y + (r.h - size) / 2., size, size);
        let color = if selected { p.blue } else { p.fg };
        self.hit(r, cmd, size * 0.5);
        if p.strong {
            self.icon(Rect::new(r.x, r.y + 7., r.w, 28.), g, 19, color);
            self.label(
                Rect::new(r.x + 3., r.y + 34., r.w - 6., 18.),
                title,
                Font::regular(11).center(),
                p.fg,
            );
        } else if g == '\u{e8b9}' {
            let cx = disc.x + disc.w / 2.;
            let cy = disc.y + disc.h / 2.;
            self.fill(Rect::new(cx - 12., cy - 10., 20., 15.), 3., color);
            self.fill(Rect::new(cx - 10., cy - 8., 16., 11.), 1.5, p.base);
            self.fill(Rect::new(cx - 8., cy - 6., 22., 17.), 4., p.base);
            self.fill(Rect::new(cx - 7., cy - 5., 20., 15.), 3., color);
            self.fill(Rect::new(cx - 5., cy - 3., 16., 11.), 1.5, p.base);
        } else {
            self.icon(disc, g, 24, color);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn tile(
        &mut self,
        r: Rect,
        g: char,
        title: &str,
        subtitle: &str,
        cmd: Cmd,
        toggle: Option<Cmd>,
        on: bool,
    ) {
        let p = self.palette;
        self.hit(r, cmd, TILE_RADIUS);
        let disc = Rect::new(r.x + 14., r.y + 14., DISC, DISC);
        let (background, symbol) = match (on, p.strong) {
            (true, true) => (p.on, p.base),
            (true, false) if g == MOON => (0xffffffff, 0xff7078ff),
            (true, false) => (0xffffffff, 0xff007aff),
            (false, _) => (p.hover, p.fg),
        };
        self.fill(disc, DISC / 2., background);
        if let Some(toggle) = toggle {
            self.hit(disc, toggle, DISC / 2.);
        }
        if g == MOON && on && !p.strong {
            self.fill(disc.inset(9.5), 8.5, symbol);
            self.fill(
                Rect::new(disc.x + 15., disc.y + 6., 15., 15.),
                7.5,
                background,
            );
        } else {
            self.icon(disc, g, 18, symbol);
        }
        let room = (r.w - 66.).max(1.);
        self.label(
            Rect::new(r.x + 56., r.y + 14., room, 20.),
            title,
            Font::strong(12),
            p.fg,
        );
        self.label(
            Rect::new(r.x + 56., r.y + 31., room, 18.),
            subtitle,
            Font::regular(11),
            p.sub,
        );
    }
}
