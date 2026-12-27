//! Read the foreground window's HMENU by position. Never dereference the
//! app's bitmap, menu data or owner-drawn pointers. Keep the menu, its item
//! id, text and submenu together so a rebuilt menu cannot redirect a click.
use super::{Command, Entry, Page, Target};
use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::PWSTR,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub(super) name: String,
    parent: isize,
    index: u32,
    id: u32,
    child: isize,
    enabled: bool,
    checked: bool,
    separator: bool,
}

fn menu(raw: isize) -> HMENU {
    HMENU(raw as _)
}
fn get(parent: isize, index: u32) -> Option<Item> {
    let mut label = [0u16; 512];
    let mut info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE | MIIM_STRING | MIIM_ID | MIIM_STATE | MIIM_SUBMENU,
        dwTypeData: PWSTR(label.as_mut_ptr()),
        cch: label.len() as u32,
        ..Default::default()
    };
    // SAFETY: Win32 copies the label into this local, bounded UTF-16 buffer.
    unsafe { GetMenuItemInfoW(menu(parent), index, true, &mut info) }.ok()?;
    Some(Item {
        parent,
        index,
        id: info.wID,
        child: info.hSubMenu.0 as isize,
        name: String::from_utf16_lossy(&label[..(info.cch as usize).min(label.len())]),
        checked: info.fState.contains(MFS_CHECKED),
        enabled: (info.fState.0 & MFS_DISABLED.0) == 0,
        separator: info.fType.contains(MFT_SEPARATOR),
    })
}

fn entries(parent: isize, limit: i32) -> impl Iterator<Item = Item> {
    // SAFETY: The OS validates this borrowed menu handle.
    let count = if parent == 0 {
        0
    } else {
        unsafe { GetMenuItemCount(Some(menu(parent))) }
    }
    .clamp(0, limit);
    (0..count).filter_map(move |n| get(parent, n as u32))
}
fn root(t: Target) -> isize {
    // SAFETY: No ownership or mutation.
    unsafe { GetMenu(t.hwnd()).0 as isize }
}

pub(super) fn headings(target: Target) -> Vec<(String, Page)> {
    entries(root(target), 32)
        .filter(|i| !i.separator && i.enabled && !i.name.is_empty())
        .map(|i| (super::caption(&i.name), Page::Native(vec![i])))
        .filter(|(n, _)| !n.is_empty())
        .collect()
}

fn valid(t: Target, path: &[Item]) -> bool {
    t.current() && unchanged(root(t), path)
}
fn unchanged(mut parent: isize, path: &[Item]) -> bool {
    if path.is_empty() || parent == 0 {
        return false;
    }
    for item in path {
        if !item.enabled || item.parent != parent || get(parent, item.index).as_ref() != Some(item)
        {
            return false;
        }
        parent = item.child;
    }
    true
}

pub(super) fn rows(target: Target, path: &[Item]) -> Vec<Entry> {
    if !valid(target, path) {
        return Vec::new();
    }
    let Some(last) = path.last() else {
        return Vec::new();
    };
    if last.child == 0 {
        return vec![Entry::new(
            last.name.clone(),
            Command::Native(path.to_vec()),
        )];
    }
    let mut rows = Vec::new();
    for item in entries(last.child, 160) {
        if item.separator {
            if rows
                .last()
                .is_some_and(|r: &Entry| r.command != Command::Divider)
            {
                rows.push(Entry::divider());
            }
            continue;
        }
        if item.name.is_empty() {
            continue;
        }
        let sub = item.child != 0;
        let mut next = path.to_vec();
        let mut name = item.name.clone();
        if sub {
            name.push_str("\t›");
        }
        let enabled = item.enabled && (!sub || path.len() < 10);
        let checked = item.checked;
        next.push(item);
        rows.push(Entry {
            name,
            enabled,
            checked,
            command: if sub {
                Command::Page(Page::Native(next))
            } else {
                Command::Native(next)
            },
        });
    }
    if rows.last().is_some_and(|r| r.command == Command::Divider) {
        rows.pop();
    }
    rows
}

pub(super) fn invoke(t: Target, path: &[Item]) -> bool {
    if !valid(t, path) {
        return false;
    }
    let Some(item) = path.last().filter(|i| i.child == 0 && !i.separator) else {
        return false;
    };
    let mut info = MENUINFO {
        cbSize: size_of::<MENUINFO>() as u32,
        fMask: MIM_STYLE,
        ..Default::default()
    };
    // SAFETY: Dispatch only a revalidated, enabled leaf of this same window.
    // WM_COMMAND carries a WORD. Never truncate a different id into that space.
    unsafe {
        if GetMenuInfo(menu(item.parent), &mut info).is_err() || !t.current() {
            return false;
        }
        if info.dwStyle.contains(MNS_NOTIFYBYPOS) {
            PostMessageW(
                Some(t.hwnd()),
                WM_MENUCOMMAND,
                WPARAM(item.index as usize),
                LPARAM(item.parent),
            )
            .is_ok()
        } else if (1..=u32::from(u16::MAX)).contains(&item.id) {
            PostMessageW(
                Some(t.hwnd()),
                WM_COMMAND,
                WPARAM(item.id as usize),
                LPARAM(0),
            )
            .is_ok()
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{PCWSTR, w};
    #[test]
    fn win32_snapshot_rejects_a_disabled_or_replaced_command() -> anyhow::Result<()> {
        // A private detached HMENU. No visible window or user input.
        unsafe {
            let parent = CreateMenu()?;
            let sub = CreatePopupMenu()?;
            AppendMenuW(parent, MF_POPUP, sub.0 as usize, w!("&File"))?;
            AppendMenuW(sub, MF_STRING | MF_CHECKED, 31, w!("&Open\tCtrl+O"))?;
            AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null())?;
            AppendMenuW(sub, MF_STRING | MF_GRAYED, 32, w!("Print"))?;
            let root = parent.0 as isize;
            let a = get(root, 0).ok_or_else(|| anyhow::anyhow!("missing test menu parent"))?;
            let items: Vec<_> = entries(a.child, 20).collect();
            assert_eq!(items.len(), 3);
            assert!(
                items[0].enabled && items[0].checked && items[1].separator && !items[2].enabled
            );
            assert_eq!(items[0].id, 31);
            let path = [a.clone(), items[0].clone()];
            assert!(unchanged(root, &path));
            assert!(!unchanged(0, &path));
            assert!(!unchanged(root, &[]));
            assert!(!unchanged(root, &[a, items[2].clone()]));
            ModifyMenuW(sub, 0, MF_BYPOSITION | MF_STRING, 31, w!("Changed"))?;
            assert!(!unchanged(root, &path));
            DestroyMenu(parent)?;
            assert!(!unchanged(root, &path));
        }
        Ok(())
    }
}
