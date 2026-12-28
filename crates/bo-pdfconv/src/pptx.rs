//! PowerPoint decks (ECMA-376 Part 1 §19, PresentationML): a slide per page with text boxes,
//! tables and pictures at their places.
use crate::package::hex;
use crate::{Align, Anchor, Block, Border, Document, Mark, Para, Pic, Run, Table};
use bo_pptx::build::{
    build_pptx, CellSpec, DeckSpec, LineSpec, Paint, ParaSpec, Picture, RowSpec, RunSpec,
    ShapeSpec, SlideSpec, Spacing, TableSpec,
};

fn emu(v: f32) -> i64 {
    (v * 12_700.0).round() as i64
}

fn run(r: &Run) -> RunSpec {
    RunSpec {
        text: r.text.clone(),
        bold: r.style.bold,
        italic: r.style.italic,
        underline: r.style.underline,
        strike: r.style.strike.then(|| "sngStrike".to_owned()),
        baseline: i32::from(r.style.script) * if r.style.script < 0 { 25_000 } else { 30_000 },
        size: Some((r.style.size * 100.0).round().clamp(100.0, 400_000.0) as u32),
        color: Some(hex(r.style.color)),
        font: Some(r.style.family.clone()),
        link: r.style.link.clone(),
        ..RunSpec::default()
    }
}

/// A paragraph; `x0` is the left inner edge of its box.
fn para(p: &Para, first: bool, wide: bool) -> ParaSpec {
    let align = match p.align {
        Align::Left => None,
        Align::Center => Some("ctr".to_owned()),
        Align::Right => Some("r".to_owned()),
        Align::Justify => Some("just".to_owned()),
    };
    let family = p.runs.first().map_or("", |r| r.style.family.as_str());
    let times = p.pitch / (crate::fonts::line_height(family) * p.size.max(1.0));
    let mut out = ParaSpec {
        runs: p.runs.iter().map(run).collect(),
        align,
        line_spacing: (p.lines > 1 && (times - 1.0).abs() > 0.03)
            .then(|| Spacing::Percent((times * 100_000.0).clamp(60_000.0, 300_000.0) as i32)),
        space_before: (!first && p.before > 0.8)
            .then(|| Spacing::Points((p.before * 100.0).min(158_000.0) as i32)),
        ..ParaSpec::default()
    };
    if wide {
        out.margin_left = (p.indent.0 > 0.0).then(|| emu(p.indent.0));
        out.indent = (p.first != 0.0).then(|| emu(p.first));
    }
    match &p.mark {
        Some(Mark::Bullet(c)) => {
            out.bullet = Some(true);
            out.bullet_char = Some((c.to_string(), None));
        }
        Some(Mark::Number {
            value,
            format,
            after,
        }) => {
            out.numbered = true;
            let kind = match *format {
                "lowerLetter" => "alphaLc",
                "upperLetter" => "alphaUc",
                _ => "arabic",
            };
            let tail = if *after == ')' { "ParenR" } else { "Period" };
            out.number_scheme = Some(format!("{kind}{tail}"));
            out.number_start = Some(*value as i32);
        }
        None => {}
    }
    if p.mark.is_some() && out.indent.is_none() {
        out.indent = Some(-emu(p.size));
    }
    out
}

/// Paragraphs under each other as one box.
fn text_box(l: &[&Para], x0: f32, x1: f32, n: usize) -> ShapeSpec {
    let first = l[0];
    let last = l[l.len() - 1];
    // Centred or right lines keep their middle or end when a font is wider.
    let narrow = l.len() == 1 && first.lines == 1;
    let (a, b) = if narrow {
        let w = 0.06 * (first.rect[2] - first.rect[0]) + 2.0;
        match first.align {
            Align::Center => (first.rect[0] - w, first.rect[2] + w),
            Align::Right => (first.rect[0] - 2.0 * w, first.rect[2]),
            _ => (first.rect[0], first.rect[2] + 2.0 * w),
        }
    } else {
        (x0, x1 + 2.0)
    };
    let top = first.base.0 - 0.8 * first.pitch;
    let bottom = last.rect[3].max(last.base.1 + 0.2 * last.pitch);
    ShapeSpec {
        name: format!("Text {n}"),
        x: emu(a),
        y: emu(top),
        cx: emu(b - a),
        cy: emu(bottom - top),
        geometry: "rect".into(),
        insets: Some([0; 4]),
        text: l
            .iter()
            .enumerate()
            .map(|(k, p)| para(p, k == 0, !narrow))
            .collect(),
        anchor: Some("t".into()),
        ..ShapeSpec::default()
    }
}

