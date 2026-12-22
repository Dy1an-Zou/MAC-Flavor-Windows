//! UI Automation stays on its owning MTA thread, including actions and teardown.
//!
//! Only structure changes are watched. A property change subscription on the
//! taskbar crashed Muelle with heap corruption (issue #114): every crash was
//! UI Automation freeing the event's value right after our handler returned,
//! and the handler frees nothing. The tray needs no property events anyway:
//! icons are added and removed as structure changes. The registry watch refreshes
//! cached images when Explorer replaces them; it is not a live NIM_MODIFY image
//! source (issue #121). More registry/property events cannot supply those pixels.
use super::Signal;
#[cfg(all(test, feature = "tray-lab"))]
#[path = "owned_control.rs"]
mod owned_control;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY},
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, EnumChildWindows, FindWindowW, GetClassNameW,
            },
        },
    },
    core::{BOOL, Interface, Ref, implement, w},
};

#[implement(IUIAutomationStructureChangedEventHandler)]
struct Changed(Signal);
impl IUIAutomationStructureChangedEventHandler_Impl for Changed_Impl {
    fn HandleStructureChangedEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        _: StructureChangeType,
        _: *const SAFEARRAY,
    ) -> windows::core::Result<()> {
        self.0.refresh();
        Ok(())
    }
}

pub(super) struct Client {
    automation: IUIAutomation2,
    root: Option<IUIAutomationElement>,
    event_root: Option<IUIAutomationElement>,
    handler: IUIAutomationStructureChangedEventHandler,
}
#[derive(Clone)]
pub(super) struct Button {
    pub element: IUIAutomationElement,
    pub rect: RECT,
    pub name: String,
    pub overflow: bool,
}

