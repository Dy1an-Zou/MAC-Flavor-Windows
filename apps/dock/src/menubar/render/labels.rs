//! Retain only the two label sprites owned by the current committed root.
//! The full layout remains the sole authority for positioning and hit zones.
use super::{Action, Gfx, LabelBrush, Look, MenuBar, Result, SpriteVisual};
use crate::menubar::wallpaper::Side;
use windows::UI::Composition::Compositor;

#[derive(Default)]
pub(in crate::menubar) struct Labels {
    pub(in crate::menubar) clock: Option<SpriteVisual>,
    pub(in crate::menubar) input: Option<SpriteVisual>,
    device: Option<Compositor>,
    shadow: bool,
    focus: Option<Focus>,
    pub(in crate::menubar) force_full: bool,
}

#[derive(PartialEq)]
struct Focus {
    keyboard: Option<bool>,
    item: Option<usize>,
    pressed: Option<Action>,
    contrast: bool,
}

impl Labels {
    pub(super) fn device_changed(&self, gfx: &Gfx) -> bool {
        self.device
            .as_ref()
            .is_some_and(|previous| previous != &gfx.compositor)
    }

    pub(super) fn clear(&mut self) {
        self.focus = None;
        self.clock = None;
        self.input = None;
    }
}

impl MenuBar {
    fn label_focus(&self) -> Focus {
        Focus {
            keyboard: self.keyboard.as_ref().map(|k| k.owns_focus()),
            item: self.status_focus(),
            pressed: self.status_pressed,
            contrast: self.status_high_contrast(),
        }
    }

    pub(super) fn retain_labels(&mut self, gfx: &Gfx, shadow: bool) {
        if self.labels.device.is_none() {
            self.labels.force_full =
                std::env::var_os("MFW_MENU_FULL_REDRAW").is_some_and(|v| v == "1");
        }
        self.labels.device = Some(gfx.compositor.clone());
        self.labels.shadow = shadow;
        self.labels.focus = Some(self.label_focus());
    }

    pub(in crate::menubar) fn labels_current(&self, gfx: &Gfx) -> bool {
        self.labels.focus.as_ref() == Some(&self.label_focus()) && !self.labels.device_changed(gfx)
    }

    pub(in crate::menubar) fn patch_labels(&mut self, gfx: &Gfx, next: &mut Look) -> bool {
        if self.labels.force_full
            || !self.labels_current(gfx)
            || self.panel_exit.is_some()
            || self.bar_tray_drag.is_some()
            || self.pending_shrink
        {
            return false;
        }
        let Some(old) = self.look.as_ref() else {
            return false;
        };
        let clock = next.clock != old.clock;
        let input = next.input != old.input;
        let visible = next.widgets.layout.visible(Action::InputLanguage);
        if self.status_uses_labels(clock, input)
            || (visible && old.input.is_some() != next.input.is_some())
            || !same_rest(old, next)
        {
            return false;
        }
        let side = self.wallpaper.ends(next).right;
        match self.update_labels(gfx, next, side, clock, input && visible) {
            Ok(Some(true)) => self.metrics.local += 1,
            Ok(Some(false)) => self.metrics.skipped += 1,
            Ok(None) => return false,
            Err(_) => {
                // A failing mask/property change can have partially succeeded.
                // Invalidate both caches and let build() and normal graphics
                // recovery handle this very same request.
                self.metrics.failed += 1;
                self.labels.clear();
                self.status_strip = None;
                return false;
            }
        }
        true
    }

    /// None means relayout. Some(false) means no displayed item changed.
    fn update_labels(
        &mut self,
        gfx: &Gfx,
        next: &Look,
        side: Side,
        clock: bool,
        input: bool,
    ) -> Result<Option<bool>> {
        let Some(strip) = &mut self.status_strip else {
            return Ok(None);
        };
        if strip.key.ink != side.ink() {
            return Ok(None);
        }
        // Missing sprites are valid only for hidden or collapsed items.
        if self.zones.iter().any(|(_, _, action)| match action {
            Action::Clock => self.labels.clock.is_none(),
            Action::InputLanguage => self.labels.input.is_none(),
            _ => false,
        }) {
            return Ok(None);
        }
        let mut edits = Vec::with_capacity(2);
        if clock && let Some(i) = strip.clock_index {
            let item = gfx.text_brush(&next.clock, strip.key.clock_scale, false, strip.key.ink)?;
            edits.push((i, item, self.labels.clock.as_ref()));
        }
        if input && strip.key.layout.labels {
            let Some(label) = next.input.as_deref() else {
                return Ok(None);
            };
            let Some(i) = strip
                .items
                .iter()
                .position(|(_, a)| *a == Action::InputLanguage)
            else {
                return Ok(None);
            };
            edits.push((
                i,
                gfx.input_brush(label, strip.key.size, strip.key.ink)?,
                self.labels.input.as_ref(),
            ));
        }
        // Validate *both* measurements before touching the first visual. A
        // collapsed item's width also affects fit on a constrained display.
        if edits
            .iter()
            .any(|(i, item, _)| !same_box(&strip.items[*i].0, item))
        {
            return Ok(None);
        }
        let mut painted = false;
        if !edits.is_empty() {
            gfx.check_device()?;
        }
        for (i, item, sprite) in edits {
            if let Some(sprite) = sprite {
                sprite.SetBrush(&item.brush)?;
                if self.labels.shadow {
                    side.shadow(&gfx.compositor, sprite, &item, next.scale)?;
                }
                painted = true;
            }
            strip.items[i].0 = item;
        }
        if clock {
            strip.clock.clone_from(&next.clock);
        }
        strip.key.input.clone_from(&next.input);
        Ok(Some(painted))
    }
}

fn same_box(old: &LabelBrush, next: &LabelBrush) -> bool {
    old.width == next.width && old.height == next.height
}

// Use the derived comparison so any newly added field conservatively causes
// relayout. Mask only the two independently painted strings and invisible
// notification metadata. Keep the real values for other consumers/mirrors.
fn same_rest(old: &Look, next: &mut Look) -> bool {
    let clock = std::mem::replace(&mut next.clock, old.clock.clone());
    let input = std::mem::replace(&mut next.input, old.input.clone());
    let unread = next.unread_notifications;
    let silenced = next.notifications_silenced;
    if !next.widgets.notifications || !next.widgets.layout.visible(Action::Notifications) {
        next.unread_notifications = old.unread_notifications;
        next.notifications_silenced = old.notifications_silenced;
    }
    let same = old == &*next;
    next.clock = clock;
    next.input = input;
    next.unread_notifications = unread;
    next.notifications_silenced = silenced;
    same
}