fn picture(p: &Pic, n: usize) -> ShapeSpec {
    ShapeSpec {
        name: format!("Picture {n}"),
        x: emu(p.rect[0]),
        y: emu(p.rect[1]),
        cx: emu(p.rect[2] - p.rect[0]),
        cy: emu(p.rect[3] - p.rect[1]),
        geometry: "rect".into(),
        picture: Some(Picture {
            data: p.data.clone(),
            ext: p.ext.into(),
        }),
        ..ShapeSpec::default()
    }
}

fn line(b: Option<Border>) -> Option<LineSpec> {
    b.filter(|b| b.color != [255; 3]).map(|b| LineSpec {
        color: Some(hex(b.color)),
        width: emu(b.width.max(0.25)),
        ..LineSpec::default()
    })
}

fn table(t: &Table, n: usize, shapes: &mut Vec<ShapeSpec>) {
    let cols = t.xs.len() - 1;
    let mut rows: Vec<RowSpec> = t
        .rows
        .iter()
        .map(|h| RowSpec {
            height: emu(*h),
            cells: vec![CellSpec::default(); cols],
        })
        .collect();
    for c in &t.cells {
        for r in c.at.1..(c.at.1 + c.span.1).min(rows.len()) {
            for x in c.at.0..(c.at.0 + c.span.0).min(cols) {
                let first = (x, r) == c.at;
                // The distance of its text from the left edge.
                let inset = c.blocks.iter().filter_map(|b| match b {
                    Block::Para(p) if matches!(p.align, Align::Left | Align::Justify) => {
                        Some(p.indent.0 + p.first.min(0.0))
                    }
                    _ => None,
                });
                let inset = inset.reduce(f32::min).unwrap_or(3.0).clamp(1.0, 30.0);
                let mut s = CellSpec {
                    h_merge: x > c.at.0,
                    v_merge: r > c.at.1,
                    fill: c.fill.map(hex),
                    borders: {
                        let [l, t, r, b] = c.borders.map(line);
                        [l, r, t, b]
                    },
                    margins: [emu(inset), emu(3.0), emu(1.0), emu(1.0)],
                    anchor: match c.anchor {
                        Anchor::Top => None,
                        Anchor::Middle => Some("ctr".into()),
                        Anchor::Bottom => Some("b".into()),
                    },
                    ..CellSpec::default()
                };
                if first {
                    s.grid_span = c.span.0 as u32;
                    s.row_span = c.span.1 as u32;
                    for (k, b) in c.blocks.iter().enumerate() {
                        match b {
                            Block::Para(p) => s.text.push(para(p, k == 0, false)),
                            Block::Pic(p) => shapes.push(picture(p, n + 1000 + k)),
                            _ => {}
                        }
                    }
                }
                rows[r].cells[x] = s;
            }
        }
    }
    shapes.push(ShapeSpec {
        name: format!("Table {n}"),
        x: emu(t.xs[0]),
        y: emu(t.rect[1]),
        cx: emu(t.xs[cols] - t.xs[0]),
        cy: emu(t.rows.iter().sum()),
        geometry: "rect".into(),
        table: Some(TableSpec {
            columns: t.xs.windows(2).map(|w| emu(w[1] - w[0])).collect(),
            rows,
            ..TableSpec::default()
        }),
        ..ShapeSpec::default()
    });
}

/// The pieces of a line with tabs, each at its place.
fn tabbed(p: &Para, x0: f32) -> Vec<Para> {
    let mut parts: Vec<Vec<Run>> = vec![Vec::new()];
    for r in &p.runs {
        for (k, t) in r.text.split('\t').enumerate() {
            if k > 0 {
                parts.push(Vec::new());
            }
            if let (Some(l), false) = (parts.last_mut(), t.is_empty()) {
                l.push(Run {
                    text: t.to_owned(),
                    ..r.clone()
                });
            }
        }
    }
    let from = |k: usize| match k.checked_sub(1).and_then(|k| p.tabs.get(k)) {
        Some((x, _)) => x0 + x,
        None => p.rect[0],
    };
    let mut out = Vec::new();
    for (k, runs) in parts.into_iter().enumerate() {
        if runs.iter().all(|r| r.text.trim().is_empty()) {
            continue;
        }
        let ends = k > 0 && p.tabs.get(k - 1).is_some_and(|t| t.1);
        let next = p
            .tabs
            .get(k)
            .filter(|t| !t.1)
            .map_or(p.rect[2], |t| x0 + t.0);
        let (a, b) = if ends {
            let wide: usize = runs.iter().map(|r| r.text.chars().count()).sum();
            (from(k) - 0.55 * p.size * wide as f32, from(k))
        } else {
            (from(k), next)
        };
        out.push(Para {
            runs,
            rect: [a, p.rect[1], b, p.rect[3]],
            align: if ends { Align::Right } else { Align::Left },
            first: 0.0,
            indent: (0.0, 0.0),
            tabs: Vec::new(),
            mark: p.mark.clone().filter(|_| k == 0),
            ..p.clone()
        });
    }
    out
}

