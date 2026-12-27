//! Front-application menus. HMENU stays authoritative. Stable app profiles
//! cover programs whose menus are normally hidden. Other applications are
//! probed asynchronously, never from a keyboard or accessibility callback.
mod accessibility;
mod native;
mod presets;
use super::{App, Outside, with_app};
use crate::{
    gfx::Gfx,
    menu::{self, MenuItem},
    strings,
};
pub(super) use accessibility::{Probe, READY};
use anyhow::Result;
use muelle_config::Language;
use muelle_shell::{tracker, winkey::Shortcut};
use presets::{Profile, local};
use std::sync::Arc;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Target {
    window: isize,
    pid: u32,
    thread: u32,
}
impl Target {
    fn identify(window: isize) -> Option<Self> {
        let mut pid = 0;
        if window == 0 {
            return None;
        }
        // SAFETY: No open process handle or callback into the target.
        let thread = unsafe { GetWindowThreadProcessId(HWND(window as _), Some(&mut pid)) };
        (thread != 0 && pid != 0 && pid != std::process::id()).then_some(Self {
            window,
            pid,
            thread,
        })
    }
    fn hwnd(self) -> HWND {
        HWND(self.window as _)
    }
    fn current(self) -> bool {
        tracker::foreground_window() == self.window && Self::identify(self.window) == Some(self)
    }
}

