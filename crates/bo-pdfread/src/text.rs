//! Text layer of a page: shown characters in content order with the spaces and line breaks
//! their positions imply, for search, selection and copy.
use crate::TextChar;
use unicode_normalization::char::{canonical_combining_class, compose, decompose_canonical};
use unicode_normalization::UnicodeNormalization;

fn is_combining_mark(c: char) -> bool {
    canonical_combining_class(c) != 0
}

/// A hyphen a line can be broken at.
fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{ad}' | '\u{2010}')
}

/// `c` as its reader types it: ligatures as letters, typographic quotes and hyphens plain.
fn as_read(c: char, push: &mut dyn FnMut(char)) {
    match c {
        '\u{fb00}'..='\u{fb06}' => std::iter::once(c).nfkc().for_each(push),
        '\u{2018}' | '\u{2019}' => push('\''),
        '\u{201c}' | '\u{201d}' => push('"'),
        '\u{2010}' | '\u{2011}' => push('-'),
        _ => push(c),
    }
}

/// A query as the words of an index are written.
pub(crate) fn typed(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for c in query.nfc() {
        as_read(c, &mut |c| out.push(c));
    }
    out
}

/// `c` without accents; đ is a letter of its own but typed as d.
fn plain(c: char) -> char {
    match c {
        'đ' => 'd',
        'Đ' => 'D',
        _ => {
            let mut base = None;
            decompose_canonical(c, |p| {
                base.get_or_insert(p);
            });
            base.unwrap_or(c)
        }
    }
}

/// Characters of a page with the text they read as.
#[derive(Debug, Clone, Default)]
pub struct TextLayer {
    chars: Vec<TextChar>,
    /// Reading text: (character, index of its `TextChar`, or `usize::MAX` for a separator).
    seq: Vec<(char, usize)>,
    /// Characters in the order the content draws them, when it is not the reading order.
    raw: Option<Vec<usize>>,
}

/// Orders a page's text can be read aloud in.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadOrder {
    /// The order the layout implies (columns one after the other).
    Layout,
    /// Row by row from the top, each from left to right, across columns.
    Rows,
    /// The order the content stream draws the text in.
    Raw,
    /// Box by box: the elements of the tags in their order. Text in no box is left out.
    Boxes(Vec<[f32; 4]>),
}

fn baseline_frame(c: &TextChar) -> ([f32; 2], f32) {
    let len = (c.dir[0] * c.dir[0] + c.dir[1] * c.dir[1]).sqrt();
    if len < 1e-6 {
        ([1.0, 0.0], 1.0)
    } else {
        ([c.dir[0] / len, c.dir[1] / len], len)
    }
}

/// A run of characters in content order on one baseline without a wide gap.
struct Seg {
    first: usize,
    last: usize,
    /// Left, top, right, bottom.
    rect: [f32; 4],
    size: f32,
}

/// Reading order of a page whose text sits in columns: the characters' indices, or `None` when
/// the content order already reads right (no columns, or text that is not horizontal).
///
/// Runs of characters on one baseline are cut recursively (XY-cut): a vertical gutter at
/// least one em wide with full text lines on both sides splits columns (left first); otherwise
/// the widest horizontal gap splits top from bottom. Inside a part that cannot be cut the
/// content order is kept. A page without a column gutter keeps its content order entirely,
/// so headers, footers and tables read as the file writes them.
fn reading_order(chars: &[TextChar]) -> Option<Vec<usize>> {
    // Text across the page (a stamp along the margin, a watermark) comes after the rest and does
    // not hide its columns.
    let level = |c: &TextChar| baseline_frame(c).0[0] >= 0.95;
    let turned: Vec<usize> = (0..chars.len()).filter(|&i| !level(&chars[i])).collect();
    if chars.len() < 8 || turned.len() * 4 > chars.len() {
        return None;
    }
    if !turned.is_empty() {
        let flat: Vec<usize> = (0..chars.len()).filter(|&i| level(&chars[i])).collect();
        let list: Vec<TextChar> = flat.iter().map(|&i| chars[i].clone()).collect();
        let order = reading_order(&list)?;
        return Some(order.into_iter().map(|i| flat[i]).chain(turned).collect());
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        if !c.rect.iter().all(|v| v.is_finite()) {
            return None;
        }
        if let (Some(s), Some(p)) = (segs.last_mut(), i.checked_sub(1).map(|k| &chars[k])) {
            let size = p.size.max(c.size).max(1.0);
            let dy = (c.origin[1] - p.origin[1]).abs();
            let gap = c.rect[0] - p.rect[2];
            if dy <= 0.5 * size && gap > -0.5 * size && gap < 1.5 * size {
                s.last = i;
                s.rect = [
                    s.rect[0].min(c.rect[0]),
                    s.rect[1].min(c.rect[1]),
                    s.rect[2].max(c.rect[2]),
                    s.rect[3].max(c.rect[3]),
                ];
                s.size = s.size.max(c.size);
                continue;
            }
        }
        segs.push(Seg {
            first: i,
            last: i,
            rect: c.rect,
            size: c.size.max(1.0),
        });
    }
    if segs.len() < 4 {
        return None;
    }
    let mut order = Vec::with_capacity(segs.len());
    let all: Vec<usize> = (0..segs.len()).collect();
    if !xy_cut(&segs, all, &mut order, 0) {
        return None;
    }
    let out: Vec<usize> = order
        .iter()
        .flat_map(|&k| segs[k].first..=segs[k].last)
        .collect();
    (out.len() == chars.len() && out.windows(2).any(|w| w[1] < w[0])).then_some(out)
}

