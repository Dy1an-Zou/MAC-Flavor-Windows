//! Deliberately small sets of application-specific, documented accelerators.
//! Unknown programs get window management only. Never guess what a key means.
use super::{Command, Entry, Page, Target};
use muelle_shell::winkey::Shortcut;
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Profile {
    Desktop,
    Explorer,
    Chromium,
    Firefox,
    Code,
    Office,
    Editor,
    Other,
}

impl Profile {
    pub(super) fn of(exe: &str, desktop: bool) -> Self {
        if desktop {
            return Self::Desktop;
        }
        match exe
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "explorer.exe" => Self::Explorer,
            "chrome.exe" | "msedge.exe" | "brave.exe" | "vivaldi.exe" | "opera.exe" | "arc.exe" => {
                Self::Chromium
            }
            "firefox.exe" => Self::Firefox,
            "code.exe"
            | "code - insiders.exe"
            | "cursor.exe"
            | "antigravity.exe"
            | "windsurf.exe" => Self::Code,
            "winword.exe" | "excel.exe" | "powerpnt.exe" | "wps.exe" | "wpp.exe" | "et.exe" => {
                Self::Office
            }
            "notepad.exe" | "notepad++.exe" | "wordpad.exe" => Self::Editor,
            _ => Self::Other,
        }
    }
    pub(super) fn pages(self) -> &'static [Page] {
        use Page::*;
        match self {
            Self::Chromium | Self::Firefox => &[File, Edit, View, History, Bookmarks],
            Self::Explorer => &[File, Edit, View, Go],
            Self::Desktop => &[Go],
            Self::Code => &[File, Edit, View, Go, Terminal],
            Self::Editor => &[File, Edit, View],
            Self::Office => &[File, Edit],
            Self::Other => &[],
        }
    }
}

pub(super) fn local<'a>(zh: bool, ch: &'a str, en: &'a str) -> &'a str {
    if zh { ch } else { en }
}
pub(super) fn title(page: &Page, zh: bool) -> &'static str {
    use Page::*;
    let (cn, en) = match page {
        File => ("文件", "File"),
        Edit => ("编辑", "Edit"),
        View => ("显示", "View"),
        History => ("历史记录", "History"),
        Bookmarks => ("书签", "Bookmarks"),
        Go => ("前往", "Go"),
        Terminal => ("终端", "Terminal"),
        Window => ("窗口", "Window"),
        _ => ("", ""),
    };
    local(zh, cn, en)
}

fn key(ch: u8) -> Shortcut {
    Shortcut::key(u16::from(ch)).ctrl()
}
fn hint(key: Shortcut, mac: bool) -> String {
    let mac = mac && key.uses_command_key();
    let mut s = String::new();
    let parts = if mac {
        [
            (key.shift, "⇧"),
            (key.alt, "⌥"),
            (key.ctrl, "⌘"),
            (key.win, "Win+"),
        ]
    } else {
        [
            (key.win, "Win+"),
            (key.ctrl, "Ctrl+"),
            (key.alt, "Alt+"),
            (key.shift, "Shift+"),
        ]
    };
    for (active, label) in parts {
        if active {
            s.push_str(label);
        }
    }
    match VIRTUAL_KEY(key.key) {
        VK_LEFT => s.push('←'),
        VK_RIGHT => s.push('→'),
        VK_UP => s.push('↑'),
        VK_F2 => s.push_str("F2"),
        VK_F5 => s.push_str("F5"),
        VK_F11 => s.push_str("F11"),
        VK_F12 => s.push_str("F12"),
        VK_RETURN => s.push('↵'),
        VK_OEM_PLUS => s.push('+'),
        VK_OEM_MINUS => s.push('−'),
        VK_OEM_3 => s.push('~'),
        VK_OEM_COMMA => s.push(','),
        VK_TAB => s.push_str("Tab"),
        _ => s.push(char::from_u32(u32::from(key.key)).unwrap_or_default()),
    }
    s
}

