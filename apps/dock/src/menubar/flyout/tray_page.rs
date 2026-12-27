//! One dropdown, two independently scrolling lists. Only a completed drop
//! changes the user's Muelle preferences. Explorer still owns each action.
use super::{Action, Command as Cmd, Flyout, Frame, Look, Page};
use crate::{
    gfx::menu_canvas::{Canvas, Font, Rect},
    tray::{Arrange, Icon, Slot},
};
use muelle_shell::icons::IconImage;
use std::sync::Arc;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
        SetWindowPos,
    },
};

const ROW: f32 = 31.;
const SECTION: f32 = 29.;

impl Flyout {
    pub(super) fn tray_page(&self, f: &mut Frame, look: &Look, limit: f32) {
        let icons = look.tray.all();
        f.header(
            f.t("菜单栏图标", "Menu bar icons"),
            !self.stack.is_empty(),
            Some(('\u{e712}', Cmd::TrayTools)),
        );
        if self.tray_tools || icons.is_empty() {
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
            if !icons.is_empty() {
                f.row(
                    '\u{e777}',
                    f.t("恢复 Windows 排列", "Use Windows order"),
                    "",
                    Some(Cmd::Arrange(Arrange::Reset)),
                    false,
                );
            }
        }
        if icons.is_empty() {
            self.collapsed_rows(f);
            if self.collapsed.is_empty() {
                f.hint(f.t("未检测到可用的托盘图标", "No notification icons detected"));
            }
        } else {
            // Count the headers, separator, settings row and bottom padding
            // before allocating whole rows. Keep both drop zones reachable.
            let chrome = SECTION * 2. + 11. + 11. + 32. + 8.;
            let slots = ((limit - f.y - chrome) / ROW).floor().clamp(2., 9.) as usize;
            let pinned = look.tray.icons().len().clamp(1, 4).min((slots / 2).max(1));
            for (index, count) in [slots - pinned, pinned].into_iter().enumerate() {
                let on_bar = index == 1;
                if on_bar {
                    f.divider();
                }
                f.section(if on_bar {
                    f.t("菜单栏", "In menu bar")
                } else {
                    f.t("已收纳", "In overflow")
                });
                let offset = self.frame.panes.get(index).map_or(0., |p| p.offset);
                f.pane(ROW * count as f32, offset, |f| {
                    if !on_bar {
                        self.collapsed_rows(f);
                    }
                    let top = f.y;
                    // A narrow monitor can temporarily collapse a pinned item.
                    // Its stored group must not change with the available width.
                    for icon in icons.iter().filter(|v| v.on_bar == on_bar) {
                        tray_item(f, look, icon);
                    }
                    if f.y == top {
                        let label = if on_bar {
                            f.t("拖到这里，常驻菜单栏", "Drag here to pin")
                        } else {
                            f.t("拖到这里收纳", "Drag here to hide")
                        };
                        f.label(
                            Rect::new(17., f.y, f.w - 34., ROW),
                            label,
                            Font::regular(12),
                            f.palette.sub,
                        );
                        f.y += ROW;
                    }
                });
            }
        }
        f.settings(
            f.t("系统托盘设置…", "System tray settings…"),
            "ms-settings:taskbar",
        );
    }

