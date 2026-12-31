//! HTML clipboard format: export of copied content, and what browsers and other applications
//! put there as content to paste (read by `bo-html`).

use crate::drawn::{is_plain, members_of, web_kind, Drawn, Member};
use crate::table::{span, starts};
use crate::{effective_run, lists, live, marks, parcel, style_para_props};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use bo_model::field_marks::{field_steps, mark_of, FieldStep};
use bo_model::index::is_math_xml;
use bo_model::{
    Alignment, Anchor, Block, Border, CellVAlign, Comment, Document, Emu, HalfPoints, Image, Level,
    LineSpacing, NumFormat, NumRef, ParaProps, Paragraph, Run, RunContent, RunProps, TabAlign,
    TabLeader, Table, Twips, Underline, VMerge, VertAlign, Wrap, WrapText,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

/// Text that keeps its spaces: readers join several into one, and word processors drop the one
/// after a picture unless it is written as a character reference.
fn spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(' ') {
        out.push_str(&esc(&rest[..at]));
        let after = rest[at..].trim_start_matches(' ');
        let run = &rest[at..rest.len() - after.len()];
        if run.len() > 1 {
            out.push_str(&format!("<span style=\"white-space:pre\">{run}</span>"));
        } else if at == 0 && rest.len() == text.len() {
            out.push_str("&#32;");
        } else {
            out.push(' ');
        }
        rest = after;
    }
    out.push_str(&esc(rest));
    out
}

fn css_of(r: &RunProps) -> String {
    let mut css = Vec::new();
    if let Some(f) = &r.font {
        css.push(format!("font-family:'{}'", f.replace('\'', "")));
    }
    if let Some(s) = r.size {
        css.push(format!("font-size:{}pt", s.to_pt()));
    }
    if r.bold == Some(true) {
        css.push("font-weight:bold".into());
    }
    if r.italic == Some(true) {
        css.push("font-style:italic".into());
    }
    let mut deco = Vec::new();
    if r.underline.is_some_and(|u| u != Underline::None) {
        deco.push("underline");
    }
    if r.strike == Some(true) || r.double_strike == Some(true) {
        deco.push("line-through");
    }
    if !deco.is_empty() {
        css.push(format!("text-decoration:{}", deco.join(" ")));
    }
    if let Some(c) = r.color {
        css.push(format!("color:#{}", c.to_hex()));
    }
    if let Some(c) = r.highlight.or(r.shading) {
        css.push(format!("background-color:#{}", c.to_hex()));
    }
    css.join(";")
}

/// Serialize blocks as an HTML fragment (effective formatting inlined as CSS). Lists, notes and
/// equations are what they are for browsers and for word processors alike.
/// A page can only end with a whole paragraph: where the content does not, it says so.
pub fn to_html(doc: &Document, blocks: &[Block]) -> String {
    Page::new(doc, &[], None).write(blocks)
}

/// [`to_html`] with the comments on the text, for the clipboard.
pub(crate) fn clip_html(
    doc: &Document,
    blocks: &[Block],
    comments: &[Comment],
    drawn: &Drawn,
) -> String {
    Page::new(doc, comments, Some(drawn)).write(blocks)
}

