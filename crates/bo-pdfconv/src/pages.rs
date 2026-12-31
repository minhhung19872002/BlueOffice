//! Pages to a document: reads every page, finds what repeats, lays out and joins.
use crate::layout::{each, ruled, zones, Item};
use crate::marks::take;
use crate::page::{
    area, drawn, drawn_bullets, holds, join, near, read, Ch, Raw, Rect, Ruling, Seg,
};
use crate::pictures::Canvas;
use crate::table::grids;
use crate::{Align, Block, Border, Document, Para, Pic, Run, Sheet, Style, Table, Turned, Zone};
use bo_pdfread::{FieldKind, FormField, PdfDocument};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Values of the form fields as text at their places.
fn fields(l: &[(FormField, Option<Border>)], page: usize, body: f32, segs: &[Seg]) -> Vec<Seg> {
    l.iter()
        .filter(|(f, _)| f.page == page)
        .filter_map(|(f, frame)| {
            let r = f.rect;
            let high = r[3] - r[1];
            let mut size = (high * 0.7).clamp(6.0, body.max(6.0));
            let tick = matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio);
            // The sign of a tick box is its frame.
            let frame = frame.filter(|_| !tick);
            let text = match f.kind {
                FieldKind::CheckBox | FieldKind::Radio => {
                    if f.checked { "☒" } else { "☐" }.to_owned()
                }
                FieldKind::Text | FieldKind::Combo | FieldKind::List
                    if f.value.trim().is_empty() =>
                {
                    // As wide as its frame.
                    let n = frame.map_or(4.0, |_| ((r[2] - r[0]) / size - 0.5).clamp(1.0, 80.0));
                    "\u{2003}".repeat(n as usize)
                }
                FieldKind::Text | FieldKind::Combo | FieldKind::List => {
                    f.value.replace(['\r', '\n'], " ")
                }
                _ => return None,
            };
            let mut base = f32::midpoint(r[1], r[3]) + 0.33 * size;
            // A box to tick stands on the line of its text.
            if tick {
                let beside = segs
                    .iter()
                    .filter(|s| s.base > r[1] && s.base < r[3] + 3.0 && s.size < 2.0 * high)
                    .min_by(|a, b| {
                        let d = |s: &Seg| (s.rect[0] - r[2]).abs();
                        d(a).total_cmp(&d(b))
                    });
                if let Some(s) = beside {
                    size = s.size;
                    base = s.base;
                }
            }
            let n = text.chars().count().max(1) as f32;
            let letter = if frame.is_some() && f.value.trim().is_empty() {
                size
            } else {
                0.5 * size
            };
            let w = (r[2] - r[0]).min(n * letter).max(0.4 * size) / n;
            let style = Arc::new(Style {
                family: "Times New Roman".into(),
                size: (size * 2.0).round() / 2.0,
                field: Some(f.name.clone()),
                frame,
                ..Style::default()
            });
            let chars: Vec<Ch> = text
                .chars()
                .enumerate()
                .map(|(k, c)| {
                    let x = r[0] + 2.0 + k as f32 * w;
                    Ch {
                        text: c.to_string(),
                        rect: [x, base - 0.8 * size, x + w, base + 0.2 * size],
                        style: style.clone(),
                    }
                })
                .collect();
            let rect = chars.iter().map(|c| c.rect).reduce(join)?;
            Some(Seg {
                rect,
                base,
                size,
                chars,
            })
        })
        .collect()
}

/// Whether two boxes stand on one line beside each other, as the bars of a chart.
fn bars(a: Rect, b: Rect) -> bool {
    let wide = (a[2] - a[0]).min(b[2] - b[0]);
    let gap = (b[0] - a[2]).max(a[0] - b[2]);
    (a[3] - b[3]).abs() < 0.6 && wide > 3.0 && a[3] - a[1] > 3.0 && gap < (1.2 * wide).min(40.0)
}

/// Drawings close to each other, with the ruling lines at them.
fn clusters(boxes: Vec<Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for b in boxes {
        let mut b = b;
        while let Some(k) = out.iter().position(|o| near(*o, b, 5.0) || bars(*o, b)) {
            b = join(b, out.swap_remove(k));
        }
        out.push(b);
    }
    out
}

struct Parts {
    size: (f32, f32),
    items: Vec<Item>,
    turned: Vec<Turned>,
    behind: Vec<Pic>,
    ground: Option<[u8; 3]>,
}

