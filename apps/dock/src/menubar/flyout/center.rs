//! Four tracks allow full-width sliders, two-line controls and the player to
//! keep their proportions as modules are added, removed or reordered.
use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Page, Slider,
    display_page::SUN,
    frame::{Frame, speaker},
    native::{Change, RadioStatus, Source},
};
use crate::{
    gfx::menu_canvas::{Font, Rect},
    media::Control,
};
use windows::Devices::Radios::RadioKind;

const GAP: f32 = 8.;
const UNIT: f32 = 58.;
const MARGIN: f32 = 10.;
const TILE_RADIUS: f32 = 17.;

impl Flyout {
    pub(super) fn panel_radius(&self) -> f32 {
        if self.page == Page::Center && self.frame.palette.liquid {
            // Keep the corner centers aligned along the outside of the grid.
            MARGIN + TILE_RADIUS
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
        f.y += 2.;
        let mut grid = Grid::default();
        let data = &self.bus.data;
        let p = f.palette;
        let privacy = look.status.privacy;
        if privacy.microphone || privacy.camera {
            let r = Rect::new(10., f.y, f.w - 20., 30.);
            f.hit(r, Cmd::Push(Page::Privacy), 8.);
            let color = if privacy.camera {
                0xff30be68
            } else {
                0xffff941f
            };
            f.fill(Rect::new(19., r.y + 11., 8., 8.), 4., color);
            let text = match (privacy.camera, privacy.microphone) {
                (true, true) => f.t("相机和麦克风使用中", "Camera and microphone in use"),
                (true, false) => f.t("相机使用中", "Camera in use"),
                _ => f.t("麦克风使用中", "Microphone in use"),
            };
            f.label(
                Rect::new(34., r.y, r.w - 44., r.h),
                text,
                Font::regular(12),
                p.fg,
            );
            f.icon(Rect::new(f.w - 35., r.y, 20., r.h), '\u{e76c}', 10, p.sub);
            f.y += 35.;
        }
        for key in look.widgets.layout.modules() {
            let (cols, rows) = match key {
                "wifi" | "bluetooth" | "nearby" | "focus" | "accessories" => (2, 1),
                "media" => (2, 2),
                "display" | "sound" => (4, 1),
                _ => (1, 1),
            };
            let r = grid.place(f.w, f.y, cols, rows);
            f.fill(r, TILE_RADIUS, p.tile);
            f.rim(r.inset(0.4), TILE_RADIUS - 0.4, p.rim);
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
                        state.map_or(f.t("正在读取…", "Loading…"), |v| f.radio_text(v))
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
                    f.t("共享设置…", "Settings…"),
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
                    let active = data.focus.flatten() == Some(true);
                    let label = if active {
                        f.t("专注中", "Active")
                    } else {
                        f.t("通知与勿扰", "Notifications")
                    };
                    f.tile(
                        r,
                        '\u{e708}',
                        f.t("专注", "Focus"),
                        label,
                        Cmd::Push(Page::Notifications),
                        None,
                        active,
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
                    if let Some((key, percent, muted)) = target {
                        let pct = self.preview(&key, percent);
                        f.hit(Rect::new(r.x, r.y, r.w, 27.), Cmd::Push(page), 11.);
                        f.label(
                            Rect::new(r.x + 14., r.y + 3., r.w - 100., 24.),
                            title,
                            module_title(p.liquid),
                            p.fg,
                        );
                        f.label(
                            Rect::new(r.x + r.w - 79., r.y + 3., 47., 24.),
                            format!("{pct}%"),
                            Font::regular(12).end(),
                            p.sub,
                        );
                        f.icon(
                            Rect::new(r.x + r.w - 30., r.y + 3., 20., 24.),
                            '\u{e76c}',
                            10,
                            p.sub,
                        );
                        let left = Rect::new(r.x + 6., r.y + 27., 30., 28.);
                        if audio {
                            f.hit(left, Cmd::Mute, 9.);
                        }
                        f.icon(
                            left,
                            if audio { speaker(pct, muted) } else { SUN },
                            if audio { 15 } else { 13 },
                            if muted { p.sub } else { p.fg },
                        );
                        f.track(
                            key,
                            Rect::new(r.x + 45., r.y + 41., r.w - 90., 4.),
                            pct,
                            muted,
                        );
                        f.button(
                            Rect::new(r.x + r.w - 37., r.y + 26., 30., 29.),
                            if audio { glyph::HEADSET } else { SUN },
                            Cmd::Push(page),
                            17,
                        );
                    } else {
                        let hint = if audio {
                            f.t("没有可用的输出", "No active output")
                        } else if self.bus.loading(Source::Display) {
                            f.t("正在读取亮度…", "Reading brightness…")
                        } else {
                            f.t("显示设置…", "Display settings…")
                        };
                        f.tile(
                            r,
                            if audio { glyph::MUTE } else { SUN },
                            title,
                            hint,
                            Cmd::Push(page),
                            None,
                            false,
                        );
                    }
                }
                _ => {}
            }
        }
        if grid.rows.is_empty() {
            f.hint(f.t(
                "可在 MAC-Flavor Windows 设置中添加控制项",
                "Add controls in MAC-Flavor Windows settings",
            ));
        } else {
            f.y += grid.rows.len() as f32 * (UNIT + GAP) - GAP + 2.;
        }
        if !self.collapsed.is_empty()
            && (!look.widgets.layout.visible(super::Action::HiddenIcons)
                || self.collapsed.contains(&super::Action::HiddenIcons))
            && self
                .collapsed
                .iter()
                .any(|a| *a != super::Action::HiddenIcons)
        {
            f.y += 5.;
            f.more(
                glyph::HIDDEN_ICONS,
                f.t("更多菜单栏图标", "More menu bar icons"),
                Cmd::Push(Page::Tray),
            );
        }
    }

