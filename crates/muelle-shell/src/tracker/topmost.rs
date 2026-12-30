//! Windows may restore ordinary apps immediately behind a topmost bar after
//! Show Desktop, giving them the same "always on top" flag (Muelle #374).

use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, GetWindowThreadProcessId, HWND_NOTOPMOST, IsIconic,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
        SetWindowPos, WS_EX_TOPMOST,
    },
};

use super::{TrackedWindow, WindowTracker, foreground_window};

#[derive(Clone, Copy)]
struct State {
    pid: u32,
    minimized: bool,
    topmost: bool,
}

fn read(hwnd: isize) -> Option<State> {
    let hwnd = HWND(hwnd as *mut _);
    let mut pid = 0;
    // SAFETY: Read-only queries. A closed window has no owning process.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (pid != 0).then(|| State {
            pid,
            minimized: IsIconic(hwnd).as_bool(),
            topmost: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0,
        })
    }
}

pub fn is_topmost(hwnd: isize) -> bool {
    read(hwnd).is_some_and(|state| state.topmost)
}

impl WindowTracker {
    /// Remember only tracked apps that were ordinary before minimizing.
    pub fn note_minimize(&mut self, hwnd: isize) {
        if let Some(state) = read(hwnd) {
            self.record_minimize(hwnd, state);
        }
    }

    fn record_minimize(&mut self, hwnd: isize, state: State) {
        if state.topmost {
            self.ordinary.remove(&hwnd);
        } else {
            self.ordinary.insert(hwnd, state.pid);
        }
    }

    #[must_use]
    pub fn has_pending_restores(&self) -> bool {
        !self.ordinary.is_empty()
    }

    /// Run once after the shell's restore sequence settles. Keep foreground
    /// and stacking order intact without changing any window's size or focus.
    pub fn settle_restored(&mut self, windows: &[TrackedWindow]) {
        if self.ordinary.is_empty() {
            return;
        }
        let stuck = self.restored_targets(windows, read);
        if stuck.is_empty() {
            return;
        }
        let front = foreground_window();
        let anchor =
            windows.iter().any(|w| w.hwnd == front) && !stuck.iter().any(|&(h, _)| h == front);
        // The list is front to back. Insert at the same position in reverse.
        for (hwnd, pid) in stuck.into_iter().rev() {
            if !read(hwnd).is_some_and(|s| s.pid == pid && s.topmost && !s.minimized) {
                continue;
            }
            let after = if anchor && read(front).is_some_and(|s| !s.topmost && !s.minimized) {
                HWND(front as *mut _)
            } else {
                HWND_NOTOPMOST
            };
            // SAFETY: Only change z-order. Never activate, move or resize.
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd as *mut _),
                    Some(after),
                    0,
                    0,
                    0,
                    0,
                    SWP_ASYNCWINDOWPOS
                        | SWP_NOACTIVATE
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOOWNERZORDER,
                );
            }
        }
    }

    fn restored_targets(
        &mut self,
        windows: &[TrackedWindow],
        state: impl Fn(isize) -> Option<State>,
    ) -> Vec<(isize, u32)> {
        self.ordinary
            .retain(|hwnd, _| windows.iter().any(|w| w.hwnd == *hwnd));
        let mut stuck = Vec::new();
        for window in windows {
            let hwnd = window.hwnd;
            let Some(&pid) = self.ordinary.get(&hwnd) else {
                continue;
            };
            if let Some(current) = state(hwnd).filter(|s| s.pid == pid) {
                if current.minimized {
                    continue;
                }
                if current.topmost {
                    stuck.push((hwnd, pid));
                }
            }
            // Consume the first restore, including ordinary ones. A later
            // explicit "always on top" request belongs to the user.
            self.ordinary.remove(&hwnd);
        }
        stuck
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(hwnd: isize) -> TrackedWindow {
        TrackedWindow {
            hwnd,
            app_id: String::new(),
            minimized: false,
        }
    }

    const ORDINARY: State = State {
        pid: 9,
        minimized: false,
        topmost: false,
    };
    const TOP: State = State {
        topmost: true,
        ..ORDINARY
    };

    #[test]
    fn only_accidentally_topmost_restores_are_repaired_in_z_order() {
        let mut tracker = WindowTracker::default();
        tracker.record_minimize(1, ORDINARY);
        tracker.record_minimize(2, TOP);
        tracker.record_minimize(3, ORDINARY);
        tracker.record_minimize(4, ORDINARY);
        let windows = [window(3), window(2), window(1), window(4), window(5)];
        let stuck = tracker.restored_targets(&windows, |hwnd| {
            Some(if hwnd == 4 { ORDINARY } else { TOP })
        });
        assert_eq!(stuck, [(3, 9), (1, 9)]);
        assert!(!tracker.has_pending_restores());
        assert!(tracker.restored_targets(&windows, |_| Some(TOP)).is_empty());
    }

    #[test]
    fn pending_restores_wait_for_minimized_apps_and_drop_stale_handles() {
        let mut tracker = WindowTracker::default();
        for hwnd in 1..=4 {
            tracker.record_minimize(hwnd, ORDINARY);
        }
        let windows = [window(1), window(2), window(3)];
        let stuck = tracker.restored_targets(&windows, |hwnd| match hwnd {
            1 => Some(State {
                minimized: true,
                ..TOP
            }),
            2 => Some(State { pid: 10, ..TOP }),
            _ => None,
        });
        assert!(stuck.is_empty());
        assert!(tracker.has_pending_restores());
        let windows = [window(1), window(2), window(3), window(4)];
        assert_eq!(tracker.restored_targets(&windows, |_| Some(TOP)), [(1, 9)]);
        assert!(!tracker.has_pending_restores());
    }
}
