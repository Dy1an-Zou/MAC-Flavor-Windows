//! Pinned folder stack popup (issue #176): opens above or beside a pinned
//! dock folder as a translucent glass grid (with scroll, subfolder navigation,
//! and virtualized on-demand icons) or a curved macOS fan.

mod fan;
#[cfg(all(test, feature = "motion-lab"))]
mod lab;
pub(crate) mod sources;
pub(crate) mod transfers;
use sources::{Kind, Snapshot};
use std::{collections::HashMap, path::Path, sync::Arc, time::Instant};

use anyhow::Result;
use muelle_config::{FolderSort, FolderView};
use muelle_core::frame::DockEdge;
use muelle_shell::{
    folder::{self, StackEntry},
    system::animations_enabled,
    tracker,
};
use windows::{
    UI::{
        Color,
        Composition::{
            CompositionBrush, CompositionSurfaceBrush, ContainerVisual,
            Desktop::DesktopWindowTarget, SpriteVisual,
        },
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW, SystemServices::MK_LBUTTON,
            WinRT::Composition::ICompositorDesktopInterop,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_BACK, VK_ESCAPE,
                VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetCursorPos,
                GetMessagePos, GetSystemMetrics, GetWindowLongPtrW, HTTRANSPARENT, HWND_TOPMOST,
                IDC_ARROW, KillTimer, LoadCursorW, MA_ACTIVATE, MA_NOACTIVATE, PostMessageW,
                RegisterClassW, SM_CXDRAG, SM_CYDRAG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
                SWP_SHOWWINDOW, SetTimer, SetWindowLongPtrW, SetWindowPos, WM_APP, WM_CANCELMODE,
                WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
                WindowFromPoint,
            },
        },
    },
    core::{Interface, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    app,
    gfx::{Gfx, Ink},
    scene::Theme,
    strings::text,
};

const TIMER: usize = 1;
const PRESS_LOST: u32 = WM_APP + 1;

/// Maximum items listed per folder; bounded for fast opening even in large
/// directories, with a footer button to open the full folder in Explorer.
const MAX_STACK_ITEMS: usize = 500;
const LIFT: f32 = 12.0;
const MARGIN: f32 = 12.0;
const PANEL_RADIUS: f32 = 22.0;
const GRID_PADDING: f32 = 16.0;
const GRID_GAP: f32 = 8.0;
const CELL_WIDTH: f32 = 84.0;
const CELL_HEIGHT: f32 = 84.0;
const ICON_SIZE: f32 = 48.0;
const ICON_TOP: f32 = 8.0;
const LABEL_GAP: f32 = 5.0;
const LABEL_FONT: f32 = 11.5;
const HEADER_HEIGHT: f32 = 32.0;
const FOOTER_HEIGHT: f32 = 34.0;
const MAX_VISIBLE_ROWS: usize = 4;
const SCROLLBAR_WIDTH: f32 = 4.0;
const SCROLLBAR_MARGIN: f32 = 6.0;
const WHEEL_STEP: f32 = 56.0;
const OPEN_SECONDS: f32 = 0.20;
const GLOW: f32 = 6.0;

pub struct StackPlacement {
    pub anchor: RECT,
    pub screen: RECT,
    pub edge: DockEdge,
    pub scale: f32,
    pub icon: f32,
    pub theme: Theme,
    pub dock: HWND,
}

pub enum StackAction {
    Open(String),
    Dismiss,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HitTarget {
    Item(usize),
    Back,
    OpenExplorer,
}

struct GridMetrics {
    bounds: RECT,
    cols: usize,
    total_rows: usize,
    cell_w: f32,
    cell_h: f32,
    gap: f32,
    pad: f32,
    viewport_top: f32,
    viewport_height: f32,
    content_height: f32,
    max_scroll: f32,
    header_rect: Option<RECT>,
    footer_rect: RECT,
}

enum StackLayout {
    Grid(GridMetrics),
    Fan(fan::Metrics),
}

impl StackLayout {
    fn bounds(&self) -> RECT {
        match self {
            Self::Grid(grid) => grid.bounds,
            Self::Fan(fan) => fan.bounds,
        }
    }

    fn is_fan(&self) -> bool {
        matches!(self, Self::Fan(_))
    }
}

struct CellVisual {
    root: ContainerVisual,
    picture: SpriteVisual,
    highlight: SpriteVisual,
    label: Option<SpriteVisual>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pressed {
    target: HitTarget,
    at: POINT,
    /// Whether `GetAsyncKeyState` observed the primary button down on press.
    /// An elevated foreground window blocks `GetAsyncKeyState` via UIPI, so
    /// timer ticks must not cancel a live press when async polling reads 0.
    async_observable: bool,
}

// Mouse messages are client-relative, including negative coordinates under
// capture. Read the queued point: the live pointer may already be on a different row.
fn mouse_point(l: LPARAM) -> POINT {
    POINT {
        x: l.0 as i16 as i32,
        y: (l.0 >> 16) as i16 as i32,
    }
}

impl Pressed {
    fn moved(self, point: POINT, x: i32, y: i32) -> bool {
        self.at.x.abs_diff(point.x) >= x.max(1) as u32
            || self.at.y.abs_diff(point.y) >= y.max(1) as u32
    }

    fn past_threshold(self, point: POINT) -> bool {
        // SAFETY: Read-only queries for the two system drag distances.
        unsafe {
            self.moved(
                point,
                GetSystemMetrics(SM_CXDRAG),
                GetSystemMetrics(SM_CYDRAG),
            )
        }
    }
}

/// Whether the timer tick should clear `pressed` as a stale press whose
/// button-up was missed outside the popup.
fn should_cancel_stale_press(
    pressed: Option<Pressed>,
    over_popup: bool,
    async_primary_down: bool,
) -> bool {
    pressed.is_some_and(|press| press.async_observable && !over_popup && !async_primary_down)
}

pub struct FolderStackView {
    pub root_folder: String,
    hwnd: HWND,
    pub(crate) dock: HWND,
    pub(crate) kind: Kind,
    snapshot: Option<Arc<Snapshot>>,
    motion: fan::Motion,
    timer_ms: u32,
    pub(crate) magnification: Option<(f32, f32)>,
    marker: Option<(SpriteVisual, CompositionBrush)>,
    target: Option<DesktopWindowTarget>,
    anchor: RECT,
    screen: RECT,
    edge: DockEdge,
    scale: f32,
    dock_icon: f32,
    theme: Theme,
    view_mode: FolderView,
    sort: FolderSort,
    nav_stack: Vec<String>,
    entries: Vec<StackEntry>,
    unavailable: bool,
    layout: StackLayout,
    panel: Option<ContainerVisual>,
    content_layer: Option<ContainerVisual>,
    scrollbar: Option<SpriteVisual>,
    back_highlight: Option<SpriteVisual>,
    footer_highlight: Option<SpriteVisual>,
    /// Grid cells are virtualized. A fan has at most sixteen rows.
    loaded_cells: HashMap<usize, CellVisual>,
    scroll_y: f32,
    opened: Instant,
    animated: bool,
    drawn: Option<Option<HitTarget>>,
    pressed: Option<Pressed>,
    mouse_was_down: bool,
    back_was_down: bool,
    foreground: isize,
}

impl FolderStackView {
    pub fn show(
        gfx: &Gfx,
        root_folder: String,
        view_mode: FolderView,
        sort: FolderSort,
        place: &StackPlacement,
    ) -> Result<Self> {
        Self::create(gfx, root_folder, view_mode, sort, place, Kind::Pinned, None)
    }

    pub(crate) fn downloads(
        gfx: &Gfx,
        root_folder: String,
        place: &StackPlacement,
        snapshot: Option<Arc<Snapshot>>,
    ) -> Result<Self> {
        Self::create(
            gfx,
            root_folder,
            FolderView::Fan,
            FolderSort::DateAdded,
            place,
            Kind::Downloads,
            snapshot,
        )
    }

