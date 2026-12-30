mod flyouts;
mod focus;
pub use focus::{PanelFocus, take_focus_from_panel};
mod programs;
pub(crate) use programs::canonical_program_path;
mod panels;
pub use panels::{Origin, Side, StartAnchor, follow_start};

use std::sync::OnceLock;
#[cfg(test)]
use std::time::{Duration, Instant};
#[cfg(test)]
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{VK_B, VK_SPACE},
    WindowsAndMessaging::WS_EX_TOOLWINDOW,
};

use thiserror::Error;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, WPARAM},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::CoTaskMemFree,
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode},
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_D,
                VK_LMENU, VK_LWIN, VK_N, VK_R, VK_RWIN, VK_TAB, VK_W,
            },
            Shell::{
                Common::ITEMIDLIST, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, FindWindowW, GWL_EXSTYLE, GetForegroundWindow,
                GetShellWindow, GetWindowLongW, GetWindowThreadProcessId, IsIconic, IsWindow,
                IsWindowVisible, PostMessageW, SC_TASKLIST, SMTO_ABORTIFHUNG, SW_MINIMIZE,
                SW_RESTORE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOOWNERZORDER, SWP_NOSIZE, SendMessageTimeoutW, SetForegroundWindow,
                SetWindowPos, ShowWindowAsync, SwitchToThisWindow, WM_CLOSE, WM_NULL,
                WM_SYSCOMMAND, WS_EX_TOPMOST,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

#[derive(Debug, Error)]
#[error("no se pudo abrir `{id}` (código {code} del shell)")]
pub struct LaunchError {
    id: String,
    code: isize,
}

/// The dock never takes the focus, so Windows may refuse the foreground to the
/// app it starts and open it behind other windows. The click that asked for it
/// was the dock's, which lets the dock hand that right on.
pub(crate) fn allow_foreground() {
    // SAFETY: No pointers; failure only means Windows keeps its default.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Opens `id` with its default verb, as a double-click in File Explorer does,
/// so folders, Downloads and the Recycle Bin open in the file manager the user
/// chose instead of always in File Explorer. With such a replacement, the File
/// Explorer pin opens This PC in it, falling back to File Explorer if it fails.
pub fn open(id: &str) -> Result<(), LaunchError> {
    if is_file_explorer(id)
        && crate::file_manager::is_replaced()
        && shell_execute(PCWSTR::null(), crate::file_manager::THIS_PC, None).is_ok()
    {
        return Ok(());
    }
    shell_execute(PCWSTR::null(), id, None)
}

/// Whether `id` is File Explorer's own program, as the dock pins it.
pub(crate) fn is_file_explorer(id: &str) -> bool {
    std::env::var("WINDIR")
        .is_ok_and(|windir| format!("{windir}\\explorer.exe").eq_ignore_ascii_case(id))
}

/// Opens `id` as administrator, with the UAC prompt, as the taskbar's
/// "Run as administrator" and Ctrl+Shift+click do.
pub fn open_as_admin(id: &str) -> Result<(), LaunchError> {
    shell_execute(w!("runas"), id, None)
}

fn shell_execute(verb: PCWSTR, id: &str, arguments: Option<&str>) -> Result<(), LaunchError> {
    shell_execute_from(verb, id, arguments, HWND::default())
}

/// Give Windows the actual caller without moving a window it already owns.
pub fn open_from(id: &str, origin: Origin) -> Result<(), LaunchError> {
    if is_file_explorer(id)
        && crate::file_manager::is_replaced()
        && shell_execute_from(
            PCWSTR::null(),
            crate::file_manager::THIS_PC,
            None,
            origin.window(),
        )
        .is_ok()
    {
        return Ok(());
    }
    shell_execute_from(PCWSTR::null(), id, None, origin.window())
}

fn shell_execute_from(
    verb: PCWSTR,
    id: &str,
    arguments: Option<&str>,
    owner: HWND,
) -> Result<(), LaunchError> {
    // Launches normally run in Muelle's shell worker/helper. Dismiss a shell
    // panel before asking the new process for focus, just as a taskbar click does.
    if let Some(panel) = flyouts::foreground() {
        let _ = flyouts::dismiss(panel);
    }
    let profile = crate::browser_profiles::Profile::parse(id);
    if crate::browser_profiles::is_profile(id) && profile.is_none() {
        return Err(LaunchError {
            id: id.to_owned(),
            code: windows::Win32::Foundation::E_INVALIDARG.0 as isize,
        });
    }
    let profile_arguments = profile.as_ref().map(|profile| {
        let mut selected = profile.arguments();
        if let Some(arguments) = arguments {
            selected.push(' ');
            selected.push_str(arguments);
        }
        selected
    });
    allow_foreground();
    // SAFETY: Suppresses system modal error popups (e.g. broken shell extensions or missing ordinals).
    unsafe {
        let _ = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
    let resolved = canonical_program_path(profile.as_ref().map_or(id, |profile| profile.executable.as_str()));
    let target = resolved.as_ref();
    let file = HSTRING::from(target);
    let arguments = profile_arguments
        .as_deref()
        .or(arguments)
        .map(HSTRING::from);
    let directory = start_folder(target);
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        hwnd: owner,
        // A disposable caller must finish activation (including DDE) before
        // its thread exits. This does not wait for the launched app to close.
        // SEE_MASK_FLAG_NO_UI suppresses shell error dialogs without hiding UAC prompts.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: arguments
            .as_ref()
            .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
        lpDirectory: directory
            .as_ref()
            .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: The strings live for the duration of the call.
    unsafe { ShellExecuteExW(&mut request) }.map_err(|error| LaunchError {
        id: id.to_owned(),
        code: error.code().0 as isize,
    })
}

/// The folder a program starts in when Muelle opens it: its own, as the
/// "Start in" of the shortcuts the Windows taskbar opens. Without it, the
/// program inherits Muelle's working folder, which can be Muelle's install
/// folder, and some programs look for their files relative to where they
/// start. `None` for anything but a program (`.exe`) in an existing folder:
/// folders, documents, shortcuts and Store apps choose their own.
#[must_use]
pub fn start_folder(program: &str) -> Option<HSTRING> {
    if !crate::tracker::is_program(program) {
        return None;
    }
    let folder = std::path::Path::new(program).parent()?;
    (folder.is_absolute() && folder.is_dir()).then(|| HSTRING::from(folder.as_os_str()))
}

/// Opens `files` with the executable `app`.
pub fn open_with(app: &str, files: &[String]) -> Result<(), LaunchError> {
    let arguments: Vec<String> = files
        .iter()
        .map(|file| crate::command_line::quote(file))
        .collect();
    shell_execute(w!("open"), app, Some(&arguments.join(" ")))
}

/// `true` if the window in front belongs to a program running as
/// administrator (Task Manager, an admin terminal, an installer), or to one
/// the dock cannot even inspect, which is never less privileged.
fn foreground_is_elevated() -> bool {
    // SAFETY: Read-only queries on the foreground window.
    let pid = unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        pid
    };
    process_is_elevated(pid)
}

/// See [`foreground_is_elevated`].
#[must_use]
pub fn process_is_elevated(pid: u32) -> bool {
    // SAFETY: Read-only queries; both handles are closed before returning.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        let _ = CloseHandle(process);
        if !opened {
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        !read || elevation.TokenIsElevated != 0
    }
}

/// Whether Muelle itself runs elevated (cached once: process elevation never
/// changes for the lifetime of the process). Fails closed to `false` so an
/// unreadable token never skips the UIPI focus workaround.
fn self_is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle that does not
        // need closing; `token` is closed before returning.
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut size = 0u32;
            let read = GetTokenInformation(
                token,
                TokenElevation,
                Some((&raw mut elevation).cast()),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(token);
            read && elevation.TokenIsElevated != 0
        }
    })
}

