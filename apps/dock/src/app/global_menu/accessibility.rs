//! Optional accessibility bridge. Only a foreground menu bar and its menu
//! items are queried. No text fields, screenshots, DLL injection or hooks.
use super::{Target, caption};
use std::sync::mpsc;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{PostMessageW, WM_APP},
        },
    },
    core::Result,
};

pub(in crate::app) const READY: u32 = WM_APP + 0x432;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Heading {
    pub(super) name: String,
    index: i32,
    id: String,
}

fn client<T>(action: impl FnOnce(&IUIAutomation2) -> Result<T>) -> Result<T> {
    // SAFETY: Only used on a private worker. All wrappers stay in this MTA.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = (|| {
            let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            ui.SetAutoSetFocus(false)?;
            ui.SetConnectionTimeout(400)?;
            ui.SetTransactionTimeout(500)?;
            action(&ui)
        })();
        CoUninitialize();
        result
    }
}

fn headings(ui: &IUIAutomation2, t: Target) -> Result<Vec<(Heading, IUIAutomationElement)>> {
    if !t.current() {
        return Ok(Vec::new());
    }
    // SAFETY: The chosen host belongs to this same foreground process.
    // Search only for a MenuBar control. Never expand it during discovery.
    unsafe {
        let root = ui.ElementFromHandle(t.hwnd())?;
        let bars = ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &UIA_MenuBarControlTypeId.0.into(),
        )?;
        let bar = root.FindFirst(TreeScope_Descendants, &bars)?;
        if bar.CurrentIsOffscreen()?.as_bool()
            || bar.CurrentProcessId()? as u32 != t.pid
            || bar.CurrentAutomationId()? == "SystemMenuBar"
        {
            return Ok(Vec::new());
        }
        let items = ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &UIA_MenuItemControlTypeId.0.into(),
        )?;
        let cache = ui.CreateCacheRequest()?;
        for prop in [
            UIA_NamePropertyId,
            UIA_AutomationIdPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId,
        ] {
            cache.AddProperty(prop)?;
        }
        let nodes = bar.FindAllBuildCache(TreeScope_Children, &items, &cache)?;
        let mut result = Vec::new();
        for index in 0..nodes.Length()?.min(24) {
            let el = nodes.GetElement(index)?;
            if !el.CachedIsEnabled()?.as_bool() || el.CachedIsOffscreen()?.as_bool() {
                continue;
            }
            let name = caption(&el.CachedName()?.to_string());
            if name.is_empty() || name.chars().count() > 40 {
                continue;
            }
            result.push((
                Heading {
                    name,
                    index,
                    id: el.CachedAutomationId()?.to_string(),
                },
                el,
            ));
        }
        Ok(result)
    }
}

/// One pending read at most. Fast application switching never queues a tour
/// of stale accessibility trees. A steady target is checked again on return.
pub(in crate::app) struct Probe {
    target: Target,
    receiver: mpsc::Receiver<Vec<Heading>>,
}
impl Probe {
    pub(super) fn target(&self) -> Target {
        self.target
    }
    pub(super) fn poll(&self) -> Option<Vec<Heading>> {
        match self.receiver.try_recv() {
            Ok(items) => Some(items),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Vec::new()),
        }
    }
    pub(super) fn start(target: Target, input: HWND) -> Option<Self> {
        let window = input.0 as isize;
        let (tx, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("app-menu".into())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(180));
                let names = if target.current() {
                    client(|ui| Ok(headings(ui, target)?.into_iter().map(|(h, _)| h).collect()))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if tx.send(names).is_ok() {
                    // SAFETY: Wake only the dock's own window. No borrowed pointer crosses.
                    unsafe {
                        let _ = PostMessageW(Some(HWND(window as _)), READY, WPARAM(0), LPARAM(0));
                    }
                }
            })
            .ok()?;
        Some(Self { target, receiver })
    }
}

/// An accessibility-only menu may materialize its children only when
/// expanded. Leave keyboard navigation and placement to its own provider.
pub(super) fn open(t: Target, expected: Heading) {
    let _ = std::thread::Builder::new()
        .name("open-app-menu".into())
        .spawn(move || {
            let _ = client(|ui| {
                let Some((_, el)) = headings(ui, t)?.into_iter().find(|(h, _)| *h == expected)
                else {
                    return Ok(());
                };
                // SAFETY: Only a deliberate click on a verified, enabled heading.
                unsafe {
                    if !el.CurrentIsEnabled()?.as_bool() || el.CurrentProcessId()? as u32 != t.pid {
                        return Ok(());
                    }
                    if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                        UIA_ExpandCollapsePatternId,
                    ) {
                        if t.current() {
                            p.Expand()?;
                        }
                    } else if let Ok(p) =
                        el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        && t.current()
                    {
                        p.Invoke()?;
                    }
                }
                Ok(())
            });
        });
}
