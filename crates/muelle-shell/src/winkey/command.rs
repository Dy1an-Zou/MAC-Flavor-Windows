//! Command is an opt-in translation of explicit chords. The real Win key
//! still belongs to Windows. No text, scan history or clipboard data is kept.
use super::{MASK, down, is_windows, stroke};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{PostMessageW, SC_MINIMIZE, WM_SYSCOMMAND},
    },
};

/// Shortcuts are defined in Windows terms so application menus use the same
/// sender as the keyboard. Never accept arbitrary text or a string to run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Shortcut {
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Shortcut {
    #[must_use]
    pub const fn key(key: u16) -> Self {
        Self {
            key,
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
        }
    }
    #[must_use]
    pub const fn ctrl(self) -> Self {
        Self { ctrl: true, ..self }
    }
    #[must_use]
    pub const fn shift(self) -> Self {
        Self {
            shift: true,
            ..self
        }
    }
    #[must_use]
    pub const fn alt(self) -> Self {
        Self { alt: true, ..self }
    }
    #[must_use]
    pub const fn win(self) -> Self {
        Self { win: true, ..self }
    }
    /// Menu hints reflect the actual key map, including reserved Windows
    /// chords (Win+L, for example, never stands for Ctrl+L).
    #[must_use]
    pub fn uses_command_key(self) -> bool {
        let mods = Mods {
            left: true,
            shift: self.shift,
            ..Default::default()
        };
        matches!(translate(self.key,mods,false),Some(Action::Keys(s)) if self==s)
    }
    /// Only the window which owned the menu may receive its shortcut.
    pub fn send_to(self, target: isize) -> bool {
        let frame = sequence(self, None, false);
        if [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU]
            .into_iter()
            .any(down)
        {
            return false;
        }
        deliver(target, &frame)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Keys(Shortcut),
    Minimize,
    Search,
}
#[derive(Clone, Copy, Debug, Default)]
struct Mods {
    left: bool,
    right: bool,
    shift: bool,
    control: bool,
    alt: bool,
}

impl Mods {
    fn current() -> Self {
        Self {
            left: down(VK_LWIN),
            right: down(VK_RWIN),
            shift: down(VK_SHIFT),
            control: down(VK_CONTROL),
            alt: down(VK_MENU),
        }
    }
    fn command(self) -> Option<VIRTUAL_KEY> {
        match (self.left, self.right, self.control, self.alt) {
            (true, false, false, false) => Some(VK_LWIN),
            (false, true, false, false) => Some(VK_RWIN),
            _ => None,
        }
    }
}

fn translate(key: u16, mods: Mods, search: bool) -> Option<Action> {
    mods.command()?;
    let chord = match VIRTUAL_KEY(key) {
        // Preserve Cmd-L in the browser's menu only. Win+L must always
        // lock the desktop. Additional modifiers are deliberately opt-in.
        VK_SPACE if !mods.shift => {
            if search {
                return Some(Action::Search);
            }
            Shortcut::key(VK_S.0).win()
        }
        VK_TAB => Shortcut::key(VK_TAB.0).alt(),
        VK_Q if !mods.shift => Shortcut::key(VK_F4.0).alt(),
        VK_M | VK_H if !mods.shift => return Some(Action::Minimize),
        VK_LEFT => Shortcut::key(VK_HOME.0),
        VK_RIGHT => Shortcut::key(VK_END.0),
        VK_UP => Shortcut::key(VK_HOME.0).ctrl(),
        VK_DOWN => Shortcut::key(VK_END.0).ctrl(),
        VK_A | VK_C | VK_X | VK_F | VK_N | VK_O | VK_P | VK_B | VK_I | VK_U | VK_K | VK_Y
        | VK_W
            if !mods.shift =>
        {
            Shortcut::key(key).ctrl()
        }
        VK_F | VK_N | VK_P | VK_O | VK_B if mods.shift => Shortcut::key(key).ctrl(),
        VK_V | VK_S | VK_Z | VK_T | VK_R | VK_OEM_PLUS | VK_OEM_MINUS | VK_0 => {
            Shortcut::key(key).ctrl()
        }
        VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 | VK_7 | VK_8 | VK_9 if !mods.shift => {
            Shortcut::key(key).ctrl()
        }
        _ => return None,
    };
    Some(Action::Keys(if mods.shift { chord.shift() } else { chord }))
}

/// Explorer distinguishes file info and the enclosing folder from formatting
/// and text navigation. The same two commands are labelled in the Go/File menus.
fn folder_chord(key: VIRTUAL_KEY, shift: bool, class: &str) -> Option<Shortcut> {
    if shift || !matches!(class, "CabinetWClass" | "ExploreWClass") {
        return None;
    }
    match key {
        VK_I => Some(Shortcut::key(VK_RETURN.0).alt()),
        VK_UP => Some(Shortcut::key(VK_UP.0).alt()),
        _ => None,
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Step {
    key: u16,
    up: bool,
}
#[derive(Default)]
struct Frame {
    steps: [Step; 16],
    len: usize,
}
impl Frame {
    fn push(&mut self, key: u16, up: bool) {
        self.steps[self.len] = Step { key, up };
        self.len += 1;
    }
    fn mask(&mut self) {
        self.push(MASK.0, false);
        self.push(MASK.0, true);
    }
    fn steps(&self) -> &[Step] {
        &self.steps[..self.len]
    }
}

// A single atomic SendInput batch temporarily releases the physically
// held Win key. The final mask prevents Start opening on the real key-up.
fn sequence(s: Shortcut, win: Option<VIRTUAL_KEY>, shift_down: bool) -> Frame {
    let mut frame = Frame::default();
    if let Some(k) = win {
        frame.mask();
        frame.push(k.0, true);
    }
    let mods = [
        (VK_LWIN, s.win),
        (VK_LCONTROL, s.ctrl),
        (VK_LMENU, s.alt),
        (VK_LSHIFT, s.shift && !shift_down),
    ];
    for (k, used) in mods {
        if used {
            frame.push(k.0, false);
        }
    }
    frame.push(s.key, false);
    frame.push(s.key, true);
    for (k, used) in mods.into_iter().rev() {
        if used {
            frame.push(k.0, true);
        }
    }
    if let Some(k) = win {
        frame.push(k.0, false);
        frame.mask();
    }
    frame
}
fn input(s: Step) -> INPUT {
    let mut flags = if s.up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    if is_windows(s.key)
        || matches!(
            VIRTUAL_KEY(s.key),
            VK_HOME
                | VK_END
                | VK_LEFT
                | VK_RIGHT
                | VK_UP
                | VK_DOWN
                | VK_DELETE
                | VK_NEXT
                | VK_PRIOR
                | VK_INSERT
        )
    {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    stroke(VIRTUAL_KEY(s.key), flags)
}

fn deliver(target: isize, frame: &Frame) -> bool {
    let mut inputs = [INPUT::default(); 16];
    for (slot, &step) in inputs.iter_mut().zip(frame.steps()) {
        *slot = input(step);
    }
    if target == 0 || crate::tracker::foreground_window() != target {
        return false;
    }
    // SAFETY: Every entry is a key with initialized KEYBDINPUT. UIPI
    // restrictions are left in place. Never retry the application command.
    let sent = unsafe { SendInput(&inputs[..frame.len], size_of::<INPUT>() as i32) } as usize;
    if sent == 0 {
        return false;
    }
    if sent < frame.len {
        let release = recover(&frame.steps()[..sent]);
        for (slot, &step) in inputs.iter_mut().zip(release.steps()) {
            *slot = input(step);
        }
        if release.len > 0 {
            // SAFETY: Only release keys left down by this partial dispatch.
            unsafe {
                SendInput(&inputs[..release.len], size_of::<INPUT>() as i32);
            }
        }
    }
    true
}
fn recover(sent: &[Step]) -> Frame {
    let mut result = Frame::default();
    for (i, s) in sent.iter().enumerate().rev() {
        if !s.up && !sent[i + 1..].iter().any(|next| next.key == s.key) {
            result.push(s.key, true);
        }
    }
    result
}

#[derive(Default)]
pub(super) struct Held {
    // One bit per currently consumed shortcut. Pass-through keys aren't stored.
    consumed: [u64; 4],
}
impl Held {
    pub(super) fn set(&mut self, key: u16, v: bool) -> bool {
        let Some(word) = self.consumed.get_mut((key / 64) as usize) else {
            return false;
        };
        let bit = 1u64 << (key % 64);
        let was = *word & bit != 0;
        if v {
            *word |= bit;
        } else {
            *word &= !bit;
        }
        was
    }
}

fn reserved_by_search(key: u16, mods: Mods, reserved: Option<muelle_config::Hotkey>) -> bool {
    use muelle_config::{MOD_SHIFT, MOD_WIN};
    let modifiers = MOD_WIN | if mods.shift { MOD_SHIFT } else { 0 };
    mods.command().is_some()
        && reserved
            .is_some_and(|hotkey| hotkey.key == u32::from(key) && hotkey.modifiers == modifiers)
}

pub(super) fn press(
    key: u16,
    search: Option<(isize, u32)>,
    repeat: bool,
    reserved: Option<muelle_config::Hotkey>,
) -> bool {
    if is_windows(key) {
        return false;
    }
    let mods = Mods::current();
    if reserved_by_search(key, mods, reserved) {
        return false;
    }
    let Some(action) = translate(key, mods, search.is_some()) else {
        return false;
    };
    let target = crate::tracker::foreground_window();
    if target == 0 {
        return false;
    }
    if crate::tracker::window_is_fullscreen(target) {
        // The shell itself fills a screen, but Spotlight and switching apps
        // must still work on the desktop. Never minimize or close the shell.
        if !matches!(VIRTUAL_KEY(key), VK_SPACE | VK_TAB)
            || !crate::tracker::is_desktop(HWND(target as _))
        {
            return false;
        }
    }
    if repeat
        && !matches!(
            VIRTUAL_KEY(key),
            VK_LEFT | VK_RIGHT | VK_DOWN | VK_UP | VK_OEM_MINUS | VK_OEM_PLUS
        )
    {
        return true;
    }
    match action {
        Action::Keys(s) => {
            let s = if matches!(VIRTUAL_KEY(key), VK_I | VK_UP) && !mods.shift {
                folder_chord(
                    VIRTUAL_KEY(key),
                    mods.shift,
                    &crate::tracker::class_name(HWND(target as _)),
                )
                .unwrap_or(s)
            } else {
                s
            };
            deliver(target, &sequence(s, mods.command(), mods.shift))
        }
        Action::Minimize | Action::Search => {
            if !super::mask_chord() || crate::tracker::foreground_window() != target {
                return false;
            }
            let (to, msg, param) =
                if let Some((to, msg)) = search.filter(|_| action == Action::Search) {
                    (to, msg, 0)
                } else {
                    (target, WM_SYSCOMMAND, SC_MINIMIZE as usize)
                };
            // SAFETY: Posts a parameter-only request to the previously checked
            // foreground window or to the app's own search message queue.
            unsafe { PostMessageW(Some(HWND(to as *mut _)), msg, WPARAM(param), LPARAM(0)).is_ok() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CMD: Mods = Mods {
        left: true,
        right: false,
        shift: false,
        control: false,
        alt: false,
    };

    #[test]
    fn finder_chords_keep_editor_navigation_and_formatting_separate() {
        for class in ["CabinetWClass", "ExploreWClass"] {
            assert_eq!(
                folder_chord(VK_I, false, class),
                Some(Shortcut::key(VK_RETURN.0).alt())
            );
            assert_eq!(
                folder_chord(VK_UP, false, class),
                Some(Shortcut::key(VK_UP.0).alt())
            );
            assert_eq!(folder_chord(VK_UP, true, class), None);
        }
        assert_eq!(folder_chord(VK_I, false, "MozillaWindowClass"), None);
        assert_eq!(folder_chord(VK_UP, false, "Chrome_WidgetWin_1"), None);
        assert_eq!(
            translate(VK_I.0, CMD, false),
            Some(Action::Keys(Shortcut::key(VK_I.0).ctrl()))
        );
        assert_eq!(
            translate(VK_N.0, Mods { shift: true, ..CMD }, false),
            Some(Action::Keys(Shortcut::key(VK_N.0).ctrl().shift()))
        );
    }

    #[test]
    fn user_registered_search_only_wins_on_its_exact_chord() {
        let custom = muelle_config::Hotkey::parse("Win+Shift+F");
        assert!(reserved_by_search(
            VK_F.0,
            Mods { shift: true, ..CMD },
            custom
        ));
        assert!(!reserved_by_search(VK_F.0, CMD, custom));
        assert!(!reserved_by_search(
            VK_S.0,
            Mods { shift: true, ..CMD },
            custom
        ));
        assert!(!reserved_by_search(VK_F.0, CMD, None));
    }
    #[test]
    fn menus_never_advertise_reserved_or_different_shortcuts_as_command() {
        assert!(Shortcut::key(VK_C.0).ctrl().uses_command_key());
        assert!(Shortcut::key(VK_S.0).ctrl().shift().uses_command_key());
        assert!(!Shortcut::key(VK_L.0).ctrl().uses_command_key());
        assert!(!Shortcut::key(VK_H.0).ctrl().uses_command_key());
        assert!(!Shortcut::key(VK_F4.0).alt().uses_command_key());
    }

    #[test]
    fn win_is_command_but_altgr_lock_and_unassigned_keys_pass() {
        for m in [
            CMD,
            Mods {
                left: false,
                right: true,
                ..CMD
            },
        ] {
            for key in [VK_A, VK_X, VK_C, VK_V, VK_S, VK_Z, VK_W, VK_T] {
                assert_eq!(
                    translate(key.0, m, true),
                    Some(Action::Keys(Shortcut::key(key.0).ctrl()))
                );
            }
            assert_eq!(
                translate(VK_Q.0, m, false),
                Some(Action::Keys(Shortcut::key(VK_F4.0).alt()))
            );
            assert_eq!(translate(VK_M.0, m, true), Some(Action::Minimize));
            assert_eq!(translate(VK_H.0, m, true), Some(Action::Minimize));
            assert_eq!(translate(VK_SPACE.0, m, true), Some(Action::Search));
            assert_eq!(
                translate(VK_SPACE.0, m, false),
                Some(Action::Keys(Shortcut::key(VK_S.0).win()))
            );
            assert_eq!(
                translate(VK_TAB.0, m, true),
                Some(Action::Keys(Shortcut::key(VK_TAB.0).alt()))
            );
            for key in [VK_L, VK_D, VK_ESCAPE, VK_E, VK_F9, VK_RETURN, VK_G] {
                assert_eq!(translate(key.0, m, true), None);
            }
        }
        for m in [
            Mods::default(),
            Mods { alt: true, ..CMD },
            Mods {
                control: true,
                ..CMD
            },
            Mods { right: true, ..CMD },
            Mods {
                control: true,
                alt: true,
                ..CMD
            },
        ] {
            assert_eq!(translate(VK_C.0, m, true), None);
        }
        assert_eq!(translate(VK_Q.0, Mods { shift: true, ..CMD }, true), None);
    }
    #[test]
    fn command_restores_only_its_modifier_and_masks_both_edges() {
        for win in [VK_LWIN, VK_RWIN] {
            let chord = sequence(Shortcut::key(VK_C.0).ctrl(), Some(win), false);
            let pairs: Vec<_> = chord.steps().iter().map(|s| (s.key, s.up)).collect();
            assert_eq!(
                pairs,
                [
                    (MASK.0, false),
                    (MASK.0, true),
                    (win.0, true),
                    (VK_LCONTROL.0, false),
                    (VK_C.0, false),
                    (VK_C.0, true),
                    (VK_LCONTROL.0, true),
                    (win.0, false),
                    (MASK.0, false),
                    (MASK.0, true)
                ]
            );
            for n in 0..chord.len {
                let unwind = recover(&chord.steps()[..n]);
                assert!(unwind.steps().iter().all(|s| s.up));
                for k in [VK_C, VK_LCONTROL, MASK] {
                    assert!(
                        !chord.steps()[..n]
                            .iter()
                            .chain(unwind.steps())
                            .rfind(|s| s.key == k.0)
                            .is_some_and(|s| !s.up)
                    );
                }
            }
        }
        let selecting = Mods { shift: true, ..CMD };
        assert_eq!(
            translate(VK_LEFT.0, selecting, true),
            Some(Action::Keys(Shortcut::key(VK_HOME.0).shift()))
        );
        let shift = sequence(Shortcut::key(VK_Z.0).ctrl().shift(), Some(VK_RWIN), true);
        assert!(
            shift
                .steps()
                .iter()
                .all(|s| s.key != VK_SHIFT.0 && s.key != VK_LSHIFT.0)
        );
        let mut held = Held::default();
        assert!(!held.set(VK_W.0, true));
        assert!(held.set(VK_W.0, true));
        assert!(!held.set(VK_V.0, false));
        assert!(held.set(VK_W.0, false));
        assert!(!held.set(VK_W.0, false));
    }
}
