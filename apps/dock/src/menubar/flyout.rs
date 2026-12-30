//! Native status menus live on the same Composition target as their bar.
//! A display owns its geometry, input capture and transient subscriptions.
mod audio;
mod backlight;
mod bluetooth;
mod calendar;
mod center;
mod devices;
mod display;
mod display_page;
mod frame;
mod inbox;
mod input;
pub(super) use input::BarTrayDrag;
mod focus;
mod native;
mod network;
mod network_page;
mod pages;
mod render;
mod search;
mod sound;
#[cfg(test)]
mod tests;
mod tray_page;
mod wifi;

use super::{AccessorySnapshot, Action, Island, Look, MediaControl, MenuBar};
use crate::gfx::{Gfx, menu_canvas::Texture};
use anyhow::Result;
use frame::{Frame, Hit, Interaction, Palette};
use native::{Bus, Change, Fault, Source};
use std::{sync::Arc, time::Instant};
use windows::{
    UI::Composition::{ContainerVisual, SpriteVisual},
    Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture},
        WindowsAndMessaging::{
            GetForegroundWindow, KillTimer, SPI_GETHIGHCONTRAST,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
};

pub(super) const MIC_CHANGED: u32 = super::WM_APP + 76;
pub(super) const CHANGED: u32 = super::WM_APP + 74;
pub(super) const HOVER: usize = 16;
pub(super) const REFRESH: usize = 17;
pub(super) const FOCUS_LOST: u32 = super::WM_APP + 75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Network,
    Details,
    Vpn,
    Bluetooth,
    Sound,
    Focus,
    Center,
    Display,
    Power,
    Privacy,
    Input,
    Calendar,
    Notifications,
    Search,
    Tray,
    Accessories,
}
impl Page {
    fn from_button(action: Action) -> Option<Self> {
        match action {
            Action::Search => Some(Self::Search),
            Action::QuickSettings => Some(Self::Center),
            Action::Network => Some(Self::Network),
            Action::Bluetooth => Some(Self::Bluetooth),
            Action::Sound => Some(Self::Sound),
            Action::Display => Some(Self::Display),
            Action::HiddenIcons => Some(Self::Tray),
            Action::Clock => Some(Self::Calendar),
            Action::Notifications => Some(Self::Notifications),
            Action::Microphone | Action::Camera => Some(Self::Privacy),
            Action::InputLanguage => Some(Self::Input),
            Action::Accessory(_) => Some(Self::Accessories),
            Action::Power => Some(Self::Power),
            _ => None,
        }
    }
    fn sources(self) -> &'static [Source] {
        match self {
            Self::Network => &[Source::Network, Source::Wifi],
            Self::Details | Self::Vpn => &[Source::Network],
            Self::Bluetooth => &[Source::Bluetooth],
            Self::Focus => &[Source::Focus],
            Self::Sound => &[Source::Audio],
            Self::Center => &[
                Source::Wifi,
                Source::Bluetooth,
                Source::Network,
                Source::Display,
                Source::Focus,
            ],
            Self::Search => &[Source::Search],
            Self::Tray => &[],
            Self::Calendar => &[Source::Calendar],
            Self::Notifications => &[Source::Inbox, Source::Focus],
            Self::Display => &[Source::Display],
            Self::Power => &[Source::Power],
            Self::Privacy => &[Source::Privacy, Source::Audio],
            Self::Input => &[Source::Input],
            Self::Accessories => &[Source::Bluetooth],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Slider {
    Master,
    Input(String),
    Session(Vec<String>),
    Brightness(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Launch(muelle_search::QuickMatch),
    MoreSearch,
    ClearSearch,
    Calculate(String),
    TaskView,
    Widgets,
    Tray(u64),
    SyncOverflow,
    TrayTools,
    Arrange(crate::tray::Arrange),
    Date(calendar::Navigate),
    Group(String),
    NoticeApp(String),
    Back,
    Push(Page),
    Refresh,
    Open(&'static str),
    Change(Change),
    Slide(Slider),
    Confirm(display::Change),
    Cancel,
    Display(String),
    Mute,
    Media(MediaControl),
    Mixer,
    EditControls,
    OtherNetworks,
    Known,
    Nearby,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Motion {
    Open,
    Switch,
    Detail,
    Still,
}

pub(super) struct Flyout {
    owner: Action,
    layout: super::layout::Layout,
    page: Page,
    stack: Vec<(Page, f32)>,
    count: u32,
    query: search::Query,
    collapsed: Vec<Action>,
    tray_tools: bool,
    tray_context: Option<tray_page::ContextMenu>,
    open_group: Option<String>,
    pending: Option<Change>,
    feedback: Option<Fault>,
    confirm: Option<display::Change>,
    display_id: Option<String>,
    mixer: bool,
    known: bool,
    other_networks: bool,
    bus: Bus,
    accessories: Arc<AccessorySnapshot>,
    frame: Frame,
    ui: Interaction,
    pressed: Option<Hit>,
    drag: Option<Hit>,
    x: f32,
    y: f32,
    scale: f32,
    high_contrast: bool,
    motion: Motion,
    texture: Texture,
    sprite: Option<SpriteVisual>,
    thumb: Option<render::Thumb>,
    group: Option<ContainerVisual>,
    tile_layer: Option<ContainerVisual>,
    switch_to: Option<(Action, Instant)>,
    /// Opening from the volume wheel neither takes focus nor pins the popup.
    transient: bool,
    foreground: isize,
}

pub(super) fn contrast_color() -> Option<[u8; 3]> {
    use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColor};
    let mut value = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI_GETHIGHCONTRAST writes the sized stack structure only.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            value.cbSize,
            Some((&raw mut value).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
        .is_ok()
            && value.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
    .then(|| {
        let c = unsafe { GetSysColor(COLOR_WINDOW) };
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    })
}

impl Flyout {
    fn new(hwnd: isize, owner: Action, page: Page, accessories: Arc<AccessorySnapshot>) -> Self {
        Self {
            owner,
            layout: super::layout::Layout::default(),
            page,
            count: 0,
            query: search::Query::default(),
            collapsed: Vec::new(),
            tray_tools: false,
            tray_context: None,
            open_group: None,
            stack: Vec::new(),
            pending: None,
            feedback: None,
            confirm: None,
            display_id: None,
            mixer: false,
            known: false,
            other_networks: false,
            bus: Bus::new(hwnd),
            accessories,
            frame: Frame::new(320., false, Palette::new(false, false)),
            ui: Interaction::default(),
            pressed: None,
            drag: None,
            x: 0.,
            y: 0.,
            scale: 1.,
            high_contrast: false,
            motion: Motion::Open,
            texture: Texture::default(),
            sprite: None,
            thumb: None,
            group: None,
            tile_layer: None,
            switch_to: None,
            transient: false,
            foreground: unsafe { GetForegroundWindow().0 as isize },
        }
    }
    pub(in crate::menubar) fn set_collapsed(&mut self, actions: &[Action]) {
        if matches!(self.owner, Action::HiddenIcons | Action::QuickSettings) {
            self.collapsed.clear();
            self.collapsed.extend_from_slice(actions);
        }
    }
    fn detail(&self, source: Source) -> bool {
        match source {
            Source::Wifi => self.page == Page::Network,
            Source::Bluetooth => self.page != Page::Center,
            Source::Audio => self.mixer,
            _ => true,
        }
    }
    fn refresh(&mut self) {
        for &source in self.page.sources() {
            if self.page == Page::Center {
                let need = match source {
                    Source::Network => self.layout.has_module("wifi"),
                    Source::Wifi => {
                        self.layout.has_module("wifi") || self.layout.has_module("airplane")
                    }
                    Source::Bluetooth => self.layout.has_module("bluetooth"),
                    Source::Display => self.layout.has_module("display"),
                    Source::Focus => self.layout.has_module("focus"),
                    _ => true,
                };
                if !need {
                    continue;
                }
            }
            if source == Source::Calendar && !self.bus.dates.lunar && !self.bus.dates.world {
                continue;
            }
            self.bus.read(source, self.detail(source));
        }
    }
    fn input_refresh_interval(&self) -> u32 {
        if !self.page.sources().contains(&Source::Audio) {
            return 0;
        }
        if self
            .bus
            .data
            .audio
            .as_ref()
            .is_some_and(|data| data.poll_input)
        {
            return 750;
        }
        if self.page == Page::Sound && self.mixer {
            1600
        } else {
            0
        }
    }

    fn arm_refresh(&self, hwnd: windows::Win32::Foundation::HWND) {
        use windows::Win32::UI::WindowsAndMessaging::SetTimer;
        let interval = match self.page {
            Page::Focus => 5000,
            Page::Sound | Page::Privacy => self.input_refresh_interval(),
            Page::Notifications
                if matches!(self.bus.data.inbox, Some(inbox::Inbox::Allowed(_))) =>
            {
                2000
            }
            _ => 0,
        };
        // Inputs normally use endpoint notifications. A visible page only
        // needs the timer if its driver declined to register a callback.
        unsafe {
            let _ = KillTimer(Some(hwnd), REFRESH);
            if interval > 0 {
                SetTimer(Some(hwnd), REFRESH, interval, None);
            }
        }
    }
    fn preview(&self, key: &Slider, value: u8) -> u8 {
        self.ui
            .slide
            .as_ref()
            .filter(|(k, _)| k == key)
            .map_or(value, |(_, v)| *v)
    }
    fn go(&mut self, page: Page, scroll: f32) {
        if self.page == Page::Notifications && page != self.page {
            self.bus.data.inbox = None;
            self.open_group = None;
        }
        self.tray_context = None;
        self.tray_tools = false;
        self.page = page;
        self.frame.scroll = scroll;
        self.ui = Interaction::default();
        self.pressed = None;
        self.feedback = None;
        self.confirm = None;
        self.motion = Motion::Detail;
        self.refresh();
    }
    fn update(&mut self) -> bool {
        let updates = self.bus.drain();
        for (_, op, error) in &updates {
            if op.is_some() && *op == self.pending {
                self.feedback = *error;
                self.pending = None;
                if self.drag.is_none() {
                    self.ui.slide = None;
                }
            }
        }
        !updates.is_empty()
    }
}

impl MenuBar {
    pub(super) fn status_uses_labels(&self, clock: bool, input: bool) -> bool {
        self.flyout.as_ref().is_some_and(|f|
            (input && f.page == Page::Input) || (clock && f.page == Page::Calendar))
    }

    pub(super) fn status_focus(&self) -> Option<usize> {
        self.flyout.as_ref().and_then(|f| f.ui.focus)
    }

    pub(super) fn status_high_contrast(&self) -> bool {
        self.flyout.as_ref().is_some_and(|p| p.high_contrast)
    }
    pub(crate) fn display_scale(&self) -> f32 {
        self.scale.max(0.5)
    }
    fn menu_snapshot(&self) -> Arc<AccessorySnapshot> {
        self.accessories.as_ref().map_or_else(
            || {
                Arc::new(AccessorySnapshot {
                    state: if self.accessories_enabled {
                        muelle_shell::accessories::State::Unavailable
                    } else {
                        muelle_shell::accessories::State::Ready
                    },
                    ..AccessorySnapshot::default()
                })
            },
            crate::accessories::Monitor::snapshot,
        )
    }
    fn status_redraw(&mut self, gfx: &Gfx) -> Result<()> {
        if self.panel != Some(Island::Status) || self.panel_exit.is_some() {
            return Ok(());
        }
        let Some(look) = self.look.clone() else {
            return Ok(());
        };
        self.build(gfx, &look)
    }
    fn status_commit(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(mut look) = self.look.clone() {
            look.held = self.held;
            look.panel = self.panel;
            if self.look.as_ref() == Some(&look) {
                self.build(gfx, &look)
            } else {
                self.apply_look(gfx, look)
            }
        } else {
            self.refresh(gfx)
        }
    }
    pub(super) fn drop_status(&mut self) {
        self.status_pressed = None;
        self.bar_tray_drag = None;
        if let Some(popup) = self.flyout.take() {
            if self.held == Some(popup.owner) {
                self.held = None;
            }
            // SAFETY: only release timers/capture owned by this bar.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), HOVER);
                let _ = KillTimer(Some(self.hwnd), REFRESH);
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
            }
            self.keyboard = None;
        }
    }
    pub(super) fn detach_status(&mut self) {
        self.drop_status();
        if self.panel == Some(Island::Status) {
            self.panel = None;
            self.panel_visual = None;
            self.panel_span = super::Span::default();
        }
    }
    pub(crate) fn status_shortcut(
        &mut self,
        gfx: &Gfx,
        op: crate::app::panels::Operation,
        tray: bool,
    ) -> Result<bool> {
        use crate::app::panels::Operation;
        let matches_panel = |action| {
            if tray {
                action == Action::HiddenIcons
            } else {
                matches!(action, Action::Accessory(_))
            }
        };
        let ours = self.flyout.as_ref().is_some_and(|f| matches_panel(f.owner));
        if op == Operation::Visible {
            return Ok(self.visible
                && ours
                && self.panel_visual.is_some()
                && self
                    .flyout
                    .as_ref()
                    .is_some_and(|p| p.frame.h > 0. && !p.frame.hits.is_empty()));
        }
        if !self.visible
            || self.keyboard.is_some()
            || self.holds_notice()
            || self.panel.is_some() && !ours
        {
            return Ok(false);
        }
        let active = ours && self.panel_exit.is_none();
        if op.desired(active) == active {
            return Ok(true);
        }
        if active {
            self.dismiss_island(gfx)?;
            return Ok(true);
        }
        let Some(&(_, _, action)) = self.zones.iter().find(|zone| matches_panel(zone.2)) else {
            return Ok(false);
        };
        self.show_status(gfx, action, false)
    }

    pub(super) fn show_status(
        &mut self,
        gfx: &Gfx,
        action: Action,
        explicit: bool,
    ) -> Result<bool> {
        if action == Action::InputLanguage && !self.input_ready() {
            // The pending badge reserves its normal width but is inert.
            return Ok(true);
        }
        let Some(page) = Page::from_button(action) else {
            return Ok(false);
        };
        if self.holds_notice() {
            return Ok(true);
        }
        if self.panel_exit.is_none() && self.flyout.as_ref().is_some_and(|p| p.owner == action) {
            if explicit && self.flyout.as_ref().is_some_and(|p| !p.transient) {
                self.dismiss_island(gfx)?;
            } else if explicit {
                if let Some(p) = &mut self.flyout {
                    p.transient = false;
                }
                self.focus_status();
            }
            return Ok(true);
        }
        let take_focus = explicit || self.keyboard.is_some();
        let switching = self.panel.is_some();
        self.cancel_island_hover();
        self.cancel_panel_close();
        self.cancel_progress();
        self.release_volume(None)?;
        if let Some(tip) = &mut self.status_tip {
            tip.cover(None, 0, String::new);
        }
        let mut popup = Flyout::new(
            if self.visible {
                self.hwnd.0 as isize
            } else {
                0
            },
            action,
            page,
            self.menu_snapshot(),
        );
        if page == Page::Accessories
            && let Some(monitor) = &self.accessories
        {
            monitor.refresh_power();
        }
        popup.layout = self.widgets.layout;
        popup.bus.accessories = Some(popup.accessories.clone());
        popup.bus.dates.lunar = popup.layout.lunar;
        popup.bus.dates.world = popup.layout.world;
        popup.count = self.notifications.count;
        popup.transient = !take_focus && action == Action::Sound;
        if switching {
            popup.motion = Motion::Switch;
        }
        if let Some(old) = self.flyout.take() {
            popup.foreground = old.foreground;
            popup.bus.input = old.bus.input;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), HOVER);
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
            }
        }
        if self.visible && popup.bus.input.is_none() {
            // Resolve the user's typing window before borrowing focus.
            popup.bus.input = muelle_shell::keyboard::Context::current();
        }
        if page == Page::Tray
            && let Some(tray) = &self.tray
        {
            tray.refresh();
        }
        popup.refresh();
        self.flyout = Some(Box::new(popup));
        self.held = Some(action);
        self.panel = Some(Island::Status);
        self.status_pressed = None;
        self.bar_tray_drag = None;
        self.status_commit(gfx)?;
        if self.flyout.is_none() {
            return Ok(true);
        }
        if take_focus {
            self.focus_status();
        }
        if self.visible
            && let Some(f) = &self.flyout
        {
            f.arm_refresh(self.hwnd);
        }
        Ok(true)
    }
    pub(super) fn tray_action_failed(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(f) = &mut self.flyout
            && f.page == Page::Tray
            && self.panel_exit.is_none()
        {
            f.tray_context = None;
            f.feedback = Some(Fault::Temporary);
            self.status_repaint(gfx, true)?;
        }
        Ok(())
    }
    pub fn status_menu_context(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if let Some(f) = &mut self.flyout
            && f.page == Page::Tray
            && self.panel_exit.is_none()
            && let Some(Command::Tray(id)) = f.at(x, y).map(|i| &f.frame.hits[i].command)
            && let Some(tray) = &self.tray
        {
            if f.ui.tray_drag.is_some() {
                return self.release_status(gfx, None);
            }
            let id = *id;
            if f.begin_tray_menu(self.hwnd).is_err() || !tray.invoke(id, true) {
                self.tray_action_failed(gfx)?;
            }
            return Ok(true);
        }
        // The regular click keeps the device list. Right-click opens the per-app mixer.
        if self.status_at(x, y) == Some(Action::Sound) && self.flyout.is_none() {
            self.open_volume_panel(gfx)?;
            return Ok(true);
        }
        if let Some(a) = self.status_at(x, y)
            && Page::from_button(a).is_some()
        {
            return self.show_status(gfx, a, true);
        }
        Ok(false)
    }
    fn status_at(&self, x: f32, y: f32) -> Option<Action> {
        self.raw_status_at(x, y)
            .filter(|a| *a != Action::InputLanguage || self.input_ready())
    }
    fn raw_status_at(&self, x: f32, y: f32) -> Option<Action> {
        if y < 0. || y >= (self.bounds.bottom - self.bounds.top) as f32 {
            return None;
        }
        self.zones
            .iter()
            .find(|(l, r, _)| x >= *l && x < *r)
            .map(|(_, _, a)| *a)
    }
    pub fn status_event(&mut self, gfx: &Gfx, event: super::StatusEvent) -> Result<()> {
        use super::StatusEvent;
        if self.panel != Some(Island::Status) || self.panel_exit.is_some() {
            return Ok(());
        }
        let Some(f) = &mut self.flyout else {
            return Ok(());
        };
        match event {
            StatusEvent::Changed => {
                let choosing = matches!(f.pending, Some(Change::Input(..)));
                if f.update() {
                    if (f.page == Page::Notifications || f.page.sources().contains(&Source::Audio))
                        && self.visible
                    {
                        f.arm_refresh(self.hwnd);
                    }
                    if choosing && f.pending.is_none() {
                        // A choice on a mirror also invalidates the primary,
                        // even with the periodic label timer disabled.
                        self.input_feed.notify();
                    }
                    if choosing && f.pending.is_none() && f.feedback.is_none() {
                        self.dismiss_island(gfx)?;
                        self.refresh(gfx)?;
                    } else {
                        self.status_repaint(gfx, true)?;
                    }
                }
            }
            StatusEvent::Hover => {
                let Some((action, when)) = f.switch_to else {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), HOVER);
                    }
                    return Ok(());
                };
                if Instant::now() >= when {
                    f.switch_to = None;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), HOVER);
                    }
                    let mut point = windows::Win32::Foundation::POINT::default();
                    unsafe {
                        windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point)?;
                    }
                    if self.status_at(
                        (point.x - self.bounds.left) as f32,
                        (point.y - self.bounds.top) as f32,
                    ) == Some(action)
                    {
                        self.show_status(gfx, action, false)?;
                    }
                }
            }
            StatusEvent::Microphone => {
                if self.visible && f.page.sources().contains(&Source::Audio) {
                    // Lane coalesces bursts, including callbacks during a read.
                    f.bus.read(Source::Audio, f.detail(Source::Audio));
                }
            }
            StatusEvent::Refresh => {
                if self.visible
                    && f.input_refresh_interval() != 0
                    && f.drag.is_none()
                    && !f.bus.loading(Source::Audio)
                    && !f.bus.busy(Source::Audio)
                {
                    f.bus.read(Source::Audio, f.detail(Source::Audio));
                }
                if f.page == Page::Focus
                    && !f.bus.loading(Source::Focus)
                    && !f.bus.busy(Source::Focus)
                {
                    f.bus.read(Source::Focus, false);
                }
                if f.page == Page::Notifications && !f.bus.loading(Source::Inbox) {
                    f.bus.read(Source::Inbox, true);
                }
            }
            StatusEvent::Blur => self.music_focus_lost(gfx)?,
            StatusEvent::Char(unit) => self.status_char(gfx, unit)?,
            StatusEvent::Key(key) => self.status_key(gfx, key)?,
        }
        Ok(())
    }
    fn status_source(&mut self, source: Source) {
        if let Some(f) = &mut self.flyout
            && f.page.sources().contains(&source)
        {
            f.bus.read(source, f.detail(source));
        }
        for mirror in &mut self.mirrors {
            mirror.status_source(source);
        }
    }
    pub(super) fn status_audio(&mut self, gfx: &Gfx, route: bool) -> Result<()> {
        if route {
            self.status_source(Source::Audio);
        }
        self.each_bar(|bar| {
            if let Some(p) = &bar.flyout
                && matches!(p.page, Page::Sound | Page::Center)
                && p.drag.is_none()
            {
                bar.status_repaint(gfx, true)?;
            }
            Ok(())
        })
    }
    pub(super) fn status_clock(&mut self, gfx: &Gfx) -> Result<()> {
        self.each_bar(|bar| {
            if let Some(f) = &mut bar.flyout
                && f.page == Page::Calendar
            {
                f.refresh();
                bar.status_repaint(gfx, true)?;
            }
            Ok(())
        })
    }
    pub(super) fn status_inbox(&mut self, gfx: &Gfx, count: u32) -> Result<()> {
        self.each_bar(|bar| {
            if let Some(f) = &mut bar.flyout {
                f.count = count;
                if f.page == Page::Notifications {
                    f.bus.read(Source::Inbox, true);
                }
                if f.page == Page::Calendar {
                    bar.status_repaint(gfx, true)?;
                }
            }
            Ok(())
        })
    }
    pub(super) fn status_power(&mut self) {
        self.status_source(Source::Power);
    }
    pub(super) fn status_privacy(&mut self) {
        self.status_source(Source::Privacy);
    }
    pub(super) fn status_network(&mut self) {
        self.status_source(Source::Network);
        self.status_source(Source::Wifi);
    }
    pub(super) fn status_bluetooth(&mut self) {
        self.status_source(Source::Bluetooth);
    }
    pub(super) fn status_accessories(&mut self, gfx: &Gfx) -> Result<()> {
        if self.flyout.is_none() && self.mirrors.iter().all(|bar| bar.flyout.is_none()) {
            return Ok(());
        }
        let latest = self.menu_snapshot();
        self.each_bar(|bar| {
            if let Some(p) = &mut bar.flyout
                && p.accessories != latest
            {
                let bluetooth_changed =
                    p.accessories.state != latest.state || p.accessories.paired != latest.paired;
                p.accessories = latest.clone();
                p.bus.accessories = Some(latest.clone());
                if bluetooth_changed && matches!(p.page, Page::Bluetooth | Page::Accessories) {
                    p.bus.read(Source::Bluetooth, true);
                }
                bar.status_repaint(gfx, true)?;
            }
            Ok(())
        })
    }
}
