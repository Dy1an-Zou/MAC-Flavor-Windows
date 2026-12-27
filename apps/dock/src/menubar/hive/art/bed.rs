//! A whole bed cell is advanced by the compositor. The blanket and the
//! actor always share a frame, even if Windows skips a display refresh.
use super::{Art, IconImage, Part, quilt};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Bed {
    Burrow,
    Asleep,
    Wake,
}

const WIDTH: usize = 40;
const HEIGHT: usize = 20;
const PITCH: usize = WIDTH * 4;

// Local coordinates face the pillow on the left. Flip the finished cell
// (never the time axis) for a bee arriving from the opposite side.
#[derive(Clone, Copy)]
struct Pose {
    index: usize,
    x: usize,
    y: usize,
    inward: bool,
}

fn pose(index: usize, x: usize, y: usize, inward: bool) -> Option<Pose> {
    Some(Pose {
        index,
        x,
        y,
        inward,
    })
}

impl Bed {
    fn frame(self, frame: usize) -> (Option<Pose>, i32, i32) {
        match self {
            Self::Asleep => (pose(8, 6, 0, false), 22, 3),
            Self::Wake => match frame {
                0 => Self::Asleep.frame(0),
                1..=3 => (pose(11, 6, 0, false), 22, 3),
                4..=7 => (pose(10, (7 - frame) * 2, 0, false), 20, (7 - frame) as i32),
                _ => (None, 20, 0),
            },
            Self::Burrow => match frame {
                // A separate foreground flight crosses the doorway for 2 s.
                0..=39 => (None, 20, 0),
                40..=42 => (pose(10, 0, 0, true), 18, 0),
                43..=50 => {
                    let k = frame - 43;
                    (
                        pose(11, k * 2, (k / 2).min(3), true),
                        18 + k as i32 / 2,
                        (k as i32 + 1).min(4),
                    )
                }
                // The turn only happens after the entire bee has disappeared.
                // A small travelling rise in the cloth follows it around.
                51..=55 => (None, [23, 25, 26, 25, 23][frame - 51], 4),
                56..=61 => {
                    let k = 61 - frame;
                    (pose(11, 5 + 2 * k, k / 2, false), 21, 4)
                }
                62..=63 => (pose(11, 6, 0, false), 22, 3),
                _ => Self::Asleep.frame(0),
            },
        }
    }

    fn cell(self, art: &Art, queen: bool, frame: usize) -> IconImage {
        let (actor, peak, lift) = self.frame(frame);
        let mut cell = quilt::draw(queen, peak, lift);
        if let Some(a) = actor {
            let bee = art.image(Part::Pose(queen, a.inward, a.index));
            for (i, pixel) in bee.bgra.chunks_exact(4).enumerate() {
                let x = a.x + i % 20;
                let y = a.y + i / 20;
                // The far side of the opening also hides antennae, the
                // crown and folded wings. Nothing pokes out of the top.
                if y >= 18 || (x >= 17 + 11usize.saturating_sub(y) / 2 && a.y > 0) {
                    continue;
                }
                let j = (y * WIDTH + x) * 4;
                if cell.bgra[j + 3] == 0 && pixel[3] != 0 {
                    cell.bgra[j..j + 4].copy_from_slice(pixel);
                }
            }
        }
        cell
    }

    pub(super) fn strip(self, art: &Art, queen: bool, right: bool) -> IconImage {
        let count = match self {
            Self::Burrow => 65,
            Self::Asleep => 1,
            Self::Wake => 9,
        };
        let mut bgra = vec![0; PITCH * HEIGHT * count];
        for frame in 0..count {
            let cell = self.cell(art, queen, frame);
            for (y, row) in cell.bgra.chunks_exact(PITCH).enumerate() {
                let start = (y * count + frame) * PITCH;
                let dst = &mut bgra[start..start + PITCH];
                if right {
                    for (out, src) in dst.chunks_exact_mut(4).zip(row.rchunks_exact(4)) {
                        out.copy_from_slice(src);
                    }
                } else {
                    dst.copy_from_slice(row);
                }
            }
        }
        IconImage {
            width: (count * WIDTH) as u32,
            height: HEIGHT as u32,
            bgra,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burrow_hides_the_turn_and_keeps_the_hem_fixed() -> anyhow::Result<()> {
        let art = Art::load()?;
        for queen in [false, true] {
            let empty = Bed::Burrow.cell(&art, queen, 0);
            let sleeping = Bed::Asleep.cell(&art, queen, 0);
            let hem = 18 * PITCH;
            for t in 0..=64 {
                let cell = Bed::Burrow.cell(&art, queen, t);
                assert_eq!(&cell.bgra[hem..], &empty.bgra[hem..], "hem at {t}");
                let (_, peak, lift) = Bed::Burrow.frame(t);
                let quilt = quilt::draw(queen, peak, lift);
                if (51..=55).contains(&t) {
                    assert_eq!(cell.bgra, quilt.bgra);
                }
                if matches!(t, 43 | 61) {
                    assert_ne!(cell.bgra, quilt.bgra);
                }
            }
            assert_ne!(empty.bgra, sleeping.bgra);
            assert_eq!(Bed::Burrow.cell(&art, queen, 64).bgra, sleeping.bgra);
            assert_eq!(Bed::Wake.cell(&art, queen, 0).bgra, sleeping.bgra);
            assert_eq!(Bed::Wake.cell(&art, queen, 8).bgra, empty.bgra);
            for motion in [Bed::Burrow, Bed::Asleep, Bed::Wake] {
                let left = motion.strip(&art, queen, false);
                let right = motion.strip(&art, queen, true);
                for (a, b) in left
                    .bgra
                    .chunks_exact(PITCH)
                    .zip(right.bgra.chunks_exact(PITCH))
                {
                    assert!(a.chunks_exact(4).eq(b.rchunks_exact(4)));
                }
            }
        }
        Ok(())
    }
}