/// UIPI blocks simulated input from an unelevated process only when the
/// foreground window is elevated. When Muelle itself is elevated (built-in
/// Administrator, UAC disabled, or Run as Administrator), `SendInput` already
/// reaches elevated windows without stealing focus to the dock (issue #228).
const fn should_leave_elevated_foreground(self_elevated: bool, foreground_elevated: bool) -> bool {
    !self_elevated && foreground_elevated
}

const fn key_flags(vk: VIRTUAL_KEY, keyup: bool) -> KEYBD_EVENT_FLAGS {
    let mut flags = if keyup {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    if vk.0 == VK_LWIN.0 || vk.0 == VK_RWIN.0 {
        flags.0 |= KEYEVENTF_EXTENDEDKEY.0;
    }
    flags
}

/// Sends `keys` down in order and releases them in reverse order to whichever
/// window currently holds keyboard focus, without changing focus.
///
/// Used for keystrokes aimed at the focused window itself (Space on
/// `Shell_TrayWnd` to open the hidden-icons flyout, Escape on the flyout to
/// close it): focusing the dock first would steal focus away from that target
/// whenever Explorer runs elevated (built-in Administrator, UAC off, LTSC;
/// issue #228).
fn send_keys(keys: &[VIRTUAL_KEY]) {
    let key = |vk: VIRTUAL_KEY, keyup: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: key_flags(vk, keyup),
                ..Default::default()
            },
        },
    };
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&vk| key(vk, false))
        .chain(keys.iter().rev().map(|&vk| key(vk, true)))
        .collect();
    // SAFETY: The array lives for the duration of the call.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

