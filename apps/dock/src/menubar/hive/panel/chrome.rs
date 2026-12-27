use super::super::{
    art::{self, region},
    life::{ITEMS, Place, Pose},
};
use super::*;
use muelle_shell::icons::IconImage;

pub(super) struct Icons {
    small: [IconImage; 12],
    samples: Vec<[IconImage; 3]>,
    pub(super) workers: [IconImage; 5],
}
impl Icons {
    pub fn load(art: &Art) -> Result<Self> {
        let sheet = art::decode(include_bytes!("../art/life/badges.png"), 256, 96)?;
        let small = std::array::from_fn(|i| region(&sheet, i * 16, 0, 16, 16, false));
        let workers = std::array::from_fn(|i| region(&art.residents, 60, i * 20, 20, 20, false));
        Ok(Self {
            small,
            workers,
            samples: Vec::new(),
        })
    }
    pub(super) fn prepare_editor(&mut self) -> Result<()> {
        if !self.samples.is_empty() {
            return Ok(());
        }
        let sheet = art::decode(include_bytes!("../art/life/badges.png"), 256, 96)?;
        let decor = art::decode(include_bytes!("../art/life/decor.png"), 384, 504)?;
        let mut samples = Vec::with_capacity(7);
        for (k, (x, y, w, h)) in [
            (0, 0, 100, 56),
            (0, 112, 128, 45),
            (0, 160, 128, 96),
            (0, 260, 44, 48),
            (0, 310, 64, 48),
            (0, 360, 87, 36),
            (156, 54, 32, 40),
        ]
        .into_iter()
        .enumerate()
        {
            samples.push(std::array::from_fn(|i| {
                if k == 6 {
                    return region(&sheet, x + 32 * i, y, w, h, false);
                }
                let mut sample = region(&decor, x + 128 * i, y, w, h, false);
                if k == 0 {
                    let layer = region(&decor, 128 * i, 60, 100, 50, false);
                    for (a, b) in sample
                        .bgra
                        .chunks_exact_mut(4)
                        .zip(layer.bgra.chunks_exact(4))
                    {
                        if b[3] > 0 {
                            a.copy_from_slice(b);
                        }
                    }
                }
                sample
            }));
        }
        self.samples = samples;
        Ok(())
    }
}
impl Painter<'_, '_> {
    fn icon(&mut self, n: usize, x: f32, y: f32, size: f32) -> Result<()> {
        self.c
            .pixel_image(Rect::new(x, y, size, size), &self.icons.small[n])
    }
    pub(super) fn pattern(&mut self, area: Rect, color: Tone) -> Result<()> {
        self.c.clip(area, |c| {
            let mut row = 0;
            let a = 13.;
            let b = 15.;
            let mut y = area.y;
            while y < area.y + area.h + b {
                let mut x = area.x + if row % 2 == 0 { 0. } else { a };
                while x < area.x + area.w + a {
                    c.polygon(
                        &[
                            (x, y - b),
                            (x + a, y - b * 0.5),
                            (x + a, y + b * 0.5),
                            (x, y + b),
                            (x - a, y + b * 0.5),
                            (x - a, y - b * 0.5),
                        ],
                        color,
                        0.6,
                    )?;
                    x += 2. * a;
                }
                row += 1;
                y += b * 1.5;
            }
            Ok(())
        })
    }
    pub(super) fn header(&mut self, view: View, pinned: bool) -> Result<()> {
        let r = Rect::new;
        self.c.round(r(1., 1., WIDTH - 2., 46.), 13., 0xff3c211b);
        self.c.round(r(1., 22., WIDTH - 2., 26.), 0., 0xff3c211b);
        self.pattern(r(10., 1., WIDTH - 20., 46.), 0x12ebaa58)?;
        if view == View::Living {
            self.icon(11, 14., 12., 24.)?;
            self.text(
                r(47., 0., 195., 48.),
                self.life.showing().title(),
                Font::strong(16),
                INK,
            )?;
        } else {
            let name = self.s.task().map_or(
                if self.s.online {
                    "暂无任务"
                } else {
                    "未连接 Codex"
                },
                |t| t.name.as_str(),
            );
            self.c.round(r(12., 8., 243., 32.), 8., 0xff291512);
            self.icon(11, 19., 14., 20.)?;
            self.text(r(43., 8., 184., 32.), name, Font::strong(12), INK)?;
            self.text(
                r(227., 8., 26., 32.),
                if view == View::Tasks { "▴" } else { "▾" },
                Font::strong(12).center(),
                SUB,
            )?;
            self.plan.add(r(12., 8., 243., 32.), Hit::Tasks);
        }
        self.c.round(r(272., 6., 160., 36.), 10., 0xff241212);
        for (i, title, hit, on) in [
            (0., "生活", Hit::Living, view == View::Living),
            (1., "蜂群", Hit::Bees, view != View::Living),
        ] {
            let x = 275. + i * 78.;
            let tab = r(x, 9., 76., 30.);
            if on {
                self.c.round(tab, 7., 0xff743e1d);
                self.c.shape(tab.inset(0.5), 6., 0xc6e69847, 1.);
            }
            if i == 0. {
                self.c
                    .pixel_image(r(x + 9., 15., 18., 18.), &self.icons.workers[0])?;
            } else {
                self.c
                    .pixel_image(r(x + 9., 14., 19., 19.), &self.art.queen)?;
            }
            self.text(
                r(x + 31., 9., 41., 30.),
                title,
                Font::strong(13),
                if on { HONEY } else { SUB },
            )?;
            self.plan.add(tab, hit);
        }
        if view == View::Living {
            if self.life.editor.is_none() {
                self.icon(if self.life.prefs.day { 7 } else { 6 }, 494., 13., 22.)?;
                self.plan.add(r(486., 6., 38., 36.), Hit::Room(Act::Day));
            }
        } else {
            self.c.round(
                r(465., 21., 7., 7.),
                4.,
                if self.s.online { GREEN } else { ROSE },
            );
            self.text(
                r(480., 8., 42., 32.),
                if self.s.online { "实时" } else { "重连" },
                Font::regular(12),
                SUB,
            )?;
            self.plan.add(r(452., 6., 70., 36.), Hit::Refresh);
        }
        self.icon(0, 535., 11., 26.)?;
        self.plan.add(r(527., 5., 42., 38.), Hit::Room(Act::Home));
        self.c.round(r(576., 14., 1., 20.), 0., LINE);
        let pin = r(588., 9., 68., 30.);
        self.c
            .round(pin, 7., if pinned { GOLD } else { 0xff543021 });
        let ink = if pinned { SURFACE } else { INK };
        self.text(
            r(591., 9., 22., 30.),
            "\u{e718}",
            Font::symbol(13).center(),
            ink,
        )?;
        self.text(
            r(612., 9., 41., 30.),
            if pinned { "已固定" } else { "固定" },
            Font::strong(12).center(),
            ink,
        )?;
        self.plan.add(pin, Hit::Pin);
        self.text(r(660., 7., 35., 34.), "×", Font::regular(20).center(), SUB)?;
        self.plan.add(r(660., 6., 36., 36.), Hit::Close);
        self.c.round(r(0., 47., WIDTH, 1.), 0., LINE);
        Ok(())
    }
    fn tile(
        &mut self,
        x: f32,
        w: f32,
        icon: usize,
        title: &str,
        act: Act,
        selected: bool,
    ) -> Result<()> {
        let area = Rect::new(x, 426., w, 31.);
        self.plan.add(area, Hit::Room(act));
        if selected {
            self.c.round(area, 7., GOLD);
        }
        let a = x + (w - 47.) * 0.5;
        self.icon(icon, a, 431., 20.)?;
        self.text(
            Rect::new(a + 22., 426., w - 22., 31.),
            title,
            Font::strong(12),
            if selected { SURFACE } else { INK },
        )
    }
    pub(super) fn living(&mut self) -> Result<()> {
        let r = Rect::new;
        let l = self.life;
        if let Some(editor) = l.editor {
            let k = editor.item;
            for (i, item) in ITEMS.iter().enumerate() {
                let tab = r(9. + i as f32 * 62., 421., 59., 28.);
                self.plan.add(tab, Hit::Room(Act::Item(i)));
                if k == i {
                    self.c.round(tab, 6., 0xff67371e);
                    self.c.shape(tab.inset(0.5), 6., GOLD, 1.);
                }
                self.text(
                    tab,
                    item[0],
                    Font::strong(12).center(),
                    if k == i { HONEY } else { SUB },
                )?;
            }
            self.text(
                r(451., 421., 104., 28.),
                "地毯和摆件可拖动",
                Font::regular(11),
                SUB,
            )?;
            self.button(
                r(567., 421., 54., 28.),
                "取消",
                Hit::Room(Act::Finish(false)),
                false,
            )?;
            self.button(
                r(628., 421., 64., 28.),
                "完成",
                Hit::Room(Act::Finish(true)),
                true,
            )?;
            for n in 0..3 {
                let chosen = if k < 6 {
                    editor.draft.look[k] as usize == n
                } else {
                    editor.draft.floor[n + 1].is_some()
                };
                let x = 12. + n as f32 * 229.;
                let area = r(x, 454., 222., 34.);
                self.c
                    .round(area, 7., if chosen { 0xff63351d } else { 0xff211213 });
                self.c
                    .shape(area.inset(0.5), 7., if chosen { GOLD } else { LINE }, 1.);
                let sample = &self.icons.samples[k][n];
                let ratio = (62. / sample.width as f32).min(29. / sample.height as f32);
                let w = (sample.width as f32 * ratio).round();
                let h = (sample.height as f32 * ratio).round();
                self.c.pixel_image(
                    r((x + 61. - w / 2.).round(), (471. - h / 2.).round(), w, h),
                    sample,
                )?;
                self.text(
                    r(x + 102., 454., 94., 34.),
                    ITEMS[k][n + 1],
                    Font::strong(12),
                    if chosen { HONEY } else { INK },
                )?;
                if chosen {
                    self.text(
                        r(x + 185., 454., 29., 34.),
                        "✓",
                        Font::strong(14).center(),
                        GOLD,
                    )?;
                }
                self.plan.add(area, Hit::Room(Act::Option(n)));
            }
            return Ok(());
        }
        self.c.round(r(13., 424., 35., 35.), 18., 0xff653819);
        self.c.shape(r(13.5, 424.5, 34., 34.), 18., 0xff9d602c, 1.);
        self.c.pixel_image(
            r(15., 425., 30., 30.),
            if l.pose == Pose::Sleeping {
                &self.art.snooze
            } else {
                &self.art.worker
            },
        )?;
        self.text(r(55., 420., 95., 21.), "小葵", Font::strong(12), INK)?;
        self.text(r(55., 440., 104., 19.), l.status(), Font::regular(11), SUB)?;
        self.plan.add(
            r(12., 421., 133., 40.),
            Hit::Room(if l.away() { Act::Track } else { Act::Pet }),
        );
        for (k, (p, i, name)) in [
            (Place::Neighbor, 5, "串门"),
            (Place::Cafe, 1, "餐厅"),
            (Place::Pub, 2, "酒吧"),
            (Place::Cinema, 3, "影院"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 156. + k as f32 * 71.;
            if l.follow && (l.heading().unwrap_or(l.loc) == p) {
                self.c.round(r(x, 426., 68., 31.), 7., 0xff60311d);
            }
            self.tile(x, 68., i, name, Act::Place(p), false)?;
        }
        self.c.round(r(450., 428., 1., 27.), 0., LINE);
        if !l.away() {
            if l.pose == Pose::Awake {
                if l.visiting() {
                    self.tile(461., 69., 5, "招呼", Act::Pet, false)?;
                } else {
                    self.tile(461., 69., 9, "邀请", Act::Invite, false)?;
                }
            }
            if matches!(l.pose, Pose::Sleeping | Pose::Awake) {
                let sleep = l.pose == Pose::Sleeping;
                self.tile(
                    531.,
                    68.,
                    if sleep { 7 } else { 8 },
                    if sleep { "叫醒" } else { "睡觉" },
                    Act::Nap,
                    false,
                )?;
            }
            self.tile(611., 81., 4, "装修", Act::Decorate, true)?;
        } else {
            if !l.follow {
                self.button(r(460., 426., 62., 31.), "跟拍", Hit::Room(Act::Track), true)?;
                self.tile(611., 81., 4, "装修", Act::Decorate, false)?;
            } else {
                self.text(
                    r(464., 426., 123., 31.),
                    if l.heading().is_some() {
                        "跟拍小葵"
                    } else {
                        match l.loc {
                            Place::Cinema => "点银幕换电影",
                            Place::Cafe => "点松饼加蜂蜜",
                            Place::Pub => "点朋友碰个杯",
                            _ => "点栗子打招呼",
                        }
                    },
                    Font::regular(11),
                    SUB,
                )?;
            }
            let x = if l.follow { 609. } else { 526. };
            if l.returning() {
                self.text(
                    r(x, 426., 81., 31.),
                    "回家中",
                    Font::regular(12).center(),
                    HONEY,
                )?;
            } else {
                self.button(
                    r(x, 426., 81., 31.),
                    "飞回家",
                    Hit::Room(Act::Back),
                    l.follow,
                )?;
            }
        }
        self.c.round(r(15., 464., 674., 1.), 0., LINE);
        let title = self.s.task().map_or(
            if self.s.online {
                "暂无任务"
            } else {
                "Codex 离线"
            },
            |t| t.name.as_str(),
        );
        self.c.round(
            r(19., 477., 6., 6.),
            3.,
            if self.s.online { GREEN } else { FAINT },
        );
        self.text(r(32., 466., 350., 27.), title, Font::regular(11), SUB)?;
        if self.failed {
            self.text(
                r(381., 466., 217., 27.),
                "布置未能保存到本机",
                Font::regular(11).end(),
                ROSE,
            )?;
        } else if let Some(m) = self.s.current() {
            self.text(
                r(382., 466., 154., 27.),
                &format!("{} · {}", m.short_name(), m.state.label()),
                Font::regular(11).end(),
                HONEY,
            )?;
            self.plan
                .clocks
                .push((self.s.focus, r(539., 466., 66., 27.), false));
        }
        self.plan.add(r(13., 465., 598., 28.), Hit::Bees);
        self.text(
            r(617., 466., 75., 27.),
            if l.paused {
                "继续画面"
            } else {
                "暂停画面"
            },
            Font::strong(11).center(),
            SUB,
        )?;
        self.plan
            .add(r(615., 465., 78., 29.), Hit::Room(Act::Pause));
        Ok(())
    }
}
