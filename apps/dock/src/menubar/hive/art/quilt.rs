//! A folded duvet in dorm coordinates. The pillow stays visible through x=16.
use muelle_shell::icons::IconImage;

// Rows 0..4 are the rolled top. Rows 4..8 unfold beneath it as the bee
// burrows in. The lower six rows always stay pinned to the mattress.
const DUVET: [&[u8; 21]; 14] = [
    b".....AAAAAAAAAAAA....",
    b"...AANAHHHHHHHHHHAA..",
    b"..ANNMAIHHHHIIHHHHHA.",
    b".ANMLAGGGHGGGGGGHHGA.",
    b".AMLKAGGGFGGGHGGGFFDA",
    b".AMJKAFGFGGFFGGFFFEDA",
    b".ALKAEEEEFFEEFFFEEEDA",
    b".ALKAEEEEFEDEEFEEEEDA",
    b".AMLAEEEEEEEFEEEEEECA",
    b"AMLLKAEEEDEEEEEEEEEDA",
    b"AJMLOADEEEEEEEDEEEEDA",
    b".AJLKAEEEDDEEEDEEEDCA",
    b".ALJAAGHGGDDDGHGGFCCA",
    b"..AAABBBBBGHGBBBBBBA.",
];

pub(super) fn draw(queen: bool, peak: i32, lift: i32) -> IconImage {
    // A–I shade the fabric. J–P are shared satin, piping and starlight.
    let mut colors: [u32; 16] = [
        0x29162c, 0x134458, 0x286175, 0x288178, 0x3b9993, 0x32a58c, 0x55c39b, 0x8adbab, 0xc9f2c9,
        0xffb962, 0xe18a47, 0xffda87, 0xffebbb, 0xfffeea, 0xffcb60, 0xfff498,
    ];
    if queen {
        colors[..9].copy_from_slice(&[
            0x29162c, 0x432139, 0x7f1646, 0xad3158, 0xea5571, 0xf87184, 0xff96a6, 0xffbebb,
            0xffded1,
        ]);
    }
    let mut image = IconImage {
        width: 40,
        height: 20,
        bgra: vec![0; 40 * 20 * 4],
    };
    let mut stitch = |x: i32, y: i32, thread: u8| {
        if thread == b'.' {
            return;
        }

        let offset = ((40 * y + x) * 4) as usize;
        let bgra = (0xff000000 | colors[usize::from(thread - b'A')]).to_le_bytes();
        image.bgra[offset..offset + 4].copy_from_slice(&bgra);
    };

    // Work in the left-facing pose. Drop one pixel every three columns
    // outside the rounded crest. The caller mirrors the finished cell.
    let peak = peak.clamp(16, 36);
    let lift = lift.clamp(0, 4);
    let rise = |x: i32| (lift - ((x - peak).abs() - 1).max(0) / 3).max(0);
    for x in 16..=36 {
        let top = 10 - rise(x);
        for y in top..20 {
            let row = if y < top + 4 { y - top } else { y - 6 };
            stitch(x, y, DUVET[row as usize][(x - 16) as usize]);
        }
    }

    // Embroidery moves with the cloth without stretching the star shapes.
    for (x, y) in [(23, 15), (28, 14), (33, 15)] {
        let y = y - (rise(x) + 1) / 2;
        stitch(x, y, b'N');
        stitch(x - 1, y, b'P');
        stitch(x + 1, y, b'P');
        stitch(x, y - 1, b'P');
        stitch(x, y + 1, b'O');
    }
    for (x, y) in [(25, 12), (31, 12), (30, 16)] {
        stitch(x, y - rise(x), b'P');
    }
    image
}