    fn collapsed_rows(&self, f: &mut Frame) {
        let mut devices = false;
        for action in self.collapsed.iter().rev() {
            let (icon, name, cmd) = match action {
                Action::Widgets => ('\u{e8a9}', f.t("小组件", "Widgets"), Cmd::Widgets),
                Action::TaskView => ('\u{e7c4}', f.t("任务视图", "Task view"), Cmd::TaskView),
                Action::Accessory(_) if !devices => {
                    devices = true;
                    (
                        '\u{e772}',
                        f.t("外设", "Accessories"),
                        Cmd::Push(Page::Accessories),
                    )
                }
                Action::Search => ('\u{e721}', f.t("搜索", "Search"), Cmd::Push(Page::Search)),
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
                Action::Network => ('\u{e701}', f.t("网络", "Network"), Cmd::Push(Page::Network)),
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
}

fn tray_item(f: &mut Frame, look: &Look, icon: &Icon) {
    let p = f.palette;
    let y = f.y;
    let r = Rect::new(7., y, f.w - 17., ROW);
    if icon.actionable {
        f.hit(r, Cmd::Tray(icon.id), 8.);
    }
    let art = Rect::new(16., y + (ROW - 19.) * 0.5, 19., 19.);
    if icon.plate[usize::from(look.light)] {
        f.fill(
            Rect::new(13., y + (ROW - 25.) * 0.5, 25., 25.),
            7.,
            if look.light { 0xff353941 } else { 0xffedeef3 },
        );
    }
    f.image(art, icon.image.clone());
    f.label(
        Rect::new(47., y, f.w - 65., ROW),
        icon.name.lines().next().unwrap_or_default(),
        Font::regular(13),
        if icon.actionable { p.fg } else { p.sub },
    );
    f.y += ROW;
}

pub(super) struct TrayDrag {
    id: u64,
    from_bar: bool,
    image: Arc<IconImage>,
    origin: (f32, f32),
    threshold: (f32, f32),
    // No cursor until the system drag distance is reached. Once crossed it
    // stays a drag even if the pointer returns to the original row.
    pub cursor: Option<(f32, f32)>,
}
impl TrayDrag {
    pub fn begin(icon: &Icon, origin: (f32, f32)) -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXDRAG, SM_CYDRAG};
        // SAFETY: read-only Windows drag metrics in the bar's physical pixels.
        let threshold = unsafe {
            (
                GetSystemMetrics(SM_CXDRAG).max(1) as f32,
                GetSystemMetrics(SM_CYDRAG).max(1) as f32,
            )
        };
        Self {
            id: icon.id,
            from_bar: icon.on_bar,
            image: icon.image.clone(),
            origin,
            threshold,
            cursor: None,
        }
    }
    pub fn moved(&mut self, point: (f32, f32), local: (f32, f32)) -> bool {
        if self.cursor.is_some()
            || (point.0 - self.origin.0).abs() >= self.threshold.0
            || (point.1 - self.origin.1).abs() >= self.threshold.1
        {
            self.cursor = Some(local);
            return true;
        }
        false
    }
}

impl Frame {
    fn tray_group(&self, y: f32) -> Option<usize> {
        let y = y + self.scroll;
        self.panes
            .iter()
            .position(|p| y >= p.top - SECTION && y < p.bottom() + 4.)
    }

    pub fn tray_wheel(&mut self, y: f32, delta: i16) -> bool {
        let index = self
            .tray_group(y)
            .filter(|&i| self.panes[i].max() > 0.)
            .or_else(|| self.panes.iter().position(|p| p.max() > 0.));
        let Some(i) = index else { return false };
        self.panes[i].scroll(-f32::from(delta) * (2. * ROW / 120.))
    }

    // Called by the existing pointer check, never by the mouse-move rate.
    pub fn tray_edge_scroll(&mut self, (x, y): (f32, f32)) -> bool {
        let Some(i) = self.tray_group(y) else {
            return false;
        };
        let y = y + self.scroll;
        let p = &mut self.panes[i];
        if x < 5. || x >= self.w - 5. || y < p.top || y >= p.bottom() {
            return false;
        }
        let inset = (p.height * 0.22).min(16.);
        if y < p.top + inset {
            p.scroll(-ROW)
        } else if y >= p.bottom() - inset {
            p.scroll(ROW)
        } else {
            false
        }
    }