    fn create(
        gfx: &Gfx,
        root_folder: String,
        view_mode: FolderView,
        sort: FolderSort,
        place: &StackPlacement,
        kind: Kind,
        snapshot: Option<Arc<Snapshot>>,
    ) -> Result<Self> {
        let hwnd = create_window()?;
        let (entries, unavailable) = contents(&root_folder, sort, kind, snapshot.as_deref());
        let layout = compute_layout(place, view_mode, entries.len(), false, kind);
        let mut view = Self {
            root_folder: root_folder.clone(),
            hwnd,
            kind,
            snapshot,
            motion: fan::Motion::opening(),
            timer_ms: 0,
            magnification: None,
            marker: None,
            dock: place.dock,
            target: None,
            anchor: place.anchor,
            screen: place.screen,
            edge: place.edge,
            scale: place.scale,
            dock_icon: place.icon,
            theme: place.theme,
            view_mode,
            sort,
            nav_stack: vec![root_folder],
            entries,
            unavailable,
            layout,
            panel: None,
            content_layer: None,
            scrollbar: None,
            back_highlight: None,
            footer_highlight: None,
            loaded_cells: HashMap::new(),
            scroll_y: 0.0,
            opened: Instant::now(),
            animated: animations_enabled(),
            drawn: None,
            pressed: None,
            mouse_was_down: false,
            back_was_down: false,
            foreground: tracker::foreground_window(),
        };
        let _ = muelle_shell::system::enable_host_backdrop(hwnd.0 as isize);
        // SAFETY: This process owns the top-level destination window.
        view.target = Some(unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)?
        });
        view.rebuild_scene(gfx)?;
        view.start_motion(gfx)?;
        view.place_window()?;
        view.update(gfx)?;
        Ok(view)
    }

    pub(crate) fn supply_downloads(&mut self, gfx: &Gfx, snapshot: Arc<Snapshot>) -> Result<()> {
        if self.kind != Kind::Downloads {
            return Ok(());
        }
        let Some(current) = &mut self.snapshot else {
            self.snapshot = Some(snapshot);
            return self.reload_current_folder(gfx);
        };
        // The fan may be under a pressed mouse or clipped to the screen.
        // Keep its order, hit targets, animation and final Explorer arrow intact.
        let current = Arc::make_mut(current);
        for i in std::mem::take(&mut current.missing) {
            let Some(j) = snapshot
                .entries
                .iter()
                .position(|e| e == &current.entries[i])
                .filter(|j| !snapshot.missing.contains(j))
            else {
                current.missing.push(i);
                continue;
            };
            current.images[i] = snapshot.images[j].clone();
            if self.nav_stack.len() == 1
                && !matches!(&self.layout, StackLayout::Fan(fan) if i + 1 == fan.count)
                && let Some(cell) = self.loaded_cells.get(&i)
                && let Some(image) = current.images[i].as_deref()
            {
                let side = cell.picture.Size()?.X.round().max(32.) as u32;
                cell.picture
                    .SetBrush(&gfx.icon_brush(image, side.min(image.width))?)?;
            }
        }
        Ok(())
    }

    pub(crate) fn mark_slot(&mut self, gfx: &Gfx, slot: Option<&SpriteVisual>) -> Result<()> {
        if self.kind != Kind::Downloads {
            return Ok(());
        }
        let Some(slot) = slot else { return Ok(()) };
        if self
            .marker
            .as_ref()
            .is_some_and(|(current, _)| current == slot)
        {
            return Ok(());
        }
        let original = slot.Brush()?;
        let arrow = arrow_brush(gfx, (self.dock_icon * 1.5).ceil() as u32, true)?;
        slot.SetBrush(&arrow)?;
        self.marker = Some((slot.clone(), original));
        Ok(())
    }

    pub(crate) fn is_fan(&self) -> bool {
        self.layout.is_fan()
    }

    pub(crate) fn is_visible(&self) -> bool {
        // SAFETY: The popup and target live for the lifetime of this view.
        let visible = (unsafe {
            windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(self.hwnd).as_bool()
        }) && self.target.as_ref().and_then(|t| t.Root().ok()).is_some()
            && (!self.is_fan() || !self.loaded_cells.is_empty());
        // Only an explicit panel query emits this. Never log paths or names.
        if visible && self.kind == Kind::Downloads {
            muelle_shell::log::line(&format!(
                "Downloads panel: fan={} rows={} ready={} animated={}",
                self.is_fan(),
                self.loaded_cells.len(),
                self.snapshot.is_some() && !self.unavailable,
                self.animated
            ));
        }
        visible
    }

    pub(crate) fn closing(&self) -> bool {
        self.motion.closing
    }

    fn start_motion(&mut self, gfx: &Gfx) -> Result<()> {
        if let StackLayout::Fan(fan) = &self.layout {
            for (&i, cell) in &self.loaded_cells {
                if let Some(label) = &cell.label {
                    fan.animate(
                        &gfx.compositor,
                        i,
                        &cell.root,
                        label,
                        self.motion,
                        self.animated,
                    )?;
                }
            }
        }
        self.opened = Instant::now();
        self.drawn = None;
        Ok(())
    }

    pub(crate) fn reverse(&mut self, gfx: &Gfx) -> Result<bool> {
        if !self.is_fan() || !self.animated {
            return Ok(false);
        }
        self.cancel_press();
        self.motion = self.motion.reverse(self.opened.elapsed().as_secs_f32());
        self.start_motion(gfx)?;
        self.update(gfx)?;
        Ok(true)
    }

    pub fn current_folder(&self) -> &str {
        self.nav_stack
            .last()
            .map(String::as_str)
            .unwrap_or(&self.root_folder)
    }

    pub fn matches_context(&self, theme: Theme, scale: f32, edge: DockEdge) -> bool {
        self.theme == theme && self.scale == scale && self.edge == edge
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        if let Some(target) = &self.target
            && let Ok(root) = target.Root()
            && let Ok(container) = root.cast::<ContainerVisual>()
        {
            gfx.refresh_window_backdrops(self.hwnd, &container)?;
        }
        Ok(())
    }

    fn place_window(&self) -> Result<()> {
        let bounds = self.layout.bounds();
        // SAFETY: Positions our popup without stealing focus.
        unsafe {
            // The animation spans the Dock icon. Let that strip pass pointer
            // input to the underlying same-thread Dock for a second click.
            let cutoff = if self.is_fan() {
                self.anchor.top - bounds.top
            } else {
                0
            };
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, cutoff as isize);
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(())
    }

