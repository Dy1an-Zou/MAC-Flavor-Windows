use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Page, Slider, audio, bluetooth,
    frame::{Frame, Palette, speaker},
    native::{Change, Fault, RadioStatus, Source},
    wifi,
};
use crate::gfx::menu_canvas::{Font, Rect};
use muelle_shell::{accessories::Kind, audio_devices::Flow, status::Network};
use windows::Devices::Radios::RadioKind;
const WIFI: char = '\u{e701}';
const INFO: char = '\u{e946}';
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
            Page::Network => f.t("网络", "Network"),
            Page::Details => f.t("网络详情", "Network details"),
            Page::Vpn => "VPN",
            Page::Sound => f.t("声音", "Sound"),
            Page::Bluetooth => f.t("蓝牙", "Bluetooth"),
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
                back,
                if self.page == Page::Search {
                    None
                } else {
                    tool
                },
            );
        }
        if let Some(error) = self.feedback {
            f.fault(error);
        }
        match self.page {
            Page::Network => self.network(&mut f, look),
            Page::Details => self.addresses(&mut f),
            Page::Vpn => self.vpn(&mut f),
            Page::Bluetooth => self.bluetooth(&mut f),
            Page::Sound => self.sound(&mut f, look),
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
    fn network(&self, f: &mut Frame, look: &Look) {
        let data = &self.bus.data;
        let wifi = data.wifi.as_ref();
        if let Some(w) = wifi {
            f.radio(WIFI, "Wi-Fi", w.radio, RadioKind::WiFi);
            if self.bus.busy(Source::Wifi) {
                f.hint(match self.pending.as_ref() {
                    Some(Change::Wifi(wifi::Change::Connect(_))) => f.t("正在连接…", "Connecting…"),
                    Some(Change::Wifi(wifi::Change::Disconnect(_))) => {
                        f.t("正在断开…", "Disconnecting…")
                    }
                    Some(Change::Wifi(wifi::Change::Scan)) => {
                        f.t("正在搜索网络…", "Looking for networks…")
                    }
                    _ => f.t("正在更新无线状态…", "Updating radio…"),
                });
            }
            for item in w.networks.iter().filter(|v| v.connected) {
                self.ssid(f, item);
            }
            if let Some(err) = w.error {
                if err == Fault::Permission {
                    f.more(
                        '\u{e707}',
                        f.t("请允许位置访问以查看 Wi-Fi", "Allow location to see Wi-Fi"),
                        Cmd::Open("ms-settings:privacy-location"),
                    );
                } else if w.radio != RadioStatus::Missing {
                    f.fault(err);
                }
            }
        } else {
            self.placeholder(f, Source::Wifi);
        }
        if let Some(n) = &data.network {
            match &n.adapters {
                Ok(rows) => {
                    let wired = rows.iter().filter(|r| r.wired).collect::<Vec<_>>();
                    let up = wired.iter().find(|r| r.up);
                    if let Some(active) = up {
                        let name = n
                            .profile
                            .as_deref()
                            .filter(|_| look.status.network == Network::Ethernet)
                            .unwrap_or(&active.name);
                        f.row(
                            glyph::ETHERNET,
                            name,
                            f.t("有线已连接", "Ethernet"),
                            Some(Cmd::Push(Page::Details)),
                            false,
                        );
                    } else if !wired.is_empty() {
                        f.row(
                            glyph::ETHERNET,
                            f.t("以太网", "Ethernet"),
                            f.t("未连接", "Offline"),
                            Some(Cmd::Push(Page::Details)),
                            false,
                        );
                    }
                    if !rows.iter().any(|a| a.up) {
                        f.hint(f.t("当前没有网络连接", "No active connection"));
                    } else if matches!(
                        look.status.network,
                        Network::Offline
                            | Network::Wifi {
                                has_internet: false,
                                ..
                            }
                    ) {
                        f.hint(f.t("当前无法访问互联网", "No internet access"));
                    }
                    f.more(
                        INFO,
                        f.t("IP、网关与 DNS", "IP, gateway and DNS"),
                        Cmd::Push(Page::Details),
                    );
                }
                Err(err) => f.fault(*err),
            }
        } else {
            self.placeholder(f, Source::Network);
        }
        if let Some(w) = wifi
            && w.radio != RadioStatus::Off
            && w.radio != RadioStatus::Missing
        {
            let known = w
                .networks
                .iter()
                .filter(|n| !n.connected && !n.target.profile.is_empty());
            let available = w
                .networks
                .iter()
                .filter(|n| !n.connected && n.target.profile.is_empty());
            if known.clone().count() > 0 {
                f.divider();
                f.section(f.t("已知网络", "Known networks"));
                for v in known.clone().filter(|n| n.quality.is_some()) {
                    self.ssid(f, v);
                }
                let hidden = known.filter(|n| n.quality.is_none()).collect::<Vec<_>>();
                if !hidden.is_empty() {
                    f.more(
                        '\u{e8d7}',
                        if self.known {
                            f.t("收起不在范围内的网络", "Hide out-of-range networks")
                        } else {
                            f.t("查看其他已保存的网络", "More saved networks")
                        },
                        Cmd::Known,
                    );
                    if self.known {
                        for item in hidden {
                            self.ssid(f, item);
                        }
                    }
                }
            }
            f.divider();
            f.section(f.t("其他网络", "Other networks"));
            let mut displayed = 0;
            for v in available {
                self.ssid(f, v);
                displayed += 1;
            }
            if displayed == 0 && w.error.is_none() {
                f.hint(f.t("附近没有其他可用网络", "No other networks in range"));
            }
            if w.radio == RadioStatus::On && w.error != Some(Fault::Permission) {
                f.row(
                    REFRESH,
                    f.t("重新搜索网络", "Scan again"),
                    "",
                    (!self.bus.busy(Source::Wifi))
                        .then_some(Cmd::Change(Change::Wifi(wifi::Change::Scan))),
                    false,
                );
            }
        }
        f.divider();
        let connected = data
            .network
            .as_ref()
            .and_then(|n| n.vpn.as_ref().ok())
            .and_then(|list| list.iter().find(|c| c.connected));
        f.row(
            VPN,
            "VPN",
            connected.map_or(f.t("管理", "Manage"), |v| v.name.as_str()),
            Some(Cmd::Push(Page::Vpn)),
            false,
        );
        let airplane = wifi.and_then(|w| w.airplane);
        f.row(
            glyph::AIRPLANE,
            f.t("飞行模式", "Airplane mode"),
            self.setting_state(f, airplane),
            Some(Cmd::Open("ms-settings:network-airplanemode")),
            false,
        );
        f.settings(
            f.t("网络设置…", "Network settings…"),
            "ms-settings:network-status",
        );
    }
    pub(super) fn setting_state(&self, f: &Frame, value: Option<bool>) -> &'static str {
        match value {
            Some(true) => f.t("已开启  ↗", "On  ↗"),
            Some(false) => f.t("已关闭  ↗", "Off  ↗"),
            None => f.t("设置…", "Settings…"),
        }
    }
    fn ssid(&self, f: &mut Frame, n: &wifi::Network) {
        let p = f.palette;
        let cmd = if n.connected {
            Some(Cmd::Change(Change::Wifi(wifi::Change::Disconnect(
                n.target.clone(),
            ))))
        } else if n.target.protected && n.target.profile.is_empty() {
            Some(Cmd::Open("ms-settings:network-wifi"))
        } else if n.connectable {
            Some(Cmd::Change(Change::Wifi(wifi::Change::Connect(
                n.target.clone(),
            ))))
        } else {
            None
        };
        let rect = Rect::new(7., f.y, f.w - 14., 34.);
        let active = cmd.is_some() && !self.bus.busy(Source::Wifi);
        if let Some(cmd) = cmd
            && active
        {
            f.hit(rect, cmd, 8.);
        }
        let y = f.y;
        let left = Rect::new(13., y + 4., 26., 26.);
        if n.connected {
            f.fill(left, 13., p.on);
        }
        f.icon(left, WIFI, 15, if n.connected { 0xffffffff } else { p.sub });
        let note = if n.connected {
            f.t("断开", "Disconnect").to_owned()
        } else if n.quality.is_none() {
            f.t("范围外", "Out of range").to_owned()
        } else if n.target.protected && n.target.profile.is_empty() {
            f.t("设置…", "Settings…").to_owned()
        } else if !n.connectable {
            f.t("不可用", "Unavailable").to_owned()
        } else {
            f.t("连接", "Join").to_owned()
        };
        let trailing = if f.zh { 56. } else { 83. };
        let x = f.w - 16. - trailing;
        if n.target.protected {
            f.icon(Rect::new(x - 19., y, 18., 34.), '\u{e72e}', 11, p.sub);
        }
        if let Some(quality) = n.quality {
            for (i, threshold) in [0, 25, 50, 75].into_iter().enumerate() {
                let h = 4. + i as f32 * 2.7;
                f.fill(
                    Rect::new(x - 41. + i as f32 * 4.7, y + 23. - h, 3., h),
                    1.,
                    if quality > threshold { p.fg } else { p.rail },
                );
            }
        }
        f.label(
            Rect::new(46., y, x - 92., 34.),
            &n.name,
            if n.connected {
                Font::strong(13)
            } else {
                Font::regular(13)
            },
            if active { p.fg } else { p.sub },
        );
        f.label(
            Rect::new(x, y, trailing, 34.),
            note,
            Font::regular(12).end(),
            if active { p.blue } else { p.sub },
        );
        f.y += 34.;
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
        if let Some(bt) = bt {
            f.radio(
                glyph::BLUETOOTH,
                f.t("蓝牙", "Bluetooth"),
                bt.radio,
                RadioKind::Bluetooth,
            );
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
        let disc = Rect::new(14., y + 7., 30., 30.);
        f.fill(disc, 15., if connected { p.on } else { p.hover });
        f.icon(disc, icon, 16, if connected { 0xffffffff } else { p.fg });
        f.label(
            Rect::new(54., y + 1., f.w - 144., 23.),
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
            Rect::new(54., y + 21., f.w - 143., 21.),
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
    fn sound(&self, f: &mut Frame, look: &Look) {
        if let Some(v) = look.status.volume {
            let value = self.preview(&Slider::Master, v.percent);
            f.slider(
                Slider::Master,
                value,
                v.muted,
                speaker(value, v.muted),
                Some(Cmd::Mute),
            );
        } else {
            f.hint(f.t("没有可用的输出设备", "No active audio output"));
        }
        if let Some(a) = self.bus.data.audio.as_ref() {
            f.divider();
            let g = if self.mixer { '\u{e70d}' } else { '\u{e76c}' };
            f.row(
                g,
                f.t("应用音量", "Application mixer"),
                if self.mixer {
                    f.t("点图标静音", "Click to mute")
                } else {
                    ""
                },
                Some(Cmd::Mixer),
                false,
            );
            if self.mixer {
                match &a.sessions {
                    Some(rows) if rows.is_empty() => {
                        f.hint(f.t("暂无活动音频会话", "No active audio sessions"))
                    }
                    Some(rows) => {
                        self.app_faders(f, rows);
                    }
                    None if self.bus.loading(Source::Audio) => self.placeholder(f, Source::Audio),
                    None => f.more(
                        '\u{e9e9}',
                        f.t("打开系统音量合成器…", "Open system mixer…"),
                        Cmd::Open("ms-settings:apps-volume"),
                    ),
                }
            }
            f.divider();
            f.section(f.t("输出", crate::strings::text().sound_output));
            for d in &a.outputs {
                let symbol = if d.name.to_ascii_lowercase().contains("head")
                    || d.name.contains("耳")
                {
                    glyph::HEADSET
                } else if d.name.to_ascii_lowercase().contains("display") || d.name.contains("HDMI")
                {
                    '\u{e7f4}'
                } else {
                    '\u{e767}'
                };
                f.row(symbol, &d.name, "", self.route(Flow::Output, d), d.default);
            }
            if a.outputs.is_empty() {
                f.hint(f.t("未找到扬声器或耳机", "No speakers or headphones found"));
            }
            if a.spatial {
                f.more(
                    '\u{e8d6}',
                    f.t("空间音频设置…", "Spatial sound settings…"),
                    Cmd::Open("ms-settings:sound"),
                );
            }
            f.divider();
            self.inputs(f, a);
        } else {
            self.placeholder(f, Source::Audio);
        }
        f.settings(
            f.t("声音设置…", crate::strings::text().sound_settings),
            "ms-settings:sound",
        );
    }
    // Carry the upstream five-column mixer into the existing Sound flyout.
    // Wrap extra apps instead of dropping them on machines with many sessions.
    fn app_faders(&self, f: &mut Frame, sessions: &[audio::Session]) {
        let p = f.palette;
        let columns = (((f.w - 24.) / 58.).floor() as usize).clamp(1, 5);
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
    fn route(&self, flow: Flow, device: &muelle_shell::audio_devices::Device) -> Option<Cmd> {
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
