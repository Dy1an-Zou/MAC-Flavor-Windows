//! The top bar owns this list. Explorer and the application own the
//! actions. A live icon without an action provider is never impersonated.
use super::{Action, Command as Cmd, Flyout, Frame, Look, Page};
use crate::{
    gfx::menu_canvas::{Font, Rect},
    tray::{Arrange, Icon},
};

impl Flyout {
    pub(super) fn tray_page(&self, f: &mut Frame, look: &Look) {
        let editing = self.arrange;
        let icons = look.tray.all();
        let visible = |v: &Icon| {
            v.on_bar
                && look.widgets.layout.visible(Action::TrayIcon(v.id))
                && !self.collapsed.contains(&Action::TrayIcon(v.id))
        };
        let overflow = icons.iter().any(|v| !visible(v));
        let p = f.palette;
        let title = if editing {
            f.t("整理图标", "Organize icons")
        } else {
            f.t("菜单栏图标", "Menu bar icons")
        };
        let button = Rect::new(f.w - 73., f.y, 60., 30.);
        if !icons.is_empty() || editing {
            f.hit(button, Cmd::Organize, 8.);
            f.label(
                button,
                if editing {
                    f.t("完成", "Done")
                } else {
                    f.t("编辑", "Edit")
                },
                Font::strong(12).center(),
                p.blue,
            );
        }
        let back = !self.stack.is_empty();
        if back {
            f.button(Rect::new(7., f.y, 30., 30.), '\u{e76b}', Cmd::Back, 15);
        }
        let left = if back { 40. } else { 17. };
        f.label(
            Rect::new(left, f.y, f.w - 73. - left, 30.),
            title,
            Font::strong(15),
            p.fg,
        );
        f.y += 35.;
        if editing {
            f.hint(f.t(
                "用图钉切换显示位置，箭头调整顺序",
                "Pin to the bar or reorder with the arrows",
            ));
            for (i, icon) in icons.iter().enumerate() {
                self.tray_item(f, look, icon, i);
            }
            f.divider();
            f.row(
                '\u{e777}',
                f.t("恢复 Windows 排列", "Use Windows order"),
                "",
                Some(Cmd::Arrange(Arrange::Reset)),
                false,
            );
        } else {
            if !self.collapsed.is_empty() {
                let mut devices = false;
                for action in self.collapsed.iter().rev() {
                    let (icon, name, cmd) = match action {
                        Action::Widgets => ('\u{e8a9}', f.t("小组件", "Widgets"), Cmd::Widgets),
                        Action::TaskView => {
                            ('\u{e7c4}', f.t("任务视图", "Task view"), Cmd::TaskView)
                        }
                        Action::Accessory(_) if !devices => {
                            devices = true;
                            (
                                '\u{e772}',
                                f.t("外设", "Accessories"),
                                Cmd::Push(Page::Accessories),
                            )
                        }
                        Action::Search => {
                            ('\u{e721}', f.t("搜索", "Search"), Cmd::Push(Page::Search))
                        }
                        Action::Power => ('\u{e7e8}', f.t("电源", "Power"), Cmd::Push(Page::Power)),
                        Action::Display => (
                            '\u{e7f4}',
                            f.t("显示器", "Display"),
                            Cmd::Push(Page::Display),
                        ),
                        Action::Notifications => (
                            '\u{ea8f}',
                            f.t("通知", "Notifications"),
                            Cmd::Push(Page::Notifications),
                        ),
                        Action::Network => {
                            ('\u{e701}', f.t("网络", "Network"), Cmd::Push(Page::Network))
                        }
                        Action::Bluetooth => (
                            '\u{e702}',
                            f.t("蓝牙", "Bluetooth"),
                            Cmd::Push(Page::Bluetooth),
                        ),
                        Action::Sound => ('\u{e995}', f.t("声音", "Sound"), Cmd::Push(Page::Sound)),
                        Action::InputLanguage => {
                            ('\u{e765}', f.t("输入法", "Input"), Cmd::Push(Page::Input))
                        }
                        Action::Clock => (
                            '\u{e787}',
                            f.t("日历", "Calendar"),
                            Cmd::Push(Page::Calendar),
                        ),
                        Action::Camera | Action::Microphone => {
                            ('\u{e72e}', f.t("隐私", "Privacy"), Cmd::Push(Page::Privacy))
                        }
                        _ => continue,
                    };
                    f.more(icon, name, cmd);
                }
            }
            if icons.is_empty() && self.collapsed.is_empty() {
                f.hint(f.t("未检测到可用的托盘图标", "No notification icons detected"));
            }
            for pinned in [false, true] {
                if !icons.iter().any(|v| visible(v) == pinned) {
                    continue;
                }
                if pinned && overflow {
                    f.divider();
                }
                f.section(if pinned {
                    f.t("菜单栏", "In menu bar")
                } else {
                    f.t("已收纳", "In overflow")
                });
                for (i, icon) in icons
                    .iter()
                    .enumerate()
                    .filter(|(_, icon)| visible(icon) == pinned)
                {
                    self.tray_item(f, look, icon, i);
                }
            }
        }
        if editing || !overflow {
            f.row(
                '\u{e72c}',
                f.t("从 Windows 同步图标…", "Sync icons from Windows…"),
                "",
                Some(Cmd::SyncOverflow),
                false,
            );
            f.hint(f.t(
                "同步时会短暂展开系统托盘",
                "Sync briefly opens the Windows tray",
            ));
        }
        f.settings(
            f.t("系统托盘设置…", "System tray settings…"),
            "ms-settings:taskbar",
        );
    }
    fn tray_item(&self, f: &mut Frame, look: &Look, icon: &Icon, i: usize) {
        let p = f.palette;
        let y = f.y;
        let height = if self.arrange { 35. } else { 31. };
        let r = Rect::new(7., y, f.w - 14., height);
        if !self.arrange && icon.actionable {
            f.hit(r, Cmd::Tray(icon.id), 8.);
        }
        let art = Rect::new(16., y + (height - 19.) * 0.5, 19., 19.);
        if icon.plate[usize::from(look.light)] {
            f.fill(
                Rect::new(13., y + (height - 25.) * 0.5, 25., 25.),
                7.,
                if look.light { 0xff353941 } else { 0xffedeef3 },
            );
        }
        f.image(art, icon.image.clone());
        let end = if self.arrange { 108. } else { 16. };
        f.label(
            Rect::new(47., y, f.w - 47. - end, r.h),
            icon.name.lines().next().unwrap_or_default(),
            Font::regular(13),
            if icon.actionable { p.fg } else { p.sub },
        );
        if self.arrange && icon.actionable {
            if i > 0 {
                f.button(
                    Rect::new(f.w - 103., y + 3., 29., 29.),
                    '\u{e70e}',
                    Cmd::Arrange(Arrange::Move(icon.id, -1)),
                    12,
                );
            }
            if i + 1 < look.tray.all().len() {
                f.button(
                    Rect::new(f.w - 72., y + 3., 29., 29.),
                    '\u{e70d}',
                    Cmd::Arrange(Arrange::Move(icon.id, 1)),
                    12,
                );
            }
            let pin = Rect::new(f.w - 41., y + 3., 29., 29.);
            let op = if icon.on_bar {
                Arrange::Hide(icon.id)
            } else {
                Arrange::Pin(icon.id)
            };
            f.hit(pin, Cmd::Arrange(op), 8.);
            f.icon(
                pin,
                if icon.on_bar { '\u{e841}' } else { '\u{e718}' },
                15,
                if icon.on_bar { p.blue } else { p.fg },
            );
        }
        f.y += r.h;
    }
}