/// Tables, pictures and text pieces of a page.
fn parts(
    doc: &mut PdfDocument,
    index: usize,
    form: &[(FormField, Option<Border>)],
) -> Result<Parts, String> {
    let (mut raw, page) = read(doc, index)?;
    let whole = raw.size.0 * raw.size.1;
    let mut ground = None;
    raw.fills.retain(|(r, c)| {
        let all = area(*r) > 0.96 * whole;
        if all {
            ground = (*c != [255; 3]).then_some(*c);
        }
        !all
    });
    let body = raw
        .segs
        .iter()
        .map(|s| s.size)
        .fold(0.0, f32::max)
        .min(11.0);
    let filled = fields(form, index, if body > 0.0 { body } else { 11.0 }, &raw.segs);
    raw.segs.extend(filled);
    drawn_bullets(&mut raw);
    let mut tables = Vec::new();
    // A frame around the whole page is not a table.
    let frame = |r: &Ruling, long: f32| r.len() > 0.9 * long;
    let (w, h) = raw.size;
    raw.h
        .retain(|r| !(frame(r, w) && (r.at < 0.06 * h || r.at > 0.94 * h)));
    raw.v
        .retain(|r| !(frame(r, h) && (r.at < 0.06 * w || r.at > 0.94 * w)));
    shading_lines(&mut raw);
    let found = grids(&mut raw.h, &mut raw.v);
    let (t, rest) = ruled(found, &mut raw.segs, &mut raw.pics, &mut raw.fills);
    tables.extend(t);
    // A frame with nothing in it is a drawing, a small one a box to tick.
    let mut boxes: Vec<Rect> = raw.art.clone();
    boxes.extend(rest.iter().map(|g| g.rect));
    let ticks: Vec<Rect> = form
        .iter()
        .map(|f| &f.0)
        .filter(|f| f.page == index && matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio))
        .map(|f| f.rect)
        .collect();
    let small = |b: &Rect| b[2] - b[0] < 18.0 && b[3] - b[1] < 18.0;
    let mut panels: Vec<(Rect, [u8; 3])> = Vec::new();
    for (r, c) in std::mem::take(&mut raw.fills) {
        // The mitred corner of a line.
        if r[2] - r[0] < 2.0 && r[3] - r[1] < 2.0 {
            continue;
        }
        let inside: Vec<&Seg> = raw.segs.iter().filter(|s| holds(r, s.rect)).collect();
        let around = inside
            .iter()
            .all(|s| s.rect[0] >= r[0] - 1.0 && s.rect[2] <= r[2] + 1.0);
        if !inside.is_empty() && around && area(r) < 0.6 * whole {
            // The background of text; one behind another counts once.
            if c != [255; 3] && !raw.art.iter().any(|a| holds(r, *a)) {
                panels.push((r, c));
            } else {
                boxes.push(r);
            }
        } else if c != [255; 3] {
            boxes.push(r);
        }
    }
    let ticked = |b: &Rect| small(b) && ticks.iter().any(|t| near(*t, *b, 1.0));
    boxes.retain(|b| !ticked(b));
    // The mitred corners at the ends of a line are no drawing.
    boxes.retain(|b| {
        let tiny = b[2] - b[0] < 2.0 && b[3] - b[1] < 2.0;
        let line = |r: &Ruling| near([r.from, r.at, r.to, r.at], *b, 1.0);
        !(tiny && raw.h.iter().any(line))
    });
    // Lines to write on in a table stay in it only as text does; their cells keep the room.
    raw.v.retain(|r| !ticked(&[r.at, r.from, r.at, r.to]));
    raw.h.retain(|r| {
        let b = [r.from, r.at, r.to, r.at];
        !ticked(&b) && !tables.iter().any(|t| holds(t.rect, b))
    });
    // The short sides of a line drawn as a flat box.
    let ends = |v: &Ruling| {
        let at = |h: &Ruling| v.at > h.from - 1.0 && v.at < h.to + 1.0;
        let flat = |h: &Ruling| h.len() > 20.0 && h.at > v.from - 1.5 && h.at < v.to + 1.5;
        v.len() < 3.0 && raw.h.iter().any(|h| at(h) && flat(h))
    };
    raw.v.retain(|v| !ends(v));
    boxes.extend(raw.v.iter().map(|r| [r.at, r.from, r.at, r.to]));
    let mut art = clusters(boxes);
    raw.h.retain(|r| {
        let b = [r.from, r.at, r.to, r.at];
        match art.iter_mut().find(|a| near(**a, b, 5.0)) {
            Some(a) => {
                *a = join(*a, b);
                false
            }
            None => r.len() > 15.0,
        }
    });
    let mut art = clusters(art);
    art.retain(|a| a[2] - a[0] > 5.0 && a[3] - a[1] > 5.0);
    let mut behind = Vec::new();
    for mut a in art {
        let inside: Vec<usize> = (0..raw.segs.len())
            .filter(|&k| holds(a, raw.segs[k].rect))
            .collect();
        let letters: usize = inside.iter().map(|&k| raw.segs[k].chars.len()).sum();
        let tables_in = tables.iter().any(|t| holds(a, t.rect));
        let pic = |rect: Rect, behind: bool| Pic {
            rect,
            behind,
            ..Pic::default()
        };
        if letters > 400 || tables_in || area(a) > 0.5 * whole && letters > 0 {
            behind.push(pic(a, true));
            continue;
        }
        labels(&mut a, &raw.segs);
        raw.segs.retain(|s| !holds(a, s.rect));
        raw.pics.retain(|p| !holds(a, p.rect));
        raw.pics.push(pic(a, false));
    }
    for (r, c) in panels {
        panel(&mut raw, r, c, &mut tables);
    }
    let scan = raw.scan;
    let mut pics = Vec::new();
    for mut p in std::mem::take(&mut raw.pics) {
        if scan && area(p.rect) > 0.5 * whole {
            continue;
        }
        let over = raw.segs.iter().filter(|s| holds(p.rect, s.rect)).count()
            + tables.iter().filter(|t| holds(p.rect, t.rect)).count();
        if over > 0 {
            p.behind = true;
            behind.push(p);
        } else {
            pics.push(p);
        }
    }
    // Pictures cut out of the page need it with its text.
    let cut = |p: &Pic| p.image.is_none() && !p.behind;
    let in_table = tables
        .iter()
        .flat_map(|t| &t.cells)
        .flat_map(|c| &c.blocks)
        .any(|b| matches!(b, Block::Pic(p) if cut(p)));
    let full = if in_table || pics.iter().any(cut) {
        Some(drawn(doc, index)?)
    } else {
        None
    };
    let mut canvas = Canvas::new(&page, full.as_ref().unwrap_or(&page), doc.fonts());
    pics.retain_mut(|p| canvas.fill(p));
    behind.retain_mut(|p| canvas.fill(p));
    for t in &mut tables {
        for c in &mut t.cells {
            c.blocks.retain_mut(|b| match b {
                Block::Pic(p) => canvas.fill(p),
                _ => true,
            });
        }
    }
    let mut items: Vec<Item> = raw.segs.into_iter().map(Item::Text).collect();
    items.extend(tables.into_iter().map(Item::Table));
    items.extend(pics.into_iter().map(Item::Pic));
    items.extend(raw.h.into_iter().map(Item::Rule));
    Ok(Parts {
        size: raw.size,
        items,
        turned: raw
            .turned
            .into_iter()
            .map(|(rect, text, style, up)| Turned {
                rect,
                run: Run { text, style },
                up,
            })
            .collect(),
        behind,
        ground,
    })
}

