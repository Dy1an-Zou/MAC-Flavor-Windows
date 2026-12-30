//! The Windows notification tray can be above every normal topmost HWND.
//! Show only a confirmed text preview. A committed, unoccluded surface, a
//! restore-capable guard and a free edge are all required. Hover never
//! hands off the preview. Restore the shell before any explicit action.
use super::{Action, known_banner, shell_identity, skin, visible_rect};
use muelle_shell::system;
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, POINT, RECT, WAIT_OBJECT_0},
        System::Threading::{
            CreateEventW, EVENT_MODIFY_STATE, OpenEventW, ResetEvent, SYNCHRONIZATION_SYNCHRONIZE,
            SetEvent, WaitForSingleObject,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{
                FindWindowExW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
                SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
                SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WindowFromPoint,
            },
        },
    },
    core::{HSTRING, Owned, w},
};
use windows_future::AsyncStatus;

fn event_name(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\MAC-Flavor-Windows.Toast.{pid}"))
}

/// The existing watchdog keeps this one-bit, process-scoped signal alive.
/// No text or window handles are persisted or passed to the watchdog.
pub(crate) fn watch(pid: u32) -> Option<Owned<HANDLE>> {
    // SAFETY: manual-reset, unsignalled, local to this user's session.
    unsafe {
        Some(Owned::new(
            CreateEventW(None, true, false, &event_name(pid)).ok()?,
        ))
    }
}

fn right_edge() -> i32 {
    // SAFETY: Queried in physical coordinates on the dock's PMv2 UI thread.
    unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) }
}

fn aside(edge: i32) -> i32 {
    edge.saturating_add(8)
}

fn post(hwnd: HWND, x: i32, y: i32) -> bool {
    // SAFETY: Only called for a validated shell toast. Neither focus, owner,
    // styles, size, visibility nor z order of the shell window is changed.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        )
        .is_ok()
    }
}

pub(crate) fn recover(pid: u32) {
    // SAFETY: The watchdog only inspects the shell after a presentation was
    // armed by that exact dock. Restore this thread's previous DPI context.
    unsafe {
        let Ok(handle) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &event_name(pid)) else {
            return;
        };
        let signal = Owned::new(handle);
        if WaitForSingleObject(*signal, 0) != WAIT_OBJECT_0 {
            return;
        }
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if previous.is_invalid() {
            return;
        }
        let edge = right_edge();
        let mut prev = None;
        for _ in 0..256 {
            let Ok(h) = FindWindowExW(None, prev, w!("Windows.UI.Core.CoreWindow"), None) else {
                break;
            };
            prev = Some(h);
            if !known_banner(h) {
                continue;
            }
            let Some(owner) = shell_identity(h) else {
                continue;
            };
            let Some(r) = visible_rect(h, owner) else {
                continue;
            };
            if r.left != aside(edge) {
                continue;
            }
            let Some(m) = system::monitor_at(POINT {
                x: edge - 1,
                y: r.top + 1,
            }) else {
                continue;
            };
            if let Some(p) = super::position(&m, r, false) {
                post(h, p.x, p.y);
            }
            break;
        }
        let _ = SetThreadDpiAwarenessContext(previous);
    }
}

pub(super) fn native_for(focus: bool, cursor: Option<POINT>, accessibility: bool) -> bool {
    focus || cursor.is_none() || accessibility
}

pub(super) fn requires_native(hwnd: HWND) -> bool {
    let mut pt = POINT::default();
    // SAFETY: Only test input desktop availability. Never use the cursor's
    // coordinates to decide which appearance the user should see.
    unsafe {
        let cursor = GetCursorPos(&mut pt).ok().map(|_| pt);
        native_for(
            GetForegroundWindow() == hwnd,
            cursor,
            crate::menu::needs_native_menu(),
        )
    }
}

pub(super) struct Preview {
    surface: skin::Overlay,
    host: HWND,
    pid: u32,
    home: RECT,
    edge: i32,
    started: Instant,
    active: Option<(Owned<HANDLE>, Instant)>,
}