    // Header = first slot, row halves = before/after, blank group = first pin.
    // Resolve in content coordinates, then project the guide back into the clip.
    fn tray_target(&self, drag: &TrayDrag) -> Option<(Arrange, f32)> {
        let (x, y) = drag.cursor?;
        if x < 4. || x >= self.w - 4. || y < 0. || y >= self.h {
            return None;
        }
        let i = self.tray_group(y)?;
        let pane = &self.panes[i];
        let source = self.panes.get(usize::from(drag.from_bar))?;
        if !self.hits[source.hits.clone()]
            .iter()
            .any(|h| h.command == Cmd::Tray(drag.id))
        {
            return None;
        }
        let screen = y + self.scroll;
        let point = screen + pane.offset;
        let mut slot = Slot::Empty;
        let mut line = pane.top;
        for hit in &self.hits[pane.hits.clone()] {
            let Cmd::Tray(id) = hit.command else {
                if screen >= pane.top && hit.rect.contains(x, point) {
                    return None;
                }
                continue;
            };
            if screen < pane.top || point < hit.rect.y + hit.rect.h * 0.5 {
                slot = Slot::Before(id);
                line = hit.rect.y - pane.offset;
                break;
            }
            slot = Slot::After(id);
            line = hit.rect.y + hit.rect.h - pane.offset;
            if point < hit.rect.y + hit.rect.h {
                break;
            }
        }
        if matches!(slot, Slot::Before(v) | Slot::After(v) if v == drag.id) {
            return None;
        }
        let op = Arrange::Place {
            id: drag.id,
            from_bar: drag.from_bar,
            to_bar: i == 1,
            at: slot,
        };
        Some((op, line.clamp(pane.top, pane.bottom()) - self.scroll))
    }

    pub fn tray_drop(&self, drag: &TrayDrag) -> Option<Cmd> {
        self.tray_target(drag).map(|(op, _)| Cmd::Arrange(op))
    }

    pub fn paint_tray_drag(&self, c: &mut Canvas<'_>, drag: &TrayDrag) -> anyhow::Result<()> {
        let Some((x, y)) = drag.cursor else {
            return Ok(());
        };
        let p = self.palette;
        if let Some((_, line)) = self.tray_target(drag) {
            c.round(Rect::new(14., line - 1., self.w - 27., 2.), 1., p.blue);
            c.round(Rect::new(11., line - 3., 6., 6.), 3., p.blue);
        }
        if x >= 0. && x < self.w && y >= 0. && y < self.h {
            let art = Rect::new(
                (x + 10.).min(self.w - 35.),
                (y - 12.).clamp(7., (self.h - 31.).max(7.)),
                24.,
                24.,
            );
            c.round(art.inset(-4.), 8., p.base);
            c.shape(art.inset(-4.), 8., p.rim, 1.);
            c.image(art, &drag.image)?;
        }
        Ok(())
    }
}

// The app which owns a tray icon is allowed to take the foreground to run
// TrackPopupMenu. WM_ACTIVATE may arrive before that menu is even created.
// Remember the handoff on this flyout only. No focus grab or delayed reopen.
pub(super) struct ContextMenu {
    requested: std::time::Instant,
    owner: Option<isize>,
    // The bar and its whole dropdown share this window. An app can use a
    // regular popup instead of TrackPopupMenu, so yield before invoking UIA.
    host: Option<HWND>,
    native_seen: bool,
}

fn order_bar(host: HWND, after: HWND) -> windows::core::Result<()> {
    // SAFETY: Only the bar on this UI thread is moved in the Z order. Neither
    // the foreground window nor the app's popup is activated or repositioned.
    unsafe {
        SetWindowPos(
            host,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
        )
    }
}

impl Drop for ContextMenu {
    fn drop(&mut self) {
        // MenuBar::drop releases its flyout before destroying the HWND.
        // A failed dispatch, next press, page switch and dismissal all end here.
        if let Some(host) = self.host {
            let _ = order_bar(host, HWND_TOPMOST);
        }
    }
}

impl ContextMenu {
    pub fn new() -> Self {
        Self {
            requested: std::time::Instant::now(),
            owner: None,
            host: None,
            native_seen: false,
        }
    }

    fn begin(&mut self, host: HWND) -> windows::core::Result<()> {
        if self.host.is_none() {
            order_bar(host, HWND_NOTOPMOST)?;
            self.host = Some(host);
        }
        self.requested = std::time::Instant::now();
        self.owner = None;
        self.native_seen = false;
        Ok(())
    }

    // A native menu has a reliable end signal. Custom popups do not, so
    // never use a timeout to raise the dropdown over an app still being read.
    pub(super) fn observe_native(&mut self, open: Option<bool>) {
        match open {
            Some(true) => self.native_seen = true,
            Some(false) if self.native_seen => {
                if let Some(host) = self.host
                    && order_bar(host, HWND_TOPMOST).is_ok()
                {
                    self.host = None;
                }
            }
            _ => {}
        }
    }