    fn rebuild_scene(&mut self, gfx: &Gfx) -> Result<()> {
        self.loaded_cells.clear();
        self.panel = None;
        self.content_layer = None;
        self.scrollbar = None;
        self.back_highlight = None;
        self.footer_highlight = None;
        self.drawn = None;

        let c = &gfx.compositor;
        let s = self.scale;
        let root = c.CreateContainerVisual()?;
        let layers = root.Children()?;

        match &mut self.layout {
            StackLayout::Fan(fan) => {
                let side = fan.side;
                let icon_px = side.round().max(32.) as u32;
                let glow_brush = hover_brush(c, self.theme)?;
                let glow = (GLOW * s).round();
                for index in 0..fan.count {
                    let explorer = index + 1 == fan.count;
                    let entry = self.entries.get(index);
                    let title = if explorer {
                        text().open_in_explorer
                    } else {
                        entry.map_or("", |e| e.name.as_str())
                    };
                    let cell = c.CreateContainerVisual()?;
                    let children = cell.Children()?;

                    let around = v2(side + 2.0 * glow, side + 2.0 * glow);
                    let highlight = c.CreateSpriteVisual()?;
                    highlight.SetSize(around)?;
                    highlight.SetOffset(v3(-glow, -glow))?;
                    highlight.SetBrush(&glow_brush)?;
                    let shape = c.CreateRoundedRectangleGeometry()?;
                    shape.SetSize(around)?;
                    shape.SetCornerRadius(v2(around.X * 0.24, around.X * 0.24))?;
                    highlight.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
                    highlight.SetOpacity(0.0)?;
                    children.InsertAtTop(&highlight)?;

                    let picture = c.CreateSpriteVisual()?;
                    picture.SetSize(v2(side, side))?;
                    let brush = if explorer {
                        Some(arrow_brush(gfx, icon_px, false)?)
                    } else {
                        stack_brush(
                            gfx,
                            self.snapshot.as_deref(),
                            index,
                            entry,
                            icon_px,
                            self.theme.light,
                        )
                    };
                    if let Some(brush) = brush {
                        picture.SetBrush(&brush)?;
                    }
                    children.InsertAtTop(&picture)?;
                    let label = gfx.pill_brush(title, s, self.theme.light, fan.label_max)?;
                    let name = c.CreateSpriteVisual()?;
                    name.SetBrush(&label.brush)?;
                    fan.place_label(&name, label.width, label.height)?;
                    children.InsertAtTop(&name)?;
                    let target = if explorer {
                        HitTarget::OpenExplorer
                    } else {
                        HitTarget::Item(index)
                    };
                    fan.add_target(label.width, label.height, target);
                    layers.InsertAtBottom(&cell)?;
                    self.loaded_cells.insert(
                        index,
                        CellVisual {
                            root: cell,
                            picture,
                            highlight,
                            label: Some(name),
                        },
                    );
                }
            }
            StackLayout::Grid(grid) => {
                let bounds = grid.bounds;
                let width = (bounds.right - bounds.left) as f32;
                let height = (bounds.bottom - bounds.top) as f32;
                let panel = self
                    .theme
                    .panel(gfx, v2(width, height), PANEL_RADIUS * s, s)?;
                layers.InsertAtTop(&panel)?;
                self.panel = Some(panel);

                let ink = if self.theme.light {
                    Ink::Dark
                } else {
                    Ink::Light
                };
                let divider_brush = c.CreateColorBrushWithColor(if self.theme.light {
                    rgba(0, 0, 0, 26)
                } else {
                    rgba(255, 255, 255, 34)
                })?;
                let hover = hover_brush(c, self.theme)?;

                if let Some(header) = grid.header_rect {
                    let h_w = (header.right - header.left) as f32;
                    let h_h = (header.bottom - header.top) as f32;
                    let hl = c.CreateSpriteVisual()?;
                    let inset = (6.0 * s).round();
                    hl.SetSize(v2((h_w - 2.0 * inset).max(1.0), (h_h - 6.0 * s).max(1.0)))?;
                    hl.SetOffset(v3(header.left as f32 + inset, header.top as f32 + 3.0 * s))?;
                    hl.SetBrush(&hover)?;
                    let clip = c.CreateRoundedRectangleGeometry()?;
                    clip.SetSize(hl.Size()?)?;
                    clip.SetCornerRadius(v2(8.0 * s, 8.0 * s))?;
                    hl.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
                    hl.SetOpacity(0.0)?;
                    layers.InsertAtTop(&hl)?;
                    self.back_highlight = Some(hl);

                    let folder_name =
                        folder_display_name(self.nav_stack.last().unwrap_or(&self.root_folder));
                    let title = format!("‹  {folder_name}");
                    let label = gfx.text_brush_fitted(
                        &title,
                        s,
                        12.0,
                        true,
                        ink,
                        (h_w - 24.0 * s).max(1.0),
                    )?;
                    let text_vis = c.CreateSpriteVisual()?;
                    text_vis.SetSize(v2(label.width, label.height))?;
                    text_vis.SetBrush(&label.brush)?;
                    text_vis.SetOffset(v3(
                        (14.0 * s).round(),
                        header.top as f32 + ((h_h - label.height) / 2.0).round(),
                    ))?;
                    layers.InsertAtTop(&text_vis)?;

                    let div = c.CreateSpriteVisual()?;
                    div.SetSize(v2((width - 24.0 * s).max(1.0), 1.0))?;
                    div.SetOffset(v3((12.0 * s).round(), header.bottom as f32 - 1.0))?;
                    div.SetBrush(&divider_brush)?;
                    layers.InsertAtTop(&div)?;
                }

                let viewport = c.CreateContainerVisual()?;
                viewport.SetOffset(v3(0.0, grid.viewport_top))?;
                viewport.SetSize(v2(width, grid.viewport_height))?;
                // An inset clip of zero clips to the viewport's size. Not
                // `CreateRectangleClip`: it needs build 20348, so on Windows 10
                // the stack failed to open at all (#202).
                viewport.SetClip(&c.CreateInsetClip()?)?;
                layers.InsertAtTop(&viewport)?;

                let content = c.CreateContainerVisual()?;
                content.SetOffset(v3(0.0, -self.scroll_y))?;
                viewport.Children()?.InsertAtTop(&content)?;
                self.content_layer = Some(content);

                if self.entries.is_empty() {
                    let message = if self.kind != Kind::Pinned && self.snapshot.is_none() {
                        if chinese() {
                            "正在读取…"
                        } else {
                            "Loading…"
                        }
                    } else if self.unavailable {
                        text().folder_unavailable
                    } else {
                        text().folder_empty
                    };
                    let label = gfx.text_brush_fitted(
                        message,
                        s,
                        12.5,
                        false,
                        ink,
                        (width - 24.0 * s).max(1.0),
                    )?;
                    let empty_vis = c.CreateSpriteVisual()?;
                    empty_vis.SetSize(v2(label.width, label.height))?;
                    empty_vis.SetBrush(&label.brush)?;
                    empty_vis.SetOpacity(0.75)?;
                    empty_vis.SetOffset(v3(
                        ((width - label.width) / 2.0).round(),
                        ((grid.viewport_height - label.height) / 2.0).round(),
                    ))?;
                    viewport.Children()?.InsertAtTop(&empty_vis)?;
                }

                if grid.max_scroll > 0.0 {
                    let sb = c.CreateSpriteVisual()?;
                    let sb_w = (SCROLLBAR_WIDTH * s).max(3.0).round();
                    let thumb_h = scrollbar_thumb_height(
                        grid.viewport_height,
                        grid.content_height,
                        (24.0 * s).round(),
                    );
                    sb.SetSize(v2(sb_w, thumb_h))?;
                    let sb_brush = c.CreateColorBrushWithColor(if self.theme.light {
                        rgba(0, 0, 0, 90)
                    } else {
                        rgba(255, 255, 255, 110)
                    })?;
                    sb.SetBrush(&sb_brush)?;
                    let sb_shape = c.CreateRoundedRectangleGeometry()?;
                    sb_shape.SetSize(v2(sb_w, thumb_h))?;
                    sb_shape.SetCornerRadius(v2(sb_w / 2.0, sb_w / 2.0))?;
                    sb.SetClip(&c.CreateGeometricClipWithGeometry(&sb_shape)?)?;
                    let sb_x = width - sb_w - (SCROLLBAR_MARGIN * s).round();
                    sb.SetOffset(v3(sb_x, grid.viewport_top + (4.0 * s).round()))?;
                    layers.InsertAtTop(&sb)?;
                    self.scrollbar = Some(sb);
                }

                let footer = grid.footer_rect;
                let f_w = (footer.right - footer.left) as f32;
                let f_h = (footer.bottom - footer.top) as f32;
                let div = c.CreateSpriteVisual()?;
                div.SetSize(v2((width - 24.0 * s).max(1.0), 1.0))?;
                div.SetOffset(v3((12.0 * s).round(), footer.top as f32))?;
                div.SetBrush(&divider_brush)?;
                layers.InsertAtTop(&div)?;

                let f_hl = c.CreateSpriteVisual()?;
                let f_inset = (8.0 * s).round();
                f_hl.SetSize(v2((f_w - 2.0 * f_inset).max(1.0), (f_h - 8.0 * s).max(1.0)))?;
                f_hl.SetOffset(v3(
                    footer.left as f32 + f_inset,
                    footer.top as f32 + 4.0 * s,
                ))?;
                f_hl.SetBrush(&hover)?;
                let f_clip = c.CreateRoundedRectangleGeometry()?;
                f_clip.SetSize(f_hl.Size()?)?;
                f_clip.SetCornerRadius(v2(8.0 * s, 8.0 * s))?;
                f_hl.SetClip(&c.CreateGeometricClipWithGeometry(&f_clip)?)?;
                f_hl.SetOpacity(0.0)?;
                layers.InsertAtTop(&f_hl)?;
                self.footer_highlight = Some(f_hl);

                let footer_label = gfx.text_brush_fitted(
                    text().open_in_explorer,
                    s,
                    11.5,
                    false,
                    ink,
                    (f_w - 24.0 * s).max(1.0),
                )?;
                let f_text = c.CreateSpriteVisual()?;
                f_text.SetSize(v2(footer_label.width, footer_label.height))?;
                f_text.SetBrush(&footer_label.brush)?;
                f_text.SetOffset(v3(
                    ((f_w - footer_label.width) / 2.0).round(),
                    footer.top as f32 + ((f_h - footer_label.height) / 2.0).round(),
                ))?;
                layers.InsertAtTop(&f_text)?;
            }
        }

        if let Some(target) = &self.target {
            target.SetRoot(&root)?;
        }
        self.ensure_visible_cells(gfx)?;
        Ok(())
    }

