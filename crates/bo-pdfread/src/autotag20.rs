//! Tags proposed from the layout of an untagged document (Autotag Document): headings by size
//! and weight, paragraphs, lists by their labels, tables by ruling lines or aligned columns,
//! figures, captions, and running heads as page decoration (ISO 32000-1 §14.8). It is a guess
//! for a person to correct; what it is less sure of says so ([`TagItem::sure`]).
use crate::layout20::{reading_order, Grid, Rules};
use crate::marks20::can_cut;
use crate::objects::{ObjectKind, PageObject};
use crate::pagetags20::{around, holds, PageTags, Part, TagItem};
use crate::paragraph::visual_lines;
use crate::PdfDocument;
use lopdf::ObjectId;
use std::collections::{BTreeSet, HashMap};

/// A line of text, or a table, figure or field that takes the place of one.
#[derive(Debug, Clone)]
struct Line {
    parts: Vec<Part>,
    text: String,
    bbox: [f32; 4],
    x0: f32,
    baseline: f32,
    size: f32,
    bold: bool,
    upright: bool,
    /// Parts of its list label and where the text after it starts.
    label: Option<(usize, f32)>,
    /// Ready-made elements instead of text.
    block: Option<Vec<TagItem>>,
}

/// Cells of a table row: columns and rows each spans, and its content.
type Row = Vec<((usize, usize), Vec<Part>)>;

/// What one page holds, before the whole document is known.
struct Raw {
    page: usize,
    size: (f32, f32),
    lines: Vec<Line>,
    loose: Vec<Part>,
    rules: Rules,
}

/// Characters of the list label `text` starts with: a bullet, or a number or letter with a
/// full stop or parenthesis.
pub(crate) fn label_len(text: &str) -> Option<usize> {
    let c: Vec<char> = text.chars().collect();
    let first = *c.first()?;
    let gap = |k: usize| c.get(k).is_none_or(|x| x.is_whitespace());
    let bullets = "•◦▪▫‣⁃●○■□➢➤►▶✓✔·\u{f0b7}\u{f0a7}\u{f0d8}\u{f076}\u{f0fc}";
    if bullets.contains(first) && (gap(1) || first != '·') {
        return Some(1);
    }
    if "-–—*o".contains(first) && c.len() > 1 && gap(1) {
        return Some(1);
    }
    let open = usize::from(first == '(');
    let body: String = c[open..]
        .iter()
        .take_while(|x| x.is_ascii_alphanumeric())
        .collect();
    let n = body.chars().count();
    let number = (1..=3).contains(&n) && body.chars().all(|x| x.is_ascii_digit());
    let letter = n == 1 && body.chars().all(|x| x.is_ascii_alphabetic());
    let roman = (1..=5).contains(&n)
        && (body.chars().all(|x| "ivx".contains(x)) || body.chars().all(|x| "IVX".contains(x)));
    let end = *c.get(open + n)?;
    let closed = end == ')' || (end == '.' && open == 0);
    ((number || letter || roman) && closed && gap(open + n + 1)).then_some(open + n + 1)
}

/// A caption's first words: "Figure 3", "Table 2", "Hình 1", "Bảng 4".
fn is_caption(text: &str) -> Option<bool> {
    let lower = text.trim().to_lowercase();
    let mut words = lower.split_whitespace();
    let table = match words.next()? {
        "table" | "bảng" | "biểu" => true,
        "figure" | "fig." | "fig" | "hình" | "ảnh" | "chart" => false,
        _ => return None,
    };
    let mut next = words.next()?;
    if next == "đồ" {
        next = words.next()?;
    }
    next.starts_with(|c: char| c.is_ascii_digit())
        .then_some(table)
}

/// Parts of a list item as its label and body; the label is empty when it cannot be told
/// apart from the text.
pub(crate) fn label_of(parts: Vec<Part>) -> Vec<(&'static str, Vec<Part>)> {
    let whole: String = parts.iter().map(|p| p.text.as_str()).collect();
    let lead = whole.chars().take_while(|c| c.is_whitespace()).count();
    let n = label_len(whole.trim_start()).map_or(0, |n| n + lead);
    let mut chars = 0;
    let mut k = 0;
    while k < parts.len() && chars < n {
        chars += parts[k].text.trim_end().chars().count();
        k += 1;
    }
    if n == 0 || chars > n || k == parts.len() {
        return vec![("LBody", parts)];
    }
    let mut label = parts;
    let body = label.split_off(k);
    vec![("Lbl", label), ("LBody", body)]
}

/// Lines of parts that were taken out of a page's outline: parts on one baseline.
fn lines_of(parts: Vec<Part>) -> Vec<Vec<Part>> {
    let mut out: Vec<Vec<Part>> = Vec::new();
    for p in parts {
        let joins = out.last().and_then(|l| l.last()).is_some_and(|l| {
            let common = l.bbox[3].min(p.bbox[3]) - l.bbox[1].max(p.bbox[1]);
            common > 0.5 * (l.bbox[3] - l.bbox[1]).min(p.bbox[3] - p.bbox[1])
        });
        match out.last_mut() {
            Some(l) if joins => l.push(p),
            _ => out.push(vec![p]),
        }
    }
    out
}

