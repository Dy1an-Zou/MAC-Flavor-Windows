//! Which AI clients are running, and whether Claude is Code or Desktop.

use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

use super::{ActiveProviders, Provider};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ActiveClients {
    pub(super) providers: ActiveProviders,
    pub(super) antigravity: bool,
    pub(super) claude_desktop: bool,
}

/// Match only complete ASCII executable names. A typical snapshot contains
/// hundreds of unrelated processes; do not allocate two Strings for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Client {
    Claude,
    Codex,
    OpenCode,
    Zai,
    Gemini,
    Antigravity,
}

fn client_image(wide: &[u16]) -> Option<Client> {
    const MAX: usize = b"opencode-desktop.exe".len();
    let len = wide.iter().take(MAX + 1).position(|&unit| unit == 0)?;
    let mut ascii = [0; MAX];
    for (dst, &unit) in ascii.iter_mut().zip(&wide[..len]) {
        *dst = u8::try_from(unit).ok()?.to_ascii_lowercase();
    }
    match &ascii[..len] {
        b"claude.exe" => Some(Client::Claude),
        b"codex.exe" => Some(Client::Codex),
        b"opencode.exe" | b"opencode-desktop.exe" | b"opencode-cli.exe" => Some(Client::OpenCode),
        b"zai.exe" => Some(Client::Zai),
        b"gemini.exe" => Some(Client::Gemini),
        b"antigravity.exe" | b"agy.exe" => Some(Client::Antigravity),
        _ => None,
    }
}

#[test]
fn client_image_checks_the_entire_executable_without_converting_unrelated_names() {
    let image = |name: &str| client_image(&name.encode_utf16().chain([0]).collect::<Vec<_>>());
    for (name, expected) in [
        ("Claude.exe", Client::Claude),
        ("CODEX.EXE", Client::Codex),
        ("OpenCode.exe", Client::OpenCode),
        ("opencode-desktop.exe", Client::OpenCode),
        ("opencode-cli.exe", Client::OpenCode),
        ("ZAI.exe", Client::Zai),
        ("gemini.exe", Client::Gemini),
        ("AntiGravity.exe", Client::Antigravity),
        ("AGY.exe", Client::Antigravity),
    ] {
        assert_eq!(image(name), Some(expected));
    }
    for name in [
        "codex.exe.old",
        "opencode-desktop.exe2",
        "ţodex.exe",
        "文档.exe",
        "",
    ] {
        assert_eq!(image(name), None);
    }
    assert_eq!(client_image(&[0x63; 260]), None);
}

/// Only show a provider while its local client is running. A stored login by
/// itself does not imply the client is in use. Walks every process: call it
/// off the UI thread (see `Monitor::active`).
pub(super) fn active_clients() -> ActiveClients {
    // SAFETY: The snapshot handle is closed before this function returns.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return ActiveClients::default();
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut active = ActiveProviders::default();
    let mut antigravity = false;
    let mut claude_desktop = false;
    let mut claude_windows = None;
    // SAFETY: `entry` has the documented size and belongs to this snapshot.
    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            match client_image(&entry.szExeFile) {
                Some(Client::Claude) => {
                    if !claude_desktop
                        && let Some(desktop) =
                            claude_process_in_use(entry.th32ProcessID, &mut claude_windows)
                    {
                        active.0[Provider::Claude as usize] = true;
                        claude_desktop = desktop;
                    }
                }
                Some(Client::Codex) => active.0[Provider::Codex as usize] = true,
                Some(Client::OpenCode) => {
                    active.0[Provider::OpenCode as usize] = true;
                    active.0[Provider::Zai as usize] = true;
                }
                Some(Client::Zai) => active.0[Provider::Zai as usize] = true,
                Some(Client::Gemini) => active.0[Provider::Gemini as usize] = true,
                Some(Client::Antigravity) => {
                    active.0[Provider::Gemini as usize] = true;
                    antigravity = true;
                }
                None => {}
            }
            // SAFETY: The snapshot and entry remain valid for this iteration.
            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }
    // SAFETY: `snapshot` came from CreateToolhelp32Snapshot above.
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    ActiveClients {
        providers: active,
        antigravity,
        claude_desktop,
    }
}

/// Some(false) is Code, Some(true) is a Desktop application window.
pub(super) fn claude_process_in_use(pid: u32, windows: &mut Option<Vec<u32>>) -> Option<bool> {
    use windows::Win32::{
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
        },
    };
    use windows::core::{BOOL, PWSTR};
    static IMAGES: std::sync::OnceLock<Mutex<std::collections::HashMap<PathBuf, bool>>> =
        std::sync::OnceLock::new();
    let path = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .ok()
            .and_then(|handle| {
                let mut buffer = [0u16; 1024];
                let mut length = buffer.len() as u32;
                let result = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buffer.as_mut_ptr()),
                    &mut length,
                );
                let _ = CloseHandle(handle);
                result
                    .ok()
                    .map(|()| PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
            })
    };
    if let Some(path) = path {
        let cache = IMAGES.get_or_init(Default::default);
        let cached = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&path)
            .copied();
        let console = cached.unwrap_or_else(|| {
            // The CLI and Desktop share a filename. Their PE subsystem reliably
            // distinguishes a console client from Electron, independent of install path.
            let Some(console) = console_image(&path) else {
                return false;
            };
            let mut cache = cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(path, console);
            console
        });
        if console {
            return Some(false);
        }
    }
    // Desktop is in use only while it owns an application window (minimized
    // windows count). Background updaters/renderers do not qualify.
    unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> BOOL {
        let owners = unsafe { &mut *(data.0 as *mut Vec<u32>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool()
            && unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_TOOLWINDOW.0 as isize == 0
            && unsafe { GetWindowTextLengthW(hwnd) } > 0
        {
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut owner));
            }
            owners.push(owner);
        }
        BOOL(1)
    }
    // Share one lazy window enumeration for all Desktop renderers in this
    // process snapshot. Code-only scans never enumerate windows.
    let owners = windows.get_or_insert_with(|| {
        let mut owners = Vec::<u32>::new();
        // SAFETY: The callback runs synchronously while this vector lives.
        unsafe {
            let _ = EnumWindows(Some(find), LPARAM((&raw mut owners) as isize));
        }
        owners
    });
    owners.contains(&pid).then_some(true)
}

pub(super) fn console_image(path: &Path) -> Option<bool> {
    let mut file = fs::File::open(path).ok()?;
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(dos[60..64].try_into().ok()?);
    if !(64..=1024 * 1024).contains(&offset) {
        return None;
    }
    file.seek(SeekFrom::Start(u64::from(offset))).ok()?;
    let mut pe = [0u8; 94];
    file.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes([pe[92], pe[93]]) == 3)
}
