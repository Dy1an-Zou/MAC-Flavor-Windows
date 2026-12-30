//! Restyle only a *visible* ShellExperienceHost toast. Windows remains the
//! sole notification owner. No listening permission, history, database,
//! synthetic click, injected code or replacement of the system notification.
mod handoff;
pub(crate) use handoff::{recover, watch};
mod skin;
#[cfg(test)]
mod tests;
mod visible;
use super::App;
use anyhow::Result;
use muelle_shell::{
    system::{self, Monitor},
    tracker,
};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    UI::WindowsAndMessaging::{
        EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
        EVENT_OBJECT_UNCLOAKED, GetClassNameW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, KillTimer, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SetTimer, SetWindowPos, WM_APP,
    },
};

pub(super) const TIMER: usize = 0x4d46_4e54;
const GUARD: Duration = Duration::from_millis(1100);

/// Only a deliberate gesture on this card can request a shell operation.
/// Native means restore without invoking anything (e.g. a secondary click).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Open,
    Options,
    Dismiss,
    Native,
}

/// Position the shell frame. Windows already supplies a transparent 30 DIP
/// top inset and 16 DIP side margin inside that frame. Avoid double-reserving
/// the menu bar on displays whose work area already excludes it.
fn position(m: &Monitor, r: RECT, menu: bool) -> Option<POINT> {
    let px = |dip: f32| (dip * m.scale).round() as i32;
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let x = m.work_right - w;
    let y = (m.work_top - px(15.)).max(m.screen.top + px(if menu { 14. } else { 0. }));
    ((px(260.)..=px(570.)).contains(&w)
        && h >= px(60.)
        && x >= m.work_left
        && y + h <= m.work_bottom)
        .then_some(POINT { x, y })
}

fn shell_binary(p: &str, windows: &Path) -> bool {
    [
        "ShellExperienceHost_cw5n1h2txyewy\\ShellExperienceHost.exe",
        "MicrosoftWindows.Client.CBS_cw5n1h2txyewy\\ShellHost.exe",
    ]
    .iter()
    .any(|suffix| {
        windows
            .join("SystemApps")
            .join(suffix)
            .to_string_lossy()
            .eq_ignore_ascii_case(p)
    })
}
fn shell_identity(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    if !core_window(hwnd) {
        return None;
    }
    // SAFETY: Read the process id separately, validating the executable
    // at the time of use even if the original handle has been recycled.
    unsafe {
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0 || pid == std::process::id() {
            return None;
        }
    }
    let path = tracker::process_image(pid)?;
    shell_binary(&path, Path::new(&std::env::var_os("SystemRoot")?)).then_some(pid)
}
fn core_window(hwnd: HWND) -> bool {
    let mut buf = [0u16; 128];
    // SAFETY: bounded class name query on the event HWND.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    buf[..n as usize]
        .iter()
        .copied()
        .eq("Windows.UI.Core.CoreWindow".encode_utf16())
}

pub(super) const NOTICE: u32 = WM_APP + 0x433;
thread_local! {
    // An out-of-context callback runs on the installing UI thread.
    static HOST:std::cell::Cell<isize>=const{std::cell::Cell::new(0)};
    static LOCKED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}

pub(super) fn session_locked(locked: bool) {
    HOST.set(0);
    LOCKED.set(locked);
}

// Windows 11 often uncloaks an empty frame, then sets its real bounds
// roughly a tenth of a second later. Follow only that HWND's location events.
// No per-move shell queries or permanent notification polling.
pub(super) fn observe(event: u32, hwnd: HWND) -> bool {
    if hwnd.is_invalid() || LOCKED.get() {
        return false;
    }
    let key = hwnd.0 as isize;
    match event {
        EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED if core_window(hwnd) && known_banner(hwnd) => {
            HOST.set(key);
            true
        }
        EVENT_OBJECT_LOCATIONCHANGE => HOST.get() == key,
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_CLOAKED if HOST.get() == key => {
            HOST.set(0);
            true
        }
        _ => false,
    }
}