/// A list from an area: an item for each line with a label, or for each line when none has.
pub(crate) fn list_of(parts: Vec<Part>) -> Vec<TagItem> {
    let lines = lines_of(parts);
    let text = |l: &[Part]| -> String { l.iter().map(|p| p.text.as_str()).collect() };
    let labelled = lines
        .iter()
        .any(|l| label_len(text(l).trim_start()).is_some());
    let mut items: Vec<Vec<Part>> = Vec::new();
    for l in lines {
        let starts = !labelled || label_len(text(&l).trim_start()).is_some();
        match items.last_mut() {
            Some(i) if !starts => i.extend(l),
            _ => items.push(l),
        }
    }
    let mut out = vec![TagItem::new("L", 0, Vec::new(), true)];
    for i in items {
        out.push(TagItem::new("LI", 1, Vec::new(), true));
        for (k, p) in label_of(i) {
            out.push(TagItem::new(k, 2, p, true));
        }
    }
    out
}

/// Cells of a table as elements; `head`: whether its first row is a header.
fn table_items(rows: Vec<Row>, head: bool, sure: bool) -> Vec<TagItem> {
    let mut out = vec![TagItem::new("Table", 0, Vec::new(), sure)];
    for (r, row) in rows.into_iter().enumerate() {
        out.push(TagItem::new("TR", 1, Vec::new(), sure));
        for (span, parts) in row {
            let kind = if head && r == 0 { "TH" } else { "TD" };
            let mut t = TagItem::new(kind, 2, parts, sure);
            t.span = span;
            out.push(t);
        }
    }
    out
}

/// The parts inside `g` by cell, with their spans; `None` when hardly any cell has content.
fn grid_rows(g: &Grid, parts: &[Part]) -> Option<Vec<Row>> {
    let n = g.cols();
    let mut cells: Vec<Vec<Part>> = vec![Vec::new(); g.spans.len()];
    for p in parts {
        if let Some(k) = g.cell(p.bbox) {
            cells[k].push(p.clone());
        }
    }
    let real = g.spans.iter().filter(|s| s.0 > 0).count();
    let full = cells.iter().filter(|c| !c.is_empty()).count();
    if full < 2 || full * 5 < real * 2 || real < 2 {
        return None;
    }
    let mut rows = Vec::new();
    for (row, spans) in cells.chunks_mut(n).zip(g.spans.chunks(n)) {
        let r: Vec<_> = row
            .iter_mut()
            .zip(spans)
            .filter(|(_, s)| s.0 > 0)
            .map(|(c, s)| (*s, std::mem::take(c)))
            .collect();
        if !r.is_empty() {
            rows.push(r);
        }
    }
    Some(rows)
}

/// Whether the first row stands out as a header by its fill.
fn filled_head(rules: &Rules, rows: &[Row]) -> bool {
    let fill = |r: &[((usize, usize), Vec<Part>)]| {
        let b = around(r.iter().flat_map(|c| &c.1).map(|p| p.bbox))?;
        let one = r.iter().find_map(|c| c.1.first()).map_or(b, |p| p.bbox);
        rules.behind(one)
    };
    match rows {
        [a, b, ..] => fill(a).is_some_and(|f| fill(b) != Some(f)),
        _ => false,
    }
}