    /// Virtualization: only materializes visuals and loads shell icons for
    /// rows currently inside the viewport (+/- 1 buffer row), evicting distant
    /// rows so memory stays bounded even when scrolling through 500 items.
    fn ensure_visible_cells(&mut self, gfx: &Gfx) -> Result<()> {
        let StackLayout::Grid(grid) = &self.layout else {
            return Ok(());
        };
        let Some(content) = &self.content_layer else {
            return Ok(());
        };
        if self.entries.is_empty() {
            return Ok(());
        }
        let (first_row, last_row) = visible_row_range(
            self.scroll_y,
            grid.viewport_height,
            grid.pad,
            grid.cell_h,
            grid.gap,
            grid.total_rows,
        );
        let keep_first = first_row.saturating_sub(2) * grid.cols;
        let keep_last = ((last_row + 3) * grid.cols).min(self.entries.len());

        let children = content.Children()?;
        let evict: Vec<usize> = self
            .loaded_cells
            .keys()
            .copied()
            .filter(|&idx| idx < keep_first || idx >= keep_last)
            .collect();
        for idx in evict {
            if let Some(cell) = self.loaded_cells.remove(&idx) {
                let _ = children.Remove(&cell.root);
            }
        }

        let start_idx = first_row * grid.cols;
        let end_idx = ((last_row + 1) * grid.cols).min(self.entries.len());
        let c = &gfx.compositor;
        let s = self.scale;
        let icon_side = (ICON_SIZE * s).round();
        let icon_px = icon_side as u32;
        let ink = if self.theme.light {
            Ink::Dark
        } else {
            Ink::Light
        };
        let hover = hover_brush(c, self.theme)?;
        let cell_w = grid.cell_w;
        let cell_h = grid.cell_h;
        let gap = grid.gap;
        let pad = grid.pad;
        let cols = grid.cols;

        for idx in start_idx..end_idx {
            if self.loaded_cells.contains_key(&idx) {
                continue;
            }
            let Some(entry) = self.entries.get(idx) else {
                continue;
            };
            let col = idx % cols;
            let row = idx / cols;
            let x = pad + col as f32 * (cell_w + gap);
            let y = pad + row as f32 * (cell_h + gap);

            let cell = c.CreateContainerVisual()?;
            cell.SetSize(v2(cell_w, cell_h))?;
            cell.SetOffset(v3(x.round(), y.round()))?;
            let cell_children = cell.Children()?;

            let highlight = c.CreateSpriteVisual()?;
            highlight.SetSize(v2(cell_w, cell_h))?;
            highlight.SetBrush(&hover)?;
            let clip = c.CreateRoundedRectangleGeometry()?;
            clip.SetSize(v2(cell_w, cell_h))?;
            clip.SetCornerRadius(v2(12.0 * s, 12.0 * s))?;
            highlight.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
            highlight.SetOpacity(0.0)?;
            cell_children.InsertAtTop(&highlight)?;

            let picture = c.CreateSpriteVisual()?;
            picture.SetSize(v2(icon_side, icon_side))?;
            picture.SetOffset(v3(
                ((cell_w - icon_side) / 2.0).round(),
                (ICON_TOP * s).round(),
            ))?;
            let snapshot = self
                .snapshot
                .as_deref()
                .filter(|_| self.nav_stack.len() == 1);
            if let Some(brush) =
                stack_brush(gfx, snapshot, idx, Some(entry), icon_px, self.theme.light)
            {
                picture.SetBrush(&brush)?;
            }
            cell_children.InsertAtTop(&picture)?;

            let label = gfx.text_brush_fitted(
                &entry.name,
                s,
                LABEL_FONT,
                false,
                ink,
                (cell_w - 8.0 * s).max(1.0),
            )?;
            let name = c.CreateSpriteVisual()?;
            name.SetSize(v2(label.width, label.height))?;
            name.SetBrush(&label.brush)?;
            name.SetOffset(v3(
                ((cell_w - label.width) / 2.0).round(),
                (ICON_TOP * s).round() + icon_side + (LABEL_GAP * s).round(),
            ))?;
            cell_children.InsertAtTop(&name)?;

            children.InsertAtTop(&cell)?;
            self.loaded_cells.insert(
                idx,
                CellVisual {
                    root: cell,
                    picture,
                    highlight,
                    label: None,
                },
            );
        }
        Ok(())
    }

    fn navigate_to(&mut self, gfx: &Gfx, folder: String) -> Result<()> {
        self.nav_stack.push(folder);
        self.reload_current_folder(gfx)
    }

    fn navigate_back(&mut self, gfx: &Gfx) -> Result<()> {
        if self.nav_stack.len() <= 1 {
            return Ok(());
        }
        self.nav_stack.pop();
        self.reload_current_folder(gfx)
    }

    fn reload_current_folder(&mut self, gfx: &Gfx) -> Result<()> {
        let dir = self.current_folder().to_owned();
        let kind = if self.nav_stack.len() > 1 {
            Kind::Pinned
        } else {
            self.kind
        };
        let (entries, unavailable) = contents(&dir, self.sort, kind, self.snapshot.as_deref());
        self.entries = entries;
        self.unavailable = unavailable;
        self.scroll_y = 0.0;
        self.pressed = None;
        let place = StackPlacement {
            anchor: self.anchor,
            screen: self.screen,
            edge: self.edge,
            scale: self.scale,
            icon: self.dock_icon,
            theme: self.theme,
            dock: self.dock,
        };
        self.layout = compute_layout(
            &place,
            self.view_mode,
            self.entries.len(),
            self.nav_stack.len() > 1,
            kind,
        );
        self.motion = fan::Motion::opening();
        self.rebuild_scene(gfx)?;
        self.start_motion(gfx)?;
        self.place_window()?;
        self.update(gfx)
    }

    pub fn scroll(&mut self, gfx: &Gfx, delta: i16) -> Result<()> {
        let StackLayout::Grid(grid) = &self.layout else {
            return Ok(());
        };
        if grid.max_scroll <= 0.0 {
            return Ok(());
        }
        let step = -(f32::from(delta) / 120.0) * WHEEL_STEP * self.scale;
        let next = clamp_scroll(self.scroll_y + step, grid.max_scroll);
        if (next - self.scroll_y).abs() < 0.5 {
            return Ok(());
        }
        self.scroll_y = next;
        if let Some(content) = &self.content_layer {
            content.SetOffset(v3(0.0, -self.scroll_y.round()))?;
        }
        if let Some(sb) = &self.scrollbar {
            let s = self.scale;
            let track_pad = (4.0 * s).round();
            let thumb_h = sb.Size()?.Y;
            let travel = (grid.viewport_height - 2.0 * track_pad - thumb_h).max(0.0);
            let ratio = (self.scroll_y / grid.max_scroll).clamp(0.0, 1.0);
            let sb_x = sb.Offset()?.X;
            sb.SetOffset(v3(sb_x, grid.viewport_top + track_pad + travel * ratio))?;
        }
        self.ensure_visible_cells(gfx)?;
        self.drawn = None;
        self.update(gfx)
    }