/// Shapes for the content of a column.
fn column(l: &[Block], x0: f32, x1: f32, shapes: &mut Vec<ShapeSpec>) {
    let mut open: Vec<&Para> = Vec::new();
    let close = |open: &mut Vec<&Para>, shapes: &mut Vec<ShapeSpec>| {
        if !open.is_empty() {
            let n = shapes.len() + 1;
            shapes.push(text_box(open, x0, x1, n));
            open.clear();
        }
    };
    for b in l {
        let n = shapes.len() + 1;
        match b {
            Block::Para(p) if p.lines == 1 && !p.tabs.is_empty() => {
                close(&mut open, shapes);
                for q in tabbed(p, x0) {
                    let n = shapes.len() + 1;
                    shapes.push(text_box(&[&q], x0, x1, n));
                }
            }
            Block::Para(p) => {
                // A wide gap or another size begins another box, and so does a single line
                // that is centred or at the right.
                let apart = open.last().is_some_and(|o| {
                    p.before > 1.6 * p.size || (o.size - p.size).abs() > 0.2 * o.size.max(p.size)
                });
                if apart {
                    close(&mut open, shapes);
                }
                open.push(p);
            }
            Block::Table(t) if t.plain => {
                close(&mut open, shapes);
                for c in &t.cells {
                    column(&c.blocks, t.xs[c.at.0], t.xs[c.at.0 + c.span.0], shapes);
                }
            }
            Block::Table(t) => {
                close(&mut open, shapes);
                table(t, n, shapes);
            }
            Block::Pic(p) => {
                close(&mut open, shapes);
                shapes.push(picture(p, n));
            }
            Block::Rule(r, b) => {
                close(&mut open, shapes);
                shapes.push(ShapeSpec {
                    name: format!("Line {n}"),
                    x: emu(r[0]),
                    y: emu(r[1] - b.width / 2.0),
                    cx: emu(r[2] - r[0]),
                    cy: emu(b.width.max(0.3)),
                    geometry: "rect".into(),
                    fill: Some(Paint::Solid(hex(b.color))),
                    ..ShapeSpec::default()
                });
            }
        }
    }
    close(&mut open, shapes);
}

/// Write `doc` (found without joining pages) as a .pptx file.
pub fn to_pptx(doc: &Document) -> Result<Vec<u8>, String> {
    let size = doc.pages.first().map_or((595.0, 842.0), |p| p.size);
    let slides = doc
        .pages
        .iter()
        .map(|p| {
            let mut shapes: Vec<ShapeSpec> = Vec::new();
            for b in &p.behind {
                shapes.push(picture(b, shapes.len() + 1));
            }
            for z in &p.zones {
                for (c, e) in z.columns.iter().zip(&z.edges) {
                    column(c, e.0, e.1, &mut shapes);
                }
            }
            for t in &p.turned {
                let n = shapes.len() + 1;
                let r = t.rect;
                shapes.push(ShapeSpec {
                    name: format!("Text {n}"),
                    x: emu(r[0]),
                    y: emu(r[1]),
                    cx: emu(r[2] - r[0] + 1.0),
                    cy: emu(r[3] - r[1] + 3.0),
                    geometry: "rect".into(),
                    insets: Some([0; 4]),
                    vertical: Some(if t.up { "vert270" } else { "vert" }.into()),
                    text: vec![ParaSpec {
                        runs: vec![run(&t.run)],
                        ..ParaSpec::default()
                    }],
                    ..ShapeSpec::default()
                });
            }
            SlideSpec {
                shapes,
                background: p.ground.map(hex),
                ..SlideSpec::default()
            }
        })
        .collect();
    let deck = DeckSpec {
        // §19.2.1.39: between 1 and 56 inches.
        width: emu(size.0).clamp(914_400, 51_206_400),
        height: emu(size.1).clamp(914_400, 51_206_400),
        slides,
        ..DeckSpec::default()
    };
    build_pptx(&deck).map_err(|e| e.to_string())
}