/// Order segments `idx` into `out`; `true` when a column gutter was cut somewhere.
fn xy_cut(segs: &[Seg], mut idx: Vec<usize>, out: &mut Vec<usize>, depth: u32) -> bool {
    if idx.len() <= 1 || depth > 64 {
        idx.sort_unstable();
        out.extend(idx);
        return false;
    }
    let mut sizes: Vec<f32> = idx.iter().map(|&k| segs[k].size).collect();
    sizes.sort_by(f32::total_cmp);
    let em = sizes[sizes.len() / 2];
    // Widest gap in a projection: (gap, cut position).
    let widest = |lo: &dyn Fn(&Seg) -> f32, hi: &dyn Fn(&Seg) -> f32| -> Option<(f32, f32)> {
        let mut iv: Vec<(f32, f32)> = idx.iter().map(|&k| (lo(&segs[k]), hi(&segs[k]))).collect();
        iv.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = iv.first()?.1;
        let mut best: Option<(f32, f32)> = None;
        for &(a, b) in &iv[1..] {
            if a > end && best.is_none_or(|g| a - end > g.0) {
                best = Some((a - end, f32::midpoint(a, end)));
            }
            end = end.max(b);
        }
        best
    };
    if let Some((gap, x)) = widest(&|s| s.rect[0], &|s| s.rect[2]) {
        let (left, right): (Vec<usize>, Vec<usize>) =
            idx.iter().partition(|&&k| segs[k].rect[2] <= x);
        // Columns of text, not a table: on each side at least four lines in a block at least
        // 15 em wide, most of them filling 60 % of it (table cells vary much more).
        let texty = |side: &[usize]| {
            let l = side
                .iter()
                .map(|&k| segs[k].rect[0])
                .fold(f32::MAX, f32::min);
            let r = side
                .iter()
                .map(|&k| segs[k].rect[2])
                .fold(f32::MIN, f32::max);
            let ext = r - l;
            let full = side
                .iter()
                .filter(|&&k| segs[k].rect[2] - segs[k].rect[0] >= 0.6 * ext)
                .count();
            side.len() >= 4 && ext >= 15.0 * em && full * 10 >= side.len() * 6
        };
        if gap >= em && texty(&left) && texty(&right) {
            xy_cut(segs, left, out, depth + 1);
            xy_cut(segs, right, out, depth + 1);
            return true;
        }
    }
    if let Some((gap, y)) = widest(&|s| s.rect[1], &|s| s.rect[3]) {
        if gap > 0.05 * em {
            let (top, bottom): (Vec<usize>, Vec<usize>) =
                idx.iter().partition(|&&k| segs[k].rect[3] <= y);
            if !top.is_empty() && !bottom.is_empty() {
                let a = xy_cut(segs, top, out, depth + 1);
                let b = xy_cut(segs, bottom, out, depth + 1);
                return a || b;
            }
        }
    }
    idx.sort_unstable();
    out.extend(idx);
    false
}

