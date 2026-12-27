//! Native companion. A room visit is a view of the bee's world, independent
//! of the current Codex task. Looking home never teleports a travelling bee.
mod scene;
mod store;
#[cfg(test)]
mod tests;
use crate::gfx::menu_canvas::Rect;
pub(super) use scene::Scene;
use serde::{Deserialize, Serialize};
pub(super) use store::{Preferences, Rooms};

pub(super) const WIDTH: f32 = 352.;
pub(super) const HEIGHT: f32 = 184.;
pub(super) const TOP: f32 = 48.;
pub(super) const ITEMS: [[&str; 4]; 7] = [
    ["床品", "薄荷蜂巢", "草莓奶油", "星星被"],
    ["地毯", "蔓越莓", "紫藤菱毯", "湖水绿"],
    ["窗帘", "石榴红", "森绿色", "薰衣草"],
    ["床头灯", "蜂蜜灯", "萤火灯", "弯月灯"],
    ["小桌", "留声机", "一束鲜花", "小电脑"],
    ["置物架", "枕边书", "旅行照", "彩色蜜罐"],
    ["摆件", "小熊", "蘑菇凳", "花架"],
];
const POSITIONS: [(i16, i16); 4] = [(177, 177), (71, 164), (231, 167), (269, 160)];
const ROUTE: [Place; 5] = [
    Place::Home,
    Place::Cafe,
    Place::Neighbor,
    Place::Pub,
    Place::Cinema,
];
// Match the smoother camera in the 60 fps preview. The wings and the
// background characters keep their own rhythm during a slow camera move.
const DOOR: f32 = 1.57;
const HALL: f32 = 3.87;
const EXIT: f32 = 8.97;
const ARRIVE: f32 = 11.33;
const LAND: f32 = 12.77;
fn ease(f: f32) -> f32 {
    let x = f.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Place {
    #[default]
    Home,
    Neighbor,
    Cafe,
    Pub,
    Cinema,
    Hall,
}
impl Place {
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "小葵的家",
            Self::Neighbor => "栗子的家",
            Self::Cafe => "花蜜餐厅",
            Self::Pub => "琥珀酒吧",
            Self::Cinema => "星光影院",
            Self::Hall => "蜂巢长廊",
        }
    }
    fn spot(self) -> (f32, f32) {
        match self {
            Self::Home => (170., 99.),
            Self::Neighbor => (184., 103.),
            Self::Cafe => (140., 99.),
            Self::Pub => (172., 107.),
            Self::Cinema => (153., 133.),
            Self::Hall => (176., 88.),
        }
    }
    fn door(self, direction: f32) -> (f32, f32) {
        match self {
            Self::Home => (306., 100.),
            Self::Neighbor => (46., 100.),
            _ => (if direction > 0. { 333. } else { 19. }, 91.),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Pose {
    #[default]
    Awake,
    Settling,
    Sleeping,
    Waking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Decor {
    pub look: [u8; 6],
    pub floor: [Option<(i16, i16)>; 4],
}
impl Default for Decor {
    fn default() -> Self {
        Self {
            look: [0; 6],
            floor: [Some(POSITIONS[0]), None, None, None],
        }
    }
}
impl Decor {
    fn fit(slot: usize, x: i16, y: i16) -> (i16, i16) {
        if slot == 0 {
            (x.clamp(82, 268), y.clamp(168, 182))
        } else {
            (x.clamp(25, 326), y.clamp(151, 182))
        }
    }
    fn validate(&self) -> bool {
        self.look.iter().all(|&n| n < 3)
            && self.floor[0].is_some()
            && self
                .floor
                .iter()
                .enumerate()
                .all(|(k, p)| p.is_none_or(|(x, y)| Self::fit(k, x, y) == (x, y)))
    }
    pub fn bounds(&self, item: usize) -> Rect {
        let (x, y) = self.floor[0].unwrap_or(POSITIONS[0]);
        match item {
            0 => Rect::new(39., 88., 100., 56.),
            1 => Rect::new(f32::from(x) - 64., f32::from(y) - 44., 128., 45.),
            2 => Rect::new(110., 14., 128., 96.),
            3 => Rect::new(3., 62., 44., 48.),
            4 => Rect::new(216., 61., 64., 48.),
            _ => Rect::new(25., 25., 87., 36.),
        }
    }
    fn floor_at(&self, x: f32, y: f32) -> Option<usize> {
        let front = (1..4)
            .filter(|&i| {
                self.floor[i].is_some_and(|(u, v)| {
                    Rect::new(f32::from(u) - 16., f32::from(v) - 40., 32., 40.).contains(x, y)
                })
            })
            .max_by_key(|&i| self.floor[i].map(|p| p.1));
        front.or_else(|| {
            (self.bounds(1).contains(x, y) && !self.bounds(0).contains(x, y)).then_some(0)
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Home,
    Track,
    Back,
    Nap,
    Invite,
    Day,
    Pause,
    Lamp,
    Pet,
    Place(Place),
    Decorate,
    Item(usize),
    Option(usize),
    Finish(bool),
    Scene(f32, f32),
}
#[derive(Clone, Copy, Debug)]
struct Journey {
    from: Place,
    to: Place,
    origin: (f32, f32),
    start: f32,
    dir: f32,
}
#[derive(Clone, Copy)]
struct Drag {
    slot: usize,
    offset: (f32, f32),
    start: (i16, i16),
    moved: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Editor {
    pub draft: Decor,
    pub item: usize,
    drag: Option<Drag>,
}
#[derive(Clone, Copy)]
struct Guest {
    id: usize,
    since: f32,
}
pub(super) struct Life {
    pub prefs: Preferences,
    pub editor: Option<Editor>,
    pub follow: bool,
    pub paused: bool,
    pub loc: Place,
    pub pose: Pose,
    pub time: f32,
    trip: Option<Journey>,
    returning: bool,
    guest: Option<Guest>,
    next_guest: usize,
    visit: f32,
    idle: f32,
    since: f32,
    origin: (f32, f32),
    lights: bool,
    film: bool,
    greet: f32,
}
impl Default for Life {
    fn default() -> Self {
        Self {
            prefs: Preferences::default(),
            editor: None,
            follow: true,
            paused: false,
            loc: Place::Home,
            pose: Pose::Awake,
            time: 0.,
            trip: None,
            returning: false,
            guest: None,
            next_guest: 0,
            visit: 12.,
            idle: 36.,
            since: 0.,
            origin: Place::Home.spot(),
            lights: true,
            film: false,
            greet: 0.,
        }
    }
}
impl Life {
    pub fn showing(&self) -> Place {
        if self.editor.is_some() || !self.follow {
            return Place::Home;
        }
        let Some(j) = self.trip else { return self.loc };
        let age = self.time - j.start;
        if age < DOOR {
            j.from
        } else if age < ARRIVE {
            Place::Hall
        } else {
            j.to
        }
    }
    pub fn away(&self) -> bool {
        self.trip.is_some() || self.loc != Place::Home
    }
    pub fn heading(&self) -> Option<Place> {
        self.trip.map(|j| j.to)
    }
    pub fn returning(&self) -> bool {
        self.returning || self.heading() == Some(Place::Home)
    }
    pub fn visiting(&self) -> bool {
        self.guest.is_some()
    }
    pub fn status(&self) -> &'static str {
        if self.paused {
            return "画面已暂停";
        }
        if !self.follow && self.away() {
            return "小葵还在外面";
        }
        if self.returning {
            return "到站就回家";
        }
        if let Some(j) = self.trip {
            return match j.to {
                Place::Home => "飞回家啦",
                Place::Neighbor => "去栗子家串门",
                Place::Cafe => "去餐厅吃松饼",
                Place::Pub => "去酒吧听歌",
                Place::Cinema => "去看电影",
                Place::Hall => "飞过长廊",
            };
        }
        match self.loc {
            Place::Home => match self.pose {
                Pose::Settling => "准备钻被窝",
                Pose::Sleeping => "在被窝里做梦",
                Pose::Waking => "伸个懒腰",
                _ if self.guest.is_some_and(|g| self.time - g.since < 2.72) => "快看窗外",
                _ if self.visiting() => "朋友来串门啦",
                _ if self.greet > self.time => "今天的花蜜好甜",
                _ => "在家歇一会儿",
            },
            Place::Neighbor => "在栗子家串门",
            Place::Cafe => {
                if self.greet > self.time {
                    "多加一勺蜂蜜"
                } else {
                    "在吃蜂蜜松饼"
                }
            }
            Place::Pub => {
                if self.greet > self.time {
                    "叮，干杯！"
                } else {
                    "和朋友听歌"
                }
            }
            Place::Cinema => {
                if self.film {
                    "在看小小列车"
                } else {
                    "在看乘风旅行"
                }
            }
            Place::Hall => "飞过长廊",
        }
    }
    pub fn decor(&self) -> &Decor {
        self.editor.as_ref().map_or(&self.prefs.decor, |e| &e.draft)
    }
    pub fn frame_ms(&self) -> u32 {
        if self.paused || self.editor.is_some() {
            0
        } else if self.trip.is_some() && self.follow {
            16
        } else if self.pose == Pose::Sleeping && self.guest.is_none() {
            90
        } else if self.pose == Pose::Settling
            || self.pose == Pose::Waking
            || self.guest.is_some()
            || self.showing() == Place::Cinema
        {
            32
        } else {
            48
        }
    }
    pub fn dragging(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.drag.is_some())
    }
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        let Some(e) = &mut self.editor else {
            return false;
        };
        let Some(i) = e.draft.floor_at(x, y) else {
            return false;
        };
        let Some(p) = e.draft.floor[i] else {
            return false;
        };
        e.item = if i == 0 { 1 } else { 6 };
        e.drag = Some(Drag {
            slot: i,
            offset: (x - f32::from(p.0), y - f32::from(p.1)),
            start: p,
            moved: false,
        });
        true
    }
    pub fn drag(&mut self, x: f32, y: f32) -> bool {
        let Some(e) = &mut self.editor else {
            return false;
        };
        let Some(d) = &mut e.drag else { return false };
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let p = Decor::fit(
            d.slot,
            (x - d.offset.0).round() as i16,
            (y - d.offset.1).round() as i16,
        );
        if e.draft.floor[d.slot] == Some(p) {
            return false;
        }
        d.moved = true;
        e.draft.floor[d.slot] = Some(p);
        true
    }
    pub fn release(&mut self, end: Option<(f32, f32)>) -> bool {
        if let Some((x, y)) = end {
            self.drag(x, y);
        }
        let Some(e) = &mut self.editor else {
            return false;
        };
        let Some(d) = e.drag.take() else { return false };
        if end.is_none() {
            e.draft.floor[d.slot] = Some(d.start);
        } else if !d.moved && d.slot == 0 {
            e.draft.look[1] = (e.draft.look[1] + 1) % 3;
        }
        true
    }
    fn hero(&self) -> (f32, f32) {
        let (mut x, mut y) = self.loc.spot();
        let t = self.time;
        if self.loc == Place::Home {
            if self.pose != Pose::Awake {
                let age = t - self.since;
                let a = match self.pose {
                    Pose::Sleeping => 1.,
                    Pose::Settling => ease(age / 1.92),
                    _ => 1. - ease(age / 1.65),
                };
                let (u, v) = if self.pose == Pose::Settling {
                    self.origin
                } else {
                    self.loc.spot()
                };
                return (
                    lerp(u, 68., a),
                    lerp(v, 107., a) - (a * std::f32::consts::PI).sin() * 38. + (t * 2.).sin(),
                );
            }
            if self.greet > t {
                let a = (self.greet - t) / 2.1 * std::f32::consts::TAU;
                x += (2. * a).sin() * 4.;
                y -= a.sin() * 7.;
            } else if self.editor.is_none() && !self.visiting() {
                let k = (t - self.since) % 18.;
                let a = ease(((k - 4.) / 2.).min((11. - k) / 2.));
                x -= a * 46.;
                y -= a * 13.;
            }
        }
        if matches!(self.loc, Place::Home | Place::Neighbor) {
            x += (t * 1.35).sin() * 3.;
        }
        y += (t * 2.7).sin() * 2.6;
        (x, y)
    }
    fn depart(&mut self, to: Place) {
        self.follow = true;
        self.paused = false;
        if self.editor.is_some() || to == Place::Hall {
            return;
        }
        if let Some(j) = &mut self.trip {
            // A different stop can still be chosen while the destination
            // is entirely out of view. The camera and bee keep their speed.
            if self.time - j.start < EXIT && to != Place::Home {
                j.to = to;
                self.returning = false;
            }
            return;
        }
        if self.loc == to {
            self.interact();
            return;
        }
        self.trip = Some(Journey {
            from: self.loc,
            to,
            origin: self.hero(),
            start: self.time,
            dir: if to == Place::Home || self.loc == Place::Neighbor {
                -1.
            } else {
                1.
            },
        });
        self.pose = Pose::Awake;
        self.greet = 0.;
    }
    fn arrive(&mut self) {
        let Some(j) = self.trip.take() else { return };
        self.loc = j.to;
        self.since = self.time;
        self.idle = self.time + if self.loc == Place::Home { 32. } else { 24. };
        if self.loc == Place::Home {
            self.follow = true;
            self.visit = self.time + 12.;
        }
        if std::mem::take(&mut self.returning) && self.loc != Place::Home {
            self.depart(Place::Home);
        }
    }
    fn nap(&mut self) {
        if self.away() || self.editor.is_some() {
            return;
        }
        let pose = match self.pose {
            Pose::Awake => Pose::Settling,
            Pose::Sleeping => Pose::Waking,
            _ => return,
        };
        self.origin = self.hero();
        self.pose = pose;
        self.since = self.time;
        self.idle = self.time + 60.;
        self.paused = false;
        self.greet = 0.;
    }
    fn invite(&mut self) {
        if self.away() || self.guest.is_some() || self.pose != Pose::Awake || self.editor.is_some()
        {
            return;
        }
        self.guest = Some(Guest {
            id: [2, 3, 4, 5][self.next_guest % 4],
            since: self.time,
        });
        self.next_guest = self.next_guest.wrapping_add(1);
        self.idle = self.idle.max(self.time + 17.);
        self.paused = false;
    }
    fn interact(&mut self) {
        if self.trip.is_some() || !self.follow {
            return;
        }
        if self.pose == Pose::Sleeping {
            self.nap();
        } else if self.loc == Place::Cinema {
            self.film = !self.film;
        } else {
            self.greet = self.time + 2.1;
        }
        self.idle = self.idle.max(self.time + 10.);
    }
    fn scene_hit(&self, x: f32, y: f32) -> Act {
        if self.showing() == Place::Home {
            if self.editor.is_none() && self.follow && !self.away() {
                let (u, v) = self.hero();
                if (x - u).abs() <= 18. && (y - v).abs() <= 18. {
                    return Act::Pet;
                }
            }
            for i in [0, 3, 4, 5, 2, 1] {
                if !self.decor().bounds(i).contains(x, y) {
                    continue;
                }
                if self.editor.is_some() {
                    return Act::Item(i);
                }
                return match i {
                    0 => Act::Nap,
                    2 => Act::Day,
                    3 => Act::Lamp,
                    _ => Act::Pet,
                };
            }
            if Rect::new(278., 52., 58., 87.).contains(x, y) {
                return if self.away() {
                    Act::Track
                } else {
                    Act::Place(Place::Neighbor)
                };
            }
        }
        Act::Pet
    }
    pub fn act(&mut self, act: Act, motion: bool) {
        let clicked = matches!(act, Act::Scene(..));
        let act = if let Act::Scene(x, y) = act {
            self.scene_hit(x, y)
        } else {
            act
        };
        if let Some(editor) = &mut self.editor {
            match act {
                Act::Item(i) if i < ITEMS.len() => {
                    editor.item = i;
                    if clicked && i < 6 {
                        editor.draft.look[i] = (editor.draft.look[i] + 1) % 3;
                    }
                }
                Act::Option(n) if n < 3 => {
                    if editor.item < 6 {
                        editor.draft.look[editor.item] = n as u8;
                    } else {
                        let p = &mut editor.draft.floor[n + 1];
                        *p = if p.is_some() {
                            None
                        } else {
                            Some(POSITIONS[n + 1])
                        };
                    }
                }
                Act::Finish(commit) => {
                    if commit {
                        self.prefs.decor = editor.draft;
                    }
                    self.editor = None;
                    self.idle = self.time + 40.;
                    self.follow = !self.away();
                }
                _ => {}
            }
            return;
        }
        match act {
            Act::Home => {
                self.follow = !self.away();
                if self.follow {
                    self.idle = self.time + 48.;
                }
            }
            Act::Track => self.follow = true,
            Act::Back => {
                self.follow = true;
                self.paused = false;
                if let Some(j) = self.trip {
                    self.returning = j.to != Place::Home;
                } else if self.loc != Place::Home {
                    self.depart(Place::Home);
                }
            }
            Act::Pause => self.paused = !self.paused,
            Act::Place(place) => self.depart(place),
            Act::Nap => self.nap(),
            Act::Invite => self.invite(),
            Act::Pet => self.interact(),
            Act::Day => self.prefs.day = !self.prefs.day,
            Act::Lamp => self.lights = !self.lights,
            Act::Decorate => {
                self.follow = !self.away();
                self.editor = Some(Editor {
                    draft: self.prefs.decor,
                    item: 0,
                    drag: None,
                });
            }
            _ => {}
        }
        if !motion {
            self.settle();
        }
    }
    pub fn settle(&mut self) {
        self.arrive();
        if self.trip.is_some() {
            self.arrive();
        }
        if self.pose == Pose::Settling {
            self.since = self.time - 1.;
        }
        self.pose = match self.pose {
            Pose::Settling => Pose::Sleeping,
            Pose::Waking => Pose::Awake,
            other => other,
        };
        if self.loc != Place::Home {
            self.guest = None;
        }
        if let Some(g) = &mut self.guest {
            g.since = self.time - 6.;
        }
    }
    pub fn step(&mut self, dt: f32) {
        if self.paused || self.editor.is_some() || !dt.is_finite() || dt <= 0. {
            return;
        }
        self.time += dt;
        if self.trip.is_some_and(|j| self.time - j.start >= LAND) {
            self.arrive();
        }
        if self.pose == Pose::Settling && self.time - self.since >= 2.4 {
            self.pose = Pose::Sleeping;
            self.since = self.time;
            self.idle = self.time + 38.;
        } else if self.pose == Pose::Waking && self.time - self.since >= 1.8 {
            self.pose = Pose::Awake;
            self.since = self.time;
            self.idle = self.time + 28.;
        }
        if self.guest.is_some_and(|g| self.time - g.since >= 14.) {
            self.guest = None;
            self.visit = self.time + 28.;
        }
        if self.trip.is_some() {
            return;
        }
        if self.time >= self.idle {
            if self.pose == Pose::Sleeping {
                self.nap();
                return;
            }
            let follow = self.follow || self.loc == Place::Home;
            let i = ROUTE
                .iter()
                .position(|&p| p == self.loc)
                .unwrap_or_default();
            self.depart(ROUTE[(i + 1) % ROUTE.len()]);
            self.follow = follow;
        } else if self.time >= self.visit {
            self.invite();
        }
    }
}
