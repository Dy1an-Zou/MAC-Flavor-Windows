//! Snapshot exactly the on-screen, simple banner. Inputs, custom actions,
//! mixed media, groups, uncertain geometry and unreadable trees stay native.
use super::{HWND, RECT, visible_rect};
use std::{sync::mpsc, time::Duration};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Accessibility::*,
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

/// Read names only on explicitly recognized text labels. Never read the
/// accessible name of a reply editor, conversation list or unrelated view.
fn snapshot(client: &IUIAutomation2, hwnd: HWND, pid: u32) -> Result<Option<Card>> {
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
        let mut labels = Vec::new();
        for i in 0..count {
            let el = elements.GetElement(i)?;
            let id = el.CachedAutomationId()?.to_string();
            match id.as_str() {
                "NormalToastView"
                    if view.is_none() && el.CachedClassName()? == "FlexibleToastView" =>
                {
                    view = Some(el.CachedBoundingRectangle()?)
                }
                "ToastCenterScrollViewer" | "SettingsButton" | "DismissButton" => (),
                "Title" | "SenderName" | "MessageText" if el.CachedClassName()? == "TextBlock" => {
                    labels.push((id, el))
                }
                _ => return Ok(None),
            }
        }
        let Some(rect) = view else { return Ok(None) };
        let mut card = Card {
            rect,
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
        Ok(Some(card))
    }
}
pub(super) type Reader = (mpsc::Sender<()>, mpsc::Receiver<Option<Card>>);
pub(super) fn reader(hwnd: HWND, pid: u32) -> Option<Reader> {
    let (stop, rx) = mpsc::channel();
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
                    for n in 0.. {
                        if visible_rect(hwnd, pid).is_none() {
                            break;
                        }
                        let item = snapshot(&client, hwnd, pid).ok().flatten();
                        if matches!(tx.try_send(item), Err(mpsc::TrySendError::Disconnected(_))) {
                            break;
                        }
                        if !matches!(
                            rx.recv_timeout(Duration::from_millis(match n {
                                0 | 1 => 65,
                                2 => 110,
                                _ => 320,
                            })),
                            Err(mpsc::RecvTimeoutError::Timeout)
                        ) {
                            break;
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
