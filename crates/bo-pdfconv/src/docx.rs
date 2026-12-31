//! Word documents (ECMA-376 Part 1 §17, WordprocessingML).
use crate::package::{hex, text, Builder, Rels, HEAD};
use crate::{
    Align, Anchor, Block, Border, Cell, Document, Mark, Para, Pic, Run, Sheet, Style, Table, Turned,
};
use std::fmt::Write as _;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;
const KIND: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
/// Space beside the text of a table cell, in points.
const PAD: f32 = 4.0;

/// Twentieths of a point.
fn tw(v: f32) -> i64 {
    (v * 20.0).round() as i64
}

/// English metric units.
fn emu(v: f32) -> i64 {
    (v * 12_700.0).round() as i64
}

/// A list: the look of its marks and its first number.
#[derive(Debug, PartialEq)]
struct List {
    format: &'static str,
    text: String,
    start: u32,
}

struct Writer<'a> {
    doc: &'a Document,
    pkg: Builder,
    rels: Rels,
    lists: Vec<List>,
    /// List and value of the item before, to go on counting.
    last: Option<(usize, u32)>,
    ids: u32,
    /// The next paragraph starts a page.
    break_page: bool,
    /// Text and pictures fixed to the page, for the next paragraph.
    fixed: String,
}

/// Write `doc` as a .docx file.
pub fn to_docx(doc: &Document) -> Result<Vec<u8>, String> {
    let mut w = Writer {
        doc,
        pkg: Builder::new("word/document.xml", "/word"),
        rels: Rels::default(),
        lists: Vec::new(),
        last: None,
        ids: 0,
        break_page: false,
        fixed: String::new(),
    };
    w.rels.add("styles", "styles.xml", false);
    w.rels.add("settings", "settings.xml", false);
    let body = w.body();
    if !w.lists.is_empty() {
        w.rels.add("numbering", "numbering.xml", false);
        let xml = numbering(&w.lists);
        w.pkg
            .part("/word/numbering.xml", &format!("{KIND}.numbering+xml"), xml);
    }
    let xml = format!("{HEAD}<w:document {NS}><w:body>{body}</w:body></w:document>");
    w.pkg.part(
        "/word/document.xml",
        &format!("{KIND}.document.main+xml"),
        xml,
    );
    w.pkg.part(
        "/word/styles.xml",
        &format!("{KIND}.styles+xml"),
        styles(doc),
    );
    let even = if evens(doc) {
        "<w:evenAndOddHeaders/>"
    } else {
        ""
    };
    let settings = format!(
        r#"{HEAD}<w:settings {NS}><w:zoom w:percent="100"/>{even}<w:defaultTabStop w:val="720"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
    );
    w.pkg.part(
        "/word/settings.xml",
        &format!("{KIND}.settings+xml"),
        settings,
    );
    let rels = std::mem::take(&mut w.rels);
    w.pkg.rels("/word", "document.xml", &rels);
    w.pkg.finish()
}

/// §17.7: the text of the document as the default, headings only as levels (their look is on
/// the runs, as it was on the page).
fn styles(doc: &Document) -> String {
    let (f, s) = (
        text(&doc.body.0),
        (doc.body.1 * 2.0).round().max(2.0) as i64,
    );
    let lang = if doc.comma { "vi-VN" } else { "en-US" };
    let mut head = String::new();
    for k in 1..=6 {
        let _ = write!(
            head,
            r#"<w:style w:type="paragraph" w:styleId="Heading{k}"><w:name w:val="heading {k}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="9"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="{}"/></w:pPr></w:style>"#,
            k - 1
        );
    }
    format!(
        r#"{HEAD}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/><w:sz w:val="{s}"/><w:szCs w:val="{s}"/><w:lang w:val="{lang}"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>{head}<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="34"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#
    )
}

