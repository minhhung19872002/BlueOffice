//! RTF → document.

use bo_model::{
    AbstractNum, Alignment, Block, Border, Borders, Cell, CellProps, CellVAlign, Color, Document,
    Emu, HalfPoints, HeightRule, Image, Level, LineSpacing, Num, NumFormat, NumRef, ParaProps,
    Paragraph, Row, RowProps, Run, RunContent, RunProps, Section, Style, StyleKind, TabAlign,
    TabLeader, TabStop, Table, TableProps, TableWidth, Twips, Underline, VMerge, VertAlign,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Deepest nesting of groups that is followed; what is deeper is left out.
const MAX_GROUPS: usize = 512;
/// Deepest nesting of tables.
const MAX_TABLES: usize = 20;
/// Most cells of a row.
const MAX_CELLS: usize = 63;
/// Code page standing for the characters of a symbol font.
const SYMBOL: u16 = 42;
/// Lists made of the old `\pn` groups get numbers from here on.
const OLD_LISTS: i32 = 100_000;

/// A picture as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// File extension (`png`, `jpeg`, `emf`, `wmf`).
    pub ext: &'static str,
    /// The file.
    pub bytes: Vec<u8>,
    /// Width it is shown with.
    pub width: Twips,
    /// Height it is shown with.
    pub height: Twips,
}

/// Where text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dest {
    Body,
    Skip,
    Fonts,
    Colors,
    Styles,
    Lists,
    LevelText,
    Overrides,
    FieldCode,
    Pict,
    OldList,
    /// `\nesttableprops`: the properties of a nested row.
    NestedRow,
    Note {
        endnote: bool,
    },
    Field,
}

/// A border the next border words are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    None,
    Para(u8),
    Row(u8),
    Cell(u8),
}

#[derive(Clone)]
struct State {
    dest: Dest,
    /// The group is the one that started `dest`.
    owner: bool,
    /// Unicode characters are followed by this many for older readers (`\uc`).
    uc: usize,
    cp: u16,
    ch: RunProps,
    pa: ParaProps,
    /// `\sl`, `\slmult`.
    line: (i32, bool),
    style: i32,
    in_table: bool,
    itap: usize,
    list: Option<i32>,
    ilvl: u8,
    tab: (TabAlign, TabLeader),
    deleted: bool,
}

#[derive(Default, Clone)]
struct CellDef {
    right: i32,
    props: CellProps,
    /// `\clmrg`: part of the cell before it.
    merged: bool,
}

#[derive(Default, Clone)]
struct RowDef {
    left: i32,
    gap: Option<i32>,
    props: RowProps,
    align: Option<Alignment>,
    borders: Borders,
    cells: Vec<CellDef>,
    next: CellDef,
}

/// A table being read.
#[derive(Default)]
struct Open {
    rows: Vec<(RowDef, Vec<Vec<Block>>)>,
    cells: Vec<Vec<Block>>,
    cell: Vec<Block>,
}

/// Text being read: the body or a note.
#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    tables: Vec<Open>,
    runs: Vec<Run>,
}

#[derive(Default)]
struct Pict {
    ext: Option<&'static str>,
    bytes: Vec<u8>,
    half: Option<u8>,
    goal: (i32, i32),
    size: (i32, i32),
    scale: (i32, i32),
}

struct Reader {
    doc: Document,
    st: State,
    stack: Vec<State>,
    /// Groups deeper than [`MAX_GROUPS`].
    too_deep: usize,
    flows: Vec<Flow>,
    fonts: HashMap<i32, (String, u16)>,
    font: i32,
    default_font: i32,
    ansi: u16,
    name: String,
    colors: Vec<Option<Color>>,
    color: Option<Color>,
    styles: HashMap<i32, String>,
    style: i32,
    list: Option<AbstractNum>,
    /// `\listid` → index in the lists.
    lists: HashMap<i32, i32>,
    list_id: i32,
    fields: Vec<String>,
    pict: Pict,
    pictures: Vec<Picture>,
    row: RowDef,
    nested: RowDef,
    edge: Edge,
    old: Option<NumFormat>,
    /// Bytes of the code page of the font, not decoded yet.
    raw: Vec<u8>,
    /// UTF-16 units not decoded yet.
    wide: Vec<u16>,
    /// Characters left out after `\u`.
    skip: usize,
    star: bool,
}

fn default_state() -> State {
    State {
        dest: Dest::Body,
        owner: false,
        uc: 1,
        cp: 1252,
        ch: RunProps::default(),
        pa: ParaProps::default(),
        line: (0, false),
        style: 0,
        in_table: false,
        itap: 0,
        list: None,
        ilvl: 0,
        tab: (TabAlign::Left, TabLeader::None),
        deleted: false,
    }
}

/// Reads RTF. The content ends with an empty paragraph when its last paragraph has ended.
pub fn read(bytes: &[u8]) -> Document {
    let mut r = Reader::new();
    r.run(bytes);
    r.finish()
}

/// The pictures of RTF in the order of the text.
pub fn pictures(bytes: &[u8]) -> Vec<Picture> {
    let mut r = Reader::new();
    r.run(bytes);
    r.pictures
}

/// Code page of a `\fcharset`.
fn charset(n: i32, ansi: u16) -> u16 {
    match n {
        0 => 1252,
        2 => SYMBOL,
        77 => 10_000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => ansi,
    }
}

