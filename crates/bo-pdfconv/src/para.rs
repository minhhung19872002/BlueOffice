//! Lines to paragraphs.
use crate::page::{join, Rect, Seg};
use crate::{Align, Mark, Para, Run, Style};

/// The space a paragraph can use, and what is known about it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Room {
    /// Edges the indents are measured from.
    pub x0: f32,
    pub x1: f32,
    /// Where full lines end, when the lines themselves do not tell.
    pub full: Option<f32>,
    /// Alignment of single lines that could be anything.
    pub hint: Option<Align>,
    /// A cell: a single line is centred when it stands in the middle.
    pub cell: bool,
}

/// Bullets of lists.
const BULLETS: &str = "•▪◦●○■□–—-*➢✓‣·➤►+";

/// A list mark at the start of `text`: the mark and its length in characters.
pub(crate) fn mark_of(text: &str) -> Option<(Mark, usize)> {
    let mut it = text.chars();
    let first = it.next()?;
    if BULLETS.contains(first) {
        return it
            .next()
            .is_none_or(|c| c == ' ' || c == '\t')
            .then_some((Mark::Bullet(first), 1));
    }
    let head: String = text
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    let n = head.chars().count();
    let after = text.chars().nth(n)?;
    if !matches!(after, '.' | ')')
        || !text
            .chars()
            .nth(n + 1)
            .is_none_or(|c| c == ' ' || c == '\t')
    {
        return None;
    }
    let (value, format) = if head.bytes().all(|b| b.is_ascii_digit()) && (1..=3).contains(&n) {
        (head.parse().ok()?, "decimal")
    } else if n == 1 && first.is_ascii_lowercase() {
        (first as u32 - 'a' as u32 + 1, "lowerLetter")
    } else if n == 1 && first.is_ascii_uppercase() && first != 'I' && first != 'V' {
        (first as u32 - 'A' as u32 + 1, "upperLetter")
    } else {
        return None;
    };
    Some((
        Mark::Number {
            value,
            format,
            after,
        },
        n + 1,
    ))
}

/// Where the text after a list mark begins.
fn text_start(s: &Seg) -> Option<f32> {
    let (_, n) = mark_of(&s.text())?;
    let mut seen = 0;
    for c in &s.chars {
        if seen >= n && !c.text.trim().is_empty() {
            return Some(c.rect[0]);
        }
        seen += c.text.chars().count();
    }
    None
}

/// Width of the first word.
fn first_word(s: &Seg) -> f32 {
    let end = s
        .chars
        .iter()
        .take_while(|c| !c.text.trim().is_empty())
        .last()
        .map_or(s.rect[2], |c| c.rect[2]);
    end - s.rect[0]
}

/// The value most of `l` have (within `tol`), when at least `share` of them do.
fn common(l: &[f32], tol: f32, share: f32) -> Option<f32> {
    let best = l
        .iter()
        .map(|a| (l.iter().filter(|b| (*a - **b).abs() <= tol).count(), *a))
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
    (best.0 as f32 >= share * l.len() as f32 && best.0 > 1).then_some(best.1)
}

fn spread(l: impl Iterator<Item = f32> + Clone) -> f32 {
    l.clone().fold(f32::MIN, f32::max) - l.fold(f32::MAX, f32::min)
}

fn mid(r: Rect) -> f32 {
    f32::midpoint(r[0], r[2])
}

/// Alignment of most single lines of a table column (its heading may have another), given the
/// column's edges.
pub(crate) fn column_align(l: &[Rect], x0: f32, x1: f32) -> Option<Align> {
    if l.len() < 3 {
        return shared(l);
    }
    let count = |at: fn(Rect) -> f32| {
        let v: Vec<f32> = l.iter().map(|r| at(*r)).collect();
        let mode = common(&v, 0.9, 0.0)?;
        Some((v.iter().filter(|x| (*x - mode).abs() <= 0.9).count(), mode))
    };
    let (left, a) = count(|r| r[0]).unwrap_or_default();
    let (right, b) = count(|r| r[2]).unwrap_or_default();
    let (centre, _) = count(mid).unwrap_or_default();
    let most = left.max(right).max(centre);
    if most * 10 < l.len() * 6 {
        return shared(l);
    }
    if left == most && right == most {
        // All as wide: the side they are nearer to.
        return Some(if x1 - b + 0.5 < a - x0 {
            Align::Right
        } else {
            Align::Left
        });
    }
    Some(if left == most {
        Align::Left
    } else if right == most {
        Align::Right
    } else {
        Align::Center
    })
}

