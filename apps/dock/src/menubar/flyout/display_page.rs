use super::{
    Command as Cmd, Flyout, Look, Slider,
    display::{self, Projection},
    frame::Frame,
    native::{Change, Source},
};

pub(super) const SUN: char = '\u{e706}';
impl Flyout {
    pub(super) fn current_display(&self, look: &Look) -> Option<&display::Display> {
        let devices = self.bus.data.displays.as_ref()?;
        devices
            .iter()
            .find(|d| self.display_id.as_ref() == Some(&d.id))
            .or_else(|| devices.iter().find(|d| d.screen == look.screen))
    }
    pub(super) fn display(&self, f: &mut Frame, look: &Look) {
        if let Some(change) = &self.confirm {
            f.section(f.t("更改显示模式", "Change display mode"));
            f.hint(f.t(
                "屏幕可能暂时变黑，窗口位置可能改变。",
                "Screens may blank and windows may move.",
            ));
            f.row(
                '\u{e711}',
                f.t("取消", "Cancel"),
                "",
                Some(Cmd::Cancel),
                false,
            );
            f.row(
                '\u{e73e}',
                f.t("确认更改", "Apply change"),
                "",
                Some(Cmd::Change(Change::Display(change.clone()))),
                false,
            );
            return;
        }
        if let Some(displays) = self.bus.data.displays.as_ref() {
            let current = self.current_display(look);
            for d in displays {
                let selected = current.is_some_and(|v| v.id == d.id);
                f.row(
                    if d.internal { '\u{e7f8}' } else { '\u{e7f4}' },
                    &d.name,
                    "",
                    (!selected).then(|| Cmd::Display(d.id.clone())),
                    selected,
                );
            }
            if let Some(d) = current {
                f.divider();
                let rect = d.screen;
                let mut resolution =
                    format!("{} × {}", rect.right - rect.left, rect.bottom - rect.top);
                if d.hz > 0 {
                    resolution.push_str(&format!("    {} Hz", d.hz));
                }
                f.more(
                    '\u{e9a6}',
                    &resolution,
                    Cmd::Open("ms-settings:display-advanced"),
                );
                f.section(f.t("亮度", "Brightness"));
                if let Some(v) = d.brightness {
                    let key = Slider::Brightness(d.id.clone());
                    let value = self.preview(&key, v);
                    f.slider(key, value, false, SUN, None);
                } else if d.internal {
                    f.hint(f.t(
                        "此内屏未提供可调背光",
                        "Backlight unavailable on this panel",
                    ));
                } else {
                    f.hint(f.t(
                        "外接屏未提供可用的 DDC/CI 亮度控制",
                        "DDC/CI brightness unavailable",
                    ));
                }
                if let Some(on) = d.hdr
                    && d.can_hdr
                {
                    f.toggle(
                        '\u{e7f4}',
                        "HDR",
                        on,
                        Cmd::Confirm(display::Change::Hdr(d.id.clone(), !on)),
                    );
                } else {
                    f.row(
                        '\u{e7f4}',
                        "HDR",
                        self.setting_state(f, d.hdr),
                        Some(Cmd::Open("ms-settings:display")),
                        false,
                    );
                }
            }
        } else {
            self.placeholder(f, Source::Display);
        }
        f.row(
            '\u{e708}',
            f.t("夜间模式", "Night light"),
            f.t("设置…", "Settings…"),
            Some(Cmd::Open("ms-settings:nightlight")),
            false,
        );
        f.divider();
        f.section(f.t("投影", "Projection"));
        for (mode, name) in [
            (Projection::Local, f.t("仅电脑屏幕", "PC screen only")),
            (Projection::Clone, f.t("复制", "Duplicate")),
            (Projection::Extend, f.t("扩展", "Extend")),
            (
                Projection::External,
                f.t("仅第二屏幕", "Second screen only"),
            ),
        ] {
            f.row(
                '\u{e7f4}',
                name,
                "",
                Some(Cmd::Confirm(display::Change::Projection(mode))),
                false,
            );
        }
        f.settings(f.t("显示设置…", "Display settings…"), "ms-settings:display");
    }
}
