//! Columns of a page, texts side by side, and the order of everything in a column.
use crate::page::{area, holds, join, Rect, Ruling, Seg};
use crate::para::{column_align, mark_of, paragraphs, shared, Room};
use crate::table::Grid;
use crate::{Align, Anchor, Block, Border, Cell, Para, Pic, Table, Zone};

/// Something at a place.
#[derive(Debug, Clone)]
pub(crate) enum Item {
    Text(Seg),
    Table(Table),
    Pic(Pic),
    Rule(Ruling),
}

impl Item {
    pub(crate) fn rect(&self) -> Rect {
        match self {
            Item::Text(s) => s.rect,
            Item::Table(t) => t.rect,
            Item::Pic(p) => p.rect,
            Item::Rule(r) => [r.from, r.at - 0.5, r.to, r.at + 0.5],
        }
    }
}

/// Items beside each other.
#[derive(Debug, Clone)]
struct Band {
    rect: Rect,
    items: Vec<Item>,
}

impl Band {
    fn texts(&self) -> impl Iterator<Item = &Seg> {
        self.items.iter().filter_map(|i| match i {
            Item::Text(s) => Some(s),
            _ => None,
        })
    }

    fn only_text(&self) -> bool {
        self.items.iter().all(|i| matches!(i, Item::Text(_)))
    }

    fn base(&self) -> f32 {
        self.texts().map(|s| s.base).fold(f32::MIN, f32::max)
    }

    fn size(&self) -> f32 {
        self.texts().map(|s| s.size).fold(0.0, f32::max)
    }
}

/// Lines of text by baseline; every table, picture and line across on its own.
fn bands(items: Vec<Item>) -> Vec<Band> {
    let mut out: Vec<Band> = Vec::new();
    let (mut text, rest): (Vec<Item>, Vec<Item>) =
        items.into_iter().partition(|i| matches!(i, Item::Text(_)));
    let base = |i: &Item| match i {
        Item::Text(s) => s.base,
        _ => 0.0,
    };
    text.sort_by(|a, b| base(a).total_cmp(&base(b)));
    for t in text {
        let Item::Text(s) = &t else { continue };
        let level = out
            .last()
            .is_some_and(|b| (b.base() - s.base).abs() < 0.3 * s.size.min(b.size()));
        match out.last_mut().filter(|_| level) {
            Some(b) => {
                b.rect = join(b.rect, s.rect);
                b.items.push(t);
            }
            None => out.push(Band {
                rect: s.rect,
                items: vec![t],
            }),
        }
    }
    out.extend(rest.into_iter().map(|i| Band {
        rect: i.rect(),
        items: vec![i],
    }));
    for b in &mut out {
        b.items.sort_by(|a, c| a.rect()[0].total_cmp(&c.rect()[0]));
        marks(b);
    }
    out.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    out
}

/// A list mark and the text after it are one piece.
fn marks(b: &mut Band) {
    let mut k = 0;
    while k + 1 < b.items.len() {
        let joins = match (&b.items[k], &b.items[k + 1]) {
            (Item::Text(a), Item::Text(c)) => {
                let t = a.text();
                mark_of(&t).is_some_and(|m| m.1 == t.chars().count())
                    && c.rect[0] - a.rect[2] < 4.5 * a.size
            }
            _ => false,
        };
        if joins {
            if let (Item::Text(mut a), Item::Text(c)) = (b.items.remove(k), b.items.remove(k)) {
                a.append(c, "\t");
                b.items.insert(k, Item::Text(a));
            }
        }
        k += 1;
    }
}

type Gaps = Vec<(f32, f32)>;

/// Free stretches of `x0..x1` beside `items`.
fn free<'a>(items: impl Iterator<Item = &'a Item>, x0: f32, x1: f32) -> Gaps {
    let mut l: Vec<(f32, f32)> = items.map(|i| (i.rect()[0], i.rect()[2])).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut at = x0 - 1000.0;
    for (a, b) in l {
        if a > at {
            out.push((at, a));
        }
        at = at.max(b);
    }
    out.push((at, x1 + 1000.0));
    out
}

