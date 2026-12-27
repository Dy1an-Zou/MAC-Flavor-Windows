//! Power, privacy, accessories and input sources share the status window.
//! The worker reads app names and power policies only while their page is open.
use super::super::glyph;
use super::{Change, Command as Cmd, Fault, Flyout, Frame, Look, Page, Source};
use crate::gfx::menu_canvas::{Font, Rect};
use muelle_shell::{
    accessories::{Kind, State},
    keyboard::{self, ImeMode},
    power_mode::{self, PowerMode, SaverState},
    status,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Power {
    pub ac: Option<bool>,
    pub percent: Option<u8>,
    pub charging: Option<bool>,
    pub minutes: Option<u32>,
    pub mode: Option<Option<PowerMode>>,
    pub saver: Option<SaverState>,
}
impl Power {
    pub fn read() -> Result<Self, Fault> {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: Windows populates this initialized, caller-owned structure.
        unsafe {
            GetSystemPowerStatus(&mut s)?;
        }
        let installed = s.BatteryFlag != 255 && s.BatteryFlag & 128 == 0;
        let ac = (s.ACLineStatus <= 1).then_some(s.ACLineStatus == 1);
        Ok(Self {
            ac,
            charging: installed.then_some(s.BatteryFlag & 8 != 0),
            percent: (installed && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
            minutes: (installed && ac == Some(false) && s.BatteryLifeTime != u32::MAX)
                .then_some(s.BatteryLifeTime / 60),
            mode: power_mode::current(),
            saver: if installed { power_mode::saver() } else { None },
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Energy {
    Mode(PowerMode),
    Saver(bool),
}
impl Energy {
    pub fn apply(&self) -> Result<(), Fault> {
        let ok = match *self {
            Self::Mode(mode) => power_mode::current().is_some() && power_mode::set(mode),
            Self::Saver(next) => power_mode::saver()
                .is_some_and(|s| s.enabled == next || s.can_toggle && power_mode::set_saver(next)),
        };
        ok.then_some(()).ok_or(Fault::Failed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Privacy {
    pub microphone: Option<Vec<String>>,
    pub camera: Option<Vec<String>>,
}
impl Privacy {
    pub fn read() -> Self {
        Self {
            microphone: status::active_clients(false),
            camera: status::active_clients(true),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub handle: isize,
    pub mode: Option<ImeMode>,
    pub name: String,
    pub active: bool,
}
pub(super) fn layouts(context: Option<keyboard::Context>) -> Vec<Choice> {
    let mode = context.and_then(|s| s.ime_mode());
    let mut result = Vec::new();
    for layout in keyboard::layouts(crate::strings::text().keyboard) {
        let handle = layout.handle;
        let modes: &[Option<ImeMode>] =
            if keyboard::ime_glyph(handle, ImeMode::Katakana) == Some("カ") {
                &[
                    Some(ImeMode::Native),
                    Some(ImeMode::Katakana),
                    Some(ImeMode::Direct),
                ]
            } else if keyboard::ime_glyph(handle, ImeMode::Direct).is_some() {
                &[Some(ImeMode::Native), Some(ImeMode::Direct)]
            } else {
                &[None]
            };
        let selected = context.is_some_and(|v| v.layout == handle);
        for &option in modes {
            let active =
                selected && option.is_none_or(|m| mode.is_some_and(|cur| cur.choice() == m));
            let current = if active { mode.or(option) } else { option };
            let name = match current.and_then(|m| keyboard::ime_glyph(handle, m)) {
                Some(g) => format!("{}  ·  {g}", layout.name),
                None => layout.name.clone(),
            };
            result.push(Choice {
                handle,
                mode: option,
                name,
                active,
            });
        }
    }
    result
}

impl Flyout {
    pub(super) fn power(&self, f: &mut Frame) {
        if let Some(power) = &self.bus.data.power {
            let supply = match (power.ac, power.charging) {
                (_, Some(true)) => f.t("正在充电", "Charging"),
                (Some(true), _) => f.t("电源适配器", "AC power"),
                (Some(false), Some(_)) => f.t("电池供电", "Battery power"),
                _ => f.t("电源状态未知", "Power source unknown"),
            };
            let level = power.percent.map_or_else(String::new, |n| format!("{n}%"));
            f.row('\u{e7e8}', supply, &level, None, false);
            if let Some(minutes) = power.minutes {
                f.hint(&if f.zh {
                    format!("预计剩余 {} 小时 {} 分钟", minutes / 60, minutes % 60)
                } else {
                    format!("About {} h {} min left", minutes / 60, minutes % 60)
                });
            }
            if let Some(mode) = power.mode {
                f.divider();
                let text = crate::strings::text();
                f.section(if f.zh {
                    "电源模式"
                } else {
                    text.power_mode
                });
                let modes = if f.zh {
                    ["最佳能效", "平衡", "最佳性能"]
                } else {
                    text.power_modes
                };
                for (&choice, label) in PowerMode::ALL.iter().zip(modes) {
                    let cmd = (mode != Some(choice) && !self.bus.busy(Source::Power))
                        .then_some(Cmd::Change(Change::Power(Energy::Mode(choice))));
                    f.row(' ', label, "", cmd, mode == Some(choice));
                }
            }
            if let Some(saver) = power.saver {
                f.divider();
                let label = f.t("节能模式", crate::strings::text().battery_saver);
                if saver.can_toggle {
                    f.toggle(
                        '\u{ec0a}',
                        label,
                        saver.enabled,
                        Cmd::Change(Change::Power(Energy::Saver(!saver.enabled))),
                    );
                } else {
                    let note = if saver.enabled {
                        f.t("已开启", "On")
                    } else {
                        f.t("不可用", "Unavailable")
                    };
                    f.row('\u{ec0a}', label, note, None, false);
                }
            }
        } else {
            self.placeholder(f, Source::Power);
        }
        f.settings(
            f.t("电源设置…", crate::strings::text().battery_settings),
            "ms-settings:powersleep",
        );
    }
    pub(super) fn privacy(&self, f: &mut Frame, look: &Look) {
        if let Some(info) = &self.bus.data.privacy {
            let camera_first = self.owner == super::Action::Camera;
            for camera in [camera_first, !camera_first] {
                let (name, clients, g, active, color) = if camera {
                    (
                        f.t("摄像头", "Camera"),
                        &info.camera,
                        glyph::CAMERA,
                        look.status.privacy.camera,
                        0xff23bb61,
                    )
                } else {
                    (
                        f.t("麦克风", "Microphone"),
                        &info.microphone,
                        glyph::MICROPHONE,
                        look.status.privacy.microphone,
                        0xfffc8d23,
                    )
                };
                let state = match clients {
                    Some(rows) if !rows.is_empty() => f.t("使用中", "In use"),
                    Some(_) if !active => f.t("未检测到使用", "No activity"),
                    _ => f.t("暂不可用", "Unavailable"),
                };
                f.row(g, name, state, None, false);
                if let Some(rows) = clients
                    && !rows.is_empty()
                {
                    f.fill(
                        Rect::new(f.w - 77., f.y - 19., 7., 7.),
                        3.5,
                        if f.palette.strong {
                            f.palette.fg
                        } else {
                            color
                        },
                    );
                    for app in rows {
                        f.label(
                            Rect::new(44., f.y, f.w - 60., 23.),
                            app,
                            Font::regular(12),
                            f.palette.fg,
                        );
                        f.y += 23.;
                    }
                }
            }
        } else {
            self.placeholder(f, Source::Privacy);
        }
        f.divider();
        if let Some(a) = &self.bus.data.audio {
            self.inputs(f, a);
        } else {
            self.placeholder(f, Source::Audio);
        }
        f.settings(
            f.t("麦克风权限…", "Microphone access…"),
            "ms-settings:privacy-microphone",
        );
        f.row(
            ' ',
            f.t("摄像头权限…", "Camera access…"),
            "",
            Some(Cmd::Open("ms-settings:privacy-webcam")),
            false,
        );
    }
    pub(super) fn input(&self, f: &mut Frame, look: &Look) {
        if let Some(current) = look.input.as_ref() {
            f.row(
                glyph::KEYBOARD,
                f.t("当前输入", "Current input"),
                current,
                None,
                false,
            );
            f.divider();
        }
        if let Some(rows) = &self.bus.data.inputs {
            for item in rows {
                let cmd =
                    (!item.active && self.bus.input.is_some() && !self.bus.busy(Source::Input))
                        .then_some(Cmd::Change(Change::Input(item.handle, item.mode)));
                f.row(' ', &item.name, "", cmd, item.active);
            }
            if rows.is_empty() {
                f.fault(Fault::Temporary);
            } else if self.bus.input.is_none() {
                f.hint(f.t("先在要输入文字的窗口点一下", "Select a text window first"));
            }
        } else {
            self.placeholder(f, Source::Input);
        }
        f.settings(
            f.t(
                "输入法和键盘设置…",
                crate::strings::text().keyboard_settings,
            ),
            "ms-settings:regionlanguage",
        );
    }

    pub(super) fn accessories_page(&self, f: &mut Frame) {
        let list = &self.accessories;
        let paired = self.bus.data.bluetooth.as_ref();
        let mut count = 0;
        if list.state == State::Ready {
            let shared_usb = list.devices.len() > 1
                && list
                    .devices
                    .iter()
                    .all(|d| d.usb && d.name.eq_ignore_ascii_case("Logitech HID++"));
            if shared_usb {
                f.section("Logitech  ·  USB");
            }
            for d in &list.devices {
                count += 1;
                let paired_device =
                    paired.and_then(|bt| bt.devices.iter().find(|b| b.container == d.id));
                let (g, label, settings) = match d.kind {
                    Kind::Keyboard => (
                        glyph::KEYBOARD,
                        f.t("键盘", "Keyboard"),
                        "ms-settings:typing",
                    ),
                    Kind::Mouse => (
                        glyph::MOUSE,
                        f.t("鼠标", "Mouse"),
                        "ms-settings:mousetouchpad",
                    ),
                    Kind::Headset => (glyph::HEADSET, f.t("耳机", "Headset"), "ms-settings:sound"),
                };
                let transport = if d.usb {
                    "USB"
                } else {
                    f.t("蓝牙", "Bluetooth")
                };
                let level = d.percent.map_or_else(
                    || f.t("电量未知", "Unknown").to_string(),
                    |v| format!("{v}%"),
                );
                // A receiver can report the same protocol name for both devices.
                let (title, mut detail) = if shared_usb {
                    (label, String::new())
                } else if d.name.eq_ignore_ascii_case("Logitech HID++") {
                    (label, format!("Logitech  ·  {transport}"))
                } else if d.name == label {
                    (label, transport.to_owned())
                } else {
                    (d.name.as_str(), format!("{label}  ·  {transport}"))
                };
                if let Some(state) = paired_device
                    .and_then(|v| v.battery_status.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !detail.is_empty() {
                        detail.push_str("  ·  ");
                    }
                    detail.push_str(state);
                }
                let p = f.palette;
                let y = f.y;
                let compact = detail.is_empty();
                let green = if p.strong {
                    p.fg
                } else if p.fg & 255 < 128 {
                    0xff007834
                } else {
                    0xff55df85
                };
                let note = if d.last_known {
                    Some((f.t("上次读数", "Last seen"), p.sub))
                } else if d.charging {
                    Some((f.t("充电中", "Charging"), green))
                } else {
                    None
                };
                if !compact && let Some((label, _)) = note {
                    detail.push_str("  ·  ");
                    detail.push_str(label);
                }
                let height = if compact { 40. } else { 50. };
                let top = y + if compact { 9. } else { 4. };
                f.hit(Rect::new(7., y, f.w - 14., height), Cmd::Open(settings), 8.);
                let disc = Rect::new(16., y + height / 2. - 16., 32., 32.);
                f.fill(disc, 16., p.on);
                f.icon(disc, g, 17, 0xffffffff);
                f.label(
                    Rect::new(59., top, f.w - if compact { 221. } else { 170. }, 22.),
                    title,
                    Font::strong(13),
                    p.fg,
                );
                if !compact {
                    f.label(
                        Rect::new(59., y + 24., f.w - 108., 20.),
                        detail,
                        Font::regular(12),
                        p.sub,
                    );
                } else if let Some((note, ink)) = note {
                    let start = if f.zh {
                        94.
                    } else {
                        match d.kind {
                            Kind::Mouse => 107.,
                            Kind::Keyboard => 123.,
                            Kind::Headset => 116.,
                        }
                    };
                    f.label(
                        Rect::new(start, top, f.w - 155. - start, 22.),
                        note,
                        Font::strong(if f.zh { 12 } else { 10 }),
                        ink,
                    );
                }
                if compact && let Some(percent) = d.percent {
                    let bar = Rect::new(f.w - 153., y + 18., 56., 4.);
                    f.fill(bar, 2., p.line);
                    if percent > 0 {
                        let width = (bar.w * f32::from(percent) / 100.).clamp(2., bar.w);
                        f.fill(
                            Rect::new(bar.x, bar.y, width, bar.h),
                            2.,
                            if d.charging {
                                green
                            } else if percent <= 15 {
                                0xffff634d
                            } else {
                                p.on
                            },
                        );
                    }
                }
                f.label(
                    Rect::new(f.w - 108., top, 62., 22.),
                    level,
                    Font::strong(13).end(),
                    if d.charging { green } else { p.fg },
                );
                f.icon(
                    Rect::new(f.w - 38., y + height / 2. - 12., 24., 24.),
                    '\u{e713}',
                    15,
                    p.sub,
                );
                f.y += height + 1.;
                if d.kind == Kind::Headset {
                    let now = if d.active_audio {
                        f.t("当前输出", "In use")
                    } else {
                        ""
                    };
                    f.row(
                        glyph::VOLUME[2],
                        f.t("声音", "Sound"),
                        now,
                        Some(Cmd::Push(Page::Sound)),
                        false,
                    );
                }
                if paired_device.is_some_and(|device| device.audio_action == Some(false))
                    && !self.bus.busy(Source::Bluetooth)
                {
                    f.row(
                        glyph::BLUETOOTH,
                        f.t("断开连接", "Disconnect"),
                        "",
                        Some(Cmd::Change(Change::Bluetooth(
                            super::bluetooth::Change::Audio(d.id.clone(), false),
                        ))),
                        false,
                    );
                }
            }
        }
        if count == 0 {
            match list.state {
                State::Ready => {
                    f.hint(f.t("未检测到已连接的外设", "No connected accessories detected"))
                }
                State::Loading => f.hint(f.t("正在读取外设…", "Loading accessories…")),
                State::Unavailable => f.fault(Fault::Temporary),
            }
        }
        f.divider();

        f.more(
            glyph::BLUETOOTH,
            f.t("蓝牙设备", "Bluetooth devices"),
            Cmd::Push(Page::Bluetooth),
        );
    }
}