/// A dialog can be in front without being represented in the dock roster.
/// Keep its label and the commands dispatched to it attached to the same app.
pub(super) fn unlisted_id(window: isize) -> Option<String> {
    let target = Target::identify(window)?;
    if tracker::is_desktop(target.hwnd()) || tracker::is_switch_transient(target.hwnd()) {
        return None;
    }
    tracker::process_image(target.pid).map(|p| tracker::normalize_id(&p))
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Page {
    Application,
    File,
    Edit,
    View,
    Go,
    Window,
    History,
    Bookmarks,
    Terminal,
    Native(Vec<native::Item>),
    Modern(accessibility::Heading),
    Overflow,
}
#[derive(Clone, PartialEq, Eq, Debug)]
enum Command {
    Divider,
    Back,
    Page(Page),
    Native(Vec<native::Item>),
    Key(Shortcut),
    System(u32),
    Activate(Target),
    Reveal,
    Folder(&'static str),
    More(usize),
}
struct Entry {
    name: String,
    checked: bool,
    enabled: bool,
    command: Command,
}
impl Entry {
    fn new(name: String, command: Command) -> Self {
        Self {
            name,
            enabled: true,
            checked: false,
            command,
        }
    }
    fn divider() -> Self {
        Self::new(String::new(), Command::Divider)
    }
    fn menu_item(&self, index: usize) -> MenuItem {
        if self.command == Command::Divider {
            MenuItem::Separator
        } else {
            MenuItem::Action {
                command: index as u32 + 1,
                label: self.name.clone(),
                checked: self.checked,
                enabled: self.enabled,
                icon: None,
            }
        }
    }
}
fn same_app(windows: &[tracker::TrackedWindow], front: isize) -> Vec<isize> {
    let Some(app) = windows
        .iter()
        .find(|w| w.hwnd == front && !w.app_id.is_empty())
    else {
        return Vec::new();
    };
    windows
        .iter()
        .filter(|w| w.app_id == app.app_id)
        .map(|w| w.hwnd)
        .collect()
}

fn window_caption(title: &str) -> String {
    title
        .trim()
        .chars()
        .take(160)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .replace('&', "&&")
}

/// Query titles only while the user is actually browsing the Window menu.
/// Never collect browser windows across different application profiles.
fn append_windows(entries: &mut Vec<Entry>, front: Target, app_name: &str) {
    let mut handles = Vec::new();
    with_app("application windows", |app| {
        handles = same_app(&app.windows, front.window);
        Ok(())
    });
    let end = entries.len();
    for window in handles {
        let Some(t) = Target::identify(window) else {
            continue;
        };
        // SAFETY: A closed, hidden or recycled window is not a candidate.
        if !unsafe { IsWindowVisible(t.hwnd()) }.as_bool() {
            continue;
        }
        let name = window_caption(&tracker::title(window));
        if entries.len() == end {
            entries.push(Entry::divider());
        }
        entries.push(Entry {
            name: if name.is_empty() {
                window_caption(app_name)
            } else {
                name
            },
            checked: t == front,
            enabled: true,
            command: Command::Activate(t),
        });
    }
}

fn caption(text: &str) -> String {
    let s = text.split('\t').next().unwrap_or_default().trim();
    let s = s
        .strip_suffix(')')
        .and_then(|p| p.rsplit_once("(&"))
        .filter(|(_, key)| key.chars().count() == 1)
        .map_or(s, |(main, _)| main);
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '&' && chars.next_if_eq(&'&').is_none() {
            continue;
        }
        if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().chars().take(48).collect()
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Model {
    target: Target,
    zh: bool,
    mac: bool,
    profile: Profile,
    app: String,
    exe: String,
    headings: Vec<(String, Page)>,
    needs_probe: bool,
}
impl Model {
    #[cfg(test)]
    pub(crate) fn test_fixture(app: &str) -> Arc<Self> {
        let profile = Profile::Explorer;
        let mut value = Self {
            target: Target {
                window: 0,
                pid: 0,
                thread: 0,
            },
            zh: true,
            mac: true,
            profile,
            app: app.to_owned(),
            exe: String::new(),
            needs_probe: false,
            headings: profile
                .pages()
                .iter()
                .map(|p| (presets::title(p, true).into(), p.clone()))
                .collect(),
        };
        value.complete();
        Arc::new(value)
    }
    pub(crate) fn headings(&self) -> impl Iterator<Item = &str> {
        self.headings.iter().map(|(s, _)| s.as_str())
    }
    fn new(target: Target, app: &str, zh: bool, mac: bool) -> Option<Self> {
        let desktop = tracker::is_desktop(target.hwnd());
        if !desktop
            && (tracker::window_is_fullscreen(target.window)
                || tracker::is_switch_transient(target.hwnd()))
        {
            return None;
        }
        let exe = tracker::process_image(target.pid)?;
        let profile = Profile::of(&exe, desktop);
        let mut headings = if desktop {
            Vec::new()
        } else {
            native::headings(target)
        };
        let needs_probe =
            headings.is_empty() && matches!(profile, Profile::Other | Profile::Editor);
        if headings.is_empty() {
            headings.extend(
                profile
                    .pages()
                    .iter()
                    .map(|page| (presets::title(page, zh).into(), page.clone())),
            );
        }
        let app = if app.is_empty() {
            local(zh, "应用", "App")
        } else {
            app
        }
        .to_owned();
        let mut model = Self {
            target,
            zh,
            mac,
            profile,
            app,
            exe,
            headings,
            needs_probe,
        };
        model.complete();
        Some(model)
    }
    fn complete(&mut self) {
        self.headings
            .insert(0, (self.app.clone(), Page::Application));
        if self.profile != Profile::Desktop
            && !self
                .headings
                .iter()
                .any(|(t, _)| matches!(t.to_lowercase().as_str(), "窗口" | "window" | "windows"))
        {
            self.headings
                .push((presets::title(&Page::Window, self.zh).into(), Page::Window));
        }
    }
    fn rows(&self, page: &Page, visible: &[Hit]) -> Vec<Entry> {
        match page {
            Page::Native(path) => native::rows(self.target, path),
            Page::Overflow => self
                .headings
                .iter()
                .enumerate()
                .filter(|(i, _)| !visible.iter().any(|h| h.index == *i))
                .map(|(_, (s, p))| {
                    Entry::new(
                        format!("{}\t›", s.replace('&', "&&")),
                        Command::Page(p.clone()),
                    )
                })
                .collect(),
            _ => {
                let mut rows = presets::rows(
                    self.profile,
                    page,
                    self.zh,
                    self.mac,
                    self.target,
                    &self.app,
                );
                if *page == Page::Window && self.target.current() {
                    append_windows(&mut rows, self.target, &self.app);
                }
                rows
            }
        }
    }
    fn execute(&self, command: Command) -> Option<Outside> {
        let t = self.target;
        if !t.current() {
            return None;
        }
        match command {
            Command::Native(path) => {
                native::invoke(t, &path);
            }
            Command::Key(key) => {
                key.send_to(t.window);
            }
            Command::System(id)
                if matches!(id, SC_MAXIMIZE | SC_MINIMIZE | SC_RESTORE | SC_CLOSE)
                    && self.profile != Profile::Desktop =>
            {
                // SAFETY: Only the current application's own window handles this command.
                unsafe {
                    let _ = PostMessageW(
                        Some(t.hwnd()),
                        WM_SYSCOMMAND,
                        WPARAM(id as usize),
                        LPARAM(0),
                    );
                }
            }
            Command::Activate(other)
                if other != t
                && Target::identify(other.window) == Some(other)
                // SAFETY: The original owner still matches the checked menu entry.
                && unsafe { IsWindowVisible(other.hwnd()) }.as_bool() =>
            {
                return Some(Outside::Activate(vec![other.window]));
            }
            Command::Folder(path) => return Some(Outside::Open(path.into())),
            Command::Reveal if !self.exe.is_empty() => {
                return Some(Outside::Reveal(self.exe.clone()));
            }
            _ => (),
        }
        None
    }
}
pub(crate) const OVERFLOW: usize = usize::MAX;
#[derive(Clone, Copy)]
pub(crate) struct Hit {
    pub(crate) index: usize,
    pub(crate) rect: RECT,
}

pub(crate) struct Request {
    pub(crate) model: Arc<Model>,
    pub(crate) hits: Vec<Hit>,
    pub(crate) selected: usize,
}

impl App {
    pub(super) fn global_model(&mut self, window: isize, name: &str) -> Option<Arc<Model>> {
        if !self.config.menu_bar_global_menus || !self.config.menu_bar {
            self.app_menus = None;
            return None;
        }
        let Some(t) = Target::identify(window) else {
            self.app_menus = None;
            return None;
        };
        let zh = strings::language() == Language::Zh;
        let mac = self.config.mac_shortcuts;
        if let Some(model) = &self.app_menus
            && model.target == t
            && model.zh == zh
            && model.mac == mac
            && model.app == name
        {
            return Some(model.clone());
        }
        self.app_menus = Model::new(t, name, zh, mac).map(Arc::new);
        self.request_probe();
        self.app_menus.clone()
    }
    fn request_probe(&mut self) {
        if self.menu_probe.is_none()
            && let Some(model) = &self.app_menus
            && model.needs_probe
        {
            self.menu_probe = Probe::start(model.target, self.input);
        }
    }
    pub(super) fn on_menu_probe(&mut self) -> Result<()> {
        let Some((target, found)) = self
            .menu_probe
            .as_ref()
            .and_then(|p| p.poll().map(|r| (p.target(), r)))
        else {
            return Ok(());
        };
        self.menu_probe = None;
        if let Some(model) = &mut self.app_menus {
            if model.target != target {
                self.request_probe();
            } else if target.current() && !self.menu_open {
                let m = Arc::make_mut(model);
                m.needs_probe = false;
                if !found.is_empty() {
                    m.headings = found
                        .into_iter()
                        .map(|h| (h.name.clone(), Page::Modern(h)))
                        .collect();
                    m.complete();
                    if let Some(bar) = &mut self.menubar {
                        let name = m.app.clone();
                        bar.set_front_app(&self.gfx, &name, Some(model.clone()))?;
                    }
                }
            }
        }
        Ok(())
    }
    pub(super) fn open_global(&mut self, req: Request) -> Result<Option<Outside>> {
        if self.menu_open || !self.config.menu_bar_global_menus || !req.model.target.current() {
            return Ok(None);
        }
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        if let Some(bar) = &mut self.menubar {
            bar.dismiss_panels(&self.gfx)?;
        }
        self.menu_open = true;
        self.render()?;
        Ok(Some(Outside::AppMenu(Box::new((self.gfx.clone(), req)))))
    }
    pub(super) fn close_global(&mut self) -> Result<()> {
        self.menu_open = false;
        if let Some(bar) = &mut self.menubar {
            bar.each_bar(|bar| bar.mark_heading(&self.gfx, None))?;
        }
        self.after_menu()?;
        self.update_menu_bar_app()?;
        self.request_probe();
        Ok(())
    }
}
fn highlight(hit: Hit) {
    with_app("application menu", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.bar_at(hit.rect)
                .mark_heading(&app.gfx, Some(hit.index))?;
        }
        Ok(())
    });
}
pub(super) fn show(gfx: Gfx, request: Request, owner: HWND) -> Option<Outside> {
    let Request {
        model,
        hits,
        mut selected,
    } = request;
    let visible: Vec<_> = hits.iter().map(|h| h.rect).collect();
    let mut stack = Vec::new();
    let mut offset = 0usize;
    loop {
        let hit = *hits.get(selected)?;
        if !model.target.current() {
            return None;
        }
        if stack.is_empty() {
            stack.push(if hit.index == OVERFLOW {
                Page::Overflow
            } else {
                model.headings.get(hit.index)?.1.clone()
            });
            highlight(hit);
        }
        let page = stack.last()?;
        if let Page::Modern(h) = page {
            accessibility::open(model.target, h.clone());
            return None;
        }
        let all = model.rows(page, &hits);
        let mut entries = Vec::new();
        let zh = model.zh;
        let anchor = POINT {
            x: hit.rect.left,
            y: hit.rect.bottom,
        };
        let per_page = muelle_shell::system::monitor_at(anchor).map_or(20, |m| {
            (((m.work_bottom - anchor.y) as f32 / m.scale - 80.) / 25.).clamp(6., 32.) as usize
        });
        if stack.len() > 1 || offset != 0 {
            entries.push(Entry::new(
                local(zh, "‹  返回", "‹  Back").into(),
                Command::Back,
            ));
            entries.push(Entry::divider());
        }
        let more = offset + per_page < all.len();
        entries.extend(all.into_iter().skip(offset).take(per_page));
        if more {
            entries.push(Entry::new(
                local(zh, "更多…", "More…").into(),
                Command::More(offset + per_page),
            ));
        }
        if entries.is_empty() {
            return None;
        }
        let rows: Vec<_> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| e.menu_item(i))
            .collect();
        let picked = menu::show_across(&gfx, owner, &rows, anchor, &visible, selected)?;
        if let Some(index) = picked.checked_sub(menu::SWITCH_HEADING) {
            selected = index as usize;
            stack.clear();
            offset = 0;
            continue;
        }
        let chosen = entries.into_iter().nth(picked.checked_sub(1)? as usize)?;
        if !chosen.enabled {
            return None;
        }
        match chosen.command {
            Command::Back if offset != 0 => offset = offset.saturating_sub(per_page),
            Command::Back => {
                stack.pop();
                offset = 0;
            }
            Command::More(next) => offset = next,
            Command::Page(sub) => {
                stack.push(sub);
                offset = 0;
            }
            action => return model.execute(action),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_list_keeps_minimized_peers_and_does_not_mix_browser_profiles() {
        let window = |hwnd, app: &str, minimized| tracker::TrackedWindow {
            hwnd,
            app_id: app.into(),
            minimized,
        };
        let set = [
            window(21, "chrome/personal", false),
            window(11, "chrome/work", false),
            window(31, "chrome/personal", true),
            window(95, "", false),
        ];
        assert_eq!(same_app(&set, 21), vec![21, 31]);
        assert_eq!(same_app(&set, 11), vec![11]);
        assert!(same_app(&set, 78).is_empty() && same_app(&set, 95).is_empty());
        assert_eq!(window_caption("  R&D\tCtrl+W\n "), "R&&D Ctrl+W");
        assert_eq!(window_caption(&"A".repeat(400)).len(), 160);
    }
    #[test]
    fn explorer_files_keep_windows_and_command_labels_in_sync() {
        let target = Target {
            window: 0,
            pid: 0,
            thread: 0,
        };
        let labels = |mac| {
            presets::rows(
                Profile::Explorer,
                &Page::File,
                true,
                mac,
                target,
                "Explorer",
            )
            .into_iter()
            .map(|row| row.name)
            .collect::<Vec<_>>()
        };
        let windows = labels(false);
        let mac = labels(true);
        assert!(windows.contains(&"新建文件夹\tCtrl+Shift+N".into()));
        assert!(windows.contains(&"显示简介\tAlt+↵".into()));
        assert!(mac.contains(&"新建文件夹\t⇧⌘N".into()));
        assert!(mac.contains(&"显示简介\t⌘I".into()));
    }

    #[test]
    fn captions_preserve_escaped_ampersands_and_strip_local_access_keys() {
        assert_eq!(caption("&File\tAlt+F"), "File");
        assert_eq!(caption("文件(&F)"), "文件");
        assert_eq!(caption("R&&D"), "R&D");
        assert_eq!(caption("&Edit (&E)"), "Edit");
        assert_eq!(caption("保存 (草稿)"), "保存 (草稿)");
    }
    #[test]
    fn profile_names_use_exact_executables_and_unknown_never_assumes_editing() {
        assert_eq!(
            Profile::of(r"C:\Browser\CHROME.EXE", false),
            Profile::Chromium
        );
        assert_eq!(Profile::of("my-chrome.exe", false), Profile::Other);
        assert_eq!(Profile::of("winword.exe", false), Profile::Office);
        assert_eq!(Profile::of("code.exe", false), Profile::Code);
        assert_eq!(Profile::of("explorer.exe", false), Profile::Explorer);
        assert_eq!(Profile::of("explorer.exe", true), Profile::Desktop);
        assert!(Profile::Other.pages().is_empty());
        assert_eq!(Profile::Desktop.pages(), &[Page::Go]);
    }
    #[test]
    fn overflow_keeps_exactly_the_headings_that_did_not_fit() {
        let model = Model {
            target: Target {
                window: 0,
                pid: 0,
                thread: 0,
            },
            zh: true,
            mac: true,
            profile: Profile::Explorer,
            exe: String::new(),
            app: "Explorer".into(),
            needs_probe: false,
            headings: vec![
                ("Explorer".into(), Page::Application),
                ("文件".into(), Page::File),
                ("显示".into(), Page::View),
                ("前往".into(), Page::Go),
            ],
        };
        let slots = [0, 1, OVERFLOW].map(|index| Hit {
            index,
            rect: RECT::default(),
        });
        let rows = model.rows(&Page::Overflow, &slots);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].command, Command::Page(Page::View));
        assert_eq!(rows[1].command, Command::Page(Page::Go));
        assert!(model.execute(Command::Folder("shell:Downloads")).is_none());
        assert!(model.execute(Command::Reveal).is_none());
    }
    #[test]
    fn no_folder_path_is_taken_from_an_application_label() {
        let target = Target {
            window: 0,
            pid: 0,
            thread: 0,
        };
        let result = presets::rows(
            Profile::Explorer,
            &Page::Go,
            true,
            false,
            target,
            "untrusted",
        );
        assert!(
            result
                .iter()
                .any(|e| e.command == Command::Folder("shell:Downloads"))
        );
        assert!(result.iter().all(|e| match e.command {
            Command::Folder(s) => s.starts_with("shell:") && !s.contains("untrusted"),
            _ => true,
        }));
        let edit = presets::rows(Profile::Chromium, &Page::Edit, true, true, target, "");
        assert!(
            edit.iter()
                .any(|e| e.command == Command::Key(Shortcut::key(0x43).ctrl())
                    && e.name.ends_with("\t⌘C"))
        );
        let explorer = presets::rows(Profile::Explorer, &Page::View, true, true, target, "");
        assert!(explorer.iter().any(|e| e.name.ends_with("\tCtrl+L")));
    }
}