/// A table that only has shaded cells: the edges of boxes that lie against each other are its
/// lines (without a border).
fn shading_lines(raw: &mut Raw) {
    let boxes: Vec<Rect> = raw
        .fills
        .iter()
        .map(|f| f.0)
        .filter(|r| r[3] - r[1] > 6.0 && r[2] - r[0] > 12.0 && r[3] - r[1] < 200.0)
        .collect();
    if boxes.len() > 4000 {
        return;
    }
    let touch = |a: &Rect, b: &Rect| {
        let same = |p: f32, q: f32| (p - q).abs() < 1.2;
        same(a[1], b[1]) && same(a[3], b[3]) && (same(a[2], b[0]) || same(b[2], a[0]))
            || same(a[0], b[0]) && same(a[2], b[2]) && (same(a[3], b[1]) || same(b[3], a[1]))
    };
    let drawn = !raw.v.is_empty() && !raw.h.is_empty();
    for (k, a) in boxes.iter().enumerate() {
        let in_lines = drawn
            && raw
                .v
                .iter()
                .any(|v| v.from < a[3] && v.to > a[1] && v.at > a[0] - 3.0 && v.at < a[2] + 3.0);
        if in_lines || !boxes.iter().enumerate().any(|(j, b)| j != k && touch(a, b)) {
            continue;
        }
        let line = |at, from, to| Ruling {
            at,
            from,
            to,
            width: 0.0,
            color: [255; 3],
        };
        raw.h
            .extend([line(a[1], a[0], a[2]), line(a[3], a[0], a[2])]);
        raw.v
            .extend([line(a[0], a[1], a[3]), line(a[2], a[1], a[3])]);
    }
}

/// Short texts right beside a drawing (the labels of an axis) belong to it.
fn labels(a: &mut Rect, segs: &[Seg]) {
    let around = [a[0] - 24.0, a[1] - 16.0, a[2] + 24.0, a[3] + 16.0];
    let mut near: Vec<&Seg> = segs
        .iter()
        .filter(|s| holds(around, s.rect) && !holds(*a, s.rect) && s.chars.len() < 14)
        .collect();
    near.sort_by(|p, q| p.base.total_cmp(&q.base));
    let mut k = 0;
    while k < near.len() {
        let n = near[k..]
            .iter()
            .take_while(|s| (s.base - near[k].base).abs() < 1.5)
            .count();
        // One alone may be a caption.
        let side = near[k].rect[2] < a[0] + 2.0 || near[k].rect[0] > a[2] - 2.0;
        if n > 1 || side {
            for s in &near[k..k + n] {
                *a = join(*a, s.rect);
            }
        }
        k += n;
    }
}

