//! Pinned dock folders and their glass stack popup (issue #176).

use anyhow::Result;
use muelle_config::{FolderSort, FolderView, PinnedFolder};
use muelle_core::magnify::magnify;
use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::SetTimer};

use crate::{
    folder_stack_view::{FolderStackView, StackAction, StackPlacement},
    menu::{self, MenuItem},
    scene::Theme,
    strings::text,
};

use super::{
    App, CMD_OPEN, CMD_REVEAL, HIDE_DELAY_MS, HIDE_TIMER, MenuRequest, MenuTarget, Outside, Role,
    Stage, preferences::save_pinned_folders,
};

// The built-in Downloads item has Role::Folder, separate from a pinned
// directory. Only the trash goes straight to Explorer on a primary click.
pub(super) fn folder_click(
    role: Role,
    id: String,
    pressed_open: Option<&str>,
    stack: impl FnOnce(Option<&str>) -> Result<Option<Outside>>,
) -> Result<Option<Outside>> {
    match role {
        Role::Folder | Role::PinnedFolder => {
            stack((pressed_open != Some(id.as_str())).then_some(id.as_str()))
        }
        Role::Trash => Ok(Some(Outside::Open(id))),
        _ => Ok(None),
    }
}

#[cfg(test)]
#[test]
fn downloads_primary_click_dispatches_stack_and_second_click_dismisses() {
    let path = r"C:\Example\Downloads";
    for role in [Role::Folder, Role::PinnedFolder] {
        for (before, expect) in [
            (None, Some(path)),
            (Some(path), None),
            (Some("other"), Some(path)),
        ] {
            let mut called = false;
            let action = folder_click(role, path.into(), before, |received| {
                called = true;
                assert_eq!(received, expect);
                Ok(None)
            })
            .unwrap();
            assert!(called && action.is_none());
        }
    }
    assert!(
        matches!(folder_click(Role::Trash,"bin".into(),None,|_| panic!()).unwrap(),Some(Outside::Open(s)) if s=="bin")
    );
}

pub(super) fn normalize_folder_path(path: &str) -> Option<String> {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    let normalized = if trimmed.len() == 2 && trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_owned()
    };
    if normalized.is_empty() || normalized.chars().any(char::is_control) {
        None
    } else {
        Some(normalized)
    }
}

impl App {
    pub(super) fn pinned_folder(&self, path: &str) -> Option<&PinnedFolder> {
        self.config
            .pinned_folders
            .iter()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
    }

    pub(super) fn open_stack_on(
        &mut self,
        hwnd: windows::Win32::Foundation::HWND,
        role: Role,
        path: &str,
    ) -> Result<Option<Outside>> {
        use crate::folder_stack_view::sources::Kind;
        if !matches!(role, Role::Folder | Role::PinnedFolder) {
            return Ok(None);
        }
        if self
            .folder_stack
            .as_ref()
            .is_some_and(|view| view.dock == hwnd && view.root_folder == path)
        {
            self.dismiss_stack()?;
            return Ok(None);
        }
        let pin = if role == Role::PinnedFolder {
            let Some(folder) = self.pinned_folder(path).cloned() else {
                return Ok(None);
            };
            Some(folder)
        } else {
            None
        };
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        let (stage, cursor, amount) = if hwnd == self.input {
            (&self.stage, self.cursor, self.amount.value)
        } else {
            let Some(mirror) = self.dock_mirrors.iter().find(|m| m.input == hwnd) else {
                return Ok(None);
            };
            (&mirror.stage, mirror.cursor, mirror.amount.value)
        };
        let Some(stage) = stage else { return Ok(None) };
        let Some(index) = stage
            .key
            .entries
            .iter()
            .position(|e| e.role == role && e.id.as_deref() == Some(path))
        else {
            return Ok(None);
        };
        let state = magnify(&stage.layout, cursor, amount, &stage.magnifier);
        let Some(rect) = state.rects.get(index) else {
            return Ok(None);
        };
        if let Some(folder) = &pin
            && folder.view == FolderView::List
        {
            let (anchor, placement) =
                super::menu_anchor(stage.frame, *rect, (stage.gap / 2.0).round() as i32);
            return self.folder_menu_at(folder.path.clone(), folder.sort, anchor, placement);
        }
        let place = StackPlacement {
            anchor: stage.screen_rect(*rect),
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            icon: stage.icon.round(),
            theme: Theme::new(stage.key.look),
            dock: hwnd,
        };
        let mut view = if let Some(folder) = pin {
            FolderStackView::show(&self.gfx, folder.path, folder.view, folder.sort, &place)?
        } else {
            let snapshot = self.download_shelf.snapshot(self.input);
            FolderStackView::downloads(&self.gfx, path.to_owned(), &place, snapshot)?
        };
        if view.kind == Kind::Downloads {
            view.magnification = Some((cursor, amount));
        }
        view.mark_slot(&self.gfx, stage.scene.slot_visual(index))?;
        let fan = view.kind == Kind::Downloads && view.is_fan();
        self.folder_stack = Some(view);
        self.render()?;
        if fan {
            muelle_shell::log::line("downloads: fan opened");
        }
        Ok(None)
    }