/// A table from an area: by its ruling lines, otherwise by columns of aligned text.
pub(crate) fn table_of(parts: &[Part], rules: &Rules) -> Option<Vec<TagItem>> {
    let whole = around(parts.iter().map(|p| p.bbox))?;
    for g in rules.grids() {
        let b = g.bbox();
        let covers = holds(b, whole) && b[0] <= whole[0] + 3.0 && b[2] >= whole[2] - 3.0;
        if covers {
            if let Some(rows) = grid_rows(&g, parts) {
                let head = filled_head(rules, &rows);
                return Some(table_items(rows, head, true));
            }
        }
    }
    let lines = lines_of(parts.to_vec());
    let boxes: Vec<[f32; 4]> = parts.iter().map(|p| p.bbox).collect();
    // Column edges: white space through every line of the area.
    let mut by = boxes.clone();
    by.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut edges = Vec::new();
    let mut right = by.first()?[2];
    for b in &by {
        let em = b[3] - b[1];
        if b[0] - right > 0.6 * em {
            edges.push(f32::midpoint(right, b[0]));
        }
        right = right.max(b[2]);
    }
    if edges.is_empty() || lines.len() < 2 {
        return None;
    }
    let mut rows = Vec::new();
    for l in lines {
        let mut row = vec![((1, 1), Vec::new()); edges.len() + 1];
        for p in l {
            let c = edges.iter().filter(|e| p.bbox[0] > **e).count();
            row[c].1.push(p);
        }
        rows.push(row);
    }
    let head = filled_head(rules, &rows);
    Some(table_items(rows, head, true))
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Tables of aligned columns without lines: rows of the same number of short pieces that
/// start or end below each other. Takes their lines out of `lines`.
#[allow(clippy::cast_precision_loss)]
fn aligned_tables(lines: &mut Vec<Line>) {
    let mut order: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].block.is_none() && lines[*i].upright)
        .collect();
    order.sort_by(|a, b| lines[*a].baseline.total_cmp(&lines[*b].baseline));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let l = &lines[i];
        match rows.last_mut() {
            Some(r) if (lines[r[0]].baseline - l.baseline).abs() < 0.3 * l.size.max(1.0) => {
                r.push(i);
            }
            _ => rows.push(vec![i]),
        }
    }
    for r in &mut rows {
        r.sort_by(|a, b| lines[*a].x0.total_cmp(&lines[*b].x0));
    }
    let bold = |r: &[usize]| r.iter().all(|i| lines[*i].bold);
    // Bold headings centred in wide columns line up with nothing: each stands over its column.
    let over = |a: &[usize], b: &[usize], em: f32| {
        bold(a)
            && !bold(b)
            && a.iter().enumerate().all(|(k, i)| {
                let h = lines[*i].bbox;
                let next = b.get(k + 1).map_or(f32::MAX, |n| lines[*n].bbox[0]);
                h[0] >= lines[b[k]].bbox[0] - 0.6 * em && h[2] <= next
            })
    };
    let fits = |a: &[usize], b: &[usize]| {
        let em = lines[a[0]].size.max(1.0);
        let near = |x: f32, y: f32| (x - y).abs() <= 0.6 * em;
        a.len() == b.len()
            && a.len() >= 2
            && lines[b[0]].baseline - lines[a[0]].baseline <= 3.2 * em
            && (over(a, b, em)
                || a.iter().zip(b).all(|(a, b)| {
                    let (a, b) = (lines[*a].bbox, lines[*b].bbox);
                    near(a[0], b[0])
                        || near(a[2], b[2])
                        || near(f32::midpoint(a[0], a[2]), f32::midpoint(b[0], b[2]))
                }))
    };
    let mut found: Vec<Vec<Vec<usize>>> = Vec::new();
    let mut k = 0;
    while k < rows.len() {
        let mut end = k + 1;
        while end < rows.len() && fits(&rows[end - 1], &rows[end]) {
            end += 1;
        }
        let set = &rows[k..end];
        let cols = set[0].len();
        let chars: Vec<f32> = set
            .iter()
            .flatten()
            .map(|i| lines[*i].text.chars().count() as f32)
            .collect();
        let mean = chars.iter().sum::<f32>() / chars.len().max(1) as f32;
        // Columns of running text fill their width line after line.
        let prose = (0..cols).all(|c| {
            let w: Vec<f32> = set
                .iter()
                .map(|r| lines[r[c]].bbox[2] - lines[r[c]].bbox[0])
                .collect();
            let widest = w.iter().copied().fold(1.0, f32::max);
            median(w) > 0.85 * widest
        });
        let list = cols == 2
            && set.iter().all(|r| {
                label_len(lines[r[0]].text.trim()) == Some(lines[r[0]].text.trim().chars().count())
            });
        // Two rows are enough when the first is a bold heading of the second.
        let headed = set.len() == 2 && bold(&set[0]) && !bold(&set[1]);
        if (set.len() >= 3 || headed)
            && cols >= 2
            && mean <= 30.0
            && !list
            && !(prose && mean > 15.0)
        {
            found.push(set.to_vec());
            k = end;
        } else {
            k += 1;
        }
    }
    let mut gone = BTreeSet::new();
    let mut new = Vec::new();
    for set in found {
        let bold = |r: &[usize]| r.iter().all(|i| lines[*i].bold);
        let head = bold(&set[0]) && !bold(&set[1]);
        let rows = set
            .iter()
            .map(|r| {
                r.iter()
                    .map(|i| ((1, 1), lines[*i].parts.clone()))
                    .collect()
            })
            .collect();
        gone.extend(set.iter().flatten().copied());
        new.push(block_line(table_items(rows, head, false)));
    }
    let mut i = 0;
    lines.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
    lines.extend(new);
}

/// Ready-made elements as a line of the page.
fn block_line(items: Vec<TagItem>) -> Line {
    let own = items.iter().filter(|t| t.bbox != [0.0; 4]).map(|t| t.bbox);
    let bbox = around(own).unwrap_or([0.0; 4]);
    Line {
        parts: Vec::new(),
        text: String::new(),
        bbox,
        x0: bbox[0],
        baseline: bbox[3],
        size: 0.0,
        bold: false,
        upright: false,
        label: None,
        block: Some(items),
    }
}

