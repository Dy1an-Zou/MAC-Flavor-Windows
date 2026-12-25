//! OLE drop target for files dragged onto the dock. The decisions live in
//! `app`; this only adapts the COM interface.

use windows::{
    Win32::{
        Foundation::POINTL,
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE,
                DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, ReleaseStgMedium,
            },
            SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::{Ref, Result, implement},
};

use crate::app;

#[implement(IDropTarget)]
pub struct DropTarget;

/// Picks a drop effect allowed by the drag source. Some third-party file
/// managers omit `DROPEFFECT_LINK`, so pin drops fall back to copy or move.
fn resolve_drop_effect(allowed: DROPEFFECT, chosen: DROPEFFECT) -> DROPEFFECT {
    let direct = DROPEFFECT(allowed.0 & chosen.0);
    if direct != DROPEFFECT_NONE || chosen != DROPEFFECT_LINK {
        return direct;
    }
    if allowed.0 & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else if allowed.0 & DROPEFFECT_MOVE.0 != 0 {
        DROPEFFECT_MOVE
    } else {
        DROPEFFECT_NONE
    }
}

/// Keep the source mask and the latest modifiers together all the way to
/// dispatch. A refused action must never be queued, even on a direct Drop.
#[derive(Clone, Copy)]
pub(crate) struct DropIntent {
    pub allowed: DROPEFFECT,
    pub keys: MODIFIERKEYS_FLAGS,
}

impl DropIntent {
    pub fn control(self) -> bool {
        self.keys.contains(MK_CONTROL)
    }

    pub fn shift(self) -> bool {
        self.keys.contains(MK_SHIFT)
    }

    pub fn resolve(self, effect: DROPEFFECT) -> DROPEFFECT {
        let mask = if self.control() {
            DROPEFFECT(self.allowed.0 & !DROPEFFECT_MOVE.0)
        } else {
            self.allowed
        };
        resolve_drop_effect(mask, effect)
    }
}

fn answer(
    effect: *mut DROPEFFECT,
    keys: MODIFIERKEYS_FLAGS,
    dispatch: impl FnOnce(DropIntent) -> DROPEFFECT,
) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes the allowed effects in this in/out parameter.
    let allowed = unsafe { *effect };
    let chosen = dispatch(DropIntent { allowed, keys });
    unsafe { *effect = chosen };
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = data.ok().map(dropped_files).unwrap_or_default();
        answer(effect, keys, |intent| {
            app::drag_enter(files, point.x, point.y, intent)
        });
        Ok(())
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        answer(effect, keys, |intent| {
            app::drag_over(point.x, point.y, intent)
        });
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        app::drag_leave();
        Ok(())
    }

    fn Drop(
        &self,
        _data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        answer(effect, keys, |intent| {
            app::drop_files(point.x, point.y, intent)
        });
        Ok(())
    }
}

pub(crate) fn dropped_files(data: &IDataObject) -> Vec<String> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: The medium is released after reading; each buffer is sized from
    // the length DragQueryFileW reports.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..count)
            .map(|index| {
                let len = DragQueryFileW(drop, index, None) as usize;
                let mut buffer = vec![0u16; len + 1];
                DragQueryFileW(drop, index, Some(&mut buffer));
                String::from_utf16_lossy(&buffer[..len])
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_stack_file_round_trips_as_one_real_file() -> anyhow::Result<()> {
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        let path = std::env::temp_dir().join(format!(
            "MAC-Flavor Windows 拖出 {}.txt",
            std::process::id()
        ));
        std::fs::File::create_new(&path)?;
        // SAFETY: The shell object is released on this test thread before uninitializing OLE.
        unsafe { OleInitialize(None)? };
        let received = muelle_shell::folder::file_drag_data(&path.to_string_lossy())
            .map(|data| dropped_files(&data));
        unsafe { OleUninitialize() };
        std::fs::remove_file(&path)?;
        assert_eq!(received?, vec![path.to_string_lossy().into_owned()]);
        Ok(())
    }

    #[test]
    fn pin_drop_prefers_link_and_falls_back_when_source_omits_it() {
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(resolve_drop_effect(all, DROPEFFECT_LINK), DROPEFFECT_LINK);

        let copy_move = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0);
        assert_eq!(
            resolve_drop_effect(copy_move, DROPEFFECT_LINK),
            DROPEFFECT_COPY
        );
        assert_eq!(
            resolve_drop_effect(DROPEFFECT_MOVE, DROPEFFECT_LINK),
            DROPEFFECT_MOVE
        );
        assert_eq!(
            resolve_drop_effect(DROPEFFECT_NONE, DROPEFFECT_LINK),
            DROPEFFECT_NONE
        );
        assert_eq!(
            resolve_drop_effect(DROPEFFECT_MOVE, DROPEFFECT_COPY),
            DROPEFFECT_NONE
        );
    }
}
