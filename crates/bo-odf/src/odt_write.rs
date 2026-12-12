//! `.odt` writer from [`bo_model::Document`].

use crate::dom::escape;
use crate::package::{meta_xml, OdfPackage};
use crate::units::{fmt_num, fmt_pt};
use crate::{Result, MIME_ODT};
use bo_model::{
    Alignment, Block, Border, Borders, Document, LineSpacing, PageSetup, ParaProps, RunContent,
    RunProps, Table, Underline,
};
use std::collections::HashMap;

/// Namespace declarations shared by the XML streams we write.
pub(crate) const XMLNS: &str = concat!(
    r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
    r#"xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" "#,
    r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" "#,
    r#"xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" "#,
    r#"xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" "#,
    r#"xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" "#,
    r#"xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" "#,
    r#"office:version="1.3""#
);

/// Attributes of `style:paragraph-properties` (ODF 1.3 Part 3, §17.6).
fn para_attrs(p: &ParaProps) -> String {
    let mut a = String::new();
    if let Some(al) = p.align {
        // §20.216 fo:text-align
        let v = match al {
            Alignment::Left => "start",
            Alignment::Center => "center",
            Alignment::Right => "end",
            Alignment::Justify | Alignment::Distribute => "justify",
        };
        a.push_str(&format!(r#" fo:text-align="{v}""#));
    }
    let mut len = |name: &str, v: Option<bo_model::Twips>| {
        if let Some(t) = v {
            a.push_str(&format!(r#" {name}="{}""#, fmt_pt(t)));
        }
    };
    len("fo:margin-left", p.indent_left);
    len("fo:margin-right", p.indent_right);
    len("fo:text-indent", p.indent_first_line);
    len("fo:margin-top", p.space_before);
    len("fo:margin-bottom", p.space_after);
    match p.line_spacing {
        // §20.204 fo:line-height (percentage of single spacing)
        Some(LineSpacing::Auto(n)) => a.push_str(&format!(
            r#" fo:line-height="{}%""#,
            fmt_num(f64::from(n) / 2.4, 4)
        )),
        Some(LineSpacing::Exact(t)) => a.push_str(&format!(r#" fo:line-height="{}""#, fmt_pt(t))),
        // §20.317 style:line-height-at-least
        Some(LineSpacing::AtLeast(t)) => {
            a.push_str(&format!(r#" style:line-height-at-least="{}""#, fmt_pt(t)));
        }
        None => {}
    }
    if let Some(b) = p.page_break_before {
        // §20.186 fo:break-before
        a.push_str(if b {
            r#" fo:break-before="page""#
        } else {
            r#" fo:break-before="auto""#
        });
    }
    a
}

/// Attributes of `style:text-properties` (ODF 1.3 Part 3, §17.10).
fn text_attrs(r: &RunProps) -> String {
    let mut a = String::new();
    if let Some(f) = &r.font {
        // §20.282 style:font-name → style:font-face in office:font-face-decls
        a.push_str(&format!(
            r#" style:font-name="{0}" style:font-name-asian="{0}" style:font-name-complex="{0}""#,
            escape(f)
        ));
    }
    if let Some(s) = r.size {
        // §20.187 fo:font-size
        let pt = fmt_num(f64::from(s.0) / 2.0, 1);
        a.push_str(&format!(
            r#" fo:font-size="{pt}pt" style:font-size-asian="{pt}pt" style:font-size-complex="{pt}pt""#
        ));
    }
    if let Some(b) = r.bold {
        // §20.190 fo:font-weight
        let v = if b { "bold" } else { "normal" };
        a.push_str(&format!(
            r#" fo:font-weight="{v}" style:font-weight-asian="{v}" style:font-weight-complex="{v}""#
        ));
    }
    if let Some(i) = r.italic {
        // §20.188 fo:font-style
        let v = if i { "italic" } else { "normal" };
        a.push_str(&format!(
            r#" fo:font-style="{v}" style:font-style-asian="{v}" style:font-style-complex="{v}""#
        ));
    }
    match r.underline {
        // §20.389 / §20.390
        Some(Underline::None) => a.push_str(r#" style:text-underline-style="none""#),
        Some(Underline::Double) => a.push_str(
            r#" style:text-underline-style="solid" style:text-underline-type="double" style:text-underline-width="auto" style:text-underline-color="font-color""#,
        ),
        // Single and other underline kinds are written as a single solid line.
        Some(_) => a.push_str(
            r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#,
        ),
        None => {}
    }
    if let Some(s) = r.strike {
        // §20.375 style:text-line-through-style
        a.push_str(if s {
            r#" style:text-line-through-style="solid" style:text-line-through-type="single""#
        } else {
            r#" style:text-line-through-style="none""#
        });
    }
    if let Some(c) = r.color {
        // §20.180 fo:color
        a.push_str(&format!(
            r##" fo:color="#{:02x}{:02x}{:02x}""##,
            c.r, c.g, c.b
        ));
    }
    a
}

/// `style:page-layout-properties` (§17.2).
fn page_layout(name: &str, p: &PageSetup) -> String {
    let orientation = if p.width > p.height {
        "landscape"
    } else {
        "portrait"
    };
    format!(
        r#"<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{}" fo:page-height="{}" style:print-orientation="{orientation}" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}"/></style:page-layout>"#,
        fmt_pt(p.width),
        fmt_pt(p.height),
        fmt_pt(p.margin_top),
        fmt_pt(p.margin_bottom),
        fmt_pt(p.margin_left),
        fmt_pt(p.margin_right),
    )
}

fn font_decls(fonts: &[String]) -> String {
    let mut s = String::from("<office:font-face-decls>");
    for f in fonts {
        s.push_str(&format!(
            r#"<style:font-face style:name="{0}" svg:font-family="&apos;{0}&apos;"/>"#,
            escape(f)
        ));
    }
    s.push_str("</office:font-face-decls>");
    s
}

/// One inline atom of a paragraph.
enum Atom<'a> {
    Char(char),
    Tab,
    LineBreak,
    Run(&'a RunProps),
}

/// Write a paragraph's runs, encoding white space so that a reader applying
/// the collapsing rules of ODF 1.3 Part 3, §6.1.2 recovers it exactly.
fn write_inline(out: &mut String, runs: &[bo_model::Run], text_styles: &HashMap<RunProps, String>) {
    let mut atoms = Vec::new();
    for r in runs {
        atoms.push(Atom::Run(&r.props));
        for c in &r.content {
            match c {
                RunContent::Text(t) => atoms.extend(t.chars().map(Atom::Char)),
                RunContent::Tab => atoms.push(Atom::Tab),
                RunContent::LineBreak => atoms.push(Atom::LineBreak),
                RunContent::Field { cached, .. } => atoms.extend(cached.chars().map(Atom::Char)),
                // Breaks are paragraph-level; other objects are not written to ODT in this version.
                _ => {}
            }
        }
    }
    let last_char = atoms
        .iter()
        .rposition(|a| !matches!(a, Atom::Run(_)))
        .unwrap_or(0);
    let mut ws = true; // collapse state: at paragraph start
    let mut spaces = 0usize; // pending <text:s/>
    let mut open_span = false;
    let flush = |out: &mut String, spaces: &mut usize| {
        if *spaces == 1 {
            out.push_str("<text:s/>");
        } else if *spaces > 1 {
            out.push_str(&format!(r#"<text:s text:c="{spaces}"/>"#));
        }
        *spaces = 0;
    };
    for (i, a) in atoms.iter().enumerate() {
        match a {
            Atom::Run(props) => {
                flush(out, &mut spaces);
                if open_span {
                    out.push_str("</text:span>");
                    open_span = false;
                }
                if let Some(name) = text_styles.get(*props) {
                    out.push_str(&format!(r#"<text:span text:style-name="{name}">"#));
                    open_span = true;
                }
            }
            Atom::Char(' ') => {
                let next_is_space = matches!(atoms.get(i + 1), Some(Atom::Char(' ')));
                if ws || next_is_space || i == last_char {
                    spaces += 1;
                } else {
                    out.push(' ');
                    ws = true;
                }
            }
            Atom::Char(c) => {
                flush(out, &mut spaces);
                if matches!(c, '\t' | '\n' | '\r') {
                    // Other white space would collapse; write it as a space element.
                    out.push_str("<text:s/>");
                } else {
                    out.push_str(&escape(&c.to_string()));
                }
                ws = false;
            }
            Atom::Tab => {
                flush(out, &mut spaces);
                out.push_str("<text:tab/>");
                ws = false;
            }
            Atom::LineBreak => {
                flush(out, &mut spaces);
                out.push_str("<text:line-break/>");
                ws = true;
            }
        }
    }
    flush(out, &mut spaces);
    if open_span {
        out.push_str("</text:span>");
    }
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct ParaKey {
    props: ParaProps,
    master: Option<String>,
    break_after: bool,
}

/// Deepest table nesting written (deeper tables are left out).
const MAX_TABLE_DEPTH: usize = 16;

/// Automatic styles gathered while the body is written.
struct Ctx<'a> {
    doc: &'a Document,
    para_styles: Vec<ParaKey>,
    para_index: HashMap<ParaKey, usize>,
    text_styles: HashMap<RunProps, String>,
    text_order: Vec<RunProps>,
    fonts: Vec<String>,
    /// `style:style` elements of the table, column, row and cell families.
    table_styles: String,
    /// Cell style attributes → style name (shared by equal cells).
    cell_styles: HashMap<String, String>,
    tables: usize,
}

impl Ctx<'_> {
    fn add_font(&mut self, f: Option<&String>) {
        if let Some(f) = f {
            if !self.fonts.contains(f) {
                self.fonts.push(f.clone());
            }
        }
    }

    /// Blocks of a section (`master`: the master page its first block starts) or of a cell.
    fn blocks(&mut self, out: &mut String, blocks: &[Block], master: Option<&str>, depth: usize) {
        for (bi, block) in blocks.iter().enumerate() {
            let master = if bi == 0 {
                master.map(str::to_owned)
            } else {
                None
            };
            match block {
                Block::Paragraph(p) => self.paragraph(out, p, master),
                Block::Table(t) if depth < MAX_TABLE_DEPTH => self.table(out, t, master, depth),
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, out: &mut String, p: &bo_model::Paragraph, master: Option<String>) {
        let key = ParaKey {
            props: p.props.clone(),
            master,
            break_after: p
                .runs
                .iter()
                .any(|r| r.content.iter().any(|c| matches!(c, RunContent::PageBreak))),
        };
        let idx = *self.para_index.entry(key.clone()).or_insert_with(|| {
            self.para_styles.push(key);
            self.para_styles.len() - 1
        });
        for r in &p.runs {
            self.add_font(r.props.font.as_ref());
            if r.props != RunProps::default() && !self.text_styles.contains_key(&r.props) {
                self.text_styles
                    .insert(r.props.clone(), format!("T{}", self.text_order.len() + 1));
                self.text_order.push(r.props.clone());
            }
        }
        out.push_str(&format!(r#"<text:p text:style-name="P{}">"#, idx + 1));
        write_inline(out, &p.runs, &self.text_styles);
        out.push_str("</text:p>");
    }

    /// A table (ODF 1.3 Part 3, §9.1.2 `table:table`): columns from the grid, merged cells as
    /// spans over `table:covered-table-cell`s (§9.1.5), borders resolved from the table.
    fn table(&mut self, out: &mut String, t: &Table, master: Option<String>, depth: usize) {
        self.tables += 1;
        let name = format!("Table{}", self.tables);
        let spans = t.markup_spans();
        let cols = spans
            .iter()
            .filter_map(|r| r.last().map(|(s, k)| s + k))
            .max()
            .unwrap_or(0)
            .max(t.grid.len());
        let tb = table_borders(self.doc, t);

        // §17.15 style:table-properties: width, alignment, master page of a section's first block.
        let width: i32 = t.grid.iter().map(|w| w.0.max(0)).sum();
        let align = match t.props.align {
            Some(Alignment::Center) => "center",
            Some(Alignment::Right) => "right",
            _ => "left",
        };
        let master = master
            .map(|m| format!(r#" style:master-page-name="{m}""#))
            .unwrap_or_default();
        let margin = t
            .props
            .indent
            .filter(|_| align == "left")
            .map(|i| format!(r#" fo:margin-left="{}""#, fmt_pt(i)))
            .unwrap_or_default();
        self.table_styles.push_str(&format!(
            r#"<style:style style:name="{name}" style:family="table"{master}><style:table-properties style:width="{}" table:align="{align}"{margin}/></style:style>"#,
            fmt_pt(bo_model::Twips(width))
        ));
        out.push_str(&format!(
            r#"<table:table table:name="{name}" table:style-name="{name}">"#
        ));
        for (i, w) in t.grid.iter().enumerate() {
            // §17.16 style:table-column-properties
            self.table_styles.push_str(&format!(
                r#"<style:style style:name="{name}.C{0}" style:family="table-column"><style:table-column-properties style:column-width="{1}"/></style:style>"#,
                i + 1,
                fmt_pt(*w)
            ));
            out.push_str(&format!(
                r#"<table:table-column table:style-name="{name}.C{}"/>"#,
                i + 1
            ));
        }

        // Rows each vertically merged range covers (§9.1.4 table:number-rows-spanned).
        let rows_spanned = |r: usize, start: usize| -> usize {
            1 + t.rows[r + 1..]
                .iter()
                .zip(&spans[r + 1..])
                .take_while(|(row, sp)| {
                    sp.iter().position(|&(s, _)| s == start).is_some_and(|ci| {
                        row.cells[ci].props.v_merge == Some(bo_model::VMerge::Continue)
                    })
                })
                .count()
        };
        let header_rows = t.rows.iter().take_while(|r| r.props.header).count();
        for (ri, (row, sp)) in t.rows.iter().zip(&spans).enumerate() {
            if ri == 0 && header_rows > 0 {
                out.push_str("<table:table-header-rows>");
            }
            let mut row_attrs = String::new();
            if let Some((h, rule)) = row.props.height {
                // §20.344 style:min-row-height, §20.346 style:row-height
                let a = match rule {
                    bo_model::HeightRule::AtLeast => "style:min-row-height",
                    bo_model::HeightRule::Exact => "style:row-height",
                };
                row_attrs.push_str(&format!(r#" {a}="{}""#, fmt_pt(h)));
            }
            if row.props.cant_split {
                // §20.200 fo:keep-together
                row_attrs.push_str(r#" fo:keep-together="always""#);
            }
            if row_attrs.is_empty() {
                out.push_str("<table:table-row>");
            } else {
                self.table_styles.push_str(&format!(
                    r#"<style:style style:name="{name}.R{0}" style:family="table-row"><style:table-row-properties{row_attrs}/></style:style>"#,
                    ri + 1
                ));
                out.push_str(&format!(
                    r#"<table:table-row table:style-name="{name}.R{}">"#,
                    ri + 1
                ));
            }
            for (cell, &(start, span)) in row.cells.iter().zip(sp) {
                if cell.props.v_merge == Some(bo_model::VMerge::Continue) {
                    for _ in 0..span {
                        out.push_str("<table:covered-table-cell/>");
                    }
                    continue;
                }
                let down = if cell.props.v_merge == Some(bo_model::VMerge::Restart) {
                    rows_spanned(ri, start)
                } else {
                    1
                };
                let last_row = ri + down == t.rows.len();
                let side = |own: Option<&Border>,
                            outer: bool,
                            edge: Option<&Border>,
                            inside: Option<&Border>| {
                    own.or(if outer { edge } else { inside }).cloned()
                };
                let own = cell.props.borders.as_ref();
                let borders = [
                    side(
                        own.and_then(|b| b.top.as_ref()),
                        ri == 0,
                        tb.top.as_ref(),
                        tb.inside_h.as_ref(),
                    ),
                    side(
                        own.and_then(|b| b.bottom.as_ref()),
                        last_row,
                        tb.bottom.as_ref(),
                        tb.inside_h.as_ref(),
                    ),
                    side(
                        own.and_then(|b| b.left.as_ref()),
                        start == 0,
                        tb.left.as_ref(),
                        tb.inside_v.as_ref(),
                    ),
                    side(
                        own.and_then(|b| b.right.as_ref()),
                        start + span >= cols,
                        tb.right.as_ref(),
                        tb.inside_v.as_ref(),
                    ),
                ];
                let style = self.cell_style(t, cell, &borders);
                out.push_str(&format!(r#"<table:table-cell table:style-name="{style}""#));
                if span > 1 {
                    out.push_str(&format!(r#" table:number-columns-spanned="{span}""#));
                }
                if down > 1 {
                    out.push_str(&format!(r#" table:number-rows-spanned="{down}""#));
                }
                out.push('>');
                self.blocks(out, &cell.blocks, None, depth + 1);
                out.push_str("</table:table-cell>");
                for _ in 1..span {
                    out.push_str("<table:covered-table-cell/>");
                }
            }
            out.push_str("</table:table-row>");
            if ri + 1 == header_rows {
                out.push_str("</table:table-header-rows>");
            }
        }
        out.push_str("</table:table>");
    }

    /// Name of the automatic cell style (§17.18 style:table-cell-properties) of `cell`.
    fn cell_style(
        &mut self,
        t: &Table,
        cell: &bo_model::Cell,
        borders: &[Option<Border>; 4],
    ) -> String {
        let mut a = String::new();
        if let Some(c) = cell.props.shading {
            // §20.175 fo:background-color
            a.push_str(&format!(
                r##" fo:background-color="#{:02x}{:02x}{:02x}""##,
                c.r, c.g, c.b
            ));
        }
        if let Some(v) = cell.props.v_align {
            // §20.386 style:vertical-align
            let v = match v {
                bo_model::CellVAlign::Top => "top",
                bo_model::CellVAlign::Center => "middle",
                bo_model::CellVAlign::Bottom => "bottom",
            };
            a.push_str(&format!(r#" style:vertical-align="{v}""#));
        }
        for (side, b) in ["top", "bottom", "left", "right"].iter().zip(borders) {
            // §20.176 fo:border-*
            a.push_str(&format!(
                r#" fo:border-{side}="{}""#,
                border_value(b.as_ref())
            ));
        }
        // §20.240 fo:padding-*: the table's cell margins (ECMA-376 default 0.08" left and right).
        let (l, r) = t
            .props
            .cell_margin
            .unwrap_or((bo_model::Twips(108), bo_model::Twips(108)));
        let (top, bottom) = t
            .props
            .cell_margin_vertical
            .unwrap_or((bo_model::Twips(0), bo_model::Twips(0)));
        a.push_str(&format!(
            r#" fo:padding-left="{}" fo:padding-right="{}" fo:padding-top="{}" fo:padding-bottom="{}""#,
            fmt_pt(l),
            fmt_pt(r),
            fmt_pt(top),
            fmt_pt(bottom)
        ));
        if let Some(name) = self.cell_styles.get(&a) {
            return name.clone();
        }
        let name = format!("Cell{}", self.cell_styles.len() + 1);
        self.table_styles.push_str(&format!(
            r#"<style:style style:name="{name}" style:family="table-cell"><style:table-cell-properties{a}/></style:style>"#
        ));
        self.cell_styles.insert(a, name.clone());
        name
    }
}

/// `fo:border` value of a border line (§20.176): width, style, colour; `none` when absent.
fn border_value(b: Option<&Border>) -> String {
    let Some(b) = b.filter(|b| b.is_visible()) else {
        return "none".into();
    };
    let style = match b.style.as_str() {
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => "dashed",
        _ => "solid",
    };
    // `auto` (§17.18.2) is drawn black.
    let c = b.color.unwrap_or(bo_model::Color { r: 0, g: 0, b: 0 });
    format!(
        "{}pt {style} #{:02x}{:02x}{:02x}",
        fmt_num(f64::from(b.size) / 8.0, 3),
        c.r,
        c.g,
        c.b
    )
}

/// Borders of `t`: its own, else those of the nearest table style defining some (§17.7.6).
fn table_borders(doc: &Document, t: &Table) -> Borders {
    if let Some(b) = &t.props.borders {
        return b.clone();
    }
    if let Some(id) = &t.props.style {
        for s in doc.styles.chain(id).iter().rev() {
            if let Some(b) = s.tblpr.as_ref().and_then(|p| p.borders.clone()) {
                return b;
            }
        }
    }
    Borders::default()
}

/// Serialize `doc` as an `.odt` package.
pub fn write_odt(doc: &Document) -> Result<Vec<u8>> {
    let mut ctx = Ctx {
        doc,
        para_styles: Vec::new(),
        para_index: HashMap::new(),
        text_styles: HashMap::new(),
        text_order: Vec::new(),
        fonts: Vec::new(),
        table_styles: String::new(),
        cell_styles: HashMap::new(),
        tables: 0,
    };
    ctx.add_font(doc.default_run.font.as_ref());
    let mut body = String::new();
    for (si, section) in doc.sections.iter().enumerate() {
        let master = (si > 0).then(|| format!("Section{}", si + 1));
        ctx.blocks(&mut body, &section.blocks, master.as_deref(), 0);
    }
    let Ctx {
        para_styles,
        text_order,
        fonts,
        table_styles,
        ..
    } = ctx;

    // content.xml (ODF 1.3 Part 3, §3.1.3.2 office:document-content)
    let mut content =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {XMLNS}>");
    content.push_str(&font_decls(&fonts));
    content.push_str("<office:automatic-styles>");
    for (i, k) in para_styles.iter().enumerate() {
        let master = k
            .master
            .as_ref()
            .map(|m| format!(r#" style:master-page-name="{m}""#))
            .unwrap_or_default();
        let mut attrs = para_attrs(&k.props);
        if k.break_after {
            // §20.183 fo:break-after
            attrs.push_str(r#" fo:break-after="page""#);
        }
        content.push_str(&format!(
            r#"<style:style style:name="P{}" style:family="paragraph" style:parent-style-name="Standard"{master}><style:paragraph-properties{attrs}/></style:style>"#,
            i + 1
        ));
    }
    for (i, r) in text_order.iter().enumerate() {
        content.push_str(&format!(
            r#"<style:style style:name="T{}" style:family="text"><style:text-properties{}/></style:style>"#,
            i + 1,
            text_attrs(r)
        ));
    }
    content.push_str(&table_styles);
    content.push_str("</office:automatic-styles><office:body><office:text>");
    content.push_str(&body);
    content.push_str("</office:text></office:body></office:document-content>");

    // styles.xml (§3.1.3.3 office:document-styles)
    let mut styles =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {XMLNS}>");
    styles.push_str(&font_decls(&fonts));
    styles.push_str(&format!(
        r#"<office:styles><style:default-style style:family="paragraph"><style:paragraph-properties{}/><style:text-properties{}/></style:default-style><style:style style:name="Standard" style:family="paragraph" style:class="text"/></office:styles>"#,
        para_attrs(&doc.default_para),
        text_attrs(&doc.default_run)
    ));
    styles.push_str("<office:automatic-styles>");
    let pages: Vec<PageSetup> = if doc.sections.is_empty() {
        vec![PageSetup::default()]
    } else {
        doc.sections.iter().map(|s| s.page).collect()
    };
    for (i, p) in pages.iter().enumerate() {
        styles.push_str(&page_layout(&format!("pm{}", i + 1), p));
    }
    styles.push_str("</office:automatic-styles><office:master-styles>");
    for i in 0..pages.len() {
        let name = if i == 0 {
            "Standard".to_owned()
        } else {
            format!("Section{}", i + 1)
        };
        styles.push_str(&format!(
            r#"<style:master-page style:name="{name}" style:page-layout-name="pm{}"/>"#,
            i + 1
        ));
    }
    styles.push_str("</office:master-styles></office:document-styles>");

    OdfPackage::write(
        MIME_ODT,
        &[
            ("content.xml", "text/xml", content.into_bytes()),
            ("styles.xml", "text/xml", styles.into_bytes()),
            ("meta.xml", "text/xml", meta_xml()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_odt;
    use bo_model::{Color, HalfPoints, Paragraph, Run, Section, Twips};

    fn rp(f: impl FnOnce(&mut RunProps)) -> RunProps {
        let mut r = RunProps::default();
        f(&mut r);
        r
    }

    pub(crate) fn sample() -> Document {
        let para = |props: ParaProps, runs: Vec<Run>| Block::Paragraph(Paragraph::new(props, runs));
        Document {
            default_run: rp(|r| {
                r.font = Some("Times New Roman".into());
                r.size = Some(HalfPoints(26));
            }),
            default_para: ParaProps {
                space_after: Some(Twips(120)),
                ..Default::default()
            },
            sections: vec![
                Section {
                    page: PageSetup::default(),
                    blocks: vec![
                        para(
                            ParaProps {
                                align: Some(Alignment::Center),
                                ..Default::default()
                            },
                            vec![Run::text(
                                "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM",
                                rp(|r| r.bold = Some(true)),
                            )],
                        ),
                        para(
                            ParaProps {
                                align: Some(Alignment::Justify),
                                indent_first_line: Some(Twips(567)),
                                indent_left: Some(Twips(-120)),
                                indent_right: Some(Twips(15)),
                                space_before: Some(Twips(60)),
                                line_spacing: Some(LineSpacing::Auto(360)),
                                ..Default::default()
                            },
                            vec![
                                Run::text("  Đậm ", rp(|r| r.bold = Some(true))),
                                Run::text("nghiêng", rp(|r| r.italic = Some(true))),
                                Run {
                                    props: RunProps::default(),
                                    content: vec![
                                        RunContent::Text(" a  b ".into()),
                                        RunContent::Tab,
                                        RunContent::Text(" c".into()),
                                        RunContent::LineBreak,
                                        RunContent::Text(" d <&> ".into()),
                                    ],
                                },
                                Run::text(
                                    "gạch",
                                    rp(|r| {
                                        r.underline = Some(Underline::Double);
                                        r.strike = Some(true);
                                        r.color = Some(Color {
                                            r: 0xC0,
                                            g: 0,
                                            b: 0x10,
                                        });
                                        r.size = Some(HalfPoints(29));
                                        r.font = Some("Arial".into());
                                    }),
                                ),
                                Run::text("đơn", rp(|r| r.underline = Some(Underline::Single))),
                                Run {
                                    props: RunProps::default(),
                                    content: vec![RunContent::PageBreak],
                                },
                            ],
                        ),
                        para(
                            ParaProps {
                                line_spacing: Some(LineSpacing::Exact(Twips(300))),
                                page_break_before: Some(true),
                                ..Default::default()
                            },
                            vec![Run::text("x", RunProps::default())],
                        ),
                        para(ParaProps::default(), vec![]),
                    ],
                    ..Section::default()
                },
                Section {
                    page: PageSetup {
                        width: Twips(16_838),
                        height: Twips(11_906),
                        ..PageSetup::default()
                    },
                    blocks: vec![para(
                        ParaProps {
                            line_spacing: Some(LineSpacing::AtLeast(Twips(280))),
                            align: Some(Alignment::Right),
                            ..Default::default()
                        },
                        vec![Run::text("Ngang", rp(|r| r.italic = Some(false)))],
                    )],
                    ..Section::default()
                },
            ],
            ..Document::default()
        }
    }

    #[test]
    fn round_trip() {
        let doc = sample();
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back, doc);
    }

    fn black(size: u32) -> bo_model::Border {
        bo_model::Border {
            color: Some(Color { r: 0, g: 0, b: 0 }),
            ..bo_model::Border::single(size)
        }
    }

    fn cell(text: &str, f: impl FnOnce(&mut bo_model::CellProps)) -> bo_model::Cell {
        let mut props = bo_model::CellProps::default();
        f(&mut props);
        bo_model::Cell {
            props,
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                if text.is_empty() {
                    vec![]
                } else {
                    vec![Run::text(text, RunProps::default())]
                },
            ))],
        }
    }

    fn table_doc() -> Document {
        use bo_model::{Border, Borders, CellVAlign, HeightRule, Row, RowProps, Table, VMerge};
        let red = Border {
            color: Some(Color {
                r: 0xC0,
                g: 0,
                b: 0,
            }),
            ..Border::single(12)
        };
        let boxed = Borders {
            top: Some(red.clone()),
            bottom: Some(black(4)),
            left: Some(red.clone()),
            right: Some(red),
            ..Borders::default()
        };
        let inner = Table {
            grid: vec![Twips(1000), Twips(1000)],
            rows: vec![Row {
                props: RowProps::default(),
                cells: vec![cell("x", |_| {}), cell("y", |_| {})],
            }],
            ..Table::default()
        };
        let mut nested = cell("trước", |c| c.grid_span = 2);
        nested.blocks.push(Block::Table(inner));
        nested.blocks.push(Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![],
        )));
        let table = Table {
            props: bo_model::TableProps {
                align: Some(Alignment::Center),
                ..Default::default()
            },
            grid: vec![Twips(2000), Twips(3000), Twips(2500)],
            rows: vec![
                Row {
                    props: RowProps {
                        header: true,
                        ..RowProps::default()
                    },
                    cells: vec![
                        cell("Tiêu đề", |c| {
                            c.grid_span = 2;
                            c.shading = Some(Color {
                                r: 0xDD,
                                g: 0xEE,
                                b: 0xFF,
                            });
                            c.v_align = Some(CellVAlign::Center);
                            c.borders = Some(boxed.clone());
                        }),
                        cell("B", |c| c.v_align = Some(CellVAlign::Bottom)),
                    ],
                },
                Row {
                    props: RowProps {
                        cant_split: true,
                        ..RowProps::default()
                    },
                    cells: vec![
                        cell("Gộp dọc", |c| c.v_merge = Some(VMerge::Restart)),
                        cell("D", |_| {}),
                        cell("", |_| {}),
                    ],
                },
                Row {
                    props: RowProps {
                        height: Some((Twips(400), HeightRule::Exact)),
                        ..RowProps::default()
                    },
                    cells: vec![cell("", |c| c.v_merge = Some(VMerge::Continue)), nested],
                },
            ],
            ..Table::default()
        };
        Document {
            sections: vec![
                Section {
                    blocks: vec![
                        Block::Paragraph(Paragraph::new(
                            ParaProps::default(),
                            vec![Run::text("Bảng:", RunProps::default())],
                        )),
                        Block::Table(table),
                        Block::Paragraph(Paragraph::new(ParaProps::default(), vec![])),
                    ],
                    ..Section::default()
                },
                // A section starting with a table keeps its page.
                Section {
                    page: PageSetup {
                        width: Twips(16_838),
                        height: Twips(11_906),
                        ..PageSetup::default()
                    },
                    blocks: vec![
                        Block::Table(Table {
                            grid: vec![Twips(3000)],
                            rows: vec![Row {
                                props: RowProps::default(),
                                cells: vec![cell("ngang", |_| {})],
                            }],
                            ..Table::default()
                        }),
                        Block::Paragraph(Paragraph::new(ParaProps::default(), vec![])),
                    ],
                    ..Section::default()
                },
            ],
            ..Document::default()
        }
    }

    #[test]
    fn tables_round_trip() {
        let doc = table_doc();
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.sections, doc.sections);
    }

    #[test]
    fn table_style_borders_are_written_on_the_cells() {
        use bo_model::{Borders, Row, RowProps, Style, StyleKind, Table, TableProps};
        let grid = black(4);
        let mut doc = Document::default();
        let mut style = Style::new("TableGrid", "Table Grid", StyleKind::Table);
        style.tblpr = Some(TableProps {
            borders: Some(Borders::all(&grid)),
            ..TableProps::default()
        });
        doc.styles.styles.push(style);
        doc.sections = vec![Section {
            blocks: vec![Block::Table(Table {
                props: TableProps {
                    style: Some("TableGrid".into()),
                    ..TableProps::default()
                },
                grid: vec![Twips(2000), Twips(2000)],
                rows: vec![
                    Row {
                        props: RowProps::default(),
                        cells: vec![cell("a", |_| {}), cell("b", |_| {})],
                    };
                    2
                ],
                ..Table::default()
            })],
            ..Section::default()
        }];
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Table(t)) = back.sections[0].blocks.first() else {
            panic!("table expected");
        };
        for row in &t.rows {
            for c in &row.cells {
                assert_eq!(
                    c.props.borders,
                    Some(Borders {
                        inside_h: None,
                        inside_v: None,
                        ..Borders::all(&grid)
                    })
                );
            }
        }
    }

    #[test]
    fn whitespace_encoding() {
        let mut out = String::new();
        let runs = vec![Run::text("  a  b ", RunProps::default())];
        write_inline(&mut out, &runs, &HashMap::new());
        assert_eq!(out, r#"<text:s text:c="2"/>a <text:s/>b<text:s/>"#);
    }
}