fn hex(b: u8) -> Option<u8> {
    char::from(b)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// The address of a `HYPERLINK` field (ECMA-376 Part 1, §17.16.5.25), of kinds that open a page,
/// a message or a place in the document.
fn link_of(code: &str) -> Option<String> {
    let rest = code.trim();
    let word = rest.get(..9)?;
    if !word.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    let mut parts = Vec::new();
    let mut rest = rest[9..].trim_start();
    while !rest.is_empty() {
        if let Some(q) = rest.strip_prefix('"') {
            let (a, b) = q.split_once('"').unwrap_or((q, ""));
            parts.push((true, a));
            rest = b.trim_start();
        } else {
            let (a, b) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            parts.push((false, a));
            rest = b.trim_start();
        }
    }
    let mut url = String::new();
    let mut place = None;
    let mut it = parts.into_iter();
    while let Some((quoted, p)) = it.next() {
        match (quoted, p) {
            (false, "\\l") => place = it.next().map(|x| x.1.to_owned()),
            (false, "\\o" | "\\t") => {
                it.next();
            }
            (false, p) if p.starts_with('\\') => {}
            (_, p) if url.is_empty() => p.clone_into(&mut url),
            _ => {}
        }
    }
    let low = url.to_ascii_lowercase();
    let known = ["http://", "https://", "mailto:", "ftp://", "tel:"];
    if !url.is_empty() && !known.iter().any(|k| low.starts_with(k)) {
        return None;
    }
    if let Some(p) = place.filter(|p| !p.is_empty()) {
        url.push('#');
        url.push_str(&p);
    }
    (!url.is_empty()).then_some(url)
}

fn twips(n: i32) -> Twips {
    Twips(n.clamp(-31_680, 31_680))
}

impl Reader {
    fn new() -> Reader {
        Reader {
            doc: Document::default(),
            st: default_state(),
            stack: Vec::new(),
            too_deep: 0,
            flows: vec![Flow::default()],
            fonts: HashMap::new(),
            font: 0,
            default_font: 0,
            ansi: 1252,
            name: String::new(),
            colors: Vec::new(),
            color: None,
            styles: HashMap::new(),
            style: 0,
            list: None,
            lists: HashMap::new(),
            list_id: 0,
            fields: Vec::new(),
            pict: Pict::default(),
            pictures: Vec::new(),
            row: RowDef::default(),
            nested: RowDef::default(),
            edge: Edge::None,
            old: None,
            raw: Vec::new(),
            wide: Vec::new(),
            skip: 0,
            star: false,
        }
    }

    // -------------------------------------------------------------- syntax

    fn run(&mut self, b: &[u8]) {
        let mut i = 0;
        while let Some(&c) = b.get(i) {
            i += 1;
            match c {
                b'{' => {
                    self.flush();
                    self.skip = 0;
                    self.star = false;
                    if self.stack.len() >= MAX_GROUPS {
                        self.too_deep += 1;
                    } else {
                        self.stack.push(self.st.clone());
                        self.st.owner = false;
                    }
                }
                b'}' => {
                    self.flush();
                    self.skip = 0;
                    self.star = false;
                    if self.too_deep > 0 {
                        self.too_deep -= 1;
                    } else {
                        self.close();
                        if self.stack.is_empty() {
                            return;
                        }
                    }
                }
                b'\r' | b'\n' | 0 => {}
                b'\\' => i = self.control(b, i),
                c => self.byte(c),
            }
        }
        self.flush();
    }

    /// A control word or symbol at `i`, after its backslash; returns where the text goes on.
    fn control(&mut self, b: &[u8], mut i: usize) -> usize {
        let Some(&c) = b.get(i) else { return i };
        if !c.is_ascii_alphabetic() {
            i += 1;
            match c {
                b'\'' => {
                    let v = b
                        .get(i)
                        .copied()
                        .and_then(hex)
                        .zip(b.get(i + 1).copied().and_then(hex));
                    if let Some((h, l)) = v {
                        self.byte(h * 16 + l);
                        i += 2;
                    }
                }
                b'\\' | b'{' | b'}' => self.byte(c),
                b'*' => self.star = true,
                b'~' => self.special("\u{a0}"),
                b'_' => self.content(RunContent::NoBreakHyphen),
                b'-' => self.content(RunContent::SoftHyphen),
                b'\r' | b'\n' => self.word("par", None),
                b'\t' => self.word("tab", None),
                _ => {}
            }
            return i;
        }
        let from = i;
        while b.get(i).is_some_and(u8::is_ascii_alphabetic) {
            i += 1;
        }
        let word = std::str::from_utf8(&b[from..i]).unwrap_or("");
        let mut end = i;
        let minus = b.get(end) == Some(&b'-') && b.get(end + 1).is_some_and(u8::is_ascii_digit);
        end += usize::from(minus);
        let mut n: Option<i64> = None;
        while let Some(d) = b.get(end).filter(|d| d.is_ascii_digit()) {
            let v = n.unwrap_or(0) * 10 + i64::from(d - b'0');
            n = Some(v.min(i64::from(i32::MAX)));
            end += 1;
        }
        i = end + usize::from(b.get(end) == Some(&b' '));
        let n = n.map(|n| i32::try_from(if minus { -n } else { n }).unwrap_or(0));
        if word == "bin" {
            let len = usize::try_from(n.unwrap_or(0)).unwrap_or(0);
            let to = i.saturating_add(len).min(b.len());
            if self.live() && self.st.dest == Dest::Pict {
                self.pict.bytes.extend_from_slice(&b[i..to]);
            }
            return to;
        }
        self.word(word, n);
        i
    }

    fn live(&self) -> bool {
        self.too_deep == 0 && self.st.dest != Dest::Skip
    }

    /// A byte of text.
    fn byte(&mut self, c: u8) {
        if !self.live() {
            return;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        if self.st.dest == Dest::Pict {
            if let Some(d) = hex(c) {
                match self.pict.half.take() {
                    Some(h) => self.pict.bytes.push(h * 16 + d),
                    None => self.pict.half = Some(d),
                }
            }
            return;
        }
        if !self.wide.is_empty() {
            self.flush();
        }
        self.raw.push(c);
    }

    /// Decodes what was read of the text.
    fn flush(&mut self) {
        if !self.raw.is_empty() {
            let raw = std::mem::take(&mut self.raw);
            // Names of fonts are plain text whatever the font holds.
            let shown = matches!(self.st.dest, Dest::Body | Dest::Field | Dest::Note { .. });
            let text = if self.st.cp == SYMBOL && shown {
                let up = |b: u8| char::from_u32(0xF000 + u32::from(b)).unwrap_or(' ');
                raw.iter()
                    .map(|&b| if b > 32 { up(b) } else { ' ' })
                    .collect()
            } else {
                (bo_encoding::codepage::decode(&raw, self.st.cp))
                    .or_else(|| bo_encoding::codepage::decode(&raw, 1252))
                    .unwrap_or_default()
            };
            self.text(&text);
        }
        if !self.wide.is_empty() {
            let wide = std::mem::take(&mut self.wide);
            self.text(&String::from_utf16_lossy(&wide));
        }
    }

    fn special(&mut self, t: &str) {
        self.flush();
        if self.skip > 0 {
            self.skip -= 1;
        } else if self.live() {
            self.text(t);
        }
    }

    fn text(&mut self, t: &str) {
        match self.st.dest {
            Dest::Body | Dest::Field | Dest::Note { .. } => {
                let t: String = t.chars().filter(|c| !c.is_control()).collect();
                if !t.is_empty() {
                    self.content(RunContent::Text(t));
                }
            }
            Dest::Fonts | Dest::Styles => {
                for c in t.chars() {
                    if c != ';' {
                        self.name.push(c);
                        continue;
                    }
                    let name = std::mem::take(&mut self.name).trim().to_owned();
                    if self.st.dest == Dest::Fonts {
                        let cp = self.st.cp;
                        self.fonts.insert(self.font, (name, cp));
                    } else {
                        self.styles.insert(self.style, name);
                    }
                }
            }
            Dest::Colors => {
                for _ in t.matches(';') {
                    self.colors.push(self.color.take());
                }
            }
            Dest::LevelText => self.name.push_str(t),
            Dest::FieldCode => {
                if let Some(f) = self.fields.last_mut() {
                    f.push_str(t);
                }
            }
            _ => {}
        }
    }

    // -------------------------------------------------------------- groups

    fn enter(&mut self, dest: Dest) {
        self.st.dest = dest;
        self.st.owner = true;
    }

    fn close(&mut self) {
        let Some(outer) = self.stack.pop() else {
            return;
        };
        let inner = std::mem::replace(&mut self.st, outer);
        if !inner.owner {
            return;
        }
        match inner.dest {
            Dest::LevelText => {
                let text = std::mem::take(&mut self.name);
                let level = self.list.as_mut().and_then(|l| l.levels.last_mut());
                if let Some(l) = level {
                    // The first character is the length, a small one stands for a level.
                    let mut out = String::new();
                    for c in text.trim_end_matches(';').chars().skip(1) {
                        match u32::from(c) {
                            n @ 0..=8 => out.push_str(&format!("%{}", n + 1)),
                            _ => out.push(c),
                        }
                    }
                    l.text = out;
                    l.rpr.font.clone_from(&inner.ch.font);
                }
            }
            Dest::Pict => self.end_picture(),
            Dest::Field => {
                self.fields.pop();
            }
            Dest::OldList => {
                if let Some(f) = self.old.take() {
                    self.st.list = Some(self.old_list(f));
                    self.st.ilvl = 0;
                }
            }
            Dest::Note { endnote } => {
                let depth = self.flows.len();
                if depth < 2 {
                    return;
                }
                if self.flows.last().is_some_and(|f| !f.runs.is_empty()) {
                    self.paragraph(&inner);
                }
                self.close_tables(0);
                let mut blocks = self.flows.pop().unwrap_or_default().blocks;
                if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
                    blocks.push(Block::Paragraph(Paragraph::default()));
                }
                let notes = if endnote {
                    &mut self.doc.endnotes
                } else {
                    &mut self.doc.footnotes
                };
                let id = notes.keys().copied().max().unwrap_or(0) + 1;
                notes.insert(id, blocks);
                self.content(if endnote {
                    RunContent::EndnoteRef(id)
                } else {
                    RunContent::FootnoteRef(id)
                });
            }
            _ => {}
        }
    }

    /// The list for paragraphs with an old `\pn` group.
    fn old_list(&mut self, format: NumFormat) -> i32 {
        let found = (self.doc.numbering.abstracts.iter())
            .position(|a| a.id >= OLD_LISTS && a.levels[0].format == format);
        let id = OLD_LISTS
            + i32::try_from(found.unwrap_or(self.doc.numbering.abstracts.len())).unwrap_or(0);
        if found.is_none() {
            let bullet = format == NumFormat::Bullet;
            let mut l = level(0);
            l.format = format;
            l.text = if bullet { "\u{2022}" } else { "%1." }.into();
            l.ppr.indent_left = Some(Twips(720));
            l.ppr.indent_first_line = Some(Twips(-360));
            self.doc.numbering.abstracts.push(AbstractNum {
                id,
                levels: vec![l],
            });
            self.doc.numbering.nums.push(Num {
                id,
                abstract_id: id,
                start_overrides: Vec::new(),
            });
        }
        id
    }

    // -------------------------------------------------------------- content

    fn flow(&mut self) -> &mut Flow {
        if self.flows.is_empty() {
            self.flows.push(Flow::default());
        }
        let last = self.flows.len() - 1;
        &mut self.flows[last]
    }

    fn content(&mut self, c: RunContent) {
        self.flush();
        let body = matches!(self.st.dest, Dest::Body | Dest::Field | Dest::Note { .. });
        if !body || self.too_deep > 0 || self.st.deleted {
            return;
        }
        let props = self.st.ch.clone();
        let runs = &mut self.flow().runs;
        match runs.last_mut().filter(|r| r.props == props) {
            Some(r) => match (r.content.last_mut(), c) {
                (Some(RunContent::Text(a)), RunContent::Text(b)) => a.push_str(&b),
                (_, c) => r.content.push(c),
            },
            None => runs.push(Run {
                props,
                content: vec![c],
            }),
        }
    }

    /// Ends the paragraph as `st` formats it.
    fn paragraph(&mut self, st: &State) {
        let mut props = st.pa.clone();
        props.line_spacing = Some(match st.line {
            (0, _) => LineSpacing::Auto(240),
            (n, true) => LineSpacing::Auto(n.unsigned_abs().min(31_680)),
            (n, false) if n < 0 => LineSpacing::Exact(twips(-n)),
            (n, false) => LineSpacing::AtLeast(twips(n)),
        });
        if let Some(id) = st.list {
            if self.doc.numbering.nums.iter().any(|n| n.id == id) {
                props.num = Some(NumRef {
                    num_id: id,
                    ilvl: st.ilvl.min(8),
                });
            }
        }
        // Only the headings: other names are those of the program that wrote them.
        let name = self.styles.get(&st.style).map(|n| n.to_ascii_lowercase());
        let heading = name.as_deref().and_then(|n| n.strip_prefix("heading "));
        if let Some(n) = heading.and_then(|n| n.parse::<u8>().ok()) {
            if (1..=9).contains(&n) {
                props.style = Some(format!("Heading{n}"));
            }
        }
        let depth = if st.in_table {
            st.itap.clamp(1, MAX_TABLES)
        } else {
            0
        };
        let runs = std::mem::take(&mut self.flow().runs);
        self.close_tables(depth);
        let flow = self.flow();
        while flow.tables.len() < depth {
            flow.tables.push(Open::default());
        }
        let p = Block::Paragraph(Paragraph::new(props, runs));
        match flow.tables.last_mut() {
            Some(t) => t.cell.push(p),
            None => flow.blocks.push(p),
        }
    }

    /// Ends the tables deeper than `depth`.
    fn close_tables(&mut self, depth: usize) {
        let flow = self.flow();
        while flow.tables.len() > depth {
            let Some(mut t) = flow.tables.pop() else {
                return;
            };
            // Cells without the end of their row.
            if !t.cell.is_empty() {
                let c = std::mem::take(&mut t.cell);
                t.cells.push(c);
            }
            if !t.cells.is_empty() {
                let c = std::mem::take(&mut t.cells);
                t.rows.push((RowDef::default(), c));
            }
            if let Some(b) = table(t) {
                match flow.tables.last_mut() {
                    Some(t) => t.cell.push(b),
                    None => flow.blocks.push(b),
                }
            }
        }
    }

    fn end_cell(&mut self, depth: usize) {
        let mut st = self.st.clone();
        st.in_table = true;
        st.itap = depth;
        self.paragraph(&st);
        if let Some(t) = self.flow().tables.last_mut() {
            let c = std::mem::take(&mut t.cell);
            if t.cells.len() < MAX_CELLS {
                t.cells.push(c);
            } else if let Some(last) = t.cells.last_mut() {
                last.extend(c);
            }
        }
    }

    fn end_row(&mut self, depth: usize) {
        self.close_tables(depth);
        let def = if depth > 1 {
            self.nested.clone()
        } else {
            self.row.clone()
        };
        let flow = self.flow();
        if flow.tables.len() != depth {
            return;
        }
        if let Some(t) = flow.tables.last_mut() {
            let mut cells = std::mem::take(&mut t.cells);
            if !t.cell.is_empty() {
                cells.push(std::mem::take(&mut t.cell));
            }
            if !cells.is_empty() {
                t.rows.push((def, cells));
            }
        }
    }

    fn end_picture(&mut self) {
        let p = std::mem::take(&mut self.pict);
        let Some(ext) = p.ext.filter(|_| !p.bytes.is_empty()) else {
            return;
        };
        let side = |goal: i32, size: i32, scale: i32| {
            // Without a goal the size is in pixels, for metafiles in 1/100 mm.
            let px = if ext.ends_with("mf") {
                i64::from(size) * 1440 / 2540
            } else {
                i64::from(size) * 15
            };
            let w = if goal > 0 { i64::from(goal) } else { px };
            let scale = if scale > 0 { i64::from(scale) } else { 100 };
            i32::try_from((w * scale / 100).clamp(15, 31_680)).unwrap_or(1440)
        };
        let (w, h) = (
            side(p.goal.0, p.size.0, p.scale.0),
            side(p.goal.1, p.size.1, p.scale.1),
        );
        let bytes = if ext == "wmf" && !p.bytes.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
            placeable(&p.bytes, w, h)
        } else {
            p.bytes
        };
        let known = match ext {
            "png" => bytes.starts_with(b"\x89PNG"),
            "jpeg" => bytes.starts_with(&[0xFF, 0xD8]),
            "emf" => bytes.starts_with(&[1, 0, 0, 0]),
            _ => true,
        };
        if !known {
            return;
        }
        let name = format!("/word/media/image{}.{ext}", self.pictures.len() + 1);
        self.doc.media.insert(name.clone(), Arc::new(bytes.clone()));
        self.pictures.push(Picture {
            ext,
            bytes,
            width: Twips(w),
            height: Twips(h),
        });
        let emu = |t: i32| Emu(i64::from(t) * 635);
        self.content(RunContent::Image(Box::new(Image {
            label: None,
            media: name,
            width: emu(w),
            height: emu(h),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            src: None,
        })));
    }

    // -------------------------------------------------------------- words

    fn word(&mut self, w: &str, n: Option<i32>) {
        // `\u` and what stands for it belong together.
        if w == "u" {
            if !self.raw.is_empty() {
                self.flush();
            }
            if self.live() && self.st.dest != Dest::Pict {
                // Negative for units from 0x8000 on.
                self.wide.push((n.unwrap_or(0) & 0xFFFF) as u16);
                self.skip = self.st.uc;
            }
            return;
        }
        self.flush();
        self.skip = 0;
        let star = std::mem::take(&mut self.star);
        if !self.live() {
            return;
        }
        if self.destination(w, n) {
            return;
        }
        if star {
            // A group this reader does not know.
            self.enter(Dest::Skip);
            return;
        }
        let v = n.unwrap_or(0);
        let on = n != Some(0);
        match self.st.dest {
            Dest::Colors => {
                let c = self.color.get_or_insert(Color::BLACK);
                let v = v.clamp(0, 255) as u8;
                match w {
                    "red" => c.r = v,
                    "green" => c.g = v,
                    "blue" => c.b = v,
                    _ => {}
                }
            }
            Dest::Fonts => match w {
                "f" => {
                    self.font = v;
                    self.st.cp = self.ansi;
                }
                "fcharset" => self.st.cp = charset(v, self.ansi),
                "cpg" => self.st.cp = u16::try_from(v).unwrap_or(self.ansi),
                _ => {}
            },
            Dest::Styles => match w {
                "s" => self.style = v,
                // Other kinds of styles have numbers of their own.
                "cs" | "ds" | "ts" => self.style = -1 - v.max(0),
                _ => {}
            },
            Dest::Pict => match w {
                "pngblip" => self.pict.ext = Some("png"),
                "jpegblip" => self.pict.ext = Some("jpeg"),
                "emfblip" => self.pict.ext = Some("emf"),
                "wmetafile" => self.pict.ext = Some("wmf"),
                "picw" => self.pict.size.0 = v,
                "pich" => self.pict.size.1 = v,
                "picwgoal" => self.pict.goal.0 = v,
                "pichgoal" => self.pict.goal.1 = v,
                "picscalex" => self.pict.scale.0 = v,
                "picscaley" => self.pict.scale.1 = v,
                _ => {}
            },
            Dest::OldList => {
                self.old = Some(match w {
                    "pnlvlblt" => NumFormat::Bullet,
                    "pndec" | "pnlvlbody" => NumFormat::Decimal,
                    "pnlcltr" => NumFormat::LowerLetter,
                    "pnucltr" => NumFormat::UpperLetter,
                    "pnlcrm" => NumFormat::LowerRoman,
                    "pnucrm" => NumFormat::UpperRoman,
                    _ => return,
                });
            }
            Dest::Overrides => match w {
                "listid" => self.list_id = v,
                "ls" if self.doc.numbering.nums.iter().all(|x| x.id != v) => {
                    if let Some(&a) = self.lists.get(&self.list_id) {
                        self.doc.numbering.nums.push(Num {
                            id: v,
                            abstract_id: a,
                            start_overrides: Vec::new(),
                        });
                    }
                }
                _ => {}
            },
            Dest::Lists => self.list_word(w, v),
            Dest::Skip | Dest::FieldCode | Dest::LevelText => {
                if w == "f" {
                    self.char_word(w, n, v, on);
                }
            }
            Dest::NestedRow => {
                if w == "nestrow" {
                    let depth = self.flow().tables.len();
                    if depth > 1 {
                        self.end_row(depth);
                    }
                } else {
                    self.row_word(w, v, on);
                }
            }
            Dest::Body | Dest::Field | Dest::Note { .. } => self.body_word(w, n, v, on),
        }
    }

    /// Words that start a destination.
    fn destination(&mut self, w: &str, n: Option<i32>) -> bool {
        let dest = match w {
            "fonttbl" => Dest::Fonts,
            "colortbl" => Dest::Colors,
            "stylesheet" => Dest::Styles,
            "listtable" => Dest::Lists,
            "listoverridetable" => Dest::Overrides,
            "leveltext" => {
                self.name.clear();
                Dest::LevelText
            }
            "field" => {
                self.fields.push(String::new());
                Dest::Field
            }
            "fldinst" => Dest::FieldCode,
            "fldrslt" => {
                // The code comes before the result.
                if let Some(l) = self.fields.last().and_then(|f| link_of(f)) {
                    self.st.ch.link = Some(l);
                }
                self.st.dest = Dest::Body;
                return true;
            }
            "pict" => {
                self.pict = Pict::default();
                Dest::Pict
            }
            "pn" => {
                self.old = None;
                Dest::OldList
            }
            "nesttableprops" => Dest::NestedRow,
            "footnote" => {
                if self.flows.len() > 1 {
                    Dest::Skip
                } else {
                    self.flows.push(Flow::default());
                    self.pard();
                    Dest::Note { endnote: false }
                }
            }
            "ftnalt" => {
                if let Dest::Note { endnote } = &mut self.st.dest {
                    *endnote = true;
                }
                return true;
            }
            // Text all the same.
            "shppict" | "result" | "objattph" => return true,
            "info" | "header" | "headerl" | "headerr" | "headerf" | "footer" | "footerl"
            | "footerr" | "footerf" | "nonshppict" | "nonesttables" | "listtext" | "pntext"
            | "pntxtb" | "pntxta" | "objdata" | "objclass" | "listname" | "levelnumbers"
            | "falt" | "panose" | "themedata" | "colorschememapping" | "datastore"
            | "latentstyles" | "generator" | "xmlnstbl" | "rsidtbl" | "mmathPr" | "bkmkstart"
            | "bkmkend" | "atnid" | "atnauthor" | "annotation" | "atrfstart" | "atrfend"
            | "shpinst" | "revtbl" | "filetbl" | "listpicture" | "tc" | "xe" | "ftnsep"
            | "ftnsepc" | "aftnsep" | "aftnsepc" => Dest::Skip,
            "ansicpg" => {
                self.ansi = n.and_then(|n| u16::try_from(n).ok()).unwrap_or(1252);
                self.st.cp = self.ansi;
                return true;
            }
            "deff" => {
                self.default_font = n.unwrap_or(0);
                return true;
            }
            "uc" => {
                self.st.uc = usize::try_from(n.unwrap_or(1)).unwrap_or(1).min(8);
                return true;
            }
            _ => return false,
        };
        self.enter(dest);
        true
    }

    fn list_word(&mut self, w: &str, v: i32) {
        if w == "list" {
            let id = i32::try_from(self.doc.numbering.abstracts.len()).unwrap_or(0);
            self.list = Some(AbstractNum {
                id,
                levels: Vec::new(),
            });
            return;
        }
        let Some(list) = &mut self.list else { return };
        match w {
            "listlevel" if list.levels.len() < 9 => {
                let n = list.levels.len() as u8;
                list.levels.push(level(n));
            }
            "listid" => {
                if let Some(mut l) = self.list.take() {
                    if l.levels.is_empty() {
                        l.levels.push(level(0));
                    }
                    self.lists.insert(v, l.id);
                    self.doc.numbering.abstracts.push(l);
                }
            }
            _ => {
                let Some(l) = list.levels.last_mut() else {
                    return;
                };
                match w {
                    "levelnfc" | "levelnfcn" => {
                        l.format = match v {
                            1 => NumFormat::UpperRoman,
                            2 => NumFormat::LowerRoman,
                            3 => NumFormat::UpperLetter,
                            4 => NumFormat::LowerLetter,
                            22 => NumFormat::DecimalZero,
                            23 => NumFormat::Bullet,
                            255 => NumFormat::None,
                            _ => NumFormat::Decimal,
                        }
                    }
                    "levelstartat" => l.start = v.max(0),
                    "leveljc" | "leveljcn" => {
                        l.align = match v {
                            1 => Alignment::Center,
                            2 => Alignment::Right,
                            _ => Alignment::Left,
                        }
                    }
                    "levelfollow" => {
                        l.suffix = ["tab", "space", "nothing"]
                            .get(usize::try_from(v).unwrap_or(0))
                            .map_or_else(|| "tab".to_owned(), |s| (*s).to_owned());
                    }
                    "li" | "lin" => l.ppr.indent_left = Some(twips(v)),
                    "fi" => l.ppr.indent_first_line = Some(twips(v)),
                    "f" => l.rpr.font = self.fonts.get(&v).map(|f| f.0.clone()),
                    _ => {}
                }
            }
        }
    }

    fn pard(&mut self) {
        self.st.pa = ParaProps {
            align: Some(Alignment::Left),
            indent_left: Some(Twips(0)),
            indent_right: Some(Twips(0)),
            indent_first_line: Some(Twips(0)),
            space_before: Some(Twips(0)),
            space_after: Some(Twips(0)),
            ..ParaProps::default()
        };
        self.st.line = (0, false);
        self.st.style = 0;
        self.st.in_table = false;
        self.st.itap = 0;
        self.st.list = None;
        self.st.ilvl = 0;
        self.st.tab = (TabAlign::Left, TabLeader::None);
        self.edge = Edge::None;
    }

    fn plain(&mut self) {
        self.st.ch = RunProps {
            link: self.st.ch.link.take(),
            size: Some(HalfPoints(24)),
            ..RunProps::default()
        };
        self.st.deleted = false;
        self.set_font(self.default_font);
    }

    fn set_font(&mut self, f: i32) {
        let Some((name, cp)) = self.fonts.get(&f) else {
            return;
        };
        self.st.cp = *cp;
        if !name.is_empty() {
            self.st.ch.font = Some(name.clone());
            self.st.ch.font_h_ansi = Some(name.clone());
        }
    }

    fn color(&self, v: i32) -> Option<Color> {
        let i = usize::try_from(v).ok()?;
        self.colors.get(i).copied().flatten()
    }

    fn body_word(&mut self, w: &str, n: Option<i32>, v: i32, on: bool) {
        let text = match w {
            "par" | "sect" => {
                let st = self.st.clone();
                self.paragraph(&st);
                return;
            }
            "cell" => return self.end_cell(1),
            "nestcell" => {
                let depth = self.st.itap.clamp(2, MAX_TABLES);
                return self.end_cell(depth);
            }
            "row" => return self.end_row(1),
            "pard" => return self.pard(),
            "plain" => return self.plain(),
            "tab" => return self.content(RunContent::Tab),
            "line" | "softline" => return self.content(RunContent::LineBreak),
            "page" => return self.content(RunContent::PageBreak),
            "column" => return self.content(RunContent::ColumnBreak),
            "chftn" => {
                if self.flows.len() > 1 {
                    self.content(RunContent::NoteMark);
                }
                return;
            }
            "emdash" => "\u{2014}",
            "endash" => "\u{2013}",
            "bullet" => "\u{2022}",
            "lquote" => "\u{2018}",
            "rquote" => "\u{2019}",
            "ldblquote" => "\u{201c}",
            "rdblquote" => "\u{201d}",
            "emspace" => "\u{2003}",
            "enspace" => "\u{2002}",
            "qmspace" => "\u{2005}",
            "zwj" => "\u{200d}",
            "zwnj" => "\u{200c}",
            "zwbo" => "\u{200b}",
            _ => "",
        };
        if text.is_empty() {
            self.char_word(w, n, v, on);
            self.para_word(w, v, on);
            self.row_word(w, v, on);
        } else {
            self.text(text);
        }
    }

    fn char_word(&mut self, w: &str, n: Option<i32>, v: i32, on: bool) {
        if w == "f" {
            return self.set_font(v);
        }
        let color = self.color(v);
        let c = &mut self.st.ch;
        let line = |u: Underline| Some(if on { u } else { Underline::None });
        match w {
            "b" => c.bold = Some(on),
            "i" => c.italic = Some(on),
            "strike" => c.strike = Some(on),
            "striked" => c.double_strike = Some(on),
            "ul" => c.underline = line(Underline::Single),
            "ulnone" => c.underline = None,
            "uld" => c.underline = line(Underline::Dotted),
            "uldash" => c.underline = line(Underline::Dash),
            "uldb" => c.underline = line(Underline::Double),
            "ulth" => c.underline = line(Underline::Thick),
            "ulw" => c.underline = line(Underline::Words),
            "ulwave" => c.underline = line(Underline::Wave),
            "ulc" => c.underline_color = color,
            "fs" => {
                c.size = Some(HalfPoints(
                    n.map_or(24, |n| n.clamp(2, 3276).unsigned_abs()),
                ));
            }
            "cf" => c.color = color,
            "highlight" => c.highlight = color,
            "chcbpat" | "cb" => c.shading = color,
            "super" => c.vert_align = on.then_some(VertAlign::Superscript),
            "sub" => c.vert_align = on.then_some(VertAlign::Subscript),
            "nosupersub" => c.vert_align = None,
            "caps" => c.caps = Some(on),
            "scaps" => c.small_caps = Some(on),
            "v" => c.hidden = Some(on),
            "outl" => c.outline = Some(on),
            "shad" => c.shadow = Some(on),
            "embo" => c.emboss = Some(on),
            "impr" => c.imprint = Some(on),
            "expndtw" => c.spacing = Some(twips(v)),
            "up" => c.position = Some(n.unwrap_or(6).clamp(0, 3168)),
            "dn" => c.position = Some(-n.unwrap_or(6).clamp(0, 3168)),
            "charscalex" => c.scale = Some(v.clamp(1, 600).unsigned_abs()),
            "deleted" => self.st.deleted = on,
            _ => {}
        }
    }

    fn para_word(&mut self, w: &str, v: i32, on: bool) {
        let color = self.color(v);
        let st = &mut self.st;
        let p = &mut st.pa;
        match w {
            "ql" => p.align = Some(Alignment::Left),
            "qc" => p.align = Some(Alignment::Center),
            "qr" => p.align = Some(Alignment::Right),
            "qj" => p.align = Some(Alignment::Justify),
            "qd" => p.align = Some(Alignment::Distribute),
            "li" | "lin" => p.indent_left = Some(twips(v)),
            "ri" | "rin" => p.indent_right = Some(twips(v)),
            "fi" => p.indent_first_line = Some(twips(v)),
            "sb" => p.space_before = Some(twips(v.max(0))),
            "sa" => p.space_after = Some(twips(v.max(0))),
            "sl" => st.line.0 = v,
            "slmult" => st.line.1 = v == 1,
            "keep" => p.keep_lines = Some(on),
            "keepn" => p.keep_next = Some(on),
            "pagebb" => p.page_break_before = Some(on),
            "contextualspace" => p.contextual_spacing = Some(true),
            "rtlpar" => p.bidi = Some(true),
            "cbpat" => p.shading = color,
            "s" => st.style = v,
            "intbl" => {
                st.in_table = true;
                st.itap = st.itap.max(1);
            }
            "itap" => {
                st.itap = usize::try_from(v).unwrap_or(0).min(MAX_TABLES);
                st.in_table = v > 0;
            }
            "ls" => st.list = (v > 0).then_some(v),
            "ilvl" => st.ilvl = v.clamp(0, 8) as u8,
            "tqc" => st.tab.0 = TabAlign::Center,
            "tqr" => st.tab.0 = TabAlign::Right,
            "tqdec" => st.tab.0 = TabAlign::Decimal,
            "tldot" => st.tab.1 = TabLeader::Dot,
            "tlhyph" => st.tab.1 = TabLeader::Hyphen,
            "tlul" => st.tab.1 = TabLeader::Underscore,
            "tx" | "tb" => {
                let (mut align, leader) =
                    std::mem::replace(&mut st.tab, (TabAlign::Left, TabLeader::None));
                if w == "tb" {
                    align = TabAlign::Bar;
                }
                let tabs = p.tabs.get_or_insert_with(Vec::new);
                if tabs.len() < 64 {
                    tabs.push(TabStop {
                        pos: twips(v),
                        align,
                        leader,
                    });
                }
            }
            _ => {}
        }
    }

    // -------------------------------------------------------------- tables and lines

    fn row_word(&mut self, w: &str, v: i32, on: bool) {
        let side = |s: &str| ["t", "l", "b", "r", "h", "v"].iter().position(|x| *x == s);
        let edge = if let Some(s) = w.strip_prefix("clbrdr").and_then(side) {
            Some(Edge::Cell(s as u8))
        } else if let Some(s) = w.strip_prefix("trbrdr").and_then(side) {
            Some(Edge::Row(s as u8))
        } else if let Some(s) = w.strip_prefix("brdr").and_then(side) {
            (s < 4).then_some(Edge::Para(s as u8))
        } else if w.starts_with("brdr") || w == "brsp" {
            return self.line_word(w, v);
        } else {
            None
        };
        if let Some(e) = edge {
            self.edge = e;
            return;
        }
        let color = self.color(v);
        let row = if self.st.dest == Dest::NestedRow {
            &mut self.nested
        } else {
            &mut self.row
        };
        let cell = &mut row.next.props;
        match w {
            "trowd" => *row = RowDef::default(),
            "trleft" => row.left = v.clamp(-31_680, 31_680),
            "trgaph" => row.gap = Some(v.clamp(0, 1440)),
            "trhdr" => row.props.header = on,
            "trkeep" => row.props.cant_split = on,
            "trrh" if v != 0 => {
                let rule = if v < 0 {
                    HeightRule::Exact
                } else {
                    HeightRule::AtLeast
                };
                row.props.height = Some((twips(v.saturating_abs()), rule));
            }
            "trqc" => row.align = Some(Alignment::Center),
            "trqr" => row.align = Some(Alignment::Right),
            "clvmgf" => cell.v_merge = Some(VMerge::Restart),
            "clvmrg" => cell.v_merge = Some(VMerge::Continue),
            "clmrg" => row.next.merged = true,
            "clvertalc" => cell.v_align = Some(CellVAlign::Center),
            "clvertalb" => cell.v_align = Some(CellVAlign::Bottom),
            "clcbpat" => cell.shading = color,
            "cellx" => {
                let mut c = std::mem::take(&mut row.next);
                c.right = v.clamp(-31_680, 63_360);
                if row.cells.len() < MAX_CELLS {
                    row.cells.push(c);
                }
                self.edge = Edge::None;
            }
            _ => {}
        }
    }

    fn line_word(&mut self, w: &str, v: i32) {
        let color = self.color(v);
        let row = if self.st.dest == Dest::NestedRow {
            &mut self.nested
        } else {
            &mut self.row
        };
        let (set, side) = match self.edge {
            Edge::None => return,
            Edge::Para(s) => (self.st.pa.borders.get_or_insert_with(Borders::default), s),
            Edge::Row(s) => (&mut row.borders, s),
            Edge::Cell(s) => {
                let b = &mut row.next.props.borders;
                (b.get_or_insert_with(Borders::default), s)
            }
        };
        let slot = match side {
            0 => &mut set.top,
            1 => &mut set.left,
            2 => &mut set.bottom,
            3 => &mut set.right,
            4 => &mut set.inside_h,
            _ => &mut set.inside_v,
        };
        let b = slot.get_or_insert_with(|| Border::single(4));
        match w {
            "brdrs" => b.style = "single".into(),
            "brdrdb" => b.style = "double".into(),
            "brdrdot" => b.style = "dotted".into(),
            "brdrdash" | "brdrdashsm" => b.style = "dashed".into(),
            "brdrnil" | "brdrnone" | "brdrtbl" => b.style = "nil".into(),
            // Twips to eighths of a point.
            "brdrw" => b.size = (v.clamp(0, 240).unsigned_abs() * 2 / 5).max(2),
            "brdrcf" => b.color = color,
            "brsp" => b.space = v.clamp(0, 620).unsigned_abs() / 20,
            _ => {}
        }
    }

    fn finish(mut self) -> Document {
        while self.flows.len() > 1 {
            self.flows.pop();
        }
        if self.flow().runs.is_empty() {
            self.close_tables(0);
            // The mark of the last paragraph belongs to the content.
            let blocks = &mut self.flow().blocks;
            if matches!(blocks.last(), Some(Block::Paragraph(_))) {
                blocks.push(Block::Paragraph(Paragraph::default()));
            }
        } else {
            let mut st = self.st.clone();
            if self.flow().tables.is_empty() {
                st.in_table = false;
            }
            self.paragraph(&st);
            self.close_tables(0);
        }
        for n in 1..=9 {
            let id = format!("Heading{n}");
            let name = format!("heading {n}");
            let style = Style::new(&id, &name, StyleKind::Paragraph);
            self.doc.styles.styles.push(style);
        }
        let blocks = std::mem::take(&mut self.flow().blocks);
        self.doc.sections = vec![Section::new(blocks)];
        self.doc
    }
}

