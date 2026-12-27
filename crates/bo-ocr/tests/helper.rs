//! The helper program itself (only with the feature `helper`, which builds it).
#![cfg(feature = "helper")]
use bo_ocr::{Grey, Reader};
use std::path::Path;

/// Letters of five by seven dots, enough for two words.
const LETTERS: [(char, [u8; 7]); 7] = [
    ('H', [17, 17, 17, 31, 17, 17, 17]),
    ('E', [31, 16, 16, 30, 16, 16, 31]),
    ('L', [16, 16, 16, 16, 16, 16, 31]),
    ('O', [14, 17, 17, 17, 17, 17, 14]),
    ('T', [31, 4, 4, 4, 4, 4, 4]),
    ('X', [17, 17, 10, 4, 10, 17, 17]),
    (' ', [0; 7]),
];

#[test]
fn pages_are_read_one_after_the_other() {
    const W: usize = 900;
    const H: usize = 200;
    const Z: usize = 6;
    let mut dots = vec![255_u8; W * H];
    for (k, c) in "HELLO TEXT".chars().enumerate() {
        let rows = LETTERS.iter().find(|l| l.0 == c).expect("letter").1;
        for y in 0..7 * Z {
            for x in 0..5 * Z {
                if rows[y / Z] >> (4 - x / Z) & 1 == 1 {
                    dots[(80 + y) * W + 100 + k * 7 * Z + x] = 0;
                }
            }
        }
    }
    let mut r = Reader::start(Path::new(env!("BLUEOCR")), &["eng", "vie"]).expect("starts");
    let g = Grey {
        width: W,
        height: H,
        dots: &dots,
        dpi: 300,
    };
    for _ in 0..2 {
        let lines = r.read(&g).expect("reads");
        let words: Vec<&str> = lines
            .iter()
            .flat_map(|l| &l.words)
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(words, ["HELLO", "TEXT"]);
        let first = lines[0].words[0].rect;
        assert!(
            (first[0] - 100.0).abs() < 4.0 && (first[1] - 80.0).abs() < 4.0,
            "{first:?}"
        );
    }
    let white = vec![255_u8; W * H];
    assert_eq!(r.read(&Grey { dots: &white, ..g }).expect("reads").len(), 0);
    // Stopped from outside, the reading fails instead of waiting.
    r.stopper().stop();
    assert!(r.read(&g).is_err());
}
