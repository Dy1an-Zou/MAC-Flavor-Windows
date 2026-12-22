//! Text stays in the open panel. Only the Windows listener with current
//! consent may return it. The existing badge summary is count-only.
use super::super::glyph;
use super::{Change, Command as Cmd, Fault, Flyout, Frame, Page, Source, native::wait};
use crate::gfx::menu_canvas::{Font, Rect};
use std::sync::atomic::AtomicBool;
use windows::{
    UI::{
        Notifications::{
            KnownNotificationBindings,
            Management::{
                UserNotificationListener as Listener,
                UserNotificationListenerAccessStatus as Permission,
            },
            NotificationKinds, UserNotification,
        },
        Shell::FocusSessionManager,
    },
    Win32::{
        Foundation::APPMODEL_ERROR_NO_PACKAGE, Storage::Packaging::Appx::GetCurrentPackageFullName,
    },
};

pub(super) type Request = windows::core::Result<windows_future::IAsyncOperation<Permission>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Key {
    pub id: u32,
    pub app: String,
    pub time: i64,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Toast {
    pub key: Key,
    pub title: String,
    pub body: String,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub name: String,
    pub id: String,
    pub items: Vec<Toast>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Inbox {
    Unsupported,
    Ask,
    Denied,
    Allowed(Vec<Group>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Authorize,
    Remove(Key),
}

fn identity(toast: &UserNotification) -> windows::core::Result<Key> {
    Ok(Key {
        id: toast.Id()?,
        app: toast.AppInfo()?.AppUserModelId()?.to_string(),
        time: toast.CreationTime()?.UniversalTime,
    })
}
fn clean(text: String) -> String {
    text.chars()
        .map(|v| if v.is_control() { ' ' } else { v })
        .take(350)
        .collect::<String>()
        .trim()
        .to_owned()
}
fn content(toast: UserNotification) -> Option<(String, Toast)> {
    let key = identity(&toast).ok()?;
    let name = clean(
        toast
            .AppInfo()
            .ok()?
            .DisplayInfo()
            .ok()?
            .DisplayName()
            .ok()?
            .to_string(),
    );
    let text = toast
        .Notification()
        .ok()?
        .Visual()
        .ok()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
        .ok()?
        .GetTextElements()
        .ok()?;
    let mut lines = text
        .into_iter()
        .filter_map(|line| line.Text().ok().map(|s| clean(s.to_string())))
        .filter(|s| !s.is_empty());
    let title = lines.next()?;
    let body = lines.take(3).collect::<Vec<_>>().join(" · ");
    Some((name, Toast { key, title, body }))
}

pub(super) fn focus() -> Option<bool> {
    if !FocusSessionManager::IsSupported().ok()? {
        return None;
    }
    FocusSessionManager::GetDefault().ok()?.IsFocusActive().ok()
}

pub(super) fn read(alive: &AtomicBool) -> Result<Inbox, Fault> {
    let mut len = 0;
    // SAFETY: size-only package identity query. An unpackaged application
    // cannot request a manifest capability by showing a consent dialog.
    let unpackaged =
        unsafe { GetCurrentPackageFullName(&mut len, None) } == APPMODEL_ERROR_NO_PACKAGE;
    let Ok(listener) = Listener::Current() else {
        return Ok(Inbox::Unsupported);
    };
    match listener.GetAccessStatus() {
        Ok(Permission::Allowed) => {}
        _ if unpackaged => return Ok(Inbox::Unsupported),
        Ok(Permission::Unspecified) => return Ok(Inbox::Ask),
        _ => return Ok(Inbox::Denied),
    }
    let toasts = wait(
        listener.GetNotificationsAsync(NotificationKinds::Toast),
        alive,
        6,
    )?;
    let mut all: Vec<_> = toasts.into_iter().filter_map(content).collect();
    all.sort_by_key(|(_, t)| std::cmp::Reverse(t.key.time));
    let mut grouped = Vec::<Group>::new();
    for (name, t) in all {
        if let Some(g) = grouped.iter_mut().find(|g| g.id == t.key.app) {
            g.items.push(t);
        } else {
            grouped.push(Group {
                name,
                id: t.key.app.clone(),
                items: vec![t],
            });
        }
    }
    if listener.GetAccessStatus()? != Permission::Allowed {
        return Ok(Inbox::Denied);
    }
    Ok(Inbox::Allowed(grouped))
}
pub(super) fn request() -> Request {
    Listener::Current()?.RequestAccessAsync()
}
pub(super) fn apply(
    action: &Action,
    request: Option<Request>,
    alive: &AtomicBool,
) -> Result<(), Fault> {
    match action {
        Action::Authorize => {
            let allowed = wait(request.ok_or(Fault::Permission)?, alive, 45)?;
            (allowed == Permission::Allowed)
                .then_some(())
                .ok_or(Fault::Permission)
        }
        Action::Remove(key) => {
            let listener = Listener::Current()?;
            if listener.GetAccessStatus()? != Permission::Allowed {
                return Err(Fault::Permission);
            }
            let current = listener
                .GetNotification(key.id)
                .map_err(|_| Fault::Changed)?;
            if identity(&current)? != *key {
                return Err(Fault::Changed);
            }
            listener.RemoveNotification(key.id)?;
            Ok(())
        }
    }
}
fn app_target(id: &str) -> Option<String> {
    // Only target an installed AppUserModelId. Notification text never
    // supplies a URI, argument, working directory, or executable.
    (!id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-!".contains(c)))
    .then(|| format!("shell:AppsFolder\\{id}"))
}
impl Flyout {
    pub(super) fn notice_app(&self, id: &str) -> Option<String> {
        if let Some(Inbox::Allowed(groups)) = &self.bus.data.inbox
            && groups.iter().any(|g| g.id == id)
        {
            return app_target(id);
        }
        None
    }
    pub(super) fn notification_section(&self, f: &mut Frame, full: bool) {
        if !full {
            let text = if self.count > 0 {
                format!("{}  ·  {}", f.t("通知", "Notifications"), self.count)
            } else {
                f.t("通知", "Notifications").to_owned()
            };
            f.more(glyph::NOTIFICATIONS, &text, Cmd::Push(Page::Notifications));
            return;
        }
        let p = f.palette;
        match &self.bus.data.inbox {
            None => self.placeholder(f, Source::Inbox),
            Some(Inbox::Unsupported) => {
                if self.count > 0 {
                    f.hint(&format!(
                        "{}  ·  {}",
                        f.t("通知中心", "Notification Center"),
                        self.count
                    ));
                }
                f.hint(f.t(
                    "此安装版本无法读取或清除通知正文",
                    "Notification access requires a packaged app.",
                ));
            }
            Some(Inbox::Ask) => f.row(
                glyph::NOTIFICATIONS,
                f.t("允许读取 Windows 通知…", "Allow access to notifications…"),
                "",
                Some(Cmd::Change(Change::Inbox(Action::Authorize))),
                false,
            ),
            Some(Inbox::Denied) => {
                f.hint(f.t("系统未授予通知权限", "Notification access denied"));
                f.row(
                    '\u{e72e}',
                    f.t("通知访问权限…", "Notification access…"),
                    "",
                    Some(Cmd::Open("ms-settings:privacy-notifications")),
                    false,
                );
            }
            Some(Inbox::Allowed(groups)) => {
                if groups.is_empty() {
                    f.hint(f.t("暂无可显示的通知", "No notifications to display"));
                }
                for g in groups {
                    let expanded = self.open_group.as_ref() == Some(&g.id);
                    let icon = if expanded { '\u{e70d}' } else { '\u{e76c}' };
                    f.row(
                        icon,
                        &g.name,
                        &g.items.len().to_string(),
                        Some(Cmd::Group(g.id.clone())),
                        false,
                    );
                    for t in g
                        .items
                        .iter()
                        .take(if expanded { g.items.len() } else { 1 })
                    {
                        let area = Rect::new(
                            12.,
                            f.y,
                            f.w - 54.,
                            if t.body.is_empty() { 29. } else { 49. },
                        );
                        if app_target(&g.id).is_some() {
                            f.hit(area, Cmd::NoticeApp(g.id.clone()), 7.);
                        }
                        f.label(
                            Rect::new(20., f.y, area.w - 14., 26.),
                            &t.title,
                            Font::strong(13),
                            p.fg,
                        );
                        if !t.body.is_empty() {
                            f.label(
                                Rect::new(20., f.y + 22., area.w - 14., 23.),
                                &t.body,
                                Font::regular(12),
                                p.sub,
                            );
                        }
                        if !self.bus.busy(Source::Inbox) {
                            let close = Rect::new(f.w - 40., f.y, 29., 29.);
                            f.button(
                                close,
                                '\u{e711}',
                                Cmd::Change(Change::Inbox(Action::Remove(t.key.clone()))),
                                12,
                            );
                        }
                        f.y += area.h;
                    }
                    f.divider();
                }
            }
        }
        self.focus_link(f);
        f.settings(
            f.t("通知与勿扰模式…", "Notifications and Do not disturb…"),
            "ms-settings:notifications",
        );
    }
    pub(super) fn focus_link(&self, f: &mut Frame) {
        let state = match self.bus.data.focus.flatten() {
            Some(true) => f.t("进行中", "Active"),
            Some(false) => f.t("未开启", "Inactive"),
            None => f.t("设置…", "Settings…"),
        };
        f.row(
            '\u{e708}',
            f.t("专注会话", "Focus session"),
            state,
            Some(Cmd::Open("ms-settings:quiethours")),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_shortcuts_accept_only_a_single_app_id() {
        assert!(app_target("Vendor.App_123!Main").is_some());
        for malformed in [
            "",
            "file:C:/test",
            "..\\test",
            "app\nname",
            "https://example.org",
        ] {
            assert!(app_target(malformed).is_none());
        }
    }
}