    fn player(&self, f: &mut Frame, look: &Look, r: Rect) {
        let p = f.palette;
        let art = Rect::new(r.x + 13., r.y + 11., 32., 32.);
        let track = look.track.as_ref();
        if let Some(image) = track.and_then(|t| t.artwork.clone()) {
            f.image(art, image);
        } else {
            f.fill(art, 7., p.hover);
            f.icon(art, '\u{e8d6}', 17, p.sub);
        }
        let name = track.map_or(f.t("未在播放", "Not playing"), |t| t.title.as_str());
        f.label(
            Rect::new(r.x + 13., r.y + 45., r.w - 24., 22.),
            name,
            Font::strong(13),
            p.fg,
        );
        if let Some(track) = track {
            f.label(
                Rect::new(r.x + 13., r.y + 65., r.w - 24., 18.),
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
                let rect = Rect::new(center + dx * step - step / 2., r.y + 86., step, 30.);
                if enabled {
                    f.button(rect, g, Cmd::Media(op), if dx == 0. { 19 } else { 15 });
                }
            }
        } else {
            f.hit(r, Cmd::Open("ms-settings:apps-volume"), TILE_RADIUS);
            f.label(
                Rect::new(r.x + 13., r.y + 81., r.w - 22., 24.),
                f.t("音量合成器…", "Open mixer…"),
                Font::regular(11),
                p.sub,
            );
        }
    }
}
impl Frame {
    fn shortcut(&mut self, r: Rect, g: char, title: &str, cmd: Cmd, selected: bool) {
        self.hit(r, cmd, TILE_RADIUS);
        self.icon(
            Rect::new(r.x, r.y + 6., r.w, 27.),
            g,
            19,
            if selected {
                self.palette.blue
            } else {
                self.palette.fg
            },
        );
        self.label(
            Rect::new(r.x + 3., r.y + 32., r.w - 6., 20.),
            title,
            Font::regular(11).center(),
            self.palette.fg,
        );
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
        let disc = Rect::new(r.x + 9., r.y + 12., 34., 34.);
        let (background, symbol) = match (on, p.liquid) {
            (true, true) => (0xff006fe8, 0xffffffff),
            (true, false) => (0xfffafcff, 0xff0071ec),
            (false, _) => (p.hover, p.fg),
        };
        self.fill(disc, 17., background);
        if let Some(toggle) = toggle {
            self.hit(disc, toggle, 17.);
        }
        self.icon(disc, g, 18, symbol);
        let room = r.w - 60.;
        self.label(
            Rect::new(r.x + 51., r.y + 8., room, 22.),
            title,
            module_title(p.liquid),
            p.fg,
        );
        self.label(
            Rect::new(r.x + 51., r.y + 29., room, 18.),
            subtitle,
            Font::regular(11),
            p.sub,
        );
    }
}

fn module_title(liquid: bool) -> Font {
    if liquid {
        Font::regular(13)
    } else {
        Font::strong(13)
    }
}
