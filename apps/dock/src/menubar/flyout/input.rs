//! Gestures and keyboard navigation use the same hit list. Windows keeps
//! delivering the gesture to the originating bar until release or cancel.
use super::super::{VolumeTrack, controls::primary_button_pressed};
use super::{
    Action, Command as Cmd, Flyout, Gfx, HOVER, MenuBar, Motion, Page, Slider, audio, display,
    frame::Interaction,
    native::{Change, Fault, Source},
};
use anyhow::Result;
use muelle_shell::launcher;
use std::time::{Duration, Instant};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{GetCapture, GetKeyState, ReleaseCapture, SetCapture},
    WindowsAndMessaging::{GetForegroundWindow, KillTimer, SetTimer},
};

impl Flyout {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
    pub(super) fn at(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = self.point(x, y);
        self.frame.at(x, y)
    }
    pub(super) fn begin_press(&mut self, look: Option<&super::Look>, x: f32, y: f32) {
        self.transient = false;
        self.switch_to = None;
        self.ui.focus = None;
        self.ui.press = self.at(x, y);
        self.pressed = self.ui.press.and_then(|i| self.frame.hits.get(i)).cloned();
        if self.tray_context.take().is_some() {
            // A dismissed app menu can leave its owner in front. The next
            // click starts a new gesture without taking focus from that app.
            self.foreground = unsafe { GetForegroundWindow().0 as isize };
        }
        self.ui.tray_drag = match self.pressed.as_ref().map(|h| &h.command) {
            Some(Cmd::Tray(id)) => look
                .and_then(|look| look.tray.all().iter().find(|v| v.id == *id && v.actionable))
                .map(|v| super::tray_page::TrayDrag::begin(v, (x, y))),
            _ => None,
        };
        self.drag = self.pressed.clone().filter(|hit| hit.slider.is_some());
    }

    pub(super) fn finish_press(&mut self, point: Option<(f32, f32)>) -> Option<Cmd> {
        let down = self.pressed.take();
        let tray_drag = self.ui.tray_drag.take();
        self.ui.press = None;
        let (x, y) = point?;
        if let Some(mut row) = tray_drag
            && row.moved((x, y), self.point(x, y))
        {
            // A cancelled drop must never fall through to the icon's default action.
            self.ui.hover = None;
            return self.frame.tray_drop(&row);
        }
        let up = self.frame.hits.get(self.at(x, y)?)?;
        (down?.command == up.command).then(|| up.command.clone())
    }
    fn schedule(&mut self, change: Change) {
        let detail = self.detail(change.source());
        self.feedback = None;
        self.pending = Some(change.clone());
        if let Err(error) = self.bus.apply(change, detail) {
            self.pending = None;
            self.feedback = Some(error);
        }
    }
    pub(super) fn step(&mut self, by: isize) {
        let n = self.frame.hits.len();
        if n == 0 {
            return;
        }
        let index = self.ui.focus.map_or(if by > 0 { 0 } else { n - 1 }, |i| {
            (i as isize + by).rem_euclid(n as isize) as usize
        });
        self.ui.focus = Some(index);
        self.ui.hover = None;
        self.frame.reveal(index);
    }
}

/// Top strip only. The popup and all displays share the tray worker and
/// stable IDs. A hover changes only the insertion mark, never preferences.
pub(in crate::menubar) struct BarTrayDrag {
    id: u64,
    start: f32,
    threshold: f32,
    crossed: bool,
    pub(in crate::menubar) target: Option<crate::tray::Slot>,
}

impl BarTrayDrag {
    fn new(id: u64, start: f32, threshold: f32) -> Self {
        Self {
            id,
            start,
            threshold,
            crossed: false,
            target: None,
        }
    }

    // Hit zones are laid out right to left and include only visible icons.
    fn update(&mut self, zones: &[(f32, f32, Action)], x: f32, inside: bool) -> bool {
        use crate::tray::Slot;
        self.crossed |= !inside || (x - self.start).abs() > self.threshold;
        if !self.crossed {
            return false;
        }
        let mut next = None;
        if inside && zones.iter().any(|z| z.2 == Action::TrayIcon(self.id)) {
            for &(left, right, action) in zones.iter().rev() {
                let Action::TrayIcon(other) = action else {
                    continue;
                };
                if other == self.id {
                    continue;
                }
                if x < (left + right) * 0.5 {
                    next = Some(Slot::Before(other));
                    break;
                }
                next = Some(Slot::After(other));
            }
        }
        let changed = self.target != next;
        self.target = next;
        changed
    }

