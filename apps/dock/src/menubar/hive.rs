//! Codex taskbar companion. The island owns hit-testing and dismissal; only
//! the tiny scene and an open board change when the worker publishes.
mod art;
mod director;
mod life;
mod links;
mod model;
mod panel;
mod stage;
mod tail;
mod watch;

#[cfg(test)]
mod tests;

use super::{
    Island, IslandAction, IslandGeometry, IslandHit, Look, MenuBar, PANEL_GAP, PANEL_RADIUS, Span,
    island::{panel_span, popup_surface},
    render::animate_island_enter,
};
use crate::gfx::Gfx;
use anyhow::Result;
use art::Art;
use director::Director;
use life::Life;
use model::Snapshot;
use muelle_shell::system;
use panel::{Board, Hit};
use stage::Stage;
use std::sync::Arc;
use watch::{Command, Feed, Open};
use windows::{UI::Composition::VisualCollection, Win32::Foundation::HWND};
use windows_numerics::{Vector2, Vector3};

pub(super) const HEIGHT: f32 = panel::HEIGHT;
pub(super) const ROOM_TIMER: usize = 0x4849;
#[derive(Default)]
pub(super) struct Hive {
    feed: Option<Feed>,
    visible: Option<watch::Visible>,
    pub(super) span: Span,
    art: Option<Art>,
    stage: Option<Stage>,
    director: Director,
    board: Option<Board>,
    room: Life,
    opened: Option<Open>,
    motion: bool,
    last_wake: i64,
    logged: bool,
}
impl Hive {
    fn unmount(&mut self) {
        if let Some(mut board) = self.board.take() {
            board.suspend();
            self.room = std::mem::take(&mut board.life);
        }
        self.opened = None;
    }
    pub(super) fn share(&mut self, primary: &Self) {
        self.feed.clone_from(&primary.feed);
    }

    pub(super) fn configure(&mut self, hwnd: HWND, primary: bool, enabled: bool) {
        if !enabled {
            *self = Self::default();
            return;
        }
        if primary && self.feed.is_none() {
            self.feed = Feed::start(hwnd.0 as isize)
        }
    }
    pub(super) fn visible(&mut self, shown: bool) {
        if !shown || self.stage.is_none() || self.span.width() <= 0. {
            self.visible = None;
        } else if self.visible.is_none() {
            self.visible = self.feed.as_ref().map(Feed::show);
        }
        if let Some(stage) = &self.stage {
            let _ = stage.root.SetIsVisible(shown);
        }
        if let Some(board) = &mut self.board {
            board.schedule(self.visible.is_some(), self.motion);
        }
    }
    fn sync(&mut self, gfx: &Gfx, s: Arc<Snapshot>, force: bool) -> Result<()> {
        let (Some(art), Some(stage)) = (&mut self.art, &mut self.stage) else {
            return Ok(());
        };
        let now = chrono::Utc::now().timestamp_millis();
        let frame = self.director.frame(&s, now, self.motion);
        stage.update(gfx, art, frame)?;
        if !self.logged && s.online && self.span.width() > 0. {
            muelle_shell::log::line(&format!(
                "Codex hive: connected, {} tasks, {} members, {}px, motion={}",
                s.choices.len(),
                s.members.len(),
                self.span.width(),
                self.motion
            ));
            self.logged = true;
        }
        let deadline = self.director.deadline();
        if deadline > now
            && deadline != self.last_wake
            && let Some(feed) = &self.feed
        {
            self.last_wake = deadline;
            feed.wake_at(deadline);
        }
        if let Some(board) = &mut self.board {
            if let Some(feed) = &self.feed {
                let (prefs, failed) = feed.preferences();
                board.refresh_prefs(prefs, failed);
            }
            board.update(gfx, art, s, force, now / 1000)?;
            board.schedule(self.visible.is_some(), self.motion);
        }
        Ok(())
    }
}