/// Pictures and drawings: images (strips of one put together) and dense groups of paths.
fn figures(objs: &[PageObject], size: (f32, f32), text: usize) -> (Vec<Vec<usize>>, Vec<usize>) {
    let area = |b: [f32; 4]| (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
    let page = (size.0 * size.1).max(1.0);
    let mut groups: Vec<([f32; 4], Vec<usize>)> = Vec::new();
    let mut backs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        let picture = match o.kind {
            ObjectKind::Image => true,
            ObjectKind::Form => o.text.trim().is_empty(),
            _ => false,
        };
        let b = o.bbox;
        if !picture || b[2] - b[0] < 10.0 || b[3] - b[1] < 10.0 {
            // A strip of a picture may be thin.
            if !(o.kind == ObjectKind::Image && b[2] - b[0] > 60.0 && b[3] - b[1] >= 1.0) {
                continue;
            }
        }
        // A picture under the whole page with text on it is its background.
        if area(b) > 0.85 * page && text > 20 {
            backs.push(i);
            continue;
        }
        let near = groups.iter_mut().find(|(g, _)| {
            let beside = (g[0] - b[0]).abs() < 1.5 && (g[2] - b[2]).abs() < 1.5;
            beside && (b[1] - g[3]).abs() < 1.5
        });
        match near {
            Some(g) => {
                g.0 = around([g.0, b].into_iter()).unwrap_or(b);
                g.1.push(i);
            }
            None => groups.push((b, vec![i])),
        }
    }
    groups.retain(|(b, _)| b[3] - b[1] >= 10.0);
    (groups.into_iter().map(|g| g.1).collect(), backs)
}

/// Groups of at least eight touching paths that make a drawing of some size.
fn drawings(
    objs: &[PageObject],
    skip: &dyn Fn([f32; 4]) -> bool,
    size: (f32, f32),
) -> Vec<Vec<usize>> {
    let paths: Vec<usize> = (0..objs.len())
        .filter(|i| {
            matches!(objs[*i].kind, ObjectKind::Path | ObjectKind::Shading) && !skip(objs[*i].bbox)
        })
        .collect();
    if paths.len() < 8 || paths.len() > 3000 {
        return Vec::new();
    }
    let mut groups: Vec<([f32; 4], Vec<usize>)> = Vec::new();
    for i in paths {
        let b = objs[i].bbox;
        let mut me = (b, vec![i]);
        let touches = |g: &[f32; 4], b: &[f32; 4]| {
            g[0] - 4.0 <= b[2] && b[0] <= g[2] + 4.0 && g[1] - 4.0 <= b[3] && b[1] <= g[3] + 4.0
        };
        while let Some(k) = groups.iter().position(|g| touches(&g.0, &me.0)) {
            let g = groups.swap_remove(k);
            me.0 = around([me.0, g.0].into_iter()).unwrap_or(b);
            me.1.extend(g.1);
        }
        groups.push(me);
    }
    let page = size.0 * size.1;
    groups
        .into_iter()
        .filter(|(b, g)| {
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            g.len() >= 8 && w >= 40.0 && h >= 40.0 && w * h < 0.6 * page
        })
        .map(|mut g| {
            g.1.sort_unstable();
            g.1
        })
        .collect()
}