impl Preview {
    pub(super) fn new(surface: skin::Overlay, host: HWND, pid: u32, home: RECT) -> Self {
        Self {
            surface,
            host,
            pid,
            home,
            edge: right_edge(),
            started: Instant::now(),
            active: None,
        }
    }

    fn owns(&self, r: RECT) -> bool {
        self.active.is_some() && r.left == aside(self.edge) && r.top == self.home.top
    }

    fn same_size(&self, r: RECT) -> bool {
        r.right - r.left == self.home.right - self.home.left
            && r.bottom - r.top == self.home.bottom - self.home.top
    }

    /// A stale UIA sample may have been read just before the move. Only
    /// normalise that one known translation. The regular fit test still
    /// rejects partial slides, unrelated elements and size changes.
    pub(super) fn local_rect(&self, r: RECT) -> RECT {
        if self.active.is_some() && r.left >= aside(self.edge) {
            let dx = aside(self.edge) - self.home.left;
            RECT {
                left: r.left.saturating_sub(dx),
                right: r.right.saturating_sub(dx),
                ..r
            }
        } else {
            r
        }
    }

    pub(super) fn home(&self) -> RECT {
        self.home
    }

    pub(super) fn take_action(&self) -> Option<Action> {
        self.surface.take_action()
    }

    /// Wait for an actual compositor commit. Never set aside a banner on
    /// another monitor, on failure, or if a competing window covers us.
    pub(super) fn advance(&mut self, r: RECT, yield_native: bool) -> bool {
        if yield_native
            || !self.same_size(r)
            || self.edge != right_edge()
            || self.home.right > self.edge
            || !known_banner(self.host)
            || !self.surface.alive()
        {
            return false;
        }
        let center = POINT {
            x: (self.home.left + self.home.right) / 2,
            y: (self.home.top + self.home.bottom) / 2,
        };
        // SAFETY: read-only physical hit-test, no synthesized input.
        let hit = unsafe { WindowFromPoint(center) };
        if let Some((_, time)) = &self.active {
            return if self.owns(r) {
                hit == self.surface.hwnd
            } else {
                r == self.home && time.elapsed() < Duration::from_millis(180)
            };
        }
        if r != self.home
            || self.started.elapsed() > Duration::from_millis(450)
            || (hit != self.host && hit != self.surface.hwnd)
        {
            return false;
        }
        match self.surface.status() {
            Some(AsyncStatus::Completed) => (),
            Some(AsyncStatus::Started) => return true,
            _ => return false,
        }
        if system::monitor_at(center).is_none_or(|m| m.screen.right != self.edge)
            || visible_rect(self.host, self.pid) != Some(self.home)
        {
            return false;
        }
        // SAFETY: Open (never create) the guard's process-scoped event.
        let signal = unsafe {
            let Ok(handle) = OpenEventW(EVENT_MODIFY_STATE, false, &event_name(std::process::id()))
            else {
                return false;
            };
            let signal = Owned::new(handle);
            if SetEvent(*signal).is_err() {
                return false;
            }
            signal
        };
        self.active = Some((signal, Instant::now()));
        post(self.host, aside(self.edge), self.home.top)
    }

    pub(super) fn restore_to(&mut self, point: POINT) {
        if let Some((signal, _)) = &self.active {
            if let Some(r) = visible_rect(self.host, self.pid)
                && known_banner(self.host)
                && (self.owns(r) || r == self.home)
            {
                // Also queue the return if the first asynchronous move is
                // still in flight. Do not leave the original out of reach.
                if post(self.host, point.x, point.y) {
                    self.active = None;
                }
                return;
            }
            // SAFETY: The shell has already withdrawn or re-positioned its HWND.
            unsafe {
                let _ = ResetEvent(**signal);
            }
            self.active = None;
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.restore_to(POINT {
            x: self.home.left,
            y: self.home.top,
        });
    }
}
