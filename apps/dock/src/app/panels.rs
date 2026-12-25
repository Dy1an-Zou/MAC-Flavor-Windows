//! User shortcuts for the two read-only Dock and status surfaces. The running
//! process owns the data, layout and actions. Commands take no paths or input
//! coordinates and cannot dispatch a file, launch Settings or edit anything.
use super::{App, Role, WINDOW_CLASS};
use crate::folder_stack_view::sources::Kind;
use anyhow::{Result, bail, ensure};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::WindowsAndMessaging::{
        FindWindowW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_APP,
    },
};

pub(super) const COMMAND: u32 = WM_APP + 142;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Operation {
    Show,
    Hide,
    Toggle,
    Visible,
}
impl Operation {
    fn decode(code: isize) -> Option<Self> {
        match code {
            1 => Some(Self::Show),
            2 => Some(Self::Hide),
            3 => Some(Self::Toggle),
            4 => Some(Self::Visible),
            _ => None,
        }
    }
    pub(crate) fn desired(self, open: bool) -> bool {
        match self {
            Self::Show => true,
            Self::Hide => false,
            Self::Toggle => !open,
            Self::Visible => open,
        }
    }
}

pub(crate) fn request(name: &str, op: &str) -> Result<()> {
    let panel = match name {
        "downloads" => 1,
        "accessories" => 2,
        "tray" => 3,
        _ => bail!("unknown panel"),
    };
    let op = match op {
        "show" => 1,
        "hide" => 2,
        "toggle" => 3,
        "visible" => 4,
        _ => bail!("unknown panel command"),
    };
    let mut reply = 0;
    // SAFETY: This is a synchronous, bounded call to our existing input
    // window. Only integer selectors cross the process boundary.
    let answer = unsafe {
        let hwnd = FindWindowW(WINDOW_CLASS, None)?;
        SendMessageTimeoutW(
            hwnd,
            COMMAND,
            WPARAM(panel),
            LPARAM(op),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            2000,
            Some(&mut reply),
        )
    };
    ensure!(answer.0 != 0 && reply == 1, "panel not available");
    Ok(())
}

impl App {
    pub(super) fn panel_command(&mut self, panel: usize, op: isize) -> Result<bool> {
        let Some(op) = Operation::decode(op) else {
            return Ok(false);
        };
        if self.menu_open || self.drag.is_some() || self.press.is_some() || self.fullscreen {
            return Ok(false);
        }
        match panel {
            1 => {
                let Some(path) = self
                    .downloads
                    .clone()
                    .filter(|_| self.config.show_downloads)
                else {
                    return Ok(false);
                };
                if self
                    .folder_stack
                    .as_ref()
                    .is_some_and(|v| v.kind != Kind::Downloads || v.dock != self.input)
                {
                    return Ok(false);
                }
                let active = self.folder_stack.as_ref().is_some_and(|v| !v.closing());
                if op == Operation::Visible {
                    return Ok(self.folder_stack.as_ref().is_some_and(|v| v.is_visible()));
                }
                if op.desired(active) == active {
                    return Ok(true);
                }
                if self.switching || self.stage.is_none() {
                    return Ok(false);
                }
                if !active {
                    self.peek_for_attention(0.3)?;
                }
                self.open_stack_on(self.input, Role::Folder, &path)?;
                Ok(self.folder_stack.as_ref().is_some_and(|v| !v.closing()) != active)
            }
            2 | 3 => match self.menubar.as_mut() {
                Some(bar) => bar.status_shortcut(&self.gfx, op, panel == 3),
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_operations_are_idempotent_and_only_toggle_reverses() {
        assert!(Operation::decode(-1).is_none() && Operation::decode(5).is_none());
        for open in [true, false] {
            assert!(Operation::Show.desired(open));
            assert!(!Operation::Hide.desired(open));
            assert_eq!(Operation::Toggle.desired(open), !open);
            assert_eq!(Operation::Visible.desired(open), open);
        }
    }
}