/// The usual space between the words of a line, in ems.
fn word_gap(s: &Seg) -> Option<f32> {
    let mut gaps: Vec<f32> = Vec::new();
    let mut last: Option<f32> = None;
    let mut space = false;
    for c in &s.chars {
        if c.text.trim().is_empty() {
            space = last.is_some();
            continue;
        }
        if let Some(x) = last.filter(|_| space) {
            gaps.push((c.rect[0] - x) / s.size.max(1.0));
        }
        (last, space) = (Some(c.rect[2]), false);
    }
    gaps.sort_by(f32::total_cmp);
    gaps.get(gaps.len() / 2).copied()
}

/// Whether the words of line `a` are further apart than those of the last line `b`.
fn stretched(a: &Seg, b: &Seg) -> bool {
    match (word_gap(a), word_gap(b)) {
        (Some(a), Some(b)) => a > b + 0.02,
        (Some(a), None) => a > 0.3,
        _ => true,
    }
}

/// "Name: …": a line of a form or a letter head.
fn labelled(s: &Seg) -> bool {
    let t = s.text();
    t.split_once(": ").is_some_and(|(a, b)| {
        let n = a.chars().count();
        (2..32).contains(&n)
            && a.chars().next().is_some_and(char::is_uppercase)
            && !a.contains(['.', ',', ';'])
            && !b.trim().is_empty()
    })
}

/// Alignment that single lines above each other share.
pub(crate) fn shared(l: &[Rect]) -> Option<Align> {
    if l.len() < 2 {
        return None;
    }
    let left = spread(l.iter().map(|r| r[0]));
    let right = spread(l.iter().map(|r| r[2]));
    let center = spread(l.iter().map(|r| mid(*r)));
    if left < 1.5 {
        Some(Align::Left)
    } else if right < 1.5 {
        Some(Align::Right)
    } else if center < 1.6 {
        Some(Align::Center)
    } else {
        None
    }
}

/// Everything bold (true), nothing bold (false) or some of it.
fn weight(s: &Seg) -> Option<bool> {
    let n = s.chars.iter().filter(|c| c.style.bold).count();
    if n == 0 {
        Some(false)
    } else {
        (n + 2 > s.chars.len()).then_some(true)
    }
}

/// Everything slanted (true), nothing (false) or some of it.
fn slant(s: &Seg) -> Option<bool> {
    let l = || s.chars.iter().filter(|c| !c.text.trim().is_empty());
    let n = l().filter(|c| c.style.italic).count();
    if n == 0 {
        Some(false)
    } else {
        (n == l().count()).then_some(true)
    }
}

/// Group `lines` (top to bottom, one [`Seg`] each) into paragraphs.
pub(crate) fn paragraphs(lines: Vec<Seg>, room: Room) -> Vec<Para> {
    if lines.is_empty() {
        return Vec::new();
    }
    let rights: Vec<f32> = lines.iter().map(|l| l.rect[2]).collect();
    let most = rights.iter().copied().fold(f32::MIN, f32::max);
    let edge = room.full.unwrap_or_else(|| {
        common(&rights, 1.5, 0.25)
            .filter(|e| *e > most - 40.0)
            .unwrap_or(most)
    });
    let left = lines.iter().map(|l| l.rect[0]).fold(f32::MAX, f32::min);
    // Usual distance of lines, in ems.
    let steps: Vec<f32> = lines
        .windows(2)
        .filter(|w| (w[0].size - w[1].size).abs() < 0.6)
        .map(|w| (w[1].base - w[0].base) / w[1].size)
        .filter(|d| *d > 0.8 && *d < 2.6)
        .collect();
    let usual = common(&steps, 0.04, 0.3).or_else(|| steps.iter().copied().reduce(f32::min));
    let middle = f32::midpoint(room.x0, room.x1);
    let centred = |s: &Seg| {
        (mid(s.rect) - middle).abs() < 2.5
            && s.rect[0] - left.max(room.x0) > 0.8 * s.size
            && s.rect[0] - room.x0 > 0.8 * s.size
    };
    let mut groups: Vec<Vec<Seg>> = Vec::new();
    for s in lines {
        let ok = groups
            .last()
            .is_some_and(|g| goes_on(g, &s, edge, usual, room, &centred));
        match groups.last_mut().filter(|_| ok) {
            Some(g) => g.push(s),
            None => groups.push(vec![s]),
        }
    }
    let mut out: Vec<Para> = groups
        .into_iter()
        .map(|g| para(&g, room, edge, middle, left))
        .collect();
    lists(&mut out);
    out
}