impl PdfDocument {
    fn raw20(&mut self, page: usize) -> Result<Raw, String> {
        // The objects the page has once its content is this program's own stream.
        let content = self.virtual_content(page)?;
        let drawn = self.objects_drawn(page, Some(&content), false)?;
        let rules = Rules::of(drawn.iter().map(|d| (&d.0, d.1.as_slice())));
        let objs: Vec<PageObject> = drawn.into_iter().map(|d| d.0).collect();
        let info = self.pages.get(page).ok_or("no such page")?;
        let size = (info.width, info.height);
        let part = |i: usize| Part {
            obj: i,
            cut: 0,
            tail: false,
            bbox: objs[i].bbox,
            text: objs[i].text.clone(),
            mcid: None,
        };
        let mut used = vec![false; objs.len()];
        let mut lines: Vec<Line> = Vec::new();
        for v in visual_lines(&objs) {
            if v.text.trim().is_empty() {
                continue;
            }
            let bold = v
                .ids
                .iter()
                .filter(|i| !objs[**i].text.trim().is_empty())
                .all(|i| {
                    self.style_of_run(page, &objs[*i].rec)
                        .is_some_and(|s| s.bold)
                });
            for i in &v.ids {
                used[*i] = true;
            }
            lines.push(Line {
                parts: v.ids.iter().map(|i| part(*i)).collect(),
                text: v.text,
                bbox: v.bbox,
                x0: v.x0,
                baseline: v.baseline,
                size: v.size,
                bold,
                upright: v.upright,
                label: None,
                block: None,
            });
        }
        let letters: usize = lines.iter().map(|l| l.text.chars().count()).sum();

        // Tables with lines.
        for g in rules.grids() {
            let b = g.bbox();
            let inside: Vec<usize> = (0..lines.len())
                .filter(|i| {
                    let l = &lines[*i];
                    l.block.is_none() && l.parts.iter().all(|p| holds(b, p.bbox))
                })
                .collect();
            let parts: Vec<Part> = inside
                .iter()
                .flat_map(|i| lines[*i].parts.clone())
                .collect();
            let Some(rows) = grid_rows(&g, &parts) else {
                continue;
            };
            // A header by weight: every line of the first row bold, not all of the second.
            let bold = |r: usize| {
                let (top, end) = (g.ys[r], g.ys.get(r + 1).copied().unwrap_or(f32::MAX));
                let mut row = inside
                    .iter()
                    .map(|i| &lines[*i])
                    .filter(|l| {
                        let y = f32::midpoint(l.bbox[1], l.bbox[3]);
                        top <= y && y <= end
                    })
                    .peekable();
                row.peek().is_some() && row.all(|l| l.bold)
            };
            let head = rows.len() > 1 && ((bold(0) && !bold(1)) || filled_head(&rules, &rows));
            let gone: BTreeSet<usize> = inside.into_iter().collect();
            let mut t = block_line(table_items(rows, head, head));
            t.bbox = b;
            let mut i = 0;
            lines.retain(|_| {
                i += 1;
                !gone.contains(&(i - 1))
            });
            lines.push(t);
        }

        // Figures: pictures, then drawings with the text on them.
        let (pictures, backs) = figures(&objs, size, letters);
        let mut figs: Vec<(Vec<usize>, bool)> = pictures.into_iter().map(|g| (g, true)).collect();
        let tables: Vec<[f32; 4]> = lines
            .iter()
            .filter(|l| l.block.is_some())
            .map(|l| l.bbox)
            .collect();
        let skip = |b: [f32; 4]| tables.iter().any(|t| holds(*t, b));
        figs.extend(drawings(&objs, &skip, size).into_iter().map(|g| (g, false)));
        for (ids, sure) in figs {
            let Some(b) = around(ids.iter().map(|i| objs[*i].bbox)) else {
                continue;
            };
            let mut parts: Vec<Part> = ids.iter().map(|i| part(*i)).collect();
            for i in ids {
                used[i] = true;
            }
            if !sure {
                lines.retain(|l| {
                    let on = l.block.is_none() && holds(b, l.bbox);
                    if on {
                        parts.extend(l.parts.clone());
                    }
                    !on
                });
            }
            let mut f = TagItem::new("Figure", 0, parts, sure);
            f.bbox = b;
            lines.push(block_line(vec![f]));
        }
        // Forms with text (imported pages) are read as text nobody can split further.
        for (i, o) in objs.iter().enumerate() {
            if !used[i] && o.kind == ObjectKind::Form && !o.text.trim().is_empty() {
                used[i] = true;
                lines.push(block_line(vec![TagItem::new("P", 0, vec![part(i)], false)]));
            }
        }
        aligned_tables(&mut lines);
        for i in backs {
            used[i] = true;
            lines.push(block_line(vec![TagItem::new(
                "Artifact",
                0,
                vec![part(i)],
                false,
            )]));
        }
        let loose = (0..objs.len()).filter(|i| !used[*i]).map(part).collect();
        let lines = with_labels(lines, &objs);
        Ok(Raw {
            page,
            size,
            lines,
            loose,
            rules,
        })
    }

    /// Tags for every page from its layout; `fields`: form fields get elements too. Nothing in
    /// the document changes: [`PdfDocument::apply_page_tags`] writes what the user accepts.
    ///
    /// # Errors
    /// When a page cannot be read.
    pub fn propose_tags(&mut self, fields: bool) -> Result<Vec<PageTags>, String> {
        let n = self.pages.len();
        let mut raw = Vec::with_capacity(n);
        for i in 0..n {
            raw.push(self.raw20(i)?);
        }
        let heads = running(&raw);
        let sizes = Sizes::of(&raw, &heads);
        let mut out = Vec::with_capacity(n);
        for (i, mut r) in raw.into_iter().enumerate() {
            if fields {
                for f in self.fields20(i, false) {
                    r.lines.push(block_line(vec![f]));
                }
            }
            out.push(page_of(r, &heads, &sizes));
        }
        Ok(out)
    }

    /// Form fields of page `page` as elements; `new`: only those no element stands for.
    fn fields20(&mut self, page: usize, new: bool) -> Vec<TagItem> {
        let text = |id: ObjectId| {
            let d = self.doc.get_dictionary(id).ok()?;
            if new && d.has(b"StructParent") {
                return None;
            }
            // The description, else the name, on the field or what it belongs to.
            let mut found = None;
            for k in [b"TU".as_slice(), b"T".as_slice()] {
                let mut at = Some(d);
                for _ in 0..16 {
                    let Some(x) = at else { break };
                    if let Ok(lopdf::Object::String(s, _)) =
                        x.get(k).map(|o| crate::resolve(&self.doc, o))
                    {
                        found = found.or_else(|| Some((crate::text_string(s), k == b"TU")));
                    }
                    at = x
                        .get(b"Parent")
                        .ok()
                        .and_then(|o| crate::resolve(&self.doc, o).as_dict().ok());
                }
            }
            Some(found.unwrap_or_default())
        };
        self.annot_refs20(page)
            .into_iter()
            .filter(|a| a.1 == "Widget")
            .filter_map(|(id, _, bbox)| {
                let (name, described) = text(id)?;
                let mut t = TagItem::new("Form", 0, Vec::new(), described);
                t.alt = described.then(|| name.clone());
                t.text = name;
                t.bbox = bbox;
                t.annot = Some(id);
                Some(t)
            })
            .collect()
    }

