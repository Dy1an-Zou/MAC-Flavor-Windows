//! The live membership stays current during playback. Only the highlighted
//! relationship moves through actual recorded events, oldest to newest.
use super::super::model::Activity;
use super::*;
impl Painter<'_, '_> {
    fn active_event(&self) -> Option<usize> {
        self.event.or_else(|| {
            let member = self.s.current().filter(|m| self.s.locked && !m.queen);
            self.s
                .events
                .iter()
                .position(|e| member.is_none_or(|m| e.involves(&m.path)))
        })
    }
    fn edge(&mut self, a: (f32, f32), b: (f32, f32), e: &Activity) -> Result<()> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len < 100. {
            return Ok(());
        }
        let (x, y) = (dx / len, dy / len);
        let color = match e.action {
            Action::Report | Action::Message => ICE,
            Action::Return | Action::Deliver => GREEN,
            Action::Stop => ROSE,
            _ => GOLD,
        };
        let point = |s: f32, t: f32| (a.0 + x * s - y * t, a.1 + y * s + x * t);
        let tip = len - 48.;
        self.c.polygon(
            &[
                point(47., -1.3),
                point(tip - 8., -1.3),
                point(tip - 8., -5.),
                point(tip, 0.),
                point(tip - 8., 5.),
                point(tip - 8., 1.3),
                point(47., 1.3),
            ],
            color,
            0.,
        )
    }
    pub(super) fn hive(&mut self, page: usize, pages: usize) -> Result<()> {
        let r = Rect::new;
        let s = self.s;
        let workers = s.members.len().saturating_sub(1);
        let separate = s.members.iter().filter(|m| m.independent()).count();
        let working = s
            .members
            .iter()
            .filter(|m| m.state == State::Working)
            .count();
        let count = workers.saturating_sub(page * PER).min(PER);
        let heading = match (separate, workers.saturating_sub(separate)) {
            (0, 0) => "Codex 蜂群".to_owned(),
            (0, n) => format!("{n} 个子智能体"),
            (n, 0) => format!("{n} 个独立任务"),
            (n, m) => format!("{n} 个任务 · {m} 个智能体"),
        };
        self.c.round(r(0., 48., WIDTH, 43.), 0., 0xff361c17);
        self.text(r(16., 49., 147., 40.), &heading, Font::strong(13), HONEY)?;
        self.text(
            r(161., 49., 83., 40.),
            &format!("{working} 位工作中"),
            Font::regular(11),
            SUB,
        )?;
        self.pager(244., 58., page, pages)?;
        self.text(r(368., 50., 126., 38.), "成员动态", Font::strong(13), INK)?;
        self.text(r(525., 50., 59., 38.), "本轮用时", Font::regular(11), SUB)?;
        if s.members.is_empty() {
            self.text(r(589., 50., 94., 38.), "--:--", Font::strong(17), SUB)?;
        } else {
            self.plan.clocks.push((0, r(590., 50., 98., 38.), true));
        }
        self.c.round(r(0., 91., 356., 356.), 0., 0xff3a1e17);
        self.pattern(r(1., 91., 354., 356.), 0x21ed9d4a)?;
        self.c.round(r(355., 91., 1., 356.), 0., LINE);
        let center = (178., 272.);
        let positions = [
            (296., 272.),
            (237., 374.),
            (119., 374.),
            (60., 272.),
            (119., 170.),
            (237., 170.),
        ];
        let order = match count {
            1 => [0, 5, 4, 3, 2, 1],
            2 => [0, 3, 5, 4, 2, 1],
            3 => [5, 3, 1, 2, 4, 0],
            4 => [5, 1, 4, 2, 0, 3],
            _ => [5, 0, 1, 2, 3, 4],
        };
        let mut cells = [None; 6];
        for (n, &slot) in order.iter().take(count).enumerate() {
            cells[slot] = Some(1 + page * PER + n);
        }
        let selected = self.active_event();
        if let Some(event) = selected.and_then(|i| s.events.get(i)) {
            let position = |path: &str| {
                if path == "/root" {
                    Some(center)
                } else {
                    cells
                        .iter()
                        .position(|v| v.is_some_and(|k| s.members[k].path == path))
                        .map(|k| positions[k])
                }
            };
            if let (Some(a), Some(b)) = (position(&event.from), position(&event.to)) {
                self.edge(a, b, event)?;
            }
        }
        for (k, (x, y)) in positions.into_iter().enumerate() {
            self.cell(x, y, cells[k])?;
        }
        self.cell(center.0, center.1, (!s.members.is_empty()).then_some(0))?;
        if s.locked {
            self.button(
                r(11., 97., 92., 24.),
                "恢复自动跟拍",
                Hit::AutoFollow,
                false,
            )?;
        } else {
            self.text(
                r(14., 96., 230., 23.),
                "点一只蜂，锁定跟拍",
                Font::regular(11),
                SUB,
            )?;
        }
        if self.event.is_some() {
            self.text(
                r(217., 96., 127., 23.),
                "调度回放",
                Font::strong(11).end(),
                GOLD,
            )?;
        }
        let start = 1 + page * PER;
        let members = std::iter::once(0).chain(start..start + count);
        for (row, index) in members.enumerate() {
            let Some(m) = s.members.get(index) else {
                continue;
            };
            let y = 98. + row as f32 * 28.;
            let active = index == s.focus;
            if active {
                self.c.round(r(364., y, 330., 27.), 6., 0xff58301e);
            }
            self.c
                .pixel_image(r(371., y + 3., 21., 21.), self.image(m, index))?;
            self.text(
                r(400., y, 150., 27.),
                m.short_name(),
                Font::strong(12),
                if active { HONEY } else { INK },
            )?;
            self.text(
                r(552., y, 62., 27.),
                m.state.label(),
                Font::regular(11).center(),
                status(m.state),
            )?;
            self.plan.clocks.push((index, r(615., y, 71., 27.), false));
            self.plan.add(r(364., y, 330., 27.), Hit::Follow(index));
        }
        let after = 98. + (count + 1) as f32 * 28.;
        let Some(m) = s.current() else {
            self.text(
                r(369., 172., 318., 58.),
                if s.online {
                    "还没有可显示的任务"
                } else {
                    "暂时读不到本机 Codex 记录"
                },
                Font::regular(13).center(),
                SUB,
            )?;
            self.button(r(485., 247., 86., 28.), "重新读取", Hit::Refresh, false)?;
            return self.timeline();
        };
        let kind = if m.queen {
            "主控"
        } else if m.independent() {
            "独立任务"
        } else {
            "子智能体"
        };
        let h = if count >= 5 { 48. } else { 70. };
        self.c.round(r(366., after + 5., 326., h), 8., 0xff40221a);
        if let Some(e) = self.event.and_then(|i| s.events.get(i)) {
            self.text(
                r(377., after + 6., 306., 23.),
                &format!(
                    "{}　{} → {}",
                    e.action.label(),
                    s.name(&e.from),
                    s.name(&e.to)
                ),
                Font::strong(12),
                HONEY,
            )?;
            self.text(
                r(377., after + 27., 306., 23.),
                &format!("{}   ·   成员状态和用时保持实时", time(e.at)),
                Font::regular(11),
                SUB,
            )?;
            if h > 50. {
                self.text(
                    r(377., after + 47., 305., 24.),
                    &format!("正在跟拍 {}", m.short_name()),
                    Font::regular(11),
                    FAINT,
                )?;
            }
        } else {
            self.text(
                r(377., after + 6., 306., 23.),
                &format!("跟拍  {}  ·  {}", m.short_name(), kind),
                Font::strong(12),
                HONEY,
            )?;
            let desc = if m.activity.is_empty() {
                m.state.label()
            } else {
                m.activity
            };
            let details = if m.updated > 0 {
                format!("{desc}   ·   更新于 {}", time(m.updated))
            } else {
                desc.to_owned()
            };
            self.text(
                r(377., after + 27., 306., 23.),
                &details,
                Font::regular(11),
                SUB,
            )?;
            if h > 50. {
                let detail = if m.queen && workers == 0 {
                    "蜂后独自处理这一轮"
                } else if m.queen {
                    "协调这组任务"
                } else {
                    &m.name
                };
                self.text(
                    r(377., after + 47., 305., 24.),
                    detail,
                    Font::regular(11),
                    FAINT,
                )?;
            }
        }
        let y = after + h + 10.;
        self.text(
            r(368., y, 125., 23.),
            if self.event.is_some() {
                "回放中的协作"
            } else if s.locked && !m.queen {
                "与它有关的协作"
            } else {
                "最近协作"
            },
            Font::strong(12),
            SUB,
        )?;
        if !s.events.is_empty() {
            self.text(
                r(584., y, 101., 23.),
                "全部记录  ›",
                Font::strong(11).end(),
                GOLD,
            )?;
            self.plan.add(r(580., y, 111., 25.), Hit::Log);
        }
        let Some(first) = selected else {
            self.text(
                r(369., y + 25., 314., 25.),
                "近期没有协作消息",
                Font::regular(12),
                FAINT,
            )?;
            return self.timeline();
        };
        let replay = (!m.queen && self.event.is_none())
            .then(|| {
                s.events.iter().find(|e| {
                    e.from == m.path
                        && e.to == "/root"
                        && matches!(
                            e.action,
                            Action::Deliver | Action::Return | Action::Message | Action::Report
                        )
                })
            })
            .flatten();
        let limit = if replay.is_some() { 413. } else { 444. };
        let mut row_y = y + 23.;
        for (i, e) in s.events.iter().enumerate().skip(first) {
            if row_y + 24. > limit {
                break;
            }
            if self.event.is_none() && s.locked && !m.queen && !e.involves(&m.path) {
                continue;
            }
            if i == first {
                self.c.round(r(366., row_y, 326., 25.), 5., 0xff49291d);
            }
            self.event(i, 372., row_y - 1., 311.)?;
            self.plan.add(r(366., row_y, 326., 25.), Hit::Scrub(i));
            row_y += 26.;
        }
        if let Some(e) = replay {
            let delivered = matches!(e.action, Action::Deliver | Action::Return);
            self.button(
                r(367., 414., 90., 26.),
                if delivered {
                    "重看交付"
                } else {
                    "重看汇报"
                },
                Hit::Replay(delivered),
                true,
            )?;
            self.text(
                r(470., 414., 214., 26.),
                &format!("{} · {}", time(e.at), m.short_name()),
                Font::regular(11),
                SUB,
            )?;
        }
        self.timeline()
    }
    fn timeline(&mut self) -> Result<()> {
        let r = Rect::new;
        self.c.round(r(0., 447., WIDTH, 1.), 0., LINE);
        let n = self.s.events.len();
        if n < 2 {
            self.text(
                r(16., 452., 666., 36.),
                "收到新的派工或回报后，可以在这里回看调度过程",
                Font::regular(12).center(),
                SUB,
            )?;
            return Ok(());
        }
        let index = self.event.unwrap_or_default();
        self.button(r(14., 456., 32., 30.), "‹", Hit::History(1), false)?;
        self.button(
            r(51., 456., 51., 30.),
            if self.playing { "暂停" } else { "回放" },
            Hit::Play,
            true,
        )?;
        self.button(r(107., 456., 32., 30.), "›", Hit::History(-1), false)?;
        let x = 158.;
        let w = 291.;
        let at = 1. - index as f32 / (n - 1) as f32;
        self.c.round(r(x, 469., w, 4.), 2., LINE);
        self.c.round(r(x, 469., w * at, 4.), 2., GOLD);
        self.c.round(r(x + w * at - 5., 466., 10., 10.), 5., HONEY);
        let step = w / (n - 1) as f32;
        for i in 0..n {
            let u = (x + step * (i as f32 - 0.5)).max(x - 8.);
            let v = (x + step * (i as f32 + 0.5)).min(x + w + 8.);
            self.plan.add(r(u, 455., v - u, 32.), Hit::Scrub(n - 1 - i));
        }
        self.text(
            r(465., 454., 68., 34.),
            &format!("{} / {n}", n - index),
            Font::regular(12).center(),
            SUB,
        )?;
        self.button(
            r(535., 456., 50., 30.),
            ["1×", "2×", "0.5×"][self.speed],
            Hit::Speed,
            false,
        )?;
        self.button(
            r(594., 456., 96., 30.),
            if self.event.is_some() {
                "回到实时"
            } else {
                "实时调度"
            },
            Hit::History(0),
            self.event.is_none(),
        )?;
        Ok(())
    }
}