/// Text on a coloured background: a frame of one cell.
fn panel(raw: &mut Raw, r: Rect, color: [u8; 3], tables: &mut Vec<Table>) {
    let (inside, rest): (Vec<Seg>, Vec<Seg>) = std::mem::take(&mut raw.segs)
        .into_iter()
        .partition(|s| holds(r, s.rect));
    raw.segs = rest;
    if inside.is_empty() {
        return;
    }
    let grid = crate::table::Grid {
        rect: r,
        xs: vec![r[0], r[2]],
        ys: vec![r[1], r[3]],
        h: Vec::new(),
        v: Vec::new(),
    };
    let mut segs = inside;
    let mut fills = vec![(r, color)];
    let (t, _) = ruled(vec![grid], &mut segs, &mut raw.pics, &mut fills);
    raw.segs.append(&mut segs);
    tables.extend(t);
}

/// Header or footer lines as paragraphs.
fn strip(items: Vec<Item>, x0: f32, x1: f32) -> Vec<Block> {
    let mut z = zones(items, x0, x1, &mut Vec::new());
    let mut out = Vec::new();
    for z in &mut z {
        for c in &mut z.columns {
            out.append(c);
        }
    }
    // Texts side by side in a header are one line with tabs.
    let mut flat = Vec::new();
    for b in out {
        match b {
            Block::Table(t) if t.plain || t.rows.len() == 1 => {
                let mut line: Option<Para> = None;
                for c in t.cells {
                    for b in c.blocks {
                        match b {
                            Block::Para(mut p) => match &mut line {
                                Some(l) => {
                                    let st = l.runs.last().map(|r| r.style.clone());
                                    l.runs.push(Run {
                                        text: "\t".into(),
                                        // Not of the page number before it.
                                        style: Style {
                                            number: 0,
                                            field: None,
                                            ..st.unwrap_or_default()
                                        },
                                    });
                                    let end = (p.rect[2] - x1).abs() < 20.0;
                                    let at = if end { x1 } else { p.rect[0] };
                                    l.tabs.push((at - x0, end));
                                    l.align = Align::Left;
                                    l.indent = ((l.rect[0] - x0).max(0.0), 0.0);
                                    l.rect = join(l.rect, p.rect);
                                    l.runs.append(&mut p.runs);
                                }
                                None => line = Some(p),
                            },
                            other => flat.push(other),
                        }
                    }
                }
                flat.extend(line.map(Block::Para));
            }
            b => flat.push(b),
        }
    }
    flat
}

fn rect_of(b: &Block) -> Rect {
    match b {
        Block::Para(p) => p.rect,
        Block::Table(t) => t.rect,
        Block::Pic(p) => p.rect,
        Block::Rule(r, _) => *r,
    }
}

/// Find paragraphs, tables, columns, headers and footers of `doc`. With `flow` what goes on
/// over columns and pages is joined; without it every page stands for itself (slides).
/// `step` hears of every page read and can end the work with `false`.
pub fn analyse(
    doc: &mut PdfDocument,
    flow: bool,
    step: &mut dyn FnMut(usize) -> bool,
) -> Result<Document, String> {
    let form: Vec<_> = doc
        .form_fields()
        .into_iter()
        .map(|f| {
            let frame = doc.field_frame(&f);
            let frame = frame.map(|(color, width)| Border { width, color });
            (f, frame)
        })
        .collect();
    let mut all = Vec::new();
    for i in 0..doc.page_count() {
        if !step(i) {
            return Err(String::new());
        }
        all.push(parts(doc, i, &form)?);
    }
    hyphens(&mut all);
    let mut items: Vec<(f32, Vec<Item>)> = all
        .iter_mut()
        .map(|p| (p.size.1, std::mem::take(&mut p.items)))
        .collect();
    let (marks, first_number) = if flow {
        take(&mut items)
    } else {
        (
            (0..items.len())
                .map(|_| crate::marks::Marks::default())
                .collect(),
            1,
        )
    };
    let size = all.first().map_or((595.0, 842.0), |p| p.size);
    let margins = margins(size, &all, &items);
    let aside = if flow {
        mirrored(&all, &items)
    } else {
        [0.0; 2]
    };
    let mut out = Document {
        margins,
        first_number,
        ..Document::default()
    };
    let mut gutters = Vec::new();
    for (n, ((p, (_, items)), m)) in all.into_iter().zip(items).zip(marks).enumerate() {
        let same = (p.size.0 - size.0).abs() < 2.0;
        let (x0, x1) = if same {
            (margins[0], p.size.0 - margins[2])
        } else {
            let r = items.iter().map(Item::rect).reduce(join);
            r.map_or((36.0, p.size.0 - 36.0), |r| {
                (r[0].max(14.0), r[2].min(p.size.0 - 14.0))
            })
        };
        // Notes in the wide margin keep it part of the page.
        let clear = |by: f32| items.iter().all(|i| i.rect()[0] > x0 + by - 6.0);
        let aside = if same && clear(aside[n % 2]) {
            aside[n % 2]
        } else {
            0.0
        };
        out.pages.push(Sheet {
            size: p.size,
            header: strip(m.top, x0, x1),
            footer: strip(m.bottom, x0, x1),
            zones: zones(items, x0 + aside, x1 + aside, &mut gutters),
            turned: p.turned,
            ground: p.ground,
            behind: p.behind,
            new_page: false,
        });
    }
    measure(&mut out);
    pitches(&mut out);
    headings(&mut out);
    spaces(&mut out);
    if flow {
        breaks(&mut out);
        join_tables(&mut out);
        join_paragraphs(&mut out);
    }
    Ok(out)
}