fn common(a: &Gaps, b: &Gaps, least: f32) -> Gaps {
    let mut out = Vec::new();
    for p in a {
        for q in b {
            let r = (p.0.max(q.0), p.1.min(q.1));
            if r.1 - r.0 >= least {
                out.push(r);
            }
        }
    }
    out
}

/// Gaps with something on both sides.
fn inner(g: &Gaps, x0: f32, x1: f32) -> Gaps {
    g.iter().copied().filter(|g| g.0 > x0 && g.1 < x1).collect()
}

/// Whether a gap is left where columns could part.
fn could_part(g: &Gaps, x0: f32, x1: f32) -> bool {
    g.iter()
        .any(|g| g.1.min(x1 - 60.0) - g.0.max(x0 + 60.0) >= 9.0)
}

/// Lines over a column that begin well above the column beside it: a title of both.
fn over_both(run: &[Band], gaps: &Gaps) -> usize {
    let side = |b: &Band| {
        let first = column(gaps, b.items[0].rect());
        b.items
            .iter()
            .all(|i| column(gaps, i.rect()) == first)
            .then_some(first)
    };
    let Some(one) = run.first().and_then(side) else {
        return 0;
    };
    let other = run.iter().position(|b| side(b) != Some(one));
    let Some(top) = other.map(|k| run[k].rect[1]) else {
        return 0;
    };
    run.iter()
        .take_while(|b| side(b) == Some(one) && top - b.rect[1] > 2.2 * b.size().max(8.0))
        .count()
}

/// Whether the first line of `run` is the short last one of a paragraph over both columns.
fn last_line(over: &[Item], run: &[Band], gaps: &Gaps) -> bool {
    let (Some(Item::Text(p)), Some(b)) = (over.last(), run.first()) else {
        return false;
    };
    let [Item::Text(s)] = b.items.as_slice() else {
        return false;
    };
    let step = s.base - p.base;
    let crosses = gaps
        .iter()
        .any(|g| p.rect[0] < g.0 && p.rect[2] > g.1 + 10.0);
    crosses
        && (s.size - p.size).abs() < 0.3
        && (s.rect[0] - p.rect[0]).abs() < 1.5
        && step > 0.0
        && step < 1.7 * s.size
        && run
            .get(1)
            .is_none_or(|n| n.rect[1] - b.rect[1] > step + 1.0)
}

/// The column (of those between `gaps`) of a box.
fn column(gaps: &Gaps, r: Rect) -> usize {
    let m = f32::midpoint(r[0], r[2]);
    gaps.iter().filter(|g| f32::midpoint(g.0, g.1) < m).count()
}

/// Whether the text of `run` stands in columns between `gaps`.
fn is_columns(run: &[Band], gaps: &Gaps, x0: f32, x1: f32, known: bool) -> bool {
    let n = gaps.len() + 1;
    let mut widths: Vec<Vec<f32>> = vec![Vec::new(); n];
    for b in run {
        for i in &b.items {
            match i {
                Item::Text(s) => widths[column(gaps, s.rect)].push(s.rect[2] - s.rect[0]),
                Item::Rule(_) => {}
                _ => widths[column(gaps, i.rect())].extend([1e4; 5]),
            }
        }
    }
    (0..n).all(|c| {
        let from = if c == 0 { x0 } else { gaps[c - 1].1 };
        let to = if c == n - 1 { x1 } else { gaps[c].0 };
        let w = &mut widths[c];
        w.sort_by(f32::total_cmp);
        let least = if known { 1 } else { 6 };
        to - from > 90.0 && w.len() >= least && (known || w[w.len() / 2] > 0.55 * (to - from))
    })
}

