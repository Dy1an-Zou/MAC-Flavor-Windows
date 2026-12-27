//! Retain the atlas on the current D2D device. Only the 352 × 184 room
//! surface changes during flight. Never redraw the bar, text or task picker.
use super::super::art::{self, Art};
use super::{
    ARRIVE, DOOR, Decor, EXIT, Guest, HALL, HEIGHT as H, Journey, LAND, Life, Place, Pose, TOP,
    WIDTH as W, ease, lerp,
};
use crate::gfx::{
    Gfx,
    menu_canvas::{Atlas, Canvas, Rect, Texture},
};
use anyhow::Result;
use windows::UI::Composition::{
    CompositionBitmapInterpolationMode, CompositionStretch, SpriteVisual, VisualCollection,
};
use windows_numerics::{Vector2, Vector3};

#[derive(Default)]
pub(in crate::menubar::hive) struct Scene {
    surface: Texture,
    sprite: Option<SpriteVisual>,
    sheets: Option<Sheets>,
}
impl Scene {
    pub fn draw(&mut self, gfx: &Gfx, art: &Art, life: &Life) -> Result<()> {
        let brush = self.surface.update(gfx, (W as u32, H as u32), 1., |c| {
            if self.sheets.is_none() {
                self.sheets = Some(Sheets::new(c, art)?);
            }
            if let Some(atlas) = self.sheets.as_ref() {
                Frame {
                    c,
                    atlas,
                    life,
                    dx: 0.,
                    mirror: false,
                }
                .draw()?;
            }
            Ok(())
        })?;
        if self.sprite.is_none() {
            brush.SetStretch(CompositionStretch::Fill)?;
            brush
                .SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
            let sprite = gfx.compositor.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            self.sprite = Some(sprite);
        }
        Ok(())
    }
    pub fn mount(&self, children: &VisualCollection, s: f32) -> Result<()> {
        if let Some(sprite) = &self.sprite {
            let y = (TOP * s).round();
            sprite.SetOffset(Vector3::new(0., y, 0.))?;
            sprite.SetSize(Vector2::new(
                (W * 2. * s).round(),
                ((TOP + H * 2.) * s).round() - y,
            ))?;
            children.InsertAtTop(sprite)?;
        }
        Ok(())
    }
}