impl TextLayer {
    /// Build the layer from a page's characters (put in reading order when the page has
    /// columns written across, see [`reading_order`]).
    pub fn new(chars: Vec<TextChar>) -> Self {
        let mut raw = None;
        let chars = match reading_order(&chars) {
            Some(order) => {
                // Where each character of the content went.
                let mut at = vec![0; order.len()];
                for (to, from) in order.iter().enumerate() {
                    at[*from] = to;
                }
                raw = Some(at);
                let mut slots: Vec<Option<TextChar>> = chars.into_iter().map(Some).collect();
                order
                    .into_iter()
                    .filter_map(|i| slots.get_mut(i).and_then(Option::take))
                    .collect()
            }
            None => chars,
        };
        let seq = Self::sequence(&chars, 0..chars.len());
        Self { chars, seq, raw }
    }

    /// A line of text that is on no page (a bookmark, a comment), to search in: places are the
    /// numbers of its characters.
    pub fn from_text(text: &str) -> Self {
        let mut seq: Vec<(char, usize)> = Vec::with_capacity(text.len());
        for (i, c) in text.chars().enumerate() {
            let whole = seq.last().and_then(|l| compose(l.0, c));
            match (whole, seq.last_mut()) {
                (Some(whole), Some(l)) if is_combining_mark(c) => l.0 = whole,
                _ => seq.push((c, i)),
            }
        }
        Self {
            seq,
            ..Self::default()
        }
    }