/// Content between `x0` and `x1` as parts with one or more columns. `gutters` are the middles
/// of column gaps met before.
pub(crate) fn zones(items: Vec<Item>, x0: f32, x1: f32, gutters: &mut Vec<f32>) -> Vec<Zone> {
    let bands = bands(items);
    let mut out: Vec<Zone> = Vec::new();
    let mut single: Vec<Item> = Vec::new();
    let mut k = 0;
    while k < bands.len() {
        let mut gaps = free(bands[k].items.iter(), x0, x1);
        let mut end = k;
        let mut n = k + 1;
        let mut good: Gaps = Vec::new();
        while n <= bands.len() {
            if !could_part(&gaps, x0, x1) {
                break;
            }
            let g: Gaps = inner(&gaps, x0 + 60.0, x1 - 60.0);
            let run = &bands[k..n];
            let left = |g: &(f32, f32)| run.iter().any(|b| b.rect[0] < g.0);
            let right = |g: &(f32, f32)| run.iter().any(|b| b.rect[2] > g.1);
            let g: Gaps = g.into_iter().filter(|g| left(g) && right(g)).collect();
            let known = !g.is_empty()
                && g.iter()
                    .all(|g| gutters.iter().any(|x| *x > g.0 - 2.0 && *x < g.1 + 2.0));
            if !g.is_empty() && is_columns(run, &g, x0, x1, known) {
                end = n;
                good = g;
            }
            if n == bands.len() {
                break;
            }
            gaps = common(&gaps, &free(bands[n].items.iter(), x0, x1), 9.0);
            n += 1;
        }
        let title = if end > k {
            usize::from(last_line(&single, &bands[k..end], &good))
                .max(over_both(&bands[k..end], &good))
        } else {
            0
        };
        for b in &bands[k..k + title] {
            single.extend(b.items.iter().cloned());
        }
        k += title;
        if end == k {
            single.extend(bands[k].items.iter().cloned());
            k += 1;
            continue;
        }
        if !single.is_empty() {
            out.push(Zone {
                edges: vec![(x0, x1)],
                columns: vec![flow(std::mem::take(&mut single), x0, x1)],
            });
        }
        gutters.extend(good.iter().map(|g| f32::midpoint(g.0, g.1)));
        let mut cols: Vec<Vec<Item>> = vec![Vec::new(); good.len() + 1];
        for b in &bands[k..end] {
            for i in &b.items {
                cols[column(&good, i.rect())].push(i.clone());
            }
        }
        // The edges are those of the text, the outer ones of the page where text reaches them.
        let edges: Vec<(f32, f32)> = cols
            .iter()
            .enumerate()
            .map(|(c, l)| {
                let r = l
                    .iter()
                    .map(Item::rect)
                    .reduce(join)
                    .unwrap_or([x0, 0.0, x1, 0.0]);
                let a = if c == 0 { x0 } else { r[0] };
                (a, if c == good.len() { x1 } else { r[2] })
            })
            .collect();
        let columns = cols
            .into_iter()
            .zip(&edges)
            .map(|(l, e)| flow(l, e.0, e.1))
            .collect();
        out.push(Zone { edges, columns });
        k = end;
    }
    if !single.is_empty() {
        out.push(Zone {
            edges: vec![(x0, x1)],
            columns: vec![flow(single, x0, x1)],
        });
    }
    out
}

/// Text lines waiting to become paragraphs.
fn flush(lines: &mut Vec<Seg>, x0: f32, x1: f32, out: &mut Vec<Block>) {
    let room = Room {
        x0,
        x1,
        full: None,
        hint: None,
        cell: false,
    };
    out.extend(
        paragraphs(std::mem::take(lines), room)
            .into_iter()
            .map(Block::Para),
    );
}

/// One line of the pieces of a band.
fn one_line(b: Band) -> Option<Seg> {
    let mut out: Option<Seg> = None;
    for i in b.items {
        let Item::Text(s) = i else { continue };
        match &mut out {
            Some(o) => {
                let wide = s.rect[0] - o.rect[2] > 2.2 * o.size;
                o.append(s, if wide { "\t" } else { " " });
            }
            None => out = Some(s),
        }
    }
    out
}

