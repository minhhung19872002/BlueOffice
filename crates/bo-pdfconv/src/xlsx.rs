//! Excel workbooks (ECMA-376 Part 1 §18, SpreadsheetML): everything on one sheet, whose
//! columns are the column edges of all tables.
use crate::package::{hex, text, Builder, Rels, HEAD};
use crate::{Align, Anchor, Block, Border, Cell, Document, Para, Pic, Run, Style, Table};
use std::fmt::Write as _;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const KIND: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
/// Highest row of Excel, in points.
const HIGHEST: f32 = 409.0;

/// A number read from a text and how it is shown.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Number {
    pub value: String,
    pub format: String,
}

/// The number a text is; `comma`: decimal commas and points between thousands.
pub(crate) fn number(t: &str, comma: bool) -> Option<Number> {
    let t = t.trim();
    let (t, percent) = match t.strip_suffix('%') {
        Some(l) => (l.trim_end(), true),
        None => (t, false),
    };
    let (neg, t) = if let Some(l) = t.strip_prefix(['-', '\u{2212}']) {
        (true, l)
    } else if let Some(l) = t.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
        // (1) is a mark, (1.250) a negative amount.
        if l.len() < 4 {
            return None;
        }
        (true, l)
    } else {
        (false, t)
    };
    let (point, group) = if comma { (',', '.') } else { ('.', ',') };
    let (whole, part) = match t.split_once(point) {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let groups: Vec<&str> = whole.split(group).collect();
    let fine = digits(groups[0])
        && groups[1..].iter().all(|g| g.len() == 3 && digits(g))
        && (groups.len() == 1 || groups[0].len() < 4)
        && part.is_none_or(digits);
    let plain: String = groups.concat();
    // Codes keep their zeros, long numbers their digits.
    let code = plain.len() > 1 && plain.starts_with('0') || plain.len() > 15;
    if !fine || code {
        return None;
    }
    let places = part.map_or(0, str::len);
    let mut value: f64 = format!("{plain}.{}", part.unwrap_or("0")).parse().ok()?;
    if neg {
        value = -value;
    }
    let mut format = if groups.len() > 1 { "#,##0" } else { "0" }.to_owned();
    if places > 0 {
        format.push('.');
        format.extend(std::iter::repeat_n('0', places));
    }
    let value = if percent {
        format.push('%');
        // Exact in decimals: 4.5 % is 0.045.
        format!("{:.*}", places + 2, value / 100.0)
    } else {
        format!("{value:.places$}")
    };
    Some(Number { value, format })
}

/// Values used once each, by number.
#[derive(Default)]
struct Pool(Vec<String>);

impl Pool {
    fn id(&mut self, v: String) -> usize {
        self.0.iter().position(|x| *x == v).unwrap_or_else(|| {
            self.0.push(v);
            self.0.len() - 1
        })
    }
}

/// Column letters.
fn letters(mut c: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'A' + (c % 26) as u8));
        if c < 26 {
            return out;
        }
        c = c / 26 - 1;
    }
}

struct Writer<'a> {
    doc: &'a Document,
    /// Column edges.
    edges: Vec<f32>,
    rows: Vec<(f32, Vec<(usize, String)>)>,
    merges: Vec<String>,
    strings: Pool,
    fonts: Pool,
    fills: Pool,
    borders: Pool,
    formats: Pool,
    styles: Pool,
    /// Pictures: column, row, offset in the cell, and the picture.
    pics: Vec<(usize, usize, (f32, f32), Pic)>,
}

fn font(s: &Style) -> String {
    let mut o = String::new();
    for (on, tag) in [
        (s.bold, "<b/>"),
        (s.italic, "<i/>"),
        (s.strike, "<strike/>"),
        (s.underline, "<u/>"),
    ] {
        if on {
            o.push_str(tag);
        }
    }
    format!(
        r#"{o}<sz val="{}"/><color rgb="FF{}"/><name val="{}"/><family val="2"/>"#,
        s.size.max(1.0),
        hex(s.color),
        text(&s.family)
    )
}