/// Presses a global shell shortcut (`Win+...`) and releases it.
///
/// Windows drops simulated input from an unelevated process aimed at a program
/// running as administrator (UIPI), so with one in front the Windows key did
/// nothing. In that case only, the dock first takes the focus itself, which it
/// may because the user just clicked it, and the keys then go to an ordinary
/// process.
fn tap(keys: &[VIRTUAL_KEY]) {
    if should_leave_elevated_foreground(self_is_elevated(), foreground_is_elevated()) {
        // SAFETY: Looks up the dock's own window and focuses it.
        unsafe {
            if let Ok(dock) = FindWindowW(crate::dock_link::DOCK_WINDOW_CLASS, None) {
                bring_to_front(dock);
            }
        }
    }
    send_keys(keys);
}

/// Opens Start beside the dock icon at `anchor`, on that icon's display.
pub fn open_start_menu_from(anchor: StartAnchor) {
    panels::arm_start(anchor);
    open_start_menu();
}

/// Whether `window` is Start's own window, which Windows shows (uncloaks)
/// when Start opens and hides (cloaks) when it closes.
pub fn is_start_window(window: HWND) -> bool {
    panels::is_start_window(window)
}

/// Whether Start is showing, for a check after a show or hide event of its
/// window was missed.
pub fn start_is_shown() -> bool {
    panels::start_is_shown()
}

/// A point on the display Start shows on.
pub fn start_point() -> Option<POINT> {
    panels::start_point()
}

/// A window was hidden (`EVENT_OBJECT_CLOAKED`): Start's host goes back to
/// where Windows keeps it, if Start was opened on another display.
pub fn start_hidden(window: HWND) {
    panels::start_hidden(window);
}

/// Puts Start's host back where Windows keeps it, when the dock starts or
/// exits.
pub fn restore_start_menu() {
    panels::restore_start();
}

/// Opens the Windows Start menu, or closes it if it is open, as the Windows
/// key does. It asks the taskbar for it directly: a simulated Windows key
/// did nothing after a click on the dock with no window open, only the
/// desktop (issue #118). The key remains for when the taskbar is missing.
pub fn open_start_menu() {
    // SAFETY: A lookup and a queued system command to Explorer's taskbar,
    // which opens Start for it; nothing is read back.
    let asked = unsafe {
        FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|taskbar| {
            PostMessageW(
                Some(taskbar),
                WM_SYSCOMMAND,
                WPARAM(SC_TASKLIST as usize),
                LPARAM(0),
            )
            .is_ok()
        })
    };
    if !asked {
        tap(&[VK_LWIN]);
    }
}

/// Opens the notification center and calendar: Win+N on Windows 11. Windows
/// 10 keeps notifications in the Action Center, which is Win+A there.
pub fn open_notifications() {
    if crate::system::is_windows_11() {
        tap(&[VK_LWIN, VK_N]);
    } else {
        tap(&[VK_LWIN, VK_A]);
    }
}

/// Opens the calendar, as the taskbar's clock does. Windows 11 keeps it in
/// the notification center (Win+N); Windows 10 has a calendar flyout of its
/// own, Win+Alt+D, apart from the Action Center's notifications (#198).
pub fn open_calendar() {
    if crate::system::is_windows_11() {
        open_notifications();
    } else {
        tap(&[VK_LWIN, VK_LMENU, VK_D]);
    }
}