/// The content of one column from top to bottom.
fn flow(items: Vec<Item>, x0: f32, x1: f32) -> Vec<Block> {
    let bands = bands(items);
    let mut out = Vec::new();
    let mut lines: Vec<Seg> = Vec::new();
    let mut k = 0;
    while k < bands.len() {
        if let Some((n, t)) = side_by_side(&bands[k..], x0, x1) {
            flush(&mut lines, x0, x1, &mut out);
            out.push(Block::Table(t));
            k += n;
            continue;
        }
        let b = bands[k].clone();
        k += 1;
        if b.only_text() {
            lines.extend(one_line(b));
            continue;
        }
        flush(&mut lines, x0, x1, &mut out);
        for i in b.items {
            out.push(match i {
                Item::Table(t) => Block::Table(t),
                Item::Pic(p) => Block::Pic(p),
                Item::Rule(r) => Block::Rule(
                    [r.from, r.at, r.to, r.at],
                    Border {
                        width: r.width,
                        color: r.color,
                    },
                ),
                Item::Text(_) => continue,
            });
        }
    }
    flush(&mut lines, x0, x1, &mut out);
    out
}

/// Texts beside each other from the first of `bands` on: a table without lines, or a letter
/// head. Gives the number of bands it takes.
fn side_by_side(bands: &[Band], x0: f32, x1: f32) -> Option<(usize, Table)> {
    let first = bands.first()?;
    let broad = |i: &Item| matches!(i, Item::Table(t) if t.rect[2] - t.rect[0] > 0.6 * (x1 - x0));
    let rule = |i: &Item| matches!(i, Item::Rule(_));
    if first.items.iter().any(|i| broad(i) || rule(i)) {
        return None;
    }
    // A picture has the lines beside it with it.
    let mut n = 1;
    let mut low = first.rect[3];
    let mut gaps = free(first.items.iter(), x0, x1);
    let has_pic = |b: &Band| {
        let l = &mut b.items.iter();
        l.any(|i| matches!(i, Item::Pic(_) | Item::Table(_)))
    };
    let mut pic = has_pic(first);
    let interior = |g: &Gaps, run: &[Band]| -> Gaps {
        g.iter()
            .copied()
            .filter(|g| {
                run.iter()
                    .any(|b| b.items.iter().any(|i| i.rect()[2] <= g.0 + 0.1))
                    && run
                        .iter()
                        .any(|b| b.items.iter().any(|i| i.rect()[0] >= g.1 - 0.1))
            })
            .collect()
    };
    let starts = first.items.len() > 1
        || bands
            .get(1)
            .is_some_and(|b| (pic || has_pic(b)) && b.rect[1] < first.rect[3] - 2.0);
    if !starts {
        return None;
    }
    let mut multi = usize::from(first.items.len() > 1);
    let mut kept = interior(&gaps, &bands[..1]);
    while let Some(b) = bands.get(n) {
        if b.items.iter().any(broad) {
            break;
        }
        let rule = b.items.iter().any(|i| matches!(i, Item::Rule(_)));
        let g = common(&gaps, &free(b.items.iter(), x0, x1), 5.0);
        let within = interior(&g, &bands[..=n]);
        if within.is_empty() {
            break;
        }
        let size = b.size().max(6.0);
        let space = b.rect[1] - low;
        let beside = b.rect[1] < low - 2.0;
        let many = b.items.len() > 1;
        let far = if within.len() == 1 || multi < 4 {
            100.0
        } else {
            2.4 * size
        };
        let col = column(&within, b.rect);
        let fits = if rule {
            // A line across closes nothing when it stays in one column.
            space < 1.5 * size
        } else if many {
            space < far && within.len() + 1 >= kept.len()
        } else if beside {
            true
        } else if col == 0 {
            space < 0.6 * size && kept.len() < 3
        } else {
            space < far
        };
        // A line in the gap between two texts is not beside them.
        let between = !many && !rule && !beside && within.len() > kept.len() && space > size;
        if !fits || between {
            break;
        }
        gaps = g;
        kept = within;
        pic |= has_pic(b);
        multi += usize::from(many);
        low = low.max(b.rect[3]);
        n += 1;
    }
    let run = &bands[..n];
    // A single line with a wide gap is a line with a tab.
    let others = run
        .iter()
        .filter(|b| b.items.len() == 1 && column(&kept, b.rect) > 0)
        .count();
    if std::env::var_os("DBG").is_some() {
        eprintln!(
            "SBS n={n} multi={multi} kept={kept:?} first={:?} next={:?}",
            first
                .items
                .iter()
                .map(|i| if let Item::Text(s) = i {
                    s.text()
                } else {
                    "-".into()
                })
                .collect::<Vec<_>>(),
            bands.get(n).map(|b| (
                b.rect,
                b.items
                    .iter()
                    .map(|i| if let Item::Text(s) = i {
                        s.text()
                    } else {
                        "-".into()
                    })
                    .collect::<Vec<_>>()
            ))
        );
    }
    if kept.is_empty() || !(multi >= 2 || pic && n > 1 || multi == 1 && others > 0) {
        return None;
    }
    Some((n, build(run, &kept, pic, x0, x1)))
}