/// §18.4.7: the same for a part of a cell.
fn part_font(s: &Style) -> String {
    let mut o = String::new();
    if s.script != 0 {
        let v = if s.script > 0 {
            "superscript"
        } else {
            "subscript"
        };
        let _ = write!(o, r#"<vertAlign val="{v}"/>"#);
    }
    let f = font(s);
    // The order of a run is that of a font but for its name.
    f.replace("<name ", "<rFont ") + &o
}

/// Paragraphs and pictures of blocks, tables in them as lines.
fn paras(l: &[Block]) -> Vec<Para> {
    let mut out = Vec::new();
    for b in l {
        match b {
            Block::Para(p) => out.push(p.clone()),
            Block::Table(t) => {
                for c in &t.cells {
                    out.extend(paras(&c.blocks));
                }
            }
            _ => {}
        }
    }
    out
}

/// Text of a paragraph with the mark of its list.
fn with_mark(p: &Para) -> Vec<Run> {
    let mut l = p.runs.clone();
    let mark = match &p.mark {
        Some(crate::Mark::Bullet(c)) => format!("{c} "),
        Some(crate::Mark::Number {
            value,
            format,
            after,
        }) => match *format {
            "lowerLetter" => format!("{}{after} ", char::from(b'a' + (value - 1).min(25) as u8)),
            "upperLetter" => format!("{}{after} ", char::from(b'A' + (value - 1).min(25) as u8)),
            _ => format!("{value}{after} "),
        },
        None => String::new(),
    };
    if let Some(f) = l.first_mut().filter(|_| !mark.is_empty()) {
        f.text.insert_str(0, &mark);
    }
    for r in &mut l {
        r.text = r.text.replace('\t', "   ");
    }
    l
}

impl Writer<'_> {
    /// Column whose left edge is nearest to `x`.
    fn edge(&self, x: f32) -> usize {
        let mut best = 0;
        for (k, e) in self.edges.iter().enumerate() {
            if (e - x).abs() < (self.edges[best] - x).abs() {
                best = k;
            }
        }
        best
    }

    /// Runs as a shared string item (§18.4.8).
    fn string(&mut self, l: &[Vec<Run>]) -> usize {
        let mut runs: Vec<Run> = Vec::new();
        for (k, p) in l.iter().enumerate() {
            for (j, r) in p.iter().enumerate() {
                let mut r = r.clone();
                if k > 0 && j == 0 {
                    r.text.insert(0, '\n');
                }
                match runs.last_mut() {
                    Some(o) if o.style == r.style => o.text.push_str(&r.text),
                    _ => runs.push(r),
                }
            }
        }
        // Line ends stay, other control characters go.
        let t = |s: &str| s.split('\n').map(text).collect::<Vec<_>>().join("\n");
        let xml = if let [r] = runs.as_slice() {
            format!(r#"<t xml:space="preserve">{}</t>"#, t(&r.text))
        } else {
            runs.iter()
                .map(|r| {
                    format!(
                        r#"<r><rPr>{}</rPr><t xml:space="preserve">{}</t></r>"#,
                        part_font(&r.style),
                        t(&r.text)
                    )
                })
                .collect::<Vec<_>>()
                .concat()
        };
        self.strings.id(xml)
    }

    fn style(
        &mut self,
        s: &Style,
        fill: Option<[u8; 3]>,
        borders: &[Option<Border>; 4],
        format: &str,
        align: &str,
    ) -> usize {
        let f = self.fonts.id(font(s));
        let fill = fill.map_or(0, |c| {
            self.fills.id(format!(
                r#"<patternFill patternType="solid"><fgColor rgb="FF{}"/><bgColor indexed="64"/></patternFill>"#,
                hex(c)
            ))
        });
        let mut b = String::new();
        for (name, k) in [("left", 0), ("right", 2), ("top", 1), ("bottom", 3)] {
            match borders[k].filter(|b| b.color != [255; 3]) {
                Some(l) => {
                    let look = if l.width < 1.2 {
                        "thin"
                    } else if l.width < 2.2 {
                        "medium"
                    } else {
                        "thick"
                    };
                    let _ = write!(
                        b,
                        r#"<{name} style="{look}"><color rgb="FF{}"/></{name}>"#,
                        hex(l.color)
                    );
                }
                None => {
                    let _ = write!(b, "<{name}/>");
                }
            }
        }
        b.push_str("<diagonal/>");
        let b = self.borders.id(b);
        let n = match format {
            "" => 0,
            "0" => 1,
            "0.00" => 2,
            "#,##0" => 3,
            "#,##0.00" => 4,
            "0%" => 9,
            "0.00%" => 10,
            "@" => 49,
            other => 164 + self.formats.id(other.to_owned()),
        };
        self.styles.id(format!(
            r#"<xf numFmtId="{n}" fontId="{f}" fillId="{fill}" borderId="{b}" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment {align} wrapText="1"/></xf>"#
        ))
    }

    /// Put `blocks` into the cells from `at` over `span` (columns, rows).
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        blocks: &[Block],
        at: (usize, usize),
        span: (usize, usize),
        fill: Option<[u8; 3]>,
        borders: [Option<Border>; 4],
        anchor: Anchor,
    ) {
        let l = paras(blocks);
        let mut runs: Vec<Vec<Run>> = Vec::new();
        // Lines and the height they take on a sheet, where a line is a little higher.
        let (mut lines, mut need) = (0, 2.0);
        for p in &l {
            let own = with_mark(p);
            let Some(style) = own.first().map(|r| r.style.clone()) else {
                continue;
            };
            // Room above it (for a signature) is empty lines.
            if !runs.is_empty() && p.pitch > 0.0 {
                let n = (p.before / p.pitch).round().clamp(0.0, 6.0) as usize;
                let blank = Run {
                    text: String::new(),
                    style,
                };
                runs.extend(std::iter::repeat_n(vec![blank], n));
                lines += n;
                need += (1.28 * p.size + 0.3) * n as f32;
            }
            lines += p.lines;
            need += (1.28 * p.size + 0.3) * p.lines as f32;
            runs.push(own);
        }
        if lines > 1 {
            let of = at.1..(at.1 + span.1).min(self.rows.len());
            let have: f32 = self.rows[of.clone()].iter().map(|r| r.0).sum();
            if let Some(r) = self.rows[of].last_mut() {
                r.0 = (r.0 + (need - have).max(0.0)).min(HIGHEST);
            }
        }
        let whole: String = runs.iter().flatten().map(|r| r.text.as_str()).collect();
        let num = if runs.len() == 1 {
            number(&whole, self.doc.comma)
        } else {
            None
        };
        let st = runs.first().and_then(|r| r.first()).map_or_else(
            || Style {
                family: self.doc.body.0.clone(),
                size: self.doc.body.1,
                ..Style::default()
            },
            |r| r.style.clone(),
        );
        let first = l.first();
        let h = match first.map(|p| p.align) {
            Some(Align::Center) => "center",
            Some(Align::Right) => "right",
            Some(Align::Justify) => "justify",
            _ => "left",
        };
        let v = match anchor {
            Anchor::Top => "top",
            Anchor::Middle => "center",
            Anchor::Bottom => "bottom",
        };
        let inset = first.map_or(0.0, |p| p.indent.0);
        // Only text at the left (or right) can stand further in (§18.8.1 `indent`).
        let h = if h == "justify" && inset > 12.0 {
            "left"
        } else {
            h
        };
        let mut align = format!(r#"horizontal="{h}" vertical="{v}""#);
        if h == "left" && inset > 12.0 {
            let _ = write!(align, r#" indent="{}""#, ((inset / 8.0) as i32).min(15));
        }
        let format = match &num {
            Some(n) => n.format.clone(),
            // A text that looks like a number stays the text it is.
            None if whole.bytes().any(|b| b.is_ascii_digit()) && whole.len() < 24 => "@".into(),
            None => String::new(),
        };
        let s = self.style(&st, fill, &borders, &format, &align);
        for r in at.1..at.1 + span.1 {
            for c in at.0..at.0 + span.0 {
                let name = format!("{}{}", letters(c), r + 1);
                let xml = if (c, r) != at || whole.is_empty() {
                    format!(r#"<c r="{name}" s="{s}"/>"#)
                } else if let Some(n) = &num {
                    format!(r#"<c r="{name}" s="{s}"><v>{}</v></c>"#, n.value)
                } else {
                    let k = self.string(&runs);
                    format!(r#"<c r="{name}" s="{s}" t="s"><v>{k}</v></c>"#)
                };
                self.rows[r].1.push((c, xml));
            }
        }
        if span.0 > 1 || span.1 > 1 {
            self.merges.push(format!(
                "{}{}:{}{}",
                letters(at.0),
                at.1 + 1,
                letters(at.0 + span.0 - 1),
                at.1 + span.1
            ));
        }
        let left = self.edges[at.0];
        for b in blocks {
            if let Block::Pic(p) = b {
                let dx = (p.rect[0] - left).max(0.0);
                self.pics.push((at.0, at.1, (dx, 1.0), p.clone()));
            }
        }
    }

    fn table(&mut self, t: &Table) {
        let base = self.rows.len();
        for h in &t.rows {
            let least = 1.3 * self.doc.body.1.min(10.0);
            self.rows.push((h.clamp(least, HIGHEST), Vec::new()));
        }
        let mut done: Vec<(usize, usize)> = Vec::new();
        let cells: Vec<&Cell> = t.cells.iter().collect();
        for c in cells {
            let from = self.edge(t.xs[c.at.0]);
            let to = self
                .edge(t.xs[(c.at.0 + c.span.0).min(t.xs.len() - 1)])
                .max(from + 1);
            let rows = c
                .span
                .1
                .max(1)
                .min(t.rows.len() - c.at.1.min(t.rows.len() - 1));
            let at = (from, base + c.at.1);
            // Two narrow columns may share one here.
            if (at.1..at.1 + rows).any(|r| (from..to).any(|x| done.contains(&(x, r)))) {
                continue;
            }
            for r in at.1..at.1 + rows {
                done.extend((from..to).map(|x| (x, r)));
            }
            self.put(
                &c.blocks,
                at,
                (to - from, rows),
                c.fill,
                c.borders,
                c.anchor,
            );
        }
    }

    fn block(&mut self, b: &Block, before: Option<f32>) {
        let last = self.edges.len() - 1;
        let space = before.unwrap_or(0.0);
        match b {
            Block::Para(p) => {
                if space > 9.0 {
                    self.rows.push((space.min(60.0), Vec::new()));
                }
                let row = self.rows.len();
                let high = p.pitch.max(p.size * 1.2) * p.lines as f32 * 1.03 + 2.0;
                self.rows.push((high.min(HIGHEST), Vec::new()));
                self.put(
                    std::slice::from_ref(b),
                    (0, row),
                    (last, 1),
                    None,
                    [None; 4],
                    Anchor::Top,
                );
            }
            Block::Table(t) => {
                if space > 3.0 {
                    self.rows.push((space.min(60.0), Vec::new()));
                }
                self.table(t);
            }
            Block::Pic(p) => {
                let row = self.rows.len();
                let mut left = p.rect[3] - p.rect[1] + 4.0;
                while left > 0.0 {
                    self.rows.push((left.min(300.0), Vec::new()));
                    left -= 300.0;
                }
                let x = p.rect[0].max(self.edges[0]);
                let c = self.edges[..last]
                    .iter()
                    .rposition(|e| *e <= x + 0.1)
                    .unwrap_or(0);
                self.pics
                    .push((c, row, (x - self.edges[c], 2.0), p.clone()));
            }
            Block::Rule(..) => {}
        }
    }
}

/// The column edges of all tables, those close together as one.
fn edges(doc: &Document) -> Vec<f32> {
    let mut all: Vec<f32> = Vec::new();
    let mut end = 0.0_f32;
    let start = doc.margins[0];
    for p in &doc.pages {
        end = end.max(p.size.0 - doc.margins[2]);
        for b in p.zones.iter().flat_map(|z| &z.columns).flatten() {
            if let Block::Table(t) = b {
                all.extend(&t.xs);
            }
        }
    }
    all.push(start);
    all.push(end.max(start + 100.0));
    all.sort_by(f32::total_cmp);
    let mut near = 4.0;
    loop {
        let mut out: Vec<f32> = Vec::new();
        for x in &all {
            if out.last().is_none_or(|l| x - l > near) {
                out.push(*x);
            }
        }
        if out.len() <= 60 || near > 40.0 {
            if out.len() < 2 {
                out.push(out[0] + 400.0);
            }
            return out;
        }
        near *= 1.5;
    }
}

fn lay(doc: &Document) -> Writer<'_> {
    let mut w = Writer {
        doc,
        edges: edges(doc),
        rows: Vec::new(),
        merges: Vec::new(),
        strings: Pool::default(),
        fonts: Pool::default(),
        fills: Pool::default(),
        borders: Pool::default(),
        formats: Pool::default(),
        styles: Pool::default(),
        pics: Vec::new(),
    };
    let plain = Style {
        family: doc.body.0.clone(),
        size: doc.body.1,
        ..Style::default()
    };
    w.fonts.id(font(&plain));
    w.fills.id(r#"<patternFill patternType="none"/>"#.into());
    w.fills.id(r#"<patternFill patternType="gray125"/>"#.into());
    w.borders
        .id("<left/><right/><top/><bottom/><diagonal/>".into());
    w.styles
        .id(r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#.into());
    for p in &doc.pages {
        for c in p.zones.iter().flat_map(|z| &z.columns) {
            for b in c {
                let before = match b {
                    Block::Para(p) => Some(p.before),
                    Block::Table(t) => Some(t.before),
                    _ => None,
                };
                w.block(b, before);
            }
        }
    }
    w
}

/// Rows, columns and texts of the cells (for formats without a look).
pub fn cells(doc: &Document) -> Vec<(u32, u32, String)> {
    let e = edges(doc);
    let at = |x: f32| {
        (0..e.len())
            .min_by(|a, b| (e[*a] - x).abs().total_cmp(&(e[*b] - x).abs()))
            .unwrap_or(0) as u32
    };
    let mut out = Vec::new();
    let mut row = 0;
    for b in doc
        .pages
        .iter()
        .flat_map(|p| &p.zones)
        .flat_map(|z| &z.columns)
        .flatten()
    {
        match b {
            Block::Para(p) => {
                let t: String = with_mark(p).iter().map(|r| r.text.as_str()).collect();
                out.push((row, 0, t));
                row += 1;
            }
            Block::Table(t) => {
                for c in &t.cells {
                    let v = c.text();
                    if !v.is_empty() {
                        out.push((row + c.at.1 as u32, at(t.xs[c.at.0]), v));
                    }
                }
                row += t.rows.len() as u32;
            }
            _ => {}
        }
    }
    out
}

/// §18.3.1.46: header or footer text with its page numbers.
fn strip(l: &[Block]) -> String {
    let mut out = String::new();
    for b in l {
        let Block::Para(p) = b else { continue };
        out.push_str(match p.align {
            Align::Center => "&C",
            Align::Right => "&R",
            _ => "&L",
        });
        for r in &p.runs {
            match r.style.number {
                1 => out.push_str("&P"),
                2 => out.push_str("&N"),
                _ => out.push_str(&r.text.replace('&', "&&").replace('\t', "&R")),
            }
        }
    }
    if out.chars().count() > 250 {
        String::new()
    } else {
        text(&out)
    }
}

/// Write `doc` as an .xlsx file.
pub fn to_xlsx(doc: &Document) -> Result<Vec<u8>, String> {
    let w = lay(doc);
    let mut b = Builder::new("xl/workbook.xml", "/xl");
    let mut cols = String::new();
    for (k, p) in w.edges.windows(2).enumerate() {
        // §18.3.1.13: widths are in characters of the default font.
        let width = ((p[1] - p[0]) / (0.5 * doc.body.1.clamp(8.0, 14.0))).clamp(0.8, 250.0);
        let _ = write!(
            cols,
            r#"<col min="{n}" max="{n}" width="{width:.2}" customWidth="1"/>"#,
            n = k + 1
        );
    }
    let mut rows = String::new();
    for (k, (h, cells)) in w.rows.iter().enumerate() {
        let mut l = cells.clone();
        l.sort_by_key(|c| c.0);
        let inner: String = l.into_iter().map(|c| c.1).collect();
        let _ = write!(
            rows,
            r#"<row r="{}" ht="{h:.2}" customHeight="1">{inner}</row>"#,
            k + 1
        );
    }
    let merges = if w.merges.is_empty() {
        String::new()
    } else {
        let l: String = w
            .merges
            .iter()
            .map(|m| format!(r#"<mergeCell ref="{m}"/>"#))
            .collect::<Vec<_>>()
            .concat();
        format!(r#"<mergeCells count="{}">{l}</mergeCells>"#, w.merges.len())
    };
    let size = doc.pages.first().map_or((595.0, 842.0), |p| p.size);
    let (short, long) = (size.0.min(size.1), size.0.max(size.1));
    let paper = if (short - 612.0).abs() < 3.0 && (long - 792.0).abs() < 3.0 {
        r#" paperSize="1""#
    } else if (short - 595.0).abs() < 4.0 {
        r#" paperSize="9""#
    } else {
        ""
    };
    let turn = if size.0 > size.1 {
        "landscape"
    } else {
        "portrait"
    };
    let m = doc.margins.map(|v| v / 72.0);
    let page = &doc.pages.get(1).or(doc.pages.first());
    let (head, foot) = page.map_or((String::new(), String::new()), |p| {
        (strip(&p.header), strip(&p.footer))
    });
    let strips = if head.is_empty() && foot.is_empty() {
        String::new()
    } else {
        format!("<headerFooter><oddHeader>{head}</oddHeader><oddFooter>{foot}</oddFooter></headerFooter>")
    };
    let mut rels = Rels::default();
    let drawing = if w.pics.is_empty() {
        String::new()
    } else {
        let id = rels.add("drawing", "../drawings/drawing1.xml", false);
        format!(r#"<drawing r:id="{id}"/>"#)
    };
    let sheet = format!(
        r#"{HEAD}<worksheet xmlns="{NS}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><sheetViews><sheetView showGridLines="0" workbookViewId="0"/></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols>{cols}</cols><sheetData>{rows}</sheetData>{merges}<pageMargins left="{:.3}" right="{:.3}" top="{:.3}" bottom="{:.3}" header="0.3" footer="0.3"/><pageSetup{paper} orientation="{turn}" fitToHeight="0"/>{strips}{drawing}</worksheet>"#,
        m[0], m[2], m[1], m[3]
    );
    b.part(
        "/xl/worksheets/sheet1.xml",
        &format!("{KIND}.worksheet+xml"),
        sheet,
    );
    b.rels("/xl/worksheets", "sheet1.xml", &rels);
    if !w.pics.is_empty() {
        drawings(&mut b, &w.pics);
    }
    let list = |tag: &str, item: &str, l: &[String]| {
        let l2: String = l
            .iter()
            .map(|x| format!("<{item}>{x}</{item}>"))
            .collect::<Vec<_>>()
            .concat();
        format!(r#"<{tag} count="{}">{l2}</{tag}>"#, l.len())
    };
    let formats = if w.formats.0.is_empty() {
        String::new()
    } else {
        let l: String = w
            .formats
            .0
            .iter()
            .enumerate()
            .map(|(k, f)| {
                format!(
                    r#"<numFmt numFmtId="{}" formatCode="{}"/>"#,
                    164 + k,
                    text(f)
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(r#"<numFmts count="{}">{l}</numFmts>"#, w.formats.0.len())
    };
    let styles = format!(
        r#"{HEAD}<styleSheet xmlns="{NS}">{formats}{}{}{}<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{}">{}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
        list("fonts", "font", &w.fonts.0),
        list("fills", "fill", &w.fills.0),
        list("borders", "border", &w.borders.0),
        w.styles.0.len(),
        w.styles.0.concat()
    );
    b.part("/xl/styles.xml", &format!("{KIND}.styles+xml"), styles);
    let si: String = w
        .strings
        .0
        .iter()
        .map(|s| format!("<si>{s}</si>"))
        .collect::<Vec<_>>()
        .concat();
    b.part(
        "/xl/sharedStrings.xml",
        &format!("{KIND}.sharedStrings+xml"),
        format!(
            r#"{HEAD}<sst xmlns="{NS}" uniqueCount="{}">{si}</sst>"#,
            w.strings.0.len()
        ),
    );
    let mut r = Rels::default();
    let id = r.add("worksheet", "worksheets/sheet1.xml", false);
    r.add("styles", "styles.xml", false);
    r.add("sharedStrings", "sharedStrings.xml", false);
    b.part(
        "/xl/workbook.xml",
        &format!("{KIND}.sheet.main+xml"),
        format!(
            r#"{HEAD}<workbook xmlns="{NS}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="{id}"/></sheets></workbook>"#
        ),
    );
    b.rels("/xl", "workbook.xml", &r);
    b.finish()
}

/// §20.5: the pictures, each fixed to the cell it begins in.
fn drawings(b: &mut Builder, l: &[(usize, usize, (f32, f32), Pic)]) {
    let mut rels = Rels::default();
    let mut xml = String::new();
    let emu = |v: f32| (v * 12_700.0).round() as i64;
    for (k, (c, r, off, p)) in l.iter().enumerate() {
        let id = rels.add("image", &format!("../{}", b.picture(p)), false);
        let (x, y) = (emu(p.rect[2] - p.rect[0]), emu(p.rect[3] - p.rect[1]));
        let _ = write!(
            xml,
            r#"<xdr:oneCellAnchor><xdr:from><xdr:col>{c}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx="{x}" cy="{y}"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{n}" name="Picture {n}"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{id}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{x}" cy="{y}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>"#,
            emu(off.0),
            emu(off.1),
            n = k + 2
        );
    }
    b.part(
        "/xl/drawings/drawing1.xml",
        "application/vnd.openxmlformats-officedocument.drawing+xml",
        format!(
            r#"{HEAD}<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{xml}</xdr:wsDr>"#
        ),
    );
    b.rels("/xl/drawings", "drawing1.xml", &rels);
}