    /// Outlines of the pages with form fields no element stands for, those fields added as
    /// `Form` elements after what is read before them; and how many there are.
    ///
    /// # Errors
    /// When a page cannot be read, or the document has no tags.
    pub fn propose_field_tags(&mut self) -> Result<(Vec<PageTags>, usize), String> {
        let mut out = Vec::new();
        let mut count = 0;
        for i in 0..self.pages.len() {
            let new = self.fields20(i, true);
            if new.is_empty() {
                continue;
            }
            count += new.len();
            let mut p = self.page_tags(i)?.ok_or("the document has no tags")?;
            let home = p.items.iter().rev().find_map(|t| t.home);
            for mut t in new {
                let y = f32::midpoint(t.bbox[1], t.bbox[3]);
                // After the last block that begins above or left of it.
                let mut at = 0;
                let mut k = 0;
                while k < p.items.len() {
                    let b = p.items[k].bbox;
                    let end = p.end_of(k);
                    let row = b[1] <= y && y <= b[3];
                    if b[3] < y || (row && b[0] <= t.bbox[0]) {
                        at = end;
                        t.home = p.items[k].home;
                    }
                    k = end;
                }
                if at == 0 {
                    t.home = home;
                }
                p.items.insert(at, t);
            }
            out.push(p);
        }
        Ok((out, count))
    }

    /// How many form fields no structure element stands for.
    #[must_use]
    pub fn untagged_fields(&self) -> usize {
        (0..self.pages.len())
            .flat_map(|i| self.annot_refs20(i))
            .filter(|a| {
                a.1 == "Widget"
                    && self
                        .doc
                        .get_dictionary(a.0)
                        .is_ok_and(|d| !d.has(b"StructParent"))
            })
            .count()
    }
}

/// Lines with their list labels found: a label standing apart joins the text on its baseline,
/// and one in the same run as the text is cut off when the run can be.
fn with_labels(lines: Vec<Line>, objs: &[PageObject]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for mut l in lines {
        if l.block.is_some() || !l.upright {
            out.push(l);
            continue;
        }
        if let Some(p) = out.last_mut() {
            let gap = l.bbox[0] - p.bbox[2];
            let t = p.text.trim();
            let alone = p.block.is_none() && label_len(t) == Some(t.chars().count());
            let level = (p.baseline - l.baseline).abs() < 0.3 * l.size.max(1.0);
            if alone && level && p.label.is_none() && gap > -1.0 && gap < 8.0 * l.size.max(1.0) {
                p.label = Some((p.parts.len(), l.x0));
                p.parts.extend(l.parts);
                p.text = format!("{t} {}", l.text);
                p.bbox = around([p.bbox, l.bbox].into_iter()).unwrap_or(p.bbox);
                p.size = l.size;
                p.bold = l.bold;
                continue;
            }
        }
        if let Some(n) = label_len(&l.text) {
            let mut chars = 0;
            let mut k = 0;
            while k < l.parts.len() && chars < n {
                chars += l.parts[k].text.trim_end().chars().count();
                k += 1;
            }
            if chars == n && k < l.parts.len() {
                l.label = Some((k, l.parts[k].bbox[0]));
            } else if k > 0 {
                // The label ends inside run `k - 1`: cut before the first letter after it.
                let p = &l.parts[k - 1];
                let before = l.parts[..k - 1]
                    .iter()
                    .map(|p| p.text.trim_end().chars().count())
                    .sum::<usize>();
                let o = &objs[p.obj];
                let plain = o.text.chars().count() == o.char_boxes.len();
                let at = n - before;
                let at = at
                    + o.text
                        .chars()
                        .skip(at)
                        .take_while(|c| c.is_whitespace())
                        .count();
                if plain && can_cut(o, at) {
                    let halves = |r: std::ops::Range<usize>, tail: bool| Part {
                        obj: p.obj,
                        cut: at,
                        tail,
                        bbox: around(o.char_boxes[r.clone()].iter().copied()).unwrap_or(p.bbox),
                        text: o.text.chars().skip(r.start).take(r.len()).collect(),
                        mcid: None,
                    };
                    let (a, b) = (halves(0..at, false), halves(at..o.char_boxes.len(), true));
                    let x = b.bbox[0];
                    l.parts.splice(k - 1..k, [a, b]);
                    l.label = Some((k, x));
                } else {
                    l.label = Some((0, l.x0));
                }
            } else {
                l.label = Some((0, l.x0));
            }
        }
        out.push(l);
    }
    out
}

/// Text of a line for comparing pages: digits are alike.
fn shape(t: &str) -> String {
    let mut out = String::new();
    for c in t.trim().chars() {
        let c = if c.is_ascii_digit() { '#' } else { c };
        if !(c == '#' && out.ends_with('#')) {
            out.push(c);
        }
    }
    out
}

