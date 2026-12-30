//! Small immutable view of the user's choices. Compared as part of Look,
//! so pointer and media updates never parse settings or clone string lists.
use super::{AccessoryKind, Action};
use muelle_config::{CONTROL_MODULES, MenuBarLayout, STATUS_ITEMS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    status: [u8; STATUS_ITEMS.len()],
    hidden: u32,
    shown: u32,
    center: [u8; CONTROL_MODULES.len()],
    pub height: u8,
    pub labels: bool,
    pub percent: bool,
    pub battery_percent: Option<bool>,
    pub combined: bool,
    pub animations: bool,
    pub opacity: Option<u8>,
    pub blur: u8,
    pub lunar: bool,
    pub world: bool,
}
impl Default for Layout {
    fn default() -> Self {
        Self::from(&MenuBarLayout::default())
    }
}
impl From<&MenuBarLayout> for Layout {
    fn from(p: &MenuBarLayout) -> Self {
        let mut p = p.clone();
        p.normalize();
        let order = |name: &str| p.order.iter().position(|s| s == name).unwrap_or(0) as u8;
        let mask = |names: &[String]| {
            STATUS_ITEMS
                .iter()
                .enumerate()
                .filter(|(_, name)| names.iter().any(|s| s == **name))
                .fold(0, |v, (i, _)| v | (1 << i))
        };
        Self {
            status: STATUS_ITEMS.map(order),
            hidden: mask(&p.hidden),
            shown: mask(&p.shown),
            center: std::array::from_fn(|i| {
                let name = &p.center[i];
                if p.center_hidden.contains(name) {
                    u8::MAX
                } else {
                    CONTROL_MODULES
                        .iter()
                        .position(|s| s == name)
                        .map_or(u8::MAX, |v| v as u8)
                }
            }),
            height: p.height,
            labels: p.labels,
            percent: p.percent,
            battery_percent: p.battery_percent,
            combined: p.combined,
            animations: p.animations,
            opacity: p.opacity,
            blur: p.blur,
            lunar: p.lunar,
            world: p.world,
        }
    }
}
impl Layout {
    fn index(action: Action) -> Option<usize> {
        let id = match action {
            Action::SystemMenu | Action::SystemMonitor | Action::Weather => return None,
            Action::Widgets => "widgets",
            Action::TaskView => "taskView",
            Action::HiddenIcons => "overflow",
            Action::TrayIcon(_) => "tray",
            Action::InputLanguage => "input",
            Action::Accessory(None) => "accessories",
            Action::Accessory(Some(AccessoryKind::Mouse)) => "mouse",
            Action::Accessory(Some(AccessoryKind::Headset)) => "headset",
            Action::Accessory(Some(AccessoryKind::Keyboard)) => "keyboard",
            Action::Power => "power",
            Action::Display => "display",
            Action::Sound => "sound",
            Action::Network => "network",
            Action::Bluetooth => "bluetooth",
            Action::Search => "search",
            Action::Camera => "camera",
            Action::Microphone => "microphone",
            Action::QuickSettings => "center",
            Action::Clock => "clock",
            Action::Quote => "quote",
            Action::Notifications => "notifications",
        };
        STATUS_ITEMS.iter().position(|s| *s == id)
    }
    pub(super) fn order(&self, key: Action) -> u8 {
        Self::index(key).map_or(0, |i| self.status[i])
    }
    pub(super) fn visible(&self, key: Action) -> bool {
        Self::index(key).is_none_or(|i| self.hidden & (1 << i) == 0)
    }
    pub(super) fn enabled(&self, key: Action, automatic: bool) -> bool {
        self.visible(key)
            && (automatic || Self::index(key).is_some_and(|i| self.shown & (1 << i) != 0))
    }
    pub(super) fn modules(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.center
            .iter()
            .filter_map(|&i| CONTROL_MODULES.get(i as usize).copied())
    }
    pub(super) fn has_module(&self, id: &str) -> bool {
        self.modules().any(|s| s == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_partial_layout_preserves_missing_items_and_ignores_duplicates() {
        let user = MenuBarLayout {
            order: vec!["clock".into(), "bluetooth".into(), "clock".into()],
            hidden: vec!["network".into()],
            shown: vec!["widgets".into()],
            center: vec!["sound".into(), "display".into()],
            center_hidden: vec!["display".into()],
            ..Default::default()
        };
        let layout = Layout::from(&user);
        assert!(!layout.visible(Action::Network));
        assert!(layout.enabled(Action::Widgets, false));
        assert!(layout.order(Action::Clock) < layout.order(Action::Bluetooth));
        assert_eq!(layout.modules().next(), Some("sound"));
        assert!(!layout.has_module("display"));
        assert_eq!(layout.modules().count(), CONTROL_MODULES.len() - 1);
    }
}
