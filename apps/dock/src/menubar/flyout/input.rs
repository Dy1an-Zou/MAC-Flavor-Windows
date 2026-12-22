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

impl MenuBar {
    fn redraw_press(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(look) = self.look.clone() {
            self.build(gfx, &look)?;
        }
        Ok(())
    }
    pub fn press_status(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if let Some(a) = self.status_at(x, y)
            && Page::from_button(a).is_some()
            && !(a == Action::Clock && self.clock_target.is_some())
            && !self.holds_notice()
        {
            self.status_pressed = Some(a);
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
        f.transient = false;
        f.switch_to = None;
        f.ui.focus = None;
        f.ui.press = f.at(x, y);
        f.pressed = f.ui.press.and_then(|i| f.frame.hits.get(i)).cloned();
        f.drag = f.pressed.clone().filter(|hit| hit.slider.is_some());
        // SAFETY: capture is paired with release_status/drop_status. It is
        // released before opening a system settings target.
        unsafe {
            SetCapture(self.hwnd);
        }
        if f.drag.is_some() {
            self.drag_status(gfx, x, false)?;
        } else {
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    pub fn release_status(&mut self, gfx: &Gfx, point: Option<(f32, f32)>) -> Result<bool> {
        if let Some(pressed) = self.status_pressed.take() {
            unsafe {
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
            }
            if point.and_then(|(x, y)| self.status_at(x, y)) == Some(pressed) {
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
        let down = f.pressed.take();
        f.ui.press = None;
        let drag = f.drag.is_some();
        let cmd = point
            .and_then(|(x, y)| f.at(x, y))
            .and_then(|i| f.frame.hits.get(i))
            .filter(|up| down.as_ref().is_some_and(|d| d.command == up.command))
            .map(|h| h.command.clone());
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if drag {
            if let Some((x, _)) = point {
                self.drag_status(gfx, x, true)?;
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
    fn drag_status(&mut self, gfx: &Gfx, x: f32, flush: bool) -> Result<()> {
        let Some(f) = &self.flyout else {
            return Ok(());
        };
        let Some(hit) = &f.drag else {
            return Ok(());
        };
        let Some(value) = hit.level((x - f.x) / f.scale) else {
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
        let was = f.frame.scroll;
        f.frame.scroll = (was - f32::from(delta) / 120. * 42.).clamp(0., f.frame.max_scroll());
        if was != f.frame.scroll {
            f.ui.hover = f.at(x, y);
            self.status_repaint(gfx, false)?;
        }
        Ok(true)
    }
    pub(in crate::menubar) fn status_move(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if self.status_pressed.is_some() {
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
            self.drag_status(gfx, x, false)?;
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
        let Some(f) = &self.flyout else {
            return Ok(false);
        };
        if self.panel_exit.is_some() {
            return Ok(true);
        }
        if f.drag.is_some() {
            if primary_button_pressed() {
                self.drag_status(gfx, x, false)?;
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
            || (foreground != 0 && foreground != self.hwnd.0 as isize && foreground != f.foreground)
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
        let shift = unsafe { GetKeyState(0x10) } < 0;
        let selected = f.ui.focus.and_then(|i| f.frame.hits.get(i)).cloned();
        match key {
            0x1b if f.confirm.is_some() => return self.status_command(gfx, Cmd::Cancel),
            0x1b | 0x08 if !f.stack.is_empty() => return self.status_command(gfx, Cmd::Back),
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
                if key == 0x25 && !f.stack.is_empty() {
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
                if !self.tray.as_ref().is_some_and(|tray| tray.sync_overflow()) {
                    f.feedback = Some(Fault::Temporary);
                }
            }
            Cmd::Organize => {
                f.arrange = !f.arrange;
                f.frame.scroll = 0.;
                f.motion = Motion::Detail;
            }
            Cmd::Arrange(op) => {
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
                if f.mixer {
                    f.frame.scroll = f.frame.max_scroll();
                }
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
