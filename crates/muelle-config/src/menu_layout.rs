//! The persisted order is always visual, left to right. Missing items are
//! appended once when an older partial layout is loaded. Pinning or moving
//! an item never changes its visibility.
use serde::{Deserialize, Serialize};

pub const STATUS_ITEMS: [&str; 20] = [
    "widgets",
    "taskView",
    "overflow",
    "tray",
    "input",
    "accessories",
    "mouse",
    "headset",
    "keyboard",
    "power",
    "display",
    "sound",
    "network",
    "bluetooth",
    "search",
    "camera",
    "microphone",
    "center",
    "clock",
    "notifications",
];
pub const CONTROL_MODULES: [&str; 18] = [
    "wifi",
    "media",
    "bluetooth",
    "nearby",
    "airplane",
    "projection",
    "display",
    "sound",
    "focus",
    "audio",
    "power",
    "accessories",
    "accessibility",
    "privacy",
    "capture",
    "record",
    "calendar",
    "input",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MenuBarLayout {
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    /// Optional Windows taskbar items can be enabled independently.
    pub shown: Vec<String>,
    pub center: Vec<String>,
    pub center_hidden: Vec<String>,
    pub height: u8,
    pub labels: bool,
    pub percent: bool,
    pub battery_percent: Option<bool>,
    pub combined: bool,
    pub animations: bool,
    /// None preserves the user's existing material and tint.
    pub opacity: Option<u8>,
    pub blur: u8,
    pub lunar: bool,
    pub world: bool,
}

impl Default for MenuBarLayout {
    fn default() -> Self {
        Self {
            order: STATUS_ITEMS.iter().map(|s| s.to_string()).collect(),
            hidden: Vec::new(),
            shown: Vec::new(),
            center: CONTROL_MODULES.iter().map(|s| s.to_string()).collect(),
            center_hidden: Vec::new(),
            height: 28,
            labels: true,
            percent: true,
            battery_percent: None,
            combined: false,
            animations: true,
            opacity: None,
            blur: 100,
            lunar: false,
            world: false,
        }
    }
}
impl MenuBarLayout {
    pub fn normalize(&mut self) {
        fn ordered(keys: &mut Vec<String>, all: &[&str], fill: bool) {
            let mut seen = std::collections::HashSet::new();
            keys.retain(|s| all.contains(&s.as_str()) && seen.insert(s.clone()));
            if fill {
                keys.extend(
                    all.iter()
                        .filter(|s| !seen.contains(**s))
                        .map(|s| s.to_string()),
                );
            }
        }
        ordered(&mut self.order, &STATUS_ITEMS, true);
        ordered(&mut self.hidden, &STATUS_ITEMS, false);
        ordered(&mut self.shown, &STATUS_ITEMS, false);
        self.shown.retain(|id| !self.hidden.contains(id));
        ordered(&mut self.center, &CONTROL_MODULES, true);
        ordered(&mut self.center_hidden, &CONTROL_MODULES, false);
        self.height = self.height.clamp(24, 40);
        self.opacity = self.opacity.map(|v| v.clamp(20, 100));
        self.blur = self.blur.min(100);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_preserve_the_current_material_and_visible_modules() -> serde_json::Result<()> {
        let cfg: crate::Config = serde_json::from_str(
            r#"{"menuBarIconSize":17,"menuBarNotifications":true,"menuBarClockTarget":"clock.exe"}"#,
        )?;
        assert_eq!(cfg.menu_bar_layout, MenuBarLayout::default());
        assert_eq!(cfg.menu_bar_icon_size, 17);
        assert!(cfg.menu_bar_notifications);
        assert_eq!(cfg.menu_bar_clock_target.as_deref(), Some("clock.exe"));
        let mut layout: MenuBarLayout = serde_json::from_str(
            r#"{"order":["center","center","noSuchItem","sound"],"hidden":["clock","clock"],"shown":["clock"],"height":90,"blur":120,"center":["input"]}"#,
        )?;
        layout.normalize();
        assert_eq!(&layout.order[..2], ["center", "sound"]);
        assert_eq!(layout.order.len(), STATUS_ITEMS.len());
        assert_eq!(layout.center.len(), CONTROL_MODULES.len());
        assert_eq!(layout.center[0], "input");
        assert_eq!(layout.hidden, ["clock"]);
        assert!(layout.shown.is_empty());
        assert_eq!((layout.height, layout.blur), (40, 100));
        let stable = layout.clone();
        layout.normalize();
        assert_eq!(layout, stable);
        Ok(())
    }
}
