//! Round 40: pages that were not scanned well get ready for the recognition: uneven light of a
//! photographed page is levelled, a red stamp over the text is taken away.
use crate::image::Image;
use crate::ocr39::GreyPage;

/// Paper as light as this after levelling.
const PAPER: f32 = 245.0;

/// Level the light when the paper is much darker in one place than in another.
pub(crate) fn level(page: &mut GreyPage) {
    let (w, h) = (page.width, page.height);
    // Cells a line and a half high: some paper is in each of them.
    let cell = (page.dpi as usize * 18 / 72).max(8);
    let (cols, rows) = (w.div_ceil(cell), h.div_ceil(cell));
    if cols < 4 || rows < 4 {
        return;
    }
    let mut paper = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            let mut n = [0_u32; 256];
            let mut all = 0;
            for y in (r * cell..((r + 1) * cell).min(h)).step_by(2) {
                for d in &page.dots[y * w + c * cell..y * w + ((c + 1) * cell).min(w)] {
                    n[usize::from(*d)] += 1;
                    all += 1;
                }
            }
            // The light dots of it, not the very lightest.
            let mut over = all * 15 / 100;
            let mut v = 255;
            while v > 0 && n[v] <= over {
                over -= n[v];
                v -= 1;
            }
            paper.push(v as f32);
        }
    }
    let mut sorted = paper.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |k: usize| sorted[(sorted.len() - 1) * k / 100];
    if at(95) - at(5) < 45.0 {
        return;
    }
    // Large dark letters leave a cell without paper: it has the light of those around it.
    let around = |l: &[f32], most: bool| -> Vec<f32> {
        (0..rows * cols)
            .map(|k| {
                let (r, c) = (k / cols, k % cols);
                let near = (r.saturating_sub(1)..(r + 2).min(rows))
                    .flat_map(|y| {
                        (c.saturating_sub(1)..(c + 2).min(cols)).map(move |x| y * cols + x)
                    })
                    .map(|k| l[k]);
                if most {
                    near.fold(0.0, f32::max)
                } else {
                    near.fold(255.0, f32::min)
                }
            })
            .collect()
    };
    let paper = around(&around(&paper, true), false);
    // Between the middles of the cells.
    let place = |v: usize, n: usize| {
        let p = ((v as f32 + 0.5) / cell as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let a = p.floor();
        (a as usize, (a as usize + 1).min(n - 1), p - a)
    };
    let across: Vec<_> = (0..w).map(|x| place(x, cols)).collect();
    for y in 0..h {
        let (a, b, f) = place(y, rows);
        let line: Vec<f32> = (0..cols)
            .map(|c| paper[a * cols + c] * (1.0 - f) + paper[b * cols + c] * f)
            .collect();
        for (d, (l, r, g)) in page.dots[y * w..(y + 1) * w].iter_mut().zip(&across) {
            let light = (line[*l] * (1.0 - g) + line[*r] * g).max(20.0);
            *d = (f32::from(*d) / light * PAPER).min(255.0) as u8;
        }
    }
}

fn red(p: &[u8]) -> bool {
    i32::from(p[0]) - i32::from(p[1].max(p[2])) > 25
}