pub(super) fn rows(
    profile: Profile,
    page: &Page,
    zh: bool,
    mac: bool,
    target: Target,
    app: &str,
) -> Vec<Entry> {
    use Page::*;
    let text = |cn: &str, en: &str| local(zh, cn, en).to_owned();
    let k = |cn: &str, en: &str, key: Shortcut| {
        let label =
            if mac && profile == Profile::Explorer && key == Shortcut::key(VK_RETURN.0).alt() {
                "⌘I".into()
            } else if mac && profile == Profile::Explorer && key == Shortcut::key(VK_UP.0).alt() {
                "⌘↑".into()
            } else {
                hint(key, mac)
            };
        Entry::new(
            format!("{}\t{}", local(zh, cn, en), label),
            Command::Key(key),
        )
    };
    let sys = |cn: &str, en: &str, id: u32| Entry::new(text(cn, en), Command::System(id));
    let open =
        |cn: &str, en: &str, path: &'static str| Entry::new(text(cn, en), Command::Folder(path));
    let browser = matches!(profile, Profile::Chromium | Profile::Firefox);
    let code = profile == Profile::Code;
    let explorer = profile == Profile::Explorer;
    let desktop = profile == Profile::Desktop;
    let raw = |vk: VIRTUAL_KEY| Shortcut::key(vk.0);
    let sep = Entry::divider;
    match page {
        Application if desktop => vec![
            open(
                "打开文件资源管理器",
                "Open File Explorer",
                "shell:MyComputerFolder",
            ),
            open("桌面", "Desktop", "shell:Desktop"),
            open("下载", "Downloads", "shell:Downloads"),
        ],
        Application => {
            let safe = app.replace('&', "&&");
            let mut r = vec![
                Entry::new(
                    if zh {
                        format!("在文件夹中显示 {safe}")
                    } else {
                        format!("Show {safe} in Folder")
                    },
                    Command::Reveal,
                ),
                sep(),
                sys("最小化", "Minimize", SC_MINIMIZE),
                sys("关闭窗口", "Close Window", SC_CLOSE),
            ];
            if mac {
                r[2].name.push_str("\t⌘M");
                r[3].name.push_str("\t⌘Q");
            }
            r
        }
        Window if desktop => vec![open("此电脑", "This PC", "shell:MyComputerFolder")],
        Window => {
            // SAFETY: Read only. The target is revalidated before posting a command.
            let zoomed = unsafe { IsZoomed(target.hwnd()).as_bool() };
            let style = unsafe { GetWindowLongPtrW(target.hwnd(), GWL_STYLE) } as u32;
            let mut mini = sys("最小化", "Minimize", SC_MINIMIZE);
            mini.enabled = style & WS_MINIMIZEBOX.0 != 0;
            if mac {
                mini.name.push_str("\t⌘M");
            }
            let mut zoom = if zoomed {
                sys("还原", "Restore", SC_RESTORE)
            } else {
                sys("最大化", "Zoom", SC_MAXIMIZE)
            };
            zoom.enabled = zoomed || style & WS_MAXIMIZEBOX.0 != 0;
            vec![mini, zoom, sep(), sys("关闭窗口", "Close Window", SC_CLOSE)]
        }
        File if browser => vec![
            k("新建标签页", "New Tab", key(b'T')),
            k("新建窗口", "New Window", key(b'N')),
            k("打开文件…", "Open File…", key(b'O')),
            sep(),
            k("关闭标签页", "Close Tab", key(b'W')),
            k(
                "重新打开关闭的标签页",
                "Reopen Closed Tab",
                key(b'T').shift(),
            ),
            sep(),
            k("另存为…", "Save Page As…", key(b'S')),
            k("打印…", "Print…", key(b'P')),
        ],
        File if explorer => vec![
            k("新建窗口", "New Window", key(b'N')),
            k("新建标签页", "New Tab", key(b'T')),
            k("新建文件夹", "New Folder", key(b'N').shift()),
            sep(),
            k("重命名", "Rename", raw(VK_F2)),
            k("显示简介", "Get Info", raw(VK_RETURN).alt()),
            sep(),
            k("关闭标签页", "Close Tab", key(b'W')),
        ],
        File => {
            let mut r = vec![k("新建", "New", key(b'N')), k("打开…", "Open…", key(b'O'))];
            if code {
                r.push(k("新建窗口", "New Window", key(b'N').shift()));
            }
            r.extend([
                sep(),
                k("保存", "Save", key(b'S')),
                k(
                    "另存为…",
                    "Save As…",
                    if profile == Profile::Office {
                        raw(VK_F12)
                    } else {
                        key(b'S').shift()
                    },
                ),
            ]);
            if !code {
                r.push(k("打印…", "Print…", key(b'P')));
            }
            if code || profile == Profile::Office {
                r.extend([sep(), k("关闭", "Close", key(b'W'))]);
            }
            r
        }
        Edit => {
            let mut r = vec![
                k("撤销", "Undo", key(b'Z')),
                k(
                    "重做",
                    "Redo",
                    if browser {
                        key(b'Z').shift()
                    } else {
                        key(b'Y')
                    },
                ),
                sep(),
                k("剪切", "Cut", key(b'X')),
                k("复制", "Copy", key(b'C')),
                k("粘贴", "Paste", key(b'V')),
                k("全选", "Select All", key(b'A')),
                sep(),
                k("查找…", "Find…", key(b'F')),
            ];
            if !browser && !explorer {
                r.push(k("替换…", "Replace…", key(b'H')));
            }
            if code {
                r.push(k("在文件中查找…", "Find in Files…", key(b'F').shift()));
            }
            r
        }
        View if explorer => vec![
            k("刷新", "Refresh", raw(VK_F5)),
            k("预览窗格", "Preview Pane", Shortcut::key(0x50).alt()),
            k("地址栏", "Location Bar", key(b'L')),
            sep(),
            k("进入或退出全屏", "Toggle Full Screen", raw(VK_F11)),
        ],
        View => {
            let mut r = vec![
                k("放大", "Zoom In", raw(VK_OEM_PLUS).ctrl()),
                k("缩小", "Zoom Out", raw(VK_OEM_MINUS).ctrl()),
                k("实际大小", "Actual Size", key(b'0')),
            ];
            if browser {
                r.extend([
                    sep(),
                    k("重新载入", "Reload", key(b'R')),
                    k("进入或退出全屏", "Toggle Full Screen", raw(VK_F11)),
                ]);
            }
            if code {
                r.extend([
                    sep(),
                    k("命令面板…", "Command Palette…", key(b'P').shift()),
                    k("侧边栏", "Side Bar", key(b'B')),
                    k("进入或退出全屏", "Toggle Full Screen", raw(VK_F11)),
                ]);
            }
            r
        }
        History => vec![
            k("后退", "Back", raw(VK_LEFT).alt()),
            k("前进", "Forward", raw(VK_RIGHT).alt()),
            sep(),
            k("显示历史记录", "Show History", key(b'H')),
            k("下载内容", "Downloads", key(b'J')),
        ],
        Bookmarks => vec![
            k("添加书签", "Bookmark This Tab", key(b'D')),
            k(
                "显示或隐藏书签栏",
                "Toggle Bookmarks Bar",
                key(b'B').shift(),
            ),
            k("管理书签", "Manage Bookmarks", key(b'O').shift()),
        ],
        Go if code => vec![
            k("转到文件…", "Go to File…", key(b'P')),
            k("转到行…", "Go to Line…", key(b'G')),
            k("转到定义", "Go to Definition", raw(VK_F12)),
        ],
        Go => {
            let mut r = Vec::new();
            if explorer {
                r.extend([
                    k("后退", "Back", raw(VK_LEFT).alt()),
                    k("前进", "Forward", raw(VK_RIGHT).alt()),
                    k("上层文件夹", "Enclosing Folder", raw(VK_UP).alt()),
                    sep(),
                ]);
            }
            r.extend([
                open("最近使用", "Recents", "shell:Recent"),
                open("个人文件夹", "Home", "shell:Profile"),
                open("桌面", "Desktop", "shell:Desktop"),
                open("文稿", "Documents", "shell:Personal"),
                open("下载", "Downloads", "shell:Downloads"),
                open("图片", "Pictures", "shell:My Pictures"),
                sep(),
                open("此电脑", "This PC", "shell:MyComputerFolder"),
                open("网络", "Network", "shell:NetworkPlacesFolder"),
                open("应用程序", "Applications", "shell:AppsFolder"),
                open("实用工具", "Utilities", "shell:Administrative Tools"),
            ]);
            r
        }
        Terminal => vec![
            k("新建终端", "New Terminal", raw(VK_OEM_3).ctrl().shift()),
            k("显示或隐藏终端", "Toggle Terminal", raw(VK_OEM_3).ctrl()),
        ],
        _ => Vec::new(),
    }
}
