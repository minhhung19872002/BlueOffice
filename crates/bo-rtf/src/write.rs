//! Document → RTF.

use bo_model::field_marks::{field_steps, mark_of, FieldStep};
use bo_model::slide::XmlElement;
use bo_model::{
    Alignment, Block, Border, Borders, Cell, CellVAlign, Color, Document, HeightRule, Image,
    LineSpacing, NumFormat, NumRef, ParaProps, Paragraph, Row, Run, RunContent, RunProps, TabAlign,
    TabLeader, Table, Twips, Underline, VMerge, VertAlign,
};
use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;

mod comments;
mod math;
mod shapes;

/// A shape of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// The shape with its text, or the picture.
    pub image: Image,
    /// Its left and top in the group, in EMU.
    pub at: (i64, i64),
    /// Names and values of the properties of a shape.
    pub shape: Option<Vec<(&'static str, String)>>,
    /// The shapes of a group in the group.
    pub members: Vec<Member>,
}

/// What content without a form of its own is in RTF.
#[derive(Debug, Clone, PartialEq)]
pub enum Other {
    /// Only text.
    Text(String),
    /// An equation.
    Math {
        /// `m:oMath` or `m:oMathPara` (ECMA-376 Part 1, §22.1.2.77, §22.1.2.78).
        xml: XmlElement,
        /// Its text, for readers that know no equations.
        text: String,
    },
    /// A shape or text box: names and values of its properties, those of drawing objects.
    Shape(Vec<(&'static str, String)>),
    /// A group of shapes, the lowest first.
    Group(Vec<Member>),
    /// An embedded object shown by the picture.
    Object {
        /// The name of its program.
        class: String,
        /// The object with its header.
        data: Vec<u8>,
    },
}

/// Writes `blocks`, whose formatting is direct (no styles), as RTF. `other` says what
/// content without a form here is. The comments are those of `doc`. The mark of the last paragraph comes along when `closed`.
pub fn write(
    doc: &Document,
    blocks: &[Block],
    closed: bool,
    other: &dyn Fn(&RunContent) -> Option<Other>,
) -> Vec<u8> {
    let mut marked = BTreeSet::new();
    if !doc.comments.is_empty() {
        comments::ranged(blocks, &mut marked);
    }
    let mut w = Writer {
        doc,
        other,
        fonts: vec!["Times New Roman".into()],
        colors: Vec::new(),
        lists: Vec::new(),
        steps: VecDeque::new(),
        para: String::new(),
        marked,
        started: BTreeSet::new(),
        in_note: false,
        lead: "",
        shapes: 0,
        out: String::new(),
    };
    w.blocks(blocks, 0, closed);
    let body = std::mem::take(&mut w.out);
    let lists = w.list_tables();
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl");
    for (i, f) in w.fonts.iter().enumerate() {
        let set = if f.eq_ignore_ascii_case("symbol") || f.starts_with("Wingdings") {
            2
        } else {
            0
        };
        let _ = write!(out, "{{\\f{i}\\fnil\\fcharset{set} ");
        escape(&f.replace(';', ""), &mut out);
        out.push_str(";}");
    }
    out.push_str("}{\\colortbl;");
    for c in &w.colors {
        let _ = write!(out, "\\red{}\\green{}\\blue{};", c.r, c.g, c.b);
    }
    out.push('}');
    out.push_str(&lists);
    // Without it a word processor takes footnotes for endnotes and the other way round.
    out.push_str("\\fet2\\ftnbj\\aenddoc\n");
    out.push_str(&body);
    out.push('}');
    out.into_bytes()
}

struct Writer<'a> {
    doc: &'a Document,
    other: &'a dyn Fn(&RunContent) -> Option<Other>,
    fonts: Vec<String>,
    colors: Vec<Color>,
    /// Lists in use (`numId`); `\ls` is the place here, from 1.
    lists: Vec<i32>,
    /// What the field marks to come in this text do.
    steps: VecDeque<FieldStep>,
    /// The properties of the paragraph being written.
    para: String,
    /// Comments with marks of their own in the text.
    marked: BTreeSet<i32>,
    /// Comments whose range has begun.
    started: BTreeSet<i32>,
    /// In a note or a comment.
    in_note: bool,
    /// What the next paragraph starts with.
    lead: &'static str,
    /// Shapes written so far.
    shapes: usize,
    out: String,
}

/// Text with the characters of RTF escaped and all that is not ASCII as UTF-16 units.
fn escape(t: &str, out: &mut String) {
    for c in t.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\tab "),
            '\n' => out.push_str("\\line "),
            ' '..='~' => out.push(c),
            c if c.is_control() => {}
            c => {
                let mut units = [0; 2];
                for u in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{}?", *u as i16);
                }
            }
        }
    }
}