fn level(ilvl: u8) -> Level {
    Level {
        ilvl,
        start: 1,
        format: NumFormat::Decimal,
        text: String::new(),
        align: Alignment::Left,
        ppr: ParaProps::default(),
        rpr: RunProps::default(),
        restart: None,
        suffix: "tab".into(),
        pstyle: None,
        is_lgl: false,
        picture: None,
    }
}

/// The header that tells the size of a metafile ([MS-WMF] §2.3.2.3 `META_PLACEABLE`).
fn placeable(wmf: &[u8], w: i32, h: i32) -> Vec<u8> {
    let short = |v: i32| u16::try_from(v).unwrap_or(1440);
    let mut words = vec![0xCDD7u16, 0x9AC6, 0, 0, 0, short(w), short(h), 1440, 0, 0];
    words.push(words.iter().fold(0, |a, b| a ^ b));
    let mut out: Vec<u8> = words.into_iter().flat_map(u16::to_le_bytes).collect();
    out.extend_from_slice(wmf);
    out
}

/// A table from its rows: the grid has a line wherever a cell of any row ends.
fn table(t: Open) -> Option<Block> {
    let first = &t.rows.first()?.0;
    let props = TableProps {
        align: first.align,
        indent: Some(Twips(first.left + first.gap.unwrap_or(0))),
        borders: (!first.borders.is_empty()).then(|| first.borders.clone()),
        fixed_layout: true,
        cell_margin: first.gap.map(|g| (Twips(g), Twips(g))),
        ..TableProps::default()
    };
    // Rows without a definition get columns of an inch and a half.
    let mut rows: Vec<(RowDef, Vec<Vec<Block>>)> = t.rows;
    let mut lines: BTreeSet<i32> = BTreeSet::new();
    for (def, cells) in &mut rows {
        let mut right = def.left;
        for c in &mut def.cells {
            c.right = c.right.max(right + 15);
            right = c.right;
        }
        while def.cells.len() < cells.len() {
            right += 2160;
            def.cells.push(CellDef {
                right,
                ..CellDef::default()
            });
        }
        def.cells.truncate(cells.len());
        lines.insert(def.left);
        lines.extend(def.cells.iter().map(|c| c.right));
    }
    // Lines closer than half a point are one.
    let mut grid: Vec<i32> = Vec::new();
    for x in lines {
        if grid.last().is_none_or(|l| x - l > 10) {
            grid.push(x);
        }
    }
    let at = |x: i32| grid.iter().rposition(|g| *g <= x + 10).unwrap_or(0);
    let rows = rows
        .into_iter()
        .map(|(def, cells)| {
            let mut out: Vec<Cell> = Vec::new();
            let mut from = at(def.left);
            for (c, mut blocks) in def.cells.into_iter().zip(cells) {
                let to = at(c.right).max(from + 1);
                let span = u32::try_from(to - from).unwrap_or(1);
                let width = c.right - grid.get(from).copied().unwrap_or(0);
                from = to;
                if let (true, Some(last)) = (c.merged, out.last_mut()) {
                    last.props.grid_span += span;
                    if let Some(TableWidth::Dxa(w)) = &mut last.props.width {
                        w.0 += width;
                    }
                    continue;
                }
                if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
                    blocks.push(Block::Paragraph(Paragraph::default()));
                }
                out.push(Cell {
                    props: CellProps {
                        grid_span: span,
                        width: Some(TableWidth::Dxa(Twips(width.max(15)))),
                        ..c.props
                    },
                    blocks,
                });
            }
            Row {
                props: def.props,
                cells: out,
            }
        })
        .collect();
    Some(Block::Table(Table {
        props,
        grid: grid.windows(2).map(|w| Twips(w[1] - w[0])).collect(),
        rows,
        ..Table::default()
    }))
}