impl Client {
    pub fn new(sender: Signal) -> windows::core::Result<Self> {
        // SAFETY: Caller owns an initialized MTA; all objects remain on it.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(800)?;
            automation.SetTransactionTimeout(800)?;
            automation.SetAutoSetFocus(false)?;
            Ok(Self {
                automation,
                root: None,
                event_root: None,
                handler: Changed(sender).into(),
            })
        }
    }

    /// Both the tray and the overflow can be empty accessibility hosts, with
    /// the actual XAML fragment on either of two child window classes.
    fn bridges(host: HWND) -> Vec<isize> {
        unsafe extern "system" fn child(window: HWND, data: LPARAM) -> BOOL {
            let result = unsafe { &mut *(data.0 as *mut Vec<isize>) };
            let mut class = [0u16; 128];
            // SAFETY: Fixed capacity class-name buffer; EnumChildWindows supplies HWND.
            let len = unsafe { GetClassNameW(window, &mut class) } as usize;
            if matches!(
                String::from_utf16_lossy(&class[..len]).as_str(),
                "Windows.UI.Composition.DesktopWindowContentBridge"
                    | "Windows.UI.Input.InputSite.WindowClass"
            ) {
                result.push(window.0 as isize);
            }
            (result.len() < 8).into()
        }
        let mut bridges = Vec::<isize>::new();
        // SAFETY: The callback borrows our list for this synchronous call only.
        unsafe {
            let _ = EnumChildWindows(Some(host), Some(child), LPARAM((&raw mut bridges) as isize));
        }
        bridges.push(host.0 as isize);
        bridges
    }

    fn connect(&mut self) -> windows::core::Result<IUIAutomationElement> {
        if let Some(root) = &self.root {
            return Ok(root.clone());
        }
        // SAFETY: Read-only traversal on the owning MTA.
        unsafe {
            let taskbar = FindWindowW(w!("Shell_TrayWnd"), None)?;
            let bridges = Self::bridges(taskbar);
            let condition = self.automation.CreateOrCondition(
                &self.automation.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &"SystemTrayIcon".into(),
                )?,
                &self.automation.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &"NotifyItemIcon".into(),
                )?,
            )?;
            // Shell builds can have several XAML bridges. Attach to the tray's
            // actual provider rather than keeping an empty search/task-list root.
            let root = bridges
                .into_iter()
                .find_map(|handle| {
                    let root = self.automation.ElementFromHandle(HWND(handle as _)).ok()?;
                    root.FindFirst(TreeScope_Descendants, &condition).ok()?;
                    Some(root)
                })
                .ok_or_else(|| {
                    windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)
                })?;
            // The XAML bridge is a query fragment, not the event tree's owner.
            // Subscribe through Shell's HWND root so removal events are in scope.
            let event_root = self.automation.ElementFromHandle(taskbar)?;
            self.automation.AddStructureChangedEventHandler(
                &event_root,
                TreeScope_Subtree,
                None,
                &self.handler,
            )?;
            self.event_root = Some(event_root);
            self.root = Some(root.clone());
            Ok(root)
        }
    }

    pub fn buttons(&mut self) -> windows::core::Result<Vec<Button>> {
        let root = self.connect()?;
        let mut buttons = match self.scan(&root, false) {
            Ok(visible) => visible,
            Err(e) => {
                self.disconnect();
                return Err(e);
            }
        };
        // Only inspect an existing provider from Explorer itself. Never
        // open, show, reparent or relocate the Windows overflow.
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
            let mut shell_pid = 0;
            if let Ok(shell) = FindWindowW(w!("Shell_TrayWnd"), None) {
                GetWindowThreadProcessId(shell, Some(&mut shell_pid));
            }
            for class in [
                w!("TopLevelWindowForOverflowXamlIsland"),
                w!("NotifyIconOverflowWindow"),
            ] {
                let Ok(window) = FindWindowW(class, None) else {
                    continue;
                };
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                if pid == 0 || pid != shell_pid {
                    continue;
                }
                // InputSite often mirrors the whole ContentBridge tree. Read
                // just one nonempty fragment, without exposing the flyout.
                for handle in Self::bridges(window) {
                    let child = HWND(handle as _);
                    let mut owner = 0;
                    GetWindowThreadProcessId(child, Some(&mut owner));
                    if owner == shell_pid
                        && let Ok(root) = self.automation.ElementFromHandle(child)
                        && let Ok(hidden) = self.scan(&root, true)
                        && !hidden.is_empty()
                    {
                        buttons.extend(hidden);
                        return Ok(buttons);
                    }
                }
            }
        }
        Ok(buttons)
    }
    fn scan(
        &self,
        root: &IUIAutomationElement,
        overflow: bool,
    ) -> windows::core::Result<Vec<Button>> {
        // SAFETY: Batched property cache avoids one cross-process call per property.
        let result = (|| unsafe {
            let cache = self.automation.CreateCacheRequest()?;
            for property in [
                UIA_AutomationIdPropertyId,
                UIA_NamePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsEnabledPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            cache.AddPattern(UIA_InvokePatternId)?;
            let condition = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"NotifyItemIcon".into())?;
            let nodes = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
            let mut buttons = Vec::new();
            #[cfg(all(test, feature = "tray-interaction-lab"))]
            eprintln!("MUELLE_TREE hidden={overflow} entries={}", nodes.Length()?);
            for index in 0..nodes.Length()?.min(128) {
                let Ok(element) = nodes.GetElement(index) else {
                    continue;
                };
                #[cfg(all(test, feature = "tray-interaction-lab"))]
                if element
                    .CachedName()
                    .is_ok_and(|n| n.to_string().contains("Muelle test"))
                {
                    eprintln!(
                        "MUELLE_PROBE hidden={overflow} index={index} enabled={:?} pattern={}",
                        element.CachedIsEnabled(),
                        element
                            .GetCachedPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                            .is_ok()
                    );
                }
                if !element.CachedIsEnabled().is_ok_and(|b| b.as_bool()) {
                    continue;
                }
                // An image alone is not an actionable notification icon.
                if element
                    .GetCachedPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .is_err()
                {
                    continue;
                }
                let Ok(name) = element.CachedName() else {
                    continue;
                };
                buttons.push(Button {
                    rect: element.CachedBoundingRectangle().unwrap_or_default(),
                    name: super::binding::caption(&name.to_string()),
                    overflow,
                    element,
                });
            }
            Ok(buttons)
        })();
        result
    }

    pub fn connected(&self) -> bool {
        self.root.is_some()
    }

    /// Only an explicit user request may cause Explorer to materialize new
    /// buttons. Normal menu opens and background refreshes are read-only.
    pub fn sync_overflow(&mut self) -> windows::core::Result<()> {
        use std::time::{Duration, Instant};
        use windows::Win32::{
            Foundation::E_FAIL,
            UI::WindowsAndMessaging::{
                GetWindowThreadProcessId, IsWindowVisible, SW_HIDE, ShowWindowAsync,
            },
        };
        let root = self.connect()?;
        let unavailable = || windows::core::Error::from_hresult(E_FAIL);
        // SAFETY: Only the verified taskbar's expansion control can be invoked.
        // No keyboard fallback, synthetic pointer events, or window relocation.
        unsafe {
            let tray = FindWindowW(w!("Shell_TrayWnd"), None)?;
            let mut shell = 0;
            GetWindowThreadProcessId(tray, Some(&mut shell));
            if shell == 0 {
                return Err(unavailable());
            }
            let panel = || {
                let hwnd = FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), None).ok()?;
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                (pid == shell && IsWindowVisible(hwnd).as_bool()).then_some(hwnd)
            };
            let visible = || panel().is_some();
            // Do not close a flyout that the user already has open.
            if visible() {
                return Ok(());
            }
            let condition = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"SystemTrayIcon".into())?;
            let glyph = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"InnerTextBlock".into())?;
            let candidates = root.FindAll(TreeScope_Descendants, &condition)?;
            let mut found = None;
            for i in 0..candidates.Length()?.min(48) {
                let item = candidates.GetElement(i)?;
                if item.CurrentProcessId()? as u32 != shell
                    || !item.CurrentIsEnabled()?.as_bool()
                    || item.CurrentClassName()?.to_string() != "SystemTray.NormalButton"
                {
                    continue;
                }
                let text = item.CurrentName()?.to_string();
                let arrow = item
                    .FindFirst(TreeScope_Children, &glyph)
                    .and_then(|g| g.CurrentName())
                    .is_ok_and(|s| {
                        matches!(
                            s.to_string().trim(),
                            "\u{e971}" | "\u{e972}" | "\u{e70e}" | "\u{e70d}"
                        )
                    });
                if !arrow
                    && !matches!(
                        text.trim(),
                        "显示隐藏的图标" | "显示隐藏图标" | "Show hidden icons"
                    )
                {
                    continue;
                }
                if found.is_some() {
                    return Err(unavailable());
                }
                found = Some(
                    item.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?,
                );
            }
            let toggle = found.ok_or_else(unavailable)?;
            if visible() {
                return Ok(());
            }
            let _ = AllowSetForegroundWindow(shell);
            let open = toggle.Invoke();
            let wait = |shown| {
                let start = Instant::now();
                while visible() != shown && start.elapsed() < Duration::from_millis(1200) {
                    std::thread::sleep(Duration::from_millis(12));
                }
                visible() == shown
            };
            if !wait(true) {
                open?;
                return Err(unavailable());
            }
            // The overflow button is an open command on some builds, *not*
            // a toggle. Do not issue two Invokes. Pair a short exposure with
            // SW_HIDE on this one HWND before doing any other UIA work.
            let host = panel().ok_or_else(unavailable)?;
            std::thread::sleep(Duration::from_millis(160));
            if panel() == Some(host) {
                let _ = ShowWindowAsync(host, SW_HIDE);
                if !wait(false) {
                    if panel() != Some(host) {
                        return Err(unavailable());
                    }
                    let _ = ShowWindowAsync(host, SW_HIDE);
                    if !wait(false) {
                        return Err(unavailable());
                    }
                }
            }
            #[cfg(all(test, feature = "tray-interaction-lab"))]
            eprintln!("MUELLE_OVERFLOW opened=true closed={}", !visible());
            Ok(())
        }
    }

    pub fn invoke(button: &Button, gesture: super::Gesture) -> windows::core::Result<()> {
        // SAFETY: Only the real, currently bound button is invoked. No fabricated
        // callback message, keyboard focus changes or Explorer memory access.
        unsafe {
            // A stale control must never redirect a gesture to an icon that
            // has just replaced it. Do not retry a failed action on a new node.
            if !button.element.CurrentIsEnabled()?.as_bool()
                || super::binding::caption(&button.element.CurrentName()?.to_string())
                    != button.name
            {
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    UIA_E_ELEMENTNOTAVAILABLE as i32,
                )));
            }
            // The click belongs to Muelle, not the tray app. UIA invokes
            // through Explorer, so let Shell hand the user's temporary
            // foreground right to the actual callback owner. Without it, an
            // app that lives in the tray (closed to it) restores its window
            // behind others or not at all (#206), and Electron abandons its
            // menu when SetForegroundWindow is refused (#122).
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if gesture == super::Gesture::DefaultAction
                && let Ok(action) = button
                    .element
                    .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                        UIA_LegacyIAccessiblePatternId,
                    )
            {
                return action.DoDefaultAction();
            }
            if gesture == super::Gesture::Context {
                button
                    .element
                    .cast::<IUIAutomationElement3>()?
                    .ShowContextMenu()
            } else {
                button
                    .element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke()
            }
        }
    }

    fn disconnect(&mut self) {
        // SAFETY: Registrations and COM objects belong to this MTA.
        unsafe {
            if let Some(root) = self.event_root.take() {
                let _ = self
                    .automation
                    .RemoveStructureChangedEventHandler(&root, &self.handler);
            }
        }
        self.root = None;
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.disconnect();
    }
}