/// Tell a word divided at the end of its line from one that has a hyphen: the hyphen of the
/// second becomes one that stays (U+2011).
fn hyphens(all: &mut [Parts]) {
    let mut words: HashSet<String> = HashSet::new();
    let segs = |p: &Parts| -> Vec<String> {
        let texts = p.items.iter().filter_map(|i| match i {
            Item::Text(s) => Some(s.text().to_lowercase()),
            _ => None,
        });
        texts.collect()
    };
    for t in all.iter().flat_map(segs) {
        // The first word of a line, and one before a hyphen at its end, may be half a word.
        let half = |w: &&str| !w.ends_with('-');
        let list = t.split(|c: char| !c.is_alphanumeric() && c != '-');
        for w in list.skip(1).filter(half) {
            // The pieces of one with hyphens are words too.
            let w = w.trim_matches('-');
            words.insert(w.to_owned());
            if w.contains('-') {
                words.extend(w.split('-').map(str::to_owned));
            }
        }
    }
    for p in all {
        let starts: Vec<(f32, f32, String)> = p
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text(s) => {
                    let t = s.text().to_lowercase();
                    let w = t.split(|c: char| !c.is_alphanumeric()).next()?;
                    Some((s.base, s.rect[0], w.to_owned()))
                }
                _ => None,
            })
            .collect();
        for i in &mut p.items {
            let Item::Text(s) = i else { continue };
            let t = s.text().to_lowercase();
            let Some(head) = t.strip_suffix('-') else {
                continue;
            };
            let Some(a) = head.split(|c: char| !c.is_alphanumeric()).next_back() else {
                continue;
            };
            // The first word of the next line under it.
            let next = starts
                .iter()
                .filter(|n| n.0 > s.base + 1.0 && n.0 < s.base + 2.5 * s.size)
                .filter(|n| n.1 < s.rect[2] && n.1 > s.rect[0] - 80.0)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, _, b)) = next else { continue };
            let known = |w: &str| words.contains(w);
            let whole = known(&format!("{a}-{b}"))
                || !known(&format!("{a}{b}"))
                    && (a.len() > 2 && known(a) && (known(b) || a.len() > 5)
                        || head.ends_with(&format!("-{a}")));
            if whole {
                if let Some(c) = s.chars.last_mut() {
                    c.text = "\u{2011}".into();
                }
            }
        }
    }
}

/// How far the text of the first, third … and of the second, fourth … pages stands to the
/// right of the other ones: books have the wide margin at the binding.
fn mirrored(all: &[Parts], items: &[(f32, Vec<Item>)]) -> [f32; 2] {
    let edge = |l: &[Item]| -> Option<f32> {
        let mut n: HashMap<i32, usize> = HashMap::new();
        for i in l {
            if let Item::Text(s) = i {
                *n.entry((s.rect[0] / 2.0).round() as i32).or_default() += 1;
            }
        }
        let (x, k) = n.into_iter().max_by_key(|(x, k)| (*k, -*x))?;
        (k >= 8).then_some(x as f32 * 2.0)
    };
    let mut sides = [Vec::new(), Vec::new()];
    for (n, (p, (_, l))) in all.iter().zip(items).enumerate() {
        if (p.size.0 - all[0].size.0).abs() < 2.0 {
            sides[n % 2].extend(edge(l));
        }
    }
    let mut at = [0.0; 2];
    for (at, l) in at.iter_mut().zip(&mut sides) {
        l.sort_by(f32::total_cmp);
        let Some(&m) = l.get(l.len() / 2) else {
            return [0.0; 2];
        };
        let same = l.iter().filter(|x| (**x - m).abs() < 4.5).count();
        if l.len() < 2 || same * 3 < l.len() * 2 {
            return [0.0; 2];
        }
        *at = m;
    }
    let least = at[0].min(at[1]);
    let by = at.map(|x| x - least);
    if by.iter().any(|d| *d > 130.0) || by.iter().all(|d| *d < 8.0) {
        return [0.0; 2];
    }
    by
}

/// Margins of the text, from the pages of the size of the first one.
fn margins(size: (f32, f32), all: &[Parts], items: &[(f32, Vec<Item>)]) -> [f32; 4] {
    let mut r: Option<Rect> = None;
    for (p, (_, l)) in all.iter().zip(items) {
        if (p.size.0 - size.0).abs() < 2.0 && (p.size.1 - size.1).abs() < 2.0 {
            for i in l {
                let q = i.rect();
                r = Some(r.map_or(q, |r| join(r, q)));
            }
        }
    }
    let Some(r) = r else {
        return [56.0; 4];
    };
    [
        r[0].clamp(14.0, size.0 / 3.0),
        r[1].clamp(14.0, size.1 / 3.0),
        // Short lines do not tell the right margin: it is not wider than the left one.
        (size.0 - r[2]).min(r[0]).clamp(14.0, size.0 / 3.0),
        (size.1 - r[3]).clamp(14.0, size.1 / 3.0),
    ]
}

