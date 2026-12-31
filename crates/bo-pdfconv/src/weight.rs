//! Bold lines of a scan. Recognised text says nothing about its look; the strokes of the letters
//! in the picture do.
use crate::page::{holds, join, Rect};
use crate::Pic;
use bo_pdfread::{Image, Page, TextChar};
use std::sync::Arc;

/// Lines whose strokes are this much thicker than usual are bold. Measured on Times, Arial and
/// Cambria: upright lines differ by up to a tenth, bold ones are a fifth to a half thicker.
const BOLD: f32 = 1.17;
/// Smallest letters (pixels an em) whose strokes can be told apart.
const LEAST: f32 = 20.0;

/// A line of recognised characters and the thickness of its strokes in ems.
struct Line {
    from: usize,
    to: usize,
    size: f32,
    letters: usize,
    stroke: Option<f32>,
}

/// Mark the characters of bold lines; `at` are the places of `l` on the picture (`l` itself has
/// been levelled).
pub(crate) fn heavy(l: &mut [TextChar], at: &[Rect], pics: &[Pic], page: &Page) {
    let hidden = |c: &TextChar| c.look.as_ref().is_some_and(|k| k.hidden);
    let mut lines: Vec<Line> = Vec::new();
    let mut from = 0;
    while from < l.len() {
        let mut to = from + 1;
        while to < l.len()
            && hidden(&l[to]) == hidden(&l[from])
            && (l[to].origin[1] - l[from].origin[1]).abs() < 0.2 * l[from].size
            && l[to].rect[0] > l[to - 1].rect[0] - 1.0
        {
            to += 1;
        }
        if hidden(&l[from]) {
            let size = l[from].size;
            let words = words(&l[from..to], &at[from..to]);
            lines.push(Line {
                from,
                to,
                size,
                letters: l[from..to]
                    .iter()
                    .filter(|c| !c.text.trim().is_empty())
                    .count(),
                stroke: stroke(&words, size, pics, page),
            });
        }
        from = to;
    }
    // The usual line: of most letters.
    let usual = |value: &dyn Fn(&Line) -> Option<f32>| {
        let mut all: Vec<(f32, usize)> = lines
            .iter()
            .filter_map(|k| Some((value(k)?, k.letters)))
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let half = all.iter().map(|a| a.1).sum::<usize>() / 2;
        let mut seen = 0;
        all.iter()
            .find(|a| {
                seen += a.1;
                seen > half
            })
            .map(|a| a.0)
    };
    let (Some(size), Some(thick)) = (usual(&|k| k.stroke.map(|_| k.size)), usual(&|k| k.stroke))
    else {
        return;
    };
    for k in &lines {
        // Blurred small print looks thicker than it is.
        if k.size < 0.9 * size || k.stroke.is_none_or(|s| s < BOLD * thick) {
            continue;
        }
        for look in l[k.from..k.to].iter_mut().filter_map(|c| c.look.as_mut()) {
            Arc::make_mut(look).bold = true;
        }
    }
}

/// The boxes of the words of a line.
fn words(l: &[TextChar], at: &[Rect]) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    let mut open = false;
    for (c, r) in l.iter().zip(at) {
        if c.text.trim().is_empty() {
            open = false;
            continue;
        }
        match out.last_mut().filter(|_| open) {
            Some(w) => *w = join(*w, *r),
            None => out.push(*r),
        }
        open = true;
    }
    out
}

/// Mean width of the strokes (the short dark runs of each row) of `words`, in ems of `size`.
fn stroke(words: &[Rect], size: f32, pics: &[Pic], page: &Page) -> Option<f32> {
    let (mut sum, mut count) = (0_usize, 0_usize);
    let mut em = 0.0;
    for w in words {
        let pic = pics.iter().find(|p| p.image.is_some() && holds(p.rect, *w));
        let Some((p, i)) = pic.and_then(|p| Some((p.rect, page.images.get(p.image.as_ref()?)?)))
        else {
            continue;
        };
        let k = i.width as f32 / (p[2] - p[0]).max(1.0);
        let down = i.height as f32 / (p[3] - p[1]).max(1.0);
        em = k * size;
        if em < LEAST {
            return None;
        }
        let place = |v: f32, max: u32| (v.max(0.0) as usize).min(max as usize);
        let part = [
            place((w[0] - p[0]) * k, i.width),
            place((w[1] - p[1]) * down, i.height),
            place((w[2] - p[0]) * k, i.width),
            place((w[3] - p[1]) * down, i.height),
        ];
        let (s, n) = runs(i, part, (0.3 * em) as usize);
        sum += s;
        count += n;
    }
    (count >= 40).then(|| sum as f32 / count as f32 / em)
}

/// Sum and number of the dark runs of at most `most` pixels in the rows of a part of `i`.
fn runs(i: &Image, part: [usize; 4], most: usize) -> (usize, usize) {
    let [x0, y0, x1, y1] = part;
    let wide = i.width as usize;
    let row = |y: usize| {
        let all = i.pixels.get((y * wide + x0) * 4..(y * wide + x1) * 4);
        all.unwrap_or(&[]).chunks_exact(4)
    };
    let grey = |p: &[u8]| (u32::from(p[0]) + 2 * u32::from(p[1]) + u32::from(p[2])) / 4;
    let (mut low, mut high) = (255_u32, 0_u32);
    for y in y0..y1 {
        for v in row(y).map(grey) {
            low = low.min(v);
            high = high.max(v);
        }
    }
    let (mut sum, mut count) = (0, 0);
    // No ink to speak of.
    if high < low + 60 {
        return (0, 0);
    }
    let dark = u32::midpoint(low, high);
    for y in y0..y1 {
        let mut n = 0;
        for v in row(y).map(grey).chain([255]) {
            if v < dark {
                n += 1;
            } else if n > 0 {
                if n <= most {
                    sum += n;
                    count += 1;
                }
                n = 0;
            }
        }
    }
    (sum, count)
}