/// Whether line `s` belongs to the paragraph of the lines `g`.
fn goes_on(
    g: &[Seg],
    s: &Seg,
    edge: f32,
    usual: Option<f32>,
    room: Room,
    centred: &dyn Fn(&Seg) -> bool,
) -> bool {
    let (Some(p), Some(head)) = (g.last(), g.first()) else {
        return false;
    };
    let em = p.size;
    if (s.size - em).abs() > 0.08 * em.max(s.size) {
        return false;
    }
    let step = s.base - p.base;
    let expect = if g.len() > 1 {
        p.base - g[g.len() - 2].base
    } else {
        usual.map_or(1.7 * em, |u| u * s.size).max(em)
    };
    if step < 0.6 * em || step > 1.13 * expect + 0.8 || g.len() > 1 && step < 0.85 * expect {
        return false;
    }
    if mark_of(&s.text()).is_some_and(|(m, _)| match m {
        Mark::Bullet('-' | '–' | '—' | '+' | '*' | '·') => {
            p.text().trim_end().ends_with([':', ';', '.', ',']) || mark_of(&head.text()).is_some()
        }
        _ => true,
    }) {
        return false;
    }
    if weight(p).is_some() && weight(s).is_some() && weight(p) != weight(s) {
        return false;
    }
    // "Sec. 12 …" under "Sec. 11 …": entries of a list.
    let entry = |l: &Seg| {
        let t = l.text();
        let mut w = t.split_whitespace().map(str::to_owned);
        let (a, b) = (w.next()?, w.next()?);
        let number = b.trim_end_matches(['.', ':', ')']);
        let digits = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        (digits && b.len() > number.len()).then_some(a)
    };
    if entry(s).is_some_and(|a| entry(head) == Some(a)) {
        return false;
    }
    if labelled(head) && labelled(s) {
        return false;
    }
    // The first word of this line had room on the line before: that one ended there.
    let word = first_word(s);
    let middle = centred(p) || centred(s);
    // A line all in italics under an upright one is another text (a place and date).
    if (middle || room.hint == Some(Align::Center))
        && slant(p).is_some()
        && slant(s).is_some()
        && slant(p) != slant(s)
    {
        return false;
    }
    if middle {
        let under =
            |l: &Seg| l.chars.iter().filter(|c| c.style.underline).count() * 2 > l.chars.len();
        if under(p) != under(s) {
            return false;
        }
        // The line before was full: of the whole width, or as wide as this one.
        let wide = |l: &Seg| l.rect[2] - l.rect[0];
        let (a, b, all) = (wide(p), wide(s), room.x1 - room.x0);
        return centred(p)
            && centred(s)
            && (a + word + 0.3 * em > 0.85 * all || a.min(b) > 0.5 * all && (a - b).abs() < word);
    }
    if p.rect[2] + 0.22 * em + word < edge - 0.02 * em {
        return false;
    }
    // An indented line starts a paragraph, unless the first one hangs out.
    let body = g.get(1).map_or(head.rect[0], |l| l.rect[0]);
    let right = g.iter().chain([s]);
    if spread(right.clone().map(|l| l.rect[2])) < 1.0 && spread(right.map(|l| l.rect[0])) > 1.5 {
        return true;
    }
    if g.len() == 1 {
        let hang = text_start(head);
        let under = s.rect[0] - head.rect[0];
        under < 0.5 * em
            || entry(head).is_some() && under < 8.0 * em
            || hang.is_some_and(|x| (x - s.rect[0]).abs() < 4.0)
    } else {
        (s.rect[0] - body).abs() < 0.5 * em
    }
}

/// Characters to runs; a line that goes on joins with a space.
pub(crate) fn runs(lines: &[Seg]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut put = |t: &str, st: &Style| match out.last_mut() {
        Some(r) if r.style == *st => r.text.push_str(t),
        // Spaces take the look of what is before them.
        Some(r) if t == " " && !st.underline => r.text.push(' '),
        _ => out.push(Run {
            text: t.to_owned(),
            style: st.clone(),
        }),
    };
    for (i, l) in lines.iter().enumerate() {
        let next = lines.get(i + 1);
        let n = l.chars.len();
        for (k, c) in l.chars.iter().enumerate() {
            // One that stays (`hyphens`).
            if k + 1 == n && c.text == "\u{2011}" {
                put("-", &c.style);
                continue;
            }
            // A word divided at the end of the line.
            let hyphen = k + 1 == n
                && k > 0
                && matches!(c.text.as_str(), "-" | "\u{2010}")
                && l.chars[k - 1].text.chars().all(char::is_alphabetic)
                && next
                    .and_then(|s| s.chars.first())
                    .is_some_and(|c| c.text.chars().all(char::is_lowercase));
            if !hyphen {
                put(&c.text, &c.style);
            }
        }
        if let (Some(_), Some(c)) = (next, l.chars.last()) {
            if !matches!(c.text.as_str(), "-" | "\u{2010}" | "\u{2011}" | " " | "/") {
                put(" ", &c.style);
            }
        }
    }
    out
}