/// §17.9: one abstract and one real list each.
fn numbering(l: &[List]) -> String {
    let mut a = String::new();
    let mut n = String::new();
    for (k, l) in l.iter().enumerate() {
        let _ = write!(
            a,
            r#"<w:abstractNum w:abstractNumId="{k}"><w:multiLevelType w:val="singleLevel"/><w:lvl w:ilvl="0"><w:start w:val="{}"/><w:numFmt w:val="{}"/><w:lvlText w:val="{}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#,
            l.start,
            l.format,
            text(&l.text)
        );
        let _ = write!(
            n,
            r#"<w:num w:numId="{}"><w:abstractNumId w:val="{k}"/></w:num>"#,
            k + 1
        );
    }
    format!("{HEAD}<w:numbering {NS}>{a}{n}</w:numbering>")
}

/// Text of header or footer blocks without its numbers, to compare pages.
fn sketch(l: &[Block]) -> String {
    let mut out = String::new();
    for b in l {
        match b {
            Block::Para(p) => {
                for r in &p.runs {
                    if r.style.number == 0 {
                        out.push_str(&r.text);
                    } else {
                        out.push('#');
                    }
                }
                out.push('\n');
            }
            Block::Pic(_) => out.push_str("[pic]"),
            Block::Rule(..) => out.push_str("[rule]"),
            Block::Table(_) => out.push_str("[table]"),
        }
    }
    out
}

fn marks_of(p: &Sheet) -> (String, String) {
    (sketch(&p.header), sketch(&p.footer))
}

/// Even pages have other headers than odd ones.
fn evens(d: &Document) -> bool {
    let p = &d.pages;
    p.len() > 3 && marks_of(&p[1]) != marks_of(&p[2]) && marks_of(&p[1]) == marks_of(&p[3])
}