/// Task View (open windows and virtual desktops): Win+Tab.
pub fn open_task_view() {
    tap(&[VK_LWIN, VK_TAB]);
}

/// The Widgets board: Win+W.
pub fn open_widgets() {
    tap(&[VK_LWIN, VK_W]);
}

/// Shows the desktop, or brings the windows back: what the taskbar's corner
/// button does (Win+D).
pub fn show_desktop() {
    tap(&[VK_LWIN, VK_D]);
}

/// Opens the Windows Run dialog (Win+R).
pub fn open_run() {
    tap(&[VK_LWIN, VK_R]);
}

/// Gives the focus to the first of `windows` (front to back) that is on
/// screen, or to the desktop when none is, as a click on it would.
pub fn focus_front_or_desktop(windows: &[isize]) {
    // SAFETY: Read-only checks and one focus request; they have no effect on
    // a window that is gone, or when Windows refuses the request.
    unsafe {
        let front = windows
            .iter()
            .map(|&raw| HWND(raw as *mut _))
            .find(|&hwnd| {
                IsWindowVisible(hwnd).as_bool()
                    && !IsIconic(hwnd).as_bool()
                    && !crate::tracker::is_cloaked(hwnd)
            })
            .unwrap_or_else(|| GetShellWindow());
        if !front.is_invalid() {
            bring_to_front(front);
        }
    }
}

/// The menu bar owns its panels. A press supersedes a pending Start request.
pub fn note_menu_bar_press() {
    panels::cancel();
}

pub fn reveal(path: &str) -> Result<(), LaunchError> {
    let program = crate::browser_profiles::program(path);
    let path = program.as_deref().unwrap_or(path);
    if let Some(panel) = flyouts::foreground() {
        let _ = flyouts::dismiss(panel);
    }
    with_reveal_item(path, |item| {
        allow_foreground();
        // The shell worker initializes COM. With no child array this opens
        // the parent and selects the item, including a drive root in This PC.
        unsafe { SHOpenFolderAndSelectItems(item, None, 0) }
    })
    .map_err(|error| LaunchError {
        id: path.to_owned(),
        code: error.code().0 as isize,
    })
}

fn with_reveal_item(
    path: &str,
    select: impl FnOnce(*const ITEMIDLIST) -> windows::core::Result<()>,
) -> windows::core::Result<()> {
    if path.is_empty() || path.contains('\0') {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    struct Item(*mut ITEMIDLIST);
    impl Drop for Item {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
    let mut item = Item(std::ptr::null_mut());
    // Pass the actual path, not Explorer's separate command-line grammar.
    // Item owns the shell allocation even if parsing/selection fails.
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut item.0, 0, None) }?;
    select(item.0)
}