    fn commit(&self, captured: bool, inside: bool) -> Option<crate::tray::Arrange> {
        if !captured || !inside || !self.crossed {
            return None;
        }
        Some(crate::tray::Arrange::Place {
            id: self.id,
            from_bar: true,
            to_bar: true,
            at: self.target?,
        })
    }
}

#[cfg(test)]
mod bar_drag_tests {
    use super::{Action, BarTrayDrag};
    use crate::tray::{Arrange, Slot};
    #[test]
    fn tray_bar_drag_uses_visible_neighbors_and_cancel_never_clicks_or_saves() {
        let zones = [
            (60., 80., Action::Sound),
            (40., 60., Action::TrayIcon(3)),
            (20., 40., Action::TrayIcon(2)),
            (0., 20., Action::TrayIcon(1)),
        ];
        let mut drag = BarTrayDrag::new(2, 30., 4.);
        assert!(!drag.update(&zones, 34., true));
        assert!(!drag.crossed);
        assert!(drag.commit(true, true).is_none());
        assert!(drag.update(&zones, 1., true));
        assert_eq!(drag.target, Some(Slot::Before(1)));
        assert!(!drag.update(&zones, 2., true));
        assert!(drag.update(&zones, 56., true));
        assert_eq!(
            drag.commit(true, true),
            Some(Arrange::Place {
                id: 2,
                from_bar: true,
                to_bar: true,
                at: Slot::After(3),
            })
        );
        assert!(drag.commit(false, true).is_none());
        assert!(drag.commit(true, false).is_none());
        assert!(drag.update(&zones, 30., false));
        assert!(drag.crossed && drag.commit(true, true).is_none());
        drag.update(&zones[..2], 55., true);
        assert!(drag.commit(true, true).is_none());
    }
}

/// A bare button-up is not a click. In particular it may belong to a
/// cancelled tray drag or land on a different icon after a layout refresh.
fn committed_tray_click(
    pressed: Option<Action>,
    released: Option<Action>,
    captured: bool,
) -> Option<u64> {
    match (pressed, released) {
        (Some(Action::TrayIcon(a)), Some(Action::TrayIcon(b))) if captured && a == b => Some(a),
        _ => None,
    }
}

#[test]
fn tray_click_requires_the_same_live_press_and_icon() {
    let a = Some(Action::TrayIcon(7));
    let b = Some(Action::TrayIcon(8));
    assert_eq!(committed_tray_click(None, b, false), None);
    assert_eq!(committed_tray_click(a, b, true), None);
    assert_eq!(committed_tray_click(a, None, true), None);
    assert_eq!(committed_tray_click(a, a, false), None);
    assert_eq!(committed_tray_click(a, a, true), Some(7));
}

