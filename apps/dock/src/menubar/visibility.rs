//! Showing and hiding the bar: hover, auto-hide and its animation, the
//! pointer at the screen edge and the strip the bar reserves.

use anyhow::Result;
use muelle_shell::{appbar::Edge, system};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    UI::Composition::CompositionBatchTypes,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                GetCursorPos, HWND_TOPMOST, KillTimer, PostMessageW, SET_WINDOW_POS_FLAGS,
                SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOREDRAW, SWP_NOZORDER,
                SWP_SHOWWINDOW, SetTimer, SetWindowPos, SetWindowsHookExW, UnhookWindowsHookEx,
                WH_MOUSE_LL,
            },
        },
    },
    core::h,
};
use windows_numerics::{Vector2, Vector3};

use crate::{edge_watch, gfx::Gfx};

use windows::core::Interface;

use muelle_config::ClockFormat;

use super::{
    Action, ExitAnimation, HIDE_ANIMATION_DONE, HIDE_ANIMATION_TIMER, HIDE_FALLBACK_MS, HIDE_MS,
    ISLAND_HOVER_DELAY_MS, ISLAND_HOVER_TIMER, Island, IslandAction, MenuBar, PANEL_CLOSE_DONE,
    PANEL_CLOSE_FALLBACK_MS, PANEL_CLOSE_MS, PANEL_CLOSE_TIMER, POINTER_CHECK_MS, POINTER_TIMER,
    REVEAL_MS, SHRINK_WINDOW,
    controls::primary_button_pressed,
    merged::Reveal,
    status_tip::{StatusTip, Tip},
    window::{ISLAND_HOOK_WINDOW, hit_zones, outside_click_proc},
};

// Ignore stale bar bounds during display changes and never take space
// from a work area that already clears the entire bar.
fn missing_top_strip(strip: RECT, screen: RECT, work_top: i32) -> bool {
    strip.left == screen.left
        && strip.right == screen.right
        && strip.top == screen.top
        && strip.bottom > strip.top
        && strip.bottom <= screen.bottom
        && work_top < strip.bottom
}

#[derive(Debug, PartialEq, Eq)]
enum Placement {
    Unchanged,
    DeferShrink,
    Move(SET_WINDOW_POS_FLAGS),
}

fn placement(previous: Option<(RECT, bool)>, target: RECT, visible: bool) -> Placement {
    if previous == Some((target, visible)) {
        return Placement::Unchanged;
    }
    if !visible {
        return Placement::Move(SWP_HIDEWINDOW | SWP_NOZORDER);
    }
    let Some((old, true)) = previous else {
        return Placement::Move(SWP_SHOWWINDOW);
    };
    if old.left == target.left
        && old.top == target.top
        && old.right == target.right
        && target.bottom < old.bottom
    {
        return Placement::DeferShrink;
    }
    Placement::Move(SET_WINDOW_POS_FLAGS(0))
}

// All placements, including the deferred height change, must respect the
// app menu currently covering this bar. Reasserting TOPMOST on a refresh
// would put the opaque hit target and the backdrop above the app again.
pub(super) fn position_bar(
    hwnd: HWND,
    flyout: Option<&super::flyout::Flyout>,
    bounds: RECT,
    mut flags: SET_WINDOW_POS_FLAGS,
) -> windows::core::Result<()> {
    if flyout.is_some_and(super::flyout::Flyout::yielding_to_tray_menu) {
        flags |= SWP_NOZORDER;
    }
    // SAFETY: The caller owns this live bar window on the UI thread.
    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            SWP_NOACTIVATE | SWP_NOREDRAW | flags,
        )
    }
}

impl MenuBar {
    /// On unlock the shell may have forgotten a strip on any display.
    /// Stay out of our own settings broadcasts and never move the app.
    pub(crate) fn repair_work_areas(&mut self) {
        self.repair_work_area();
        for mirror in &mut self.mirrors {
            mirror.repair_work_area();
        }
    }

    pub(crate) fn repair_work_area(&mut self) {
        if self.invalidate_missing_strip()
            && let Some(appbar) = &mut self.appbar
        {
            appbar.reserve(Edge::Top, self.bounds, self.bounds.bottom - self.bounds.top);
        }
    }

    pub(super) fn invalidate_missing_strip(&mut self) -> bool {
        let Some(strip) = self.reserved_strip() else {
            return false;
        };
        let origin = POINT {
            x: strip.left,
            y: strip.top,
        };
        if let Some(monitor) = system::monitor_at(origin)
            && missing_top_strip(strip, monitor.screen, monitor.work_top)
            && let Some(appbar) = &mut self.appbar
        {
            appbar.invalidate();
            return true;
        }
        false
    }

