//! The atlas is authored in LibreSprite. Each source pixel becomes one
//! logical pixel before nearest-neighbour display scaling.
use crate::gfx::Gfx;
use anyhow::{Result, ensure};
use muelle_shell::icons::IconImage;
use std::{collections::HashMap, io::Cursor};
use windows::UI::Composition::{
    CompositionBitmapInterpolationMode, CompositionDrawingSurface, CompositionStretch, SpriteVisual,
};
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Part {
    Field(usize),
    Flight(bool, bool), // crown, facing right
    Settle(bool, bool),
    Pose(bool, bool, usize),
    Item(usize),
    Dorm(bool),
    Door(bool),
    Quilt(bool, bool),
    Z(usize),
}

pub(super) struct Art {
    pub(super) bees: IconImage,
    pub(super) residents: IconImage,
    pub(super) things: IconImage,
    dorm: IconImage,
    meadow: [IconImage; 3],
    pub worker: IconImage,
    pub queen: IconImage,
    pub snooze: IconImage,
    pub resting_queen: IconImage,
    surfaces: HashMap<Part, CompositionDrawingSurface>,
}

pub(super) fn decode(bytes: &[u8], w: u32, h: u32) -> Result<IconImage> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let mut bgra = vec![0; (w * h * 4) as usize];
    let frame = reader.next_frame(&mut bgra)?;
    ensure!(
        (frame.width, frame.height, frame.color_type) == (w, h, png::ColorType::Rgba),
        "Hive atlas dimensions"
    );
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        let a = pixel[3];
        if a == 255 {
            continue;
        }
        for c in &mut pixel[..3] {
            *c = ((u16::from(*c) * u16::from(a) + 127) / 255) as u8
        }
    }
    Ok(IconImage {
        width: w,
        height: h,
        bgra,
    })
}

pub(super) fn region(
    src: &IconImage,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    flip: bool,
) -> IconImage {
    let stride = src.width as usize;
    let mut bgra = Vec::with_capacity(w * h * 4);
    for row in y..y + h {
        for i in 0..w {
            let offset = (row * stride + (x + if flip { w - 1 - i } else { i }) % stride) * 4;
            bgra.extend_from_slice(&src.bgra[offset..offset + 4]);
        }
    }
    IconImage {
        width: w as u32,
        height: h as u32,
        bgra,
    }
}
/// A row per resident. Identify friends by the three wing shades already in
/// each frame, without adding pixels over antennae, legs or the room behind.
/// Row zero is Xiaokui, rows 1–4 are visitors and row five is the queen.
fn residents(bees: &IconImage) -> IconImage {
    let row = bees.width as usize * 20 * 4;
    let worker = &bees.bgra[..row];
    let mut bgra = Vec::with_capacity(6 * row);
    bgra.extend_from_slice(worker);
    for shades in [
        [0xa64a63u32, 0xef8991, 0xffcbb9], // peach
        [0x277d71, 0x66c5a1, 0xb9f2ce],    // mint
        [0x7056a2, 0xb497e9, 0xe4d1ff],    // lilac
        [0x3566a2, 0x5caff1, 0xb4eaff],    // sky
    ] {
        let start = bgra.len();
        bgra.extend_from_slice(worker);
        for p in bgra[start..].chunks_exact_mut(4) {
            let color = match p[..] {
                [0xab, 0x7a, 0x5f, 255] => shades[0],
                [0xcd, 0xb8, 0x93, 255] => shades[1],
                [0xdb, 0xd5, 0xb5, 255] => shades[2],
                _ => continue,
            };
            p[..3].copy_from_slice(&color.to_le_bytes()[..3]);
        }
    }
    bgra.extend_from_slice(&bees.bgra[row..]);
    IconImage {
        width: bees.width,
        height: 120,
        bgra,
    }
}

impl Art {
    pub fn load() -> Result<Self> {
        let bees = decode(include_bytes!("art/bees.png"), 280, 40)?;
        Ok(Self {
            residents: residents(&bees),
            worker: region(&bees, 0, 0, 20, 20, true),
            queen: region(&bees, 0, 20, 20, 20, false),
            snooze: region(&bees, 160, 0, 20, 20, true),
            resting_queen: region(&bees, 160, 20, 20, 20, false),
            bees,
            things: decode(include_bytes!("art/things.png"), 128, 48)?,
            dorm: decode(include_bytes!("art/dorm.png"), 164, 46)?,
            meadow: [
                decode(include_bytes!("art/far.png"), 560, 23)?,
                decode(include_bytes!("art/mid.png"), 560, 23)?,
                decode(include_bytes!("art/near.png"), 560, 23)?,
            ],
            surfaces: HashMap::new(),
        })
    }

    fn image(&self, part: Part) -> IconImage {
        match part {
            Part::Field(i) => region(&self.meadow[i], 0, 0, 1260, 23, false),
            Part::Pose(queen, right, index) => region(
                &self.bees,
                index * 20,
                usize::from(queen) * 20,
                20,
                20,
                right,
            ),
            Part::Item(index) => region(&self.things, index * 16, 0, 16, 16, false),
            Part::Dorm(right) => region(&self.dorm, 0, 0, 140, 23, right),
            Part::Door(right) => region(&self.dorm, 80, 23, 36, 23, right),
            Part::Quilt(queen, right) => {
                region(&self.dorm, usize::from(queen) * 40, 23, 40, 10, right)
            }
            Part::Z(i) => region(&self.things, 16 + 16 * i, 16, 6 + i, 6 + i, false),
            Part::Flight(queen, right) => self.strip(queen, right, &[0, 1, 2, 3, 4, 5, 6, 7, 0]),
            // A single finite 20 Hz strip. The last frame holds without a
            // hidden looping flight animation or a CPU-side transition timer.
            Part::Settle(queen, right) => self.strip(
                queen,
                right,
                &[
                    6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7,
                    0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 6, 7, 7, 0, 10, 10, 10, 11, 11,
                    11, 11, 11, 12, 12, 12, 13, 13, 13, 13, 13, 12, 12, 12, 8,
                ],
            ),
        }
    }

    fn strip(&self, queen: bool, right: bool, frames: &[usize]) -> IconImage {
        let width = frames.len() * 20;
        let mut data = Vec::with_capacity(width * 20 * 4);
        for y in (usize::from(queen) * 20)..(usize::from(queen) * 20 + 20) {
            for &frame in frames {
                let start = (self.bees.width as usize * y + 20 * frame) * 4;
                let row = &self.bees.bgra[start..start + 80];
                if right {
                    for p in row.chunks_exact(4).rev() {
                        data.extend_from_slice(p);
                    }
                } else {
                    data.extend_from_slice(row);
                }
            }
        }
        IconImage {
            width: width as u32,
            height: 20,
            bgra: data,
        }
    }

    pub fn sprite(&mut self, gfx: &Gfx, part: Part) -> Result<SpriteVisual> {
        if !self.surfaces.contains_key(&part) {
            let image = self.image(part);
            self.surfaces.insert(part, gfx.image_surface(&image)?);
        }
        let surface = &self.surfaces[&part];
        let c = &gfx.compositor;
        let brush = c.CreateSurfaceBrushWithSurface(surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        let sprite = c.CreateSpriteVisual()?;
        let size = surface.Size()?;
        sprite.SetSize(Vector2::new(size.Width, size.Height))?;
        sprite.SetBrush(&brush)?;
        Ok(sprite)
    }
}