impl MenuBar {
    fn redraw_press(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(look) = self.look.clone() {
            self.build(gfx, &look)?;
        }
        Ok(())
    }
    pub fn press_status(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        // Keep the release inert even if the pending badge becomes ready or
        // disappears between down and up. No capture or activation is needed.
        self.pending_input_press = !self.input_ready()
            && self.raw_status_at(x, y) == Some(Action::InputLanguage);
        if self.pending_input_press {
            return Ok(true);
        }
        if let Some(a) = self.status_at(x, y)
            && (matches!(a, Action::TrayIcon(_)) || Page::from_button(a).is_some())
            && !(a == Action::Clock && self.clock_target.is_some())
            && !self.holds_notice()
        {
            self.status_pressed = Some(a);
            self.bar_tray_drag = match a {
                Action::TrayIcon(id) => {
                    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXDRAG};
                    // SAFETY: Read-only; only queried on press.
                    let reach = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(1) as f32;
                    Some(BarTrayDrag::new(id, x, reach))
                }
                _ => None,
            };
            self.cancel_island_hover();
            if let Some(f) = &mut self.flyout {
                f.switch_to = None;
            }
            unsafe {
                SetCapture(self.hwnd);
            }
            self.redraw_press(gfx)?;
            return Ok(true);
        }
        if y < (self.bounds.bottom - self.bounds.top) as f32 {
            return Ok(false);
        }
        if self.panel_exit.is_some() {
            return Ok(self.flyout.is_some());
        }
        let Some(f) = &mut self.flyout else {
            return Ok(false);
        };
        f.begin_press(self.look.as_ref(), x, y);
        // SAFETY: capture is paired with release_status/drop_status. It is
        // released before opening a system settings target.
        unsafe {
            SetCapture(self.hwnd);
        }
        if f.drag.is_some() {
            self.drag_status(gfx, x, y, false)?;
        } else {
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    pub fn release_status(&mut self, gfx: &Gfx, point: Option<(f32, f32)>) -> Result<bool> {
        if std::mem::take(&mut self.pending_input_press) {
            return Ok(true);
        }
        if let Some(pressed) = self.status_pressed.take() {
            let tray_drag = self.bar_tray_drag.take();
            // SAFETY: Only release our own capture, before forwarding a click.
            let captured = unsafe { GetCapture() == self.hwnd };
            if captured {
                let _ = unsafe { ReleaseCapture() };
            }
            let released = point.and_then(|(x, y)| self.status_at(x, y));
            if matches!(pressed, Action::TrayIcon(_)) {
                if let Some(drag) = tray_drag.filter(|drag| drag.crossed) {
                    let inside = point.is_some_and(|(x, y)| self.inside_tray_strip(x, y));
                    if let Some(op) = drag.commit(captured, inside)
                        && !self.tray.as_ref().is_some_and(|watch| watch.arrange(op))
                    {
                        self.tray_action_failed(gfx)?;
                    }
                } else if let Some(id) = committed_tray_click(Some(pressed), released, captured) {
                    self.dismiss_island(gfx)?;
                    if let Some(tray) = &self.tray {
                        tray.invoke(id, false);
                    }
                }
                self.redraw_press(gfx)?;
            } else if released == Some(pressed) {
                self.show_status(gfx, pressed, true)?;
                if pressed == Action::Notifications {
                    self.mark_notifications_seen(gfx)?;
                }
            } else {
                self.redraw_press(gfx)?;
            }
            return Ok(true);
        }
        let Some(f) = &mut self.flyout else {
            return Ok(false);
        };
        if f.pressed.is_none() && f.drag.is_none() && f.ui.press.is_none() {
            if unsafe { GetCapture() } == self.hwnd && point.is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                return Ok(true);
            }
            return Ok(false);
        }
        let drag = f.drag.is_some();
        let cmd = f.finish_press(point);
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if drag {
            if let Some((x, y)) = point {
                self.drag_status(gfx, x, y, true)?;
            }
            if let Some(f) = &mut self.flyout {
                f.drag = None;
                if f.pending.is_none() {
                    f.ui.slide = None;
                }
            }
            self.volume_target = None;
            self.status_repaint(gfx, true)?;
        } else if let Some(command) = cmd {
            self.status_command(gfx, command)?;
        } else {
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    fn drag_status(&mut self, gfx: &Gfx, x: f32, y: f32, flush: bool) -> Result<()> {
        let Some(f) = &self.flyout else {
            return Ok(());
        };
        let Some(hit) = &f.drag else {
            return Ok(());
        };
        let (local_x, local_y) = f.point(x, y);
        let Some(value) = hit.level(local_x, local_y + f.frame.scroll) else {
            return Ok(());
        };
        if let Cmd::Slide(key) = &hit.command {
            let unchanged =
                f.ui.slide
                    .as_ref()
                    .is_some_and(|(k, v)| k == key && *v == value);
            if !unchanged || flush {
                self.status_level(gfx, key.clone(), value, flush)?;
            }
        }
        Ok(())
    }
    fn status_level(&mut self, gfx: &Gfx, key: Slider, v: u8, flush: bool) -> Result<()> {
        let Some(f) = &mut self.flyout else {
            return Ok(());
        };
        f.ui.slide = Some((key.clone(), v));
        match key {
            Slider::Master => {
                self.queue_volume(
                    VolumeTrack {
                        start: 0.,
                        end: 100.,
                        horizontal: true,
                        across: 0.,
                    },
                    f32::from(v),
                    0.,
                );
                if flush {
                    if self.flush_volume().is_err()
                        && let Some(f) = &mut self.flyout
                    {
                        f.feedback = Some(Fault::Failed);
                    }
                    self.volume_target = None;
                    if let Some(f) = &mut self.flyout {
                        f.ui.slide = None;
                    }
                    if let Some(audio) = &mut self.audio {
                        let reading = audio.volume();
                        self.apply_volume_reading(gfx, reading)?;
                    }
                }
            }
            Slider::Input(id) => f.schedule(Change::Audio(audio::Change::Input(id, v))),
            Slider::Session(id) => f.schedule(Change::Audio(audio::Change::Session(id, v))),
            Slider::Brightness(id) => {
                f.schedule(Change::Display(display::Change::Brightness(id, v)))
            }
        }
        self.status_repaint(gfx, true)
    }
    pub(in crate::menubar) fn status_wheel(
        &mut self,
        gfx: &Gfx,
        x: f32,
        y: f32,
        delta: i16,
    ) -> Result<bool> {
        let Some(f) = &mut self.flyout else {
            return Ok(false);
        };
        if y < (self.bounds.bottom - self.bounds.top) as f32 {
            return Ok(false);
        }
        if let Some(hit) = f.at(x, y).and_then(|i| f.frame.hits.get(i))
            && let (Cmd::Slide(slider), Some((_, current))) = (&hit.command, hit.slider)
        {
            let value = f.preview(slider, current);
            let amount = if delta.abs_diff(0) >= 120 {
                i32::from(delta) / 60
            } else {
                i32::from(delta.signum())
            };
            let slider = slider.clone();
            return self
                .status_level(
                    gfx,
                    slider,
                    (i32::from(value) + amount).clamp(0, 100) as u8,
                    true,
                )
                .map(|()| true);
        }
        let local = f.point(x, y);
        if f.page == Page::Tray
            && (local.0 < 0. || local.0 >= f.frame.w || local.1 < 0. || local.1 >= f.frame.h)
        {
            return Ok(false);
        }
        if f.page == Page::Tray && f.frame.tray_wheel(local.1, delta) {
            f.ui.focus = None;
            f.ui.hover = if let Some(row) = &mut f.ui.tray_drag {
                // Wheel movement underneath a pressed row is also a drag.
                row.cursor = Some(local);
                None
            } else {
                f.at(x, y)
            };
            self.status_repaint(gfx, false)?;
            return Ok(true);
        }
        let was = f.frame.scroll;
        f.frame.scroll = (was - f32::from(delta) / 120. * 42.).clamp(0., f.frame.max_scroll());
        if was != f.frame.scroll {
            f.ui.hover = f.at(x, y);
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    fn inside_tray_strip(&self, x: f32, y: f32) -> bool {
        x >= 0.
            && x < (self.bounds.right - self.bounds.left) as f32
            && y >= 0.
            && y < (self.bounds.bottom - self.bounds.top) as f32
    }
    pub(in crate::menubar) fn status_move(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if self.status_pressed.is_some() {
            let inside = self.inside_tray_strip(x, y);
            if let Some(drag) = &mut self.bar_tray_drag
                && drag.update(&self.zones, x, inside)
            {
                self.redraw_press(gfx)?;
            }
            return Ok(true);
        }
        let action = self.status_at(x, y);
        let Some(f) = &mut self.flyout else {
            return Ok(false);
        };
        if self.panel_exit.is_some() {
            return Ok(true);
        }
        if f.drag.is_some() {
            self.drag_status(gfx, x, y, false)?;
            return Ok(true);
        }
        let local = f.point(x, y);
        if let Some(row) = &mut f.ui.tray_drag {
            if row.moved((x, y), local) {
                f.ui.hover = None;
                self.status_repaint(gfx, false)?;
            }
            return Ok(true);
        }
        let hovered = f.at(x, y);
        let changed = hovered != f.ui.hover;
        if changed {
            f.ui.hover = hovered;
            f.ui.focus = None;
        } else if f.switch_to.map(|v| v.0) == action && action.is_none() {
            return Ok(true);
        }
        // A short dwell on another top-level command avoids accidentally
        // switching while crossing the gap to the menu. Child pages stay put.
        let dest = action.filter(|a| {
            !(*a == Action::Clock && self.clock_target.is_some())
                && *a != f.owner
                && !f.transient
                && f.stack.is_empty()
                && f.pressed.is_none()
                && *a != Action::Search
                && !matches!(f.page, Page::Center | Page::Search)
                && Page::from_button(*a).is_some()
        });
        if f.switch_to.map(|v| v.0) != dest {
            f.switch_to = dest.map(|a| (a, Instant::now() + Duration::from_millis(88)));
            unsafe {
                let _ = KillTimer(Some(self.hwnd), HOVER);
                if dest.is_some() {
                    SetTimer(Some(self.hwnd), HOVER, 90, None);
                }
            }
        }
        if changed {
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    pub(in crate::menubar) fn check_status_pointer(
        &mut self,
        gfx: &Gfx,
        x: f32,
        y: f32,
    ) -> Result<bool> {
        let Some(f) = &mut self.flyout else {
            return Ok(false);
        };
        if self.panel_exit.is_some() {
            return Ok(true);
        }
        f.check_tray_menu_layer();
        if let Some(row) = &f.ui.tray_drag {
            // Only a delivered button-up commits. Polling or losing capture
            // may cancel the drag, never commit it over an unrelated window.
            if unsafe { GetCapture() } != self.hwnd {
                self.release_status(gfx, None)?;
            } else if primary_button_pressed()
                && let Some(cursor) = row.cursor
                && f.frame.tray_edge_scroll(cursor)
            {
                self.status_repaint(gfx, false)?;
            }
            return Ok(true);
        }
        if f.drag.is_some() {
            if primary_button_pressed() {
                self.drag_status(gfx, x, y, false)?;
            } else {
                self.release_status(gfx, Some((x, y)))?;
            }
            return Ok(true);
        }
        let bar = (self.bounds.bottom - self.bounds.top) as f32;
        let inside =
            y >= 0. && y < bar && x >= 0. && x < (self.bounds.right - self.bounds.left) as f32;
        let panel =
            y >= bar && y < f.y + f.frame.h * f.scale && x >= f.x && x < f.x + f.frame.w * f.scale;
        let foreground = unsafe { GetForegroundWindow().0 as isize };
        if (f.transient && !panel && !inside)
            || (foreground != 0
                && foreground != self.hwnd.0 as isize
                && foreground != f.foreground
                && !f.tray_handoff(foreground))
        {
            self.dismiss_island(gfx)?;
        } else if !inside && !panel && f.ui.hover.is_some() {
            if let Some(f) = &mut self.flyout {
                f.ui.hover = None;
            }
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }

    pub(super) fn status_key(&mut self, gfx: &Gfx, key: u16) -> Result<()> {
        let Some(f) = &mut self.flyout else {
            return Ok(());
        };
        if f.page == Page::Search
            && let Some(redraw) = f.search_key(self.hwnd, key)
        {
            return if redraw {
                self.status_repaint(gfx, true)
            } else {
                Ok(())
            };
        }
        if f.ui.tray_drag.is_some() {
            if key == 0x1b {
                self.release_status(gfx, None)?;
            }
            return Ok(());
        }
        let shift = unsafe { GetKeyState(0x10) } < 0;
        let selected = f.ui.focus.and_then(|i| f.frame.hits.get(i)).cloned();
        match key {
            0x1b if f.tray_tools => return self.status_command(gfx, Cmd::TrayTools),
            0x21 | 0x22 if !f.frame.panes.is_empty() => f.tray_page_key(key == 0x22),
            0x25..=0x28
                if shift && matches!(selected.as_ref().map(|h| &h.command), Some(Cmd::Tray(_))) =>
            {
                if let Some(op) = f.tray_key_move(key) {
                    return self.status_command(gfx, Cmd::Arrange(op));
                }
                return Ok(());
            }
            0x1b if f.confirm.is_some() => return self.status_command(gfx, Cmd::Cancel),
            0x1b | 0x08 if !f.stack.is_empty() || (f.page == Page::Sound && f.mixer) => {
                return self.status_command(gfx, Cmd::Back);
            }
            0x1b => return self.dismiss_island(gfx),
            0x26 => f.step(-1),
            0x28 => f.step(1),
            0x09 => f.step(if shift { -1 } else { 1 }),
            0x24 | 0x23 => {
                f.ui.focus = None;
                f.step(if key == 0x24 { 1 } else { -1 });
            }
            0x21 | 0x22 => {
                let shift = if key == 0x21 { -1. } else { 1. };
                f.frame.scroll =
                    (f.frame.scroll + shift * f.frame.h * 0.82).clamp(0., f.frame.max_scroll());
                f.ui.focus = f.frame.hits.iter().position(|h| h.rect.y >= f.frame.scroll);
            }
            0x25 | 0x27 => {
                if let Some(hit) = selected
                    && let (Cmd::Slide(k), Some((_, v))) = (hit.command, hit.slider)
                {
                    let step = if shift { 10 } else { 2 };
                    let value = f.preview(&k, v);
                    return self.status_level(
                        gfx,
                        k,
                        if key == 0x25 {
                            value.saturating_sub(step)
                        } else {
                            value.saturating_add(step).min(100)
                        },
                        true,
                    );
                }
                if key == 0x25 && (!f.stack.is_empty() || (f.page == Page::Sound && f.mixer)) {
                    return self.status_command(gfx, Cmd::Back);
                }
                if key == 0x27
                    && let Some(Cmd::Push(page)) =
                        f.ui.focus
                            .and_then(|i| f.frame.hits.get(i))
                            .map(|h| &h.command)
                {
                    let page = *page;
                    return self.status_command(gfx, Cmd::Push(page));
                }
                let owner = f.owner;
                let mut actions = self
                    .zones
                    .iter()
                    .filter(|(_, _, a)| {
                        Page::from_button(*a).is_some()
                            && !(*a == Action::Clock && self.clock_target.is_some())
                    })
                    .collect::<Vec<_>>();
                actions.sort_by(|a, b| a.0.total_cmp(&b.0));
                if let Some(i) = actions.iter().position(|v| v.2 == owner) {
                    let n = actions.len();
                    let next = actions[if key == 0x25 {
                        (i + n - 1) % n
                    } else {
                        (i + 1) % n
                    }]
                    .2;
                    if owner != next {
                        self.show_status(gfx, next, false)?;
                    }
                }
                return Ok(());
            }
            0x0d | 0x20 => {
                if let Some(hit) = selected.or_else(|| {
                    (f.page == Page::Search)
                        .then(|| {
                            f.frame
                                .hits
                                .iter()
                                .find(|h| matches!(h.command, Cmd::Launch(_) | Cmd::Calculate(_)))
                                .cloned()
                        })
                        .flatten()
                }) {
                    return self.status_command(gfx, hit.command);
                }
                f.step(1);
            }
            _ => return Ok(()),
        }
        self.status_repaint(gfx, false)
    }
    pub(super) fn status_command(&mut self, gfx: &Gfx, cmd: Cmd) -> Result<()> {
        let Some(f) = &mut self.flyout else {
            return Ok(());
        };
        f.feedback = None;
        f.transient = false;
        match cmd {
            Cmd::TaskView | Cmd::Widgets => {
                self.dismiss_island(gfx)?;
                if cmd == Cmd::TaskView {
                    launcher::open_task_view();
                } else {
                    launcher::open_widgets();
                }
                return Ok(());
            }
            Cmd::Launch(item) => {
                self.dismiss_island(gfx)?;
                item.open();
                return Ok(());
            }
            Cmd::ClearSearch => f.reset_query(""),
            Cmd::Calculate(value) => f.reset_query(&value),
            Cmd::MoreSearch => {
                if crate::search_worker::open() {
                    return self.dismiss_island(gfx);
                }
                f.feedback = Some(Fault::Temporary);
            }
            Cmd::Tray(id) => {
                if !self
                    .tray
                    .as_ref()
                    .is_some_and(|tray| tray.invoke(id, false))
                {
                    f.feedback = Some(Fault::Unavailable);
                }
            }
            Cmd::SyncOverflow => {
                f.tray_tools = false;
                if !self.tray.as_ref().is_some_and(|tray| tray.sync_overflow()) {
                    f.feedback = Some(Fault::Temporary);
                }
            }
            Cmd::TrayTools => {
                f.tray_tools = !f.tray_tools;
                f.frame.scroll = 0.;
                f.motion = Motion::Detail;
            }
            Cmd::Arrange(op) => {
                f.tray_tools = false;
                if !self.tray.as_ref().is_some_and(|t| t.arrange(op)) {
                    f.feedback = Some(Fault::Temporary);
                }
            }
            Cmd::Date(request) => f.navigate_calendar(request),
            Cmd::Group(group) => {
                f.open_group = if f.open_group.as_ref() == Some(&group) {
                    None
                } else {
                    Some(group)
                };
                f.motion = Motion::Detail;
            }
            Cmd::NoticeApp(id) => {
                let origin = launcher::Origin {
                    hwnd: self.hwnd.0 as isize,
                    x: self.bounds.left + (f.x + f.frame.w * f.scale / 2.) as i32,
                    y: self.bounds.bottom,
                };
                if let Some(target) = f.notice_app(&id)
                    && launcher::open_from(&target, origin).is_ok()
                {
                    return self.dismiss_island(gfx);
                }
                f.feedback = Some(Fault::Unavailable);
            }
            Cmd::Change(change) => {
                f.confirm = None;
                f.schedule(change);
            }
            Cmd::Confirm(action) => {
                f.confirm = Some(action);
                f.frame.scroll = 0.;
                f.ui = Interaction::default();
                f.motion = Motion::Detail;
            }
            Cmd::Cancel => {
                f.confirm = None;
                f.ui = Interaction::default();
                f.motion = Motion::Detail;
            }
            Cmd::Push(page) => {
                if page == Page::Accessories
                    && let Some(monitor) = &self.accessories
                {
                    monitor.refresh_power();
                }
                f.stack.push((f.page, f.frame.scroll));
                f.go(page, 0.);
            }
            Cmd::Back if f.page == Page::Sound && f.mixer => {
                return self.status_command(gfx, Cmd::Mixer);
            }
            Cmd::Back => {
                if let Some((page, scroll)) = f.stack.pop() {
                    f.go(page, scroll);
                } else {
                    return self.dismiss_island(gfx);
                }
            }
            Cmd::Refresh => {
                if f.page == Page::Accessories
                    && let Some(monitor) = &self.accessories
                {
                    monitor.refresh_power();
                }
                f.refresh();
            }
            Cmd::Nearby => f.bus.read(Source::Nearby, true),
            Cmd::OtherNetworks => {
                f.other_networks = !f.other_networks;
                f.motion = Motion::Detail;
            }
            Cmd::EditControls => {
                use crate::shell_work::{self, Action, SettingsPage};
                let action = Action::Settings {
                    page: SettingsPage::MenuBar,
                    point: (
                        self.bounds.left + (f.x + f.frame.w * f.scale / 2.) as i32,
                        self.bounds.bottom,
                    ),
                };
                if shell_work::dispatch(action).is_ok() {
                    return self.dismiss_island(gfx);
                }
                f.feedback = Some(Fault::Unavailable);
            }
            Cmd::Known => {
                f.known = !f.known;
                f.motion = Motion::Detail;
            }
            Cmd::Display(id) => {
                f.display_id = Some(id);
            }
            Cmd::Mixer => {
                f.mixer = !f.mixer;
                f.motion = Motion::Detail;
                f.bus.read(Source::Audio, f.mixer);
                f.frame.scroll = 0.;
            }
            Cmd::Mute => {
                if let Some(a) = &mut self.audio {
                    if a.toggle_mute().is_err() {
                        f.feedback = Some(Fault::Failed);
                    }
                } else {
                    f.feedback = Some(Fault::Unavailable);
                }
            }
            Cmd::Slide(_) => return Ok(()),
            Cmd::Media(op) => {
                if let (Some(track), Some(watch)) = (
                    self.look.as_ref().and_then(|l| l.track.as_ref()),
                    self.media.as_ref(),
                ) {
                    watch.send(track, op);
                } else {
                    f.feedback = Some(Fault::Changed);
                }
            }
            Cmd::Open(link) => {
                let origin = launcher::Origin {
                    hwnd: self.hwnd.0 as isize,
                    x: self.bounds.left + (f.x + f.frame.w * f.scale / 2.) as i32,
                    y: self.bounds.bottom,
                };
                if launcher::open_from(link, origin).is_ok() {
                    return self.dismiss_island(gfx);
                }
                f.feedback = Some(Fault::Unavailable);
            }
        }
        if self.visible {
            f.arm_refresh(self.hwnd);
        }
        let inbox = f.page == Page::Notifications;
        let resize = f.motion == Motion::Detail;
        if inbox {
            self.mark_notifications_seen(gfx)?;
        }
        if resize {
            self.status_redraw(gfx)
        } else {
            self.status_repaint(gfx, true)
        }
    }
}