/// A line in the top or bottom margin of its page.
fn in_margin(l: &Line, size: (f32, f32)) -> bool {
    l.block.is_none() && (l.bbox[3] < 0.1 * size.1 || l.bbox[1] > 0.9 * size.1)
}

/// Shapes of running heads and feet: they come back on at least half of three pages or more,
/// or on both of two.
fn running(raw: &[Raw]) -> BTreeSet<String> {
    let mut seen: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for r in raw {
        for l in r.lines.iter().filter(|l| in_margin(l, r.size)) {
            seen.entry(shape(&l.text)).or_default().insert(r.page);
        }
    }
    let least = (raw.len() / 2).max(2);
    let mut out: BTreeSet<String> = seen
        .into_iter()
        .filter(|(_, p)| p.len() >= least)
        .map(|(s, _)| s)
        .collect();
    // A number alone in the margin is a page number on any page.
    out.extend(["#", "- # -", "– # –"].map(str::to_owned));
    out
}

/// Sizes of a document's text: that of the body and those of headings, the largest first.
struct Sizes {
    body: f32,
    heads: Vec<f32>,
}

impl Sizes {
    fn of(raw: &[Raw], running: &BTreeSet<String>) -> Self {
        let mut count: HashMap<i32, usize> = HashMap::new();
        #[allow(clippy::cast_possible_truncation)]
        let key = |s: f32| (s * 2.0).round() as i32;
        let lines = || {
            raw.iter().flat_map(|r| {
                r.lines
                    .iter()
                    .filter(|l| l.block.is_none())
                    .filter(|l| !(in_margin(l, r.size) && running.contains(&shape(&l.text))))
            })
        };
        for l in lines() {
            *count.entry(key(l.size)).or_default() += l.text.chars().count();
        }
        let body = count
            .iter()
            .max_by_key(|(k, n)| (**n, -**k))
            .map_or(24, |x| *x.0);
        #[allow(clippy::cast_precision_loss)]
        let pt = |k: i32| k as f32 / 2.0;
        let mut heads: Vec<f32> = count
            .keys()
            .map(|k| pt(*k))
            .filter(|s| *s >= 1.12 * pt(body))
            .collect();
        heads.sort_by(|a, b| b.total_cmp(a));
        heads.dedup_by(|a, b| (*a - *b).abs() < 0.8);
        heads.truncate(6);
        Self {
            body: pt(body),
            heads,
        }
    }

    /// Heading level of text of size `s`, and whether it stands out clearly.
    fn level(&self, s: f32) -> Option<(usize, bool)> {
        if s < 1.12 * self.body {
            return None;
        }
        let k = self.heads.iter().position(|h| s >= *h - 0.8);
        Some((
            k.unwrap_or(self.heads.len().max(1) - 1) + 1,
            s >= 1.25 * self.body,
        ))
    }
}

/// Whether line `n` goes on the paragraph of `lines`.
fn goes_on(lines: &[Line], n: &Line) -> bool {
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return false;
    };
    let em = first.size.max(1.0);
    let step = n.baseline - last.baseline;
    let level = first.upright && n.upright && n.label.is_none() && n.bold == first.bold;
    if !level || (n.size - first.size).abs() > 0.15 * em || !(0.8 * em..=2.0 * em).contains(&step) {
        return false;
    }
    if let [a, b, ..] = lines {
        let pitch = b.baseline - a.baseline;
        if (step - pitch).abs() > 0.15 * pitch + 0.5 {
            return false;
        }
    }
    if let Some((_, x)) = first.label {
        // Below the text of the item, or back at its label.
        return (n.x0 - x).abs() <= 1.2 * em || (n.x0 - first.x0).abs() <= 0.6 * em;
    }
    let left = lines.iter().map(|l| l.x0).fold(f32::INFINITY, f32::min);
    let right = lines
        .iter()
        .map(|l| l.bbox[2])
        .fold(f32::NEG_INFINITY, f32::max);
    let width = (right - left).max(n.bbox[2] - n.x0);
    let indent = lines.len() == 1 && n.x0 < first.x0 && first.x0 - n.x0 <= 4.0 * em;
    if (n.x0 - left).abs() <= 0.6 * em || indent {
        // A paragraph ends at a short line.
        return last.bbox[2] - last.x0 >= 0.7 * width;
    }
    let centre = |l: &Line| f32::midpoint(l.x0, l.bbox[2]);
    lines
        .iter()
        .all(|l| (centre(l) - centre(n)).abs() <= 0.6 * em)
        || lines
            .iter()
            .all(|l| (l.bbox[2] - n.bbox[2]).abs() <= 0.6 * em)
}

