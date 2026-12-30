//! The Wi-Fi panel uses the WLAN snapshot. Windows does not report personal
//! hotspot ownership, cellular service or a remote battery in this list.
use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Page,
    frame::Frame,
    native::{Change, Fault, RadioStatus, Source},
    wifi,
};
use crate::gfx::{
    menu_canvas::{Font, Rect},
    network_glyph::{WIFI, WIFI_FULL},
};
use muelle_shell::status::Network;
use windows::Devices::Radios::RadioKind;

const INSET: f32 = 14.;
const ROW: f32 = 32.;
const WIFI_SETTINGS: &str = "ms-settings:network-wifi";

impl Flyout {
    pub(super) fn network(&self, f: &mut Frame, look: &Look) {
        let data = &self.bus.data;
        let wifi = data.wifi.as_ref();
        let busy = self.bus.busy(Source::Wifi);
        self.radio_header(f, wifi.map(|w| w.radio), RadioKind::WiFi);
        self.ethernet(f, look);
        if let Some(w) = wifi {
            if busy {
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

        let nearby = wifi.filter(|w| !matches!(w.radio, RadioStatus::Off | RadioStatus::Missing));
        if let Some(w) = nearby {
            self.known_networks(f, w);
        }
        f.divider();
        disclosure(
            f,
            if nearby.is_some() {
                f.t("其他网络", "Other networks")
            } else {
                f.t("更多网络选项", "More network options")
            },
            self.other_networks,
            Cmd::OtherNetworks,
        );
        if self.other_networks {
            if let Some(w) = nearby {
                let mut found = false;
                for n in w.networks.iter().filter(|n| !known(n)) {
                    self.ssid(f, n);
                    found = true;
                }
                if !found && w.error.is_none() && !busy {
                    f.hint(f.t("附近没有其他可用网络", "No other networks in range"));
                }
                if w.radio == RadioStatus::On && w.error != Some(Fault::Permission) {
                    f.row(
                        '\u{e72c}',
                        f.t("重新搜索网络", "Scan again"),
                        "",
                        (!busy).then_some(Cmd::Change(Change::Wifi(wifi::Change::Scan))),
                        false,
                    );
                }
            }
            self.network_tools(f);
        }
        f.divider();
        text_action(
            f,
            f.t("网络设置…", "Network settings…"),
            Cmd::Open("ms-settings:network-status"),
            13,
        );
        text_action(
            f,
            f.t("Wi-Fi 设置…", "Wi-Fi settings…"),
            Cmd::Open(WIFI_SETTINGS),
            13,
        );
    }

    pub(super) fn radio_header(&self, f: &mut Frame, radio: Option<RadioStatus>, kind: RadioKind) {
        let (name, symbol, source) = if kind == RadioKind::WiFi {
            ("Wi-Fi", WIFI_FULL, Source::Wifi)
        } else {
            (
                f.t("蓝牙", "Bluetooth"),
                glyph::BLUETOOTH,
                Source::Bluetooth,
            )
        };
        let busy = self.bus.busy(source);
        let y = f.y;
        let back = !self.stack.is_empty();
        if back {
            f.button(Rect::new(7., y, 26., 26.), '\u{e76b}', Cmd::Back, 14);
        }
        let x = if back { 36. } else { INSET };
        f.label(
            Rect::new(x, y, f.w - x - 120., 26.),
            name,
            Font::strong(13),
            f.palette.fg,
        );
        if let Some(status) = radio {
            if let Some(on) = status.enabled() {
                let rail = Rect::new(f.w - INSET - 54., y + 1., 54., 24.);
                if !busy {
                    f.hit(rail.inset(-1.), Cmd::Change(Change::Radio(kind, !on)), 13.);
                }
                f.switch(rail, symbol, on);
            } else {
                f.label(
                    Rect::new(f.w - INSET - 106., y, 106., 26.),
                    f.radio_text(status),
                    Font::regular(12).end(),
                    f.palette.sub,
                );
            }
        }
        f.y += 26.;
    }

    fn ethernet(&self, f: &mut Frame, look: &Look) {
        let Some(network) = &self.bus.data.network else {
            self.placeholder(f, Source::Network);
            return;
        };
        let rows = match &network.adapters {
            Ok(rows) => rows,
            Err(error) => return f.fault(*error),
        };
        if let Some(active) = rows.iter().find(|a| a.wired && a.up) {
            // The connection profile can name the active Wi-Fi even while
            // an Ethernet adapter is up. Never use that SSID for this line.
            let profile = network
                .profile
                .as_deref()
                .filter(|_| look.status.network == Network::Ethernet);
            let name = [Some(active.name.as_str()), profile]
                .into_iter()
                .flatten()
                .map(str::trim)
                .find(|s| !s.is_empty() && *s != "以太网" && !s.eq_ignore_ascii_case("Ethernet"))
                .unwrap_or_else(|| f.t("已连接", "Connected"));
            let prefix = f.t("以太网：", "Ethernet: ");
            text_action(f, &format!("{prefix}{name}"), Cmd::Push(Page::Details), 12);
        } else if rows.iter().any(|a| a.wired) {
            text_action(
                f,
                f.t("以太网：未连接", "Ethernet: Not connected"),
                Cmd::Push(Page::Details),
                12,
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
    }

    fn known_networks(&self, f: &mut Frame, w: &wifi::Wifi) {
        let mut saved = w.networks.iter().filter(|n| known(n)).peekable();
        if saved.peek().is_none() {
            return;
        }
        f.divider();
        f.compact_section(f.t("已知网络", "Known networks"));
        for n in saved.clone().filter(|n| n.connected || n.quality.is_some()) {
            self.ssid(f, n);
        }
        let mut hidden = saved
            .filter(|n| !n.connected && n.quality.is_none())
            .peekable();
        if hidden.peek().is_some() {
            disclosure(
                f,
                f.t("其他已保存的网络", "More saved networks"),
                self.known,
                Cmd::Known,
            );
            if self.known {
                for n in hidden {
                    self.ssid(f, n);
                }
            }
        }
    }

    fn ssid(&self, f: &mut Frame, n: &wifi::Network) {
        let p = f.palette;
        let cmd = if self.bus.busy(Source::Wifi) {
            None
        } else {
            ssid_action(n)
        };
        let active = cmd.is_some();
        if let Some(cmd) = cmd {
            f.hit(Rect::new(7., f.y, f.w - 14., ROW), cmd, 8.);
        }
        // Signal strength lives in the number of filled arcs, leaving the
        // trailing edge for the lock even when a network name is truncated.
        let badge = Rect::new(INSET, f.y + 3., 26., 26.);
        f.fill(badge, 13., if n.connected { p.on } else { p.hover });
        let ink = if n.connected {
            0xffffffff
        } else if active {
            p.fg
        } else {
            p.sub
        };
        if let Some(q) = n.quality {
            let bars = usize::from(q.saturating_sub(1) / 25).min(WIFI.len() - 1);
            if !p.strong && WIFI[bars] != WIFI_FULL {
                f.icon(badge, WIFI_FULL, 15, (ink & 0x00ffffff) | 0x4c000000);
            }
            f.icon(badge, WIFI[bars], 15, ink);
        } else {
            f.icon(badge, WIFI_FULL, 15, ink);
        }
        let mut right = f.w - INSET;
        if n.target.protected {
            f.rim(Rect::new(right - 9.5, f.y + 10.5, 5.5, 8.), 2.75, p.fg);
            f.fill(Rect::new(right - 11., f.y + 15., 8.5, 7.), 1.25, p.fg);
            right -= 20.;
        }
        let note = if n.connected {
            None
        } else if n.quality.is_none() {
            Some(f.t("范围外", "Out of range"))
        } else if !n.connectable && (!n.target.protected || !n.target.profile.is_empty()) {
            Some(f.t("不可用", "Unavailable"))
        } else {
            None
        };
        if let Some(note) = note {
            let width = if f.zh { 43. } else { 84. };
            right -= width;
            f.label(
                Rect::new(right, f.y, width, ROW),
                note,
                Font::regular(12).end(),
                p.sub,
            );
            right -= 4.;
        }
        f.label(
            Rect::new(48., f.y, right - 48., ROW),
            &n.name,
            Font::regular(13),
            if active || n.connected { p.fg } else { p.sub },
        );
        f.y += ROW;
    }

    fn network_tools(&self, f: &mut Frame) {
        f.divider();
        f.more(
            '\u{e946}',
            f.t("IP、网关与 DNS", "IP, gateway and DNS"),
            Cmd::Push(Page::Details),
        );
        let connected = self
            .bus
            .data
            .network
            .as_ref()
            .and_then(|n| n.vpn.as_ref().ok())
            .and_then(|list| list.iter().find(|v| v.connected));
        f.row(
            '\u{e705}',
            "VPN",
            connected.map_or(f.t("管理", "Manage"), |v| v.name.as_str()),
            Some(Cmd::Push(Page::Vpn)),
            false,
        );
        let airplane = self.bus.data.wifi.as_ref().and_then(|w| w.airplane);
        f.row(
            glyph::AIRPLANE,
            f.t("飞行模式", "Airplane mode"),
            self.setting_state(f, airplane),
            Some(Cmd::Open("ms-settings:network-airplanemode")),
            false,
        );
        f.row(
            '\u{e72c}',
            f.t("刷新网络状态", "Refresh network status"),
            "",
            Some(Cmd::Refresh),
            false,
        );
    }
}

fn known(n: &wifi::Network) -> bool {
    n.connected || !n.target.profile.is_empty()
}

fn ssid_action(n: &wifi::Network) -> Option<Cmd> {
    if n.connected {
        Some(Cmd::Change(Change::Wifi(wifi::Change::Disconnect(
            n.target.clone(),
        ))))
    } else if n.target.protected && n.target.profile.is_empty() {
        Some(Cmd::Open(WIFI_SETTINGS))
    } else if n.connectable {
        Some(Cmd::Change(Change::Wifi(wifi::Change::Connect(
            n.target.clone(),
        ))))
    } else {
        None
    }
}

fn disclosure(f: &mut Frame, name: &str, expanded: bool, cmd: Cmd) {
    let h = 22.;
    f.hit(Rect::new(7., f.y, f.w - 14., h), cmd, 7.);
    f.label(
        Rect::new(INSET, f.y, f.w - 48., h),
        name,
        Font::strong(12),
        f.palette.fg,
    );
    f.icon(
        Rect::new(f.w - INSET - 12., f.y, 12., h),
        if expanded { '\u{e70d}' } else { '\u{e76c}' },
        11,
        f.palette.fg,
    );
    f.y += h;
}

fn text_action(f: &mut Frame, name: &str, cmd: Cmd, size: u8) {
    f.hit(Rect::new(7., f.y, f.w - 14., 22.), cmd, 7.);
    f.label(
        Rect::new(INSET, f.y, f.w - 2. * INSET, 22.),
        name,
        Font::regular(size),
        f.palette.fg,
    );
    f.y += 22.;
}