fn build(run: &[Band], gaps: &Gaps, pic: bool, x0: f32, x1: f32) -> Table {
    let cols = gaps.len() + 1;
    let mut xs = vec![x0];
    xs.extend(gaps.iter().map(|g| f32::midpoint(g.0, g.1)));
    let end = run.iter().map(|b| b.rect[2]).fold(x1, f32::max);
    xs.push(end);
    let of = |c: usize| -> Vec<Rect> {
        run.iter()
            .flat_map(Band::texts)
            .filter(|s| column(gaps, s.rect) == c)
            .map(|s| s.rect)
            .collect()
    };
    let hints: Vec<Option<Align>> = (0..cols).map(|c| shared(&of(c))).collect();
    let centred = hints
        .iter()
        .filter(|h| matches!(h, Some(Align::Center)))
        .count();
    let texts: Vec<&Band> = run.iter().filter(|b| b.size() > 0.0).collect();
    let multi = texts.iter().filter(|b| b.items.len() > 1).count();
    let by_rows = !pic
        && centred * 2 < cols
        && texts.len() > 1
        && multi as f32 >= if cols > 2 { 0.4 } else { 0.8 } * texts.len() as f32;
    // Rows: each line with something in the first column begins one.
    let mut rows: Vec<Vec<&Band>> = Vec::new();
    for b in run {
        let starts =
            by_rows && (b.items.len() > 1 && b.items.iter().any(|i| column(gaps, i.rect()) == 0));
        if starts || rows.is_empty() {
            rows.push(vec![b]);
        } else if let Some(r) = rows.last_mut() {
            r.push(b);
        }
    }
    let rect = run.iter().map(|b| b.rect).reduce(join).unwrap_or_default();
    let mut tops: Vec<f32> = rows.iter().map(|r| r[0].rect[1]).collect();
    tops.push(rect[3]);
    let mut t = Table {
        rect: [x0, rect[1], end, rect[3]],
        rows: tops.windows(2).map(|w| w[1] - w[0]).collect(),
        plain: !by_rows,
        ..Table::default()
    };
    // Below the text of the last row is as much room as in the others.
    if let ([_, .., last], true) = (t.rows.as_mut_slice(), by_rows) {
        let least = tops.windows(2).rev().skip(1).map(|w| w[1] - w[0]);
        *last = last.max(least.fold(f32::MAX, f32::min).min(2.0 * *last));
    }
    for (r, l) in rows.iter().enumerate() {
        for c in 0..cols {
            let items: Vec<Item> = l
                .iter()
                .flat_map(|b| b.items.iter())
                .filter(|i| column(gaps, i.rect()) == c)
                .cloned()
                .collect();
            let full = of(c).iter().map(|r| r[2]).fold(f32::MIN, f32::max);
            t.cells.push(Cell {
                at: (c, r),
                span: (1, 1),
                blocks: in_cell(
                    items,
                    Room {
                        x0: xs[c],
                        x1: xs[c + 1],
                        full: Some(full),
                        hint: hints[c],
                        cell: true,
                    },
                ),
                ..Cell::default()
            });
        }
    }
    t.xs = xs;
    t
}