/// `img`, shown at `dpi`, without the red stamps in it: a ring as large as a stamp is, and the
/// red inside it. Black letters under them stay, other red text does too.
pub(crate) fn without_stamps(img: &Image, dpi: f32) -> Option<Image> {
    let (w, h) = (img.width as usize, img.height as usize);
    // Blocks of about a point and a half.
    let b = ((dpi / 48.0).round() as usize).max(1);
    let (cols, rows) = (w.div_ceil(b), h.div_ceil(b));
    let mut on = vec![false; cols * rows];
    let mut any = 0_usize;
    for (y, line) in img.pixels.chunks_exact(w.max(1) * 4).enumerate() {
        for (x, p) in line.chunks_exact(4).enumerate() {
            if red(p) {
                let o = &mut on[y / b * cols + x / b];
                any += usize::from(!*o);
                *o = true;
            }
        }
    }
    if any < 40 || any * 4 > on.len() {
        return None;
    }
    let pt = b as f32 / dpi * 72.0;
    let mut out: Option<Image> = None;
    for s in 0..on.len() {
        if !on[s] {
            continue;
        }
        let mut todo = vec![s];
        on[s] = false;
        let (mut x0, mut y0, mut x1, mut y1, mut n) = (cols, rows, 0, 0, 0_usize);
        while let Some(k) = todo.pop() {
            let (x, y) = (k % cols, k / cols);
            (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
            for q in y.saturating_sub(1)..(y + 2).min(rows) {
                for c in x.saturating_sub(1)..(x + 2).min(cols) {
                    if std::mem::take(&mut on[q * cols + c]) {
                        todo.push(q * cols + c);
                    }
                }
            }
        }
        let (across, down) = ((x1 - x0 + 1) as f32 * pt, (y1 - y0 + 1) as f32 * pt);
        let round = across.max(down) < 1.4 * across.min(down);
        let filled = n as f32 / ((x1 - x0 + 1) * (y1 - y0 + 1)) as f32;
        if !round || !(45.0..190.0).contains(&across.min(down)) || filled > 0.6 {
            continue;
        }
        let new = out.get_or_insert_with(|| img.clone());
        for y in y0 * b..((y1 + 1) * b).min(h) {
            for x in x0 * b..((x1 + 1) * b).min(w) {
                // The pale edge of the ink too.
                let near = (y.saturating_sub(1)..(y + 2).min(h)).any(|q| {
                    (x.saturating_sub(1)..(x + 2).min(w))
                        .any(|c| red(&img.pixels[(q * w + c) * 4..(q * w + c) * 4 + 3]))
                });
                if near {
                    let i = (y * w + x) * 4;
                    // Red ink is as light as the paper in the red part of the light.
                    let v = new.pixels[i];
                    new.pixels[i + 1] = v;
                    new.pixels[i + 2] = v;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_light_is_levelled() {
        let (w, h) = (600, 400);
        let mut dots = Vec::new();
        for y in 0..h {
            for x in 0..w {
                // Darker to the right; letters are bars three dots wide.
                let light = 240 - x * 170 / w;
                let ink = y % 30 < 12 && x % 12 < 3;
                dots.push((if ink { light / 4 } else { light }) as u8);
            }
        }
        let mut p = GreyPage {
            width: w,
            height: h,
            dots,
            dpi: 150,
        };
        level(&mut p);
        for x in [101, 305, 581] {
            assert!(p.dots[20 * w + x] > 225, "{x}: {}", p.dots[20 * w + x]);
        }
        assert!(p.dots[2 * w + 1] < 90 && p.dots[2 * w + 577] < 90);
        // Even light is left alone.
        let mut even = GreyPage {
            width: w,
            height: h,
            dots: vec![200; w * h],
            dpi: 150,
        };
        level(&mut even);
        assert!(even.dots.iter().all(|d| *d == 200));
    }

    #[test]
    fn a_stamp_goes_and_red_words_stay() {
        let (w, h) = (400_usize, 300_usize);
        let mut pixels = vec![255_u8; w * h * 4];
        let mut dot = |x: usize, y: usize, c: [u8; 3]| {
            pixels[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&c);
        };
        // A ring of 60 dots round (200, 150), at 72 dpi; a black line through it; a red word.
        for y in 0..h {
            for x in 0..w {
                let r = (x as f32 - 200.0).hypot(y as f32 - 150.0);
                if (57.0..60.0).contains(&r) {
                    dot(x, y, [220, 40, 50]);
                }
            }
        }
        for x in 100..300 {
            dot(x, 150, [10, 10, 10]);
        }
        for x in 20..60 {
            for y in 20..28 {
                dot(x, y, [220, 0, 0]);
            }
        }
        let img = Image {
            width: w as u32,
            height: h as u32,
            pixels,
        };
        let new = without_stamps(&img, 72.0).expect("a stamp");
        let at = |x: usize, y: usize| &new.pixels[(y * w + x) * 4..(y * w + x) * 4 + 3];
        assert_eq!(at(200, 92), [220; 3]);
        assert_eq!(at(200, 150), [10; 3]);
        assert_eq!(at(30, 24), [220, 0, 0]);
        assert!(without_stamps(&new, 72.0).is_none());
    }
}