struct Sheets {
    bees: Atlas,
    things: Atlas,
    badges: Atlas,
    decor: Atlas,
    extras: Atlas,
    cabin: Atlas,
    morning: Atlas,
    twilight: Atlas,
    sunwax: Atlas,
    kitchen: Atlas,
    jazz: Atlas,
    theatre: Atlas,
    hallway: Atlas,
    branches: Atlas,
}
impl Sheets {
    fn new(c: &Canvas<'_>, art: &Art) -> Result<Self> {
        macro_rules! load {
            ($name:literal,$w:expr,$h:expr) => {
                c.atlas(&art::decode(
                    include_bytes!(concat!("../art/life/", $name, ".png")),
                    $w,
                    $h,
                )?)?
            };
        }
        Ok(Self {
            bees: c.atlas(&art.residents)?,
            things: c.atlas(&art.things)?,
            badges: load!("badges", 256, 96),
            decor: load!("decor", 384, 504),
            extras: load!("extras", 352, 256),
            cabin: load!("cabin", 352, 184),
            morning: load!("morning", 352, 184),
            twilight: load!("twilight", 352, 184),
            sunwax: load!("sunwax", 352, 184),
            kitchen: load!("kitchen", 352, 184),
            jazz: load!("jazz", 352, 184),
            theatre: load!("theatre", 352, 184),
            hallway: load!("hallway", 352, 184),
            branches: load!("branches", 352, 45),
        })
    }
}
struct Frame<'a, 'b> {
    c: &'a mut Canvas<'b>,
    atlas: &'a Sheets,
    life: &'a Life,
    dx: f32,
    mirror: bool,
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x.round(), y.round(), w.round(), h.round())
}
fn arc(t: f32) -> f32 {
    (std::f32::consts::PI * t).sin()
}
fn fade(t: f32) -> f32 {
    (t.min(1. - t) * 5.).clamp(0., 1.)
}
impl Frame<'_, '_> {
    fn dst(&self, mut r: Rect) -> Rect {
        if self.mirror {
            r.x = W - r.x - r.w;
        }
        r.x += self.dx;
        r
    }
    fn piece(&mut self, sheet: &Atlas, src: Rect, dst: Rect, right: bool, alpha: f32) {
        let d = self.dst(dst);
        if d.x < W && d.x + d.w > 0. && d.w > 0. && d.h > 0. && alpha > 0. {
            self.c
                .blit(sheet, src, d, self.mirror ^ right, alpha.min(1.));
        }
    }
    fn tile(&mut self, sheet: &Atlas, src: Rect, x: f32, y: f32) {
        self.piece(sheet, src, rect(x, y, src.w, src.h), false, 1.);
    }
    fn full(&mut self, sheet: &Atlas) {
        self.tile(sheet, rect(0., 0., W, H), 0., 0.);
    }
    fn scroll(&mut self, sheet: &Atlas, src: Rect, offset: f32, y: f32) {
        let x = -offset.round().rem_euclid(W);
        self.tile(sheet, src, x, y);
        if x != 0. {
            self.tile(sheet, src, x + W, y);
        }
    }
    fn pixel(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        let dst = self.dst(rect(x, y, w, h));
        self.c.round(dst, 0., color);
    }
    fn star(&mut self, x: f32, y: f32) {
        self.pixel(x - 1., y, 3., 1., 0xffffbe4c);
        self.pixel(x, y - 1., 1., 3., 0xffffbe4c);
        self.pixel(x, y, 1., 1., 0xffffffe4);
    }
    fn shine(&mut self, x: f32, y: f32, n: f32, phase: f32) {
        let u = (self.life.time * 0.3 + phase) % 1.;
        if u < 0.75 {
            self.pixel(x, y + u * n, 1., 3., 0xc0fffdaa);
        }
    }
    fn motes(&mut self, dx: f32) {
        let t = self.life.time;
        for i in 0..21 {
            let phase = i as f32;
            let x = (phase * 129. + (0.75 * t + phase).sin() * 5. + dx).rem_euclid(390.) - 19.;
            let y = 20. + (phase * 37. - t * (1. + phase % 4.)).rem_euclid(142.);
            if (1.6 * t + phase).sin() > 0.74 {
                self.star(x, y);
            } else if (0.9 * t + phase).sin() > -0.4 {
                self.pixel(x, y, 1., 1., 0xffffd38a);
            }
        }
    }
    fn shadow(&mut self, x: f32, y: f32, w: f32) {
        self.pixel(x - w + 3., y - 2., 2. * w - 6., 5., 0x4c200c24);
        self.pixel(x - w, y - 1., 2. * w, 3., 0x6918091e);
    }
    fn bee(
        &mut self,
        id: usize,
        x: f32,
        y: f32,
        size: f32,
        right: bool,
        pose: Option<u8>,
        pack: bool,
    ) {
        let t = self.life.time;
        let frame = pose.unwrap_or_else(|| ((t * 19. + id as f32 * 1.4) % 8.) as u8);
        let box_ = rect(x - size / 2., y - size / 2., size, size);
        let a = self.atlas;
        self.piece(
            &a.bees,
            rect(
                f32::from(frame) * 20.,
                id as f32 * 20.,
                20.,
                20.,
            ),
            box_,
            right,
            1.,
        );
        if pack {
            let xp = x + if right { -0.63 * size } else { 0.126 * size };
            self.piece(
                &a.badges,
                rect(136., 69., 16., 16.),
                rect(xp, y + size * 0.05, size * 0.57, size * 0.57),
                right,
                1.,
            );
        }
    }
    fn bubble(&mut self, x: f32, y: f32, icon: u8) {
        let y = y + (self.life.time * 4.).sin() * 1.3;
        self.pixel(x - 9., y - 9., 19., 19., 0xff2f1833);
        self.pixel(x - 11., y - 7., 23., 15., 0xff2f1833);
        self.pixel(x - 7., y - 11., 15., 23., 0xff2f1833);
        self.pixel(x - 9., y - 7., 19., 15., 0xfffff4d1);
        self.pixel(x - 7., y - 9., 15., 19., 0xfffff4d1);
        self.pixel(x - 4., y + 9., 5., 4., 0xfffff4d1);
        self.tile(
            &self.atlas.badges,
            rect(f32::from(icon) * 16., 0., 16., 16.),
            x - 8.,
            y - 8.,
        );
    }
    fn steam(&mut self, x: f32, y: f32) {
        let t = self.life.time;
        for j in 0..3 {
            let u = (t * 0.48 + j as f32 / 3.) % 1.;
            let color = (((1. - u) * 148.) as u32) << 24 | 0xfff6d8;
            for i in 0..4 {
                self.pixel(
                    x + (i as f32 * 0.9 + t * 3. + j as f32 * 4.).sin() * 1.4,
                    y - i as f32 - u * 12.,
                    2.,
                    1.,
                    color,
                );
            }
        }
    }
    fn sky(&mut self, offset: f32) {
        let day = self.life.prefs.day;
        self.scroll(
            if day {
                &self.atlas.morning
            } else {
                &self.atlas.twilight
            },
            rect(0., 0., W, H),
            offset,
            0.,
        );
        if !day {
            for i in 0..16 {
                if (self.life.time * 3. + i as f32 * 7.).sin() > 0.57 {
                    self.star(
                        ((i * 69 + 41) as f32 - offset).rem_euclid(W),
                        12. + (i * 47 % 65) as f32,
                    );
                }
            }
        }
    }
    fn walkers(&mut self, guest: Option<Guest>, friend: bool) {
        let t = self.life.time;
        let lap = t + 7.4;
        let f = lap % 10.9;
        if f < 2.8 && guest.is_none_or(|g| t - g.since > 3.) {
            let i = (lap / 10.9) as usize % 4;
            let right = i % 2 == 0;
            let mut id = [1, 4, 3, 2][i];
            if friend || guest.is_some_and(|g| id == g.id) {
                id = id % 4 + 1;
            }
            let x = lerp(105., 243., if right { f / 2.8 } else { 1. - f / 2.8 });
            self.bee(id, x, 53. + 5. * (3. * f).sin(), 17., right, None, true);
        }
        if let Some(g) = guest {
            let age = t - g.since;
            if age < 2.85 {
                self.bee(
                    g.id,
                    lerp(105., 245., age / 2.85),
                    81. - 12. * (2. * age).sin(),
                    22.,
                    true,
                    None,
                    true,
                );
            }
        }
    }
    fn guest(&mut self, g: Guest) {
        let t = self.life.time;
        let age = t - g.since;
        if !(2.72..=13.48).contains(&age) {
            return;
        }
        let f = ease((age - 2.72) / 1.85).min(1. - ease((age - 11.52) / 1.96));
        let x = lerp(307., 226., f) + (t * 1.2).sin() * 2.;
        let y = lerp(100., 116., f) - arc(f) * 24. + (t * 2.1).sin() * 2.;
        self.bee(g.id, x, y, 20. + 13. * f, age > 11.52, None, age < 4.2);
        if (5.0..8.1).contains(&age) {
            self.bubble(x + 14., y - 28., 5);
        }
        if (9.2..11.4).contains(&age) {
            self.bubble(x + 14., y - 29., 1);
        }
    }
    fn resting(&mut self) {
        let l = self.life;
        let t = l.time - l.since;
        let (x, y) = l.hero();
        let f = match l.pose {
            Pose::Sleeping => 1.,
            Pose::Settling => ease(t / 1.92),
            _ => 1. - ease(t / 1.65),
        };
        let pose = if f > 0.96 {
            Some(8)
        } else if f > 0.83 {
            Some(10)
        } else {
            None
        };
        self.bee(0, x, y, 40., l.pose == Pose::Waking, pose, false);
        if l.pose == Pose::Sleeping && t > 0.35 {
            for i in 0..3 {
                let u = (l.time * 0.35 + i as f32 / 3.) % 1.;
                let d = [7., 8., 12.][i];
                let k = 6. + i as f32;
                self.piece(
                    &self.atlas.things,
                    rect(16. + i as f32 * 16., 16., k, k),
                    rect(80. + u * 19., 78. - u * 27., d, d),
                    false,
                    fade(u),
                );
            }
        }
    }
    fn house(&mut self, friend: bool, open: f32, hero: bool) {
        let l = self.life;
        let a = self.atlas;
        let t = l.time;
        let other = Decor {
            look: [2, 2, 1, 1, 1, 1],
            ..Decor::default()
        };
        let decor = if friend { &other } else { l.decor() };
        let look = decor.look;
        let guest = if friend { None } else { l.guest };
        let age = guest.map_or(-1., |g| t - g.since);
        self.mirror = friend;
        self.sky(0.);
        self.walkers(guest, friend);
        self.full(&a.cabin);
        for (x, y, n, p) in [
            (37., 8., 11., 0.12),
            (243., 10., 14., 0.43),
            (317., 7., 9., 0.76),
        ] {
            self.shine(x, y, n, p);
        }
        for x in [94., 313.] {
            for i in 0..2 {
                let u = (t * 0.24 + x * 0.37 + i as f32 * 0.5) % 1.;
                let xx = x + 5. * i as f32 + (t * 3. + i as f32).sin();
                let y = 40. - u * 14.;
                self.pixel(xx, y, 2., 1., 0xfffff7b8);
                self.pixel(xx + 1., y + 2., 1., 1., 0xffffbe38);
            }
        }
        let lit = friend || l.lights;
        let glow = rect(f32::from(look[3]) * 128., 400., 79., 100.);
        if lit {
            self.piece(&a.decor, glow, rect(-13., 35., 79., 100.), false, 0.57);
        }
        for i in [2, 1, 5, 4, 3, 0] {
            let d = decor.bounds(i);
            let v = [0., 112., 160., 260., 310., 360.][i];
            self.piece(
                &a.decor,
                rect(f32::from(look[i]) * 128., v, d.w, d.h),
                d,
                false,
                1.,
            );
        }
        if lit {
            self.piece(
                &a.decor,
                glow,
                rect(-14., 36., 79., 100.),
                false,
                0.16 + 0.03 * (t * 1.8).sin(),
            );
        } else {
            self.pixel(0., 0., W, H, 0x4017103c);
        }
        let g_in = ((age - 2.21) / 0.68).min((4.8 - age) / 0.88);
        let g_out = ((age - 11.93) / 0.65).min((14. - age) / 0.56);
        let w = 45. * (1. - 0.91 * ease(open.max(g_in).max(g_out)));
        self.piece(
            &a.extras,
            rect(0., 0., 45., 72.),
            rect(284., 59., w, 72.),
            false,
            1.,
        );
        if hero && !friend && l.pose != Pose::Awake {
            self.resting();
        }
        self.tile(
            &a.decor,
            rect(f32::from(look[0]) * 128., 60., 100., 50.),
            39.,
            88.,
        );
        if look[4] == 0 {
            self.note(231., 70., (t * 0.33) % 1.);
        }
        self.steam(164., 102.);
        if l.prefs.day {
            self.full(&a.sunwax);
        }
        self.mirror = false;
        if friend {
            let x = 106. + (t * 1.3).sin() * 4.;
            let y = 103. + (t * 2.5).sin() * 4.;
            self.shadow(x, 143., 14.);
            self.bee(1, x, y, 36., true, None, false);
            if hero && (t - l.since < 3. || l.greet > t) {
                self.bubble(x - 18., y - 29., 5);
            }
        } else if let Some(g) = guest {
            self.guest(g);
        }
        if hero && (friend || l.pose == Pose::Awake) {
            let (x, y) = l.hero();
            self.shadow(x, 145., 16.);
            self.bee(
                0,
                x,
                y,
                40.,
                !friend && (age >= 2. || (0.46 * t).sin() > 0.),
                None,
                false,
            );
            if (7.1..10.).contains(&age) || l.greet > t {
                self.bubble(x - 18., y - 31., 5);
            }
        }
        if !friend {
            let mut props = [1, 2, 3];
            props.sort_by_key(|&i| decor.floor[i].map(|p| p.1));
            for i in props {
                if let Some((x, y)) = decor.floor[i] {
                    let (x, y) = (f32::from(x), f32::from(y));
                    self.shadow(x, y - 1., 14.);
                    self.tile(
                        &a.badges,
                        rect(156. + 32. * (i - 1) as f32, 54., 32., 40.),
                        x - 16.,
                        y - 40.,
                    );
                }
            }
            if let Some(e) = l.editor {
                for i in 0..6 {
                    let b = decor.bounds(i);
                    let x = b.x + b.w - 3.;
                    if e.item == i {
                        self.c.shape(b, 3., 0xffffdf80, 1.);
                    }
                    self.c.round(
                        rect(x - 4., b.y - 2., 9., 9.),
                        5.,
                        if e.item == i { 0xffffd574 } else { 0xed401e14 },
                    );
                    let ink = if e.item == i { 0xff542719 } else { 0xffffde82 };
                    self.pixel(x - 2., b.y + 2., 5., 1., ink);
                    self.pixel(x, b.y, 1., 5., ink);
                }
                if e.item == 6 {
                    for &(x, y) in decor.floor[1..].iter().flatten() {
                        self.c.shape(
                            rect(f32::from(x) - 16., f32::from(y) - 40., 32., 40.),
                            3.,
                            0xffffdf80,
                            1.,
                        );
                    }
                }
            }
        }
        self.motes(0.);
    }
    fn note(&mut self, x: f32, y: f32, t: f32) {
        let x = x + (self.life.time * 2.).sin() * 3.;
        let y = y - t * 23.;
        let color = (((fade(t) * 255.) as u32) << 24) | 0xffdf82;
        self.pixel(x, y, 2., 7., color);
        self.pixel(x - 3., y + 5., 4., 3., color);
        self.pixel(x, y, 4., 2., color);
    }
    fn cafe(&mut self, hero: bool) {
        let t = self.life.time;
        let a = self.atlas;
        self.sky(0.);
        if t % 12. < 3. {
            self.bee(
                4,
                238. - (t % 12.) * 47.,
                53. + (t * 3.).sin() * 6.,
                18.,
                false,
                None,
                false,
            );
        }
        self.full(&a.kitchen);
        self.shine(27., 9., 9., 0.2);
        self.shine(328., 10., 12., 0.7);
        if self.life.prefs.day {
            self.full(&a.sunwax);
        }
        self.tile(
            &a.extras,
            rect(197. + (t * 8.).floor() % 3. * 44., 0., 40., 32.),
            35.,
            83.,
        );
        self.bee(
            5,
            73. + (t * 1.5).sin() * 6.,
            83. + (t * 2.).sin() * 3.,
            32.,
            true,
            None,
            false,
        );
        self.bee(
            2,
            213.,
            100. + (t * 2.).sin() * 2.,
            34.,
            false,
            Some(((t * 3.) % 3.) as u8),
            false,
        );
        if hero {
            let (x, y) = self.life.hero();
            self.bee(0, x, y, 38., true, None, false);
        }
        self.tile(&a.extras, rect(52., 0., 140., 60.), 106., 102.);
        self.steam(143., 110.);
        self.steam(209., 110.);
        self.steam(175., 104.);
        if hero && (self.life.greet > t || t % 9. > 5.8) {
            self.bubble(125., 68., 5);
        }
        if t % 9. < 2.5 {
            self.bubble(229., 72., 1);
        }
        self.motes(0.);
    }
    fn pub_room(&mut self, hero: bool) {
        let t = self.life.time;
        self.full(&self.atlas.jazz);
        self.shine(107., 8., 12., 0.23);
        self.shine(234., 7., 9., 0.6);
        self.bee(
            5,
            84. + t.sin() * 5.,
            80. + (t * 2.).sin() * 3.,
            31.,
            true,
            None,
            false,
        );
        self.bee(4, 114., 109. + (t * 4.).sin() * 2., 35., true, None, false);
        self.bee(
            3,
            229.,
            107. + (t * 4. + 0.7).sin() * 3.,
            36.,
            false,
            None,
            false,
        );
        if hero {
            let (x, y) = self.life.hero();
            self.bee(0, x, y, 38., t.sin() > 0., None, false);
        }
        for (i, x) in [74., 244., 260., 103.].into_iter().enumerate() {
            self.note(x, 103., (t * 0.49 + i as f32 / 4.) % 1.);
        }
        if self.life.greet > t && hero {
            self.bubble(189., 76., 2);
            self.bubble(241., 73., 2);
        }
        self.motes(0.);
    }
    fn movie(&mut self) {
        let t = self.life.time;
        let a = self.atlas;
        let train = self.life.film;
        self.scroll(
            if train { &a.morning } else { &a.twilight },
            rect(0., 20., W, 97.),
            t * if train { -7. } else { 7. },
            14.,
        );
        for i in 0..3 {
            let x = 30. + (i as f32 * 109. - t * 14.).rem_euclid(311.);
            self.piece(
                &a.extras,
                rect(50. + 46. * i as f32, 88., 43., 30.),
                rect(x, 25. + i as f32 * 12., 43., 30.),
                false,
                0.57,
            );
        }
        self.scroll(&a.extras, rect(0., 141., W, 46.), t * 19., 67.);
        if train {
            self.scroll(&a.extras, rect(0., 141., W, 46.), t * 19., 58.);
            let x = 120. + (t * 0.8).sin() * 45.;
            self.tile(&a.extras, rect(1., 188., 95., 30.), x, 66.);
            for i in 0..3 {
                self.piece(
                    &a.extras,
                    rect(50., 92., 43., 25.),
                    rect(x + 63. - 12. * i as f32, 61. - 8. * i as f32, 23., 12.),
                    false,
                    0.46,
                );
            }
        } else {
            let x = 174. + 42. * (t * 0.34).sin();
            let y = 31. + 9. * (t * 1.8).sin();
            self.tile(&a.extras, rect(1., 84., 48., 57.), x - 24., y);
            self.bee(2, x - 25., y + 41., 16., true, None, false);
            self.bee(1, x + 29., y + 32., 15., false, None, false);
        }
        for y in (19..106).step_by(3) {
            self.pixel(72., y as f32, 208., 1., 0x1c382952);
        }
    }
    fn cinema(&mut self, hero: bool) -> Result<()> {
        let t = self.life.time;
        let atlas = self.atlas;
        let life = self.life;
        self.full(&atlas.theatre);
        let dx = self.dx;
        self.c.clip(rect(dx + 72., 19., 208., 87.), |c| {
            Frame {
                c,
                atlas,
                life,
                dx,
                mirror: false,
            }
            .movie();
            Ok(())
        })?;
        self.bee(
            4,
            68.,
            121. + (t * 2.).sin() * 2.,
            29.,
            true,
            Some(0),
            false,
        );
        self.bee(
            1,
            277.,
            122. + (t * 2.).sin() * 2.,
            28.,
            false,
            Some(0),
            false,
        );
        self.bee(3, 198., 135. + t.sin() * 2., 31., false, Some(1), false);
        if hero {
            let (x, y) = self.life.hero();
            self.bee(0, x, y, 36., true, Some(0), false);
        }
        self.piece(
            &atlas.extras,
            rect(105., 197., 31., 37.),
            rect(160., 128., 26., 31.),
            false,
            1.,
        );
        self.tile(&atlas.theatre, rect(0., 154., W, 30.), 0., 154.);
        Ok(())
    }
    fn room(&mut self, place: Place, open: f32, hero: bool) -> Result<()> {
        match place {
            Place::Home | Place::Neighbor => self.house(place == Place::Neighbor, open, hero),
            Place::Cafe => self.cafe(hero),
            Place::Pub => self.pub_room(hero),
            Place::Cinema => self.cinema(hero)?,
            Place::Hall => self.hall(0.),
        }
        Ok(())
    }
    fn hall(&mut self, d: f32) {
        let t = self.life.time;
        self.sky(d * 0.12);
        for j in 0..6 {
            let right = j % 2 == 1;
            let x = (150. * j as f32 - 0.47 * d + t * if right { 22. } else { -32. })
                .rem_euclid(460.)
                - 40.;
            self.bee(
                1 + j % 4,
                x,
                48. + (j * 43 % 45) as f32 + (t * 3. + j as f32).sin() * 3.,
                14. + (j % 3) as f32 * 3.,
                right,
                None,
                false,
            );
        }
        self.scroll(&self.atlas.hallway, rect(0., 0., W, H), d, 0.);
        for i in 0..2 {
            let x = (156. + 176. * i as f32 - d.round()).rem_euclid(W);
            for j in 0..4 {
                let f = (t * 0.7 + j as f32 * 0.25) % 1.;
                self.pixel(x - 4. + j as f32 * 2., 104. + 41. * f, 1., 5., 0xfffff599);
                if f < 0.72 {
                    self.pixel(
                        x - 6. - f * 30.,
                        155. + j as f32 * 2.,
                        12. + f * 60.,
                        1.,
                        0x88fffdab,
                    );
                }
            }
        }
        self.scroll(&self.atlas.branches, rect(0., 0., W, 36.), d * 1.4, 148.);
        self.motes(-d * 1.2);
    }
    fn slide(&mut self, place: Place, x: f32, open: f32) -> Result<()> {
        let dx = x.round();
        if dx.abs() >= W {
            return Ok(());
        }
        let atlas = self.atlas;
        let life = self.life;
        self.c.clip(rect(dx, 0., W, H), |c| {
            Frame {
                c,
                atlas,
                life,
                dx,
                mirror: false,
            }
            .room(place, open, false)
        })
    }
    fn travel(&mut self, j: Journey) -> Result<()> {
        let t = self.life.time - j.start;
        let d = j.dir;
        let enter = ease((t - DOOR) / (HALL - DOOR));
        let leave = ease((t - EXIT) / (ARRIVE - EXIT));
        if enter > 0. && leave < 1. {
            self.hall((t - DOOR) * d * 60.);
        }
        if enter < 1. {
            self.slide(
                j.from,
                -d * enter * W,
                ((t - 0.57) / 0.68).min((HALL - t) / 1.54),
            )?;
        }
        if leave > 0. {
            self.slide(j.to, d * (1. - leave) * W, (ARRIVE + 0.94 - t) / 0.72)?;
        }
        let (x, y, size, right) = flight(j, t);
        self.shadow(x, 147., size * 0.39);
        if t > DOOR + 0.72 && t < ARRIVE - 0.8 {
            for i in 0..7 {
                let f = (self.life.time * 1.47 + i as f32 / 7.) % 1.;
                let u = x - d * (size * 0.47 + f * 43.);
                let v = y + 4. + (f * 5. + i as f32).sin() * 5.;
                if i % 3 == 0 {
                    self.star(u, v);
                } else {
                    self.pixel(u, v, 1., 1., 0xfffff4b7);
                }
            }
        }
        self.bee(0, x, y, size.round(), right, None, false);
        Ok(())
    }
    fn draw(&mut self) -> Result<()> {
        if let Some(j) = self
            .life
            .trip
            .filter(|_| self.life.follow && self.life.editor.is_none())
        {
            return self.travel(j);
        }
        let room = self.life.showing();
        self.room(room, 0., self.life.trip.is_none() && self.life.loc == room)
    }
}