    pub(super) fn accepts(&mut self, foreground: isize, previous: isize, native: bool) -> bool {
        if foreground == 0 || foreground == previous || self.owner == Some(foreground) {
            return true;
        }
        if native
            || self.owner.is_none() && self.requested.elapsed() < std::time::Duration::from_secs(2)
        {
            self.owner = Some(foreground);
            return true;
        }
        false
    }
}

fn native_menu_state() -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GUI_INMENUMODE, GUI_POPUPMENUMODE, GUITHREADINFO, GetGUIThreadInfo,
    };
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: 0 selects the foreground thread. No remote window is messaged.
    unsafe {
        GetGUIThreadInfo(0, &mut gui).ok()?;
    }
    Some(
        gui.flags.contains(GUI_INMENUMODE)
            || gui.flags.contains(GUI_POPUPMENUMODE)
            || !gui.hwndMenuOwner.is_invalid(),
    )
}

impl Flyout {
    pub(super) fn begin_tray_menu(&mut self, host: HWND) -> windows::core::Result<()> {
        self.switch_to = None;
        // Reuse a pending handoff on a second right click. Dropping the old
        // guard after a new one had started would raise the bar again.
        self.tray_context
            .get_or_insert_with(ContextMenu::new)
            .begin(host)
    }

    pub(in crate::menubar) fn yielding_to_tray_menu(&self) -> bool {
        self.page == Page::Tray && self.tray_context.as_ref().is_some_and(|c| c.host.is_some())
    }

    pub(super) fn check_tray_menu_layer(&mut self) {
        if let Some(context) = &mut self.tray_context
            && context.host.is_some()
        {
            context.observe_native(native_menu_state());
        }
    }

    pub(in crate::menubar) fn tray_handoff(&mut self, foreground: isize) -> bool {
        if self.page != Page::Tray {
            return false;
        }
        let Some(context) = &mut self.tray_context else {
            return false;
        };
        let native = context.owner != Some(foreground) && native_menu_state() == Some(true);
        context.accepts(foreground, self.foreground, native)
    }
    pub(in crate::menubar) fn tray_popup_open(&self) -> bool {
        self.page == Page::Tray && self.tray_context.is_some() && native_menu_state() == Some(true)
    }
}

impl Flyout {
    pub(super) fn tray_page_key(&mut self, down: bool) {
        let parts = &self.frame.panes;
        let index = self
            .ui
            .focus
            .and_then(|n| parts.iter().position(|p| p.hits.contains(&n)))
            .or_else(|| parts.iter().position(|p| p.max() > 0.))
            .unwrap_or(0);
        let pane = &mut self.frame.panes[index];
        let distance = (pane.height - ROW).max(ROW) * if down { 1. } else { -1. };
        if !pane.scroll(distance) {
            self.ui.focus = if down {
                pane.hits.clone().next_back()
            } else {
                pane.hits.clone().next()
            };
            self.step(if down { 1 } else { -1 });
            return;
        }
        self.ui.hover = None;
        self.ui.focus = pane
            .hits
            .clone()
            .find(|&i| self.frame.hits[i].rect.y >= pane.top + pane.offset);
    }
    pub(super) fn tray_key_move(&self, key: u16) -> Option<Arrange> {
        let index = self.ui.focus?;
        let Cmd::Tray(id) = self.frame.hits.get(index)?.command else {
            return None;
        };
        let panes = &self.frame.panes;
        let src = panes.iter().position(|p| p.hits.contains(&index))?;
        let dst = match key {
            0x25 if src == 1 => 0,
            0x27 if src == 0 => 1,
            0x26 | 0x28 => src,
            _ => return None,
        };
        let mut rows = panes[dst]
            .hits
            .clone()
            .filter_map(|i| match self.frame.hits[i].command {
                Cmd::Tray(other) => Some((i, other)),
                _ => None,
            });
        let at = if dst != src {
            rows.next_back()
                .map_or(Slot::Empty, |(_, v)| Slot::After(v))
        } else if key == 0x26 {
            Slot::Before(rows.rev().find(|(i, _)| *i < index)?.1)
        } else {
            Slot::After(rows.find(|(i, _)| *i > index)?.1)
        };
        Some(Arrange::Place {
            id,
            from_bar: src == 1,
            to_bar: dst == 1,
            at,
        })
    }
}
