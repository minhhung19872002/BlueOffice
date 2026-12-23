//! Tiles of the preset patterns (ECMA-376 Part 1, §20.1.10.51 ST_PresetPatternVal): 8 × 8
//! pixels, repeated. The pictures are BlueOffice's own, drawn after what the names say.

/// The presets offered by a pattern gallery, in reading order.
pub const PRESETS: [&str; 48] = [
    "pct5",
    "pct10",
    "pct20",
    "pct25",
    "pct30",
    "pct40",
    "pct50",
    "pct60",
    "pct70",
    "pct75",
    "pct80",
    "pct90",
    "ltDnDiag",
    "ltUpDiag",
    "dkDnDiag",
    "dkUpDiag",
    "wdDnDiag",
    "wdUpDiag",
    "ltVert",
    "ltHorz",
    "narVert",
    "narHorz",
    "dkVert",
    "dkHorz",
    "dashDnDiag",
    "dashUpDiag",
    "dashHorz",
    "dashVert",
    "smConfetti",
    "lgConfetti",
    "zigZag",
    "wave",
    "diagBrick",
    "horzBrick",
    "weave",
    "plaid",
    "divot",
    "dotGrid",
    "dotDmnd",
    "shingle",
    "trellis",
    "sphere",
    "smGrid",
    "lgGrid",
    "smCheck",
    "lgCheck",
    "openDmnd",
    "solidDmnd",
];

/// Where the pixel `(x, y)` comes in an ordered dither of 64 steps.
fn dither(x: usize, y: usize) -> usize {
    (0..3).fold(0, |v, i| {
        let (a, b) = ((x >> i) & 1, (y >> i) & 1);
        v * 4 + ((a ^ b) * 2 + b)
    })
}

/// The tile of `preset`: bit 7 of a row is its left pixel, set bits are the foreground.
pub fn tile(preset: &str) -> Option<[u8; 8]> {
    if let Some(p) = preset.strip_prefix("pct") {
        let n = p.parse::<usize>().ok().filter(|n| (1..=99).contains(n))?;
        return Some(draw(|x, y| dither(x, y) * 100 < n * 64));
    }
    let up = |x: usize, y: usize| (x + y) % 8;
    let down = |x: usize, y: usize| (x + 8 - y) % 8;
    Some(match preset {
        "horz" | "wdHorz" => draw(|_, y| y == 0),
        "vert" | "wdVert" => draw(|x, _| x == 0),
        "ltHorz" => draw(|_, y| y % 4 == 0),
        "ltVert" => draw(|x, _| x % 4 == 0),
        "narHorz" => draw(|_, y| y % 2 == 0),
        "narVert" => draw(|x, _| x % 2 == 0),
        "dkHorz" => draw(|_, y| y % 4 < 2),
        "dkVert" => draw(|x, _| x % 4 < 2),
        "dnDiag" => draw(|x, y| down(x, y) == 0),
        "upDiag" => draw(|x, y| up(x, y) == 7),
        "ltDnDiag" => draw(|x, y| down(x, y) % 4 == 0),
        "ltUpDiag" => draw(|x, y| up(x, y) % 4 == 3),
        "dkDnDiag" => draw(|x, y| down(x, y) % 4 < 2),
        "dkUpDiag" => draw(|x, y| up(x, y) % 4 > 1),
        "wdDnDiag" => draw(|x, y| down(x, y) < 3),
        "wdUpDiag" => draw(|x, y| up(x, y) > 4),
        "cross" | "lgGrid" => draw(|x, y| x == 0 || y == 0),
        "smGrid" => draw(|x, y| x % 4 == 0 || y % 4 == 0),
        "diagCross" | "openDmnd" => draw(|x, y| down(x, y) == 0 || up(x, y) == 7),
        "smCheck" => draw(|x, y| (x / 2 + y / 2) % 2 == 0),
        "lgCheck" => draw(|x, y| (x / 4 + y / 4) % 2 == 0),
        "dotGrid" => draw(|x, y| (x == 0 && y % 2 == 0) || (y == 0 && x % 2 == 0)),
        "dotDmnd" => draw(|x, y| y % 2 == 0 && (x == y || (x + y) % 8 == 0)),
        "dashHorz" => [0xF0, 0, 0, 0, 0x0F, 0, 0, 0],
        "dashVert" => [0x80, 0x80, 0x80, 0x80, 0x08, 0x08, 0x08, 0x08],
        "dashDnDiag" => [0, 0, 0x88, 0x44, 0x22, 0x11, 0, 0],
        "dashUpDiag" => [0, 0, 0x11, 0x22, 0x44, 0x88, 0, 0],
        "smConfetti" => [0x80, 0x08, 0x40, 0x02, 0x10, 0x01, 0x20, 0x04],
        "lgConfetti" => [0xC1, 0xC6, 0x06, 0x30, 0x33, 0x03, 0x60, 0x6C],
        "zigZag" => [0x81, 0x42, 0x24, 0x18, 0x81, 0x42, 0x24, 0x18],
        "wave" => [0, 0x18, 0x25, 0xC0, 0, 0x18, 0x25, 0xC0],
        "diagBrick" => [0x01, 0x02, 0x04, 0x08, 0x18, 0x24, 0x42, 0x81],
        "horzBrick" => [0xFF, 0x80, 0x80, 0x80, 0xFF, 0x08, 0x08, 0x08],
        "weave" => [0x88, 0x54, 0x22, 0x45, 0x88, 0x15, 0x22, 0x51],
        "plaid" => [0xAA, 0x55, 0xAA, 0x55, 0xF0, 0xF0, 0xF0, 0xF0],
        "divot" => [0, 0x10, 0x08, 0x10, 0, 0x01, 0x80, 0x01],
        "shingle" => [0x03, 0x84, 0x48, 0x30, 0x0C, 0x02, 0x01, 0x01],
        "trellis" => [0xFF, 0x66, 0xFF, 0x99, 0xFF, 0x66, 0xFF, 0x99],
        "sphere" => [0x77, 0x98, 0xF8, 0xF8, 0x77, 0x89, 0x8F, 0x8F],
        "solidDmnd" => [0x10, 0x38, 0x7C, 0xFE, 0x7C, 0x38, 0x10, 0],
        _ => return None,
    })
}

fn draw(on: impl Fn(usize, usize) -> bool) -> [u8; 8] {
    std::array::from_fn(|y| (0..8).fold(0, |row, x| row << 1 | u8::from(on(x, y))))
}

/// How much of `tile` is foreground (0 to 1).
pub fn coverage(tile: [u8; 8]) -> f64 {
    f64::from(tile.iter().map(|r| r.count_ones()).sum::<u32>()) / 64.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_its_own_picture() {
        let mut seen = std::collections::BTreeSet::new();
        for p in PRESETS {
            let t = tile(p);
            assert!(t.is_some(), "{p}");
            assert!(seen.insert(t), "{p} looks like another preset");
        }
        assert_eq!(tile("nothing"), None);
        assert_eq!(tile("pct200"), None);
    }

    #[test]
    fn a_percentage_covers_that_much() {
        for (p, n) in [
            ("pct5", 0.05),
            ("pct25", 0.25),
            ("pct50", 0.5),
            ("pct90", 0.9),
        ] {
            let k = tile(p).map_or(0.0, coverage);
            assert!((k - n).abs() < 0.02, "{p}: {k}");
        }
    }
}