/// The gap after the number of a title ("2   Method") when it is wider than a word space: the
/// number of characters before it and where the gap ends.
fn number_gap(s: &Seg) -> Option<(usize, usize)> {
    let blank = |k: &usize| s.chars[*k].text.trim().is_empty();
    let n = (0..s.chars.len()).find(blank)?;
    let next = (n..s.chars.len()).find(|k| !blank(k))?;
    let number: String = s.chars[..n].iter().map(|c| c.text.as_str()).collect();
    let body = number.trim_end_matches(['.', ')']);
    let digits = |p: &str| (1..3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let roman =
        !body.is_empty() && body.len() < number.len() && body.bytes().all(|b| b"IVX".contains(&b));
    if !(body.split('.').all(digits) || roman) || s.chars[n].text.contains('\t') {
        return None;
    }
    let gap = (s.chars[next].rect[0] - s.chars[n - 1].rect[2]) / s.size.max(1.0);
    let rest = Seg {
        chars: s.chars[next..].to_vec(),
        ..s.clone()
    };
    let usual = word_gap(&rest).unwrap_or(0.25);
    (gap > 0.5 && gap > 1.6 * usual).then_some((n, next))
}

/// Such a gap as a tab, or as a wide space where tab stops do not fit. Whether it is a tab.
fn keep_number_gap(s: &mut Seg, tab: bool) -> bool {
    let Some((n, next)) = number_gap(s) else {
        return false;
    };
    let mut c = s.chars[n].clone();
    c.text = if tab { "\t" } else { "\u{2003}" }.into();
    c.rect[0] = s.chars[n - 1].rect[2];
    c.rect[2] = s.chars[next].rect[0];
    s.chars.splice(n..next, [c]);
    tab
}

fn para(g: &[Seg], room: Room, edge: f32, middle: f32, left: f32) -> Para {
    let n = g.len();
    let rects: Vec<Rect> = g.iter().map(|l| l.rect).collect();
    let rect = rects.iter().copied().fold(rects[0], join);
    let size = g.iter().map(|l| l.size).fold(0.0, f32::max);
    let em = size;
    let near = |a: f32, b: f32| (a - b).abs() < 2.0;
    let body: &[Rect] = if n > 1 { &rects[1..] } else { &rects };
    let same_left = spread(body.iter().map(|r| r[0])) < 2.0;
    let flush = n > 1
        && rects[..n - 1]
            .iter()
            .all(|r| near(r[2], edge) || near(r[2], rect[2]));
    let align = if n > 1 {
        let lefts = spread(rects.iter().map(|r| r[0]));
        if same_left && flush && (n > 2 || near(rects[0][2], edge) && stretched(&g[0], &g[1])) {
            Align::Justify
        } else if lefts < 2.0 {
            Align::Left
        } else if spread(rects.iter().map(|r| mid(*r))) < 2.5 {
            Align::Center
        } else if spread(rects.iter().map(|r| r[2])) < 1.5 {
            Align::Right
        } else {
            Align::Left
        }
    } else {
        let r = rects[0];
        let (a, b) = (r[0] - room.x0, room.x1 - r[2]);
        let tight = room.cell && a < 0.7 * em && b < 0.7 * em;
        let inset = if room.cell { 0.6 } else { 1.5 };
        if tight || a < 0.6 * em {
            room.hint.unwrap_or_default()
        } else if near(mid(r), middle) && a > inset * em {
            Align::Center
        } else if let Some(h) = room.hint {
            h
        } else if b < 0.8 * em && a > 1.5 * b.max(4.0)
            || !room.cell && near(r[2], edge) && r[0] - left > 80.0
        {
            Align::Right
        } else {
            Align::Left
        }
    };
    let mut own = g.to_vec();
    let stops = matches!(align, Align::Left | Align::Justify);
    let numbered = n < 4 && keep_number_gap(&mut own[0], stops);
    let g = &own[..];
    let inner = body.iter().map(|r| r[0]).fold(f32::MAX, f32::min);
    let (first, indent) = match align {
        Align::Left | Align::Justify => {
            // No right indent when every line ends where the full width would end it too.
            let fits = g
                .windows(2)
                .all(|w| w[0].rect[2] + 0.2 * em + first_word(&w[1]) > room.x1 - 0.3 * em);
            let r = if fits && align == Align::Left {
                0.0
            } else {
                (room.x1 - edge.max(rect[2])).max(0.0)
            };
            (rects[0][0] - inner, (inner - room.x0, r))
        }
        Align::Right => (0.0, (0.0, room.x1 - rect[2])),
        Align::Center => {
            let shift = 2.0 * (mid(rect) - f32::midpoint(room.x0, room.x1));
            if shift.abs() < 3.0 {
                (0.0, (0.0, 0.0))
            } else {
                (0.0, (shift.max(0.0), (-shift).max(0.0)))
            }
        }
    };
    let (Some(f), Some(l)) = (g.first(), g.last()) else {
        return Para::default();
    };
    let mark = mark_of(&f.text()).map(|m| m.0);
    // Tab stops: where the pieces after the tabs begin, or end when that is the right edge.
    let mut tabs = Vec::new();
    for s in g {
        for (k, c) in s.chars.iter().enumerate() {
            if c.text != "\t" {
                continue;
            }
            let end = s.chars[k + 1..]
                .iter()
                .take_while(|c| c.text != "\t")
                .last()
                .map_or(c.rect[2], |c| c.rect[2]);
            let title = numbered && tabs.is_empty();
            if near(end, edge) && n == 1 && mark.is_none() && !title {
                tabs.push((end - room.x0, true));
            } else {
                tabs.push((c.rect[2] - room.x0, false));
            }
        }
    }
    let hang = text_start(f).filter(|_| mark.is_some());
    // A hanging first line: the text after the mark begins where the other lines do.
    let (first, indent) = match hang {
        Some(x) if n == 1 && align == Align::Left => (rects[0][0] - x, (x - room.x0, indent.1)),
        _ => (first, indent),
    };
    let clean = |v: f32| if v.abs() < 1.0 { 0.0 } else { v };
    Para {
        rect,
        base: (f.base, l.base),
        align,
        first: clean(first),
        indent: (clean(indent.0).max(0.0), clean(indent.1).max(0.0)),
        pitch: if n > 1 {
            (l.base - f.base) / (n - 1) as f32
        } else {
            0.0
        },
        lines: n,
        size: (size * 2.0).round() / 2.0,
        mark,
        tabs,
        full: l.rect[2] > edge - 6.0 * em && !matches!(align, Align::Center | Align::Right),
        runs: runs(g),
        ..Para::default()
    }
}

/// Keep the marks of real lists (bullets that hang out, numbers that count up) and take them
/// out of the text; other marks stay text.
fn lists(l: &mut [Para]) {
    let follows = |a: &Para, b: &Para| match (&a.mark, &b.mark) {
        (
            Some(Mark::Number {
                value: x,
                format: f,
                after: c,
            }),
            Some(Mark::Number {
                value: y,
                format: g,
                after: d,
            }),
        ) => x + 1 == *y && f == g && c == d && (a.rect[0] - b.rect[0]).abs() < 8.0,
        _ => false,
    };
    let keep: Vec<bool> = (0..l.len())
        .map(|k| {
            if l[k].first >= 0.0 {
                return false;
            }
            match &l[k].mark {
                Some(Mark::Bullet(_)) => true,
                Some(Mark::Number { .. }) => {
                    k > 0 && follows(&l[k - 1], &l[k])
                        || l.get(k + 1).is_some_and(|n| follows(&l[k], n))
                }
                None => false,
            }
        })
        .collect();
    for (p, keep) in l.iter_mut().zip(keep) {
        if keep {
            strip_mark(p);
        } else {
            p.mark = None;
            // One line with its number: no hanging line to line up with.
            if p.lines == 1 && p.first < 0.0 && !p.text().contains('\t') {
                p.indent.0 += p.first;
                p.first = 0.0;
                p.indent.0 = p.indent.0.max(0.0);
            }
        }
    }
}

fn strip_mark(p: &mut Para) {
    let Some((_, n)) = mark_of(&p.text()) else {
        return;
    };
    let mut left = n;
    let mut lead = true;
    for r in &mut p.runs {
        let mut out = String::new();
        for c in r.text.chars() {
            if left > 0 {
                left -= 1;
            } else if !(lead && c.is_whitespace()) {
                lead = false;
                out.push(c);
            }
        }
        r.text = out;
    }
    p.runs.retain(|r| !r.text.is_empty());
    p.tabs.clear();
}