/// Asks the windows to close, as the close button does; each app can prompt
/// the user to save changes.
pub fn close(windows: &[isize]) {
    for &hwnd in windows {
        // SAFETY: Only a message is sent; if the window no longer exists, the call has no effect.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Brings an app's windows to the foreground. `windows` is ordered from front
/// to back; the first window receives focus.
///
/// If all windows are minimized, restores only the first one, as macOS does.
pub fn activate(windows: &[isize]) {
    if let Some(panel) = flyouts::foreground() {
        let panel = panel.0 as isize;
        let windows = windows.to_vec();
        // A panel may lock activation during its close animation. Wait only on
        // this short-lived worker; the UI and the restore flight keep running.
        if let Err(error) = std::thread::Builder::new()
            .name("muelle-dismiss-panel".into())
            .spawn(move || {
                let _ = flyouts::dismiss(HWND(panel as *mut _));
                // Restoration still works if Windows refuses dismissal/focus.
                // Request activation once, respecting its normal foreground lock.
                activate_with(&windows, |front| unsafe { bring_to_front(front) });
            })
        {
            crate::log::line(&format!("cerrar panel de Windows: {error}"));
        }
        return;
    }
    activate_with(windows, |front| {
        // SAFETY: The activation helper validates the handle before calling us.
        unsafe { bring_to_front(front) }
    });
}

fn activate_with(windows: &[isize], request_focus: impl FnOnce(HWND) -> bool) {
    let handles = || windows.iter().map(|&raw| HWND(raw as *mut _));
    // SAFETY: Requests targeting another process are queued, so its hung UI
    // cannot block the dock. Calls on a closed window fail without effect.
    unsafe {
        let valid = |hwnd: HWND| IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool();
        let Some(front) = handles()
            .find(|&hwnd| {
                valid(hwnd) && !IsIconic(hwnd).as_bool() && !crate::tracker::is_cloaked(hwnd)
            })
            .or_else(|| handles().find(|&hwnd| valid(hwnd) && !IsIconic(hwnd).as_bool()))
            .or_else(|| handles().find(|&hwnd| valid(hwnd)))
        else {
            return;
        };
        if IsIconic(front).as_bool() && !ShowWindowAsync(front, SW_RESTORE).as_bool() {
            // As in native Alt+Tab, this also restores elevated applications.
            SwitchToThisWindow(front, true);
        }
        // Restoration and focus are separate requests. A transient shell
        // flyout can reject activation, but must not leave the app minimized.
        if !request_focus(front) {
            return;
        }
        // Foreground activation is asynchronous across input queues. Wait
        // briefly for it to settle; never stack background peers on refusal.
        if SendMessageTimeoutW(
            front,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            None,
        )
        .0 == 0
        {
            return;
        }
        stack_group_behind(front, windows, || GetForegroundWindow());
    }
}

/// Requests focus once. A later user action, such as Alt+Tab, must win over
/// this request; synthetic mouse input must not force it back.
unsafe fn bring_to_front(hwnd: HWND) -> bool {
    // SAFETY: Calls on another window; they fail without effect if it is gone.
    unsafe { SetForegroundWindow(hwnd).as_bool() }
}

/// Stack peers beneath the confirmed foreground window, never above it.
/// This also keeps all peers behind the next app when native Alt+Tab wins.
fn stack_group_behind(front: HWND, windows: &[isize], foreground: impl Fn() -> HWND) {
    // SAFETY: Read-only checks and queued positioning of live top-level windows.
    unsafe {
        if foreground() != front || GetWindowLongW(front, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
        {
            return;
        }
        let mut previous = front;
        for &raw in windows {
            let hwnd = HWND(raw as *mut _);
            if foreground() != front {
                break;
            }
            if hwnd == front
                || !IsWindow(Some(hwnd)).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
                || crate::tracker::is_cloaked(hwnd)
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
            {
                continue;
            }
            if SetWindowPos(
                hwnd,
                Some(previous),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
            )
            .is_ok()
            {
                previous = hwnd;
            }
        }
    }
}

/// Minimizes an app's windows, as clicking the active app's taskbar button
/// does. Asynchronous, so an app that is not responding cannot block the dock.
pub fn minimize(windows: &[isize]) {
    for &raw in windows {
        let hwnd = HWND(raw as *mut _);
        // SAFETY: Calls on another window; they fail without effect if it is gone.
        unsafe {
            if IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
                && !crate::tracker::is_cloaked(hwnd)
            {
                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_in_its_own_folder() -> Result<(), Box<dyn std::error::Error>> {
        let program = std::env::temp_dir().join("app.exe");
        let folder = program.parent().ok_or("no parent")?;
        let start = start_folder(&program.to_string_lossy()).ok_or("no start folder")?;
        assert_eq!(start, HSTRING::from(folder.as_os_str()));
        Ok(())
    }

    #[test]
    fn only_programs_in_existing_folders_get_a_start_folder() {
        let folder = std::env::temp_dir();
        // Documents, shortcuts and folders open through their own handlers.
        assert!(start_folder(&folder.join("notes.txt").to_string_lossy()).is_none());
        assert!(start_folder(&folder.join("app.lnk").to_string_lossy()).is_none());
        assert!(start_folder(&folder.to_string_lossy()).is_none());
        assert!(
            start_folder("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
                .is_none()
        );
        // A bare name or a missing folder leaves the choice to Windows.
        assert!(start_folder("app.exe").is_none());
        assert!(
            start_folder(
                &folder
                    .join("muelle-missing-folder")
                    .join("app.exe")
                    .to_string_lossy()
            )
            .is_none()
        );
    }

    #[test]
    fn only_windows_own_explorer_counts_as_the_file_explorer_pin() {
        let Ok(windir) = std::env::var("WINDIR") else {
            return;
        };
        // The dock stores pins lowercased; Windows reports `C:\WINDOWS`.
        assert!(is_file_explorer(
            &format!("{windir}\\explorer.exe").to_lowercase()
        ));
        assert!(is_file_explorer(&format!("{windir}\\Explorer.EXE")));
        assert!(!is_file_explorer(&format!("{windir}\\notepad.exe")));
        assert!(!is_file_explorer(r"C:\Program Files\Other\explorer.exe"));
        assert!(!is_file_explorer(crate::recycle_bin::PARSING_NAME));
    }

    #[test]
    fn uipi_focus_yield_applies_only_when_unelevated_against_elevated_foreground() {
        assert!(!should_leave_elevated_foreground(false, false));
        assert!(should_leave_elevated_foreground(false, true));
        assert!(!should_leave_elevated_foreground(true, false));
        assert!(!should_leave_elevated_foreground(true, true));
        assert_eq!(self_is_elevated(), process_is_elevated(std::process::id()));
    }

    #[test]
    fn reveal_resolves_drive_roots_and_files_without_an_explorer_command_line()
    -> Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::{
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            UI::Shell::SHGetPathFromIDListW,
        };
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe {
                    CoUninitialize();
                }
            }
        }
        let _com = Com;
        let root = format!("{}\\", std::env::var("SystemDrive")?);
        for path in [std::path::PathBuf::from(root), std::env::current_exe()?] {
            with_reveal_item(&path.to_string_lossy(), |item| {
                let mut actual = [0u16; 260];
                assert!(unsafe { SHGetPathFromIDListW(item, &mut actual) }.as_bool());
                let length = actual
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(actual.len());
                let actual = std::path::PathBuf::from(String::from_utf16_lossy(&actual[..length]));
                assert_eq!(
                    std::fs::canonicalize(actual).ok(),
                    std::fs::canonicalize(&path).ok()
                );
                Ok(())
            })?;
        }
        assert!(
            with_reveal_item("", |_| panic!("invalid input must not reach selection")).is_err()
        );
        Ok(())
    }

    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, EnumWindows, HWND_TOP, HWND_TOPMOST, SW_SHOWNOACTIVATE,
            ShowWindow, WS_OVERLAPPEDWINDOW,
        },
        core::BOOL,
    };

    struct Desktop {
        windows: Vec<HWND>,
    }

    impl Desktop {
        fn new() -> windows::core::Result<Self> {
            let mut desktop = Self {
                windows: Vec::new(),
            };
            // Only test-owned windows are moved or activated. The third covers
            // both side-by-side peers, like a maximized browser.
            for (index, (x, width)) in [(40, 240), (280, 240), (40, 480)].into_iter().enumerate() {
                let hwnd = unsafe {
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW,
                        w!("STATIC"),
                        &HSTRING::from(format!("Muelle stacking test {index}")),
                        WS_OVERLAPPEDWINDOW,
                        x,
                        40,
                        width,
                        240,
                        None,
                        None,
                        None,
                        None,
                    )?
                };
                desktop.windows.push(hwnd);
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            Ok(desktop)
        }

        fn order(&self) -> windows::core::Result<Vec<isize>> {
            unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
                // SAFETY: The vector outlives the synchronous enumeration.
                unsafe {
                    (*(data.0 as *mut Vec<isize>)).push(hwnd.0 as isize);
                }
                true.into()
            }
            let mut order: Vec<isize> = Vec::new();
            unsafe {
                EnumWindows(Some(collect), LPARAM(&raw mut order as isize))?;
            }
            order.retain(|raw| self.windows.iter().any(|hwnd| hwnd.0 as isize == *raw));
            Ok(order)
        }
    }

    impl Drop for Desktop {
        fn drop(&mut self) {
            unsafe {
                for &hwnd in &self.windows {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a Windows desktop; cloaks only a test-owned window without taking focus"]
    fn native_workspace_activation_prefers_visible_peers_and_preserves_background_cloaks()
    -> windows::core::Result<()> {
        use std::cell::Cell;
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

        let desktop = Desktop::new()?;
        let [cloaked, visible, _] = desktop.windows[..] else {
            unreachable!("three test windows");
        };
        let cloak = windows::core::BOOL::from(true);
        // SAFETY: Only the fixture's own window is cloaked, never user apps.
        unsafe {
            DwmSetWindowAttribute(
                cloaked,
                DWMWA_CLOAK,
                (&raw const cloak).cast(),
                size_of::<windows::core::BOOL>() as u32,
            )?;
        }
        assert!(crate::tracker::is_cloaked(cloaked));
        let group = [cloaked.0 as isize, visible.0 as isize];
        let selected = Cell::new(HWND::default());
        activate_with(&group, |target| {
            selected.set(target);
            false // Record the request without changing the user's foreground.
        });
        assert_eq!(selected.get(), visible);
        activate_with(&group[..1], |target| {
            selected.set(target);
            false
        });
        assert_eq!(
            selected.get(),
            cloaked,
            "a remote-only window remains activatable"
        );
        let before = desktop.order()?;
        stack_group_behind(visible, &group, || visible);
        assert_eq!(desktop.order()?, before, "do not reposition a cloaked peer");
        minimize(&group[..1]);
        assert!(!unsafe { IsIconic(cloaked) }.as_bool());
        assert!(crate::tracker::is_cloaked(cloaked));
        Ok(())
    }

    #[test]
    #[ignore = "Requires a Windows desktop; briefly restores only a test-owned window"]
    fn native_minimized_window_restores_even_when_the_focus_request_is_refused()
    -> windows::core::Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWMINNOACTIVE,
        };
        let desktop = Desktop::new()?;
        let target = desktop.windows[0];
        // SAFETY: Minimize only a window this fixture owns without activating it.
        unsafe {
            let _ = ShowWindow(target, SW_SHOWMINNOACTIVE);
        }
        assert!(unsafe { IsIconic(target) }.as_bool());
        activate_with(&[target.0 as isize], |_| false);
        let deadline = Instant::now() + Duration::from_millis(300);
        let mut message = MSG::default();
        // SAFETY: Drain this test thread's queue so asynchronous restoration
        // can complete. All windows are destroyed by the fixture afterwards.
        while unsafe { IsIconic(target) }.as_bool() && Instant::now() < deadline {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            std::thread::yield_now();
        }
        assert!(!unsafe { IsIconic(target) }.as_bool());
        Ok(())
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop; positions only test-owned windows"]
    fn native_group_should_not_restack_after_foreground_changes() -> windows::core::Result<()> {
        let desktop = Desktop::new()?;
        let [left, right, cover] = desktop.windows[..] else {
            unreachable!("three test windows");
        };
        let group = [right.0 as isize, left.0 as isize];
        // Inject the foreground identity to exercise the real native stacking
        // without fighting the foreground lock or interrupting the user's app.
        unsafe {
            SetWindowPos(
                right,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        stack_group_behind(right, &group, || right);
        assert_eq!(
            desktop.order()?,
            [right.0 as isize, left.0 as isize, cover.0 as isize]
        );
        // The next app's position must cover both side-by-side peers.
        unsafe {
            SetWindowPos(
                cover,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        let order = desktop.order()?;
        assert_eq!(order[0], cover.0 as isize);
        // A stale activation must not restack the old group over the browser.
        stack_group_behind(right, &group, || cover);
        assert_eq!(desktop.order()?, order);
        // An app's explicit always-on-top choice must not spread to peers.
        unsafe {
            SetWindowPos(
                left,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        stack_group_behind(left, &[left.0 as isize, right.0 as isize], || left);
        assert_eq!(
            unsafe { GetWindowLongW(right, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0,
            0
        );
        Ok(())
    }

    #[test]
    fn windows_key_strokes_carry_extended_key_flag() {
        assert_eq!(key_flags(VK_LWIN, false), KEYEVENTF_EXTENDEDKEY);
        assert_eq!(
            key_flags(VK_LWIN, true),
            KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY
        );
        assert_eq!(key_flags(VK_RWIN, false), KEYEVENTF_EXTENDEDKEY);
        assert_eq!(key_flags(VK_B, false), KEYBD_EVENT_FLAGS(0));
        assert_eq!(key_flags(VK_SPACE, true), KEYEVENTF_KEYUP);
    }
}