fn flight(j: Journey, t: f32) -> (f32, f32, f32, bool) {
    let (sx, sy) = j.origin;
    let (ex, ey) = j.from.door(j.dir);
    let (ix, iy) = j.to.door(-j.dir);
    let (tx, ty) = j.to.spot();
    let (x, y, size, right) = if t <= DOOR {
        let f = ease(t / DOOR);
        (
            lerp(sx, ex, f),
            lerp(sy, ey, f) - arc(f) * 32.,
            lerp(39., 23., ease((t - 0.98) / 0.59)),
            ex > sx,
        )
    } else if t < EXIT {
        let f = ease((t - DOOR) / (HALL - DOOR));
        (
            lerp(ex, 176., f),
            lerp(ey, 88., f) - arc(f) * 13.,
            lerp(23., 40., f),
            j.dir > 0.,
        )
    } else if t < ARRIVE {
        let f = ease((t - EXIT) / (ARRIVE - EXIT));
        (
            lerp(176., ix, f),
            lerp(88., iy, f) - arc(f) * 11.,
            lerp(40., 24., f),
            j.dir > 0.,
        )
    } else {
        let f = ease((t - ARRIVE) / (LAND - ARRIVE));
        (
            lerp(ix, tx, f),
            lerp(iy, ty, f) - arc(f) * 28.,
            lerp(24., 39., ease(f * 1.8)),
            tx > ix,
        )
    };
    let bob = ease(t / 0.35) * ease((LAND - t) / 0.35);
    (
        x + (t * 2.6).sin() * 2. * bob,
        y + (t * 4.75).sin() * 2.7 * bob,
        size,
        right,
    )
}

#[cfg(test)]
#[test]
fn leave_from_current_position_then_follow_the_bee() {
    let j = Journey {
        from: Place::Home,
        to: Place::Cafe,
        origin: (114., 76.),
        start: 0.,
        dir: 1.,
    };
    assert_eq!(flight(j, 0.), (114., 76., 39., true));
    let (x, y, size, _) = flight(j, DOOR);
    assert!((x - 306.).abs() < 3. && (y - 100.).abs() < 3. && size <= 24.);
    let mut prev = flight(j, 0.);
    for i in 1..=767 {
        let t = i as f32 / 60.;
        let here = flight(j, t);
        if (HALL..=EXIT).contains(&t) {
            assert!((here.0 - 176.).abs() <= 2.1);
        }
        assert!((here.0 - prev.0).abs() < 4. && (here.1 - prev.1).abs() < 4.);
        prev = here;
    }
    assert!((prev.0 - 140.).abs() < 0.01);
}