/// Start next to the existing usage bubble. Never cover another control or
/// reserve a hit area for a capsule that does not fit.
fn placement(room: Span, mut used: [Span; 3], width: f32, gap: f32) -> Option<Span> {
    let anchor = used
        .iter()
        .find(|s| s.width() > 0.)
        .map_or(room.right, |s| s.left - gap);
    used.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut found = None;
    let mut best = f32::INFINITY;
    let mut start = room.left;
    for obstacle in used.into_iter().filter(|s| s.width() > 0.).chain([Span {
        left: room.right + gap,
        right: room.right + gap,
    }]) {
        let end = (obstacle.left - gap).min(room.right);
        if end - start >= width {
            let right = anchor.min(end).max(start + width);
            let d = (right - anchor).abs();
            if d < best {
                found = Some(Span {
                    left: right - width,
                    right,
                });
                best = d
            }
        }
        start = start.max(obstacle.right + gap);
    }
    found
}
impl MenuBar {
    pub fn dismiss_from_outside(&mut self, gfx: &Gfx) -> Result<()> {
        if self.hive_pinned() {
            return Ok(());
        }
        self.dismiss_island(gfx)
    }

    pub(super) fn hive_pinned(&self) -> bool {
        self.panel == Some(Island::Hive)
            && self
                .hive
                .board
                .as_ref()
                .is_some_and(|p| p.pinned || p.life.dragging())
    }

    pub(super) fn draw_hive(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        height: f32,
        room: Span,
    ) -> Result<()> {
        let h = &mut self.hive;
        h.span = Span::default();
        if look.panel != Some(Island::Hive) {
            h.unmount();
        }
        let Some(feed) = h.feed.clone() else {
            h.visible = None;
            return Ok(());
        };
        let px = |v: f32| (v * look.scale).round();
        let pill_height = px(23.).min(height - px(2.));
        if pill_height <= 0. {
            h.visible = None;
            h.unmount();
            return Ok(());
        }
        let pill_width = (pill_height * 140. / 23.).round();
        let used = [self.triggers_span, self.usage_span, self.shelf_span];
        let Some(span) = placement(room, used, pill_width, px(6.)) else {
            h.stage = None;
            h.visible = None;
            h.unmount();
            return Ok(());
        };
        h.span = span;
        if h.art.is_none() {
            h.art = Some(Art::load()?)
        }
        if h.stage.is_none() {
            h.stage = Some(Stage::new(gfx)?)
        }
        if let Some(stage) = &h.stage {
            stage.attach(
                layers,
                span.left,
                ((height - pill_height) / 2.).round(),
                pill_width,
                pill_height,
            )?;
        }
        let motion = look.widgets.layout.animations && system::animations_enabled();
        let stopped = h.motion && !motion;
        h.motion = motion;
        if stopped {
            if let Some(board) = &mut h.board {
                board.life.settle();
            } else {
                h.room.settle();
            }
        }
        self.island_hits.push(IslandHit {
            bounds: (span.left, 0., span.right, height),
            action: IslandAction::Toggle(Island::Hive),
        });
        h.visible(self.visible && (!self.auto_hide || self.revealed || self.hide_until.is_some()));
        let state = feed.snapshot();
        if look.panel != Some(Island::Hive) {
            return h.sync(gfx, state, false);
        }
        let available = look.panel_height();
        if available < 140. {
            h.unmount();
            return Ok(());
        }
        let scale = look
            .scale
            .min((width - px(12.)).max(1.) / panel::WIDTH)
            .min(px(available) / panel::HEIGHT);
        let w = (panel::WIDTH * scale).round();
        let ph = (panel::HEIGHT * scale).round();
        let mut bounds = panel_span(span, width, w);
        bounds.left = bounds
            .left
            .clamp(
                px(5.).min((width - w) / 2.),
                (width - w - px(5.)).max((width - w) / 2.),
            )
            .round();
        bounds.right = bounds.left + w;
        let top = height + px(PANEL_GAP);
        self.panel_span = bounds;
        let geometry = IslandGeometry::for_island_popup(bounds, top, look);
        let group = gfx.compositor.CreateContainerVisual()?;
        let content = popup_surface(
            gfx,
            look.island_popup_theme(),
            &group.Children()?,
            geometry,
            ph,
            px(PANEL_RADIUS),
        )?;
        if h.opened.is_none() {
            h.opened = Some(feed.open())
        }
        if h.board.is_none() {
            let (prefs, failed) = feed.preferences();
            h.room.prefs = prefs;
            h.board = Some(Board::new(
                gfx,
                h.art
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing hive art"))?,
                self.hwnd,
                std::mem::take(&mut h.room),
                failed,
            )?)
        }
        let mut changed = false;
        if let Some(board) = &mut h.board {
            changed = board.scale != scale;
            board.x = bounds.left;
            board.y = top;
            board.scale = scale;
            if let Ok(old) = board.root.Parent() {
                old.Children()?.Remove(&board.root)?
            }
            board.root.SetSize(Vector2::new(w, ph))?;
            board.root.SetOffset(Vector3::new(0., 0., 0.))?;
            content.InsertAtTop(&board.root)?;
        }
        h.sync(
            gfx,
            state,
            changed
                || stopped
                || h.board
                    .as_ref()
                    .is_some_and(|b| b.snapshot.members.is_empty()),
        )?;
        layers.InsertAtTop(&group)?;
        let previous = self.look.as_ref().and_then(|old| old.panel);
        if h.motion && previous != look.panel {
            let _ = animate_island_enter(
                gfx,
                &group,
                (span.left + span.right) / 2.,
                height,
                px(12.),
                previous.is_some(),
                false,
            );
        }
        self.panel_visual = Some(group);
        Ok(())
    }