fn known_banner(hwnd: HWND) -> bool {
    let mut buf = [0u16; 80];
    // SAFETY: Only the public caption of the verified shell window.
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    matches!(
        String::from_utf16_lossy(&buf[..len as usize]).trim(),
        "新通知"
            | "新建通知"
            | "New notification"
            | "New Notification"
            | "新しい通知"
            | "新規通知"
            | "새 알림"
            | "Nouvelle notification"
            | "Neue Benachrichtigung"
            | "Nueva notificación"
            | "Nova notificação"
            | "Nuova notifica"
            | "Новое уведомление"
            | "Nowe powiadomienie"
            | "Nieuwe melding"
            | "إعلام جديد"
    )
}
fn visible_rect(hwnd: HWND, pid: u32) -> Option<RECT> {
    let mut owner = 0;
    let mut r = RECT::default();
    let mut cloaked = 0u32;
    // SAFETY: Read-only checks on borrowed handles. Check identity on every
    // lifetime boundary as Shell reuses the same hwnd between notifications.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner != pid || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        GetWindowRect(hwnd, &mut r).ok()?;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .ok()?;
    }
    (cloaked == 0 && r.right > r.left && r.bottom > r.top).then_some(r)
}

fn place(hwnd: HWND, rect: RECT, menu: bool) -> Option<(POINT, f32)> {
    let m = system::monitor_at(POINT {
        x: rect.right - 1,
        y: rect.top + (rect.bottom - rect.top) / 2,
    })?;
    let pt = position(&m, rect, menu)?;
    if rect.left != pt.x || rect.top != pt.y {
        // SAFETY: Only a validated notification. Do not resize, re-order,
        // activate, change styles, hide or wait on a foreign window thread.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                pt.x,
                pt.y,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .ok()?;
    }
    Some((pt, m.scale))
}

pub(super) struct Banner {
    hwnd: HWND,
    pid: u32,
    input: HWND,
    menu: bool,
    expected: POINT,
    scale: f32,
    original: RECT,
    reader: Option<visible::Reader>,
    overlay: Option<handoff::Preview>,
    last: Option<visible::Card>,
    checked: Instant,
    last_move: Instant,
}

impl Drop for Banner {
    fn drop(&mut self) {
        // SAFETY: Only stop our own timer. Dropping the sender retires the reader.
        unsafe {
            let _ = KillTimer(Some(self.input), TIMER);
        }
    }
}