/// The number of a note as its marks show it.
fn note_label(endnote: bool, n: usize) -> String {
    if !endnote {
        return n.to_string();
    }
    bo_model::PageNumberFormat::LowerRoman.format(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A page being written.
struct Page<'a> {
    doc: &'a Document,
    comments: &'a [Comment],
    /// Pictures of objects.
    drawn: Option<&'a Drawn>,
    /// Comments with marks in the content.
    marked: BTreeSet<i32>,
    /// Lists in the content: their number is their place + 1.
    lists: Vec<i32>,
    /// Values of the levels of each list, `None` before its first item.
    counts: BTreeMap<i32, [Option<i32>; 9]>,
    /// Notes with a reference in the content: end note, id.
    notes: Vec<(bool, i32)>,
    /// Comments written, by number - 1.
    noted: Vec<i32>,
    /// Comments whose range is open; `true` when the page has a part of it.
    open: Vec<(i32, bool)>,
    /// The note being written.
    in_note: Option<(bool, usize)>,
    /// Its mark, when its text has none: for the next paragraph.
    mark_due: Option<String>,
    math: bool,
    /// Bookmarks with both marks in the content: name by id.
    bookmarks: BTreeMap<String, String>,
    /// Those around the text being written.
    in_marks: Vec<String>,
    /// The last paragraph of the content joins what follows.
    open_end: bool,
    in_heading: bool,
    /// Pictures that float, for word processors.
    floats: usize,
    /// What the field marks to come in this text do.
    steps: VecDeque<FieldStep>,
    /// For each open field: it is in the code of another one.
    fields: Vec<bool>,
    /// The code of a field, which browsers must not show, is being written.
    in_code: bool,
}

impl<'a> Page<'a> {
    fn new(doc: &'a Document, comments: &'a [Comment], drawn: Option<&'a Drawn>) -> Page<'a> {
        Page {
            doc,
            comments,
            drawn,
            marked: BTreeSet::new(),
            lists: Vec::new(),
            counts: BTreeMap::new(),
            notes: Vec::new(),
            noted: Vec::new(),
            open: Vec::new(),
            in_note: None,
            mark_due: None,
            math: false,
            bookmarks: BTreeMap::new(),
            in_marks: Vec::new(),
            open_end: false,
            in_heading: false,
            floats: 0,
            steps: VecDeque::new(),
            fields: Vec::new(),
            in_code: false,
        }
    }

    fn write(mut self, blocks: &[Block]) -> String {
        if !self.comments.is_empty() {
            comment_marks(blocks, &mut self.marked);
        }
        if self.drawn.is_some() {
            self.bookmarks = marks::bookmarks(blocks);
        }
        let mut body = String::new();
        if let [Block::Paragraph(p)] = blocks {
            // Text that joins other text.
            body.push_str("<span>");
            self.steps = field_steps(blocks).into();
            self.runs(p, &mut body);
            body.push_str("</span>");
        } else if !is_open(blocks) {
            self.blocks(&blocks[..blocks.len() - 1], &mut body);
        } else {
            self.open_end = true;
            self.blocks(blocks, &mut body);
        }
        self.write_notes(&mut body);
        self.write_comments(&mut body);
        // Word processors take the prefixes of equations and floating pictures from here only,
        // and join the ends of a fragment to the text only when its marks are in the page.
        let whole = self.drawn.is_some() || self.math || self.floats > 0;
        let mut out = String::new();
        if whole {
            out.push_str(&format!("<html {} {VML_NS}><head>", bo_html::omml::NS));
        }
        out.push_str("<meta charset=\"utf-8\">");
        self.list_styles(&mut out);
        if self.drawn.is_some() {
            out.push_str(BASE_LOOK);
        }
        if whole {
            out.push_str("</head><body><!--StartFragment-->");
        }
        out.push_str(&body);
        if whole {
            out.push_str("<!--EndFragment--></body></html>");
        }
        out
    }

    /// The look of text of `p`, everything by name and value.
    fn look(&self, p: &Paragraph, direct: &RunProps) -> RunProps {
        let mut r = parcel::resolved(self.doc, effective_run(self.doc, p, direct));
        // What text has when nothing says otherwise (§17.3.2.26 rFonts, §17.3.2.38 sz).
        r.font.get_or_insert_with(|| "Times New Roman".into());
        r.size.get_or_insert(HalfPoints(20));
        r
    }

    /// Properties of `p` with those of its place in a list (§17.9.22 pPr) between the style and
    /// its own.
    fn para_look(&self, p: &Paragraph) -> ParaProps {
        let mut base = style_para_props(self.doc, &p.props);
        let num = lists::effective_num(self.doc, p);
        if let Some(level) = num.and_then(|n| self.doc.numbering.level(n)) {
            base = level.ppr.inherit(&base);
        }
        let mut out = p.props.inherit(&base);
        out.num = num;
        out
    }

    /// What browsers do not know of the lists: the texts of their numbers.
    fn list_styles(&self, out: &mut String) {
        if self.lists.is_empty() {
            return;
        }
        out.push_str("<style><!--");
        for (i, num) in self.lists.iter().enumerate() {
            out.push_str(&format!(
                "\n@list l{i} {{mso-list-id:{0};mso-list-template-ids:{0};}}",
                1001 + i
            ));
            for l in 0..9 {
                let Some(level) = level_of(self.doc, *num, l) else {
                    continue;
                };
                let format = match level.format {
                    NumFormat::LowerLetter => "alpha-lower",
                    NumFormat::UpperLetter => "alpha-upper",
                    NumFormat::LowerRoman => "roman-lower",
                    NumFormat::UpperRoman => "roman-upper",
                    NumFormat::DecimalZero => "arabic-leading-zero",
                    NumFormat::Bullet => "bullet",
                    NumFormat::None => "none",
                    _ => "arabic",
                };
                // Nothing that ends the string or the style sheet.
                let text: String = (level.text.chars())
                    .filter(|c| !c.is_control())
                    .map(|c| match c {
                        '"' | '\\' => format!("\\{c}"),
                        '<' | '>' | '\u{E000}'..='\u{F8FF}' => format!("\\{:04X}", u32::from(c)),
                        c => c.to_string(),
                    })
                    .collect();
                let suffix = match level.suffix.as_str() {
                    "space" => "mso-level-suffix:space;",
                    "nothing" => "mso-level-suffix:none;",
                    _ => "",
                };
                let font = (level.rpr.font.as_ref())
                    .map(|f| f.replace(['\'', '"', '<', '>', ';', '{', '}'], ""))
                    .map(|f| format!("font-family:\"{f}\";"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "\n@list l{i}:level{} {{mso-level-start-at:{};mso-level-number-format:{format};mso-level-text:\"{text}\";{suffix}mso-level-tab-stop:none;mso-level-number-position:left;{font}}}",
                    l + 1,
                    start_of(self.doc, *num, l, level)
                ));
            }
        }
        out.push_str("\n--></style>");
    }

    /// The reference to note `n` in the text (or, `back`, its mark in the note itself).
    fn note_mark(endnote: bool, n: usize, back: bool) -> String {
        let (kind, id) = if endnote {
            ("endnote", "edn")
        } else {
            ("footnote", "ftn")
        };
        let (to, from) = if back { ("ref", "") } else { ("", "ref") };
        format!(
            "<a style=\"mso-{kind}-id:{id}{n}\" href=\"#_{id}{to}{n}\" name=\"_{id}{from}{n}\"><span style=\"vertical-align:super\"><span style=\"mso-special-character:{kind}\"><![if !supportFootnotes]>[{}]<![endif]></span></span></a>",
            note_label(endnote, n)
        )
    }

    fn write_notes(&mut self, out: &mut String) {
        for endnote in [false, true] {
            let ids: Vec<i32> = (self.notes.iter())
                .filter(|(e, _)| *e == endnote)
                .map(|(_, id)| *id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            let (kind, id) = if endnote {
                ("endnote", "edn")
            } else {
                ("footnote", "ftn")
            };
            out.push_str(&format!(
                "<div style=\"mso-element:{kind}-list\"><![if !supportFootnotes]><hr align=\"left\" size=\"1\" width=\"33%\"><![endif]>"
            ));
            let doc = self.doc;
            let from = if endnote {
                &doc.endnotes
            } else {
                &doc.footnotes
            };
            for (i, note) in ids.iter().enumerate() {
                out.push_str(&format!(
                    "<div style=\"mso-element:{kind}\" id=\"{id}{}\">",
                    i + 1
                ));
                let blocks = from.get(note).map(Vec::as_slice).unwrap_or_default();
                let has_mark = blocks.iter().any(|b| {
                    matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| r.content.contains(&RunContent::NoteMark)))
                });
                if !has_mark {
                    // Word processors take the first word for it.
                    self.mark_due = Some(Self::note_mark(endnote, i + 1, true));
                }
                self.in_note = Some((endnote, i + 1));
                self.blocks(blocks, out);
                self.in_note = None;
                // A note without any text.
                out.push_str(&self.mark_due.take().unwrap_or_default());
                out.push_str("</div>");
            }
            out.push_str("</div>");
        }
    }

    fn write_comments(&mut self, out: &mut String) {
        if self.noted.is_empty() {
            return;
        }
        out.push_str("<div style=\"mso-element:comment-list\"><![if !supportAnnotations]><hr align=\"left\" size=\"1\" width=\"33%\"><![endif]>");
        for (i, id) in self.noted.clone().into_iter().enumerate() {
            let Some(c) = self.comments.iter().find(|c| c.id == id) else {
                continue;
            };
            let author = c.author.replace(['\'', '\\', '"'], "\u{2019}");
            out.push_str(&format!(
                "<div style=\"mso-element:comment\"><span style=\"mso-comment-author:'{}'\"></span><![if !supportAnnotations]>[{}{}] <![endif]>",
                esc(&author),
                initials(c),
                i + 1
            ));
            self.in_note = Some((false, 0));
            self.blocks(&c.blocks, out);
            self.in_note = None;
            out.push_str("</div>");
        }
        out.push_str("</div>");
    }

    /// The element that says comment `id` is on what follows; its number is new.
    fn comment_start(&mut self, id: i32) -> Option<String> {
        let c = self.comments.iter().find(|c| c.id == id)?;
        self.noted.push(id);
        let number = |id| self.noted.iter().position(|x| *x == id).map(|i| i + 1);
        let parent = c.parent_para_id.as_ref().and_then(|p| {
            let p = (self.comments.iter()).find(|c| c.para_id.as_ref() == Some(p))?;
            number(p.id)
        });
        let parent = parent.map_or(String::new(), |n| format!(";mso-comment-parent:{n}"));
        // 2026-01-05T09:30:00Z as 20260105T0930.
        let date: String = (c.date.iter().flat_map(|d| d.chars()))
            .filter(|c| c.is_ascii_digit() || *c == 'T')
            .take(13)
            .collect();
        let date = if date.len() == 13 {
            format!(";mso-comment-date:{date}")
        } else {
            String::new()
        };
        Some(format!(
            "<a style=\"mso-comment-reference:{}_{}{parent}{date}\">",
            initials(c),
            self.noted.len()
        ))
    }

    /// `piece` of the text with the comments on it.
    fn piece(&mut self, piece: &str, out: &mut String) {
        if piece.is_empty() {
            return;
        }
        let mut ends = Vec::new();
        for i in 0..self.open.len() {
            let (id, seen) = self.open[i];
            if seen {
                let n = self
                    .noted
                    .iter()
                    .position(|x| *x == id)
                    .map_or(0, |i| i + 1);
                out.push_str(&format!("<span style=\"mso-comment-continuation:{n}\">"));
                ends.push("</span>");
            } else if let Some(a) = self.comment_start(id) {
                out.push_str(&a);
                ends.push("</a>");
                self.open[i].1 = true;
            }
        }
        for name in &self.in_marks {
            out.push_str(&format!("<span style=\"mso-bookmark:{name}\">"));
            ends.push("</span>");
        }
        out.push_str(piece);
        ends.iter().rev().for_each(|e| out.push_str(e));
    }

    /// The comment on a place, and the replies that have no marks of their own.
    fn comment_mark(&mut self, id: i32, out: &mut String) {
        let mut next = vec![id];
        while let Some(id) = next.pop() {
            if self.noted.contains(&id) {
                // Its range has it.
            } else if let Some(a) = self.comment_start(id) {
                out.push_str(&a);
                out.push_str("</a>");
            }
            let Some(key) =
                (self.comments.iter().find(|c| c.id == id)).and_then(|c| c.para_id.as_ref())
            else {
                continue;
            };
            next.extend(
                (self.comments.iter().rev())
                    .filter(|c| c.parent_para_id.as_ref() == Some(key))
                    .filter(|c| !self.marked.contains(&c.id) && !self.noted.contains(&c.id))
                    .map(|c| c.id),
            );
        }
    }

    fn blocks(&mut self, blocks: &[Block], out: &mut String) {
        let open_end = std::mem::take(&mut self.open_end);
        let around = std::mem::replace(&mut self.steps, field_steps(blocks).into());
        // Lists open here: `ol` or `ul` for each level.
        let mut open: Vec<&str> = Vec::new();
        let mut open_num = 0;
        for (i, b) in blocks.iter().enumerate() {
            let item = match b {
                Block::Paragraph(p) => {
                    let props = self.para_look(p);
                    let num = (props.num)
                        .filter(|n| n.num_id != 0 && n.ilvl < 9 && self.in_note.is_none())
                        .filter(|n| level_of(self.doc, n.num_id, n.ilvl).is_some());
                    Some((p, props, num))
                }
                _ => None,
            };
            let num = item.as_ref().and_then(|(_, _, n)| *n);
            let depth = num.map_or(0, |n| usize::from(n.ilvl) + 1);
            let same = num.is_some_and(|n| n.num_id == open_num);
            while open.len() > if same { depth } else { 0 } {
                out.push_str(&format!("</{}>", open.pop().unwrap_or_default()));
            }
            if let Some(n) = num {
                self.open_lists(n, &mut open, out);
                open_num = n.num_id;
            }
            match (b, item) {
                // Text alone is what word processors join to the text after it.
                (Block::Paragraph(p), Some((_, _, None))) if open_end && i + 1 == blocks.len() => {
                    out.push_str("<span data-bo-open=\"\">");
                    self.runs(p, out);
                    out.push_str("</span>");
                }
                (Block::Paragraph(p), Some((_, props, _))) => self.paragraph(p, &props, num, out),
                (Block::Table(t), _) => self.table(t, out),
                _ => {}
            }
        }
        while let Some(e) = open.pop() {
            out.push_str(&format!("</{e}>"));
        }
        self.steps = around;
    }

    /// Open lists down to the level of an item, and count it.
    fn open_lists(&mut self, n: NumRef, open: &mut Vec<&'static str>, out: &mut String) {
        if !self.lists.contains(&n.num_id) {
            self.lists.push(n.num_id);
        }
        let doc = self.doc;
        let counts = self.counts.entry(n.num_id).or_default();
        let next = |counts: &[Option<i32>; 9], l: u8| {
            let start = level_of(doc, n.num_id, l).map_or(1, |x| start_of(doc, n.num_id, l, x));
            counts[usize::from(l)].map_or(start, |v| v.saturating_add(1))
        };
        while open.len() <= usize::from(n.ilvl) {
            let l = u8::try_from(open.len()).unwrap_or(8);
            let format = level_of(doc, n.num_id, l).map(|x| &x.format);
            let kind = match format {
                Some(NumFormat::Bullet) => {
                    out.push_str("<ul style=\"margin:0\">");
                    open.push("ul");
                    continue;
                }
                Some(NumFormat::LowerLetter) => " type=\"a\"",
                Some(NumFormat::UpperLetter) => " type=\"A\"",
                Some(NumFormat::LowerRoman) => " type=\"i\"",
                Some(NumFormat::UpperRoman) => " type=\"I\"",
                _ => "",
            };
            let start = match next(counts, l) {
                1 => String::new(),
                v => format!(" start=\"{v}\""),
            };
            out.push_str(&format!("<ol{start}{kind} style=\"margin:0\">"));
            open.push("ol");
        }
        let at = usize::from(n.ilvl);
        counts[at] = Some(next(counts, n.ilvl));
        counts[at + 1..].fill(None);
    }

    fn paragraph(
        &mut self,
        p: &Paragraph,
        props: &ParaProps,
        num: Option<NumRef>,
        out: &mut String,
    ) {
        let clip = self.drawn.is_some();
        let mut css = para_css(props, num.map(|n| n.ilvl), clip);
        let heading = heading(self.doc, p);
        let mut close = String::new();
        if let Some(n) = num {
            let list = self.lists.iter().position(|x| *x == n.num_id).unwrap_or(0);
            let class = if clip && heading.is_none() {
                " class=\"MsoListParagraph\""
            } else {
                ""
            };
            out.push_str(&format!(
                "<li{class} style=\"{css};mso-list:l{list} level{} lfo{}\">",
                n.ilvl + 1,
                list + 1
            ));
            close.push_str("</li>");
            // A heading in the item has its indents from there.
            let inner = ParaProps {
                indent_left: None,
                indent_first_line: None,
                tabs: None,
                ..props.clone()
            };
            css = para_css(&inner, None, clip);
        }
        if let Some(n) = heading {
            out.push_str(&format!("<h{n} style=\"{css};font-weight:normal\">"));
            close.insert_str(0, &format!("</h{n}>"));
        } else if num.is_none() {
            let class = match self.in_note {
                _ if !clip => "",
                Some((_, 0)) => " class=\"MsoCommentText\"",
                Some((true, _)) => " class=\"MsoEndnoteText\"",
                Some(_) => " class=\"MsoFootnoteText\"",
                None => " class=\"MsoNormal\"",
            };
            out.push_str(&format!("<p{class} style=\"{css}\">"));
            close.push_str("</p>");
        }
        let looks = std::mem::replace(&mut self.in_heading, heading.is_some() && clip);
        let start = out.len();
        self.runs(p, out);
        if clip {
            // The paragraph mark: word processors take the look of it, of a number and of an
            // empty paragraph from here.
            let mark = p.props.mark_run.as_deref().cloned().unwrap_or_default();
            let space = if shows_nothing(&out[start..]) && num.is_none() && heading.is_none() {
                "&nbsp;"
            } else {
                ""
            };
            let css = self.css(&self.look(p, &mark));
            out.push_str(&format!("<span style=\"{css}\"><o:p>{space}</o:p></span>"));
        }
        self.in_heading = looks;
        out.push_str(&close);
    }

    /// The look of text as CSS.
    fn css(&self, look: &RunProps) -> String {
        let mut css = css_of(look);
        if self.in_heading && look.color.is_none() {
            // The style of the other document would give it its colour.
            css.push_str(";color:windowtext");
        }
        css
    }

    fn runs(&mut self, p: &Paragraph, out: &mut String) {
        out.push_str(&self.mark_due.take().unwrap_or_default());
        let mut rising = self.rising(p);
        for r in &p.runs {
            let eff = self.look(p, &r.props);
            let mut inner = String::new();
            for c in &r.content {
                match c {
                    RunContent::Text(t) => inner.push_str(&spaced(t)),
                    RunContent::Tab => inner.push_str("<span style=\"white-space:pre\">\t</span>"),
                    RunContent::LineBreak => inner.push_str("<br>"),
                    RunContent::PageBreak => inner.push_str(PAGE_BREAK),
                    RunContent::ColumnBreak => inner.push_str(COLUMN_BREAK),
                    RunContent::SoftHyphen => inner.push_str("&shy;"),
                    RunContent::NoBreakHyphen => inner.push('\u{2011}'),
                    RunContent::Field { instr, cached, .. } => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        self.field_step(&FieldStep::Open, out);
                        self.styled(&eff, &esc(&format!(" {instr} ")), out);
                        self.field_step(&FieldStep::Result, out);
                        self.styled(&eff, &spaced(cached), out);
                        let end = FieldStep::Close {
                            result: true,
                            across: false,
                        };
                        self.field_step(&end, out);
                    }
                    c if mark_of(c).is_some() => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        match self.steps.pop_front() {
                            Some(FieldStep::Code(t)) => self.styled(&eff, &esc(&t), out),
                            Some(s) => self.field_step(&s, out),
                            None => {}
                        }
                    }
                    RunContent::Image(i) => {
                        let next = if self.sorts(r, i) {
                            rising.pop_front()
                        } else {
                            None
                        };
                        self.picture(next.unwrap_or(i), &mut inner);
                    }
                    RunContent::Markup(m) if is_math_xml(&m.xml) => {
                        self.math = true;
                        let text = crate::clip::math_text(&m.xml);
                        let page = bo_html::omml::to_page(&m.xml, &text);
                        // Already in a comment: another one would end it.
                        let bare = (page.strip_prefix("<!--[if gte msEquation 12]>"))
                            .and_then(|p| p.split_once("<![endif]-->"))
                            .map(|(math, _)| math)
                            .filter(|_| self.in_code);
                        inner.push_str(bare.unwrap_or(&page));
                    }
                    RunContent::FootnoteRef(id) | RunContent::EndnoteRef(id)
                        if self.in_note.is_none() =>
                    {
                        let end = matches!(c, RunContent::EndnoteRef(_));
                        self.notes.push((end, *id));
                        let n = self.notes.iter().filter(|(e, _)| *e == end).count();
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        // Its place in the line is that of the mark.
                        let mut look = eff.clone();
                        look.vert_align = None;
                        self.styled(&look, &Self::note_mark(end, n, false), out);
                    }
                    RunContent::NoteMark => {
                        if let Some((end, n)) = self.in_note.filter(|(_, n)| *n > 0) {
                            let mut look = eff.clone();
                            look.vert_align = None;
                            self.styled(&look, &Self::note_mark(end, n, true), out);
                        }
                    }
                    c if marks::bookmark(c).is_some() => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        self.bookmark(c, out);
                    }
                    RunContent::CommentStart(id) if self.in_note.is_none() => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        if !self.noted.contains(id) {
                            self.open.push((*id, false));
                        }
                    }
                    RunContent::CommentEnd(id) if self.in_note.is_none() => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        self.open.retain(|(x, _)| x != id);
                    }
                    RunContent::CommentRef(id) if self.in_note.is_none() => {
                        self.styled(&eff, &std::mem::take(&mut inner), out);
                        self.open.retain(|(x, _)| x != id);
                        self.comment_mark(*id, out);
                    }
                    _ => {}
                }
            }
            self.styled(&eff, &inner, out);
        }
    }

    /// A bookmark starts or ends here.
    fn bookmark(&mut self, mark: &RunContent, out: &mut String) {
        let Some((id, name)) = marks::bookmark(mark) else {
            return;
        };
        let Some(known) = self.bookmarks.get(id) else {
            return;
        };
        if name.is_some() {
            out.push_str(&format!("<a name=\"{known}\"></a>"));
            self.in_marks.push(known.clone());
        } else {
            self.in_marks.retain(|n| n != known);
        }
    }

    /// The start of a field, of its result or its end, as word processors read them; browsers see
    /// the result alone.
    fn field_step(&mut self, step: &FieldStep, out: &mut String) {
        const FROM: &str = "<!--[if supportFields]>";
        const TO: &str = "<![endif]-->";
        let mark = |kind: &str| format!("<span style=\"mso-element:field-{kind}\"></span>");
        match step {
            FieldStep::Open => {
                if !self.in_code {
                    out.push_str(FROM);
                }
                out.push_str(&mark("begin"));
                self.fields.push(self.in_code);
                self.in_code = true;
            }
            FieldStep::Result => {
                out.push_str(&mark("separator"));
                self.in_code = self.fields.last().copied().unwrap_or(false);
                if !self.in_code {
                    out.push_str(TO);
                }
            }
            FieldStep::Close { result, .. } => {
                let outer = self.fields.pop().unwrap_or(false);
                if *result && !outer {
                    out.push_str(FROM);
                }
                out.push_str(&mark("end"));
                if !outer {
                    out.push_str(TO);
                }
                self.in_code = outer;
            }
            FieldStep::Code(_) | FieldStep::Nothing => {}
        }
    }

    /// The floating pictures of a paragraph from the lowest up. Word processors take `z-index`
    /// from some pages only and lay what comes later on top in all others (measured), so the
    /// pictures stand in this order. Not where one may be in the code of a field.
    fn rising<'p>(&self, p: &'p Paragraph) -> VecDeque<&'p Image> {
        let all = || {
            p.runs
                .iter()
                .flat_map(|r| r.content.iter().map(move |c| (r, c)))
        };
        if self.in_code || all().any(|(_, c)| mark_of(c).is_some()) {
            return VecDeque::new();
        }
        let mut out: Vec<&Image> = all()
            .filter_map(|(r, c)| match c {
                RunContent::Image(i) if self.sorts(r, i) => Some(&**i),
                _ => None,
            })
            .collect();
        out.sort_by_key(|i| i.anchor.as_ref().map(z_index));
        out.into()
    }

    /// Whether the picture `i` of run `r` floats and is the same anywhere in its paragraph.
    fn sorts(&self, r: &Run, i: &Image) -> bool {
        r.props.link.is_none()
            && i.anchor
                .as_ref()
                .is_some_and(|a| a.h_relative != "character" && a.v_relative != "line")
            // Larger ones do not float in the page.
            && (live::shape_of(i).is_some()
                || (self.shown(i)).is_some_and(|(b, _, _)| b.len() / 3 * 4 + 64 < MAX_FLOAT))
    }

    /// The picture that shows `i` in a page, and its size.
    fn shown(&self, i: &Image) -> Option<(&[u8], Emu, Emu)> {
        let own = || {
            let bytes = self
                .doc
                .media
                .get(&i.media)
                .filter(|_| is_plain(self.doc, i))?;
            Some((bytes.as_slice(), i.width, i.height))
        };
        let drawn = || {
            let d = self.drawn?.get(&bo_model::fingerprint(i))?;
            Some((d.png.as_slice(), d.width, d.height))
        };
        own().or_else(drawn)
    }

    /// The package of the chart or diagram `i`, where it can stand.
    fn package(&self, i: &Image) -> Option<std::sync::Arc<Vec<u8>>> {
        let d = self.drawn?.get(&bo_model::fingerprint(i))?;
        (d.package.clone()).filter(|p| !self.in_code && p.len() <= MAX_PACKAGE)
    }

    /// The shape or text box `i` for word processors, with its text (ECMA-376 Part 4, §19.1.2);
    /// the name of its element.
    fn shape(&mut self, i: &Image, out: &mut String) -> Option<String> {
        let drawn = self.drawn.filter(|_| !self.in_code)?;
        let members = members_of(self.doc, i, drawn);
        if members.is_empty() {
            live::shape_of(i)?;
        }
        let size = (i.width, i.height);
        let place = i.anchor.as_ref().map_or_else(
            || format!("width:{:.2}pt;height:{:.2}pt", pt(i.width), pt(i.height)),
            |a| float_style(a, size, size),
        );
        let wrap = i.anchor.as_ref().map(wrap_of).unwrap_or_default();
        out.push_str("<!--[if gte vml 1]>");
        let id = self.element(i, members, &place, &wrap, out);
        out.push_str("<![endif]-->");
        Some(id)
    }

    /// The element of a shape, a picture or the group of `members`.
    fn element(
        &mut self,
        i: &Image,
        members: &[Member],
        place: &str,
        wrap: &str,
        out: &mut String,
    ) -> String {
        self.floats += 1;
        let id = format!("bo_{}", self.floats);
        let about = format!("id=\"{id}\" alt=\"{}\"", esc(&i.description));
        let units = |v: i64| live::unit(v as f64 / 12_700.0);
        if !members.is_empty() {
            // §19.1.2.7 group: the shapes have their places in its own units.
            let turn = if i.rotation == 0 {
                String::new()
            } else {
                format!(";rotation:{}", f64::from(i.rotation) / 60_000.0)
            };
            out.push_str(&format!(
                "<v:group {about} style=\"{place}{turn}\" coordorigin=\"0,0\" coordsize=\"{},{}\">",
                units(i.width.0).max(1),
                units(i.height.0).max(1)
            ));
            for m in members {
                let place = format!(
                    "position:absolute;left:{};top:{};width:{};height:{}",
                    units(m.at.0),
                    units(m.at.1),
                    units(m.image.width.0),
                    units(m.image.height.0)
                );
                self.element(&m.image, &m.members, &place, "", out);
            }
            out.push_str(&format!("{wrap}</v:group>"));
            return id;
        }
        let Some(s) = live::shape_of(i) else {
            if let Some((bytes, w, h)) = self.shown(i) {
                out.push_str(&format!(
                    "<v:rect {about} filled=\"f\" stroked=\"f\" style=\"{place}\"><v:textbox inset=\"0,0,0,0\"><div><p style=\"margin:0;line-height:100%;font-size:1pt\"><img src=\"data:image/{};base64,{}\" width=\"{}\" height=\"{}\" style=\"width:{:.2}pt;height:{:.2}pt\"></p></div></v:textbox>{wrap}</v:rect>",
                    web_kind(bytes).unwrap_or("png"),
                    STANDARD.encode(bytes),
                    (w.0 / 9525).max(1),
                    (h.0 / 9525).max(1),
                    pt(w),
                    pt(h),
                ));
            }
            return id;
        };
        let v = live::vml(i, s, &about, place);
        out.push_str(&v.open);
        if let Some(text) = &s.text {
            out.push_str(&v.text.0);
            // What is on the text around the box is not on the text in it.
            let open = std::mem::take(&mut self.open);
            let marks = std::mem::take(&mut self.in_marks);
            let heading = std::mem::take(&mut self.in_heading);
            let due = self.mark_due.take();
            let code = std::mem::replace(&mut self.in_code, true);
            self.blocks(text, out);
            self.in_code = code;
            self.mark_due = due;
            self.in_heading = heading;
            self.in_marks = marks;
            self.open = open;
            out.push_str(v.text.1);
        }
        out.push_str(&format!("{wrap}</{}>", v.name));
        id
    }

    /// A picture as data of the page itself, when browsers can show its kind, else the one that
    /// was drawn for it.
    fn picture(&mut self, i: &Image, out: &mut String) {
        let live = self.shape(i, out);
        let Some((bytes, width, height)) = self.shown(i) else {
            return;
        };
        // 9525 EMU are a pixel of 1/96 inch.
        let px = |v: Emu| (v.0 / 9525).max(1);
        let data = format!(
            "data:image/{};base64,{}",
            web_kind(bytes).unwrap_or("png"),
            STANDARD.encode(bytes)
        );
        let mut shape = String::new();
        // Not in a comment of its own there: the code of a field.
        let floats = i.anchor.as_ref().filter(|_| !self.in_code);
        if let Some(id) = live {
            out.push_str("<![if !vml]>");
            shape = format!(" v:shapes=\"{id}\"");
        } else if let Some(p) = self.package(i) {
            // The chart or diagram itself (ECMA-376 Part 4, §19.2.2.6 gfxdata). Word processors
            // show nothing for a package they do not take.
            let style = floats.map_or_else(
                || format!("width:{:.2}pt;height:{:.2}pt", pt(i.width), pt(i.height)),
                |a| float_style(a, (i.width, i.height), (i.width, i.height)),
            );
            let wrap = floats.map(wrap_of).unwrap_or_default();
            self.floats += 1;
            let n = self.floats;
            out.push_str(&format!(
                "<!--[if gte vml 1]><v:shape id=\"bo_{n}\" type=\"#_x0000_t75\" alt=\"{}\" style=\"{style};visibility:visible\" o:gfxdata=\"{}\"><v:imagedata src=\"{data}\"/>{wrap}</v:shape><![endif]--><![if !vml]>",
                esc(&i.description),
                gfxdata(&p),
            ));
            shape = format!(" v:shapes=\"bo_{n}\"");
        } else if let Some(style) = floats
            .filter(|_| data.len() <= MAX_FLOAT)
            .map(|a| float_style(a, (i.width, i.height), (width, height)))
        {
            self.floats += 1;
            let n = self.floats;
            let wrap = i.anchor.as_ref().map(wrap_of).unwrap_or_default();
            // Word processors take the data of a picture in the text only, so it stands in a
            // floating box of its size (ECMA-376 Part 4, §19.1.2.16 rect, §19.1.2.22 textbox).
            out.push_str(&format!(
                "<!--[if gte vml 1]><v:rect id=\"bo_{n}\" alt=\"{0}\" filled=\"f\" stroked=\"f\" style=\"{style}\"><v:textbox inset=\"0,0,0,0\"><div><p style=\"margin:0;line-height:100%;font-size:1pt\"><img src=\"{data}\" width=\"{1}\" height=\"{2}\" alt=\"{0}\" style=\"width:{3:.2}pt;height:{4:.2}pt\"></p></div></v:textbox>{wrap}</v:rect><![endif]--><![if !vml]>",
                esc(&i.description),
                px(width),
                px(height),
                width.0 as f64 / 12_700.0,
                height.0 as f64 / 12_700.0,
            ));
            shape = format!(" v:shapes=\"bo_{n}\"");
        }
        out.push_str(&format!(
            "<img src=\"{data}\" width=\"{}\" height=\"{}\" alt=\"{}\"{shape}>",
            px(width),
            px(height),
            esc(&i.description)
        ));
        if !shape.is_empty() {
            out.push_str("<![endif]>");
        }
    }

    /// `inner` with the look of a run.
    fn styled(&mut self, look: &RunProps, inner: &str, out: &mut String) {
        if inner.is_empty() {
            return;
        }
        let (open, close) = match look.vert_align {
            Some(VertAlign::Superscript) => ("<sup>", "</sup>"),
            Some(VertAlign::Subscript) => ("<sub>", "</sub>"),
            _ => ("", ""),
        };
        let span = format!(
            "{open}<span style=\"{}\">{inner}</span>{close}",
            self.css(look)
        );
        let span = match &look.link {
            Some(l) if !l.starts_with('#') => format!("<a href=\"{}\">{span}</a>", esc(l)),
            _ => span,
        };
        self.piece(&span, out);
    }

    /// A table with its merged cells (§17.4.17 gridSpan, §17.4.85 vMerge), widths, lines and fills.
    fn table(&mut self, t: &Table, out: &mut String) {
        let doc = self.doc;
        let lines = table_lines(doc, t);
        out.push_str(
            "<table cellspacing=\"0\" cellpadding=\"0\" style=\"border-collapse:collapse\">",
        );
        let last = t.rows.len().saturating_sub(1);
        for (ri, r) in t.rows.iter().enumerate() {
            out.push_str("<tr>");
            let at = starts(r);
            for (ci, (c, &g)) in r.cells.iter().zip(&at).enumerate() {
                if c.props.v_merge == Some(VMerge::Continue) {
                    continue;
                }
                let cols = span(c);
                let rows = if c.props.v_merge == Some(VMerge::Restart) {
                    1 + t.rows[ri + 1..]
                        .iter()
                        .take_while(|r| {
                            starts(r)
                                .iter()
                                .zip(&r.cells)
                                .any(|(&s, c)| s == g && c.props.v_merge == Some(VMerge::Continue))
                        })
                        .count()
                } else {
                    1
                };
                out.push_str("<td");
                if cols > 1 {
                    out.push_str(&format!(" colspan=\"{cols}\""));
                }
                if rows > 1 {
                    out.push_str(&format!(" rowspan=\"{rows}\""));
                }
                let mut css = vec!["padding:0 5.4pt".to_owned()];
                let width: i32 = t.grid.iter().skip(g).take(cols).map(|w| w.0).sum();
                if width > 0 {
                    css.push(format!("width:{}pt", f64::from(width) / 20.0));
                }
                css.push(format!(
                    "vertical-align:{}",
                    match c.props.v_align {
                        Some(CellVAlign::Center) => "middle",
                        Some(CellVAlign::Bottom) => "bottom",
                        _ => "top",
                    }
                ));
                if let Some(f) = c.props.shading {
                    css.push(format!("background-color:#{}", f.to_hex()));
                }
                let own = c.props.borders.as_ref();
                let all = lines.as_ref();
                let edge =
                    |outer: bool, own: Option<&Border>, o: Option<&Border>, i: Option<&Border>| {
                        own.or(if outer { o } else { i }).cloned()
                    };
                let sides = [
                    (
                        "top",
                        edge(
                            ri == 0,
                            own.and_then(|b| b.top.as_ref()),
                            all.and_then(|b| b.top.as_ref()),
                            all.and_then(|b| b.inside_h.as_ref()),
                        ),
                    ),
                    (
                        "left",
                        edge(
                            ci == 0,
                            own.and_then(|b| b.left.as_ref()),
                            all.and_then(|b| b.left.as_ref()),
                            all.and_then(|b| b.inside_v.as_ref()),
                        ),
                    ),
                    (
                        "bottom",
                        edge(
                            ri + rows > last,
                            own.and_then(|b| b.bottom.as_ref()),
                            all.and_then(|b| b.bottom.as_ref()),
                            all.and_then(|b| b.inside_h.as_ref()),
                        ),
                    ),
                    (
                        "right",
                        edge(
                            ci + 1 == r.cells.len(),
                            own.and_then(|b| b.right.as_ref()),
                            all.and_then(|b| b.right.as_ref()),
                            all.and_then(|b| b.inside_v.as_ref()),
                        ),
                    ),
                ];
                css.extend(sides.iter().filter_map(|(s, b)| line_css(s, b.as_ref())));
                out.push_str(&format!(" style=\"{}\">", css.join(";")));
                self.blocks(&c.blocks, out);
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
    }
}

/// Breaks as word processors write them in a page; browsers see a new line.
const PAGE_BREAK: &str = "<br clear=\"all\" style=\"page-break-before:always\">";
const COLUMN_BREAK: &str = "<br clear=\"all\" style=\"mso-column-break-before:always\">";
/// Prefix of a floating picture; the others are those of equations.
const VML_NS: &str = "xmlns:v=\"urn:schemas-microsoft-com:vml\"";
/// Largest picture (as base64) that is in a page twice: for browsers, and floating for word
/// processors.
const MAX_FLOAT: usize = 8 << 20;
/// Highest place in the order of floating pictures, and what those behind the text are lower.
const Z_TOP: u32 = 1_000_000_000;
const Z_BELOW: i64 = Z_TOP as i64 + 1;

/// Largest package in a page.
const MAX_PACKAGE: usize = 8 << 20;

fn pt(v: Emu) -> f64 {
    v.0 as f64 / 12_700.0
}

/// A package as the text of an attribute. Word processors take a chart from it only when its
/// lines have 76 characters and the last one ends like the others (RFC 2045, §6.8).
fn gfxdata(package: &[u8]) -> String {
    const END: &str = "&#13;&#10;";
    let text = STANDARD.encode(package);
    let mut out = String::with_capacity(text.len() + text.len() / 76 * END.len() + END.len());
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let (line, more) = rest.split_at(rest.len().min(76));
        out.push_str(line);
        out.push_str(END);
        rest = more;
    }
    out
}