/// The content of a cell.
fn in_cell(items: Vec<Item>, room: Room) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut lines: Vec<Seg> = Vec::new();
    let put = |lines: &mut Vec<Seg>, out: &mut Vec<Block>| {
        out.extend(
            paragraphs(std::mem::take(lines), room)
                .into_iter()
                .map(Block::Para),
        );
    };
    for b in bands(items) {
        if b.only_text() {
            lines.extend(one_line(b));
            continue;
        }
        put(&mut lines, &mut out);
        for i in b.items {
            match i {
                Item::Pic(p) => out.push(Block::Pic(p)),
                Item::Table(t) => out.push(Block::Table(t)),
                Item::Rule(r) => out.push(Block::Rule(
                    [r.from, r.at, r.to, r.at],
                    Border {
                        width: r.width,
                        color: r.color,
                    },
                )),
                Item::Text(_) => {}
            }
        }
    }
    put(&mut lines, &mut out);
    out
}

/// Tables of the ruling-line `grids`, taking the texts and pictures inside them. `boxed` keeps
/// frames with a single cell.
pub(crate) fn ruled(
    grids: Vec<Grid>,
    segs: &mut Vec<Seg>,
    pics: &mut Vec<Pic>,
    fills: &mut Vec<(Rect, [u8; 3])>,
) -> (Vec<Table>, Vec<Grid>) {
    let mut out = Vec::new();
    let mut rest = Vec::new();
    // The smallest first: a table in the cell of another one.
    let mut grids = grids;
    grids.sort_by(|a, b| area(a.rect).total_cmp(&area(b.rect)));
    for g in grids {
        let spans = g.cells();
        let inside = |s: &Seg| holds(g.rect, s.rect);
        let filled = spans
            .iter()
            .filter(|s| segs.iter().any(|t| holds(g.cell_rect(**s), t.rect)))
            .count();
        let small = spans.len() > 1 && filled < 2 && spans.len() < 6;
        if filled == 0 && spans.len() < 9 || small {
            rest.push(g);
            continue;
        }
        let (mut mine, other): (Vec<Seg>, Vec<Seg>) =
            std::mem::take(segs).into_iter().partition(inside);
        *segs = other;
        let (mine_p, other): (Vec<Pic>, Vec<Pic>) = std::mem::take(pics)
            .into_iter()
            .partition(|p| holds(g.rect, p.rect) && area(p.rect) < 0.9 * area(g.rect));
        *pics = other;
        let mut mine_p = mine_p;
        // The text in the cells of each column (or of cells over the same columns).
        let mut single: Vec<((usize, usize), Rect)> = Vec::new();
        for s in &spans {
            let r = g.cell_rect(*s);
            let on = mine.iter().filter(|t| holds(r, t.rect));
            single.extend(on.map(|t| ((s.0, s.2), t.rect)));
        }
        let mut t = Table {
            rect: g.rect,
            xs: g.xs.clone(),
            rows: g.ys.windows(2).map(|w| w[1] - w[0]).collect(),
            ..Table::default()
        };
        for s in spans {
            let r = g.cell_rect(s);
            let mut items: Vec<Item> = Vec::new();
            let mut k = 0;
            while k < mine.len() {
                if holds(r, mine[k].rect) {
                    items.push(Item::Text(mine.remove(k)));
                } else {
                    k += 1;
                }
            }
            k = 0;
            while k < mine_p.len() {
                if holds(r, mine_p[k].rect) {
                    items.push(Item::Pic(mine_p.remove(k)));
                } else {
                    k += 1;
                }
            }
            let column: Vec<Rect> = single
                .iter()
                .filter(|c| c.0 == (s.0, s.2))
                .map(|c| c.1)
                .collect();
            let content = items.iter().map(Item::rect).reduce(join);
            let line = |b: Option<Ruling>| {
                b.map(|b| Border {
                    width: b.width.clamp(0.25, 6.0),
                    color: b.color,
                })
            };
            let fill = fills
                .iter()
                .rev()
                .find(|f| {
                    f.0[0] < r[0] + 3.0
                        && f.0[1] < r[1] + 3.0
                        && f.0[2] > r[2] - 3.0
                        && f.0[3] > r[3] - 3.0
                })
                .map(|f| f.1)
                .filter(|c| *c != [255; 3]);
            t.cells.push(Cell {
                at: (s.0, s.1),
                span: (s.2, s.3),
                blocks: in_cell(
                    items,
                    Room {
                        x0: r[0],
                        x1: r[2],
                        full: Some(r[2] - 4.0),
                        hint: column_align(&column, r[0], r[2]),
                        cell: true,
                    },
                ),
                fill,
                borders: [
                    line(g.side(s.0, s.1)),
                    line(g.edge(s.0, s.1)),
                    line(g.side(s.0 + s.2, s.1)),
                    line(g.edge(s.0, s.1 + s.3)),
                ],
                anchor: content.map_or(Anchor::Top, |c| anchor(r, c)),
            });
        }
        // Text on a line between two cells: the nearest one before it.
        for s in mine {
            let at = t.cells.iter().position(|c| {
                let r = g.cell_rect((c.at.0, c.at.1, c.span.0, c.span.1));
                s.rect[0] < r[2] && s.rect[2] > r[0] && s.base > r[1] && s.base < r[3] + 1.0
            });
            if let Some(c) = at.and_then(|k| t.cells.get_mut(k)) {
                let r = Room {
                    x0: s.rect[0],
                    x1: s.rect[2],
                    full: None,
                    hint: None,
                    cell: true,
                };
                c.blocks
                    .extend(paragraphs(vec![s], r).into_iter().map(Block::Para));
            }
        }
        // Its shading is not a drawing of its own.
        fills.retain(|f| {
            !(f.0[0] > g.rect[0] - 3.0
                && f.0[1] > g.rect[1] - 3.0
                && f.0[2] < g.rect[2] + 3.0
                && f.0[3] < g.rect[3] + 3.0)
        });
        t.head = usize::from(heading_row(&t));
        out.push(t);
    }
    (out, rest)
}

