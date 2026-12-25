//! One retained panel texture. Only the small duration labels tick.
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
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

pub(super) const WIDTH: f32 = 646.;
pub(super) const HEIGHT: f32 = 438.;
const PER: usize = 6;
const INK: Tone = 0xffeff5f3;
const SUB: Tone = 0xffa3b6b0;
const FAINT: Tone = 0xff839791;
const GOLD: Tone = 0xffffcf59;
const GREEN: Tone = 0xff8de1b0;
const ROSE: Tone = 0xffff98af;
const ICE: Tone = 0xffa3d9ff;
const LINE: Tone = 0xff344641;
const SURFACE: Tone = 0xff192422;

#[derive(Default, Clone, Copy, PartialEq)]
enum View {
    #[default]
    Bees,
    Tasks,
    Log,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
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
}
impl Board {
    pub fn new(gfx: &Gfx) -> Result<Self> {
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
            view: View::Bees,
            page: 0,
        })
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.plan
            .hit((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
    pub fn navigate(&mut self, hit: Hit) {
        match hit {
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
            Hit::Task(_) | Hit::AutoTask | Hit::Back => {
                self.view = View::Bees;
                self.page = self.snapshot.focus.saturating_sub(1) / PER;
            }
            _ => {}
        }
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
        if force || !Arc::ptr_eq(&self.snapshot, &snapshot) {
            if self.view == View::Bees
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
            let brush = self.surface.update(gfx, size, scale, |canvas| {
                let mut p = Painter {
                    c: canvas,
                    art,
                    s: snap,
                    plan: &mut plan,
                };
                p.paint(view, page, pages, pinned)
            })?;
            self.plan = plan;
            let children = self.root.Children()?;
            children.RemoveAll()?;
            let bg = gfx.compositor.CreateSpriteVisual()?;
            bg.SetBrush(&brush)?;
            bg.SetSize(self.root.Size()?)?;
            children.InsertAtTop(&bg)?;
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
}
impl<'a> Painter<'a, '_> {
    fn text(&mut self, area: Rect, value: &str, font: Font, color: Tone) -> Result<()> {
        self.c.text(area, value, font, color)
    }
    fn button(&mut self, r: Rect, value: &str, h: Hit, selected: bool) -> Result<()> {
        self.plan.add(r, h);
        self.c
            .round(r, 6., if selected { GOLD } else { 0xff2a3935 });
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
        let name = self.s.task().map_or(
            if self.s.online {
                "暂无任务"
            } else {
                "未连接 Codex"
            },
            |t| t.name.as_str(),
        );
        self.c.round(r(14., 11., 282., 32.), 7., 0xff293834);
        self.text(r(25., 11., 243., 32.), name, Font::strong(13), INK)?;
        self.text(
            r(268., 11., 26., 32.),
            if view == View::Tasks { "▴" } else { "▾" },
            Font::strong(12).center(),
            SUB,
        )?;
        self.plan.add(r(14., 11., 282., 32.), Hit::Tasks);
        self.text(r(310., 11., 55., 32.), "本轮用时", Font::regular(11), SUB)?;
        if !self.s.members.is_empty() {
            self.plan.clocks.push((0, r(365., 10., 94., 33.), true))
        }
        self.c.round(
            r(464., 24., 7., 7.),
            4.,
            if self.s.online { GREEN } else { ROSE },
        );
        self.text(
            r(476., 12., 56., 31.),
            if self.s.online { "实时" } else { "重连" },
            Font::regular(12),
            SUB,
        )?;
        self.plan.add(r(459., 10., 65., 34.), Hit::Refresh);
        self.button(
            r(532., 12., 61., 30.),
            if pinned { "已固定" } else { "固定" },
            Hit::Pin,
            pinned,
        )?;
        self.button(r(600., 12., 32., 30.), "×", Hit::Close, false)?;
        self.c.round(r(0., 54., WIDTH, 1.), 0., LINE);
        match view {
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
        self.pager(526., 66., page, pages)?;
        for (k, choice) in self.s.choices.iter().enumerate().skip(page * 7).take(7) {
            let y = 101. + (k % 7) as f32 * 40.;
            let selected = k == self.s.selected;
            if selected {
                self.c.round(r(14., y, 618., 36.), 6., 0xff3e3a29)
            }
            self.text(
                r(26., y, 25., 36.),
                if selected { "✓" } else { "" },
                Font::strong(14),
                GOLD,
            )?;
            self.text(
                r(48., y, 468., 36.),
                &choice.name,
                Font::strong(12),
                if selected { GOLD } else { INK },
            )?;
            self.text(
                r(526., y, 90., 36.),
                &if choice.workers == 0 {
                    "仅蜂后".into()
                } else {
                    format!("{} 只工蜂", choice.workers)
                },
                Font::regular(12).end(),
                SUB,
            )?;
            self.plan.add(r(14., y, 618., 36.), Hit::Task(k));
        }
        if self.s.choices.is_empty() {
            self.text(
                r(50., 158., 546., 72.),
                "没有可用的本机 Codex 任务",
                Font::regular(14).center(),
                SUB,
            )?
        }
        self.button(r(18., 393., 66., 29.), "返回", Hit::Back, false)?;
        self.text(
            r(103., 390., 515., 34.),
            "这里只改变显示的任务，正在执行的任务会继续运行。",
            Font::regular(12),
            SUB,
        )
    }
    fn log(&mut self, page: usize, pages: usize) -> Result<()> {
        let r = Rect::new;
        self.text(r(22., 63., 200., 32.), "协作记录", Font::strong(14), INK)?;
        self.pager(527., 67., page, pages)?;
        for i in page * 8..self.s.events.len().min((page + 1) * 8) {
            self.event(i, 22., 99. + (i % 8) as f32 * 35., 602.)?;
        }
        self.button(r(18., 394., 69., 28.), "返回", Hit::Back, false)?;
        self.text(
            r(105., 390., 510., 34.),
            "仅显示本机近期协作的时间、成员和类型。",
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
                Action::Message => ICE,
                Action::Assign => GOLD,
            },
        )
    }
    fn hive(&mut self, page: usize, pages: usize) -> Result<()> {
        let r = Rect::new;
        self.c.round(r(328., 55., 1., HEIGHT - 55.), 0., LINE);
        self.text(r(19., 65., 98., 24.), "Codex 蜂群", Font::strong(13), INK)?;
        let count = self.s.members.len().saturating_sub(1);
        let working = self
            .s
            .members
            .iter()
            .filter(|m| m.state == State::Working)
            .count();
        self.text(
            r(113., 65., 108., 24.),
            &format!("{working} 位工作中"),
            Font::regular(11),
            SUB,
        )?;
        self.pager(213., 66., page, pages)?;
        let center = (164., 239.);
        let workers = (count.saturating_sub(page * PER)).min(PER);
        let order = match workers {
            1 => [5, 0, 1, 2, 3, 4],
            2 => [5, 2, 0, 1, 3, 4],
            3 => [5, 3, 1, 2, 4, 0],
            4 => [5, 1, 4, 2, 0, 3],
            _ => [5, 0, 1, 2, 3, 4],
        };
        let mut cells = [None; 6];
        for (i, &slot) in order.iter().enumerate().take(workers) {
            cells[slot] = Some(1 + page * PER + i);
        }
        let offsets = [
            (94., 0.),
            (47., 82.),
            (-47., 82.),
            (-94., 0.),
            (-47., -82.),
            (47., -82.),
        ];
        for (i, (dx, dy)) in offsets.into_iter().enumerate() {
            self.cell(center.0 + dx, center.1 + dy, cells[i])?;
        }
        self.cell(
            center.0,
            center.1,
            (!self.s.members.is_empty()).then_some(0),
        )?;
        if self.s.locked {
            self.button(
                r(18., 392., 92., 28.),
                "恢复自动跟拍",
                Hit::AutoFollow,
                false,
            )?;
            self.text(
                r(120., 392., 198., 28.),
                "点蜂巢或成员切换跟拍",
                Font::regular(11),
                SUB,
            )?;
        } else {
            self.text(
                r(9., 392., 310., 28.),
                "点蜂巢或成员，锁定一只跟拍",
                Font::regular(12).center(),
                SUB,
            )?;
        }
        self.text(r(344., 63., 94., 27.), "成员动态", Font::strong(13), INK)?;
        if let Some(actor) = self.s.current() {
            self.text(
                r(427., 63., 200., 27.),
                &format!("跟拍  {}", actor.name),
                Font::regular(11).end(),
                GOLD,
            )?;
        }
        let indices = std::iter::once(0).chain((1 + page * PER)..(1 + page * PER + workers));
        for (j, index) in indices.enumerate() {
            let Some(m) = self.s.members.get(index) else {
                continue;
            };
            let y = 94. + j as f32 * 30.;
            let tracked = self.s.focus == index;
            if tracked {
                self.c.round(r(339., y, 297., 29.), 6., 0xff35423b);
            }
            self.c
                .pixel_image(r(346., y + 4., 21., 21.), self.image(m))?;
            self.text(
                r(372., y, 118., 29.),
                &m.name,
                Font::strong(12),
                if tracked { GOLD } else { INK },
            )?;
            self.text(
                r(491., y, 61., 29.),
                m.state.label(),
                Font::regular(11).center(),
                status(m.state),
            )?;
            self.plan.clocks.push((index, r(550., y, 77., 29.), false));
            self.plan.add(r(339., y, 297., 29.), Hit::Follow(index));
        }
        let after = 94. + (workers + 1) as f32 * 30.;
        if let Some(actor) = self.s.current() {
            let line = if actor.queen && count == 0 {
                "蜂后独自处理这一轮"
            } else if actor.queen {
                "协调这组任务"
            } else {
                "跟拍工蜂"
            };
            let h = (290. - after).min(89.);
            if h >= 50. {
                self.c.round(r(341., after + 8., 292., h), 8., 0xff22312d);
                self.text(
                    r(353., after + 10., 264., 25.),
                    &format!("{}  ·  {}", actor.name, actor.activity),
                    Font::strong(12),
                    INK,
                )?;
                self.text(
                    r(353., after + 33., 264., 23.),
                    line,
                    Font::regular(11),
                    SUB,
                )?;
                if h > 76. && actor.updated > 0 {
                    self.text(
                        r(353., after + 56., 264., 23.),
                        &format!("更新于 {}", time(actor.updated)),
                        Font::regular(11),
                        FAINT,
                    )?;
                }
            }
        } else {
            self.text(
                r(342., 137., 290., 58.),
                if self.s.online {
                    "还没有可显示的任务"
                } else {
                    "暂时读不到本机 Codex 记录"
                },
                Font::regular(13).center(),
                SUB,
            )?;
            self.button(r(448., 211., 77., 29.), "重新读取", Hit::Refresh, false)?;
        }
        let base = (after + 109.).clamp(250., 310.);
        self.c.round(r(343., base, 285., 1.), 0., LINE);
        self.text(
            r(344., base + 6., 93., 23.),
            "最近协作",
            Font::strong(12),
            SUB,
        )?;
        // Reserve the footer for replay before laying out event rows.
        let footer = if self.s.current().is_some_and(|m| !m.queen) {
            395.
        } else {
            428.
        };
        let rows = (((footer - base - 30.) / 24.).floor() as usize).min(5);
        if self.s.events.len() > rows {
            self.text(
                r(531., base + 6., 95., 23.),
                "更多记录  ›",
                Font::strong(11).end(),
                GOLD,
            )?;
            self.plan.add(r(527., base + 2., 104., 33.), Hit::Log);
        }
        if self.s.events.is_empty() {
            self.text(
                r(344., base + 31., 286., 26.),
                "近期没有协作消息",
                Font::regular(12),
                FAINT,
            )?;
        }
        for i in 0..self.s.events.len().min(rows) {
            self.event(i, 344., base + 27. + i as f32 * 24., 283.)?;
        }
        if let Some(m) = self.s.current().filter(|m| !m.queen) {
            if let Some(report) = self.s.events.iter().find(|e| {
                e.involves(&m.path)
                    && e.to == "/root"
                    && matches!(e.action, Action::Deliver | Action::Return | Action::Message)
            }) {
                let delivered = report.action != Action::Message;
                self.button(
                    r(342., 399., 92., 27.),
                    if delivered {
                        "重看交付"
                    } else {
                        "重看汇报"
                    },
                    Hit::Replay(delivered),
                    true,
                )?;
                self.text(
                    r(445., 399., 181., 27.),
                    &format!("{}  ·  {}", time(report.at), m.name),
                    Font::regular(11),
                    SUB,
                )?;
            } else {
                self.text(r(344., 399., 283., 27.), m.activity, Font::regular(11), SUB)?;
            }
        }
        Ok(())
    }

    fn image(&self, m: &Member) -> &'a muelle_shell::icons::IconImage {
        match (m.queen, m.state == State::Done) {
            (true, true) => &self.art.resting_queen,
            (true, false) => &self.art.queen,
            (false, true) => &self.art.snooze,
            (false, false) => &self.art.worker,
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
            if self.s.members.is_empty() && x == 164. && y == 239. {
                self.c.polygon(&shape, 0xff293734, 0.)?;
                self.c
                    .pixel_image(r(x - 18., y - 27., 36., 36.), &self.art.resting_queen)?;
                return self.text(
                    r(x - 42., y + 10., 84., 18.),
                    if self.s.online { "休息中" } else { "离线" },
                    Font::regular(11).center(),
                    SUB,
                );
            }
            return self.c.polygon(&shape, 0xff2b3b36, 1.);
        };
        let selected = self.s.focus == i;
        let (fill, edge) = if m.queen {
            (0xff502f42, 0xffcd6d91)
        } else if selected {
            (0xff493c25, GOLD)
        } else {
            match m.state {
                State::Done => (0xff203e34, 0xff528e70),
                State::Working => (0xff31352a, 0xffa1803e),
                _ => (0xff23312d, 0xff4c6059),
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
            self.image(m),
        )?;
        self.text(
            r(x - 41., y + 3., 82., 18.),
            &m.name,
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