/// The order of the objects; those behind the text are below 0.
fn z_index(a: &Anchor) -> i64 {
    i64::from(a.relative_height.clamp(1, Z_TOP)) - if a.behind { Z_BELOW } else { 0 }
}

/// Place and size of a floating picture (ECMA-376 Part 4, §19.1.2.19 shape `style`). `own` is
/// the size of the object, `shown` that of its picture, which has the same middle.
fn float_style(a: &Anchor, own: (Emu, Emu), shown: (Emu, Emu)) -> String {
    let pt = |v: i64| (v as f64 / 12_700.0 * 100.0).round() / 100.0;
    let mut css = format!(
        "position:absolute;margin-left:{}pt;margin-top:{}pt;width:{}pt;height:{}pt;z-index:{}",
        pt(a.x.0 - (shown.0 .0 - own.0 .0) / 2),
        pt(a.y.0 - (shown.1 .0 - own.1 .0) / 2),
        pt(shown.0 .0),
        pt(shown.1 .0),
        z_index(a)
    );
    let known = |v: &Option<String>, all: &[&str]| v.clone().filter(|v| all.contains(&v.as_str()));
    if let Some(h) = known(
        &a.h_align,
        &["left", "center", "right", "inside", "outside"],
    ) {
        css.push_str(&format!(";mso-position-horizontal:{h}"));
    }
    if let Some(v) = known(
        &a.v_align,
        &["top", "center", "bottom", "inside", "outside"],
    ) {
        css.push_str(&format!(";mso-position-vertical:{v}"));
    }
    let h = match a.h_relative.as_str() {
        "page" => "page",
        "margin" => "margin",
        "character" => "char",
        "leftMargin" => "left-margin-area",
        "rightMargin" => "right-margin-area",
        "insideMargin" => "inner-margin-area",
        "outsideMargin" => "outer-margin-area",
        _ => "text",
    };
    let v = match a.v_relative.as_str() {
        "page" => "page",
        "margin" => "margin",
        "line" => "line",
        "topMargin" => "top-margin-area",
        "bottomMargin" => "bottom-margin-area",
        "insideMargin" => "inner-margin-area",
        "outsideMargin" => "outer-margin-area",
        _ => "text",
    };
    css.push_str(&format!(
        ";mso-position-horizontal-relative:{h};mso-position-vertical-relative:{v}"
    ));
    for (side, d) in ["top", "bottom", "left", "right"].iter().zip(a.dist) {
        css.push_str(&format!(";mso-wrap-distance-{side}:{}pt", pt(d.0)));
    }
    css
}

