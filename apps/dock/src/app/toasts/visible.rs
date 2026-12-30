//! Snapshot exactly the on-screen, simple banner. Inputs, custom actions,
//! mixed media, groups, uncertain geometry and unreadable trees stay native.
use super::{Action, HWND, POINT, RECT, handoff, known_banner, shell_identity, visible_rect};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::{Accessibility::*, WindowsAndMessaging::WindowFromPoint},
    },
    core::Result,
};

#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Card {
    pub(super) rect: RECT,
    pub(super) sender: String,
    pub(super) title: String,
    pub(super) message: String,
}
impl Card {
    pub(super) fn fits(&self, host: RECT, s: f32) -> bool {
        let r = self.rect;
        let px = |dip: f32| (dip * s).round() as i32;
        (px(240.)..=px(520.)).contains(&(r.right - r.left))
            && (px(84.)..=px(150.)).contains(&(r.bottom - r.top))
            && (r.left - host.left - px(16.)).abs() <= px(3.)
            && (host.right - r.right - px(16.)).abs() <= px(3.)
            && r.top >= host.top
            && r.bottom <= host.bottom
            && !self.sender.is_empty()
            && !self.title.is_empty()
    }
}

fn line(s: String) -> String {
    s.chars()
        .take(512)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

// COM elements never leave this notification's MTA. Only plain card data
// is sent to the UI thread.
struct Snapshot {
    card: Card,
    view: IUIAutomationElement,
    options: Option<IUIAutomationElement>,
    dismiss: Option<IUIAutomationElement>,
}

impl Snapshot {
    fn target(&self, action: Action) -> Option<&IUIAutomationElement> {
        match action {
            Action::Open => Some(&self.view),
            Action::Options => self.options.as_ref(),
            Action::Dismiss => self.dismiss.as_ref(),
            Action::Native => None,
        }
    }
}

/// Read names only on explicitly recognized text labels. Never read the
/// accessible name of a reply editor, conversation list or unrelated view.
fn snapshot(client: &IUIAutomation2, hwnd: HWND, pid: u32) -> Result<Option<Snapshot>> {
    if visible_rect(hwnd, pid).is_none() {
        return Ok(None);
    }
    // SAFETY: This MTA owns all of the UIA objects. A single bounded,
    // read-only cache operation gets the layout, not any editable values.
    unsafe {
        let root = client.ElementFromHandle(hwnd)?;
        if root.CurrentProcessId()? as u32 != pid {
            return Ok(None);
        }
        let cache = client.CreateCacheRequest()?;
        cache.AddProperty(UIA_AutomationIdPropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.AddProperty(UIA_ClassNamePropertyId)?;
        let elements = root.FindAllBuildCache(
            TreeScope_Descendants,
            &client.CreateTrueCondition()?,
            &cache,
        )?;
        let count = elements.Length()?;
        if !(4..=14).contains(&count) {
            return Ok(None);
        }
        let mut view = None;
        let mut options = None;
        let mut dismiss = None;
        let mut labels = Vec::new();
        for i in 0..count {
            let el = elements.GetElement(i)?;
            let id = el.CachedAutomationId()?.to_string();
            match id.as_str() {
                "NormalToastView"
                    if view.is_none() && el.CachedClassName()? == "FlexibleToastView" =>
                {
                    view = Some(el)
                }
                "ToastCenterScrollViewer" => (),
                "SettingsButton" if options.is_none() => options = Some(el),
                "DismissButton" if dismiss.is_none() => dismiss = Some(el),
                "Title" | "SenderName" | "MessageText" if el.CachedClassName()? == "TextBlock" => {
                    labels.push((id, el))
                }
                _ => return Ok(None),
            }
        }
        let Some(view) = view else { return Ok(None) };
        let mut card = Card {
            rect: view.CachedBoundingRectangle()?,
            ..Default::default()
        };
        for (id, el) in labels {
            let value = line(el.CurrentName()?.to_string());
            let field = match id.as_str() {
                "Title" => &mut card.title,
                "SenderName" => &mut card.sender,
                _ => &mut card.message,
            };
            if !field.is_empty() {
                return Ok(None);
            }
            *field = value;
        }
        Ok(Some(Snapshot {
            card,
            view,
            options,
            dismiss,
        }))
    }
}

pub(super) struct Click {
    action: Action,
    card: Card,
    home: RECT,
    started: Instant,
}

impl Click {
    const TTL: Duration = Duration::from_millis(650);

    pub(super) fn new(action: Action, card: Card, home: RECT) -> Self {
        Self {
            action,
            card,
            home,
            started: Instant::now(),
        }
    }

    fn matches(
        &self,
        current: &Card,
        same_view: bool,
        same_target: bool,
        elapsed: Duration,
    ) -> bool {
        self.action != Action::Native
            && same_view
            && same_target
            && &self.card == current
            && elapsed <= Self::TTL
    }

    // The shell is topmost, so the preview had to move it aside. Never send
    // coordinates or replay a mouse event. Act once on the original element
    // only after Windows has actually brought the same banner back on screen.
    fn apply(
        &self,
        client: &IUIAutomation2,
        hwnd: HWND,
        pid: u32,
        previous: &Snapshot,
    ) -> Result<()> {
        let Some(old_target) = previous.target(self.action) else {
            return Ok(());
        };
        let center = POINT {
            x: (self.home.left + self.home.right) / 2,
            y: (self.home.top + self.home.bottom) / 2,
        };
        let restored = || {
            visible_rect(hwnd, pid) == Some(self.home)
                // SAFETY: Read-only hit test, no change to cursor or focus.
                && unsafe { WindowFromPoint(center) } == hwnd
        };
        let wait = Instant::now();
        while !restored() {
            if wait.elapsed() >= Duration::from_millis(180) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        if !known_banner(hwnd) || shell_identity(hwnd) != Some(pid) {
            return Ok(());
        }
        let Some(current) = snapshot(client, hwnd, pid)? else {
            return Ok(());
        };
        let Some(target) = current.target(self.action) else {
            return Ok(());
        };
        // SAFETY: Both snapshots and the client belong to this MTA. Compare
        // the actual UIA elements even when a new toast has identical text.
        unsafe {
            if !self.matches(
                &current.card,
                client
                    .CompareElements(&previous.view, &current.view)?
                    .as_bool(),
                client.CompareElements(old_target, target)?.as_bool(),
                self.started.elapsed(),
            ) || target.CurrentProcessId()? as u32 != pid
                || !target.CurrentIsEnabled()?.as_bool()
            {
                return Ok(());
            }
            let ready = || {
                self.started.elapsed() <= Self::TTL
                    && restored()
                    && known_banner(hwnd)
                    && !handoff::requires_native(hwnd)
            };
            if let Ok(pattern) =
                target.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                if ready() {
                    pattern.Invoke()?;
                }
            } else if let Ok(pattern) = target
                .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                    UIA_LegacyIAccessiblePatternId,
                )
                && ready()
            {
                pattern.DoDefaultAction()?;
            }
        }
        Ok(())
    }
}

pub(super) type Reader = (mpsc::Sender<Click>, mpsc::Receiver<Option<Card>>);
pub(super) fn reader(hwnd: HWND, pid: u32) -> Option<Reader> {
    let (stop, rx) = mpsc::channel::<Click>();
    let (tx, items) = mpsc::sync_channel(1);
    let value = hwnd.0 as isize;
    std::thread::Builder::new()
        .name("banner".into())
        .spawn(move || {
            if !matches!(
                rx.recv_timeout(Duration::from_millis(32)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                return;
            }
            // SAFETY: A new worker, released here before COM uninitialization.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                let _ = (|| -> Result<()> {
                    let hwnd = HWND(value as _);
                    let client: IUIAutomation2 =
                        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
                    client.SetAutoSetFocus(false)?;
                    client.SetConnectionTimeout(400)?;
                    client.SetTransactionTimeout(400)?;
                    let mut bound: Option<IUIAutomationElement> = None;
                    for n in 0.. {
                        if visible_rect(hwnd, pid).is_none() {
                            break;
                        }
                        let item = snapshot(&client, hwnd, pid).ok().flatten();
                        if let Some(sample) = &item {
                            if let Some(view) = &bound {
                                if !client.CompareElements(view, &sample.view)?.as_bool() {
                                    break;
                                }
                            } else {
                                bound = Some(sample.view.clone());
                            }
                        }
                        // A final command can already be queued when the UI
                        // drops its card receiver. Always drain that command.
                        let _ = tx.try_send(item.as_ref().map(|s| s.card.clone()));
                        match rx.recv_timeout(Duration::from_millis(match n {
                            0 | 1 => 65,
                            2 => 110,
                            _ => 320,
                        })) {
                            Err(mpsc::RecvTimeoutError::Timeout) => (),
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Ok(click) => {
                                if let Some(sample) = item {
                                    click.apply(&client, hwnd, pid, &sample)?;
                                }
                                break;
                            }
                        }
                    }
                    Ok(())
                })();
                CoUninitialize();
            }
        })
        .ok()?;
    Some((stop, items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_are_bound_to_one_fresh_shell_card_and_control() {
        let card = Card {
            rect: RECT {
                left: 16,
                top: 30,
                right: 380,
                bottom: 138,
            },
            sender: "Calendar".into(),
            title: "Lunch".into(),
            message: "12:30".into(),
        };
        let fresh = Duration::from_millis(40);
        for action in [Action::Open, Action::Dismiss, Action::Options] {
            let click = Click::new(action, card.clone(), RECT::default());
            assert!(click.matches(&card, true, true, fresh));
            assert!(!click.matches(&card, false, true, fresh));
            assert!(!click.matches(&card, true, false, fresh));
            assert!(!click.matches(&card, true, true, Click::TTL + Duration::from_millis(1)));
            for modified in [
                Card {
                    title: "Supper".into(),
                    ..card.clone()
                },
                Card {
                    message: "12:45".into(),
                    ..card.clone()
                },
                Card {
                    sender: "Mail".into(),
                    ..card.clone()
                },
                Card {
                    rect: RECT {
                        top: 31,
                        ..card.rect
                    },
                    ..card.clone()
                },
            ] {
                assert!(!click.matches(&modified, true, true, fresh));
            }
        }
        let native = Click::new(Action::Native, card.clone(), RECT::default());
        assert!(!native.matches(&card, true, true, fresh));
    }
}