fn hex(bytes: &[u8], out: &mut String) {
    for (i, b) in bytes.iter().enumerate() {
        if i % 64 == 0 {
            out.push('\n');
        }
        let _ = write!(out, "{b:02x}");
    }
}

impl Writer<'_> {
    fn put(&mut self, word: &str, n: impl TryInto<i64>) {
        let n: i64 = n.try_into().unwrap_or(0);
        let _ = write!(self.out, "\\{word}{n}");
    }

    fn color(&mut self, c: Color) -> usize {
        let i = self.colors.iter().position(|x| *x == c).unwrap_or_else(|| {
            self.colors.push(c);
            self.colors.len() - 1
        });
        i + 1
    }

    fn font(&mut self, f: &str) -> usize {
        self.fonts.iter().position(|x| x == f).unwrap_or_else(|| {
            self.fonts.push(f.to_owned());
            self.fonts.len() - 1
        })
    }

    /// `depth`: tables around the blocks.
    fn blocks(&mut self, blocks: &[Block], depth: usize, closed: bool) {
        let around = std::mem::replace(&mut self.steps, field_steps(blocks).into());
        for (i, b) in blocks.iter().enumerate() {
            match b {
                Block::Paragraph(p) => {
                    self.paragraph(p, depth);
                    // The last one of a cell ends with the cell.
                    if i + 1 < blocks.len() || (closed && depth == 0) {
                        self.out.push_str("\\par\n");
                    }
                }
                Block::Table(t) => self.table(t, depth + 1),
                Block::Opaque(_) => {}
            }
        }
        self.steps = around;
    }

    fn paragraph(&mut self, p: &Paragraph, depth: usize) {
        let start = self.out.len();
        self.out.push_str("\\pard\\plain");
        if depth > 0 {
            self.out.push_str("\\intbl");
        }
        if depth > 1 {
            self.put("itap", depth);
        }
        self.para_props(&p.props);
        self.out.push(' ');
        self.para = self.out[start..].to_owned();
        self.out.push_str(std::mem::take(&mut self.lead));
        for r in &p.runs {
            self.run(r);
        }
    }

    fn para_props(&mut self, p: &ParaProps) {
        self.out.push_str(match p.align {
            Some(Alignment::Center) => "\\qc",
            Some(Alignment::Right) => "\\qr",
            Some(Alignment::Justify) => "\\qj",
            Some(Alignment::Distribute) => "\\qd",
            _ => "\\ql",
        });
        let level = p.num.and_then(|n| self.doc.numbering.level(n)).cloned();
        let lp = level.map(|l| l.ppr).unwrap_or_default();
        let some = |a: Option<Twips>| a.map_or(0, |t| t.0);
        self.put("li", some(p.indent_left.or(lp.indent_left)));
        self.put("ri", some(p.indent_right));
        self.put("fi", some(p.indent_first_line.or(lp.indent_first_line)));
        self.put("sb", some(p.space_before));
        self.put("sa", some(p.space_after));
        match p.line_spacing.unwrap_or_default() {
            LineSpacing::Auto(n) => {
                self.put("sl", n);
                self.put("slmult", 1);
            }
            LineSpacing::Exact(t) => {
                self.put("sl", -t.0);
                self.put("slmult", 0);
            }
            LineSpacing::AtLeast(t) => {
                self.put("sl", t.0);
                self.put("slmult", 0);
            }
        }
        for (on, word) in [
            (p.keep_next, "\\keepn"),
            (p.keep_lines, "\\keep"),
            (p.page_break_before, "\\pagebb"),
            (p.contextual_spacing, "\\contextualspace"),
            (p.bidi, "\\rtlpar"),
        ] {
            if on == Some(true) {
                self.out.push_str(word);
            }
        }
        if let Some(o) = p.outline_level.filter(|o| *o < 9) {
            self.put("outlinelevel", o);
        }
        if let Some(c) = p.shading {
            let c = self.color(c);
            self.put("cbpat", c);
        }
        if let Some(b) = &p.borders {
            for (side, line) in [
                ("\\brdrt", &b.top),
                ("\\brdrl", &b.left),
                ("\\brdrb", &b.bottom),
                ("\\brdrr", &b.right),
            ] {
                self.line(side, line.as_ref());
            }
        }
        for t in p.tabs.iter().flatten() {
            if t.align == TabAlign::Clear {
                continue;
            }
            self.out.push_str(match t.leader {
                TabLeader::Dot => "\\tldot",
                TabLeader::Hyphen => "\\tlhyph",
                TabLeader::Underscore => "\\tlul",
                TabLeader::None => "",
            });
            let word = match t.align {
                TabAlign::Center => "tqc\\tx",
                TabAlign::Right => "tqr\\tx",
                TabAlign::Decimal => "tqdec\\tx",
                TabAlign::Bar => "tb",
                _ => "tx",
            };
            self.put(word, t.pos.0);
        }
        if let Some(n) = p.num.filter(|n| self.doc.numbering.level(*n).is_some()) {
            self.list_ref(n);
        }
    }

    fn list_ref(&mut self, n: NumRef) {
        let i = (self.lists.iter().position(|x| *x == n.num_id)).unwrap_or_else(|| {
            self.lists.push(n.num_id);
            self.lists.len() - 1
        });
        self.put("ls", i + 1);
        self.put("ilvl", n.ilvl);
    }

    fn line(&mut self, side: &str, b: Option<&Border>) {
        let Some(b) = b else { return };
        self.out.push_str(side);
        if matches!(b.style.as_str(), "nil" | "none") {
            self.out.push_str("\\brdrnone");
            return;
        }
        self.out.push_str(match b.style.as_str() {
            "double" => "\\brdrdb",
            "dotted" => "\\brdrdot",
            "dashed" | "dashSmallGap" => "\\brdrdash",
            _ => "\\brdrs",
        });
        // Eighths of a point to twips.
        self.put("brdrw", (b.size * 5 / 2).clamp(5, 75));
        if b.space > 0 {
            self.put("brsp", b.space.min(31) * 20);
        }
        if let Some(c) = b.color {
            let c = self.color(c);
            self.put("brdrcf", c);
        }
    }

    // -------------------------------------------------------------- text

    fn char_props(&mut self, r: &RunProps) {
        if let Some(f) = &r.font {
            let f = self.font(f);
            self.put("f", f);
        }
        self.put("fs", r.size.map_or(24, |s| s.0));
        for (on, word) in [
            (r.bold, "\\b"),
            (r.italic, "\\i"),
            (r.strike, "\\strike"),
            (r.double_strike, "\\striked1"),
            (r.caps, "\\caps"),
            (r.small_caps, "\\scaps"),
            (r.hidden, "\\v"),
            (r.outline, "\\outl"),
            (r.shadow, "\\shad"),
            (r.emboss, "\\embo"),
            (r.imprint, "\\impr"),
        ] {
            if on == Some(true) {
                self.out.push_str(word);
            }
        }
        self.out.push_str(match r.underline {
            None | Some(Underline::None) => "",
            Some(Underline::Double) => "\\uldb",
            Some(Underline::Thick) => "\\ulth",
            Some(Underline::Dotted) => "\\uld",
            Some(Underline::Dash) => "\\uldash",
            Some(Underline::Wave) => "\\ulwave",
            Some(Underline::Words) => "\\ulw",
            Some(_) => "\\ul",
        });
        self.out.push_str(match r.vert_align {
            Some(VertAlign::Superscript) => "\\super",
            Some(VertAlign::Subscript) => "\\sub",
            _ => "",
        });
        for (c, word) in [
            (r.underline_color, "ulc"),
            (r.color, "cf"),
            (r.highlight, "highlight"),
            (r.shading, "chcbpat"),
        ] {
            if let Some(c) = c {
                let c = self.color(c);
                self.put(word, c);
            }
        }
        if let Some(s) = r.spacing.filter(|s| s.0 != 0) {
            self.put("expndtw", s.0);
        }
        match r.position.unwrap_or(0) {
            0 => {}
            n if n > 0 => self.put("up", n),
            n => self.put("dn", -n),
        }
        if let Some(s) = r.scale.filter(|s| *s != 100) {
            self.put("charscalex", s);
        }
    }

    fn run(&mut self, r: &Run) {
        if r.props.del.is_some() {
            for _ in r.content.iter().filter(|c| mark_of(c).is_some()) {
                self.steps.pop_front();
            }
            return;
        }
        let mut rest = r.content.as_slice();
        while let Some(at) = rest.iter().position(|c| mark_of(c).is_some()) {
            self.piece(&r.props, &rest[..at]);
            self.step(&r.props);
            rest = &rest[at + 1..];
        }
        self.piece(&r.props, rest);
    }

    /// The next step of the fields of this text (§17.16.18 fldChar as `\field` groups).
    fn step(&mut self, look: &RunProps) {
        match self.steps.pop_front() {
            Some(FieldStep::Open) => self.out.push_str("{\\field{\\*\\fldinst "),
            Some(FieldStep::Code(t)) => {
                self.out.push('{');
                self.char_props(look);
                self.out.push(' ');
                escape(&t, &mut self.out);
                self.out.push('}');
            }
            Some(FieldStep::Result) => self.out.push_str("}{\\fldrslt "),
            Some(FieldStep::Close { result, across }) => {
                self.out
                    .push_str(if result { "}}" } else { "}{\\fldrslt }}" });
                if across {
                    // The end of the group brought back the paragraph it started in.
                    self.out.push_str(&self.para);
                }
            }
            Some(FieldStep::Nothing) | None => {}
        }
    }

    /// `content`, which has no marks of fields, with the look of its run.
    fn piece(&mut self, look: &RunProps, content: &[RunContent]) {
        if content.is_empty() {
            return;
        }
        let link = look.link.as_deref().filter(|l| !l.is_empty());
        if let Some(l) = link {
            self.out.push_str("{\\field{\\*\\fldinst HYPERLINK ");
            let (url, place) = l.split_once('#').map_or((l, None), |(a, b)| (a, Some(b)));
            let mut code = String::new();
            if !url.is_empty() {
                let _ = write!(code, "\"{}\"", url.replace('"', "%22"));
            }
            if let Some(p) = place {
                let _ = write!(code, " \\l \"{}\"", p.replace('"', ""));
            }
            escape(&code, &mut self.out);
            self.out.push_str("}{\\fldrslt ");
        }
        self.out.push('{');
        self.char_props(look);
        self.out.push(' ');
        for c in content {
            self.content(c, look);
        }
        self.out.push('}');
        if link.is_some() {
            self.out.push_str("}}");
        }
    }

    fn content(&mut self, c: &RunContent, look: &RunProps) {
        match c {
            RunContent::Text(t) => escape(t, &mut self.out),
            RunContent::Tab => self.out.push_str("\\tab "),
            RunContent::LineBreak => self.out.push_str("\\line "),
            RunContent::PageBreak => self.out.push_str("\\page "),
            RunContent::ColumnBreak => self.out.push_str("\\column "),
            RunContent::NoBreakHyphen => self.out.push_str("\\_"),
            RunContent::SoftHyphen => self.out.push_str("\\-"),
            RunContent::NoteMark => self.out.push_str("\\chftn "),
            RunContent::Field {
                instr,
                cached,
                locked,
                ..
            } => {
                self.out.push_str("{\\field");
                if *locked {
                    self.out.push_str("\\fldlock");
                }
                self.out.push_str("{\\*\\fldinst  ");
                escape(instr, &mut self.out);
                self.out.push_str(" }{\\fldrslt ");
                escape(cached, &mut self.out);
                self.out.push_str("}}");
            }
            RunContent::Image(i) => {
                let mut members = Vec::new();
                let shape = match (self.other)(c) {
                    Some(Other::Shape(all)) => Some(all),
                    Some(Other::Group(all)) => {
                        members = all;
                        None
                    }
                    Some(Other::Object { class, data }) => return self.object(i, &class, &data),
                    _ => None,
                };
                // A chart stays one in the text only, and nothing floats in a note.
                let packed = (self.doc.media).contains_key(&crate::package_name(&i.media));
                let at = (i.anchor.as_ref()).filter(|_| !packed && !self.in_note);
                if !at.is_some_and(|a| self.floating(i, a, shape.as_deref(), &members)) {
                    self.picture(i);
                }
            }
            RunContent::FootnoteRef(id) => self.note(self.doc.footnotes.get(id), false),
            RunContent::EndnoteRef(id) => self.note(self.doc.endnotes.get(id), true),
            RunContent::CommentStart(id) => self.comment_edge(*id, true),
            RunContent::CommentEnd(id) => self.comment_edge(*id, false),
            RunContent::CommentRef(id) => self.comment(*id),
            c => match (self.other)(c) {
                Some(Other::Text(t)) => escape(&t, &mut self.out),
                Some(Other::Math { xml, text }) => self.math(&xml, look, &text),
                Some(Other::Shape(_) | Other::Group(_) | Other::Object { .. }) | None => {}
            },
        }
    }

    fn note(&mut self, blocks: Option<&Vec<Block>>, endnote: bool) {
        let Some(blocks) = blocks.filter(|_| !self.in_note) else {
            return;
        };
        self.out.push_str("\\chftn {\\footnote");
        if endnote {
            self.out.push_str("\\ftnalt");
        }
        self.out.push(' ');
        self.aside(blocks);
        self.out.push('}');
    }

    /// An embedded object with its picture, for the program `class`.
    fn object(&mut self, i: &Image, class: &str, data: &[u8]) {
        self.out.push_str("{\\object\\objemb");
        self.put("objw", (i.width.0 / 635).clamp(1, 31_680));
        self.put("objh", (i.height.0 / 635).clamp(1, 31_680));
        self.out.push_str("{\\*\\objclass ");
        escape(class, &mut self.out);
        self.out.push_str("}{\\*\\objdata ");
        hex(data, &mut self.out);
        self.out.push_str("}{\\result ");
        self.picture(i);
        self.out.push_str("}}");
    }

    /// A picture whose kind RTF has, in the text.
    fn picture(&mut self, i: &Image) {
        if let Some(kind) = self.blip(i) {
            self.out.push_str("{\\*\\shppict");
            self.pict(i, kind);
            self.out.push('}');
        }
    }

    // -------------------------------------------------------------- tables

    fn table(&mut self, t: &Table, depth: usize) {
        for (ri, row) in t.rows.iter().enumerate() {
            for c in &row.cells {
                self.blocks(&c.blocks, depth, false);
                self.out.push_str(if depth > 1 {
                    "\\nestcell\n"
                } else {
                    "\\cell\n"
                });
            }
            if depth > 1 {
                self.out.push_str("{\\*\\nesttableprops");
                self.row(t, ri, row);
                self.out.push_str("\\nestrow}{\\nonesttables\\par}\n");
            } else {
                self.row(t, ri, row);
                self.out.push_str("\\row\n");
            }
        }
    }

    fn row(&mut self, t: &Table, ri: usize, row: &Row) {
        let gap = t.props.cell_margin.map_or(108, |m| m.0 .0.max(0));
        let left = t.props.indent.map_or(0, |i| i.0) - gap;
        self.out.push_str("\\trowd");
        self.put("trgaph", gap);
        self.put("trleft", left);
        self.out.push_str(match t.props.align {
            Some(Alignment::Center) => "\\trqc",
            Some(Alignment::Right) => "\\trqr",
            _ => "",
        });
        if row.props.header {
            self.out.push_str("\\trhdr");
        }
        if row.props.cant_split {
            self.out.push_str("\\trkeep");
        }
        if let Some((h, rule)) = row.props.height {
            self.put("trrh", if rule == HeightRule::Exact { -h.0 } else { h.0 });
        }
        let none = Borders::default();
        let all = t.props.borders.as_ref().unwrap_or(&none);
        let mut g = 0;
        let mut x = left;
        let last = row.cells.len().saturating_sub(1);
        for (ci, c) in row.cells.iter().enumerate() {
            let span = c.props.grid_span.max(1) as usize;
            let width: i32 = t.grid.iter().skip(g).take(span).map(|w| w.0).sum();
            g += span;
            x += width.max(15);
            self.out.push_str(match c.props.v_merge {
                Some(VMerge::Restart) => "\\clvmgf",
                Some(VMerge::Continue) => "\\clvmrg",
                None => "",
            });
            self.out.push_str(match c.props.v_align {
                Some(CellVAlign::Center) => "\\clvertalc",
                Some(CellVAlign::Bottom) => "\\clvertalb",
                _ => "\\clvertalt",
            });
            self.cell_lines(
                c,
                all,
                (ri == 0, ci == 0, ri + 1 == t.rows.len(), ci == last),
            );
            if let Some(f) = c.props.shading {
                let f = self.color(f);
                self.put("clcbpat", f);
            }
            self.put("cellx", x);
        }
    }

    /// Lines of a cell at the edges (top, left, bottom, right) of its table.
    fn cell_lines(&mut self, c: &Cell, all: &Borders, at: (bool, bool, bool, bool)) {
        let none = Borders::default();
        let own = c.props.borders.as_ref().unwrap_or(&none);
        let pick =
            |own: &Option<Border>, edge: bool, outer: &Option<Border>, inner: &Option<Border>| {
                own.clone()
                    .or_else(|| if edge { outer.clone() } else { inner.clone() })
            };
        for (side, line) in [
            ("\\clbrdrt", pick(&own.top, at.0, &all.top, &all.inside_h)),
            ("\\clbrdrl", pick(&own.left, at.1, &all.left, &all.inside_v)),
            (
                "\\clbrdrb",
                pick(&own.bottom, at.2, &all.bottom, &all.inside_h),
            ),
            (
                "\\clbrdrr",
                pick(&own.right, at.3, &all.right, &all.inside_v),
            ),
        ] {
            self.line(side, line.as_ref());
        }
    }

    // -------------------------------------------------------------- lists

    fn list_tables(&mut self) -> String {
        if self.lists.is_empty() {
            return String::new();
        }
        let ids = std::mem::take(&mut self.lists);
        self.out.push_str("{\\*\\listtable");
        for (i, id) in ids.iter().enumerate() {
            self.out.push_str("{\\list");
            self.put("listtemplateid", i + 1);
            for ilvl in 0..9 {
                let n = NumRef { num_id: *id, ilvl };
                let Some(l) = self.doc.numbering.level(n).cloned() else {
                    break;
                };
                let kind = match l.format {
                    NumFormat::UpperRoman => 1,
                    NumFormat::LowerRoman => 2,
                    NumFormat::UpperLetter => 3,
                    NumFormat::LowerLetter => 4,
                    NumFormat::DecimalZero => 22,
                    NumFormat::Bullet => 23,
                    NumFormat::None => 255,
                    _ => 0,
                };
                self.out.push_str("{\\listlevel");
                self.put("levelnfc", kind);
                self.put("levelnfcn", kind);
                self.put(
                    "leveljc",
                    match l.align {
                        Alignment::Center => 1,
                        Alignment::Right => 2,
                        _ => 0,
                    },
                );
                self.put(
                    "levelfollow",
                    match l.suffix.as_str() {
                        "space" => 1,
                        "nothing" => 2,
                        _ => 0,
                    },
                );
                let start = (self.doc.numbering.nums.iter())
                    .find(|x| x.id == *id)
                    .and_then(|x| x.start_overrides.iter().find(|o| o.0 == ilvl))
                    .map_or(l.start, |o| o.1);
                self.put("levelstartat", start);
                self.level_text(&l.text);
                if let Some(f) = &l.rpr.font {
                    let f = self.font(f);
                    self.put("f", f);
                }
                self.put("fi", l.ppr.indent_first_line.map_or(0, |t| t.0));
                self.put("li", l.ppr.indent_left.map_or(0, |t| t.0));
                self.out.push('}');
            }
            self.put("listid", i + 1);
            self.out.push('}');
        }
        self.out.push_str("}{\\*\\listoverridetable");
        for i in 1..=ids.len() {
            self.out.push_str("{\\listoverride");
            self.put("listid", i);
            self.put("listoverridecount", 0);
            self.put("ls", i);
            self.out.push('}');
        }
        self.out.push('}');
        std::mem::take(&mut self.out)
    }

    /// `%1.%2` as the length, the characters and the places of the numbers.
    fn level_text(&mut self, text: &str) {
        let mut chars = String::new();
        let mut places = String::new();
        let mut len = 0;
        let mut it = text.chars().peekable();
        while let Some(c) = it.next() {
            if len == 250 {
                break;
            }
            len += 1;
            let digit = it.peek().and_then(|d| d.to_digit(10)).filter(|d| *d > 0);
            if let ('%', Some(d)) = (c, digit) {
                it.next();
                let _ = write!(chars, "\\'{:02x}", d - 1);
                let _ = write!(places, "\\'{len:02x}");
            } else {
                escape(c.encode_utf8(&mut [0; 4]), &mut chars);
            }
        }
        let _ = write!(
            self.out,
            "{{\\leveltext\\'{len:02x}{chars};}}{{\\levelnumbers{places};}}"
        );
    }
}