/// How text goes around a floating picture (ECMA-376 Part 4, §19.3.2.6 wrap).
fn wrap_of(a: &Anchor) -> String {
    let kind = match a.wrap {
        Wrap::None => return String::new(),
        Wrap::Square => "square",
        Wrap::Tight => "tight",
        Wrap::Through => "through",
        Wrap::TopAndBottom => "topAndBottom",
    };
    let side = match a.wrap_text {
        WrapText::BothSides => "",
        WrapText::Left => " side=\"left\"",
        WrapText::Right => " side=\"right\"",
        WrapText::Largest => " side=\"largest\"",
    };
    format!("<w:wrap type=\"{kind}\"{side}/>")
}

/// The initials of the author of `c`, letters and digits only.
pub(crate) fn initials(c: &Comment) -> String {
    let given = c.initials.as_deref().unwrap_or("");
    let mut out: String = given
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(9)
        .collect();
    if out.is_empty() {
        out = (c.author.split_whitespace())
            .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
            .take(9)
            .collect();
    }
    if out.is_empty() {
        out.push('C');
    }
    out
}

fn comment_marks(blocks: &[Block], out: &mut BTreeSet<i32>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.extend(p.runs.iter().flat_map(|r| &r.content).filter_map(
                |c| match c {
                    RunContent::CommentStart(id) | RunContent::CommentRef(id) => Some(*id),
                    _ => None,
                },
            )),
            Block::Table(t) => {
                (t.rows.iter().flat_map(|r| &r.cells)).for_each(|c| comment_marks(&c.blocks, out));
            }
            Block::Opaque(_) => {}
        }
    }
}