    pub fn update(&mut self, _gfx: &Gfx) -> Result<()> {
        let elapsed = self.opened.elapsed().as_secs_f32();
        let hovered = self.hit(self.local_cursor()?);
        let lit = self.pressed.map(|press| press.target).or(hovered);
        let moving = self.animated
            && elapsed
                < if self.is_fan() {
                    self.motion.duration()
                } else {
                    OPEN_SECONDS
                };
        // Composition runs fan keyframes without waiting for the UI thread.
        let paint_motion = moving && !self.is_fan();
        if paint_motion || self.drawn != Some(lit) {
            self.draw(elapsed, lit)?;
        }
        self.drawn = (!paint_motion).then_some(lit);
        let interval = if moving || self.pressed.is_some_and(|press| press.async_observable) {
            16
        } else {
            50
        };
        // Resetting the timer on every pointer move can starve dismissal.
        if self.timer_ms != interval {
            // SAFETY: Only this popup owns TIMER.
            unsafe {
                SetTimer(Some(self.hwnd), TIMER, interval, None);
            }
            self.timer_ms = interval;
        }
        Ok(())
    }

    fn draw(&self, elapsed: f32, lit: Option<HitTarget>) -> Result<()> {
        match &self.layout {
            StackLayout::Fan(fan) => {
                for (&index, cell) in &self.loaded_cells {
                    let target = if index + 1 == fan.count {
                        HitTarget::OpenExplorer
                    } else {
                        HitTarget::Item(index)
                    };
                    cell.highlight
                        .SetOpacity(if lit == Some(target) { 1. } else { 0. })?;
                }
            }
            StackLayout::Grid(_) => {
                let progress = if self.animated {
                    (elapsed / OPEN_SECONDS).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let eased = 1.0 - (1.0 - progress).powi(3);
                if let Some(panel) = &self.panel {
                    panel.SetOpacity(eased)?;
                }
                for (&index, cell) in &self.loaded_cells {
                    cell.root.SetOpacity(eased)?;
                    cell.highlight
                        .SetOpacity(if lit == Some(HitTarget::Item(index)) {
                            1.0
                        } else {
                            0.0
                        })?;
                }
                if let Some(hl) = &self.back_highlight {
                    hl.SetOpacity(if lit == Some(HitTarget::Back) {
                        1.0
                    } else {
                        0.0
                    })?;
                }
                if let Some(hl) = &self.footer_highlight {
                    hl.SetOpacity(if lit == Some(HitTarget::OpenExplorer) {
                        1.0
                    } else {
                        0.0
                    })?;
                }
            }
        }
        Ok(())
    }

    pub fn tick(&mut self, gfx: &Gfx) -> Result<bool> {
        if self.motion.closing {
            return Ok(self.opened.elapsed().as_secs_f32() < self.motion.duration());
        }
        let front = tracker::foreground_window();
        if front != self.foreground
            && front != self.dock.0 as isize
            && front != self.hwnd.0 as isize
        {
            return self.reverse(gfx);
        }
        let mut point = POINT::default();
        // SAFETY: Read-only pointer, window and key state queries.
        let (escape, back, mouse_down, over_dock) = unsafe {
            GetCursorPos(&mut point)?;
            (
                GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0,
                GetAsyncKeyState(i32::from(VK_BACK.0)) < 0,
                GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0
                    || GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0
                    || GetAsyncKeyState(i32::from(VK_MBUTTON.0)) < 0,
                WindowFromPoint(point) == self.dock,
            )
        };
        let over_popup = contains(self.layout.bounds(), point);
        let inside = over_dock || over_popup || contains(self.anchor, point);
        if escape || (self.pressed.is_none() && mouse_down && !self.mouse_was_down && !inside) {
            return self.reverse(gfx);
        }
        self.mouse_was_down = mouse_down;
        if back && !self.back_was_down && self.nav_stack.len() > 1 {
            self.back_was_down = true;
            self.navigate_back(gfx)?;
            return Ok(true);
        }
        self.back_was_down = back;
        if should_cancel_stale_press(self.pressed, over_popup, app::primary_button_down()) {
            self.cancel_press();
        }
        self.update(gfx)?;
        Ok(true)
    }

    pub(crate) fn accepts_press(&self, hwnd: HWND, screen: POINT) -> bool {
        hwnd == self.hwnd && matches!(self.hit(self.to_local(screen)), Some(HitTarget::Item(_)))
    }

    pub fn press(&mut self, gfx: &Gfx, point: POINT) -> Result<()> {
        let async_observable = app::primary_button_down();
        self.pressed = self.hit(point).map(|target| Pressed {
            target,
            at: point,
            async_observable,
        });
        if self.pressed.is_some() {
            // SAFETY: Our own popup window on the UI thread.
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        self.update(gfx)
    }

    pub fn has_pressed(&self) -> bool {
        self.pressed.is_some()
    }

    pub fn drag_started(&mut self, button_down: bool, point: POINT) -> Option<String> {
        let press = self.pressed?;
        let HitTarget::Item(index) = press.target else {
            return None;
        };
        if !button_down || !press.past_threshold(point) {
            return None;
        }
        // Keep the pressed row, even when crossing another item or leaving
        // the popup. The list is immutable until reload, which cancels presses.
        let path = self.entries.get(index)?.path.clone();
        // Consume the click now. Release capture outside the App borrow, when
        // the popup has been detached and is ready to hand input to OLE.
        self.pressed = None;
        Some(path)
    }

    /// A zero-sized window cannot cover a drop target. Unlike hiding or
    /// destroying the active window, resizing preserves its input queue for
    /// the Windows drag loop. No activation occurs on show, hover or timer.
    pub(crate) fn with_drag_source<R>(
        &mut self,
        start: impl FnOnce(HWND) -> windows::core::Result<R>,
    ) -> windows::core::Result<R> {
        self.cancel_press();
        if let Some((slot, brush)) = self.marker.take() {
            let _ = slot.SetBrush(&brush);
        }
        // SAFETY: Our own top-level popup, still owned by self until the
        // nested Shell loop exits. No cursor movement or focus override.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER);
            SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        start(self.hwnd)
    }

    pub fn drag_started_from_tick(&mut self) -> Result<Option<String>> {
        let Some(press) = self.pressed else {
            return Ok(None);
        };
        if !press.async_observable || !app::primary_button_down() {
            return Ok(None);
        }
        let point = self.local_cursor()?;
        Ok(self.drag_started(true, point))
    }

    pub fn release(&mut self, gfx: &Gfx, point: POINT) -> Result<StackAction> {
        let pressed = self.pressed;
        if pressed.is_some() {
            self.cancel_press();
        }
        // A coalesced move followed by button-up must never launch a file.
        if pressed
            .is_some_and(|p| matches!(p.target, HitTarget::Item(_)) && p.past_threshold(point))
        {
            return Ok(StackAction::Nothing);
        }
        let hit = self.hit(point);
        match pressed.map(|press| press.target) {
            Some(HitTarget::Back) if hit == Some(HitTarget::Back) => {
                self.navigate_back(gfx)?;
                Ok(StackAction::Nothing)
            }
            Some(HitTarget::OpenExplorer) if hit == Some(HitTarget::OpenExplorer) => {
                Ok(StackAction::Open(self.current_folder().to_owned()))
            }
            Some(HitTarget::Item(index)) if hit == Some(HitTarget::Item(index)) => {
                let Some(entry) = self.entries.get(index).cloned() else {
                    return Ok(StackAction::Nothing);
                };
                if entry.is_folder {
                    self.navigate_to(gfx, entry.path)?;
                    Ok(StackAction::Nothing)
                } else {
                    Ok(StackAction::Open(entry.path))
                }
            }
            Some(_) => Ok(StackAction::Nothing),
            None if hit.is_none() => Ok(StackAction::Dismiss),
            None => Ok(StackAction::Nothing),
        }
    }

    pub fn right_click_item(&self) -> Result<Option<(String, POINT)>> {
        let mut screen_pt = POINT::default();
        // SAFETY: Read-only cursor query.
        unsafe { GetCursorPos(&mut screen_pt)? };
        let local = self.to_local(screen_pt);
        match self.hit(local) {
            Some(HitTarget::Item(index)) => Ok(self
                .entries
                .get(index)
                .map(|entry| (entry.path.clone(), screen_pt))),
            _ => Ok(None),
        }
    }

    pub fn cancel_press(&mut self) {
        self.pressed = None;
        // SAFETY: Release only our own capture.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }

    fn hit(&self, point: POINT) -> Option<HitTarget> {
        if self.motion.closing {
            return None;
        }
        match &self.layout {
            StackLayout::Fan(fan) => {
                if self.animated && self.opened.elapsed().as_secs_f32() < self.motion.duration() {
                    return fan.hit_at(point, self.motion, self.opened.elapsed().as_secs_f32());
                }
                fan.hit(point)
            }
            StackLayout::Grid(grid) => hit_grid(grid, self.entries.len(), self.scroll_y, point),
        }
    }

    fn to_local(&self, point: POINT) -> POINT {
        let bounds = self.layout.bounds();
        POINT {
            x: point.x - bounds.left,
            y: point.y - bounds.top,
        }
    }

    fn local_cursor(&self) -> Result<POINT> {
        let mut point = POINT::default();
        // SAFETY: Valid output buffer for a read-only query.
        unsafe { GetCursorPos(&mut point)? };
        Ok(self.to_local(point))
    }
}

impl Drop for FolderStackView {
    fn drop(&mut self) {
        if let Some((slot, brush)) = self.marker.take() {
            let _ = slot.SetBrush(&brush);
        }
        self.loaded_cells.clear();
        self.target = None;
        // SAFETY: Destroys our own timer and popup window.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn chinese() -> bool {
    crate::strings::language() == muelle_config::Language::Zh
}

fn contents(
    path: &str,
    sort: FolderSort,
    kind: Kind,
    data: Option<&Snapshot>,
) -> (Vec<StackEntry>, bool) {
    if kind != Kind::Pinned {
        return data.map_or_else(
            || (Vec::new(), false),
            |s| (s.entries.clone(), s.unavailable),
        );
    }
    match folder::list_stack(path, sort, MAX_STACK_ITEMS) {
        Ok((entries, _)) => (entries, false),
        Err(_) => (Vec::new(), true),
    }
}

fn stack_brush(
    gfx: &Gfx,
    data: Option<&Snapshot>,
    index: usize,
    entry: Option<&StackEntry>,
    side: u32,
    light: bool,
) -> Option<CompositionSurfaceBrush> {
    if let Some(data) = data {
        return data
            .images
            .get(index)
            .and_then(Option::as_deref)
            .and_then(|image| gfx.icon_brush(image, side.min(image.width)).ok())
            .or_else(|| gfx.placeholder_brush(side, light).ok());
    }
    load_cell_brush(gfx, &entry?.path, side, light)
}

pub(crate) fn arrow_brush(gfx: &Gfx, side: u32, down: bool) -> Result<CompositionSurfaceBrush> {
    use crate::gfx::menu_canvas::{Font, Rect, Texture};
    Texture::default().update(gfx, (side, side), side as f32 / 64., |canvas| {
        let circle = Rect::new(4., 4., 56., 56.);
        canvas.round(circle, 28., 0xb3222225);
        canvas.shape(circle, 28., 0x5cffffff, 1.);
        canvas.text(
            circle,
            if down { "\u{e74b}" } else { "\u{e72a}" },
            Font::symbol(29).center(),
            0xffffffff,
        )
    })
}

fn load_cell_brush(
    gfx: &Gfx,
    path: &str,
    side: u32,
    light: bool,
) -> Option<CompositionSurfaceBrush> {
    folder::load_stack_icon(path, side)
        .and_then(|image| gfx.icon_brush(&image, side.min(image.width)).ok())
        .or_else(|| gfx.placeholder_brush(side, light).ok())
}

fn hover_brush(c: &windows::UI::Composition::Compositor, theme: Theme) -> Result<CompositionBrush> {
    let color = if theme.light {
        rgba(0, 0, 0, 22)
    } else {
        rgba(255, 255, 255, 36)
    };
    Ok(c.CreateColorBrushWithColor(color)?.cast()?)
}

fn folder_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_owned())
}

fn compute_layout(
    place: &StackPlacement,
    view_mode: FolderView,
    count: usize,
    has_header: bool,
    kind: Kind,
) -> StackLayout {
    // The last row always opens the folder, even when only its first few items fit.
    let rows = count.saturating_add(1);
    if view_mode == FolderView::Fan
        && !has_header
        && count > 0
        && matches!(kind, Kind::Downloads | Kind::Pinned)
        && let Some(fan) = fan::Metrics::fit(place, rows)
        && fan.count >= 2
    {
        return StackLayout::Fan(fan);
    }
    StackLayout::Grid(compute_grid_layout(
        place.screen,
        place.anchor,
        place.edge,
        place.scale,
        count,
        has_header,
    ))
}

fn grid_dimensions(count: usize, max_cols: usize, max_rows: usize) -> (usize, usize, usize) {
    let preferred_cols = match count {
        0 => 3,
        1..=2 => 2,
        3 => 3,
        4 => 2,
        5..=9 => 3,
        10..=16 => 4,
        _ => 5,
    };
    let cols = preferred_cols.min(max_cols.max(1)).max(1);
    let total_rows = if count == 0 { 1 } else { count.div_ceil(cols) };
    let visible_rows = total_rows.min(max_rows.max(1)).max(1);
    (cols, total_rows, visible_rows)
}

fn compute_grid_layout(
    screen: RECT,
    anchor: RECT,
    edge: DockEdge,
    scale: f32,
    count: usize,
    has_header: bool,
) -> GridMetrics {
    let margin = (MARGIN * scale).round();
    let lift = (LIFT * scale).round();
    let pad = (GRID_PADDING * scale).round();
    let gap = (GRID_GAP * scale).round();
    let cell_w = (CELL_WIDTH * scale).round();
    let cell_h = (CELL_HEIGHT * scale).round();
    let header_h = if has_header {
        (HEADER_HEIGHT * scale).round()
    } else {
        0.0
    };
    let footer_h = (FOOTER_HEIGHT * scale).round();

    let screen_w = (screen.right - screen.left) as f32 - 2.0 * margin;
    let avail_h = match edge {
        DockEdge::Bottom => (anchor.top - screen.top) as f32 - lift - margin,
        DockEdge::Left | DockEdge::Right => (screen.bottom - screen.top) as f32 - 2.0 * margin,
    }
    .max(cell_h + 2.0 * pad + header_h + footer_h);

    let max_cols = (((screen_w - 2.0 * pad + gap) / (cell_w + gap)).floor() as usize).clamp(1, 5);
    let max_rows = (((avail_h - header_h - footer_h - 2.0 * pad + gap) / (cell_h + gap)).floor()
        as usize)
        .clamp(1, MAX_VISIBLE_ROWS);

    let (cols, total_rows, visible_rows) = grid_dimensions(count, max_cols, max_rows);

    let width = (2.0 * pad + cols as f32 * cell_w + cols.saturating_sub(1) as f32 * gap).round();
    let viewport_height =
        (2.0 * pad + visible_rows as f32 * cell_h + visible_rows.saturating_sub(1) as f32 * gap)
            .round();
    let content_height =
        (2.0 * pad + total_rows as f32 * cell_h + total_rows.saturating_sub(1) as f32 * gap)
            .round();
    let max_scroll = (content_height - viewport_height).max(0.0);
    let total_height = (header_h + viewport_height + footer_h).round();

    let (left, top) = match edge {
        DockEdge::Bottom => {
            let center = (anchor.left + anchor.right) as f32 / 2.0;
            let left = (center - width / 2.0).round().clamp(
                screen.left as f32 + margin,
                (screen.right as f32 - margin - width).max(screen.left as f32 + margin),
            );
            let top = (anchor.top as f32 - lift - total_height)
                .round()
                .max(screen.top as f32 + margin);
            (left, top)
        }
        DockEdge::Left => {
            let center_y = (anchor.top + anchor.bottom) as f32 / 2.0;
            let left = (anchor.right as f32 + lift)
                .round()
                .min((screen.right as f32 - margin - width).max(screen.left as f32 + margin));
            let top = (center_y - total_height / 2.0).round().clamp(
                screen.top as f32 + margin,
                (screen.bottom as f32 - margin - total_height).max(screen.top as f32 + margin),
            );
            (left, top)
        }
        DockEdge::Right => {
            let center_y = (anchor.top + anchor.bottom) as f32 / 2.0;
            let left = (anchor.left as f32 - lift - width)
                .round()
                .max(screen.left as f32 + margin);
            let top = (center_y - total_height / 2.0).round().clamp(
                screen.top as f32 + margin,
                (screen.bottom as f32 - margin - total_height).max(screen.top as f32 + margin),
            );
            (left, top)
        }
    };

    let bounds = RECT {
        left: left as i32,
        top: top as i32,
        right: (left + width) as i32,
        bottom: (top + total_height) as i32,
    };
    let header_rect = has_header.then_some(RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: header_h as i32,
    });
    let footer_top = (header_h + viewport_height) as i32;
    let footer_rect = RECT {
        left: 0,
        top: footer_top,
        right: width as i32,
        bottom: total_height as i32,
    };

    GridMetrics {
        bounds,
        cols,
        total_rows,
        cell_w,
        cell_h,
        gap,
        pad,
        viewport_top: header_h,
        viewport_height,
        content_height,
        max_scroll,
        header_rect,
        footer_rect,
    }
}

fn hit_grid(grid: &GridMetrics, count: usize, scroll_y: f32, point: POINT) -> Option<HitTarget> {
    if let Some(header) = grid.header_rect
        && contains(header, point)
    {
        return Some(HitTarget::Back);
    }
    if contains(grid.footer_rect, point) {
        return Some(HitTarget::OpenExplorer);
    }
    if count == 0 {
        return None;
    }
    let y = point.y as f32;
    if y < grid.viewport_top || y >= grid.viewport_top + grid.viewport_height {
        return None;
    }
    let rel_x = point.x as f32 - grid.pad;
    let rel_y = (y - grid.viewport_top) + scroll_y - grid.pad;
    if rel_x < 0.0 || rel_y < 0.0 {
        return None;
    }
    let stride_x = grid.cell_w + grid.gap;
    let stride_y = grid.cell_h + grid.gap;
    let col = (rel_x / stride_x).floor() as usize;
    let row = (rel_y / stride_y).floor() as usize;
    if col >= grid.cols || row >= grid.total_rows {
        return None;
    }
    let in_cell_x = rel_x - col as f32 * stride_x;
    let in_cell_y = rel_y - row as f32 * stride_y;
    if in_cell_x > grid.cell_w || in_cell_y > grid.cell_h {
        return None;
    }
    let index = row * grid.cols + col;
    (index < count).then_some(HitTarget::Item(index))
}

fn visible_row_range(
    scroll_y: f32,
    viewport_height: f32,
    pad: f32,
    cell_h: f32,
    gap: f32,
    total_rows: usize,
) -> (usize, usize) {
    if total_rows == 0 {
        return (0, 0);
    }
    let stride = (cell_h + gap).max(1.0);
    let top_row = ((scroll_y - pad) / stride).floor().max(0.0) as usize;
    let bottom_row = ((scroll_y + viewport_height - pad) / stride)
        .floor()
        .max(0.0) as usize;
    let first = top_row.saturating_sub(1);
    let last = (bottom_row + 1).min(total_rows.saturating_sub(1));
    (first, last)
}

fn clamp_scroll(next: f32, max_scroll: f32) -> f32 {
    next.clamp(0.0, max_scroll.max(0.0))
}

fn scrollbar_thumb_height(viewport_height: f32, content_height: f32, min_height: f32) -> f32 {
    if content_height <= 0.0 {
        return min_height;
    }
    let ratio = (viewport_height / content_height).clamp(0.0, 1.0);
    (viewport_height * ratio)
        .max(min_height)
        .min(viewport_height)
}

fn create_window() -> Result<HWND> {
    let class = w!("MuelleFolderStackView");
    // SAFETY: Registers a lightweight popup class and creates an owned HWND.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(folder_stack_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        // DirectComposition interactive popups must not set WS_EX_LAYERED
        // without SetLayeredWindowAttributes, or Win32 hit-testing treats the
        // entire surface as click-through.
        let hwnd = CreateWindowExW(
            // Show with SWP_NOACTIVATE. Only a real primary press on a file
            // requests normal Windows activation (see WM_MOUSEACTIVATE).
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        Ok(hwnd)
    }
}

unsafe extern "system" fn folder_stack_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => unsafe {
            let cutoff = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
            if cutoff > 0 {
                let mut rect = RECT::default();
                let y = (l.0 >> 16) as i16 as i32;
                if windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect).is_ok()
                    && y >= rect.top + cutoff
                {
                    return LRESULT(HTTRANSPARENT as isize);
                }
            }
            return DefWindowProcW(hwnd, msg, w, l);
        },
        WM_MOUSEACTIVATE => {
            // Background capture only sees moves on the popup. Let Windows
            // activate on the initiating click so a fast move can leave it.
            let kind = ((l.0 >> 16) & 0xffff) as u32;
            // SAFETY: The screen point belonging to this thread's queued press.
            let point = mouse_point(LPARAM(unsafe { GetMessagePos() } as isize));
            let activate = kind == WM_LBUTTONDOWN && app::folder_stack_accepts_press(hwnd, point);
            return LRESULT(if activate { MA_ACTIVATE } else { MA_NOACTIVATE } as isize);
        }
        WM_TIMER if w.0 == TIMER => app::folder_stack_tick(),
        WM_LBUTTONDOWN => app::folder_stack_press(mouse_point(l)),
        WM_MOUSEMOVE => app::folder_stack_moved((w.0 & MK_LBUTTON.0 as usize) != 0, mouse_point(l)),
        WM_LBUTTONUP => app::folder_stack_release(mouse_point(l)),
        WM_CANCELMODE => app::folder_stack_press_lost(),
        WM_RBUTTONUP => app::folder_stack_menu(),
        WM_MOUSEWHEEL => {
            let delta = ((w.0 >> 16) & 0xFFFF) as i16;
            app::folder_stack_scroll(delta);
        }
        // SAFETY: Posts to our own HWND; dropped safely if window already closed.
        WM_CAPTURECHANGED => unsafe {
            let _ = PostMessageW(Some(hwnd), PRESS_LOST, WPARAM(0), LPARAM(0));
        },
        PRESS_LOST if unsafe { GetCapture() } != hwnd => app::folder_stack_press_lost(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

fn contains(rect: RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_drag_coordinates_are_signed_and_use_both_system_distances() {
        let point = mouse_point(LPARAM((12 << 16) | 0xfff8));
        assert_eq!((point.x, point.y), (-8, 12));
        let press = Pressed {
            target: HitTarget::Item(4),
            at: POINT { x: 0, y: 12 },
            async_observable: false,
        };
        assert!(press.moved(point, 8, 14));
        assert!(!press.moved(POINT { x: 7, y: 25 }, 8, 14));
        assert!(press.moved(POINT { x: 0, y: 26 }, 8, 14));
        assert!(!press.moved(press.at, 0, 0));
    }

    #[test]
    fn downloads_and_pinned_folders_keep_an_explorer_exit_on_long_fans() {
        let mut p = StackPlacement {
            anchor: RECT {
                left: 1220,
                top: 951,
                right: 1296,
                bottom: 1027,
            },
            screen: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            scale: 1.,
            icon: 56.,
            edge: DockEdge::Bottom,
            dock: HWND::default(),
            theme: Theme::new(crate::appearance::current()),
        };
        assert!(compute_layout(&p, FolderView::Fan, 15, false, Kind::Downloads).is_fan());
        assert!(compute_layout(&p, FolderView::Fan, 15, false, Kind::Pinned).is_fan());
        assert!(!compute_layout(&p, FolderView::Fan, 0, false, Kind::Downloads).is_fan());
        assert!(!compute_layout(&p, FolderView::Fan, 3, true, Kind::Pinned).is_fan());
        // As installed: 200% scaling, 56-DIP icon, 76-DIP magnified anchor.
        p.screen = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        p.anchor = RECT {
            left: 3100,
            top: 1970,
            right: 3252,
            bottom: 2122,
        };
        p.scale = 2.;
        p.icon = 112.;
        for count in [1, 3, 15, 250] {
            let layout = compute_layout(&p, FolderView::Fan, count, false, Kind::Downloads);
            assert!(layout.is_fan());
            let b = layout.bounds();
            assert!(b.left >= 0 && b.top >= 0 && b.right <= 3840 && b.bottom <= 2160);
        }
        p.edge = DockEdge::Left;
        assert!(!compute_layout(&p, FolderView::Fan, 3, false, Kind::Downloads).is_fan());
    }

    #[test]
    fn grid_dimensions_choose_clean_squares_and_cap_visible_rows() {
        assert_eq!(grid_dimensions(0, 5, 4), (3, 1, 1));
        assert_eq!(grid_dimensions(4, 5, 4), (2, 2, 2));
        assert_eq!(grid_dimensions(9, 5, 4), (3, 3, 3));
        assert_eq!(grid_dimensions(16, 5, 4), (4, 4, 4));
        assert_eq!(grid_dimensions(50, 5, 4), (5, 10, 4));
        assert_eq!(grid_dimensions(50, 3, 2), (3, 17, 2));
    }

    #[test]
    fn visible_row_range_bounds_virtualized_cells_while_scrolling() {
        // 100 rows total, viewport fits 4 rows (cell_h=84, gap=8, pad=16 -> stride=92, vh=392).
        assert_eq!(visible_row_range(0.0, 392.0, 16.0, 84.0, 8.0, 100), (0, 5));
        let mid = visible_row_range(920.0, 392.0, 16.0, 84.0, 8.0, 100);
        assert_eq!(mid, (8, 15));
        let end = visible_row_range(8800.0, 392.0, 16.0, 84.0, 8.0, 100);
        assert_eq!(end.1, 99);
        assert!(end.1 - end.0 <= 8);
    }

    #[test]
    fn grid_hit_test_tracks_header_footer_and_scroll_offset() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let anchor = RECT {
            left: 900,
            top: 1000,
            right: 956,
            bottom: 1056,
        };
        let grid = compute_grid_layout(screen, anchor, DockEdge::Bottom, 1.0, 30, true);
        assert!(grid.max_scroll > 0.0);
        assert_eq!(
            hit_grid(&grid, 30, 0.0, POINT { x: 40, y: 12 }),
            Some(HitTarget::Back)
        );
        assert_eq!(
            hit_grid(
                &grid,
                30,
                0.0,
                POINT {
                    x: 40,
                    y: grid.footer_rect.top + 10
                }
            ),
            Some(HitTarget::OpenExplorer)
        );
        assert_eq!(
            hit_grid(
                &grid,
                30,
                0.0,
                POINT {
                    x: (grid.pad + 20.0) as i32,
                    y: (grid.viewport_top + grid.pad + 20.0) as i32,
                }
            ),
            Some(HitTarget::Item(0))
        );
        // After scrolling down by one row stride (92px), the same screen point hits row 1 (index 5).
        assert_eq!(
            hit_grid(
                &grid,
                30,
                grid.cell_h + grid.gap,
                POINT {
                    x: (grid.pad + 20.0) as i32,
                    y: (grid.viewport_top + grid.pad + 20.0) as i32,
                }
            ),
            Some(HitTarget::Item(5))
        );
    }

    /// Both stacks open for real, offscreen. The grid once failed to open on
    /// Windows 10 because its scroll clip needs Windows 11 (#202).
    #[test]
    #[cfg_attr(
        not(feature = "motion-lab"),
        ignore = "Offscreen folder stacks over a temporary folder; no real Dock"
    )]
    fn native_grid_and_fan_stacks_open() -> Result<()> {
        use windows::Win32::{
            System::WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
            },
            UI::WindowsAndMessaging::IsWindowVisible,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let folder = std::env::temp_dir().join(format!("muelle-stack-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(folder.join(name), b"stack")?;
        }
        let placement = StackPlacement {
            anchor: RECT {
                left: -31000,
                top: -30100,
                right: -30952,
                bottom: -30052,
            },
            screen: RECT {
                left: -32000,
                top: -32000,
                right: -30000,
                bottom: -30000,
            },
            edge: DockEdge::Bottom,
            scale: 1.0,
            icon: 48.0,
            theme: Theme::new(crate::appearance::current()),
            dock: HWND::default(),
        };
        let data = Arc::new(Snapshot {
            entries: folder::recent_downloads(
                folder
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("test path is not Unicode"))?,
                15,
            )?,
            images: vec![None; 3],
            missing: Vec::new(),
            unavailable: false,
        });
        let mut downloads = FolderStackView::downloads(
            &gfx,
            folder.to_string_lossy().into_owned(),
            &placement,
            Some(data),
        )?;
        assert!(downloads.is_fan());
        assert_eq!(downloads.loaded_cells.len(), 4);
        downloads.animated = true;
        assert!(downloads.reverse(&gfx)? && downloads.closing());
        assert!(downloads.reverse(&gfx)? && !downloads.closing());
        drop(downloads);
        let result: Result<()> = [FolderView::Grid, FolderView::Fan]
            .into_iter()
            .try_for_each(|view| {
                let stack = FolderStackView::show(
                    &gfx,
                    folder.to_string_lossy().into_owned(),
                    view,
                    FolderSort::Name,
                    &placement,
                )?;
                assert_eq!(stack.entries.len(), 3);
                assert!(unsafe { IsWindowVisible(stack.hwnd) }.as_bool(), "{view:?}");
                Ok(())
            });
        let _ = std::fs::remove_dir_all(&folder);
        result
    }

    #[test]
    fn stack_window_is_interactive_and_not_click_through() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        };
        let hwnd = create_window()?;
        // SAFETY: Read-only style check followed by destroying our test window.
        let ex_style = unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let _ = DestroyWindow(hwnd);
            style
        };
        assert_ne!(ex_style & WS_EX_NOREDIRECTIONBITMAP.0, 0);
        assert_eq!(
            ex_style & windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE.0,
            0
        );
        assert_eq!(ex_style & WS_EX_LAYERED.0, 0);
        assert_eq!(ex_style & WS_EX_TRANSPARENT.0, 0);
        Ok(())
    }

    #[test]
    fn stale_press_cancel_preserves_clicks_under_uipi_and_inside_popup() {
        let uipi_press = Some(Pressed {
            target: HitTarget::Item(0),
            at: POINT { x: 10, y: 10 },
            async_observable: false,
        });
        assert!(!should_cancel_stale_press(uipi_press, true, false));
        assert!(!should_cancel_stale_press(uipi_press, false, false));

        let observable_press = Some(Pressed {
            target: HitTarget::Item(0),
            at: POINT { x: 10, y: 10 },
            async_observable: true,
        });
        assert!(!should_cancel_stale_press(observable_press, true, false));
        assert!(!should_cancel_stale_press(observable_press, false, true));
        assert!(should_cancel_stale_press(observable_press, false, false));
        assert!(!should_cancel_stale_press(None, false, false));
    }
}