/// The elements of one page.
fn page_of(raw: Raw, heads: &BTreeSet<String>, sizes: &Sizes) -> PageTags {
    let (mut lines, mut items) = (raw.lines, Vec::new());
    // Running heads and feet come first in the outline, as decoration.
    lines.retain(|l| {
        let runs = in_margin(l, raw.size) && heads.contains(&shape(&l.text));
        if runs {
            items.push(TagItem::new("Artifact", 0, l.parts.clone(), true));
        }
        !runs
    });
    let boxes: Vec<[f32; 4]> = lines.iter().map(|l| l.bbox).collect();
    let mut slots: Vec<Option<Line>> = lines.into_iter().map(Some).collect();
    let ordered: Vec<Line> = reading_order(&boxes, sizes.body)
        .into_iter()
        .filter_map(|i| slots[i].take())
        .collect();
    let mut groups: Vec<Vec<Line>> = Vec::new();
    for l in ordered {
        match groups.last_mut() {
            Some(g) if l.block.is_none() && g[0].block.is_none() && goes_on(g, &l) => g.push(l),
            _ => groups.push(vec![l]),
        }
    }
    let label = |g: &[Line]| g[0].label.filter(|_| g[0].block.is_none());
    let heading = |g: &[Line]| -> Option<(usize, bool)> {
        let chars: usize = g.iter().map(|l| l.text.chars().count()).sum();
        if g[0].block.is_some() || g.len() > 3 || chars > 200 {
            return None;
        }
        g[0].text.chars().any(char::is_alphanumeric).then_some(())?;
        sizes.level(g[0].size)
    };
    // Levels of nested lists by where their labels stand.
    let mut levels: Vec<f32> = Vec::new();
    for (k, g) in groups.iter().enumerate() {
        let text: String = g
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let head = heading(g);
        // A number needs a neighbour with a label to be a list; a bullet does not.
        let near = |j: Option<usize>| {
            j.and_then(|j| groups.get(j))
                .is_some_and(|g| label(g).is_some() && heading(g).is_none())
        };
        let bullet = !text.starts_with(|c: char| c.is_ascii_alphanumeric() || "(-–—*".contains(c));
        let listed = label(g).is_some()
            && head.is_none()
            && (bullet || near(k.checked_sub(1)) || near(Some(k + 1)));
        if let (true, Some((n, _))) = (listed, label(g)) {
            let em = g[0].size.max(1.0);
            let x = g[0].x0;
            while levels.last().is_some_and(|l| x < l - 0.6 * em) && levels.len() > 1 {
                levels.pop();
            }
            if levels.last().is_none_or(|l| x > l + 0.6 * em) {
                // Deeper lists are part of the body of the item above.
                let depth = 3 * levels.len();
                items.push(TagItem::new("L", depth, Vec::new(), true));
                levels.push(x);
            }
            let depth = 3 * (levels.len() - 1);
            items.push(TagItem::new("LI", depth + 1, Vec::new(), true));
            let mut first = g[0].parts.clone();
            let body = first.split_off(n.min(first.len()));
            let rest = g[1..].iter().flat_map(|l| l.parts.clone());
            if !first.is_empty() {
                items.push(TagItem::new("Lbl", depth + 2, first, true));
            }
            let body: Vec<Part> = body.into_iter().chain(rest).collect();
            items.push(TagItem::new("LBody", depth + 2, body, true));
            continue;
        }
        levels.clear();
        if let Some(b) = &g[0].block {
            items.extend(b.iter().cloned());
            continue;
        }
        let parts: Vec<Part> = g.iter().flat_map(|l| l.parts.clone()).collect();
        let caption = is_caption(&text);
        if let (Some(_), true) = (caption, g.len() <= 3) {
            let beside = |j: Option<usize>| {
                let l = j.and_then(|j| groups.get(j)).and_then(|g| g.first());
                l.is_some_and(|l| {
                    let kind = l
                        .block
                        .as_ref()
                        .and_then(|b| b.first())
                        .map(|t| t.kind.as_str());
                    let gap = (l.bbox[1] - g[0].bbox[3]).max(g[0].bbox[1] - l.bbox[3]);
                    kind == Some(if caption == Some(true) {
                        "Table"
                    } else {
                        "Figure"
                    }) && gap < 3.0 * g[0].size.max(1.0)
                })
            };
            if beside(Some(k + 1)) || beside(k.checked_sub(1)) {
                items.push(TagItem::new("Caption", 0, parts, true));
                continue;
            }
        }
        if let Some((n, sure)) = head {
            items.push(TagItem::new(&format!("H{}", n.min(6)), 0, parts, sure));
            continue;
        }
        // One short bold line above running text is a heading of the lowest level, perhaps.
        let next = groups.get(k + 1).and_then(|n| n.first());
        let bold = g.len() == 1
            && g[0].bold
            && g[0].upright
            && text.chars().count() <= 100
            && !text.trim_end().ends_with(['.', ',', ';'])
            && next.is_some_and(|n| n.block.is_some() || !n.bold);
        if bold {
            let n = (sizes.heads.len() + 1).min(6);
            items.push(TagItem::new(&format!("H{n}"), 0, parts, false));
        } else {
            items.push(TagItem::new("P", 0, parts, g[0].upright));
        }
    }
    let mut out = PageTags {
        page: raw.page,
        items,
        loose: raw.loose,
        rules: raw.rules,
        nodes: BTreeSet::new(),
        size: raw.size,
    };
    out.boxes();
    out
}