/// Level `l` of list `num`.
fn level_of(doc: &Document, num: i32, l: u8) -> Option<&Level> {
    let id = doc.numbering.abstract_of(num)?;
    let a = doc.numbering.abstracts.iter().find(|a| a.id == id)?;
    a.levels.iter().find(|x| x.ilvl == l)
}

/// First value of level `l` of list `num`.
fn start_of(doc: &Document, num: i32, l: u8, level: &Level) -> i32 {
    (doc.numbering.nums.iter().find(|n| n.id == num))
        .and_then(|n| n.start_overrides.iter().find(|(i, _)| *i == l))
        .map_or(level.start, |(_, v)| *v)
}

/// Space around a paragraph, and its lines and fill.
/// With `all`, also what other programs would do without a word.
fn para_css(p: &ParaProps, list: Option<u8>, all: bool) -> String {
    let pt = |t: Option<Twips>| f64::from(t.map_or(0, |t| t.0)) / 20.0;
    // Where an item of a list stands without a word: half an inch for every level.
    let left = pt(p.indent_left) - list.map_or(0.0, |l| 36.0 * f64::from(l + 1));
    let sides = [
        pt(p.space_before),
        pt(p.indent_right),
        pt(p.space_after),
        left,
    ];
    let mut css = if sides.iter().all(|v| *v == 0.0) {
        "margin:0".to_owned()
    } else {
        let v = sides.map(|v| {
            if v == 0.0 {
                "0".into()
            } else {
                format!("{v}pt")
            }
        });
        format!("margin:{}", v.join(" "))
    };
    let align = match p.align {
        Some(Alignment::Center) => "center",
        Some(Alignment::Right) => "right",
        Some(Alignment::Justify) => "justify",
        _ => "left",
    };
    css.push_str(&format!(";text-align:{align}"));
    let first = pt(p.indent_first_line);
    if first > 0.0 || first < 0.0 && list.is_none() {
        css.push_str(&format!(";text-indent:{first}pt"));
    } else if list.is_some() && all {
        // Browsers put the number of an item before its text by themselves.
        css.push_str(&format!(";mso-text-indent-alt:{first}pt"));
    }
    if let Some(tabs) = p.tabs.as_ref().filter(|_| all) {
        let stops: Vec<String> = (tabs.iter())
            .filter_map(|t| {
                let align = match t.align {
                    TabAlign::Left => "",
                    TabAlign::Center => "center ",
                    TabAlign::Right => "right ",
                    TabAlign::Decimal => "decimal ",
                    TabAlign::Bar => "bar ",
                    TabAlign::Clear => return None,
                };
                let leader = match t.leader {
                    TabLeader::None => "",
                    TabLeader::Dot => "dotted ",
                    TabLeader::Hyphen => "dashed ",
                    TabLeader::Underscore => "lined ",
                };
                // The leader of a left stop needs its kind before it.
                let align = if align.is_empty() && !leader.is_empty() {
                    "left "
                } else {
                    align
                };
                Some(format!("{align}{leader}{}pt", pt(Some(t.pos))))
            })
            .collect();
        if !stops.is_empty() {
            css.push_str(&format!(";tab-stops:{}", stops.join(" ")));
        }
    }
    match p.line_spacing {
        None | Some(LineSpacing::Auto(240)) if all => {
            css.push_str(";line-height:100%;mso-line-height-rule:auto");
        }
        None | Some(LineSpacing::Auto(240)) => {}
        Some(LineSpacing::Auto(n)) => {
            let pc = f64::from(n) / 2.4;
            css.push_str(&format!(";line-height:{pc:.0}%;mso-line-height-rule:auto"));
        }
        Some(LineSpacing::Exact(t)) => css.push_str(&format!(
            ";line-height:{}pt;mso-line-height-rule:exactly",
            pt(Some(t))
        )),
        Some(LineSpacing::AtLeast(t)) => css.push_str(&format!(
            ";line-height:{}pt;mso-line-height-rule:at-least",
            pt(Some(t))
        )),
    }
    if let Some(c) = p.shading {
        css.push_str(&format!(";background-color:#{}", c.to_hex()));
    }
    if let Some(b) = &p.borders {
        for (side, b) in [
            ("top", &b.top),
            ("left", &b.left),
            ("bottom", &b.bottom),
            ("right", &b.right),
        ] {
            if let Some(l) = b.as_ref().and_then(|b| line_css(side, Some(b))) {
                css.push_str(&format!(";{l}"));
            }
        }
    }
    css
}

