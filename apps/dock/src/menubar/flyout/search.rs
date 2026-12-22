//! The small search is an ordinary status page. Only explicit activation
//! lends it keyboard focus. Closing the page drops the application list.
use super::{super::glyph, Command as Cmd, Flyout, Frame, Gfx, MenuBar, Page, Source};
use crate::gfx::menu_canvas::{Font, Rect};
use muelle_search::{
    QuickIndex,
    input::{Edit, Typing, edit_key},
    textfield::TextField,
};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::VIRTUAL_KEY};

#[derive(Default)]
pub(super) struct Query {
    field: TextField,
    typing: Typing,
}
impl Flyout {
    fn edited(&mut self) {
        self.ui.focus = None;
        self.ui.hover = None;
        self.frame.scroll = 0.;
        self.feedback = None;
        if self.query.field.len() > 160 {
            let value: String = self.query.field.text().chars().take(160).collect();
            self.query.field.clear();
            self.query.field.insert(&value);
        }
    }
    pub(super) fn reset_query(&mut self, value: &str) {
        self.query = Query::default();
        self.query.field.insert(value);
        self.edited();
    }
    pub(super) fn search_key(&mut self, hwnd: HWND, key: u16) -> Option<bool> {
        if key == 0x1B && !self.query.field.is_empty() {
            self.reset_query("");
            return Some(true);
        }
        match edit_key(&mut self.query.field, VIRTUAL_KEY(key), hwnd) {
            Edit::Ignored if matches!(key, 0x20 | 0x08 | 0x2e) => Some(false),
            Edit::Ignored => None,
            Edit::Changed => {
                self.edited();
                Some(true)
            }
            Edit::Moved => Some(true),
        }
    }
    pub(super) fn search_page(&self, f: &mut Frame) {
        let p = f.palette;
        let text = self.query.field.text();
        let empty = text.trim().is_empty();
        let r = Rect::new(12., f.y, f.w - 24., 40.);
        f.fill(r, 11., p.tile);
        f.rim(r, 11., p.rim);
        f.icon(Rect::new(17., r.y, 32., 40.), glyph::SEARCH, 18, p.sub);
        if text.is_empty() {
            f.label(
                Rect::new(56., r.y, r.w - 53., 40.),
                f.t(
                    "搜索应用和设置，或输入算式",
                    "Apps, settings or a calculation",
                ),
                Font::regular(15),
                p.sub,
            );
        }
        f.edit(
            Rect::new(53., r.y, (f.w - 104.).max(1.), 40.),
            &self.query.field,
        );
        f.y += 45.;
        if !empty {
            let result = QuickIndex::calculate(&text);
            if let Some(value) = &result {
                f.row(
                    '\u{e8ef}',
                    &format!("=  {value}"),
                    f.t("用结果继续计算", "Use result"),
                    Some(Cmd::Calculate(value.clone())),
                    false,
                );
            }
            if let Some(index) = &self.bus.data.search {
                let matches = index.matches(&text);
                if index.apps_unavailable {
                    f.hint(f.t("暂时无法读取应用列表", "Application list unavailable"));
                }
                if matches.is_empty() && result.is_none() {
                    f.hint(f.t("没有匹配的应用或设置", "No matching apps or settings"));
                }
                for item in matches {
                    let (icon, kind) = if item.is_app {
                        ('\u{e71d}', f.t("应用", "Application"))
                    } else {
                        ('\u{e713}', f.t("设置", "Settings"))
                    };
                    let row = Rect::new(8., f.y, f.w - 16., 34.);
                    let name = item.name.clone();
                    f.hit(row, Cmd::Launch(item), 7.);
                    f.icon(Rect::new(14., row.y, 30., 34.), icon, 15, p.sub);
                    let w = if f.zh { 43. } else { 85. };
                    f.label(
                        Rect::new(48., row.y, (f.w - 72. - w).max(1.), 34.),
                        name,
                        Font::regular(14),
                        p.fg,
                    );
                    f.label(
                        Rect::new(f.w - w - 20., row.y, w, 34.),
                        kind,
                        Font::regular(12).end(),
                        p.sub,
                    );
                    f.y += 34.;
                }
            } else if result.is_none() {
                self.placeholder(f, Source::Search);
            }
        }
        if crate::search_worker::enabled() {
            f.divider();
            f.more(
                glyph::SEARCH,
                f.t("打开完整搜索", "Open full search"),
                Cmd::MoreSearch,
            );
        }
        if !text.is_empty() {
            f.button(
                Rect::new(f.w - 45., r.y + 6., 28., 28.),
                '\u{e711}',
                Cmd::ClearSearch,
                12,
            );
        }
    }
}
impl MenuBar {
    pub(super) fn status_char(&mut self, gfx: &Gfx, unit: u16) -> anyhow::Result<()> {
        let Some(f) = &mut self.flyout else {
            return Ok(());
        };
        if f.page == Page::Search
            && self.keyboard.as_ref().is_some_and(|k| k.owns_focus())
            && let Some(text) = f.query.typing.unit(unit)
        {
            f.query.field.insert(&text);
            f.edited();
            self.status_repaint(gfx, true)?;
        }
        Ok(())
    }
}