    pub fn hive_changed(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(feed) = &self.hive.feed {
            let snapshot = feed.snapshot();
            self.hive.sync(gfx, snapshot.clone(), false)?;
            for bar in &mut self.mirrors {
                bar.hive.sync(gfx, snapshot.clone(), false)?;
            }
        }
        Ok(())
    }

    pub(super) fn hive_click(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<()> {
        let Some(board) = &mut self.hive.board else {
            return Ok(());
        };
        let Some(hit) = board.hit(x, y) else {
            return Ok(());
        };
        let s = board.snapshot.clone();
        let Some(feed) = &self.hive.feed else {
            return Ok(());
        };
        match hit {
            Hit::Close => return self.dismiss_island(gfx),
            Hit::Task(i) => {
                if let Some(task) = s.choices.get(i) {
                    feed.command(Command::Task(Some(task.id.clone())))
                }
            }
            Hit::AutoTask => feed.command(Command::Task(None)),
            Hit::Follow(i) => {
                if let (Some(task), Some(bee)) = (s.task(), s.members.get(i)) {
                    feed.command(Command::Follow(task.id.clone(), Some(bee.id.clone())));
                }
            }
            Hit::AutoFollow => {
                if let Some(task) = s.task() {
                    feed.command(Command::Follow(task.id.clone(), None))
                }
            }
            Hit::Refresh => feed.command(Command::Refresh),
            Hit::Replay(done) => self
                .hive
                .director
                .replay(chrono::Utc::now().timestamp_millis(), done),
            Hit::Tasks
            | Hit::Log
            | Hit::Back
            | Hit::Page(_)
            | Hit::Pin
            | Hit::Living
            | Hit::Bees
            | Hit::Room(_)
            | Hit::History(_)
            | Hit::Scrub(_)
            | Hit::Play
            | Hit::Speed => {}
        }
        let previous = board.life.prefs;
        board.navigate(hit, self.hive.motion);
        if board.life.prefs != previous || matches!(hit, Hit::Room(life::Act::Finish(true))) {
            feed.save_room(board.life.prefs);
        }
        self.hive.sync(gfx, s, true)
    }

    pub fn hive_tick(&mut self, gfx: &Gfx, hwnd: HWND) -> Result<()> {
        let bar = if self.hwnd == hwnd {
            self
        } else if let Some(mirror) = self.mirrors.iter_mut().find(|b| b.hwnd == hwnd) {
            mirror
        } else {
            return Ok(());
        };
        if bar.panel != Some(Island::Hive) {
            return Ok(());
        }
        let h = &mut bar.hive;
        if let (Some(board), Some(art)) = (&mut h.board, &h.art) {
            board.tick(gfx, art)?;
            board.schedule(h.visible.is_some(), h.motion);
        }
        Ok(())
    }

    pub fn press_hive(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if self.panel != Some(Island::Hive) {
            return Ok(false);
        }
        let h = &mut self.hive;
        let (Some(board), Some(art)) = (&mut h.board, &h.art) else {
            return Ok(false);
        };
        board.press(gfx, art, x, y)
    }
    pub(super) fn drag_hive(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        let h = &mut self.hive;
        let (Some(board), Some(art)) = (&mut h.board, &h.art) else {
            return Ok(false);
        };
        board.drag(gfx, art, x, y)
    }
    pub fn release_hive(&mut self, gfx: &Gfx, p: Option<(f32, f32)>) -> Result<bool> {
        let h = &mut self.hive;
        let (Some(board), Some(art)) = (&mut h.board, &h.art) else {
            return Ok(false);
        };
        board.release(gfx, art, p)
    }
}
