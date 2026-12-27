//! Lifecycle, zero-idle sampling, and menu actions for the Dock System
//! Monitor Card (issue #314).
//!
//! Sampling runs only while `config.dock_monitor` is enabled and the card is
//! actually on screen. Hiding the Dock, locking the session, or entering
//! fullscreen drops the `Sampler` and kills the timer for 0 % idle cost.

use anyhow::Result;
use muelle_config::DockWidget;
use muelle_core::frame::DockEdge;
use muelle_shell::monitor::{Reading, Sampler};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

use crate::{
    dock_monitor::{MonitorFace, MonitorModel},
    menu,
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

use super::{
    App, DOCK_MONITOR_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside,
};

const CMD_TASK_MANAGER: u32 = 1;
const CMD_SETTINGS: u32 = 2;
const CMD_HIDE: u32 = 3;

/// Short delay before the second sample so CPU % and network throughput appear
/// promptly after the card opens (matches the menu bar's monitor).
const FIRST_SAMPLE_MS: u32 = 500;
/// Regular sampling cadence while visible on screen.
const SAMPLE_EVERY_MS: u32 = 2_000;

#[derive(Default)]
pub(super) struct State {
    pub(super) card: Option<Card>,
    pub(super) hovering: bool,
    sampler: Option<Sampler>,
    model: MonitorModel,
    last: Option<(Reading, muelle_config::Language)>,
    revision: u64,
    timer_armed: bool,
}

impl App {
    pub(super) fn dock_monitor_holds_open(&self) -> bool {
        self.dock_monitor.hovering
    }

    pub(super) fn sync_dock_monitor(&mut self) {
        self.sync_main_monitor();
        self.sync_mirror_card(DockWidget::Monitor);
        if self.dock_monitor.card.is_none() {
            if self.mirrors_show(DockWidget::Monitor) {
                let before = self.dock_monitor.revision;
                self.start_monitor_sampler();
                if self.dock_monitor.revision != before {
                    self.sync_mirror_card(DockWidget::Monitor);
                }
            } else {
                self.release_monitor_sampler();
            }
        }
    }

    pub(super) fn dock_monitor_model(&self) -> (u64, &MonitorModel) {
        (self.dock_monitor.revision, &self.dock_monitor.model)
    }

    fn update_monitor_model(&mut self, reading: Reading) -> bool {
        let language = strings::language();
        if self.dock_monitor.last == Some((reading, language)) {
            return false;
        }
        self.dock_monitor.last = Some((reading, language));
        let next = MonitorModel::from_reading(reading, language);
        if self.dock_monitor.model == next {
            return false;
        }
        self.dock_monitor.model = next;
        self.dock_monitor.revision = self.dock_monitor.revision.wrapping_add(1);
        true
    }

    /// Only the Dock owns a timer when the menu bar is disabled.
    fn start_monitor_sampler(&mut self) {
        if let Some(bar) = &mut self.menubar {
            let reading = bar.share_monitor(true);
            self.stop_local_monitor();
            self.update_monitor_model(reading);
            return;
        }
        if self.dock_monitor.sampler.is_some() {
            if let Some((reading, _)) = self.dock_monitor.last {
                self.update_monitor_model(reading);
            }
            return;
        }
        let mut sampler = Sampler::default();
        self.update_monitor_model(sampler.sample());
        self.dock_monitor.sampler = Some(sampler);
        self.dock_monitor.timer_armed = true;
        // SAFETY: Our own window, on its owning UI thread.
        unsafe {
            SetTimer(Some(self.input), DOCK_MONITOR_TIMER, FIRST_SAMPLE_MS, None);
        }
    }

    fn sync_main_monitor(&mut self) {
        let shown = self.config.dock_system_monitor && self.cards_allowed();
        let Some(stage) = self.stage.as_ref().filter(|_| shown) else {
            self.suspend_dock_monitor();
            return;
        };
        let Some(placement) = stage.places.get(DockWidget::Monitor) else {
            self.suspend_dock_monitor();
            return;
        };

        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: self.dock_monitor.revision,
            language: strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: muelle_config::WeatherStyle::Glass,
        };
        if key.visible_bounds().is_none() {
            self.suspend_dock_monitor();
            return;
        }

        // Start sampling only once we know the card will be visible on screen.
        self.start_monitor_sampler();

        let key = Key {
            revision: self.dock_monitor.revision,
            ..key
        };

        if let Some(card) = &mut self.dock_monitor.card
            && card.key.same_surface(key)
        {
            if let Err(error) = card.reposition(key) {
                self.suspend_dock_monitor();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("posición monitor del dock: {error:#}"));
            }
            return;
        }

        let face = MonitorFace(&self.dock_monitor.model);
        let result = match &mut self.dock_monitor.card {
            Some(card) => card.update(&self.gfx, key, &face),
            None => {
                Card::new(&self.gfx, key, &face).map(|card| self.dock_monitor.card = Some(card))
            }
        };
        if let Err(error) = result {
            self.suspend_dock_monitor();
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta monitor del dock: {error:#}"));
            return;
        }
        self.queue_weather_graphics_trim();
    }

    fn monitor_card_visible(&self) -> bool {
        self.config.dock_system_monitor
            && self.cards_awake()
            && (self.dock_monitor.card.is_some() || self.mirrors_show(DockWidget::Monitor))
    }

    pub(super) fn shared_monitor_tick(&mut self) {
        if !self.monitor_card_visible() {
            self.release_monitor_sampler();
            return;
        }
        if let Some(bar) = &mut self.menubar {
            let reading = bar.share_monitor(true);
            if self.update_monitor_model(reading) {
                self.sync_dock_monitor();
            }
        }
    }

    pub(super) fn dock_monitor_tick(&mut self) -> Result<()> {
        // WM_TIMER can already have been posted when the owner changed.
        if self.menubar.is_some() || !self.monitor_card_visible() {
            self.stop_local_monitor();
            return Ok(());
        }
        let Some(sampler) = &mut self.dock_monitor.sampler else {
            return Ok(());
        };
        let reading = sampler.sample();
        // SAFETY: Our own window, on its owning UI thread.
        unsafe {
            SetTimer(Some(self.input), DOCK_MONITOR_TIMER, SAMPLE_EVERY_MS, None);
        }
        if self.update_monitor_model(reading) {
            self.sync_dock_monitor();
        }
        Ok(())
    }

    fn stop_local_monitor(&mut self) {
        self.dock_monitor.sampler = None;
        if std::mem::take(&mut self.dock_monitor.timer_armed) {
            // SAFETY: Our own window, on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(self.input), DOCK_MONITOR_TIMER);
            }
        }
    }

    fn release_monitor_sampler(&mut self) {
        self.stop_local_monitor();
        if let Some(bar) = &mut self.menubar {
            bar.share_monitor(false);
        }
    }

    pub(super) fn suspend_dock_monitor(&mut self) {
        let released = self.dock_monitor.card.take().is_some();
        if !self.mirrors_show(DockWidget::Monitor) {
            self.release_monitor_sampler();
        }
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Monitor);
        if released {
            self.queue_weather_graphics_trim();
        }
        if std::mem::take(&mut self.dock_monitor.hovering) && self.config.hides_automatically() {
            // SAFETY: Our own window, on its owning UI thread.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_monitor_after_menu(&mut self, pointer: HWND) {
        self.dock_monitor.hovering = self
            .dock_monitor
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_monitor_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_monitor.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    pub(super) fn dock_monitor_card_event(&mut self, event: usize) -> Result<Option<Outside>> {
        if event == event::WHEEL_UP || event == event::WHEEL_DOWN {
            return Ok(None);
        }
        if event <= event::ENTER {
            self.dock_monitor.hovering = event == event::ENTER;
            self.card_hover(event == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        if event == event::CLICK {
            return Ok(Some(Outside::Open("taskmgr.exe".into())));
        }
        let Some(card) = self.site_card(DockWidget::Monitor) else {
            return Ok(None);
        };
        let r = card.key.placement.bounds;
        let edge = self
            .site_stage()
            .map_or(DockEdge::Bottom, |stage| stage.frame.edge);
        let (anchor, placement) = match edge {
            DockEdge::Bottom => (
                POINT {
                    x: (r.left + r.right) / 2,
                    y: r.top,
                },
                menu::Placement::Above,
            ),
            DockEdge::Left => (
                POINT {
                    x: r.right,
                    y: (r.top + r.bottom) / 2,
                },
                menu::Placement::Right,
            ),
            DockEdge::Right => (
                POINT {
                    x: r.left,
                    y: (r.top + r.bottom) / 2,
                },
                menu::Placement::Left,
            ),
        };
        let text = strings::text();
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Monitor,
            items: vec![
                MenuItem::Header(self.dock_monitor.model.summary_header()),
                MenuItem::Separator,
                MenuItem::action(CMD_TASK_MANAGER, text.task_manager),
                MenuItem::action(CMD_SETTINGS, text.settings),
                MenuItem::Separator,
                MenuItem::action(CMD_HIDE, text.remove_from_dock),
            ],
            anchor,
            placement,
            look: card.key.look,
        })))
    }

    pub(super) fn dock_monitor_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        Ok(match command {
            CMD_TASK_MANAGER => Some(Outside::Open("taskmgr.exe".into())),
            CMD_SETTINGS => Some(Outside::OpenSettings {
                page: SettingsPage::Any,
                point,
            }),
            CMD_HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockSystemMonitor".to_owned(), false.into())]),
                )?;
                self.config.dock_system_monitor = false;
                self.suspend_dock_monitor();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }
}
