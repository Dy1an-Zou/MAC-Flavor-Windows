//! The frame, scene and clocks live on separate surfaces. The room timer
//! never reloads the Codex index or repaints the underlying menu bar.
mod chrome;
mod input;
mod swarm;
use super::life::{self, Act, Life, Preferences};
use super::{
    art::Art,
    model::{Action, Member, Snapshot, State},
};
use crate::gfx::{
    Gfx,
    menu_canvas::{Canvas, Font, Rect, Texture, Tone},
};
use anyhow::Result;
use std::sync::Arc;
use std::time::Instant;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::HWND;
use windows_numerics::{Vector2, Vector3};

pub(super) const WIDTH: f32 = 704.;
pub(super) const HEIGHT: f32 = 496.;
const PER: usize = 6;
const INK: Tone = 0xfffff1d9;
const SUB: Tone = 0xffe3c4a4;
const FAINT: Tone = 0xffc29983;
const GOLD: Tone = 0xffffcf73;
const HONEY: Tone = 0xffffdd93;
const GREEN: Tone = 0xff94e3bc;
const ROSE: Tone = 0xffff9a93;
const ICE: Tone = 0xffa9dcff;
const LINE: Tone = 0xff5a3529;
const SURFACE: Tone = 0xff2c1819;

#[derive(Default, Clone, Copy, PartialEq)]
enum View {
    #[default]
    Living,
    Bees,
    Tasks,
    Log,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    Living,
    Bees,
    Room(Act),
    History(i8),
    Scrub(usize),
    Play,
    Speed,
    Tasks,
    Back,
    Task(usize),
    AutoTask,
    Pin,
    Follow(usize),
    AutoFollow,
    Page(i8),
    Log,
    Refresh,
    Replay(bool),
    Close,
}
#[derive(Default)]
struct Plan {
    areas: Vec<(Rect, Hit, bool)>,
    clocks: Vec<(usize, Rect, bool)>,
}
impl Plan {
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.areas.iter().rev().find_map(|(r, h, hex)| {
            let dx = (x - r.x - r.w / 2.).abs();
            let dy = (y - r.y - r.h / 2.).abs();
            (r.contains(x, y) && (!*hex || dy + dx / 1.7321 <= r.h / 2.)).then_some(*h)
        })
    }
    fn add(&mut self, rect: Rect, h: Hit) {
        self.areas.push((rect, h, false))
    }
}
#[derive(Default)]
struct Timer {
    surface: Texture,
    value: String,
    visual: Option<SpriteVisual>,
}
pub(super) struct Board {
    pub root: ContainerVisual,
    pub pinned: bool,
    pub snapshot: Arc<Snapshot>,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    surface: Texture,
    clocks: Vec<Timer>,
    plan: Plan,
    view: View,
    page: usize,
    pub life: Life,
    scene: life::Scene,
    icons: chrome::Icons,
    hwnd: HWND,
    rate: u32,
    last: Instant,
    redraw: bool,
    failed: bool,
    cursor: Option<ActivityKey>,
    playing: bool,
    speed: usize,
    progress: f32,
}
#[derive(Clone, PartialEq)]
struct ActivityKey(i64, Action, String, String);
impl ActivityKey {
    fn new(e: &super::model::Activity) -> Self {
        Self(e.at, e.action, e.from.clone(), e.to.clone())
    }
    fn index(&self, s: &Snapshot) -> Option<usize> {
        s.events.iter().position(|e| {
            e.at == self.0 && e.action == self.1 && e.from == self.2 && e.to == self.3
        })
    }
}
impl Board {
    pub fn new(gfx: &Gfx, art: &Art, hwnd: HWND, life: Life, failed: bool) -> Result<Self> {
        Ok(Self {
            root: gfx.compositor.CreateContainerVisual()?,
            pinned: false,
            snapshot: Arc::default(),
            x: 0.,
            y: 0.,
            scale: 1.,
            surface: Texture::default(),
            clocks: Vec::new(),
            plan: Plan::default(),
            view: if life.prefs.bees {
                View::Bees
            } else {
                View::Living
            },
            page: 0,
            life,
            scene: life::Scene::default(),
            icons: chrome::Icons::load(art)?,
            hwnd,
            rate: 0,
            last: Instant::now(),
            redraw: true,
            failed,
            cursor: None,
            playing: false,
            speed: 0,
            progress: 0.,
        })
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (u, v) = self.in_scene(x, y);
        if self.view == View::Living
            && (0.0..life::WIDTH).contains(&u)
            && (0.0..life::HEIGHT).contains(&v)
        {
            return Some(Hit::Room(Act::Scene(u, v)));
        }
        self.plan
            .hit((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
    fn selected_event(&self) -> Option<usize> {
        self.cursor.as_ref().and_then(|e| e.index(&self.snapshot))
    }
    fn set_cursor(&mut self, i: Option<usize>) {
        self.cursor = i
            .and_then(|k| self.snapshot.events.get(k))
            .map(ActivityKey::new);
        if let Some(e) = self
            .selected_event()
            .and_then(|k| self.snapshot.events.get(k))
        {
            self.page = self
                .snapshot
                .members
                .iter()
                .skip(1)
                .position(|m| e.involves(&m.path))
                .unwrap_or_default()
                / PER;
        } else {
            self.page = self.snapshot.focus.saturating_sub(1) / PER;
        }
    }
    pub fn navigate(&mut self, hit: Hit, motion: bool) {
        if !matches!(hit, Hit::Pin | Hit::Play | Hit::Speed) {
            self.playing = false;
        }
        match hit {
            Hit::Living => self.view = View::Living,
            Hit::Room(a) => {
                self.view = View::Living;
                self.life.act(a, motion);
            }
            Hit::History(delta) => {
                let i = self
                    .selected_event()
                    .unwrap_or_default()
                    .saturating_add_signed(delta as isize);
                self.set_cursor(
                    (delta != 0).then_some(i.min(self.snapshot.events.len().saturating_sub(1))),
                );
            }
            Hit::Scrub(i) => {
                self.view = View::Bees;
                self.set_cursor(Some(i));
            }
            Hit::Play => {
                if !self.playing && self.selected_event().unwrap_or_default() == 0 {
                    self.set_cursor(self.snapshot.events.len().checked_sub(1));
                }
                self.progress = 0.;
                self.playing = !self.playing && self.snapshot.events.len() > 1;
            }
            Hit::Speed => self.speed = (self.speed + 1) % 3,
            Hit::Follow(_) | Hit::AutoFollow => self.cursor = None,
            Hit::Pin => self.pinned = !self.pinned,
            Hit::Tasks => {
                self.view = if self.view == View::Tasks {
                    View::Bees
                } else {
                    View::Tasks
                };
                self.page = if self.view == View::Tasks {
                    self.snapshot.selected / 7
                } else {
                    self.snapshot.focus.saturating_sub(1) / PER
                };
            }
            Hit::Log => {
                self.view = View::Log;
                self.page = 0;
            }
            Hit::Page(delta) => self.page = self.page.saturating_add_signed(delta as isize),
            Hit::Task(_) | Hit::AutoTask | Hit::Back | Hit::Bees => {
                self.cursor = None;
                self.view = View::Bees;
                self.page = self.snapshot.focus.saturating_sub(1) / PER;
            }
            _ => {}
        }
        self.life.prefs.bees = self.view != View::Living;
    }
    pub fn update(
        &mut self,
        gfx: &Gfx,
        art: &Art,
        snapshot: Arc<Snapshot>,
        force: bool,
        now: i64,
    ) -> Result<()> {
        let scale = self.scale;
        let refresh = force || self.redraw;
        let mut changed = !Arc::ptr_eq(&self.snapshot, &snapshot);
        // A background agent can publish dozens of tool events without
        // changing a single label in the room. Keep its texture and clocks.
        if changed && !refresh && self.view == View::Living {
            let old = &self.snapshot;
            let footer = |s: &Snapshot| s.current().map(|m| (m.state, m.start, m.end));
            if self.life.editor.is_some()
                || (old.online == snapshot.online
                    && old.task().map(|t| &t.name) == snapshot.task().map(|t| &t.name)
                    && old.focus == snapshot.focus
                    && footer(old) == footer(&snapshot)
                    && old.current().map(Member::short_name)
                        == snapshot.current().map(Member::short_name))
            {
                self.snapshot = Arc::clone(&snapshot);
                changed = false;
            }
        }
        if changed
            && self
                .cursor
                .as_ref()
                .is_some_and(|e| e.index(&snapshot).is_none())
        {
            self.cursor = None;
            self.playing = false;
        }
        if refresh || changed {
            if self.view == View::Bees
                && self.cursor.is_none()
                && (self.snapshot.task().map(|t| &t.id) != snapshot.task().map(|t| &t.id)
                    || self.snapshot.current().map(|a| &a.id) != snapshot.current().map(|a| &a.id))
            {
                self.page = snapshot.focus.saturating_sub(1) / PER;
            }
            self.snapshot = snapshot;
            let size = (
                (WIDTH * scale).round() as u32,
                (HEIGHT * scale).round() as u32,
            );
            self.root
                .SetSize(Vector2::new(size.0 as f32, size.1 as f32))?;
            let pages = page_count(self.view, &self.snapshot);
            self.page = self.page.min(pages - 1);
            let mut plan = Plan::default();
            let view = self.view;
            let snap = &self.snapshot;
            let page = self.page;
            let pinned = self.pinned;
            let event = self.selected_event();
            if self.view == View::Living && self.life.editor.is_some() {
                self.icons.prepare_editor()?;
            }
            let icons = &self.icons;
            let life = &self.life;
            let failed = self.failed;
            let playing = self.playing;
            let speed = self.speed;
            let brush = self.surface.update(gfx, size, scale, |canvas| {
                let mut p = Painter {
                    c: canvas,
                    art,
                    s: snap,
                    plan: &mut plan,
                    icons,
                    life,
                    failed,
                    event,
                    playing,
                    speed,
                };
                p.paint(view, page, pages, pinned)
            })?;
            if self.view == View::Living && refresh {
                self.scene.draw(gfx, art, &self.life)?;
            }
            self.redraw = false;
            self.plan = plan;
            let children = self.root.Children()?;
            children.RemoveAll()?;
            let bg = gfx.compositor.CreateSpriteVisual()?;
            bg.SetBrush(&brush)?;
            bg.SetSize(self.root.Size()?)?;
            children.InsertAtTop(&bg)?;
            if self.view == View::Living {
                self.scene.mount(&children, scale)?;
            }
            self.clocks
                .resize_with(self.plan.clocks.len(), Timer::default);
            for clock in &mut self.clocks {
                clock.value.clear();
                clock.visual = None
            }
        }
        for (clock, &(index, bounds, large)) in self.clocks.iter_mut().zip(&self.plan.clocks) {
            let Some(actor) = self.snapshot.members.get(index) else {
                continue;
            };
            if actor.state != State::Working && !clock.value.is_empty() {
                continue;
            }
            let value = actor.elapsed(now);
            if clock.value == value {
                continue;
            }
            let w = (bounds.w * scale).round() as u32;
            let h = (bounds.h * scale).round() as u32;
            let brush = clock.surface.update(gfx, (w, h), scale, |c| {
                c.text(
                    Rect::new(0., 0., bounds.w, bounds.h),
                    &value,
                    if large {
                        Font::strong(18)
                    } else {
                        Font::regular(11).end()
                    },
                    if large { INK } else { SUB },
                )
            })?;
            if clock.visual.is_none() {
                let sprite = gfx.compositor.CreateSpriteVisual()?;
                sprite.SetSize(Vector2::new(w as f32, h as f32))?;
                sprite.SetOffset(Vector3::new(
                    (bounds.x * scale).round(),
                    (bounds.y * scale).round(),
                    0.,
                ))?;
                sprite.SetBrush(&brush)?;
                self.root.Children()?.InsertAtTop(&sprite)?;
                clock.visual = Some(sprite);
            }
            clock.value = value;
        }
        Ok(())
    }
}
fn page_count(view: View, s: &Snapshot) -> usize {
    match view {
        View::Living => 1,
        View::Bees => s.members.len().saturating_sub(1).div_ceil(PER),
        View::Tasks => s.choices.len().div_ceil(7),
        View::Log => s.events.len().div_ceil(8),
    }
    .max(1)
}
fn status(state: State) -> Tone {
    match state {
        State::Done => GREEN,
        State::Working => GOLD,
        State::Stopped => ROSE,
        _ => SUB,
    }
}
fn time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}
struct Painter<'a, 'b> {
    c: &'a mut Canvas<'b>,
    art: &'a Art,
    s: &'a Snapshot,
    plan: &'a mut Plan,
    icons: &'a chrome::Icons,
    life: &'a Life,
    failed: bool,
    event: Option<usize>,
    playing: bool,
    speed: usize,
}
impl<'a> Painter<'a, '_> {
    fn text(&mut self, area: Rect, value: &str, font: Font, color: Tone) -> Result<()> {
        self.c.text(area, value, font, color)
    }
    fn button(&mut self, r: Rect, value: &str, h: Hit, selected: bool) -> Result<()> {
        self.plan.add(r, h);
        self.c
            .round(r, 6., if selected { GOLD } else { 0xff4c2b20 });
        self.text(
            r,
            value,
            Font::strong(12).center(),
            if selected { SURFACE } else { INK },
        )
    }
    fn pager(&mut self, x: f32, y: f32, page: usize, pages: usize) -> Result<()> {
        if pages < 2 {
            return Ok(());
        }
        if page > 0 {
            self.button(Rect::new(x, y, 25., 23.), "‹", Hit::Page(-1), false)?;
        }
        self.text(
            Rect::new(x + 25., y, 51., 23.),
            &format!("{} / {pages}", page + 1),
            Font::regular(11).center(),
            SUB,
        )?;
        if page + 1 < pages {
            self.button(Rect::new(x + 76., y, 25., 23.), "›", Hit::Page(1), false)?;
        }
        Ok(())
    }
    fn paint(&mut self, view: View, page: usize, pages: usize, pinned: bool) -> Result<()> {
        let r = Rect::new;
        self.c.round(r(0., 0., WIDTH, HEIGHT), 14., SURFACE);
        self.c
            .shape(r(0.5, 0.5, WIDTH - 1., HEIGHT - 1.), 14., LINE, 1.);
        self.header(view, pinned)?;
        match view {
            View::Living => self.living(),
            View::Tasks => self.tasks(page, pages),
            View::Bees => self.hive(page, pages),
            View::Log => self.log(page, pages),
        }
    }
    fn tasks(&mut self, page: usize, pages: usize) -> Result<()> {
        let r = Rect::new;
        self.text(r(21., 64., 145., 27.), "切换任务", Font::strong(14), INK)?;
        self.button(
            r(119., 65., 97., 25.),
            "自动选任务",
            Hit::AutoTask,
            self.s.automatic,
        )?;
        self.pager(582., 66., page, pages)?;
        for (k, choice) in self.s.choices.iter().enumerate().skip(page * 7).take(7) {
            let y = 102. + (k % 7) as f32 * 46.;
            let selected = k == self.s.selected;
            if selected {
                self.c.round(r(14., y, 676., 38.), 6., 0xff66381d)
            }
            self.text(
                r(26., y, 25., 36.),
                if selected { "✓" } else { "" },
                Font::strong(14),
                GOLD,
            )?;
            self.text(
                r(48., y, 520., 36.),
                &choice.name,
                Font::strong(12),
                if selected { GOLD } else { INK },
            )?;
            self.text(
                r(578., y, 90., 36.),
                &if choice.workers == 0 {
                    "仅蜂后".into()
                } else {
                    format!("{} 只工蜂", choice.workers)
                },
                Font::regular(12).end(),
                SUB,
            )?;
            self.plan.add(r(14., y, 676., 38.), Hit::Task(k));
        }
        if self.s.choices.is_empty() {
            self.text(
                r(50., 158., 546., 72.),
                "没有可用的本机 Codex 任务",
                Font::regular(14).center(),
                SUB,
            )?
        }
        self.button(r(18., 449., 66., 29.), "返回", Hit::Back, false)?;
        self.text(
            r(103., 446., 515., 34.),
            "这里只改变显示的任务，正在执行的任务会继续运行。",
            Font::regular(12),
            SUB,
        )
    }
    fn log(&mut self, page: usize, pages: usize) -> Result<()> {
        let r = Rect::new;
        self.text(r(22., 63., 200., 32.), "协作记录", Font::strong(14), INK)?;
        self.pager(582., 67., page, pages)?;
        for i in page * 8..self.s.events.len().min((page + 1) * 8) {
            let y = 102. + (i % 8) as f32 * 41.;
            self.event(i, 22., y, 655.)?;
            self.plan.add(r(15., y - 4., 673., 36.), Hit::Scrub(i));
        }
        self.button(r(18., 450., 69., 28.), "返回", Hit::Back, false)?;
        self.text(
            r(105., 446., 510., 34.),
            "点一条记录，在蜂巢里回看这次调度。",
            Font::regular(12),
            SUB,
        )
    }
    fn event(&mut self, index: usize, x: f32, y: f32, w: f32) -> Result<()> {
        let r = Rect::new;
        let e = &self.s.events[index];
        self.text(r(x, y, 58., 27.), &time(e.at), Font::regular(11), FAINT)?;
        self.text(
            r(x + 60., y, w - 105., 27.),
            &format!("{} → {}", self.s.name(&e.from), self.s.name(&e.to)),
            Font::regular(12),
            INK,
        )?;
        self.text(
            r(x + w - 43., y, 42., 27.),
            e.action.label(),
            Font::strong(11).end(),
            match e.action {
                Action::Deliver | Action::Return => GREEN,
                Action::Stop => ROSE,
                Action::Message | Action::Report => ICE,
                Action::Assign | Action::Guide => GOLD,
            },
        )
    }
    fn image(&self, m: &Member, index: usize) -> &'a muelle_shell::icons::IconImage {
        match (m.queen, m.state == State::Done) {
            (true, true) => &self.art.resting_queen,
            (true, false) => &self.art.queen,
            (false, true) => &self.art.snooze,
            (false, false) => {
                &self.icons.workers[index.saturating_sub(1) % self.icons.workers.len()]
            }
        }
    }