fn every(d: &mut Document, f: &mut dyn FnMut(&mut Para)) {
    for p in &mut d.pages {
        for z in &mut p.zones {
            for c in &mut z.columns {
                each(c, f);
            }
        }
    }
}

/// Font and size of most of the text; whether numbers have decimal commas.
fn measure(d: &mut Document) {
    let mut n: HashMap<(String, i32), usize> = HashMap::new();
    let (mut points, mut commas, mut marks, mut letters) = (0_usize, 0_usize, 0_usize, 0_usize);
    every(d, &mut |p| {
        for r in &p.runs {
            let len = r.text.chars().count();
            *n.entry((r.style.family.clone(), (r.style.size * 2.0) as i32))
                .or_default() += len;
            letters += len;
            marks += r
                .text
                .chars()
                .filter(|c| {
                    matches!(
                        c,
                        'đ' | 'Đ' | 'ơ' | 'ư' | 'Ơ' | 'Ư' | '\u{1ea0}'..='\u{1ef9}'
                    )
                })
                .count();
            for w in r
                .text
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
            {
                let groups = |s: char| {
                    let l: Vec<&str> = w.split(s).collect();
                    l.len() > 2 && l[1..].iter().all(|g| g.len() == 3)
                };
                // With both, the last one is the decimal point.
                if let (Some(p), Some(c)) = (w.rfind('.'), w.rfind(',')) {
                    let digit = |k: usize| w[k + 1..].starts_with(|c: char| c.is_ascii_digit());
                    points += usize::from(c > p && digit(c));
                    commas += usize::from(p > c && digit(p));
                }
                points += usize::from(groups('.'));
                commas += usize::from(groups(','));
            }
        }
    });
    let best = n
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    d.body = best.map_or(("Times New Roman".into(), 12.0), |((f, s), _)| {
        (f, s as f32 / 2.0)
    });
    d.comma = if points == commas {
        marks * 100 > letters
    } else {
        points > commas
    };
}

/// Paragraphs of one line get the line distance of the others.
fn pitches(d: &mut Document) {
    let mut l: Vec<f32> = Vec::new();
    every(d, &mut |p| {
        if p.lines > 1 && p.size > 0.0 {
            l.push(p.pitch / p.size);
        }
    });
    l.sort_by(f32::total_cmp);
    let usual = l.get(l.len() / 2).copied();
    every(d, &mut |p| {
        if p.pitch == 0.0 {
            let f = p.runs.first().map_or("", |r| r.style.family.as_str());
            p.pitch = p.size * usual.unwrap_or_else(|| crate::fonts::line_height(f));
        }
    });
}

/// Section titles: larger than the text, or bold with a number.
fn headings(d: &mut Document) {
    let body = d.body.1;
    let short = |p: &Para| p.lines <= 3 && p.text().chars().count() < 160 && p.mark.is_none();
    let mut sizes: Vec<i32> = Vec::new();
    let tops = |z: &mut Zone, f: &mut dyn FnMut(&mut Para)| {
        for c in &mut z.columns {
            for b in c {
                if let Block::Para(p) = b {
                    f(p);
                }
            }
        }
    };
    let big = |p: &Para| short(p) && p.size >= 1.12 * body && !p.text().trim().is_empty();
    for z in d.pages.iter_mut().flat_map(|p| &mut p.zones) {
        tops(z, &mut |p| {
            if big(p) {
                sizes.push((p.size * 2.0) as i32);
            }
        });
    }
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    let base = sizes.len().min(3) as u8;
    for z in d.pages.iter_mut().flat_map(|p| &mut p.zones) {
        tops(z, &mut |p| {
            if big(p) {
                let k = sizes.iter().position(|s| *s == (p.size * 2.0) as i32);
                p.heading = k.map_or(1, |k| k as u8 + 1).min(4);
            } else if short(p)
                && p.lines < 3
                && p.runs
                    .iter()
                    .all(|r| r.style.bold || r.text.trim().is_empty())
            {
                if let Some(depth) = numbered(&p.text()) {
                    p.heading = (base + depth).min(6);
                }
            }
        });
    }
}

/// Depth of a title that begins with a number (`2.1` is 2) or a word for a part.
fn numbered(t: &str) -> Option<u8> {
    let first = t.split_whitespace().next()?;
    let words = [
        "Điều", "Chương", "Phần", "Mục", "ĐIỀU", "CHƯƠNG", "PHẦN", "MỤC", "Article", "Section",
        "Chapter", "Part", "Appendix",
    ];
    if words.contains(&first) {
        return Some(1);
    }
    t.split_whitespace().nth(1)?;
    let body = first.trim_end_matches(['.', ')']);
    let parts: Vec<&str> = body.split('.').collect();
    let digits = parts
        .iter()
        .all(|p| !p.is_empty() && p.len() < 3 && p.bytes().all(|b| b.is_ascii_digit()));
    let roman = !body.is_empty() && body.len() < 6 && body.bytes().all(|b| b"IVX".contains(&b));
    if digits && parts.len() < 5 {
        Some(parts.len() as u8)
    } else {
        (roman && body.len() < first.len()).then_some(1)
    }
}