/// The first row is all bold or shaded, the second one is not.
fn heading_row(t: &Table) -> bool {
    let strong = |r: usize| {
        let l: Vec<&Cell> = t
            .cells
            .iter()
            .filter(|c| c.at.1 == r && !c.blocks.is_empty())
            .collect();
        l.len() > 1
            && (l.iter().all(|c| c.fill.is_some())
                || l.iter().all(|c| {
                    c.blocks.iter().all(|b| match b {
                        Block::Para(p) => p.runs.iter().all(|r| r.style.bold),
                        _ => false,
                    })
                }))
    };
    t.rows.len() > 1 && strong(0) && !strong(1)
}

fn anchor(cell: Rect, c: Rect) -> Anchor {
    let (over, under) = (c[1] - cell[1], cell[3] - c[3]);
    if over + under < 7.0 {
        // No room to tell: the usual place.
        return if (over - under).abs() < 3.0 {
            Anchor::Middle
        } else {
            Anchor::Top
        };
    }
    if (over - under).abs() < 0.25 * (over + under) + 1.0 {
        Anchor::Middle
    } else if under < 0.25 * (over + under) {
        Anchor::Bottom
    } else {
        Anchor::Top
    }
}

/// Every paragraph of `blocks`, those in tables too.
pub(crate) fn each(blocks: &mut [Block], f: &mut dyn FnMut(&mut Para)) {
    for b in blocks {
        match b {
            Block::Para(p) => f(p),
            Block::Table(t) => {
                for c in &mut t.cells {
                    each(&mut c.blocks, f);
                }
            }
            _ => {}
        }
    }
}