    fn cell(&mut self, x: f32, y: f32, index: Option<usize>) -> Result<()> {
        let r = Rect::new;
        let shape = [
            (x, y - 52.),
            (x + 45., y - 26.),
            (x + 45., y + 26.),
            (x, y + 52.),
            (x - 45., y + 26.),
            (x - 45., y - 26.),
        ];
        let Some((i, m)) = index.zip(index.and_then(|i| self.s.members.get(i))) else {
            if self.s.members.is_empty() && x == 178. && y == 272. {
                self.c.polygon(&shape, 0xff4a271b, 0.)?;
                self.c
                    .pixel_image(r(x - 18., y - 27., 36., 36.), &self.art.resting_queen)?;
                return self.text(
                    r(x - 42., y + 10., 84., 18.),
                    if self.s.online { "休息中" } else { "离线" },
                    Font::regular(11).center(),
                    SUB,
                );
            }
            return self.c.polygon(&shape, 0xff673c29, 1.);
        };
        let selected = self.s.focus == i;
        let (fill, edge) = if m.queen {
            (0xff803c14, 0xfff0a04d)
        } else if selected {
            (0xff66351c, GOLD)
        } else {
            match m.state {
                State::Done => (0xff203e34, 0xff528e70),
                State::Working => (0xff4d281b, 0xffd28537),
                _ => (0xff381e1b, 0xff82533e),
            }
        };
        self.c.polygon(&shape, fill, 0.)?;
        self.c.polygon(
            &shape,
            if selected { 0xfffff0ca } else { edge },
            if selected { 2.5 } else { 1.3 },
        )?;
        self.plan
            .areas
            .push((r(x - 45., y - 52., 90., 104.), Hit::Follow(i), true));
        let side = if m.queen { 36. } else { 31. };
        self.c.pixel_image(
            r((x - side / 2.).round(), y - 31., side, side),
            self.image(m, i),
        )?;
        self.text(
            r(x - 41., y + 3., 82., 18.),
            m.short_name(),
            Font::strong(11).center(),
            INK,
        )?;
        self.text(
            r(x - 36., y + 19., 72., 16.),
            m.state.label(),
            Font::regular(10).center(),
            status(m.state),
        )?;
        if selected {
            self.c.round(r(x - 18., y - 54., 36., 16.), 4., 0xffffedc5);
            self.text(
                r(x - 18., y - 54., 36., 16.),
                "跟拍",
                Font::strong(10).center(),
                SURFACE,
            )?;
        }
        Ok(())
    }
}