/// `h1`–`h6` for a built-in heading.
fn heading(doc: &Document, p: &Paragraph) -> Option<u8> {
    let name = doc
        .style(p.props.style.as_deref()?)?
        .name
        .to_ascii_lowercase();
    let n: u8 = name.strip_prefix("heading ")?.parse().ok()?;
    (1..=6).contains(&n).then_some(n)
}

/// Word processors leave out what they think the style of a paragraph has anyway: the plain look
/// of the web, whatever their own style looks like. These say the styles have what no text here
/// has, so everything written on it counts. Browsers see a comment.
const BASE_LOOK: &str = "<!--[if gte mso 9]><style>\
p.MsoNormal, li.MsoNormal, div.MsoNormal {mso-style-parent:\"\";margin:3.3pt;font-family:\"bo\";font-size:1pt;line-height:300%;}\n\
p.MsoListParagraph, li.MsoListParagraph {mso-style-name:\"List Paragraph\";margin:3.3pt;font-family:\"bo\";font-size:1pt;line-height:300%;}\n\
p.MsoFootnoteText {mso-style-name:\"Footnote Text\";margin:3.3pt;font-family:\"bo\";font-size:1pt;line-height:300%;}\n\
p.MsoEndnoteText {mso-style-name:\"Endnote Text\";margin:3.3pt;font-family:\"bo\";font-size:1pt;line-height:300%;}\n\
p.MsoCommentText {mso-style-name:\"Comment Text\";margin:3.3pt;font-family:\"bo\";font-size:1pt;line-height:300%;}\n\
h1, h2, h3, h4, h5, h6 {color:#010203;margin:3.3pt;font-family:\"bo\";font-weight:normal;line-height:300%;}\
</style><![endif]-->";