    /// The pointer reached the top edge or left the bar.
    pub fn hover(&mut self, gfx: &Gfx, inside: bool) -> Result<()> {
        if !inside && self.flyout.is_some() {
            return Ok(());
        }
        if (self.volume_drag.is_some()
            || self.seeking()
            || self.library_drag.is_some()
            || self.library_search_drag)
            && !inside
        {
            return Ok(());
        }
        if !inside {
            self.cancel_island_hover();
        }
        // A notice keeps the bar down until it is answered or expires.
        if !inside && (self.holds_notice() || self.hive_pinned()) {
            return Ok(());
        }
        if !inside && self.panel.is_some() {
            self.dismiss_island(gfx)?;
        }
        if !self.auto_hide || self.revealed == inside {
            return Ok(());
        }
        let was_hiding = self.hide_until.is_some();
        let animated =
            self.visible && self.widgets.layout.animations && system::animations_enabled();
        self.animation_epoch = self.animation_epoch.wrapping_add(1);
        self.exit_animation = None;
        self.revealed = inside;
        self.hide_until = (!inside && animated)
            .then(|| Instant::now() + Duration::from_millis(u64::from(HIDE_FALLBACK_MS)));
        if !animated {
            self.reset_surface()?;
        } else if inside && !was_hiding {
            self.surface
                .SetOffset(Vector3::new(0.0, -self.reveal_lift(), 0.0))?;
            self.surface.SetOpacity(0.0)?;
        }
        self.place()?;
        if animated && let Err(error) = self.animate_visibility(gfx, inside) {
            muelle_shell::log::line(&format!("animación de barra superior: {error:#}"));
            self.hide_until = None;
            self.reset_surface()?;
            self.place()?;
        }
        if inside {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `track` is a valid structure with its size initialized.
            unsafe { TrackMouseEvent(&mut track)? };
        }
        self.refresh(gfx)
    }

    pub(super) fn reveal_lift(&self) -> f32 {
        (self.bounds.bottom - self.bounds.top) as f32 * 0.3
    }

