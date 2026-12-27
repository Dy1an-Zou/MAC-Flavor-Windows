use super::super::ROOM_TIMER;
use super::*;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
    WindowsAndMessaging::{KillTimer, SetTimer},
};

impl Board {
    pub(super) fn in_scene(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.x) / (self.scale * 2.),
            ((y - self.y) / self.scale - life::TOP) * 0.5,
        )
    }
    pub fn refresh_prefs(&mut self, prefs: Preferences, failed: bool) {
        if self.failed != failed {
            self.failed = failed;
            self.redraw = true;
        }
        if self.life.prefs != prefs && self.life.editor.is_none() {
            if prefs.bees != self.life.prefs.bees {
                self.view = if prefs.bees { View::Bees } else { View::Living };
            }
            self.life.prefs = prefs;
            self.redraw = true;
        }
    }
    pub fn schedule(&mut self, visible: bool, motion: bool) {
        let rate = if !visible {
            0
        } else if self.view == View::Living && motion {
            self.life.frame_ms()
        } else if self.view == View::Bees && self.playing {
            120
        } else {
            0
        };
        if self.rate == rate {
            return;
        }
        // SAFETY: This timer belongs only to the current dock bar. Its
        // handler checks the currently mounted panel even after cancellation.
        unsafe {
            if self.rate != 0 {
                let _ = KillTimer(Some(self.hwnd), ROOM_TIMER);
            }
            self.last = Instant::now();
            self.rate = if rate != 0 && SetTimer(Some(self.hwnd), ROOM_TIMER, rate, None) != 0 {
                rate
            } else {
                0
            };
        }
    }
    pub fn suspend(&mut self) {
        self.schedule(false, false);
        if self.life.release(None) {
            self.end_capture();
        }
    }
    fn labels(
        &self,
    ) -> (
        life::Place,
        Option<life::Place>,
        life::Pose,
        bool,
        bool,
        &'static str,
    ) {
        let l = &self.life;
        (
            l.showing(),
            l.heading(),
            l.pose,
            l.visiting(),
            l.follow,
            l.status(),
        )
    }
    fn redraw_panel(&mut self, gfx: &Gfx, art: &Art) -> Result<()> {
        self.update(
            gfx,
            art,
            self.snapshot.clone(),
            true,
            chrono::Utc::now().timestamp(),
        )
    }
    pub fn tick(&mut self, gfx: &Gfx, art: &Art) -> Result<()> {
        if self.rate == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(0.10 + 0.001 * self.rate as f32);
        self.last = now;
        self.advance(gfx, art, dt)
    }
    pub(in crate::menubar::hive) fn advance(
        &mut self,
        gfx: &Gfx,
        art: &Art,
        dt: f32,
    ) -> Result<()> {
        if self.view == View::Bees && self.playing {
            self.progress += dt * [1., 2., 0.5][self.speed];
            if self.progress >= 1.8 {
                self.progress = 0.;
                if let Some(i) = self.selected_event().filter(|&i| i > 0) {
                    self.set_cursor(Some(i - 1));
                    if i == 1 {
                        self.playing = false;
                    }
                } else {
                    self.playing = false;
                }
                return self.redraw_panel(gfx, art);
            }
            return Ok(());
        }
        if self.view != View::Living || self.life.frame_ms() == 0 {
            return Ok(());
        }
        let before = self.labels();
        self.life.step(dt);
        if before != self.labels() {
            self.redraw_panel(gfx, art)
        } else {
            self.scene.draw(gfx, art, &self.life)
        }
    }
    pub fn press(&mut self, gfx: &Gfx, art: &Art, x: f32, y: f32) -> Result<bool> {
        if self.view != View::Living || self.life.editor.is_none() {
            return Ok(false);
        }
        let (u, v) = self.in_scene(x, y);
        if !self.life.press(u, v) {
            return Ok(false);
        }
        // The test harness exercises these same handlers without taking
        // capture from the user's input desktop.
        if !cfg!(test) {
            // SAFETY: owner HWND on the bar's own thread, only during a drag.
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        self.redraw_panel(gfx, art)?;
        Ok(true)
    }
    pub fn drag(&mut self, gfx: &Gfx, art: &Art, x: f32, y: f32) -> Result<bool> {
        if !self.life.dragging() {
            return Ok(false);
        }
        let (u, v) = self.in_scene(x, y);
        if self.life.drag(u, v) {
            self.scene.draw(gfx, art, &self.life)?;
        }
        Ok(true)
    }
    fn end_capture(&self) {
        // SAFETY: Clear our own drag state first. Never release another HWND.
        if !cfg!(test) && unsafe { GetCapture() } == self.hwnd {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }
    pub fn release(&mut self, gfx: &Gfx, art: &Art, p: Option<(f32, f32)>) -> Result<bool> {
        let end = p.map(|(x, y)| self.in_scene(x, y));
        if !self.life.release(end) {
            return Ok(false);
        }
        self.end_capture();
        self.redraw_panel(gfx, art)?;
        Ok(true)
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        self.suspend();
    }
}