/// Space above every part, from what is above it in its column.
fn spaces(d: &mut Document) {
    let top = d.margins[1];
    for p in &mut d.pages {
        let mut start = top;
        for z in &mut p.zones {
            let mut low = start;
            for c in &mut z.columns {
                let end = column_spaces(c, start);
                low = low.max(end);
            }
            start = low;
        }
        for l in [&mut p.header, &mut p.footer] {
            for b in l.iter_mut() {
                if let Block::Para(p) = b {
                    if p.pitch == 0.0 {
                        p.pitch = p.size * 1.15;
                    }
                }
            }
        }
    }
}

/// See [`spaces`]; gives the lower end of the column.
fn column_spaces(c: &mut [Block], start: f32) -> f32 {
    let mut low = start;
    // Baseline of the paragraph right above.
    let mut above: Option<f32> = None;
    for b in c.iter_mut() {
        let r = rect_of(b);
        match b {
            Block::Para(p) => {
                // Lines closer than usual.
                let step = above.map_or(f32::MAX, |y| p.base.0 - y);
                if p.lines == 1 && step < p.pitch && step > 0.9 * p.size {
                    p.pitch = step;
                }
                let space = match above {
                    Some(y) => p.base.0 - y - p.pitch,
                    // The line's own height is a little more than that of its letters.
                    None => p.base.0 - 0.8 * p.pitch - low,
                };
                p.before = if space < 0.8 { 0.0 } else { space };
                above = Some(p.base.1);
                low = low.max(p.base.1 + 0.2 * p.pitch);
            }
            other => {
                let space = (r[1] - low).max(0.0);
                if let Block::Table(t) = other {
                    t.before = space;
                    for cell in &mut t.cells {
                        column_spaces(&mut cell.blocks, f32::MAX);
                    }
                }
                above = None;
                low = low.max(r[3]);
            }
        }
    }
    low
}

/// Pages that begin although the one before had room.
fn breaks(d: &mut Document) {
    let bottom = d.margins[3];
    let mut before: Option<(f32, bool)> = None;
    for p in &mut d.pages {
        let art = !p.behind.is_empty() || p.ground.is_some();
        let first = p
            .zones
            .first()
            .and_then(|z| z.columns.first())
            .and_then(|c| c.first());
        let need = match first {
            Some(Block::Para(p)) => p.pitch * p.lines.min(2) as f32 + p.before.min(20.0),
            Some(Block::Pic(p)) => p.rect[3] - p.rect[1],
            Some(Block::Table(t)) => t.rows.first().copied().unwrap_or(0.0),
            _ => 12.0,
        };
        if let Some((room, was_art)) = before {
            p.new_page = art || was_art || room > need + 14.0;
        }
        let low = p
            .zones
            .last()
            .iter()
            .flat_map(|z| &z.columns)
            .flatten()
            .map(|b| rect_of(b)[3])
            .fold(0.0, f32::max);
        before = Some((p.size.1 - bottom - low, art));
    }
}

/// Texts of a row.
fn row_text(t: &Table, r: usize) -> Vec<String> {
    t.cells
        .iter()
        .filter(|c| c.at.1 == r)
        .map(crate::Cell::text)
        .collect()
}

/// Tables that go on on the next page become one; the rows repeated there are its head.
fn join_tables(d: &mut Document) {
    let mut last = 0;
    for k in 1..d.pages.len() {
        if d.pages[last].zones.is_empty() {
            last = k;
            continue;
        }
        let (a, b) = d.pages.split_at_mut(k);
        let (a, b) = (&mut a[last], &mut b[0]);
        let same = (a.size.0 - b.size.0).abs() < 2.0;
        let one = |z: &Zone| z.columns.len() == 1;
        let up = a.zones.last_mut().filter(|z| one(z)).and_then(|z| {
            z.columns[0].last_mut().and_then(|b| match b {
                Block::Table(t) if !t.plain => Some(t),
                _ => None,
            })
        });
        let down =
            b.zones
                .first_mut()
                .filter(|z| one(z))
                .and_then(|z| match z.columns[0].first_mut() {
                    Some(Block::Table(t)) if !t.plain => Some(t),
                    _ => None,
                });
        let fits = |a: &Table, b: &Table| {
            a.xs.len() == b.xs.len()
                && a.xs.len() > 2
                && a.xs.iter().zip(&b.xs).all(|(p, q)| (p - q).abs() < 3.0)
        };
        if let (true, Some(t), Some(more)) = (same, up, down) {
            if fits(t, more) {
                let alike = |n: usize| {
                    (0..n).all(|r| row_text(t, r) == row_text(more, r))
                        && !row_text(t, 0).is_empty()
                };
                let head = (1..=4)
                    .rev()
                    .filter(|n| *n < t.rows.len() && *n < more.rows.len())
                    .find(|n| {
                        alike(*n)
                            && more
                                .cells
                                .iter()
                                .all(|c| c.at.1 >= *n || c.at.1 + c.span.1 <= *n)
                    });
                let skip = head.unwrap_or(0);
                if skip > 0 {
                    t.head = skip;
                }
                let base = t.rows.len();
                t.rows.extend(more.rows.iter().skip(skip));
                for mut c in std::mem::take(&mut more.cells) {
                    if c.at.1 >= skip {
                        c.at.1 = c.at.1 - skip + base;
                        t.cells.push(c);
                    }
                }
                if let Some(z) = b.zones.first_mut() {
                    z.columns[0].remove(0);
                    if z.columns[0].is_empty() {
                        b.zones.remove(0);
                    }
                }
                b.new_page = false;
            }
        }
        if !d.pages[k].zones.is_empty() {
            last = k;
        }
    }
}