    pub(super) fn animate_visibility(&mut self, gfx: &Gfx, shown: bool) -> Result<()> {
        let c = &gfx.compositor;
        let ease = if shown {
            c.CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.8), Vector2::new(0.2, 1.0))?
        } else {
            c.CreateCubicBezierEasingFunction(Vector2::new(0.4, 0.0), Vector2::new(1.0, 1.0))?
        };
        let duration = TimeSpan {
            Duration: i64::from(if shown { REVEAL_MS } else { HIDE_MS }) * 10_000,
        };
        let slide = c.CreateScalarKeyFrameAnimation()?;
        slide.SetDuration(duration)?;
        slide.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        slide.InsertKeyFrameWithEasingFunction(
            1.0,
            if shown { 0.0 } else { -self.reveal_lift() },
            &ease,
        )?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(duration)?;
        fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        fade.InsertKeyFrameWithEasingFunction(1.0, if shown { 1.0 } else { 0.0 }, &ease)?;
        let batch = (!shown)
            .then(|| c.CreateScopedBatch(CompositionBatchTypes::Animation))
            .transpose()?;
        let started = (|| -> Result<()> {
            self.surface.StartAnimation(h!("Offset.Y"), &slide)?;
            self.surface.StartAnimation(h!("Opacity"), &fade)?;
            Ok(())
        })();
        if let Some(batch) = batch {
            let window = self.hwnd.0 as isize;
            let epoch = self.animation_epoch;
            let completed = batch.Completed(&TypedEventHandler::new(move |_, _| {
                // SAFETY: Only scalar state is posted back to the UI thread.
                // A cancelled transition's already queued reply is ignored.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        HIDE_ANIMATION_DONE,
                        WPARAM(epoch),
                        LPARAM(0),
                    );
                }
                Ok(())
            }));
            // Register before ending the scope. End it even on failure so
            // unrelated later animations cannot become part of this exit.
            let ended = batch.End();
            started?;
            ended?;
            let completed = completed?;
            self.exit_animation = Some(ExitAnimation { batch, completed });
        } else {
            started?;
        }
        Ok(())
    }

    pub(super) fn park_surface(&self) -> Result<()> {
        self.surface.StopAnimation(h!("Offset.Y"))?;
        self.surface.StopAnimation(h!("Opacity"))?;
        self.surface
            .SetOffset(Vector3::new(0.0, -self.reveal_lift(), 0.0))?;
        self.surface.SetOpacity(0.0)?;
        Ok(())
    }

    pub(super) fn reset_surface(&self) -> Result<()> {
        self.surface.StopAnimation(h!("Offset.Y"))?;
        self.surface.StopAnimation(h!("Opacity"))?;
        self.surface.SetOffset(Vector3::new(0.0, 0.0, 0.0))?;
        self.surface.SetOpacity(1.0)?;
        Ok(())
    }

    pub fn finish_hide(&mut self, gfx: &Gfx, completed_epoch: Option<usize>) -> Result<()> {
        let mut point = POINT::default();
        // SAFETY: Read-only cursor query before completing an exit transition.
        unsafe { GetCursorPos(&mut point)? };
        self.finish_hide_at(gfx, Instant::now(), point, completed_epoch)
    }

    pub(super) fn finish_hide_at(
        &mut self,
        gfx: &Gfx,
        now: Instant,
        point: POINT,
        completed_epoch: Option<usize>,
    ) -> Result<()> {
        // A queued timer from a cancelled transition cannot hide a reopened bar.
        if completed_epoch.is_some_and(|epoch| epoch != self.animation_epoch) {
            return Ok(());
        }
        let Some(deadline) = self.hide_until else {
            return Ok(());
        };
        self.pointer_left_at(gfx, point)?;
        if self.hide_until.is_none() {
            return Ok(());
        }
        if completed_epoch.is_some() || now >= deadline {
            self.hide_until = None;
            self.exit_animation = None;
        }
        self.place()
    }

    /// A leave notification can already be queued when the hidden window is
    /// shown. Check the pointer rather than hiding a newly revealed bar on it.
    pub fn check_pointer(&mut self, gfx: &Gfx) -> Result<()> {
        if self.panel.is_some()
            && !self
                .keyboard
                .as_ref()
                .is_some_and(|keyboard| keyboard.owns_focus())
        {
            // SAFETY: Read-only Escape state; checked only while a popup is open without keyboard focus.
            if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x1B) } < 0 {
                if self.flyout.as_ref().is_some_and(|f| f.tray_popup_open()) {
                    return Ok(());
                }
                return self.dismiss_island(gfx);
            }
        }
        let mut point = POINT::default();
        // SAFETY: Read-only cursor query in the same DPI context as `bounds`.
        unsafe { GetCursorPos(&mut point)? };
        self.pointer_left_at(gfx, point)
    }

    pub(super) fn pointer_left_at(&mut self, gfx: &Gfx, point: POINT) -> Result<()> {
        let x = (point.x - self.bounds.left) as f32;
        if self.check_status_pointer(gfx, x, (point.y - self.bounds.top) as f32)? {
            return Ok(());
        }
        if self.seeking() {
            self.move_progress(x);
            if !primary_button_pressed() {
                self.release_progress(Some(x));
            }
            return self.progress_tick(gfx);
        }
        if self.library_search_drag {
            self.drag_library_search(gfx, x)?;
            if primary_button_pressed() {
                return Ok(());
            }
            self.release_library_search(gfx, Some(x))?;
        }
        if self.library_drag.is_some() {
            let y = (point.y - self.bounds.top) as f32;
            self.drag_library_scroll(gfx, y)?;
            if primary_button_pressed() {
                return Ok(());
            }
            self.release_library_scroll(gfx, Some(y))?;
        }
        if self.app_volume_drag.is_some() {
            let y = (point.y - self.bounds.top) as f32;
            self.drag_app_volume(gfx, x, y)?;
            if primary_button_pressed() {
                return Ok(());
            }
            self.release_app_volume(Some((x, y)));
        }
        if let Some(span) = self.volume_drag {
            let y = (point.y - self.bounds.top) as f32;
            self.queue_volume(span, x, y);
            // A nonactivating background window may not receive mouse-up
            // outside its visible bounds. Reuse the existing popup pointer
            // check to finish the gesture without ever stealing app focus.
            let pressed = primary_button_pressed();
            if pressed {
                return self.paint_volume_preview(gfx);
            }
            self.release_volume(Some((x, y)))?;
        }
        // A menu hanging from the bar keeps it on screen until it closes.
        if self.held.is_some() || self.global_marked.is_some() {
            return Ok(());
        }
        let within_bar = point.x >= self.bounds.left
            && point.x < self.bounds.right
            && point.y >= self.bounds.top
            && point.y < self.bounds.bottom;
        // Include the gap between the island and its popup so crossing it
        // does not close the popup before the pointer reaches its controls.
        let within_panel = self.panel.is_some()
            && x >= self.panel_span.left
            && x < self.panel_span.right
            && point.y >= self.bounds.bottom
            && point.y < hit_zones(self.hwnd.0 as isize).panel_bottom;
        if (within_bar || within_panel) && self.hide_until.is_some() {
            self.hover(gfx, true)?;
        } else if !within_bar && !within_panel {
            self.hover(gfx, false)?;
        }
        Ok(())
    }

    /// Leaving the island sideways still stays inside the full-width bar window.
    pub fn pointer_moved(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<()> {
        if self.drag_hive(gfx, x, y)? {
            return Ok(());
        }
        if self.status_move(gfx, x, y)? {
            return Ok(());
        }
        if self.drag_shelf_item(x, y, primary_button_pressed()) {
            return Ok(());
        }
        if self.seeking() {
            self.move_progress(x);
            return self.progress_tick(gfx);
        }
        if self.library_search_drag {
            self.drag_library_search(gfx, x)?;
            return Ok(());
        }
        if self.library_drag.is_some() {
            self.drag_library_scroll(gfx, y)?;
            return Ok(());
        }
        if self.app_volume_drag.is_some() {
            self.drag_app_volume(gfx, x, y)?;
            return Ok(());
        }
        if let Some(span) = self.volume_drag {
            self.queue_volume(span, x, y);
            return self.paint_volume_preview(gfx);
        }
        let span = if y >= (self.bounds.bottom - self.bounds.top) as f32 {
            self.panel_span
        } else if self.panel.is_some_and(Island::hangs_from_icon) {
            // Opened from an icon, not the island: resting on it, or above
            // its panel, keeps it open; moving along the bar closes it.
            self.icon_row_span
        } else if self.panel == Some(Island::Hive) {
            self.hive.span
        } else if self.panel == Some(Island::Usage) && self.usage_span.width() > 0.0 {
            self.usage_span
        } else if self.panel == Some(Island::Shelf) && self.shelf_span.width() > 0.0 {
            self.shelf_span
        } else {
            self.triggers_span
        };
        if self.panel.is_some() && !self.hive_pinned() && (x < span.left || x >= span.right) {
            self.dismiss_island(gfx)?;
        } else if self.panel_exit.is_some() && self.panel.is_some() {
            // Pointer moved back into the island/panel while it was closing:
            // catch it mid-air and spring it smoothly back to full scale!
            self.catch_closing_panel(gfx)?;
        }
        self.update_status_tip(x, y);
        self.update_island_hover(x, y)?;
        self.hover(gfx, true)
    }

    /// The tip on `tip`'s icon, if the pointer rests there, says `text` now.
    pub(super) fn retell_status_tip(&mut self, tip: Tip, text: impl FnOnce() -> String) {
        let height = self.bounds.bottom - self.bounds.top;
        if let Some(status_tip) = &mut self.status_tip
            && status_tip.showing() == Some(tip)
        {
            status_tip.retell(height, text());
        }
    }

    /// The battery, the speaker and a clock that shows only the time tell
    /// their figure in Windows' own tooltip while pointed at, with no panel
    /// open; in the expanded vertical volume mixer, hovering an app column
    /// shows its full name.
    fn update_status_tip(&mut self, x: f32, y: f32) {
        if self.panel == Some(Island::Volume) && !self.app_tip_zones.is_empty() {
            let app_at = if self.held.is_some() {
                None
            } else {
                self.app_tip_zones
                    .iter()
                    .find(|(_, (l, t, r, b))| x >= *l && x < *r && y >= *t && y < *b)
                    .map(|(idx, (l, t, r, b))| {
                        (
                            Tip::AppVolume(*idx),
                            windows::Win32::Foundation::RECT {
                                left: *l as i32,
                                top: *t as i32,
                                right: r.ceil() as i32,
                                bottom: b.ceil() as i32,
                            },
                        )
                    })
            };
            if app_at.is_none() && self.status_tip.is_none() {
                return;
            }
            if self.status_tip.is_none() {
                self.status_tip = StatusTip::new(self.hwnd);
            }
            let text = app_at.and_then(|(tip, _)| match tip {
                Tip::AppVolume(idx) => self.app_sessions.get(idx).map(|entry| {
                    if super::volume_mixer::app_silenced(entry.session.muted, entry.session.percent)
                    {
                        format!(
                            "{} — {}",
                            entry.session.name,
                            crate::strings::text().volume_muted
                        )
                    } else {
                        entry.session.name.clone()
                    }
                }),
                _ => None,
            });
            if let Some(status_tip) = &mut self.status_tip {
                status_tip.cover_rect(app_at, || text.unwrap_or_default());
            }
            return;
        }
        let height = self.bounds.bottom - self.bounds.top;
        let at = if self.held.is_some()
            || self.global_marked.is_some()
            || self.panel.is_some()
            || y < 0.0
            || y >= height as f32
        {
            None
        } else {
            self.zones
                .iter()
                .find(|(left, right, _)| x >= *left && x < *right)
                .and_then(|(left, right, action)| {
                    let tip = match action {
                        Action::Clock if self.widgets.clock_format == ClockFormat::Time => {
                            Tip::Date
                        }
                        Action::Power
                            if self
                                .look
                                .as_ref()
                                .is_some_and(|look| look.battery.is_some()) =>
                        {
                            Tip::Battery
                        }
                        Action::Sound if self.status.volume.is_some() => Tip::Volume,
                        Action::Weather => Tip::Weather,
                        _ => return None,
                    };
                    Some((tip, (*left, *right)))
                })
        };
        if at.is_none() && self.status_tip.is_none() {
            return;
        }
        if self.status_tip.is_none() {
            self.status_tip = StatusTip::new(self.hwnd);
        }
        let battery = self.look.as_ref().and_then(|look| look.battery);
        let volume = self.status.volume;
        let weather = self.look.as_ref().and_then(|look| look.weather.as_ref());
        if let Some(status_tip) = &mut self.status_tip {
            status_tip.cover(at, height, || match at.map(|(tip, _)| tip) {
                Some(Tip::Date) => super::clock::long_date(),
                Some(Tip::Battery) => {
                    battery.map_or_else(String::new, |b| format!("{}%", b.percent))
                }
                Some(Tip::Volume) => volume.map_or_else(String::new, |v| format!("{}%", v.percent)),
                Some(Tip::Weather) => {
                    weather.map_or_else(String::new, |weather| weather.tip.clone())
                }
                Some(Tip::AppVolume(_)) | None => String::new(),
            });
        }
    }

    pub(super) fn cancel_island_hover(&mut self) {
        if self.hover_island.take().is_some() {
            // SAFETY: Killing a timer owned by our live window.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), ISLAND_HOVER_TIMER);
            }
        }
    }

    fn hovered_island_trigger(&self, x: f32, y: f32) -> Option<Island> {
        self.island_hits.iter().find_map(|hit| match hit.action {
            IslandAction::Toggle(island) if hit.at(x, y) => Some(island),
            _ => None,
        })
    }

    fn update_island_hover(&mut self, x: f32, y: f32) -> Result<()> {
        if self.hive_pinned()
            || !self.widgets.island_hover_expand
            || self.panel.is_some_and(Island::hangs_from_icon)
            || self.holds_notice()
        {
            self.cancel_island_hover();
            return Ok(());
        }
        let target = self.hovered_island_trigger(x, y);
        match target {
            Some(island) if self.panel != Some(island) => {
                if self.hover_island != Some(island) {
                    self.hover_island = Some(island);
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: `track` describes our live window, and the timer belongs to it.
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                        SetTimer(
                            Some(self.hwnd),
                            ISLAND_HOVER_TIMER,
                            ISLAND_HOVER_DELAY_MS,
                            None,
                        );
                    }
                }
            }
            _ => self.cancel_island_hover(),
        }
        Ok(())
    }

    /// Expands the island after the pointer dwells on its trigger.
    pub fn island_hover_tick(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(island) = self.hover_island.take() else {
            return Ok(());
        };
        // SAFETY: One-shot timer owned by our live window.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), ISLAND_HOVER_TIMER);
        }
        if !self.widgets.island_hover_expand
            || !self.visible
            || (self.auto_hide && !self.revealed)
            || self.seeking()
            || self.volume_drag.is_some()
            || self.library_drag.is_some()
            || self.library_search_drag
            || self.panel == Some(island)
            || self.panel.is_some_and(Island::hangs_from_icon)
            || self.holds_notice()
        {
            return Ok(());
        }
        let mut point = POINT::default();
        // SAFETY: Read-only cursor query in the same DPI context as `bounds`.
        unsafe { GetCursorPos(&mut point)? };
        self.island_hover_expand_at(gfx, island, point)
    }

    pub(super) fn island_hover_expand_at(
        &mut self,
        gfx: &Gfx,
        island: Island,
        point: POINT,
    ) -> Result<()> {
        let x = (point.x - self.bounds.left) as f32;
        let y = (point.y - self.bounds.top) as f32;
        if self.hovered_island_trigger(x, y) != Some(island) {
            return Ok(());
        }
        self.panel = Some(island);
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `track` describes our live window.
        unsafe { TrackMouseEvent(&mut track)? };
        self.refresh(gfx)
    }

    pub(super) fn cancel_panel_close(&mut self) {
        self.panel_epoch = self.panel_epoch.wrapping_add(1);
        self.panel_exit = None;
        // SAFETY: Killing a timer owned by our live window.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), PANEL_CLOSE_TIMER);
        }
    }

    fn catch_closing_panel(&mut self, gfx: &Gfx) -> Result<()> {
        self.cancel_panel_close();
        let Some(visual) = &self.panel_visual else {
            return Ok(());
        };
        let c = &gfx.compositor;
        let ease =
            c.CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?;
        let duration = TimeSpan {
            Duration: 180 * 10_000,
        };
        let scale = c.CreateVector3KeyFrameAnimation()?;
        scale.SetDuration(duration)?;
        scale.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &ease)?;

        let slide = c.CreateScalarKeyFrameAnimation()?;
        slide.SetDuration(duration)?;
        slide.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        slide.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;

        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(duration)?;
        fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;

        if let Some(clip) = &self.merged_clip {
            clip.animate(gfx, None, clip.open, duration, &ease.cast()?)?;
            visual.StartAnimation(h!("Opacity"), &fade)?;
            return Ok(());
        }
        visual.StartAnimation(h!("Scale"), &scale)?;
        visual.StartAnimation(h!("Offset.Y"), &slide)?;
        visual.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }

    pub fn finish_panel_close(&mut self, gfx: &Gfx, completed_epoch: Option<usize>) -> Result<()> {
        if completed_epoch.is_some_and(|epoch| epoch != self.panel_epoch) {
            return Ok(());
        }
        if self.panel_exit.is_none() {
            return Ok(());
        }
        self.cancel_panel_close();
        self.panel_visual = None;
        self.forget_closed_notice();
        self.app_volume_worker.invalidate();
        self.volume_mixer_expanded = false;
        self.app_sessions.clear();
        if self.panel.take().is_some() {
            if self.flyout.is_some() {
                self.drop_status();
            }
            self.refresh(gfx)?;
        }
        Ok(())
    }

    pub fn dismiss_island(&mut self, gfx: &Gfx) -> Result<()> {
        self.close_island(gfx, true)
    }
    /// Changing monitors or opening a native menu retires the old hit region
    /// immediately. An old compositor completion cannot dismiss its successor.
    pub(super) fn retire_island(&mut self, gfx: &Gfx) -> Result<()> {
        self.close_island(gfx, false)
    }
    fn close_island(&mut self, gfx: &Gfx, animate: bool) -> Result<()> {
        self.cancel_island_hover();
        self.cancel_progress();
        self.release_volume(None)?;
        self.release_app_volume(None);
        self.release_library_scroll(gfx, None)?;
        self.release_library_search(gfx, None)?;
        if self.panel.is_none() || self.holds_notice() {
            return Ok(());
        }
        if self.panel_exit.is_some() && animate {
            return Ok(());
        }
        if animate
            && self.visible
            && self.widgets.layout.animations
            && !self.status_high_contrast()
            && system::animations_enabled()
            && let Some(visual) = self.panel_visual.clone()
        {
            self.panel_epoch = self.panel_epoch.wrapping_add(1);
            let epoch = self.panel_epoch;
            let scale_f = self.look.as_ref().map_or(1.0, |look| look.scale);
            let status = self.panel == Some(Island::Status);
            let lift = (if status { 2. } else { 10. } * scale_f).round();
            let c = &gfx.compositor;
            let ease =
                c.CreateCubicBezierEasingFunction(Vector2::new(0.4, 0.0), Vector2::new(1.0, 1.0))?;
            let motion = TimeSpan {
                Duration: i64::from(PANEL_CLOSE_MS) * 10_000,
            };
            let fade_dur = TimeSpan {
                Duration: i64::from(PANEL_CLOSE_MS.saturating_sub(20)) * 10_000,
            };

            let scale = c.CreateVector3KeyFrameAnimation()?;
            scale.SetDuration(motion)?;
            scale.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            // An icon's popup closes straight up, without narrowing.
            let narrow = if self.panel.is_some_and(Island::hangs_from_icon) {
                1.0
            } else {
                0.90
            };
            scale.InsertKeyFrameWithEasingFunction(
                1.0,
                Vector3::new(narrow, if status { 0.94 } else { 0.78 }, 1.0),
                &ease,
            )?;

            let slide = c.CreateScalarKeyFrameAnimation()?;
            slide.SetDuration(motion)?;
            slide.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            slide.InsertKeyFrameWithEasingFunction(1.0, -lift, &ease)?;

            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.SetDuration(fade_dur)?;
            fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            fade.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;

            let batch = c.CreateScopedBatch(CompositionBatchTypes::Animation)?;
            let started = (|| -> Result<()> {
                if let Some(clip) = &self.merged_clip {
                    let closed = Reveal {
                        left: self.closed_island.left,
                        width: self.closed_island.width(),
                        height: (self.bounds.bottom - self.bounds.top) as f32,
                    };
                    clip.animate(gfx, None, closed, motion, &ease.cast()?)?;
                    let fade = c.CreateScalarKeyFrameAnimation()?;
                    fade.SetDuration(motion)?;
                    fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
                    fade.InsertKeyFrame(0.7, 1.0)?;
                    fade.InsertKeyFrame(1.0, 0.0)?;
                    visual.StartAnimation(h!("Opacity"), &fade)?;
                    return Ok(());
                }
                visual.StartAnimation(h!("Scale"), &scale)?;
                visual.StartAnimation(h!("Offset.Y"), &slide)?;
                visual.StartAnimation(h!("Opacity"), &fade)?;
                Ok(())
            })();
            let window = self.hwnd.0 as isize;
            let completed = batch.Completed(&TypedEventHandler::new(move |_, _| {
                // SAFETY: Posting scalar epoch to our live window on the UI thread.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        PANEL_CLOSE_DONE,
                        WPARAM(epoch),
                        LPARAM(0),
                    );
                }
                Ok(())
            }));
            let ended = batch.End();
            if started.is_ok()
                && ended.is_ok()
                && let Ok(completed) = completed
            {
                self.panel_exit = Some(ExitAnimation { batch, completed });
                // SAFETY: Fallback timer in case the compositor drops the batch completion.
                unsafe {
                    SetTimer(
                        Some(self.hwnd),
                        PANEL_CLOSE_TIMER,
                        PANEL_CLOSE_FALLBACK_MS,
                        None,
                    );
                }
                return Ok(());
            }
        }
        self.cancel_panel_close();
        self.panel_visual = None;
        self.forget_closed_notice();
        self.app_volume_worker.invalidate();
        self.volume_mixer_expanded = false;
        self.app_sessions.clear();
        if self.panel.take().is_some() {
            if self.flyout.is_some() {
                self.drop_status();
            }
            self.refresh(gfx)?;
        }
        Ok(())
    }

    /// The strip of the screen the bar covers for good, if any: none while it
    /// auto-hides or is hidden for a full-screen app.
    pub fn reserved_strip(&self) -> Option<RECT> {
        (self.visible && self.reserves()).then_some(self.bounds)
    }

    /// Positions the window and reserves (or frees) its strip of the screen.
    pub(super) fn any_bar_shown(&self) -> bool {
        self.shown() || self.mirrors.iter().any(Self::shown)
    }

    /// Only the primary owns samplers. Lending one to a hidden mirror
    /// must never pause the other displays' readings.
    pub(crate) fn sync_shared_readers(&mut self) {
        if self.mirror.is_some() {
            return;
        }
        let shown = self.any_bar_shown();
        if let Some(tray) = &self.tray {
            tray.set_visible(shown || self.tray_shared);
        }
        if let Some(monitor) = &self.accessories {
            monitor.set_visible(shown || self.accessories_shared);
        }
        self.sync_monitor(shown);
        let has_input = self.look.as_ref().is_some_and(|look| look.input.is_some());
        self.sync_input_timer(shown, has_input);
    }

    pub(super) fn place(&mut self) -> Result<()> {
        self.sync_progress_watch();
        self.sync_music_meter();
        let bounds = self.bounds;
        let bar_height = bounds.bottom - bounds.top;
        if bar_height <= 0 {
            return Ok(());
        }
        let hidden = self.auto_hide && !self.revealed;
        if !self.visible || !self.auto_hide {
            self.hide_until = None;
            self.exit_animation = None;
        }
        let on_screen = self.visible && (!hidden || self.hide_until.is_some());
        self.hive.visible(on_screen);
        self.sync_shared_readers();
        if !on_screen {
            // Keep the hidden tree transparent. Restoring opacity here races
            // HWND hiding and flashes its last opaque frame on the next show.
            self.park_surface()?;
        } else if !self.auto_hide {
            self.reset_surface()?;
        }
        // An auto-hiding or intelligent bar leaves the whole screen to the
        // windows.
        let strip = if self.reserves() { bar_height } else { 0 };
        if let Some(appbar) = &mut self.appbar {
            super::timing::timed(&mut self.metrics.reserve, || appbar.reserve(Edge::Top, bounds, strip));
        }
        // Hidden, the bar keeps no window on screen, not even a thin strip:
        // a strip along the top edge took the clicks meant for the close
        // button of maximized windows and for browser tabs. The edge watcher
        // watches the pointer instead.
        // Keep the HWND tightly sized to `self.visual_height` (the ~28 logical
        // px bar strip while idle, expanding only while a popup is open) so
        // window-capture tools never snap to an invisible 620 px topmost box
        // covering the top half of the screen (issue #250).
        let target_rect = RECT {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.top + self.visual_height.max(bar_height),
        };
        // SAFETY: Our own live window.
        unsafe {
            match placement(self.placed_window, target_rect, on_screen) {
                // Clock and weather repaints must not raise the bar over a popup.
                Placement::Unchanged => self.pending_shrink = false,
                Placement::DeferShrink => {
                    // Commit the shorter visual tree before shrinking its host.
                    if !self.pending_shrink {
                        self.pending_shrink = true;
                        let _ = PostMessageW(Some(self.hwnd), SHRINK_WINDOW, WPARAM(0), LPARAM(0));
                    }
                }
                Placement::Move(flags) => {
                    self.pending_shrink = false;
                    position_bar(
                        self.hwnd,
                        self.flyout.as_deref(),
                        target_rect,
                        SWP_NOCOPYBITS | flags,
                    )?;
                    self.placed_window = Some((target_rect, on_screen));
                }
            }
            if on_screen && (self.auto_hide || self.panel.is_some()) {
                // TrackMouseEvent may report a leave immediately after showing
                // a window. Check real geometry while revealed, including if
                // no further WM_MOUSEMOVE reaches this window.
                SetTimer(Some(self.hwnd), POINTER_TIMER, POINTER_CHECK_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), POINTER_TIMER);
            }
            let _ = KillTimer(Some(self.hwnd), HIDE_ANIMATION_TIMER);
            if let Some(deadline) = self.hide_until {
                let wait = deadline.saturating_duration_since(Instant::now());
                SetTimer(
                    Some(self.hwnd),
                    HIDE_ANIMATION_TIMER,
                    (wait.as_millis() as u32).max(1),
                    None,
                );
            }
        }
        edge_watch::set_menu_bar(self.hwnd, (self.visible && hidden).then_some(bounds));
        self.release_music_if_hidden();
        self.sync_outside_click_hook()
    }

    /// Completes a deferred HWND height shrink queued by [`Self::place`] once
    /// WinRT's `Compositor` has committed the bar-only visual tree.
    pub fn finish_window_shrink(&mut self) -> Result<()> {
        if !self.pending_shrink {
            return Ok(());
        }
        self.pending_shrink = false;
        let bounds = self.bounds;
        let bar_height = bounds.bottom - bounds.top;
        if bar_height <= 0 {
            return Ok(());
        }
        let hidden = self.auto_hide && !self.revealed;
        let on_screen = self.visible && (!hidden || self.hide_until.is_some());
        if !on_screen {
            return Ok(());
        }
        let target_rect = RECT {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.top + self.visual_height.max(bar_height),
        };
        if self.placed_window == Some((target_rect, true)) {
            return Ok(());
        }
        position_bar(
            self.hwnd,
            self.flyout.as_deref(),
            target_rect,
            SWP_NOCOPYBITS | SWP_NOZORDER,
        )?;
        self.placed_window = Some((target_rect, true));
        Ok(())
    }

    /// The edge watcher has verified the pointer's dwell on this bar.
    pub fn edge_rested(&mut self, gfx: &Gfx, point: POINT) -> Result<()> {
        if self.visible && self.auto_hide && !self.revealed {
            if muelle_shell::tracker::caption_button_at(point, self.bounds) {
                edge_watch::retry_on_move(edge_watch::Target::MenuBar(self.hwnd.0 as isize));
            } else {
                self.hover(gfx, true)?;
            }
        }
        Ok(())
    }

    pub(super) fn sync_outside_click_hook(&mut self) -> Result<()> {
        let needed =
            self.panel_span.width() > 0.0 && self.visible && (!self.auto_hide || self.revealed);
        if needed && self.outside_click_hook.is_none() {
            // SAFETY: This process owns the hook procedure and installs the hook
            // only while the panel is visible.
            let module = unsafe { GetModuleHandleW(None)? };
            let hook = unsafe {
                SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(outside_click_proc),
                    Some(module.into()),
                    0,
                )?
            };
            ISLAND_HOOK_WINDOW.store(self.hwnd.0 as isize, Ordering::Relaxed);
            self.outside_click_hook = Some(hook);
        } else if !needed && let Some(hook) = self.outside_click_hook {
            // SAFETY: This hook was installed by this MenuBar.
            unsafe { UnhookWindowsHookEx(hook)? };
            self.outside_click_hook = None;
            let _ = ISLAND_HOOK_WINDOW.compare_exchange(
                self.hwnd.0 as isize,
                0,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repaint_never_raises_an_unchanged_bar_over_an_open_menu() {
        let bar = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 44,
        };
        for shown in [false, true] {
            assert_eq!(
                placement(Some((bar, shown)), bar, shown),
                Placement::Unchanged
            );
        }
        assert_eq!(
            placement(Some((bar, false)), bar, true),
            Placement::Move(SWP_SHOWWINDOW)
        );
        assert_eq!(
            placement(Some((bar, true)), bar, false),
            Placement::Move(SWP_HIDEWINDOW | SWP_NOZORDER)
        );
    }

    #[test]
    fn closing_a_popup_only_defers_a_shrink_on_the_same_display() {
        let popup = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 460,
        };
        let bar = RECT {
            bottom: 44,
            ..popup
        };
        let old = Some((popup, true));
        assert_eq!(placement(old, bar, true), Placement::DeferShrink);
        for other in [
            RECT { left: 1, ..bar },
            RECT { top: 1, ..bar },
            RECT { right: 1280, ..bar },
        ] {
            assert_eq!(
                placement(old, other, true),
                Placement::Move(SET_WINDOW_POS_FLAGS(0))
            );
        }
        assert_eq!(
            placement(Some((bar, true)), popup, true),
            Placement::Move(SET_WINDOW_POS_FLAGS(0))
        );
    }
}