impl Banner {
    pub(super) fn is_host(&self, hwnd: HWND) -> bool {
        self.hwnd == hwnd
    }
    pub(super) fn restore(&mut self) {
        if let Some(mut preview) = self.overlay.take() {
            preview.restore_to(POINT {
                x: self.original.left,
                y: self.original.top,
            });
        }
        if visible_rect(self.hwnd, self.pid).is_some_and(|r| {
            r.left == self.expected.x
                && r.top == self.expected.y
                && r.right - r.left == self.original.right - self.original.left
                && r.bottom - r.top == self.original.bottom - self.original.top
        }) && known_banner(self.hwnd)
        {
            // SAFETY: Restore only an unchanged frame that we moved ourselves.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    self.original.left,
                    self.original.top,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }
    fn start(previous: &mut Option<Self>, input: HWND, hwnd: HWND, menu: bool) -> Option<Self> {
        let pid = shell_identity(hwnd)?;
        let original = visible_rect(hwnd, pid)?;
        if !known_banner(hwnd) {
            return None;
        }
        // A previous host shares our timer id. Retire it before arming the new one.
        *previous = None;
        // SAFETY: The timer belongs to the dock. No window changes on failure.
        if unsafe { SetTimer(Some(input), TIMER, 40, None) } == 0 {
            return None;
        }
        let Some((expected, scale)) = place(hwnd, original, menu) else {
            // SAFETY: Release the timer we just created.
            unsafe {
                let _ = KillTimer(Some(input), TIMER);
            }
            return None;
        };
        // Keep system controls and text in high contrast or with a screen reader.
        let reader = if crate::menu::needs_native_menu() {
            None
        } else {
            visible::reader(hwnd, pid)
        };
        Some(Self {
            hwnd,
            pid,
            input,
            menu,
            expected,
            scale,
            original,
            reader,
            overlay: None,
            last: None,
            checked: Instant::now(),
            last_move: Instant::now(),
        })
    }
    fn refresh(&mut self, app: &mut App) -> Result<bool> {
        let Some(r) = visible_rect(self.hwnd, self.pid) else {
            return Ok(false);
        };
        if !app.config.mac_notifications {
            self.restore();
            return Ok(false);
        }
        let r = if let Some(preview) = &mut self.overlay {
            let home = preview.home();
            let valid = preview.advance(
                r,
                self.menu != app.config.menu_bar || handoff::requires_native(self.hwnd),
            );
            let action = if valid && self.checked.elapsed() <= GUARD {
                preview.take_action()
            } else {
                Some(Action::Native)
            };
            if let Some(action) = action {
                // Drop queues restoration before the worker can open a menu.
                // Retire the reader after this one gesture, including on failure.
                self.overlay = None;
                if let (Some((tx, _)), Some(card)) = (self.reader.take(), self.last.take())
                    && action != Action::Native
                {
                    let _ = tx.send(visible::Click::new(action, card, home));
                }
                self.last_move = Instant::now();
                return Ok(true);
            }
            home
        } else {
            r
        };
        if self.menu != app.config.menu_bar || (r.left, r.top) != (self.expected.x, self.expected.y)
        {
            self.overlay = None;
            self.last = None;
            if self.last_move.elapsed() < Duration::from_millis(200) {
                return Ok(true);
            }
            if !known_banner(self.hwnd) {
                return Ok(false);
            }
            let Some((pt, scale)) = place(self.hwnd, r, app.config.menu_bar) else {
                return Ok(false);
            };
            self.menu = app.config.menu_bar;
            if r.left != self.expected.x || r.top != self.expected.y {
                self.original = r;
            }
            self.expected = pt;
            self.scale = scale;
            self.last_move = Instant::now();
            return Ok(true);
        }
        if self
            .last
            .as_ref()
            .is_some_and(|card| !card.fits(r, self.scale))
        {
            self.overlay = None;
            self.last = None;
        }
        let Some((_, rx)) = &self.reader else {
            return Ok(true);
        };
        let mut incoming = None;
        loop {
            match rx.try_recv() {
                Ok(card) => incoming = Some(card),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(false),
            }
        }
        let Some(card) = incoming else {
            if self.checked.elapsed() > GUARD {
                self.overlay = None;
                self.last = None;
            }
            return Ok(true);
        };
        self.checked = Instant::now();
        let card = card
            .map(|mut c| {
                if let Some(preview) = &self.overlay {
                    c.rect = preview.local_rect(c.rect);
                }
                c
            })
            .filter(|c| c.fits(r, self.scale));
        if self.last == card {
            return Ok(true);
        }
        if self.overlay.is_some() {
            // A changed or partially replaced notification must requalify
            // from the real on-screen shell, never from stale preview data.
            self.overlay = None;
            self.last = None;
            self.last_move = Instant::now();
            return Ok(true);
        }
        self.last = card;
        let Some(current) = self.last.as_ref() else {
            self.overlay = None;
            return Ok(true);
        };
        if handoff::requires_native(self.hwnd) {
            self.reader = None;
            self.last = None;
            return Ok(true);
        }
        let icon = app
            .names
            .iter()
            .find(|(_, name)| name.eq_ignore_ascii_case(&current.sender))
            .and_then(|(id, _)| app.icons.get(id, ""))
            .map(|v| &v.icon);
        let surface = skin::Overlay::create(
            &app.gfx,
            current,
            icon,
            self.scale,
            crate::appearance::menu_bar().light,
        )?;
        self.overlay = Some(handoff::Preview::new(surface, self.hwnd, self.pid, r));
        Ok(true)
    }
}

impl App {
    pub(super) fn toast_event(&mut self) -> Result<()> {
        // Read the latest observed handle, never a handle from the posted
        // message. The shell identity and geometry are verified in start().
        let hwnd = HWND(HOST.get() as _);
        if hwnd.is_invalid() {
            self.banner = None;
        } else if self.config.mac_notifications
            && self.banner.as_ref().is_none_or(|b| !b.is_host(hwnd))
            && let Some(b) = Banner::start(&mut self.banner, self.input, hwnd, self.config.menu_bar)
        {
            self.banner = Some(b);
        }
        Ok(())
    }
    pub(super) fn toast_tick(&mut self) -> Result<()> {
        if let Some(mut banner) = self.banner.take() {
            if banner.refresh(self)? {
                self.banner = Some(banner);
            }
        } else {
            // SAFETY: A final stale tick may already have been queued.
            unsafe {
                let _ = KillTimer(Some(self.input), TIMER);
            }
        }
        Ok(())
    }
}