/// Paragraphs that go on in the next column or page become one.
fn join_paragraphs(d: &mut Document) {
    // First-line indents start paragraphs here: a line without one goes on.
    let (mut inset, mut n) = (0_usize, 0_usize);
    every(d, &mut |p| {
        if p.lines > 1 {
            n += 1;
            inset += usize::from(p.first > 4.0);
        }
    });
    let inset = inset * 2 > n;
    let mut flows: Vec<(usize, usize, usize)> = Vec::new();
    for (p, s) in d.pages.iter().enumerate() {
        for (z, zone) in s.zones.iter().enumerate() {
            flows.extend((0..zone.columns.len()).map(|c| (p, z, c)));
        }
    }
    let mut from: Option<(usize, usize, usize)> = None;
    for at in flows {
        let col = &d.pages[at.0].zones[at.1].columns[at.2];
        let zone = |f: (usize, usize, usize)| (f.0, f.1);
        let wide = |f: (usize, usize, usize)| {
            let e = d.pages[f.0].zones[f.1].edges[f.2];
            e.1 - e.0
        };
        let ok = from.is_some_and(|f| {
            // The next zone of the same page is another text.
            if f.0 == at.0 && zone(f) != zone(at) {
                return false;
            }
            let a = d.pages[f.0].zones[f.1].columns[f.2].last();
            let (Some(Block::Para(a)), Some(Block::Para(b))) = (a, col.first()) else {
                return false;
            };
            // One short line ends where it ends.
            let filled = a.lines > 1 || a.rect[2] - a.rect[0] > 0.6 * wide(f);
            filled && goes_on(a, b, inset) && (wide(f) - wide(at)).abs() < 0.2 * wide(f)
        });
        if let (true, Some(f)) = (ok, from) {
            let next = d.pages[at.0].zones[at.1].columns[at.2].remove(0);
            let a = d.pages[f.0].zones[f.1].columns[f.2].last_mut();
            if let (Some(Block::Para(a)), Block::Para(b)) = (a, next) {
                append(a, b);
            }
            if f.0 != at.0 {
                d.pages[at.0].new_page = false;
            }
        }
        if !d.pages[at.0].zones[at.1].columns[at.2].is_empty() {
            from = Some(at);
        }
    }
    for p in &mut d.pages {
        p.zones.retain(|z| z.columns.iter().any(|c| !c.is_empty()));
    }
}

fn goes_on(a: &Para, b: &Para, inset: bool) -> bool {
    let end = a.text();
    let ended = end
        .trim_end()
        .ends_with(['.', ':', '!', '?', ';', '”', '"']);
    let small = b
        .text()
        .chars()
        .next()
        .is_some_and(|c| c.is_lowercase() || c.is_ascii_digit());
    a.full
        && a.heading == 0
        && b.heading == 0
        && b.mark.is_none()
        && (a.size - b.size).abs() < 0.6
        && !matches!(b.align, Align::Center | Align::Right)
        && b.first < 3.0
        && b.tabs.is_empty()
        && crate::para::mark_of(&b.text()).is_none()
        && (!ended || inset && b.lines + a.lines > 2)
        && (small || inset || !ended)
}

fn append(a: &mut Para, b: Para) {
    if let Some(l) = a.runs.last_mut() {
        let word = l.text.ends_with('-')
            && l.text.chars().rev().nth(1).is_some_and(char::is_alphabetic)
            && b.text().chars().next().is_some_and(char::is_lowercase);
        if word {
            l.text.pop();
        } else if !l.text.ends_with(' ') {
            l.text.push(' ');
        }
    }
    for r in b.runs {
        match a.runs.last_mut() {
            Some(l) if l.style == r.style => l.text.push_str(&r.text),
            _ => a.runs.push(r),
        }
    }
    a.lines += b.lines;
    a.full = b.full;
    if a.align == Align::Left && b.align == Align::Justify {
        a.align = Align::Justify;
    }
}
