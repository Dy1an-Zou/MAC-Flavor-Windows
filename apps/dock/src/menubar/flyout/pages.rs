use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Page, Slider, audio, bluetooth,
    frame::{Frame, Palette, speaker},
    native::{Change, Fault, RadioStatus, Source},
};
use crate::gfx::menu_canvas::{Font, Rect};
use muelle_shell::{accessories::Kind, audio_devices::Flow};
use windows::Devices::Radios::RadioKind;

const REFRESH: char = '\u{e72c}';
const VPN: char = '\u{e705}';

impl Flyout {
    pub(super) fn layout(&self, look: &Look, width: f32, limit: f32, scroll: f32) -> Frame {
        let mut f = Frame::new(
            width,
            look.language == muelle_config::Language::Zh,
            Palette::for_menu(look, self.high_contrast),
        );
        let back = !self.stack.is_empty();
        let tool = Some((REFRESH, Cmd::Refresh));
        let title = match self.page {
            Page::Network | Page::Focus => "",
            Page::Details => f.t("网络详情", "Network details"),
            Page::Vpn => "VPN",
            Page::Sound if self.mixer => f.t("应用音量与输入", "Apps & Input"),
            Page::Sound => f.t("声音", "Sound"),
            Page::Bluetooth => "",
            Page::Display => f.t("显示器", "Displays"),
            Page::Search if back => f.t("搜索", "Search"),
            Page::Calendar | Page::Search | Page::Tray => "",
            Page::Notifications => f.t("通知中心", "Notifications"),
            Page::Privacy => f.t("隐私", "Privacy"),
            Page::Input => f.t("输入法", "Input sources"),
            Page::Accessories => f.t("外设", "Accessories"),
            Page::Power => f.t("电源", "Power"),
            Page::Center => "",
        };
        if !title.is_empty() {
            f.header(
                title,
                back || (self.page == Page::Sound && self.mixer),
                if matches!(self.page, Page::Search | Page::Sound) {
                    None
                } else {
                    tool
                },
            );
        }
        if let Some(error) = self.feedback {
            if self.page == Page::Center && !f.palette.strong {
                f.island(Rect::new(10., f.y, f.w - 20., 30.), 15.);
            }
            f.fault(error);
        }
        match self.page {
            Page::Network => self.network(&mut f, look),
            Page::Details => self.addresses(&mut f),
            Page::Vpn => self.vpn(&mut f),
            Page::Bluetooth => self.bluetooth(&mut f),
            Page::Sound => self.sound(&mut f, look),
            Page::Focus => self.focus_page(&mut f),
            Page::Display => self.display(&mut f, look),
            Page::Center => self.center(&mut f, look),
            Page::Search => self.search_page(&mut f),
            Page::Tray => self.tray_page(&mut f, look, limit),
            Page::Power => self.power(&mut f),
            Page::Accessories => self.accessories_page(&mut f),
            Page::Calendar => self.calendar(&mut f, look),
            Page::Notifications => self.notification_section(&mut f, true),
            Page::Privacy => self.privacy(&mut f, look),
            Page::Input => self.input(&mut f, look),
        }
        f.finish(limit, scroll);
        f
    }
    pub(super) fn placeholder(&self, f: &mut Frame, source: Source) {
        if let Some(err) = self.bus.data.errors.get(&source) {
            f.fault(*err);
        } else if self.bus.loading(source) {
            f.hint(f.t("正在读取…", "Loading…"));
        } else {
            f.fault(Fault::Temporary);
        }
    }
    pub(super) fn setting_state(&self, f: &Frame, value: Option<bool>) -> &'static str {
        match value {
            Some(true) => f.t("已开启  ↗", "On  ↗"),
            Some(false) => f.t("已关闭  ↗", "Off  ↗"),
            None => f.t("设置…", "Settings…"),
        }
    }
    fn vpn(&self, f: &mut Frame) {
        if let Some(n) = &self.bus.data.network {
            match &n.vpn {
                Ok(list) if list.is_empty() => {
                    f.hint(f.t("未配置 Windows VPN", "No Windows VPN configured"))
                }
                Ok(list) => {
                    for vpn in list {
                        let status = if vpn.connected {
                            f.t("断开", "Disconnect")
                        } else {
                            f.t("连接", "Connect")
                        };
                        f.row(
                            VPN,
                            &vpn.name,
                            status,
                            (!self.bus.busy(Source::Network))
                                .then_some(Cmd::Change(Change::Vpn(vpn.clone()))),
                            false,
                        );
                    }
                }
                Err(e) => f.fault(*e),
            }
        } else {
            self.placeholder(f, Source::Network);
        }
        f.settings(f.t("VPN 设置…", "VPN settings…"), "ms-settings:network-vpn");
    }
    fn addresses(&self, f: &mut Frame) {
        if let Some(n) = &self.bus.data.network {
            match &n.adapters {
                Ok(v) => {
                    for a in v.iter().filter(|a| a.up) {
                        f.section(&a.name);
                        for (name, values) in [
                            ("IP", &a.addresses),
                            (f.t("网关", "Gateway"), &a.gateways),
                            ("DNS", &a.dns),
                        ] {
                            for value in values {
                                f.label(
                                    Rect::new(17., f.y, 60., 24.),
                                    name,
                                    Font::regular(12),
                                    f.palette.sub,
                                );
                                f.label(
                                    Rect::new(79., f.y, f.w - 94., 24.),
                                    value,
                                    Font::regular(12).end(),
                                    f.palette.fg,
                                );
                                f.y += 24.;
                            }
                        }
                    }
                    if !v.iter().any(|a| a.up) {
                        f.hint(f.t("没有已连接的适配器", "No active adapters"));
                    }
                }
                Err(e) => f.fault(*e),
            }
        } else {
            self.placeholder(f, Source::Network);
        }
        f.settings(
            f.t("高级网络设置…", "Advanced network settings…"),
            "ms-settings:network-advancedsettings",
        );
    }

    fn bluetooth(&self, f: &mut Frame) {
        let bt = self.bus.data.bluetooth.as_ref();
        self.radio_header(f, bt.map(|b| b.radio), RadioKind::Bluetooth);
        if let Some(bt) = bt {
            if let Some(error) = bt.error {
                f.fault(error);
            }
            if self.bus.busy(Source::Bluetooth) {
                let msg = match self.pending.as_ref() {
                    Some(Change::Bluetooth(bluetooth::Change::Pair(_))) => {
                        f.t("正在等待配对确认…", "Waiting for pairing…")
                    }
                    Some(Change::Bluetooth(bluetooth::Change::Audio(_, false))) => {
                        f.t("正在断开…", "Disconnecting…")
                    }
                    Some(Change::Bluetooth(bluetooth::Change::Audio(_, true))) => {
                        f.t("正在连接…", "Connecting…")
                    }
                    _ => f.t("正在更新蓝牙状态…", "Updating Bluetooth…"),
                };
                f.hint(msg);
            }
            if bt.radio == RadioStatus::On {
                f.divider();
                f.section(f.t("我的设备", "My devices"));
                if bt.devices.is_empty() && bt.error.is_none() {
                    f.hint(f.t("还没有已配对的设备", "No paired devices"));
                }
                for item in &bt.devices {
                    self.bt_device(f, item);
                }
                f.divider();
                f.section(f.t("附近的设备", "Nearby devices"));
                if let Some(nearby) = self.bus.data.nearby.as_ref() {
                    if let Some(e) = nearby.error {
                        f.fault(e);
                    } else if nearby.devices.is_empty() {
                        f.hint(f.t("没有发现新设备", "No new devices found"));
                    }
                    for item in &nearby.devices {
                        if !bt.devices.iter().any(|d| d.container == item.container) {
                            self.bt_device(f, item);
                        }
                    }
                }
                if self.bus.loading(Source::Nearby) {
                    f.hint(f.t("正在查找附近的设备…", "Looking for devices…"));
                } else {
                    f.row(
                        REFRESH,
                        f.t("查找附近的设备", "Find nearby devices"),
                        "",
                        Some(Cmd::Nearby),
                        false,
                    );
                }
            }
        } else {
            self.placeholder(f, Source::Bluetooth);
            f.row(
                REFRESH,
                f.t("刷新", "Refresh"),
                "",
                Some(Cmd::Refresh),
                false,
            );
        }
        f.settings(
            f.t("蓝牙设置…", "Bluetooth settings…"),
            "ms-settings:bluetooth",
        );
    }
    fn bt_device(&self, f: &mut Frame, d: &bluetooth::Device) {
        let connected = d.connected == Some(true);
        let icon = match d.kind {
            Some(Kind::Headset) => glyph::HEADSET,
            Some(Kind::Mouse) => glyph::MOUSE,
            Some(Kind::Keyboard) => glyph::KEYBOARD,
            None if d.controller => '\u{e7fc}',
            None => glyph::BLUETOOTH,
        };
        let (label, cmd) = if !d.paired && d.can_pair {
            (
                f.t("配对", "Pair"),
                Cmd::Change(Change::Bluetooth(bluetooth::Change::Pair(d.id.clone()))),
            )
        } else if let Some(on) = d.audio_action {
            (
                if on {
                    f.t("连接", "Connect")
                } else {
                    f.t("断开", "Disconnect")
                },
                Cmd::Change(Change::Bluetooth(bluetooth::Change::Audio(
                    d.container.clone(),
                    on,
                ))),
            )
        } else {
            (
                f.t("设置…", "Settings…"),
                Cmd::Open("ms-settings:bluetooth"),
            )
        };
        let p = f.palette;
        let y = f.y;
        if !self.bus.busy(Source::Bluetooth) {
            f.hit(Rect::new(7., y, f.w - 14., 44.), cmd, 8.);
        }
        let disc = Rect::new(14., y + 9., 26., 26.);
        f.fill(disc, 13., if connected { p.on } else { p.hover });
        f.icon(disc, icon, 16, if connected { 0xffffffff } else { p.fg });
        f.label(
            Rect::new(48., y + 1., f.w - 144., 23.),
            &d.name,
            Font::regular(13),
            p.fg,
        );
        let status = match (d.paired, d.connected) {
            (_, Some(true)) => f.t("已连接", "Connected"),
            (true, Some(false)) => f.t("未连接", "Not connected"),
            (true, None) => f.t("已配对", "Paired"),
            _ => f.t("可发现", "Discoverable"),
        };
        let level = self
            .accessories
            .devices
            .iter()
            .find(|v| {
                v.id == d.container
                    && self.accessories.state == muelle_shell::accessories::State::Ready
            })
            .map_or(d.percent, |x| {
                if x.conflicting {
                    None
                } else {
                    x.percent.or(d.percent)
                }
            });
        let value = level
            .filter(|_| connected)
            .map_or_else(|| status.to_owned(), |v| format!("{status} · {v}%"));
        f.label(
            Rect::new(48., y + 21., f.w - 143., 21.),
            value,
            Font::regular(11),
            p.sub,
        );
        f.label(
            Rect::new(f.w - 90., y, 72., 44.),
            label,
            Font::regular(12).end(),
            p.blue,
        );
        f.y += 44.;
    }
    // Carry the upstream five-column mixer into the existing Sound flyout.
    // Wrap extra apps instead of dropping them on machines with many sessions.
    pub(super) fn app_faders(&self, f: &mut Frame, sessions: &[audio::Session]) {
        let p = f.palette;
        // 42pt hit targets plus 14pt clearance fit five apps in a 308pt panel.
        let columns = (((f.w - 24.) / 56.).floor() as usize).clamp(1, 5);
        for row in sessions.chunks(columns) {
            let pitch = ((f.w - 24.) / row.len() as f32).min(92.);
            let start = (f.w - pitch * row.len() as f32) / 2.;
            f.fill(Rect::new(12., f.y, f.w - 24., 180.), 13., p.tile);
            for (i, app) in row.iter().enumerate() {
                let x = start + (i as f32 + 0.5) * pitch;
                let level = self.preview(&Slider::Session(app.ids.clone()), app.level.percent);
                let muted = app.level.muted && level == app.level.percent;
                let name = if app.name.is_empty() {
                    f.t("系统声音", "System")
                } else {
                    &app.name
                };
                let color = if muted || level == 0 { p.quiet } else { p.fg };
                let button = Rect::new(x - 21., f.y + 2., 42., 32.);
                f.hit(
                    button,
                    Cmd::Change(Change::Audio(audio::Change::SessionMute(
                        app.ids.clone(),
                        !app.level.muted,
                    ))),
                    8.,
                );
                if let Some(icon) = &app.icon {
                    f.image(Rect::new(x - 11., f.y + 7., 22., 22.), icon.clone());
                } else {
                    f.icon(button, speaker(level, muted || level == 0), 17, color);
                }
                if app.icon.is_some() && (muted || level == 0) {
                    let badge = Rect::new(x + 4., f.y + 17., 16., 16.);
                    f.fill(badge, 8., p.base);
                    f.icon(badge, speaker(0, true), 10, p.fg);
                } else if app.active && level > 0 && !muted {
                    f.fill(Rect::new(x + 12., f.y + 23., 5., 5.), 2.5, p.on);
                }
                let label = Rect::new(x - pitch / 2. + 2., f.y + 31., pitch - 4., 17.);
                f.label(label, name, Font::regular(11).center(), color);
                f.fader(&app.ids, x, level, muted);
                let text = if muted {
                    f.t("静音", "Muted").to_owned()
                } else {
                    format!("{level}%")
                };
                f.label(
                    Rect {
                        y: f.y + 155.,
                        ..label
                    },
                    text,
                    Font::regular(12).center(),
                    color,
                );
            }
            f.y += 185.;
        }
    }
    pub(super) fn route(
        &self,
        flow: Flow,
        device: &muelle_shell::audio_devices::Device,
    ) -> Option<Cmd> {
        (!device.default && !self.bus.busy(Source::Audio)).then(|| {
            Cmd::Change(Change::Audio(audio::Change::Default(
                flow,
                device.id.clone(),
            )))
        })
    }
    pub(super) fn inputs(&self, f: &mut Frame, a: &audio::Audio) {
        f.section(f.t("输入", crate::strings::text().sound_input));
        for d in &a.inputs {
            f.row(
                glyph::MICROPHONE,
                &d.name,
                "",
                self.route(Flow::Input, d),
                d.default,
            );
        }
        if a.inputs.is_empty() {
            f.hint(f.t("没有可用的麦克风", "No input devices"));
        }
        if let (Some(mic), Some(level)) = (a.inputs.iter().find(|d| d.default), a.input.as_ref()) {
            let key = Slider::Input(mic.id.clone());
            let value = self.preview(&key, level.percent);
            f.slider(
                key,
                value,
                level.muted,
                if level.muted {
                    '\u{ec54}'
                } else {
                    glyph::MICROPHONE
                },
                Some(Cmd::Change(Change::Audio(audio::Change::InputMute(
                    mic.id.clone(),
                    !level.muted,
                )))),
            );
        }
    }
}