/// Native icon bounds must match exactly one current tray button, tolerating
/// small rounding/layout shifts (e.g., Windows 11 26H2 Build 26300 reports
/// `Shell_NotifyIconGetRect` shifted 1 px left of UIA's `NotifyItemIcon`).
pub(super) fn contains(button: RECT, icon: RECT) -> bool {
    const SLOP: i64 = 4;
    if icon.right <= icon.left
        || icon.bottom <= icon.top
        || button.right <= button.left
        || button.bottom <= button.top
    {
        return false;
    }
    let bl = i64::from(button.left);
    let bt = i64::from(button.top);
    let br = i64::from(button.right);
    let bb = i64::from(button.bottom);
    let il = i64::from(icon.left);
    let it = i64::from(icon.top);
    let ir = i64::from(icon.right);
    let ib = i64::from(icon.bottom);
    let cx = il + (ir - il) / 2;
    let cy = it + (ib - it) / 2;
    bl <= cx
        && cx < br
        && bt <= cy
        && cy < bb
        && il >= bl - SLOP
        && it >= bt - SLOP
        && ir <= br + SLOP
        && ib <= bb + SLOP
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_zero_bounds_never_match_a_live_button() {
        let button = RECT {
            left: -40,
            top: -20,
            right: 20,
            bottom: 20,
        };
        assert!(!contains(button, RECT::default()));
    }
    #[test]
    fn nearby_icon_cannot_activate_another_button() {
        let button = RECT {
            left: 100,
            top: 800,
            right: 140,
            bottom: 840,
        };
        let neighbor = RECT {
            left: 140,
            top: 800,
            right: 180,
            bottom: 840,
        };
        assert!(!contains(button, neighbor));
    }
    #[test]
    fn supports_negative_monitor_coordinates_and_scaled_bounds() {
        let button = RECT {
            left: -120,
            top: -60,
            right: -80,
            bottom: 0,
        };
        let icon = RECT {
            left: -110,
            top: -40,
            right: -90,
            bottom: -20,
        };
        assert!(contains(button, icon));
    }
    #[test]
    fn tolerates_one_pixel_offset_without_matching_neighbor() {
        let first_button = RECT {
            left: 2089,
            top: 1598,
            right: 2137,
            bottom: 1670,
        };
        let second_button = RECT {
            left: 2137,
            top: 1598,
            right: 2185,
            bottom: 1670,
        };
        let first_icon = RECT {
            left: 2088,
            top: 1598,
            right: 2136,
            bottom: 1670,
        };
        let second_icon = RECT {
            left: 2136,
            top: 1598,
            right: 2184,
            bottom: 1670,
        };
        let overflow_icon = RECT {
            left: 2040,
            top: 1598,
            right: 2088,
            bottom: 1670,
        };
        let oversized_icon = RECT {
            left: 0,
            top: 1598,
            right: 2560,
            bottom: 1670,
        };
        assert!(contains(first_button, first_icon));
        assert!(!contains(second_button, first_icon));
        assert!(contains(second_button, second_icon));
        assert!(!contains(first_button, second_icon));
        assert!(!contains(first_button, overflow_icon));
        assert!(!contains(first_button, oversized_icon));
    }
}