impl Writer<'_> {
    fn id(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }

    fn body(&mut self) -> String {
        let doc = self.doc;
        let mut out = String::new();
        let mut sections = 0;
        // Properties of the section being filled: page, columns.
        let mut open: Option<Section> = None;
        for (k, p) in doc.pages.iter().enumerate() {
            let other = open.as_ref().is_some_and(|o| {
                let a = doc.pages[o.0].size;
                (a.0 - p.size.0).abs() > 2.0 || (a.1 - p.size.1).abs() > 2.0
            });
            self.behind(p);
            self.break_page |= p.new_page && k > 0;
            let empty = p.zones.is_empty() && (p.new_page || !self.fixed.is_empty());
            let blank = [crate::Zone {
                edges: vec![(doc.margins[0], p.size.0 - doc.margins[2])],
                columns: vec![Vec::new()],
            }];
            let zones: &[crate::Zone] = if empty { &blank } else { &p.zones };
            for (z, zone) in zones.iter().enumerate() {
                let turn = other && z == 0;
                let new = open.as_ref().is_none_or(|o| {
                    turn || o.1.len() != zone.edges.len()
                        || zone.edges.len() > 1
                            && o.1
                                .iter()
                                .zip(&zone.edges)
                                .any(|(a, b)| (a.0 - b.0).abs() + (a.1 - b.1).abs() > 12.0)
                });
                if new {
                    if let Some(o) = open.take() {
                        let s = self.section(&o, sections);
                        sections += 1;
                        let _ = write!(
                            out,
                            r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/>{s}</w:pPr></w:p>"#
                        );
                    }
                    let how = if turn || self.break_page && sections > 0 {
                        self.break_page = false;
                        "nextPage"
                    } else {
                        "continuous"
                    };
                    open = Some((k, zone.edges.clone(), how));
                }
                for (c, (col, e)) in zone.columns.iter().zip(&zone.edges).enumerate() {
                    if c > 0 && jumps(p, zone, c - 1) {
                        out.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/></w:pPr><w:r><w:br w:type="column"/></w:r></w:p>"#);
                    }
                    out.push_str(&self.blocks(col, e.0, e.1, false));
                    if col.is_empty() && empty {
                        out.push_str(&self.empty());
                    }
                }
            }
        }
        if !self.fixed.is_empty() || out.is_empty() || out.ends_with("</w:tbl>") {
            out.push_str(&self.empty());
        }
        let o = open.unwrap_or((0, vec![(doc.margins[0], 500.0)], "continuous"));
        out.push_str(&self.section(&o, sections));
        out
    }

    /// An empty line that takes no room.
    fn empty(&mut self) -> String {
        let extra = std::mem::take(&mut self.fixed);
        let new = self.page_break();
        format!(
            r#"<w:p><w:pPr>{new}<w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/></w:pPr>{extra}</w:p>"#
        )
    }

    fn page_break(&mut self) -> &'static str {
        if std::mem::take(&mut self.break_page) {
            "<w:pageBreakBefore/>"
        } else {
            ""
        }
    }

    /// §17.6.17: size, margins, columns, headers and footers of a section.
    fn section(&mut self, o: &(usize, Vec<(f32, f32)>, &str), nth: usize) -> String {
        let doc = self.doc;
        let p = &doc.pages[o.0];
        let m = doc.margins;
        let mut refs = String::new();
        let mut first = "";
        if nth == 0 {
            let l = &doc.pages;
            let mut pages = vec![("default", l.len().saturating_sub(1).min(2))];
            if evens(doc) {
                pages.push(("even", 1));
            }
            let usual = marks_of(&l[pages[0].1]);
            if l.len() > 1 && marks_of(&l[0]) != usual {
                pages.push(("first", 0));
                first = "<w:titlePg/>";
            }
            for top in [true, false] {
                for (kind, k) in &pages {
                    let b = if top { &l[*k].header } else { &l[*k].footer };
                    if !b.is_empty() || pages.len() > 1 {
                        let id = self.strip(b, top, kind);
                        let what = if top { "header" } else { "footer" };
                        let _ = write!(refs, r#"<w:{what}Reference w:type="{kind}" r:id="{id}"/>"#);
                    }
                }
            }
        }
        let size = |v: f32| tw(v).clamp(200, 31_680);
        let turn = if p.size.0 > p.size.1 {
            r#" w:orient="landscape""#
        } else {
            ""
        };
        let edge = |v: Option<f32>, d: f32| tw(v.unwrap_or(d).clamp(8.0, d.max(8.0)));
        let top = p.header.iter().map(|b| box_of(b)[1]).reduce(f32::min);
        let foot = p
            .footer
            .iter()
            .map(|b| p.size.1 - box_of(b)[3])
            .reduce(f32::min);
        let number = if nth == 0 && doc.first_number != 1 {
            format!(r#"<w:pgNumType w:start="{}"/>"#, doc.first_number)
        } else {
            String::new()
        };
        let cols = if o.1.len() > 1 {
            let l: String =
                o.1.iter()
                    .enumerate()
                    .map(|(k, c)| {
                        let gap = o.1.get(k + 1).map_or(0.0, |n| (n.0 - c.1).max(0.0));
                        format!(r#"<w:col w:w="{}" w:space="{}"/>"#, tw(c.1 - c.0), tw(gap))
                    })
                    .collect::<Vec<_>>()
                    .concat();
            format!(
                r#"<w:cols w:num="{}" w:equalWidth="0">{l}</w:cols>"#,
                o.1.len()
            )
        } else {
            r#"<w:cols w:space="720"/>"#.to_owned()
        };
        // Room below: the text may turn out a little longer than on the page.
        let low = (m[3] - 6.0).max(12.0);
        let (l, r) = if o.1.len() == 1 {
            (o.1[0].0, p.size.0 - o.1[0].1)
        } else {
            (m[0], m[2])
        };
        format!(
            r#"<w:sectPr>{refs}<w:type w:val="{}"/><w:pgSz w:w="{}" w:h="{}"{turn}/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/>{number}{cols}{first}</w:sectPr>"#,
            o.2,
            size(p.size.0),
            size(p.size.1),
            tw(m[1]),
            tw(r.max(0.0)),
            tw(low),
            tw(l.max(0.0)),
            edge(top, m[1] - 4.0),
            edge(foot, low - 4.0),
        )
    }

    /// A header or footer part; gives its relation id.
    fn strip(&mut self, l: &[Block], top: bool, kind: &str) -> String {
        let what = if top { "header" } else { "footer" };
        let file = format!("{what}_{kind}.xml");
        let outer = std::mem::take(&mut self.rels);
        let (x0, x1) = (
            self.doc.margins[0],
            self.doc.pages[0].size.0 - self.doc.margins[2],
        );
        let mut xml = self.blocks(l, x0, x1, false);
        if !xml.ends_with("</w:p>") {
            xml.push_str("<w:p/>");
        }
        let tag = if top { "w:hdr" } else { "w:ftr" };
        self.pkg.part(
            &format!("/word/{file}"),
            &format!("{KIND}.{what}+xml"),
            format!("{HEAD}<{tag} {NS}>{xml}</{tag}>"),
        );
        let own = std::mem::replace(&mut self.rels, outer);
        self.pkg.rels("/word", &file, &own);
        self.rels.add(what, &file, false)
    }

    fn blocks(&mut self, l: &[Block], x0: f32, x1: f32, cell: bool) -> String {
        let mut out = String::new();
        let mut low: Option<f32> = None;
        for (k, b) in l.iter().enumerate() {
            match b {
                Block::Para(p) => {
                    out.push_str(&self.para(p, cell && k == 0));
                }
                Block::Table(t) => {
                    // Two tables would grow together, and space above needs a line.
                    let tight = out.ends_with("</w:tbl>");
                    if t.before > 3.0 || tight || self.break_page || !self.fixed.is_empty() {
                        let extra = std::mem::take(&mut self.fixed);
                        let new = self.page_break();
                        let _ = write!(
                            out,
                            r#"<w:p><w:pPr>{new}<w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr>{extra}</w:p>"#,
                            tw(t.before).clamp(20, 1500)
                        );
                    }
                    out.push_str(&self.table(t, x0));
                }
                Block::Pic(p) => {
                    let space = low.map_or(0.0, |y| (p.rect[1] - y).clamp(0.0, 200.0));
                    let mid = f32::midpoint(p.rect[0], p.rect[2]);
                    let centre = (mid - f32::midpoint(x0, x1)).abs() < 6.0;
                    let place = if centre {
                        r#"<w:jc w:val="center"/>"#.to_owned()
                    } else {
                        format!(r#"<w:ind w:left="{}"/>"#, tw((p.rect[0] - x0).max(0.0)))
                    };
                    let extra = std::mem::take(&mut self.fixed);
                    let new = self.page_break();
                    let pic = self.picture(p, x1 - x0);
                    let _ = write!(
                        out,
                        r#"<w:p><w:pPr>{new}<w:spacing w:before="{}" w:after="0"/>{place}</w:pPr>{extra}<w:r>{pic}</w:r></w:p>"#,
                        tw(space)
                    );
                }
                Block::Rule(r, b) => {
                    let new = self.page_break();
                    let _ = write!(
                        out,
                        r#"<w:p><w:pPr>{new}<w:pBdr><w:bottom {} w:space="1"/></w:pBdr><w:spacing w:before="0" w:after="0" w:line="60" w:lineRule="exact"/><w:ind w:left="{}" w:right="{}"/></w:pPr></w:p>"#,
                        line(*b),
                        tw((r[0] - x0).max(0.0)),
                        tw((x1 - r[2]).max(0.0))
                    );
                }
            }
            low = Some(box_of(b)[3]);
        }
        if cell && !out.ends_with("</w:p>") {
            out.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="120" w:lineRule="exact"/></w:pPr></w:p>"#);
        }
        out
    }

    /// The list of a mark; an item after `last` goes on in its list.
    fn list(&mut self, m: &Mark) -> usize {
        match m {
            Mark::Bullet(c) => {
                let l = List {
                    format: "bullet",
                    text: c.to_string(),
                    start: 1,
                };
                self.last = None;
                self.lists.iter().position(|o| *o == l).unwrap_or_else(|| {
                    self.lists.push(l);
                    self.lists.len() - 1
                })
            }
            Mark::Number {
                value,
                format,
                after,
            } => {
                let text = format!("%1{after}");
                let on = self.last.filter(|(k, v)| {
                    v + 1 == *value
                        && self.lists[*k].format == *format
                        && self.lists[*k].text == text
                });
                let k = on.map_or(self.lists.len(), |o| o.0);
                if k == self.lists.len() {
                    self.lists.push(List {
                        format,
                        text,
                        start: *value,
                    });
                }
                self.last = Some((k, *value));
                k
            }
        }
    }

    /// §17.3.1. In a cell the indents are measured from its edges, which have their own space.
    fn para(&mut self, p: &Para, first_in_cell: bool) -> String {
        let mut out = String::from("<w:p><w:pPr>");
        if p.heading > 0 {
            let _ = write!(out, r#"<w:pStyle w:val="Heading{}"/>"#, p.heading.min(6));
        } else if p.mark.is_some() {
            out.push_str(r#"<w:pStyle w:val="ListParagraph"/>"#);
        }
        let extra = std::mem::take(&mut self.fixed);
        out.push_str(self.page_break());
        if let Some(m) = &p.mark {
            let k = self.list(m);
            let _ = write!(
                out,
                r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{}"/></w:numPr>"#,
                k + 1
            );
        }
        if !p.tabs.is_empty() {
            out.push_str("<w:tabs>");
            let mut l = p.tabs.clone();
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            l.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
            for (x, end) in l {
                let _ = write!(
                    out,
                    r#"<w:tab w:val="{}" w:pos="{}"/>"#,
                    if end { "right" } else { "left" },
                    tw(x)
                );
            }
            out.push_str("</w:tabs>");
        }
        let family = p.runs.first().map_or("", |r| r.style.family.as_str());
        let natural = crate::fonts::line_height(family) * p.size.max(1.0);
        let times = (p.pitch / natural * 240.0).round().clamp(150.0, 900.0) as i64;
        // Lines of nearly single spacing are single.
        let times = if (times - 240).abs() < 6 { 240 } else { times };
        let before = if first_in_cell {
            0
        } else {
            tw(p.before.min(400.0))
        };
        let _ = write!(
            out,
            r#"<w:spacing w:before="{before}" w:after="0" w:line="{times}" w:lineRule="auto"/>"#
        );
        let left = tw(p.indent.0);
        let right = tw(p.indent.1);
        let first = tw(p.first);
        if left != 0 || right != 0 || first != 0 || p.mark.is_some() {
            let f = if first < 0 {
                format!(r#" w:hanging="{}""#, -first)
            } else {
                format!(r#" w:firstLine="{first}""#)
            };
            let _ = write!(out, r#"<w:ind w:left="{left}" w:right="{right}"{f}/>"#);
        }
        let jc = match p.align {
            Align::Left => "",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "both",
        };
        if !jc.is_empty() {
            let _ = write!(out, r#"<w:jc w:val="{jc}"/>"#);
        }
        out.push_str("</w:pPr>");
        out.push_str(&extra);
        out.push_str(&self.runs(&p.runs));
        out.push_str("</w:p>");
        out
    }

    fn runs(&mut self, l: &[Run]) -> String {
        let mut out = String::new();
        let mut k = 0;
        while k < l.len() {
            // Runs with one web address are one link (§17.16.22).
            let link = &l[k].style.link;
            let n = l[k..].iter().take_while(|r| r.style.link == *link).count();
            let mut inner = String::new();
            for r in &l[k..k + n] {
                inner.push_str(&self.run(r));
            }
            match link {
                Some(u) => {
                    let id = self.rels.add("hyperlink", u, true);
                    let _ = write!(
                        out,
                        r#"<w:hyperlink r:id="{id}" w:history="1">{inner}</w:hyperlink>"#
                    );
                }
                None => out.push_str(&inner),
            }
            k += n;
        }
        out
    }

    fn run(&mut self, r: &Run) -> String {
        let pr = self.look(&r.style);
        if r.style.number > 0 {
            // §17.16.5: PAGE and NUMPAGES.
            let what = if r.style.number == 1 {
                "PAGE"
            } else {
                "NUMPAGES"
            };
            return format!(
                r#"<w:fldSimple w:instr=" {what} "><w:r>{pr}<w:t>{}</w:t></w:r></w:fldSimple>"#,
                text(&r.text)
            );
        }
        let mut inner = String::new();
        for (k, t) in r.text.split('\t').enumerate() {
            if k > 0 {
                inner.push_str("<w:tab/>");
            }
            if !t.is_empty() {
                let _ = write!(inner, r#"<w:t xml:space="preserve">{}</w:t>"#, text(t));
            }
        }
        let run = format!("<w:r>{pr}{inner}</w:r>");
        let Some(name) = &r.style.field else {
            return run;
        };
        // §17.5.2: a form field stays a place to fill in.
        let id = self.id();
        let empty = r.text.trim().is_empty();
        let hint = if empty { "<w:showingPlcHdr/>" } else { "" };
        let name = text(name);
        format!(
            r#"<w:sdt><w:sdtPr><w:alias w:val="{name}"/><w:tag w:val="{name}"/><w:id w:val="{}"/>{hint}<w:text/></w:sdtPr><w:sdtContent>{run}</w:sdtContent></w:sdt>"#,
            70_000 + id
        )
    }

    /// §17.3.2: only what differs from the document's own text.
    fn look(&self, s: &Style) -> String {
        let mut o = String::new();
        if s.family != self.doc.body.0 && !s.family.is_empty() {
            let f = text(&s.family);
            let _ = write!(
                o,
                r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/>"#
            );
        }
        if s.bold {
            o.push_str("<w:b/><w:bCs/>");
        }
        if s.italic {
            o.push_str("<w:i/><w:iCs/>");
        }
        if s.strike {
            o.push_str("<w:strike/>");
        }
        if s.color != [0; 3] {
            let _ = write!(o, r#"<w:color w:val="{}"/>"#, hex(s.color));
        }
        if (s.size - self.doc.body.1).abs() > 0.2 && s.size > 0.0 {
            let z = (s.size * 2.0).round().clamp(2.0, 3276.0) as i64;
            let _ = write!(o, r#"<w:sz w:val="{z}"/><w:szCs w:val="{z}"/>"#);
        }
        if s.underline {
            o.push_str(r#"<w:u w:val="single"/>"#);
        }
        if let Some(b) = s.frame {
            // §17.3.2.4
            let _ = write!(o, r#"<w:bdr {} w:space="0"/>"#, line(b));
        }
        match s.script {
            1 => o.push_str(r#"<w:vertAlign w:val="superscript"/>"#),
            -1 => o.push_str(r#"<w:vertAlign w:val="subscript"/>"#),
            _ => {}
        }
        if o.is_empty() {
            o
        } else {
            format!("<w:rPr>{o}</w:rPr>")
        }
    }

    /// §17.4: fixed column widths, merged cells, borders and shading.
    fn table(&mut self, t: &Table, x0: f32) -> String {
        let cols = t.xs.len() - 1;
        let grid: Vec<i64> = t.xs.windows(2).map(|w| tw(w[1] - w[0]).max(20)).collect();
        let mut out = format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="{}" w:type="dxa"/><w:tblInd w:w="{}" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="{pad}" w:type="dxa"/><w:right w:w="{pad}" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#,
            grid.iter().sum::<i64>(),
            tw(t.xs[0] - x0),
            pad = if t.cells.iter().any(|c| c.borders[0].is_some()) {
                tw(PAD)
            } else {
                0
            },
        );
        for g in &grid {
            let _ = write!(out, r#"<w:gridCol w:w="{g}"/>"#);
        }
        out.push_str("</w:tblGrid>");
        let ruled = t.cells.iter().any(|c| c.borders[0].is_some());
        // Which cell covers each place.
        let mut over: Vec<Option<usize>> = vec![None; cols * t.rows.len()];
        for (k, c) in t.cells.iter().enumerate() {
            for r in c.at.1..(c.at.1 + c.span.1).min(t.rows.len()) {
                for x in c.at.0..(c.at.0 + c.span.0).min(cols) {
                    over[r * cols + x] = Some(k);
                }
            }
        }
        for (r, h) in t.rows.iter().enumerate() {
            out.push_str("<w:tr><w:trPr><w:cantSplit/>");
            if !t.plain {
                let _ = write!(
                    out,
                    r#"<w:trHeight w:val="{}" w:hRule="atLeast"/>"#,
                    tw(*h).clamp(1, 20_000)
                );
            }
            if r < t.head {
                out.push_str("<w:tblHeader/>");
            }
            out.push_str("</w:trPr>");
            let mut c = 0;
            while c < cols {
                let Some(k) = over[r * cols + c] else {
                    let _ = write!(
                        out,
                        r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr><w:p/></w:tc>"#,
                        grid[c]
                    );
                    c += 1;
                    continue;
                };
                let cell = &t.cells[k];
                let n = cell.span.0.max(1).min(cols - c);
                let w: i64 = grid[c..c + n].iter().sum();
                out.push_str(&self.cell(t, cell, r, w, n, ruled));
                c += n;
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
        out
    }

    fn cell(&mut self, t: &Table, c: &Cell, row: usize, w: i64, n: usize, ruled: bool) -> String {
        let mut pr = format!(r#"<w:tcW w:w="{w}" w:type="dxa"/>"#);
        if n > 1 {
            let _ = write!(pr, r#"<w:gridSpan w:val="{n}"/>"#);
        }
        let start = row == c.at.1;
        if c.span.1 > 1 {
            pr.push_str(if start {
                r#"<w:vMerge w:val="restart"/>"#
            } else {
                "<w:vMerge/>"
            });
        }
        if c.borders.iter().any(Option::is_some) {
            pr.push_str("<w:tcBorders>");
            for (name, k) in [("top", 1), ("left", 0), ("bottom", 3), ("right", 2)] {
                if let Some(b) = c.borders[k] {
                    if b.color == [255; 3] {
                        continue;
                    }
                    let _ = write!(pr, r#"<w:{name} {} w:space="0"/>"#, line(b));
                }
            }
            pr.push_str("</w:tcBorders>");
        }
        if let Some(f) = c.fill {
            let _ = write!(
                pr,
                r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#,
                hex(f)
            );
        }
        match c.anchor {
            Anchor::Top => {}
            Anchor::Middle => pr.push_str(r#"<w:vAlign w:val="center"/>"#),
            Anchor::Bottom => pr.push_str(r#"<w:vAlign w:val="bottom"/>"#),
        }
        let pr = pr.replace("<w:tcBorders></w:tcBorders>", "");
        let inner = if start {
            let end = (c.at.0 + c.span.0).min(t.xs.len() - 1);
            let mut l = c.blocks.clone();
            if ruled {
                for b in &mut l {
                    if let Block::Para(p) = b {
                        p.indent.0 = drop_pad(p.indent.0);
                        p.indent.1 = if p.align == Align::Right {
                            drop_pad(p.indent.1)
                        } else {
                            0.0
                        };
                    }
                }
            } else {
                for b in &mut l {
                    if let Block::Para(p) = b {
                        if p.align == Align::Left {
                            p.indent.1 = 0.0;
                        }
                    }
                }
            }
            self.blocks(&l, t.xs[c.at.0], t.xs[end], true)
        } else {
            "<w:p/>".to_owned()
        };
        format!("<w:tc><w:tcPr>{pr}</w:tcPr>{inner}</w:tc>")
    }

    /// §20.4.2.8: a picture in the line, no wider than its column.
    fn picture(&mut self, p: &Pic, room: f32) -> String {
        let (w, h) = (p.rect[2] - p.rect[0], p.rect[3] - p.rect[1]);
        let k = if w > room && room > 10.0 {
            room / w
        } else {
            1.0
        };
        let file = self.pkg.picture(p);
        let rid = self.rels.add("image", &file, false);
        let id = self.id();
        format!(
            r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{x}" cy="{y}"/><wp:docPr id="{id}" name="Picture {id}"/>{}</wp:inline></w:drawing>"#,
            graphic(&rid, id, emu(w * k), emu(h * k)),
            x = emu(w * k),
            y = emu(h * k),
        )
    }

    /// Colour and drawings behind the text of a page and its text on the side, fixed to it.
    fn behind(&mut self, p: &Sheet) {
        let mut out = String::new();
        if let Some(c) = p.ground {
            let id = self.id();
            out.push_str(&fixed(
                [0.0, 0.0, p.size.0, p.size.1],
                id,
                true,
                &shape(p.size.0, p.size.1, Some(c), ""),
            ));
        }
        for b in &p.behind {
            let file = self.pkg.picture(b);
            let rid = self.rels.add("image", &file, false);
            let id = self.id();
            let (w, h) = (b.rect[2] - b.rect[0], b.rect[3] - b.rect[1]);
            out.push_str(&fixed(b.rect, id, true, &graphic(&rid, id, emu(w), emu(h))));
        }
        for t in &p.turned {
            let id = self.id();
            out.push_str(&self.turned(t, id));
        }
        self.fixed.push_str(&out);
    }

    fn turned(&mut self, t: &Turned, id: u32) -> String {
        let r = [
            t.rect[0] - 1.0,
            t.rect[1] - 4.0,
            t.rect[2] + 3.0,
            t.rect[3] + 4.0,
        ];
        let run = self.run(&t.run);
        let body = format!(
            r#"<wps:txbx><w:txbxContent><w:p><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr>{run}</w:p></w:txbxContent></wps:txbx><wps:bodyPr vert="{}" wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="t"/>"#,
            if t.up { "vert270" } else { "vert" }
        );
        fixed(r, id, false, &shape(r[2] - r[0], r[3] - r[1], None, &body))
    }
}

/// Indent without the space the cell has anyway.
fn drop_pad(v: f32) -> f32 {
    if v < PAD + 3.5 {
        0.0
    } else {
        v - PAD
    }
}

fn box_of(b: &Block) -> [f32; 4] {
    match b {
        Block::Para(p) => p.rect,
        Block::Table(t) => t.rect,
        Block::Pic(p) => p.rect,
        Block::Rule(r, _) => *r,
    }
}

/// Attributes of a border line (§17.18.2, eighths of a point).
fn line(b: Border) -> String {
    format!(
        r#"w:val="single" w:sz="{}" w:color="{}""#,
        (b.width * 8.0).round().clamp(2.0, 96.0) as i64,
        hex(b.color)
    )
}

/// §20.2.2.5: the picture itself.
fn graphic(rid: &str, id: u32, w: i64, h: i64) -> String {
    format!(
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Picture {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>"#
    )
}

/// A box, filled or with text ([MS-DOCX] `wps:wsp`).
fn shape(w: f32, h: f32, fill: Option<[u8; 3]>, body: &str) -> String {
    let fill = fill.map_or("<a:noFill/>".to_owned(), |c| {
        format!(
            r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#,
            hex(c)
        )
    });
    let body = if body.is_empty() {
        "<wps:bodyPr/>"
    } else {
        body
    };
    let kind = if body.starts_with("<wps:txbx>") {
        r#"<wps:cNvSpPr txBox="1"/>"#
    } else {
        "<wps:cNvSpPr/>"
    };
    format!(
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp>{kind}<wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}<a:ln><a:noFill/></a:ln></wps:spPr>{body}</wps:wsp></a:graphicData></a:graphic>"#,
        emu(w),
        emu(h)
    )
}

/// §20.4.2.3: something at a place of the page, behind or in front of the text.
fn fixed(r: [f32; 4], id: u32, behind: bool, graphic: &str) -> String {
    let b = u8::from(behind);
    let run = format!(
        r#"<w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{id}" behindDoc="{b}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{}" cy="{}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="Object {id}"/><wp:cNvGraphicFramePr/>{graphic}</wp:anchor></w:drawing>"#,
        emu(r[0]),
        emu(r[1]),
        emu(r[2] - r[0]),
        emu(r[3] - r[1]),
    );
    if graphic.contains("<wps:wsp>") {
        // Programs before 2010 leave it out.
        format!(
            r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps">{run}</mc:Choice><mc:Fallback/></mc:AlternateContent></w:r>"#
        )
    } else {
        format!("<w:r>{run}</w:r>")
    }
}

/// Whether the text would not go to the next column by itself: this one ends early.
fn jumps(p: &Sheet, zone: &crate::Zone, c: usize) -> bool {
    let low = |c: &Vec<Block>| {
        c.iter()
            .map(|b| match b {
                Block::Para(p) => p.rect[3],
                Block::Table(t) => t.rect[3],
                Block::Pic(p) => p.rect[3],
                Block::Rule(r, _) => r[3],
            })
            .fold(0.0, f32::max)
    };
    let most = zone.columns.iter().map(low).fold(0.0, f32::max);
    let end = low(&zone.columns[c]);
    end > 0.0 && end < most.max(0.6 * p.size.1) - 60.0
}

/// A section being filled: its first page, the edges of its columns, how it begins.
type Section = (usize, Vec<(f32, f32)>, &'static str);
