//! 虾条, the cream cat with sunglasses. Pixel rows from the ten
//! LibreSprite poses, kept in the same cell format as the other pets.
//! 1 outline, 2 fur, 3 cream, 4 lenses, 5 glint, 6 blush, 7 stripes, 8 tongue.
use super::{Face, Patch, Pet};

pub(super) const XIATIAO: Pet = Pet {
    half: &[
        ".....11..........11.......",
        "....1261........1621......",
        "....1266111111116621......",
        "...122627222222726221.....",
        "..12222272233227222221....",
        "..12222722333322722221....",
        "..12222223333332222221....",
        "..12444444433444444421....",
        "..14444545444444545441....",
        "111244545443344545442111..",
        "..12344444333344444321....",
        "111233333333333333332111..",
        "..12366331311313366321.11.",
        "..122333331331333332211331",
        "..122333333333333332211321",
        "...122333333333333221.1221",
        "...1221333133133312212221.",
        "...111133311113331111111..",
        "......1111....1111........",
    ],
    patches: &[],
    step: &[(17, 6, &["1111", "    "])],
    face: |_| (&[], &[]),
    pose,
};
fn pose(face: Face, _step: bool) -> &'static [Patch] {
    match face {
        Face::Neutral => &[],
        Face::Happy => &[(
            6,
            0,
            &[
                "..12444444433444444421....",
                "..14444545444444545441....",
                "..12445454433445454421....",
                "111234444433334444432111..",
                "..12333333333333333321....",
                "111236633311113336632111..",
                "..12333333188133333321.11.",
                "..122333333113333332211331",
            ],
        )],
        Face::Love => &[(
            6,
            0,
            &[
                "..12444444433444444421....",
                "..14446464444446464441....",
                "..12446664433446664421....",
                "111234464433334464432111..",
                "..12334443333334443321....",
                "111236663311113366632111..",
                "..12333333188133333321.11.",
                "..122333333113333332211331",
            ],
        )],
        Face::Sad => &[(
            8,
            0,
            &[
                "..14444344444444344441....",
                "111244344443344443442111..",
                "..12344444333344444321....",
                "111233333333333b33332111..",
                "..1236633331133b366321.11.",
            ],
        )],
        Face::Sleep => &[(
            8,
            0,
            &[
                "..14444444444444444441....",
                "111244333443344333442111..",
                "..12344444333344444321....",
                "111233333333333333332111..",
                "..12366333311333366321.11.",
                "..122333331661333332211331",
                "..122333333113333332211321",
            ],
        )],
    }
}
#[cfg(test)]
mod tests {
    use super::super::{Character, Face, pose_image, workout_image};
    use std::io::Cursor;
    fn rgba(src: &[u8], width: u32, height: u32) -> anyhow::Result<Vec<u8>> {
        let mut reader = png::Decoder::new(Cursor::new(src)).read_info()?;
        let mut data = vec![0; (width * height * 4) as usize];
        let info = reader.next_frame(&mut data)?;
        assert_eq!(
            (info.width, info.height, info.color_type),
            (width, height, png::ColorType::Rgba)
        );
        Ok(data)
    }
    #[test]
    fn every_sunglasses_pose_matches_the_approved_pixels() -> anyhow::Result<()> {
        let atlas = rgba(include_bytes!("xiatiao-poses.png"), 130, 38)?;
        for (i, face) in Face::ALL.into_iter().enumerate() {
            for step in [false, true] {
                let body = pose_image(Character::Xiatiao, face, step, 1);
                assert_eq!((body.width, body.height), (26, 19));
                for (p, px) in body.bgra.chunks_exact(4).enumerate() {
                    let index = ((usize::from(step) * 19 + p / 26) * 130 + i * 26 + p % 26) * 4;
                    let target = &atlas[index..index + 4];
                    assert_eq!(px[3], target[3]);
                    if px[3] != 0 {
                        assert_eq!(
                            &[px[2], px[1], px[0]],
                            &target[..3],
                            "{face:?} step={step} at {p}"
                        );
                    }
                }
                if !step {
                    assert_eq!(body.bgra, workout_image(Character::Xiatiao, face, 1).bgra);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn settings_and_the_menu_bar_use_the_same_pet() -> anyhow::Result<()> {
        let atlas = rgba(
            include_bytes!("../../../settings/src/assets/mascots/xiatiao.png"),
            728,
            76,
        )?;
        let poses = [
            (Face::Neutral, false),
            (Face::Sleep, false),
            (Face::Happy, false),
            (Face::Neutral, true),
            (Face::Happy, true),
            (Face::Love, false),
            (Face::Love, true),
        ];
        for (i, (face, step)) in poses.into_iter().enumerate() {
            let image = pose_image(Character::Xiatiao, face, step, 4);
            for (p, px) in image.bgra.chunks_exact(4).enumerate() {
                let index = ((p / 104) * 728 + i * 104 + p % 104) * 4;
                let rgba = &atlas[index..index + 4];
                assert_eq!(px[3], rgba[3]);
                if px[3] != 0 {
                    assert_eq!(&[px[2], px[1], px[0]], &rgba[..3]);
                }
            }
        }
        let workout = rgba(
            include_bytes!("../../../settings/src/assets/mascots/xiatiao-workout.png"),
            1600,
            810,
        )?;
        for frame in 0..144 {
            let drawn = (0..90).any(|y| {
                let offset = ((frame / 16 * 90 + y) * 1600 + frame % 16 * 100) * 4;
                workout[offset..offset + 400]
                    .chunks_exact(4)
                    .any(|p| p[3] > 0)
            });
            assert_eq!(drawn, frame < 133, "frame {frame}");
        }
        Ok(())
    }
}
