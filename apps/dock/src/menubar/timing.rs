//! All startup times start at App::start_menu_bar. "operable" requires a
//! dispatcher turn and a placed, visible hit target. A commit is not a click.
use super::MenuBar;
use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};
use windows::Win32::{
    System::SystemInformation::GetTickCount,
    UI::WindowsAndMessaging::{GetMessageTime, WM_LBUTTONDOWN, WM_LBUTTONUP},
};

static TRACE: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("MFW_MENU_TIMING").is_some_and(|v| v == "1"));

pub(super) fn timed<T>(total: &mut Duration, operation: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = operation();
    *total += start.elapsed();
    result
}

#[derive(Default)]
pub(super) struct Metrics {
    pub reserve: Duration,
    pub requests: u64,
    pub local: u64,
    pub full: u64,
    pub skipped: u64,
    pub failed: u64,
    started: Option<Instant>,
    prepared: bool,
}

impl Metrics {
    pub(super) fn report(&self, mirror: bool) {
        if *TRACE {
            muelle_shell::log::line(&format!(
                "menubar render mirror={mirror} requests={} local={} replaced={} skipped={} failed_local={} reserve_us={}",
                self.requests,
                self.local,
                self.full,
                self.skipped,
                self.failed,
                self.reserve.as_micros()
            ));
        }
    }
}

impl MenuBar {
    pub(crate) fn arm_startup_probe(&mut self, started: Instant) {
        self.metrics.started = Some(started);
        self.metrics.prepared = false;
        self.input_feed.notify();
    }

    pub(super) fn note_startup_progress(&mut self, after_input: bool) {
        let Some(started) = self.metrics.started else {
            return;
        };
        if self.look.is_none() || self.mirrors.iter().any(|b| b.look.is_none()) {
            return;
        }
        let mut visible = 0usize;
        for bar in std::iter::once(&*self)
            .chain(self.mirrors.iter())
            .filter(|b| b.shown())
        {
            let zones = super::window::hit_zones(bar.hwnd.0 as isize);
            if !bar.placed_window.is_some_and(|(_, on)| on)
                || zones.bar_bottom <= zones.bar_top
                || (bar.heading_hits.is_empty()
                    && !bar
                        .zones
                        .iter()
                        .any(|(_, _, a)| *a != super::Action::InputLanguage || bar.input_ready()))
            {
                return;
            }
            visible += 1;
        }
        if !self.metrics.prepared {
            let phase = if visible == 0 {
                "prepared_hidden"
            } else {
                "operable"
            };
            muelle_shell::log::line(&format!(
                "menubar startup {phase}_us={} displays={} visible={visible} reserve_us={} sync_input={}",
                started.elapsed().as_micros(),
                self.mirrors.len() + 1,
                self.metrics.reserve.as_micros(),
                self.input_feed.sync
            ));
            self.metrics.prepared = true;
        }
        if after_input
            && self.input_feed.settled
            && self.mirrors.iter().all(|bar| {
                bar.look.as_ref().and_then(|look| look.input.as_ref())
                    == self.look.as_ref().and_then(|look| look.input.as_ref())
            })
        {
            muelle_shell::log::line(&format!(
                "menubar startup ready_us={} input_worker_or_sync_us={} visible={visible} sync_input={}",
                started.elapsed().as_micros(),
                self.input_feed.read_time.unwrap_or_default().as_micros(),
                self.input_feed.sync,
            ));
            self.metrics.started = None;
        }
    }
}

/// Opt-in, both displays. Measure queue latency separately from dispatch
/// duration. Neither measures the time at which pixels reach the panel.
pub(super) struct Click {
    started: Instant,
    queue_ms: u32,
    message: u32,
    mirror: bool,
}

impl Click {
    pub(super) fn start(message: u32, mirror: bool) -> Option<Self> {
        if !matches!(message, WM_LBUTTONDOWN | WM_LBUTTONUP) || !*TRACE {
            return None;
        }
        // SAFETY: Query the timestamp of the dequeued message on its own UI thread.
        let queue_ms = unsafe { GetTickCount().wrapping_sub(GetMessageTime() as u32) };
        Some(Self {
            started: Instant::now(),
            queue_ms,
            message,
            mirror,
        })
    }
}

impl Drop for Click {
    fn drop(&mut self) {
        let us = self.started.elapsed().as_micros();
        muelle_shell::log::line(&format!(
            "menubar click up={} mirror={} queue_ms={} handler_us={} dispatch_end_us={}",
            self.message == WM_LBUTTONUP,
            self.mirror,
            self.queue_ms,
            us,
            u128::from(self.queue_ms) * 1000 + us,
        ));
    }
}