/// HTML of runs without text, picture or break, such as the place of a bookmark alone: readers
/// drop a paragraph that has nothing else.
fn shows_nothing(html: &str) -> bool {
    let mut rest = html;
    while let Some(tag) = rest.strip_prefix('<') {
        let plain = ["span", "/span", "a ", "/a>"];
        if !plain.iter().any(|t| tag.starts_with(t)) {
            return false;
        }
        let Some((_, after)) = tag.split_once('>') else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// The last block is text that joins what follows.
pub(crate) fn is_open(blocks: &[Block]) -> bool {
    !matches!(blocks.last(), Some(Block::Paragraph(p)) if p.runs.is_empty())
}

fn line_css(side: &str, b: Option<&Border>) -> Option<String> {
    let b = b?;
    if matches!(b.style.as_str(), "nil" | "none") {
        return Some(format!("border-{side}:none"));
    }
    let style = match b.style.as_str() {
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" => "dashed",
        _ => "solid",
    };
    let color = b
        .color
        .map_or("windowtext".into(), |c| format!("#{}", c.to_hex()));
    // §17.18.2 `w:sz` counts eighths of a point.
    let pt = f64::from(b.size.clamp(2, 96)) / 8.0;
    Some(format!("border-{side}:{pt}pt {style} {color}"))
}

/// The lines of a table: its own or those of its style.
pub(crate) fn table_lines(doc: &Document, t: &Table) -> Option<bo_model::Borders> {
    t.props.borders.clone().or_else(|| {
        let id = t.props.style.as_deref()?;
        let chain = doc.styles.chain(id);
        chain
            .iter()
            .rev()
            .find_map(|s| s.tblpr.as_ref()?.borders.clone())
    })
}

// ------------------------------------------------------------------ import

/// Space below a paragraph of a web page that declares no margin: one line, as browsers show it.
const GAP: Twips = Twips(280);

/// HTML from the clipboard as content of another document. Nothing of it is run or fetched:
/// pictures come only as data of the page itself.
pub(crate) fn from_html(html: &str) -> Document {
    let mut page = bo_html::read_clipboard(html, GAP);
    // The mark of the last paragraph comes along, unless the text goes on.
    let closed = !html.contains("data-bo-open") && page.ends_block;
    if let Some(s) = page.doc.sections.first_mut().filter(|_| closed) {
        if let Some(Block::Paragraph(p)) = s.blocks.last() {
            // Word processors write an empty one only when its mark was copied.
            if !p.runs.is_empty() || html.contains("class=\"Mso") || html.contains("class=Mso") {
                s.blocks.push(Block::Paragraph(Paragraph::default()));
            }
        }
    }
    page.doc
}

/// As [`from_html`] for HTML of our own, whose paragraphs have no space between them.
pub(crate) fn from_own_html(html: &str) -> Document {
    bo_html::read_clipboard(html, Twips(0)).doc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> crate::Session {
        crate::Session::new(Document {
            sections: vec![bo_model::Section::new(vec![Block::Paragraph(
                Paragraph::default(),
            )])],
            ..Document::default()
        })
    }

    #[test]
    fn a_web_page_keeps_its_tables_lists_and_pictures() {
        let html = r#"<html><head><style>p{}</style></head><body><!--StartFragment--><p style="text-align:center">Xin <b>chào</b> <span style="color:#ff0000;font-size:16px;font-style:italic">thế&nbsp;giới</span></p><p>Dòng 1<br>Dòng 2 &amp; <a href="https://example.com">liên kết</a> <a href="javascript:x()">x</a></p><ul><li>một</li><li>hai</li></ul><table><tr><td>a</td><td>b</td></tr></table><p><img src="http://example.com/a.png" alt="ảnh"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA="></p><!--EndFragment--></body></html>"#;
        let mut s = session();
        s.paste_html(html).unwrap();
        let blocks = &s.doc().sections[0].blocks;
        let para = |i: usize| blocks[i].as_paragraph().unwrap();
        assert_eq!(para(0).plain_text(), "Xin chào thế\u{a0}giới");
        assert_eq!(para(1).plain_text(), "Dòng 1\u{2028}Dòng 2 & liên kết x");
        assert_eq!(para(0).props.align, Some(Alignment::Center));
        assert_eq!(para(0).runs[1].props.bold, Some(true));
        let red = &para(0).runs.last().unwrap().props;
        assert_eq!(red.color, Some(bo_model::Color { r: 255, g: 0, b: 0 }));
        assert_eq!(red.size, Some(bo_model::HalfPoints(24)));
        assert_eq!(red.italic, Some(true));
        let links: Vec<_> = (para(1).runs.iter())
            .filter_map(|r| r.props.link.as_deref())
            .collect();
        assert_eq!(links, ["https://example.com"]);
        let num = para(2).props.num.unwrap();
        assert_eq!(para(3).props.num, Some(num));
        assert!(s.doc().numbering.nums.iter().any(|n| n.id == num.num_id));
        assert_eq!(para(2).plain_text(), "một");
        assert!(matches!(&blocks[4], Block::Table(t) if t.rows[0].cells.len() == 2));
        assert_eq!(s.doc().media.len(), 1);
        assert_eq!(para(5).plain_text().trim_end_matches('\u{FFFC}'), "ảnh");
        s.undo();
        assert_eq!(*s.doc(), *session().doc());
    }

    #[test]
    fn a_heading_of_a_web_page_is_a_heading_of_the_document() {
        let mut s = session();
        s.paste_html("<h2>Mục</h2><p>chữ</p>").unwrap();
        let p = s.doc().sections[0].blocks[0].as_paragraph().unwrap();
        let id = p.props.style.as_deref().unwrap();
        let style = s.doc().style(id).unwrap();
        assert_eq!(style.name, "heading 2");
        assert_eq!(style.rpr, crate::builtin_style("Heading2").unwrap().rpr);
    }

    #[test]
    fn exports_html() {
        let doc = Document::default();
        let p = Paragraph::new(
            ParaProps {
                align: Some(Alignment::Right),
                ..Default::default()
            },
            vec![bo_model::Run::text(
                "a<b",
                RunProps {
                    bold: Some(true),
                    ..Default::default()
                },
            )],
        );
        // Text alone joins other text, in paragraphs it has their formatting.
        let b = Block::Paragraph(p);
        assert!(!to_html(&doc, std::slice::from_ref(&b)).contains("<p"));
        let empty = Block::Paragraph(Paragraph::default());
        let h = to_html(&doc, &[b, empty.clone()]);
        assert!(h.contains("text-align:right"));
        assert!(h.contains("font-weight:bold"));
        assert!(h.contains("a&lt;b"));
        // Our own HTML imports back.
        let back = from_html(&h);
        let blocks = &back.sections[0].blocks;
        assert_eq!(blocks[0].as_paragraph().unwrap().plain_text(), "a<b");
        assert_eq!(blocks[1..], [empty]);
    }

    fn text(s: &str) -> bo_model::Run {
        bo_model::Run::text(s, RunProps::default())
    }

    fn holds(c: RunContent) -> bo_model::Run {
        bo_model::Run {
            props: RunProps::default(),
            content: vec![c],
        }
    }

    fn para(runs: Vec<bo_model::Run>) -> Block {
        Block::Paragraph(Paragraph::new(ParaProps::default(), runs))
    }

    #[test]
    fn fields_are_fields_for_word_processors_and_text_for_browsers() {
        let raw = |x: &str| holds(RunContent::Opaque(bo_model::Raw::new(x, 0)));
        let field = |instr: &str, cached: &str| {
            holds(RunContent::Field {
                instr: instr.into(),
                cached: cached.into(),
                locked: false,
                codes: false,
            })
        };
        let begin = "<w:fldChar w:fldCharType=\"begin\"/>";
        let separate = "<w:fldChar w:fldCharType=\"separate\"/>";
        let end = "<w:fldChar w:fldCharType=\"end\"/>";
        let blocks = [
            para(vec![
                text("Trang "),
                field("PAGE", "1"),
                raw(begin),
                raw("<w:instrText> IF </w:instrText>"),
                field("PAGE", "8"),
                raw(separate),
                text("nội"),
            ]),
            para(vec![text("dung"), raw(end), text(" x")]),
            para(vec![raw(begin), text("lẻ")]),
        ];
        let h = to_html(&Document::default(), &blocks);
        // What browsers show: nothing of the comments.
        let mut shown = String::new();
        let mut rest = h.as_str();
        while let Some((a, b)) = rest.split_once("<!--") {
            shown.push_str(a);
            rest = b.split_once("-->").unwrap().1;
        }
        shown.push_str(rest);
        assert!(!shown.contains("PAGE") && !shown.contains(">8<") && !shown.contains("endif"));
        for (kind, n) in [("begin", 3), ("separator", 3), ("end", 3)] {
            assert_eq!(h.matches(&format!("field-{kind}\"")).count(), n, "{h}");
        }
        let back = from_own_html(&h);
        let first = back.sections[0].blocks[0].as_paragraph().unwrap();
        assert_eq!(first.plain_text(), "Trang 1nội");
    }

    #[test]
    fn a_floating_picture_floats_in_word_processors() {
        let mut doc = Document::default();
        let gif = STANDARD.decode("R0lGODlhAQABAAAAACwAAAAAAQABAAA=").unwrap();
        doc.media.insert("/a.gif".into(), std::sync::Arc::new(gif));
        let mut i = Image {
            media: "/a.gif".into(),
            width: Emu::from_pt(30.0),
            height: Emu::from_pt(20.0),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        };
        let page = |i: &Image| {
            let run = holds(RunContent::Image(Box::new(i.clone())));
            to_html(&doc, &[para(vec![text("a"), run])])
        };
        assert!(!page(&i).contains("vml"));
        i.anchor = Some(Anchor {
            h_relative: "page".into(),
            v_relative: "paragraph".into(),
            x: Emu::from_pt(100.0),
            wrap: Wrap::Square,
            ..Anchor::default()
        });
        let h = page(&i);
        for part in [
            "xmlns:v=",
            "margin-left:100pt;margin-top:0pt;width:30pt;height:20pt",
            "mso-position-horizontal-relative:page;mso-position-vertical-relative:text",
            "<w:wrap type=\"square\"/>",
            "v:shapes=\"bo_1\"",
            // The data is where word processors read it: in the text of the box.
            "<v:textbox inset=\"0,0,0,0\"><div><p style=\"margin:0;line-height:100%;font-size:1pt\"><img src=\"data:image/gif;base64,",
        ] {
            assert!(h.contains(part), "{part}: {h}");
        }
        // One picture for all others.
        assert_eq!(from_own_html(&h).media.len(), 1);
        // The order of the objects, from the lowest behind the text up.
        let order: Vec<i64> = [(true, 7), (true, 251_659_264), (false, 0), (false, 9)]
            .into_iter()
            .map(|(behind, relative_height)| {
                let a = Anchor {
                    behind,
                    relative_height,
                    ..Anchor::default()
                };
                let css = float_style(&a, (i.width, i.height), (i.width, i.height));
                let z = css.split_once("z-index:").unwrap().1;
                z.split(';').next().unwrap().parse().unwrap()
            })
            .collect();
        assert!(
            order.is_sorted() && order[1] < 0 && order[2] > 0,
            "{order:?}"
        );
        // They stand in the page in that order, each once; one in the line keeps its place.
        let named = |name: &str, z: Option<(bool, u32)>| {
            let mut i = i.clone();
            i.description = name.into();
            i.anchor = z.map(|(behind, relative_height)| Anchor {
                behind,
                relative_height,
                ..Anchor::default()
            });
            holds(RunContent::Image(Box::new(i)))
        };
        let h = to_html(
            &doc,
            &[para(vec![
                named("top", Some((false, 9))),
                named("line", None),
                named("back", Some((true, 9))),
                named("low", Some((false, 3))),
            ])],
        );
        let at = |n: &str| {
            let tag = format!("height=\"26\" alt=\"{n}\"");
            assert_eq!(
                h.matches(&format!("{tag} v:shapes")).count()
                    + h.matches(&format!("{tag}>")).count(),
                1,
                "{h}"
            );
            h.rfind(&tag).unwrap()
        };
        assert!(at("back") < at("line") && at("line") < at("low") && at("low") < at("top"));
    }

    #[test]
    fn shapes_and_text_boxes_are_such_in_word_processors() {
        let shape = |preset: &str, text: Option<Vec<Block>>| Image {
            media: String::new(),
            width: Emu::from_pt(100.0),
            height: Emu::from_pt(50.0),
            anchor: Some(Anchor {
                h_relative: "column".into(),
                v_relative: "paragraph".into(),
                x: Emu::from_pt(10.0),
                wrap: Wrap::Square,
                ..Anchor::default()
            }),
            crop: None,
            rotation: 2_700_000,
            description: "a \"b\"".into(),
            shape: Some(Box::new(bo_model::Shape {
                preset: preset.into(),
                fill: Some(bo_model::Color { r: 255, g: 0, b: 0 }),
                line: Some(bo_model::ShapeLine {
                    width: Emu::from_pt(2.0),
                    color: bo_model::Color { r: 0, g: 0, b: 255 },
                    dash: Some("dash".into()),
                }),
                text,
                insets: bo_model::Shape::INSETS,
                ..bo_model::Shape::default()
            })),
            format: None,
            ole: None,
            label: None,
            src: None,
        };
        let page = |i: Image| {
            let run = holds(RunContent::Image(Box::new(i)));
            clip_html(
                &Document::default(),
                &[para(vec![text("a"), run])],
                &[],
                &Drawn::new(),
            )
        };
        let math = "<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>";
        let inside = para(vec![
            text("trong hộp"),
            holds(RunContent::Field {
                instr: "PAGE".into(),
                cached: "7".into(),
                locked: false,
                codes: false,
            }),
            holds(RunContent::Markup(bo_model::Raw::new(math, 0))),
        ]);
        let h = page(shape("roundRect", Some(vec![inside])));
        for part in [
            "<v:roundrect id=\"bo_1\" alt=\"a &quot;b&quot;\" style=\"position:absolute;margin-left:10pt",
            "rotation:45;",
            "arcsize=\"0.16667\" fillcolor=\"#",
            "strokeweight=\"2pt\"><v:stroke dashstyle=\"dash\"/>",
            "<v:textbox style=\"\" inset=\"7.2pt,3.6pt,7.2pt,3.6pt\"><div><p",
            "trong hộp",
            "mso-element:field-begin",
            "<m:oMath>",
            "</div></v:textbox><w:wrap type=\"square\"/></v:roundrect><![endif]-->",
        ] {
            assert!(h.contains(part), "{part}: {h}");
        }
        // One comment around all of it.
        let box_ = h.split_once("<!--[if gte vml 1]>").unwrap().1;
        let box_ = box_.split_once("-->").unwrap().0;
        assert!(box_.ends_with("</v:roundrect><![endif]"), "{h}");
        // Others by their outline.
        let h = page(shape("triangle", None));
        assert!(
            h.contains("coordsize=\"2000,1000\" path=\"m0,1000l1000,0l2000,1000xe\""),
            "{h}"
        );
        assert!(!h.contains("v:textbox"));
        // What this form cannot say stays a picture.
        let mut i = shape("rect", None);
        i.shape.as_mut().unwrap().style = Some(Box::new(bo_model::shape_style::ShapeStyle {
            warp: Some("textWave1".into()),
            ..bo_model::shape_style::ShapeStyle::default()
        }));
        assert!(!page(i).contains("v:rect"));
    }

    #[test]
    fn a_group_is_a_group_in_word_processors() {
        use crate::drawn::{tests::blank, DrawnObject};
        let words = |t: &str| {
            Some(Box::new(bo_model::Shape {
                preset: "rect".into(),
                text: Some(vec![para(vec![text(t)])]),
                insets: bo_model::Shape::INSETS,
                ..bo_model::Shape::default()
            }))
        };
        let member = |t: &str, x: i64, members| {
            let mut image = blank(50.0, 20.0);
            image.shape = words(t);
            Member {
                image,
                at: (x, 0),
                members,
            }
        };
        let mut nested = member("", 635_000, vec![member("hai", 12_700, Vec::new())]);
        nested.image.shape = None;
        let members = vec![member("một", 0, Vec::new()), nested];
        let mut i = blank(100.0, 20.0);
        i.media = bo_model::diagram::group_name("/word", 1);
        i.anchor = Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            ..Anchor::default()
        });
        let png = STANDARD.decode("R0lGODlhAQABAAAAACwAAAAAAQABAAA=").unwrap();
        let one = DrawnObject {
            png: std::sync::Arc::new(png),
            width: i.width,
            height: i.height,
            package: None,
            shape: None,
            members,
        };
        let drawn: Drawn = [(bo_model::fingerprint(&i), one)].into_iter().collect();
        let blocks = [para(vec![
            text("a"),
            holds(RunContent::Image(Box::new(i.clone()))),
        ])];
        let h = clip_html(&Document::default(), &blocks, &[], &drawn);
        assert_eq!(h.matches("<v:group ").count(), 2, "{h}");
        assert_eq!(h.matches("</v:group>").count(), 2, "{h}");
        for part in [
            "coordorigin=\"0,0\" coordsize=\"2000,400\"><v:rect ",
            "position:absolute;left:1000;top:0;width:1000;height:400\" coordorigin",
            "position:absolute;left:20;top:0;width:1000;height:400",
            "một",
            "hai",
            "</v:group><![endif]--><![if !vml]><img ",
        ] {
            assert!(h.contains(part), "{part}: {h}");
        }
    }

    #[test]
    fn equations_of_a_page_are_pasted() {
        let html = "<p class=MsoNormal>a <!--[if gte msEquation 12]><m:oMath><m:sSup><m:sSupPr>\
            <span style='font-size:13pt'><m:ctrlPr></m:ctrlPr></span></m:sSupPr><m:e><i><span lang=VI>\
            <m:r>x</m:r></span></i></m:e><m:sup><i><m:r>2</m:r></i></m:sup></m:sSup></m:oMath>\
            <![endif]--><![if !msEquation]><img src=\"file:///c:/a.png\"><![endif]> b</p>";
        let mut s = session();
        s.paste_html(html).unwrap();
        let p = s.doc().sections[0].blocks[0].as_paragraph().unwrap();
        let math = |c: &RunContent| matches!(c, RunContent::Markup(m) if is_math_xml(&m.xml));
        let all: Vec<_> = p.runs.iter().flat_map(|r| &r.content).collect();
        assert_eq!(all.iter().filter(|c| math(c)).count(), 1, "{all:?}");
    }

    #[test]
    fn spaces_are_kept_for_all_readers() {
        assert_eq!(spaced("a b "), "a b ");
        assert_eq!(spaced(" a <"), "&#32;a &lt;");
        assert_eq!(
            spaced("a   b"),
            "a<span style=\"white-space:pre\">   </span>b"
        );
        let doc = Document::default();
        let all = " va  hai   ba";
        let html = to_html(
            &doc,
            &[para(vec![text("x"), text(all)]), para(vec![text("y")])],
        );
        let back = from_own_html(&html);
        let first = back.sections[0].blocks[0].as_paragraph().unwrap();
        assert_eq!(first.plain_text(), format!("x{all}"));
    }

    #[test]
    fn lists_for_browsers_and_word_processors() {
        let mut doc = Document::default();
        let id = doc.numbering.add_simple_list(false);
        doc.numbering.abstracts[0].levels[0].text = "Mục %1>".into();
        let item = |t: &str, ilvl| {
            let num = Some(NumRef { num_id: id, ilvl });
            let props = ParaProps {
                num,
                ..ParaProps::default()
            };
            Block::Paragraph(Paragraph::new(props, vec![text(t)]))
        };
        let blocks = [
            item("một", 0),
            item("a", 1),
            para(vec![text("giữa")]),
            item("hai", 0),
            para(Vec::new()),
        ];
        let h = to_html(&doc, &blocks);
        assert!(h.contains("mso-level-text:\"Mục %1\\003E\""), "{h}");
        assert!(h.contains("mso-list:l0 level2 lfo1"));
        assert!(h.contains("</li><ol type=\"a\""), "{h}");
        assert!(h.contains("<ol start=\"2\""), "{h}");
        assert_eq!(h.matches("<ol").count(), h.matches("</ol>").count());
        let back = from_html(&h);
        let nums: Vec<_> = (back.sections[0].blocks.iter())
            .map(|b| b.as_paragraph().unwrap().props.num.map(|n| n.ilvl))
            .collect();
        assert_eq!(nums, [Some(0), Some(1), None, Some(0), None]);
    }

    #[test]
    fn what_a_page_for_word_processors_says() {
        let mut doc = Document::default();
        let id = doc.numbering.add_simple_list(false);
        let level = &mut doc.numbering.abstracts[0].levels[0].ppr;
        level.indent_left = Some(Twips(900));
        level.indent_first_line = Some(Twips(-500));
        doc.styles
            .styles
            .push(crate::builtin_style("Heading1").unwrap());
        let mark = |x: &str| holds(RunContent::Markup(bo_model::Raw::new(x, 0)));
        let styled = |style: &str, num: bool, runs| {
            let props = ParaProps {
                style: Some(style.into()).filter(|s: &String| !s.is_empty()),
                num: num.then_some(NumRef {
                    num_id: id,
                    ilvl: 0,
                }),
                ..ParaProps::default()
            };
            Block::Paragraph(Paragraph::new(props, runs))
        };
        let mut contents = styled("", false, vec![text("mục"), holds(RunContent::Tab)]);
        if let Block::Paragraph(p) = &mut contents {
            p.props.tabs = Some(vec![bo_model::TabStop {
                pos: Twips(9060),
                align: TabAlign::Right,
                leader: TabLeader::Dot,
            }]);
        }
        let blocks = [
            contents,
            styled(
                "Heading1",
                true,
                vec![
                    mark("<w:bookmarkStart w:id=\"1\" w:name=\"_Toc1\"/>"),
                    mark("<w:bookmarkStart w:id=\"2\" w:name=\"b\"/>"),
                    text("đề"),
                    mark("<w:bookmarkEnd w:id=\"1\"/>"),
                    text("mục"),
                ],
            ),
            styled(
                "",
                true,
                vec![text("ý"), mark("<w:bookmarkEnd w:id=\"2\"/>")],
            ),
            para(vec![mark("<w:bookmarkStart w:id=\"3\" w:name=\"half\"/>")]),
            para(vec![text("cuối")]),
        ];
        let page = |b: &[Block]| clip_html(&doc, b, &[], &Drawn::new());
        let h = page(&blocks);
        for part in [
            "tab-stops:right dotted 453pt",
            "<a name=\"_Toc1\"></a><a name=\"b\"></a>",
            "<span style=\"mso-bookmark:_Toc1\"><span style=\"mso-bookmark:b\">",
            "margin:0 0 0 9pt",
            "mso-text-indent-alt:-25pt",
            "mso-list:l0 level1 lfo1\"><h1 ",
            "<li class=\"MsoListParagraph\"",
            "font-family:'Times New Roman';font-size:10pt",
            "color:windowtext",
            // The end of the content joins what follows.
            "<span data-bo-open=\"\"><span",
            "</span></span><!--EndFragment--></body></html>",
        ] {
            assert!(h.contains(part), "{part}: {h}");
        }
        assert!(!h.contains("half"));
        assert_eq!(h.matches("mso-bookmark:b\"").count(), 3);
        let back = from_html(&h);
        let all: Vec<_> = (back.sections[0].blocks.iter())
            .map(|b| b.as_paragraph().unwrap())
            .collect();
        assert_eq!(all.len(), 5, "{h}");
        assert_eq!(all[1].props.style.as_deref(), Some("Heading1"));
        assert!(all[1].props.num.is_some() && all[2].props.num.is_some());
        assert_eq!(all[3].plain_text(), "");
        assert_eq!(all[4].plain_text(), "cuối");
        // Empty paragraphs stay empty.
        let back = from_html(&page(&[para(vec![text("a")]), para(vec![]), para(vec![])]));
        let texts: Vec<_> = (back.sections[0].blocks.iter())
            .map(|b| b.as_paragraph().unwrap().plain_text())
            .collect();
        assert_eq!(texts, ["a", "", ""]);
        let breaks = [RunContent::PageBreak, RunContent::ColumnBreak];
        let back = from_html(&page(&[para(breaks.clone().map(holds).into())]));
        let runs = &back.sections[0].blocks[0].as_paragraph().unwrap().runs;
        let all: Vec<_> = runs.iter().flat_map(|r| r.content.clone()).collect();
        assert_eq!(all, breaks);
        let one = from_html(&page(&[para(vec![text("a")]), para(vec![])]));
        assert_eq!(one.sections[0].blocks.len(), 2);
    }

    #[test]
    fn notes_and_equations_go_to_a_page_and_back() {
        let mut doc = Document::default();
        let note = |t: &str| vec![para(vec![holds(RunContent::NoteMark), text(t)])];
        doc.footnotes.insert(5, note(" dưới"));
        doc.endnotes.insert(2, vec![para(vec![text("cuối")])]);
        let math = "<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>";
        let blocks = [
            para(vec![
                text("a"),
                holds(RunContent::FootnoteRef(5)),
                holds(RunContent::EndnoteRef(2)),
                holds(RunContent::Markup(bo_model::Raw::new(math, 0))),
            ]),
            para(Vec::new()),
        ];
        let h = to_html(&doc, &blocks);
        assert!(h.starts_with("<html ") && h.contains("xmlns:m="), "{h}");
        let back = from_html(&h);
        assert_eq!(back.sections[0].blocks.len(), 2, "{back:?}");
        let p = back.sections[0].blocks[0].as_paragraph().unwrap();
        let has = |f: &dyn Fn(&RunContent) -> bool| {
            p.runs
                .iter()
                .flat_map(|r| &r.content)
                .filter(|c| f(c))
                .count()
        };
        assert_eq!(has(&|c| matches!(c, RunContent::FootnoteRef(_))), 1);
        assert_eq!(has(&|c| matches!(c, RunContent::EndnoteRef(_))), 1);
        assert_eq!(
            has(&|c| matches!(c, RunContent::Markup(m) if is_math_xml(&m.xml))),
            1
        );
        let first = |m: &BTreeMap<i32, Vec<Block>>| {
            let b = m.values().next().unwrap();
            b[0].as_paragraph().unwrap().plain_text()
        };
        assert!(first(&back.footnotes).ends_with(" dưới"));
        assert!(first(&back.endnotes).ends_with("cuối"));
    }

    #[test]
    fn comments_go_to_a_page_and_back() {
        let comment = |id: i32, text_: &str, parent: Option<&str>| Comment {
            id,
            author: "Hoa O'Bình".into(),
            initials: Some("HB".into()),
            date: Some("2026-01-05T09:30:00Z".into()),
            blocks: vec![para(vec![text(text_)])],
            para_id: Some(format!("{id:08X}")),
            parent_para_id: parent.map(str::to_owned),
            done: false,
            durable_id: None,
            task: None,
        };
        let list = [comment(7, "xem", None), comment(8, "rồi", Some("00000007"))];
        let blocks = [
            para(vec![
                text("một "),
                holds(RunContent::CommentStart(7)),
                text("hai"),
            ]),
            para(vec![
                text("ba"),
                holds(RunContent::CommentEnd(7)),
                holds(RunContent::CommentRef(7)),
                text(" bốn"),
            ]),
            para(Vec::new()),
        ];
        let doc = Document::default();
        assert!(!to_html(&doc, &blocks).contains("xem"));
        let h = clip_html(&doc, &blocks, &list, &Drawn::new());
        assert!(h.contains("mso-comment-continuation:1"), "{h}");
        assert!(h.contains("mso-comment-parent:1"), "{h}");
        let back = from_html(&h);
        assert_eq!(back.comments.len(), 2, "{h}");
        let c = &back.comments[0];
        assert_eq!(c.author, "Hoa O\u{2019}Bình");
        assert_eq!(c.initials.as_deref(), Some("HB"));
        assert_eq!(c.date.as_deref(), Some("2026-01-05T09:30:00Z"));
        assert_eq!(c.text(), "xem");
        assert_eq!(back.comments[1].parent_para_id, c.para_id);
        let marks: Vec<Vec<RunContent>> = (back.sections[0].blocks.iter())
            .map(|b| {
                let runs = &b.as_paragraph().unwrap().runs;
                (runs.iter().flat_map(|r| r.content.clone()))
                    .filter(|c| !matches!(c, RunContent::Text(_)))
                    .collect()
            })
            .collect();
        assert_eq!(marks[0], [RunContent::CommentStart(1)]);
        assert_eq!(
            marks[1][..2],
            [RunContent::CommentEnd(1), RunContent::CommentRef(1)]
        );
    }

    #[test]
    fn tolerates_garbage() {
        for h in ["", "<<<>>>", "plain &bogus; text", "<table><td><ul><li>"] {
            session().paste_html(h).unwrap();
        }
    }
}