    /// The text of the page in `order`, and for each of its characters the index of the
    /// character on the page (`usize::MAX` for an added space or line break).
    pub fn reading(&self, order: &ReadOrder) -> (String, Vec<usize>) {
        let all = 0..self.chars.len();
        let seq = match order {
            ReadOrder::Layout => return (self.text(), self.reading_chars()),
            ReadOrder::Raw => match &self.raw {
                Some(raw) => Self::sequence(&self.chars, raw.iter().copied()),
                None => return (self.text(), self.reading_chars()),
            },
            ReadOrder::Rows => {
                let mut v: Vec<usize> = all.collect();
                v.sort_by(|a, b| self.chars[*a].origin[1].total_cmp(&self.chars[*b].origin[1]));
                // Rows: baselines closer than half the type size belong together.
                let mut rows: Vec<Vec<usize>> = Vec::new();
                for i in v {
                    let c = &self.chars[i];
                    match rows.last_mut() {
                        Some(r)
                            if (c.origin[1] - self.chars[r[0]].origin[1]).abs()
                                <= 0.5 * c.size.max(1.0) =>
                        {
                            r.push(i);
                        }
                        _ => rows.push(vec![i]),
                    }
                }
                for r in &mut rows {
                    r.sort_by(|a, b| self.chars[*a].rect[0].total_cmp(&self.chars[*b].rect[0]));
                }
                Self::sequence(&self.chars, rows.into_iter().flatten())
            }
            ReadOrder::Boxes(boxes) => {
                let mut free = vec![true; self.chars.len()];
                let mut v = Vec::new();
                for b in boxes {
                    for i in all.clone() {
                        let r = self.chars[i].rect;
                        let (x, y) = (f32::midpoint(r[0], r[2]), f32::midpoint(r[1], r[3]));
                        if free[i] && b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3] {
                            free[i] = false;
                            v.push(i);
                        }
                    }
                }
                Self::sequence(&self.chars, v)
            }
        };
        seq.into_iter().unzip()
    }

    /// The characters `order` with the spaces and line breaks their places imply.
    fn sequence(chars: &[TextChar], order: impl IntoIterator<Item = usize>) -> Vec<(char, usize)> {
        let mut seq = Vec::with_capacity(chars.len() * 2);
        let mut before: Option<&TextChar> = None;
        for i in order {
            let Some(c) = chars.get(i) else { continue };
            // An accent drawn over its letter: it belongs to the letter, and what follows is
            // measured from the letter.
            let mark = c.text.chars().next().is_some_and(is_combining_mark);
            let p = if mark && before.is_some() {
                None
            } else {
                before.replace(c)
            };
            if let Some(p) = p {
                let (d, _) = baseline_frame(p);
                // Across the previous character's baseline; gap along it.
                let across = |q: &[f32; 2]| -q[0] * d[1] + q[1] * d[0];
                let size = p.size.max(c.size).max(1.0);
                let dy = (across(&c.origin) - across(&p.origin)).abs();
                let gap = if d[0].abs() >= d[1].abs() {
                    if d[0] > 0.0 {
                        c.rect[0] - p.rect[2]
                    } else {
                        p.rect[0] - c.rect[2]
                    }
                } else if d[1] > 0.0 {
                    c.rect[1] - p.rect[3]
                } else {
                    p.rect[1] - c.rect[3]
                };
                let last = seq.last().map(|s: &(char, usize)| s.0);
                let ends_white = last.is_some_and(char::is_whitespace);
                let starts_white = c.text.starts_with(char::is_whitespace);
                if dy > size * 0.5 || gap < -size * 1.5 {
                    if last != Some('\n') {
                        // A hyphen at the end of a line joins the word.
                        seq.push(('\n', usize::MAX));
                    }
                } else if gap > size * 0.15 && !ends_white && !starts_white {
                    seq.push((' ', usize::MAX));
                }
            }
            for ch in c.text.chars() {
                // Drop control characters and the soft hyphen marks of some producers.
                if ch.is_control() && ch != '\n' {
                    continue;
                }
                // One letter, as it is typed and searched (NFC).
                if let Some(l) = seq.last_mut().filter(|_| is_combining_mark(ch)) {
                    if let Some(whole) = compose(l.0, ch) {
                        l.0 = whole;
                        continue;
                    }
                }
                seq.push((ch, i));
            }
        }
        seq
    }

    /// The page's characters again, when the layer kept them in the order they came in.
    pub fn into_chars(self) -> Option<Vec<TextChar>> {
        self.raw.is_none().then_some(self.chars)
    }

    /// Number of characters.
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// No text on the page.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The characters.
    pub fn chars(&self) -> &[TextChar] {
        &self.chars
    }

    /// For each character of [`TextLayer::text`], the index of its character on the page
    /// (`usize::MAX` for an added space or line break): Read Aloud's word highlight.
    pub fn reading_chars(&self) -> Vec<usize> {
        self.seq.iter().map(|s| s.1).collect()
    }

    /// All text of the page.
    pub fn text(&self) -> String {
        self.seq.iter().map(|s| s.0).collect()
    }

    /// Text of characters `a..=b` (in content order).
    pub fn slice(&self, a: usize, b: usize) -> String {
        let (a, b) = (a.min(b), a.max(b));
        let mut out = String::new();
        let mut inside = false;
        for &(ch, i) in &self.seq {
            if i != usize::MAX {
                if i > b {
                    break;
                }
                inside = i >= a;
            }
            if inside {
                out.push(ch);
            }
        }
        out.trim_end().to_owned()
    }

    /// The characters of `a..=b` without the white space at either end (first, last); `None`
    /// when there is nothing else.
    #[must_use]
    pub fn without_spaces(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let (a, b) = (a.min(b), a.max(b));
        let seen = |i: &usize| {
            self.chars
                .get(*i)
                .is_some_and(|c| !c.text.trim().is_empty())
        };
        Some(((a..=b).find(seen)?, (a..=b).rev().find(seen)?))
    }

    /// The words of the text in lower case, for an index of it.
    #[must_use]
    pub fn words(&self) -> std::collections::BTreeSet<String> {
        let mut read = String::with_capacity(self.seq.len());
        for (k, (c, _)) in self.seq.iter().enumerate() {
            if *c != '\u{ad}' || self.seq.get(k + 1).is_some_and(|n| n.0 == '\n') {
                as_read(*c, &mut |c| read.push(c));
            }
        }
        let mut out = crate::embedded_index30::words(read.chars());
        // Words broken at the end of a line are found whole too, with and without the hyphen.
        let lines: Vec<&str> = read.lines().collect();
        for (k, l) in lines.iter().enumerate() {
            let Some(cut) = l.strip_suffix(is_hyphen) else {
                continue;
            };
            let (mut with, mut without) = (
                l.split_whitespace().last().unwrap_or_default().to_owned(),
                cut.split_whitespace().last().unwrap_or_default().to_owned(),
            );
            for next in &lines[k + 1..] {
                let more = next.split_whitespace().next().unwrap_or_default();
                with.push_str(more);
                without.push_str(more.strip_suffix(is_hyphen).unwrap_or(more));
                if !(more == next.trim() && more.ends_with(is_hyphen)) {
                    break;
                }
            }
            out.extend(crate::embedded_index30::words(with.chars()));
            out.extend(crate::embedded_index30::words(without.chars()));
        }
        out
    }

    /// Ranges of characters (first, last) matching `needle`; white space matches any run of
    /// spaces or line breaks.
    pub fn find(&self, needle: &str, match_case: bool, whole_word: bool) -> Vec<(usize, usize)> {
        self.find_with(needle, match_case, whole_word, false)
    }

    /// [`TextLayer::find`]; `ignore_marks` finds "Nguyễn Đức" for "nguyen duc". Letters written
    /// as a base and its accents, ligatures and words broken by a hyphen at the end of a line
    /// match as a reader sees them.
    pub fn find_with(
        &self,
        needle: &str,
        match_case: bool,
        whole_word: bool,
        ignore_marks: bool,
    ) -> Vec<(usize, usize)> {
        let fold = |c: char, push: &mut dyn FnMut(char)| {
            as_read(c, &mut |c| {
                let c = if match_case {
                    c
                } else {
                    c.to_lowercase().next().unwrap_or(c)
                };
                if c.is_whitespace() {
                    push(' ');
                } else if ignore_marks {
                    push(plain(c));
                } else {
                    push(c);
                }
            });
        };
        let mut pat: Vec<char> = Vec::new();
        for c in needle.nfc() {
            fold(c, &mut |c| {
                if c != ' ' || pat.last() != Some(&' ') {
                    pat.push(c);
                }
            });
        }
        while pat.last() == Some(&' ') {
            pat.pop();
        }
        if pat.is_empty() {
            return Vec::new();
        }
        let mut hay: Vec<(char, usize)> = Vec::with_capacity(self.seq.len());
        // Places of `hay` that begin a line after a hyphen.
        let mut broken = std::collections::HashSet::new();
        for (k, &(c, i)) in self.seq.iter().enumerate() {
            let next = self.seq.get(k + 1).map(|n| n.0);
            if c == '\u{ad}' && next != Some('\n') {
                continue;
            }
            if c == '\n' && k > 0 && is_hyphen(self.seq[k - 1].0) {
                broken.insert(hay.len());
            }
            fold(c, &mut |c| hay.push((c, i)));
        }
        let mut out = Vec::new();
        let mut s = 0;
        while s < hay.len() {
            let mut k = 0;
            let mut j = s;
            while k < pat.len() && j < hay.len() {
                if pat[k] == ' ' && hay[j].0 == ' ' {
                    while j < hay.len() && hay[j].0 == ' ' {
                        j += 1;
                    }
                    k += 1;
                } else if hay[j].0 == pat[k] {
                    j += 1;
                    k += 1;
                } else if k > 0 && broken.contains(&j) {
                    // "well-" / "known" is "well-known"…
                    j += 1;
                } else if k > 0 && broken.contains(&(j + 1)) {
                    // …and "implemen-" / "tation" is "implementation".
                    j += 2;
                } else {
                    break;
                }
            }
            if k == pat.len() {
                let word = |c: char| c.is_alphanumeric();
                let ok = !whole_word
                    || ((s == 0 || !word(hay[s - 1].0)) && (j >= hay.len() || !word(hay[j].0)));
                let first = hay[s..j].iter().find(|h| h.1 != usize::MAX).map(|h| h.1);
                let last = hay[s..j]
                    .iter()
                    .rev()
                    .find(|h| h.1 != usize::MAX)
                    .map(|h| h.1);
                if let (true, Some(a), Some(b)) = (ok, first, last) {
                    out.push((a, b));
                    s = j;
                    continue;
                }
            }
            s += 1;
        }
        out
    }

    /// Highlight rectangles of characters `a..=b`, one per line piece.
    pub fn rects(&self, a: usize, b: usize) -> Vec<[f32; 4]> {
        let (a, b) = (a.min(b), a.max(b));
        let mut out: Vec<[f32; 4]> = Vec::new();
        let mut prev: Option<&TextChar> = None;
        for c in self.chars.iter().take(b + 1).skip(a) {
            let r = c.rect;
            let same_line = prev.is_some_and(|p| {
                let h = (p.rect[3] - p.rect[1]).max(r[3] - r[1]);
                (p.origin[1] - c.origin[1]).abs() < h * 0.5 && r[0] >= p.rect[0] - h
            });
            match (same_line, out.last_mut()) {
                (true, Some(last)) => {
                    last[0] = last[0].min(r[0]);
                    last[1] = last[1].min(r[1]);
                    last[2] = last[2].max(r[2]);
                    last[3] = last[3].max(r[3]);
                }
                _ => out.push(r),
            }
            prev = Some(c);
        }
        out
    }

    /// The character at or nearest to a point (page points) on the same line, or the nearest
    /// character overall within `reach` points.
    pub fn hit(&self, x: f32, y: f32, reach: f32) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for (i, c) in self.chars.iter().enumerate() {
            let r = c.rect;
            let dx = if x < r[0] {
                r[0] - x
            } else if x > r[2] {
                x - r[2]
            } else {
                0.0
            };
            let dy = if y < r[1] {
                r[1] - y
            } else if y > r[3] {
                y - r[3]
            } else {
                0.0
            };
            // Prefer the same line: vertical distance weighs more.
            let d = dx + dy * 4.0;
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, i));
            }
        }
        best.filter(|b| b.0 <= reach).map(|b| b.1)
    }

    /// Whether a point is over text.
    pub fn over_text(&self, x: f32, y: f32) -> bool {
        self.chars
            .iter()
            .any(|c| x >= c.rect[0] && x <= c.rect[2] && y >= c.rect[1] && y <= c.rect[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(t: &str, x: f32, y: f32) -> TextChar {
        TextChar {
            text: t.into(),
            rect: [x, y - 8.0, x + 5.0, y + 2.0],
            origin: [x, y],
            dir: [10.0, 0.0],
            size: 10.0,
            veil: None,
            look: None,
        }
    }

    /// Words of `text` from x = `x` on baseline `y`, one character box per letter.
    fn line(out: &mut Vec<TextChar>, text: &str, x: f32, y: f32) {
        let mut x = x;
        for c in text.chars() {
            if c != ' ' {
                out.push(ch(&c.to_string(), x, y));
            }
            x += 5.0;
        }
    }

    #[test]
    fn text_is_read_aloud_in_the_order_asked_for() {
        let mut c = Vec::new();
        line(&mut c, "low", 0.0, 60.0);
        line(&mut c, "left", 0.0, 20.0);
        line(&mut c, "right", 100.0, 20.0);
        let l = TextLayer::new(c);
        let read = |o: &ReadOrder| l.reading(o).0;
        assert_eq!(read(&ReadOrder::Raw), "low\nleft right");
        assert_eq!(read(&ReadOrder::Rows), "left right\nlow");
        let boxes = vec![[90.0, 0.0, 200.0, 30.0], [0.0, 50.0, 90.0, 70.0]];
        let (text, at) = l.reading(&ReadOrder::Boxes(boxes));
        // What stands in no box is not read, and every letter knows its place.
        assert_eq!(text, "right\nlow");
        assert_eq!(at[0], 7);
        assert_eq!(at[5], usize::MAX);
        assert_eq!(at[6], 0);
    }

    #[test]
    fn columns_written_across_read_column_by_column() {
        let mut c = Vec::new();
        line(&mut c, "Title of the two column page here", 0.0, 10.0);
        for row in 0..5 {
            let y = 40.0 + row as f32 * 14.0;
            line(
                &mut c,
                &format!("left {row} words in a line of the first column"),
                0.0,
                y,
            );
            line(
                &mut c,
                &format!("right {row} words in a line of the next column"),
                260.0,
                y,
            );
        }
        let t = TextLayer::new(c).text();
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "Title of the two column page here");
        assert_eq!(lines[1], "left 0 words in a line of the first column");
        assert_eq!(lines[4], "left 3 words in a line of the first column");
        assert_eq!(lines[5], "left 4 words in a line of the first column");
        assert_eq!(lines[6], "right 0 words in a line of the next column");
        assert_eq!(lines.len(), 11);
        // A stamp up the margin does not mix the columns.
        let mut c = Vec::new();
        for k in 0..12 {
            c.push(TextChar {
                dir: [0.0, -10.0],
                ..ch("s", -30.0, 40.0 + k as f32 * 5.0)
            });
        }
        for row in 0..5 {
            let y = 40.0 + row as f32 * 14.0;
            let words = "words in a line that fills the whole column";
            line(&mut c, &format!("left {row} {words}"), 0.0, y);
            line(&mut c, &format!("right {row} {words}"), 280.0, y);
        }
        let t = TextLayer::new(c).text();
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[1].starts_with("left 1"), "{t}");
        assert!(lines[5].starts_with("right 0"), "{t}");
        // A table of contents (short numbers at the right) keeps its rows.
        let mut toc = Vec::new();
        for row in 0..5 {
            line(
                &mut toc,
                &format!("Chapter {row} about things"),
                0.0,
                20.0 + row as f32 * 14.0,
            );
            line(
                &mut toc,
                &format!("{}", row + 3),
                300.0,
                20.0 + row as f32 * 14.0,
            );
        }
        let t = TextLayer::new(toc).text();
        assert_eq!(t.lines().next(), Some("Chapter 0 about things 3"));
    }

    #[test]
    fn letters_drawn_with_separate_accents_are_one() {
        // "Tiếng" with ê and its acute in the font's own glyphs, "Việt" as e, dot below,
        // circumflex; the marks have no width of their own.
        let mut c = Vec::new();
        let mut x = 0.0;
        for t in [
            "T", "i", "ê", "\u{301}", "n", "g", " ", "V", "i", "e", "\u{323}", "\u{302}", "t",
        ] {
            let mark = t.chars().next().is_some_and(is_combining_mark);
            let mut c1 = ch(t, if mark { x - 3.0 } else { x }, 10.0);
            if mark {
                c1.rect[2] = c1.rect[0];
            } else {
                x += 5.0;
            }
            c.push(c1);
        }
        let l = TextLayer::new(c);
        assert_eq!(l.text(), "Tiếng Việt");
        assert_eq!(l.slice(7, 12), "Việt");
        assert_eq!(l.find("việt", false, true), vec![(7, 12)]);
        // The words typed with separate accents.
        assert_eq!(l.find("Vie\u{323}\u{302}t", true, false), vec![(7, 12)]);
        assert_eq!(l.find("tieng viet", false, false), vec![]);
        assert_eq!(l.find_with("tieng viet", false, false, true), vec![(0, 12)]);
        assert_eq!(l.find_with("tieng", true, false, true), vec![]);
    }

    #[test]
    fn broken_words_ligatures_and_quotes_are_found() {
        let mut c = Vec::new();
        line(&mut c, "the implemen-", 0.0, 10.0);
        line(&mut c, "tation of well-", 0.0, 24.0);
        line(&mut c, "known \u{fb01}les isn\u{2019}t", 0.0, 38.0);
        let l = TextLayer::new(c);
        let found = |q: &str| l.find(q, false, true).len();
        assert_eq!(found("implementation"), 1);
        assert_eq!(found("implemen-tation"), 1);
        assert_eq!(found("well-known"), 1);
        assert_eq!(found("files"), 1);
        assert_eq!(found("isn't"), 1);
        assert_eq!(found("known files"), 1);
        // An index of the page has what a search finds.
        let w = l.words();
        for q in [
            "implementation",
            "well-known",
            "wellknown",
            "files",
            "isn't",
        ] {
            assert!(w.contains(q), "{q}: {w:?}");
        }
    }

    #[test]
    fn spaces_lines_search_and_rects() {
        let l = TextLayer::new(vec![
            ch("H", 0.0, 10.0),
            ch("i", 5.0, 10.0),
            ch("t", 15.0, 10.0),
            ch("o", 20.0, 10.0),
            ch("y", 0.0, 30.0),
            ch("o", 5.0, 30.0),
        ]);
        assert_eq!(l.text(), "Hi to\nyo");
        assert_eq!(l.find("TO YO", false, false), vec![(2, 5)]);
        assert_eq!(l.find("hi", true, false), Vec::<(usize, usize)>::new());
        assert_eq!(l.find("o", false, true), Vec::<(usize, usize)>::new());
        assert_eq!(l.slice(1, 4), "i to\ny");
        assert_eq!(l.rects(0, 5).len(), 2);
        assert_eq!(l.hit(16.0, 9.0, 5.0), Some(2));
    }
}