    pub(super) fn downloads_ready(&mut self) -> Result<()> {
        if !self.download_shelf.receive(self.input) {
            return Ok(());
        }
        if let (Some(view), Some(snapshot)) = (&mut self.folder_stack, &self.download_shelf.current)
        {
            view.supply_downloads(&self.gfx, snapshot.clone())?;
        }
        if let Some(id) = &self.downloads {
            self.assets.remove(id);
        }
        self.stage = None;
        for mirror in &mut self.dock_mirrors {
            mirror.stage = None;
        }
        self.refresh_dock()
    }

    pub(super) fn dismiss_stack(&mut self) -> Result<()> {
        if let Some(view) = &mut self.folder_stack
            && view.reverse(&self.gfx)?
        {
            return Ok(());
        }
        self.close_folder_stack();
        Ok(())
    }

    pub(super) fn close_folder_stack(&mut self) {
        drop(self.take_folder_stack());
    }

    fn take_folder_stack(&mut self) -> Option<FolderStackView> {
        let view = self.folder_stack.take()?;
        if view.dock == self.input
            && let Some((_, amount)) = view.magnification
        {
            self.amount.value = amount;
            self.amount.velocity = 0.;
            if !self.hovering {
                self.amount.target = 0.;
            }
            self.last_frame = std::time::Instant::now();
        }
        if self.config.hides_automatically() && !self.hovering && self.drag.is_none() {
            // SAFETY: Timer on our own input window.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
        Some(view)
    }

    pub(super) fn start_stack_drag(&mut self, path: String) -> Option<Outside> {
        self.take_folder_stack()
            .map(|view| Outside::DragFile(Box::new(view), path))
    }

    pub(super) fn folder_stack_moved(
        &mut self,
        primary_down: bool,
        point: POINT,
    ) -> Result<Option<Outside>> {
        let Some(view) = &mut self.folder_stack else {
            return Ok(None);
        };
        if !primary_down && view.has_pressed() {
            view.cancel_press();
        } else if let Some(path) = view.drag_started(primary_down, point) {
            return Ok(self.start_stack_drag(path));
        }
        view.update(&self.gfx)?;
        Ok(None)
    }

    pub(super) fn folder_stack_released(&mut self, point: POINT) -> Result<Option<Outside>> {
        let Some(view) = &mut self.folder_stack else {
            return Ok(None);
        };
        match view.release(&self.gfx, point)? {
            StackAction::Open(path) => {
                self.close_folder_stack();
                Ok(Some(Outside::Open(path)))
            }
            StackAction::Dismiss => {
                if self.folder_stack.as_ref().is_some_and(|v| !v.closing()) {
                    self.dismiss_stack()?;
                }
                Ok(None)
            }
            StackAction::Nothing => Ok(None),
        }
    }

    pub(super) fn folder_stack_menu(&mut self) -> Result<Option<Outside>> {
        let Some(view) = &self.folder_stack else {
            return Ok(None);
        };
        let Some((path, point)) = view.right_click_item()? else {
            return Ok(None);
        };
        self.close_folder_stack();
        let placement = self
            .stage
            .as_ref()
            .map_or(menu::Placement::Above, Stage::menu_placement);
        let t = text();
        let items = vec![
            MenuItem::action(CMD_OPEN, t.open),
            MenuItem::action(CMD_REVEAL, t.show_in_explorer),
        ];
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Entry {
                id: path,
                role: Role::Folder,
                windows: Vec::new(),
                end_task: None,
                jump: Vec::new(),
            },
            items,
            anchor: point,
            placement,
            look: crate::appearance::current(),
        })))
    }

    pub(super) fn folder_stack_scroll(&mut self, delta: i16) -> Result<()> {
        if let Some(view) = &mut self.folder_stack {
            view.scroll(&self.gfx, delta)?;
        }
        Ok(())
    }

    pub(super) fn pin_folder(&mut self, path: String) -> Result<()> {
        let Some(path) = normalize_folder_path(&path) else {
            return Ok(());
        };
        if self.pinned_folder(&path).is_some() {
            return Ok(());
        }
        self.config.pinned_folders.push(PinnedFolder {
            path,
            view: FolderView::Grid,
            sort: FolderSort::Name,
        });
        save_pinned_folders(&self.config);
        self.refresh()
    }

    pub(super) fn unpin_folder(&mut self, path: &str) -> Result<()> {
        if self
            .folder_stack
            .as_ref()
            .is_some_and(|view| view.root_folder.eq_ignore_ascii_case(path))
        {
            self.close_folder_stack();
        }
        let before = self.config.pinned_folders.len();
        self.config
            .pinned_folders
            .retain(|folder| !folder.path.eq_ignore_ascii_case(path));
        if self.config.pinned_folders.len() != before {
            save_pinned_folders(&self.config);
            self.refresh()?;
        }
        Ok(())
    }

    pub(super) fn set_folder_view(&mut self, path: &str, view: FolderView) -> Result<()> {
        if let Some(folder) = self
            .config
            .pinned_folders
            .iter_mut()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
        {
            folder.view = view;
            save_pinned_folders(&self.config);
        }
        Ok(())
    }

    pub(super) fn set_folder_sort(&mut self, path: &str, sort: FolderSort) -> Result<()> {
        if let Some(folder) = self
            .config
            .pinned_folders
            .iter_mut()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
        {
            folder.sort = sort;
            save_pinned_folders(&self.config);
        }
        Ok(())
    }
}
