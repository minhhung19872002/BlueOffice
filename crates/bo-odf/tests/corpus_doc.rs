//! `.docx` → `.odt` → `.docx` over `tests/corpus/doc`: what every paragraph, run, table and
//! section *looks like* (styles resolved) before and after, counted per property.
//!
//! `cargo test -p bo-odf --test corpus_doc -- --nocapture` prints the table.

mod support;

use bo_model::{
    Block, Document, ParaProps, Paragraph, RunContent, RunProps, Section, StyleKind, Table,
    VertAlign,
};
use std::collections::BTreeMap;
use std::fmt::Debug;
use support::{corpus, Tally};

type Facts = BTreeMap<&'static str, String>;

fn put<T: Debug>(f: &mut Facts, k: &'static str, v: Option<T>) {
    if let Some(v) = v {
        f.insert(k, format!("{v:?}"));
    }
}

/// `v` unless it says what an absent property says.
fn unless<T: PartialEq>(v: Option<T>, default: &T) -> Option<T> {
    v.filter(|v| v != default)
}

/// One paragraph as it looks: its text, its own facts, facts per character run.
struct Para {
    text: String,
    facts: Facts,
    /// (characters, facts) of every run with text.
    runs: Vec<(usize, Facts)>,
}

#[derive(Default)]
struct Flat {
    paras: Vec<Para>,
    /// Facts of each table and, per cell, of the cell.
    tables: Vec<(Facts, Vec<Facts>)>,
    /// Facts of each picture / shape, field, note, bookmark… in order.
    objects: BTreeMap<&'static str, Vec<Facts>>,
}

struct Walk<'a> {
    doc: &'a Document,
    /// The numbers the paragraphs show.
    lists: bo_layout::ListCounters,
    out: Flat,
}

fn hex(c: bo_model::Color) -> String {
    c.to_hex()
}

fn border(b: Option<&bo_model::Border>) -> String {
    b.filter(|b| b.is_visible()).map_or("none".into(), |b| {
        format!(
            "{} {} {}",
            b.style,
            b.size,
            b.color.map_or("000000".into(), hex)
        )
    })
}

impl Walk<'_> {
    fn object(&mut self, kind: &'static str, f: Facts) {
        self.out.objects.entry(kind).or_default().push(f);
    }

    fn blocks(&mut self, blocks: &[Block], tp: Option<&ParaProps>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => self.para(p, tp),
                Block::Table(t) => self.table(t),
                Block::Opaque(r) => {
                    let tag: String = r.xml.chars().take(40).collect();
                    self.object("opaque block", Facts::from([("opaque block", tag)]));
                }
            }
        }
    }

    fn para(&mut self, p: &Paragraph, tp: Option<&ParaProps>) {
        let doc = self.doc;
        let id = p.props.style.clone().or_else(|| {
            doc.styles
                .default_of(StyleKind::Paragraph)
                .map(|s| s.id.clone())
        });
        let (sp, sr) = id
            .as_deref()
            .map(|id| doc.styles.resolve_paragraph(id))
            .unwrap_or_default();
        let base = tp.map_or_else(
            || doc.default_para.clone(),
            |tp| tp.inherit(&doc.default_para),
        );
        let mut eff = sp.inherit(&base);
        let num = p.props.num.or_else(|| {
            let n = eff.num?;
            Some(
                id.as_ref()
                    .map_or(n, |id| doc.numbering.level_for_style(n, id)),
            )
        });
        let num = num.filter(|n| n.num_id != 0);
        let level = num.and_then(|n| doc.numbering.level(n));
        if let Some(l) = level {
            eff = l.ppr.inherit(&eff);
        }
        let eff = p.props.inherit(&eff);
        let zero = bo_model::Twips(0);
        let mut f = Facts::new();
        put(
            &mut f,
            "para style",
            p.props
                .style
                .as_deref()
                .and_then(|s| doc.style(s))
                // Named or not, it is the default style.
                .filter(|s| !s.is_default)
                .map(|s| s.name.to_lowercase()),
        );
        put(
            &mut f,
            "align",
            unless(eff.align, &bo_model::Alignment::Left),
        );
        put(&mut f, "indent left", unless(eff.indent_left, &zero));
        put(&mut f, "indent right", unless(eff.indent_right, &zero));
        put(
            &mut f,
            "indent first line",
            unless(eff.indent_first_line, &zero),
        );
        put(&mut f, "space before", unless(eff.space_before, &zero));
        put(&mut f, "space after", unless(eff.space_after, &zero));
        put(
            &mut f,
            "line spacing",
            unless(eff.line_spacing, &bo_model::LineSpacing::default()),
        );
        put(
            &mut f,
            "page break before",
            unless(eff.page_break_before, &false),
        );
        put(&mut f, "keep next", unless(eff.keep_next, &false));
        put(&mut f, "keep lines", unless(eff.keep_lines, &false));
        put(
            &mut f,
            "widow control off",
            unless(eff.widow_control, &true),
        );
        put(
            &mut f,
            "contextual spacing",
            unless(eff.contextual_spacing, &false),
        );
        // A hanging indent is a tab stop itself.
        let hanging = eff
            .indent_left
            .filter(|_| eff.indent_first_line.is_some_and(|i| i.0 < 0));
        let mut tabs = eff.tabs.clone().unwrap_or_default();
        tabs.retain(|t| Some(t.pos) != hanging || t.align != bo_model::TabAlign::Left);
        put(&mut f, "tabs", unless(Some(tabs), &vec![]));
        put(&mut f, "para shading", eff.shading);
        put(&mut f, "para shading pattern", eff.shading_pattern.as_ref());
        if let Some(b) = eff.borders.as_ref().filter(|b| {
            [&b.top, &b.bottom, &b.left, &b.right]
                .iter()
                .any(|b| b.as_ref().is_some_and(bo_model::Border::is_visible))
        }) {
            f.insert(
                "para borders",
                [&b.top, &b.bottom, &b.left, &b.right]
                    .map(|b| {
                        format!(
                            "{} {}",
                            border(b.as_ref()),
                            b.as_ref().filter(|b| b.is_visible()).map_or(0, |b| b.space)
                        )
                    })
                    .join("|"),
            );
            let between = border(b.inside_h.as_ref());
            if between != "none" {
                f.insert("para border between", between);
            }
        }
        put(
            &mut f,
            "outline level",
            eff.outline_level.filter(|l| *l < 9),
        );
        put(&mut f, "right-to-left", unless(eff.bidi, &false));
        put(&mut f, "drop cap", eff.frame);
        put(&mut f, "floating frame", eff.floating_frame.as_ref());
        put(
            &mut f,
            "line numbers off",
            unless(eff.suppress_line_numbers, &false),
        );
        put(
            &mut f,
            "hyphenation off",
            unless(eff.suppress_auto_hyphens, &false),
        );
        put(&mut f, "mirror indents", unless(eff.mirror_indents, &false));
        put(&mut f, "collapsed", unless(eff.collapsed, &false));
        put(
            &mut f,
            "para mark inserted",
            eff.mark_ins.as_ref().map(|m| &m.info.author),
        );
        put(
            &mut f,
            "para mark deleted",
            eff.mark_del.as_ref().map(|m| &m.info.author),
        );
        put(
            &mut f,
            "para change",
            eff.change.as_ref().map(|m| &m.info.author),
        );
        if let (Some(n), Some(l)) = (num, level) {
            f.insert(
                "list level",
                format!("{} {:?} {:?}", n.ilvl, l.format, l.text),
            );
            if l.format != bo_model::NumFormat::Bullet {
                let label = self.lists.next(doc, n).map(|l| l.0);
                put(&mut f, "list number", label);
            }
        }
        let run_base = sr.inherit(&doc.default_run);
        // The height of a line without text is its mark's.
        if p.runs.iter().all(|r| r.plain_text().is_empty()) {
            let mark = p.props.mark_run.as_deref().cloned().unwrap_or_default();
            put(&mut f, "empty line size", mark.inherit(&run_base).size);
        }

        let mut text = String::new();
        let mut runs = Vec::new();
        for r in &p.runs {
            let mut rp = run_base.clone();
            if let Some(id) = &r.props.style {
                rp = doc.styles.resolve_character(id).inherit(&rp);
            }
            let rp = r.props.inherit(&rp);
            let mut own = String::new();
            for c in &r.content {
                self.content(c, &mut own);
            }
            if !own.is_empty() {
                runs.push((own.chars().count(), self.run(&rp)));
                text.push_str(&own);
            }
        }
        self.out.paras.push(Para {
            text,
            facts: f,
            runs,
        });
    }

    fn run(&self, r: &RunProps) -> Facts {
        let doc = self.doc;
        let font = |t: &Option<String>, f: &Option<String>| {
            t.as_deref()
                .and_then(|t| doc.theme_fonts.resolve(t))
                .map(str::to_owned)
                .or_else(|| f.clone())
        };
        let mut f = Facts::new();
        let latin = font(&r.theme_ascii, &r.font);
        put(
            &mut f,
            "font east asia",
            font(&r.theme_east_asia, &r.font_east_asia).filter(|x| Some(x) != latin.as_ref()),
        );
        put(
            &mut f,
            "font complex",
            font(&r.theme_cs, &r.font_cs).filter(|x| Some(x) != latin.as_ref()),
        );
        put(&mut f, "font", latin);
        put(
            &mut f,
            "char style",
            r.style
                .as_deref()
                .and_then(|s| doc.style(s))
                .map(|s| s.name.to_lowercase()),
        );
        put(&mut f, "size", r.size);
        for (k, v) in [
            ("bold", r.bold),
            ("italic", r.italic),
            ("strike", r.strike),
            ("double strike", r.double_strike),
            ("caps", r.caps),
            ("small caps", r.small_caps),
            ("hidden", r.hidden),
            ("outline", r.outline),
            ("shadow", r.shadow),
            ("emboss", r.emboss),
            ("imprint", r.imprint),
            ("run right-to-left", r.rtl),
        ] {
            put(&mut f, k, v.filter(|v| *v));
        }
        let line = unless(r.underline, &bo_model::Underline::None);
        put(&mut f, "underline", line);
        put(
            &mut f,
            "underline color",
            r.underline_color.filter(|_| line.is_some()),
        );
        put(
            &mut f,
            "color",
            doc.run_color(r).filter(|c| *c != bo_model::Color::BLACK),
        );
        put(&mut f, "highlight", r.highlight);
        put(
            &mut f,
            "run shading",
            r.shading.filter(|_| r.highlight.is_none()),
        );
        put(&mut f, "run shading pattern", r.shading_pattern.as_ref());
        put(
            &mut f,
            "super/subscript",
            unless(r.vert_align, &VertAlign::Baseline),
        );
        put(
            &mut f,
            "letter spacing",
            unless(r.spacing, &bo_model::Twips(0)),
        );
        put(&mut f, "kerning", r.kern.filter(|k| k.0 > 0));
        put(&mut f, "raised/lowered", unless(r.position, &0));
        put(&mut f, "scale", unless(r.scale, &100));
        put(
            &mut f,
            "run border",
            r.border.as_ref().map(|b| border(Some(b))),
        );
        put(&mut f, "east asian layout", r.east_asian.as_ref());
        put(&mut f, "text effects", r.effects.as_ref());
        put(
            &mut f,
            "language",
            r.lang.as_ref().and_then(|l| l.val.clone()),
        );
        put(&mut f, "no proofing", r.no_proof.filter(|v| *v));
        put(&mut f, "link", r.link.as_ref());
        put(&mut f, "inserted", r.ins.as_ref().map(|m| &m.info.author));
        put(&mut f, "deleted", r.del.as_ref().map(|m| &m.info.author));
        put(
            &mut f,
            "run change",
            r.change.as_ref().map(|m| &m.info.author),
        );
        f
    }

    fn content(&mut self, c: &RunContent, text: &mut String) {
        match c {
            RunContent::Text(t) => text.push_str(t),
            RunContent::Tab => text.push('\t'),
            RunContent::LineBreak => text.push('\u{2028}'),
            RunContent::PageBreak => {
                self.object("page break", Facts::from([("page break", String::new())]));
            }
            RunContent::ColumnBreak => {
                self.object(
                    "column break",
                    Facts::from([("column break", String::new())]),
                );
            }
            RunContent::NoBreakHyphen => text.push('\u{2011}'),
            RunContent::SoftHyphen => text.push('\u{AD}'),
            RunContent::Image(i) => self.image(i),
            RunContent::Field { instr, cached, .. } => {
                let mut f = Facts::new();
                f.insert(
                    "field",
                    instr.split_whitespace().collect::<Vec<_>>().join(" "),
                );
                f.insert("field result", cached.clone());
                self.object("field", f);
            }
            RunContent::FootnoteRef(_) => {
                self.object(
                    "footnote ref",
                    Facts::from([("footnote ref", String::new())]),
                );
            }
            RunContent::EndnoteRef(_) => {
                self.object("endnote ref", Facts::from([("endnote ref", String::new())]));
            }
            RunContent::Opaque(r) => {
                // A field's instruction in several pieces reads as one (§17.16.23 instrText).
                if r.xml.contains("instrText") {
                    let text = r.xml.split_once('>').map_or("", |(_, t)| t);
                    let text = text
                        .trim_end_matches("</w:instrText>")
                        .replace("&quot;", "\"");
                    if let Some(prev) = self
                        .out
                        .objects
                        .get_mut("opaque")
                        .and_then(|v| v.last_mut())
                        .and_then(|f| f.get_mut("opaque inline"))
                        .filter(|p| p.starts_with("instruction "))
                    {
                        prev.push_str(&text);
                    } else {
                        let f = Facts::from([("opaque inline", format!("instruction {text}"))]);
                        self.object("opaque", f);
                    }
                    return;
                }
                if r.xml.contains("annotationRef") {
                    // The mark that opens a comment: nothing to see.
                    return;
                }
                let tag: String = r.xml.chars().take(60).collect();
                self.object("opaque", Facts::from([("opaque inline", tag)]));
            }
            RunContent::Markup(r) => {
                if r.xml.contains("bookmarkStart") {
                    let name = r
                        .xml
                        .split("w:name=\"")
                        .nth(1)
                        .and_then(|s| s.split('"').next());
                    let mut f = Facts::new();
                    put(&mut f, "bookmark", name);
                    self.object("bookmark", f);
                }
            }
            RunContent::CommentStart(_) => {
                self.object(
                    "comment range",
                    Facts::from([("comment range", String::new())]),
                );
            }
            RunContent::ControlStart(c) => {
                let mut f = Facts::new();
                f.insert("content control", format!("{:?}", c.kind));
                put(&mut f, "content control title", c.alias.as_ref());
                put(&mut f, "content control tag", c.tag.as_ref());
                // One around whole paragraphs has no place in ODF.
                self.object(if c.block { "block control" } else { "control" }, f);
            }
            RunContent::FormField(x) => {
                self.object(
                    "form field",
                    Facts::from([(
                        "form field",
                        format!(
                            "{:?}",
                            bo_model::form::FormField {
                                ff_xml: None,
                                ..(**x).clone()
                            }
                        ),
                    )]),
                );
            }
            RunContent::NoteMark
            | RunContent::CommentEnd(_)
            | RunContent::CommentRef(_)
            | RunContent::ControlEnd(_)
            | RunContent::FormEnd => {}
        }
    }

    fn image(&mut self, i: &bo_model::Image) {
        let mut f = Facts::new();
        let pt = |e: bo_model::Emu| (e.0 as f64 / 12_700.0).round() as i64;
        f.insert("object size", format!("{}x{}", pt(i.width), pt(i.height)));
        put(
            &mut f,
            "object rotation",
            unless(Some(i.rotation / 6000), &0),
        );
        put(
            &mut f,
            "object description",
            unless(Some(&i.description), &&String::new()),
        );
        put(&mut f, "crop", i.crop);
        put(&mut f, "picture format", i.format.as_ref());
        put(&mut f, "embedded object", i.ole.as_ref().map(|_| ()));
        match (&i.shape, self.doc.media.get(&i.media)) {
            (Some(s), _) => {
                f.insert("shape kind", s.preset.clone());
                put(&mut f, "shape fill", s.fill.map(hex));
                put(
                    &mut f,
                    "shape line",
                    s.line
                        .as_ref()
                        .map(|l| format!("{} {} {:?}", pt(l.width), hex(l.color), l.dash)),
                );
                put(
                    &mut f,
                    "shape flip",
                    unless(Some((s.flip_h, s.flip_v)), &(false, false)),
                );
                put(
                    &mut f,
                    "shape adjust",
                    unless(Some(&s.adjust), &&Vec::new()),
                );
                put(&mut f, "word art", s.art.as_ref());
                if s.text.is_some() {
                    f.insert("shape text", String::new());
                    f.insert("text box insets", format!("{:?}", s.insets.map(pt)));
                    f.insert("text box anchor", format!("{:?}", s.anchor));
                }
            }
            (None, Some(d)) => {
                let ext = i.media.rsplit('.').next().unwrap_or_default();
                f.insert(
                    "picture data",
                    format!("{ext} {}", bo_model::fingerprint(&**d)),
                );
            }
            (None, None) => {
                f.insert("picture data", i.media.clone());
            }
        }
        if let Some(a) = &i.anchor {
            f.insert(
                "anchor",
                format!("{} {} {} {}", a.h_relative, a.v_relative, pt(a.x), pt(a.y)),
            );
            f.insert("wrap", format!("{:?} behind={}", a.wrap, a.behind));
            f.insert("wrap side", format!("{:?}", a.wrap_text));
            f.insert("wrap distance", format!("{:?}", a.dist.map(pt)));
            put(
                &mut f,
                "anchor align",
                a.h_align.as_ref().or(a.v_align.as_ref()),
            );
        } else {
            f.insert("anchor", "inline".into());
        }
        self.object("object", f);
        if let Some(t) = i.shape.as_ref().and_then(|s| s.text.as_ref()) {
            self.blocks(t, None);
        }
    }

    fn table(&mut self, t: &Table) {
        let doc = self.doc;
        let mut f = Facts::new();
        f.insert(
            "table grid",
            t.grid
                .iter()
                .map(|w| (w.0 / 5).to_string())
                .collect::<Vec<_>>()
                .join(" "),
        );
        put(
            &mut f,
            "table style",
            t.props
                .style
                .as_deref()
                .and_then(|s| doc.style(s))
                .map(|s| s.name.to_lowercase()),
        );
        put(
            &mut f,
            "table width",
            t.props.width.filter(|w| {
                !matches!(
                    w,
                    bo_model::TableWidth::Auto | bo_model::TableWidth::Dxa(bo_model::Twips(0))
                )
            }),
        );
        put(
            &mut f,
            "table align",
            unless(t.props.align, &bo_model::Alignment::Left),
        );
        put(
            &mut f,
            "table indent",
            unless(t.props.indent, &bo_model::Twips(0)),
        );
        put(&mut f, "table cell margin", t.props.cell_margin);
        put(&mut f, "table cell margin tb", t.props.cell_margin_vertical);
        put(&mut f, "floating table", t.props.float.as_ref());
        put(&mut f, "table caption", t.props.caption.as_ref());
        put(&mut f, "table description", t.props.description.as_ref());
        put(
            &mut f,
            "table right-to-left",
            t.props
                .unknown
                .iter()
                .find(|r| r.xml.contains("bidiVisual"))
                .map(|_| ()),
        );
        put(&mut f, "cell spacing", t.props.cell_spacing());
        let edges = table_borders(doc, t);
        let tp = table_ppr(doc, t);
        let spans = t.markup_spans();
        let cols = spans
            .iter()
            .filter_map(|r| r.last().map(|(s, k)| s + k))
            .max()
            .unwrap_or(0);
        let slot = self.out.tables.len();
        self.out.tables.push((f, Vec::new()));
        for (ri, row) in t.rows.iter().enumerate() {
            for (ci, c) in row.cells.iter().enumerate() {
                let mut f = Facts::new();
                if ci == 0 {
                    put(&mut f, "header row", row.props.header.then_some(()));
                    put(&mut f, "row not split", row.props.cant_split.then_some(()));
                    put(&mut f, "row height", row.props.height);
                    put(
                        &mut f,
                        "row inserted/deleted",
                        row.props
                            .ins
                            .as_ref()
                            .or(row.props.del.as_ref())
                            .map(|m| &m.info.author),
                    );
                }
                put(
                    &mut f,
                    "cell span",
                    unless(Some(c.props.grid_span.max(1)), &1),
                );
                put(&mut f, "cell merged down", c.props.v_merge);
                put(
                    &mut f,
                    "cell inserted/deleted",
                    c.props
                        .ins
                        .as_ref()
                        .or(c.props.del.as_ref())
                        .map(|m| &m.info.author),
                );
                if c.props.v_merge != Some(bo_model::VMerge::Continue) {
                    let (start, span) = spans[ri].get(ci).copied().unwrap_or((ci, 1));
                    let down = 1 + t.rows[ri + 1..]
                        .iter()
                        .zip(&spans[ri + 1..])
                        .take_while(|(r, sp)| {
                            c.props.v_merge.is_some()
                                && sp.iter().position(|x| x.0 == start).is_some_and(|i| {
                                    r.cells[i].props.v_merge == Some(bo_model::VMerge::Continue)
                                })
                        })
                        .count();
                    let own = c.props.borders.as_ref();
                    let pick = |own: Option<&bo_model::Border>,
                                outer: bool,
                                e: &Option<bo_model::Border>,
                                i: &Option<bo_model::Border>| {
                        border(own.or(if outer { e.as_ref() } else { i.as_ref() }))
                    };
                    let lines = [
                        pick(
                            own.and_then(|b| b.top.as_ref()),
                            ri == 0,
                            &edges.top,
                            &edges.inside_h,
                        ),
                        pick(
                            own.and_then(|b| b.left.as_ref()),
                            start == 0,
                            &edges.left,
                            &edges.inside_v,
                        ),
                        pick(
                            own.and_then(|b| b.right.as_ref()),
                            start + span >= cols,
                            &edges.right,
                            &edges.inside_v,
                        ),
                    ];
                    if lines.iter().any(|l| l != "none") {
                        f.insert("cell borders", lines.join("|"));
                    }
                    if down == 1 {
                        let b = pick(
                            own.and_then(|b| b.bottom.as_ref()),
                            ri + 1 == t.rows.len(),
                            &edges.bottom,
                            &edges.inside_h,
                        );
                        if b != "none" {
                            f.insert("cell bottom border", b);
                        }
                    }
                    put(&mut f, "cell shading", c.props.shading.map(hex));
                    put(
                        &mut f,
                        "cell shading pattern",
                        c.props.shading_pattern.as_ref(),
                    );
                    put(
                        &mut f,
                        "cell vertical align",
                        unless(c.props.v_align, &bo_model::CellVAlign::Top),
                    );
                    put(
                        &mut f,
                        "cell text direction",
                        unless(c.props.text_direction, &bo_model::TextDirection::LrTb),
                    );
                    if c.props.diagonals.iter().any(Option::is_some) {
                        f.insert(
                            "cell diagonals",
                            c.props
                                .diagonals
                                .each_ref()
                                .map(|d| border(d.as_ref()))
                                .join("|"),
                        );
                    }
                }
                self.out.tables[slot].1.push(f);
                if c.props.v_merge != Some(bo_model::VMerge::Continue) {
                    self.blocks(&c.blocks, tp.as_ref());
                }
            }
        }
    }
}

fn table_ppr(doc: &Document, t: &Table) -> Option<ParaProps> {
    let id = t.props.style.as_ref()?;
    let mut p = ParaProps::default();
    for s in doc.styles.chain(id) {
        p = s.ppr.inherit(&p);
    }
    (p != ParaProps::default()).then_some(p)
}

fn table_borders(doc: &Document, t: &Table) -> bo_model::Borders {
    if let Some(b) = &t.props.borders {
        return b.clone();
    }
    t.props
        .style
        .iter()
        .flat_map(|id| doc.styles.chain(id).into_iter().rev().collect::<Vec<_>>())
        .find_map(|s| s.tblpr.as_ref()?.borders.clone())
        .unwrap_or_default()
}

fn flat(doc: &Document, blocks: &[Block]) -> Flat {
    let mut w = Walk {
        doc,
        lists: bo_layout::ListCounters::default(),
        out: Flat::default(),
    };
    w.blocks(blocks, None);
    w.out
}

/// Pairs of equal texts of two lists, in order (longest common subsequence).
fn align(a: &[Para], b: &[Para]) -> Vec<(usize, usize)> {
    if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.text == y.text) {
        return (0..a.len()).map(|i| (i, i)).collect();
    }
    let (n, m) = (a.len(), b.len());
    let mut l = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if a[i].text == b[j].text {
                l[i + 1][j + 1] + 1
            } else {
                l[i + 1][j].max(l[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].text == b[j].text {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if l[i + 1][j] >= l[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Facts of the runs of a paragraph, joined over its characters: `name` → `value@from-to…`.
fn run_facts(p: &Para) -> Facts {
    let mut out = Facts::new();
    let mut spans: BTreeMap<&'static str, Vec<(String, usize, usize)>> = BTreeMap::new();
    let mut at = 0;
    for (n, f) in &p.runs {
        for (k, v) in f {
            let s = spans.entry(k).or_default();
            match s.last_mut() {
                Some(l) if l.2 == at && l.0 == *v => l.2 = at + n,
                _ => s.push((v.clone(), at, at + n)),
            }
        }
        at += n;
    }
    for (k, s) in spans {
        let v: Vec<String> = s.iter().map(|(v, a, b)| format!("{v}@{a}-{b}")).collect();
        out.insert(k, v.join(" "));
    }
    out
}

fn compare(t: &mut Tally, file: &str, a: &Flat, b: &Flat) {
    let pairs = align(&a.paras, &b.paras);
    let mut hit = vec![false; a.paras.len()];
    for (i, j) in &pairs {
        hit[*i] = true;
        let (x, y) = (&a.paras[*i], &b.paras[*j]);
        t.facts(file, &x.facts, &y.facts);
        t.facts(file, &run_facts(x), &run_facts(y));
    }
    for (p, hit) in a.paras.iter().zip(&hit) {
        t.check(
            file,
            "paragraph text",
            &p.text,
            if *hit { &p.text } else { "?" },
        );
    }
    if b.paras.len() > a.paras.len() {
        t.check(
            file,
            "added paragraphs",
            &a.paras.len().to_string(),
            &b.paras.len().to_string(),
        );
    }
    let none = (Facts::new(), Vec::new());
    for (i, (f, cells)) in a.tables.iter().enumerate() {
        let (g, others) = b.tables.get(i).unwrap_or(&none);
        t.facts(file, f, g);
        t.check(
            file,
            "table cells",
            &cells.len().to_string(),
            &others.len().to_string(),
        );
        if cells.len() == others.len() {
            for (x, y) in cells.iter().zip(others) {
                t.facts(file, x, y);
            }
        }
    }
    for (kind, list) in &a.objects {
        let empty = Vec::new();
        let other = b.objects.get(kind).unwrap_or(&empty);
        for (i, f) in list.iter().enumerate() {
            t.facts(file, f, other.get(i).unwrap_or(&Facts::new()));
        }
    }
    for (kind, list) in &b.objects {
        let n = a.objects.get(kind).map_or(0, Vec::len);
        for f in list.iter().skip(n) {
            t.facts(file, &Facts::new(), f);
        }
    }
}

fn section_facts(d: &Document, i: usize) -> Facts {
    let s = &d.sections[i];
    let mut f = Facts::new();
    let p = &s.page;
    f.insert("page size", format!("{}x{}", p.width.0, p.height.0));
    f.insert(
        "page margins",
        format!(
            "{} {} {} {}",
            p.margin_top.0, p.margin_bottom.0, p.margin_left.0, p.margin_right.0
        ),
    );
    let shows = |mut k: std::ops::Range<usize>| k.any(|k| region(d, i, k).is_some());
    put(&mut f, "header distance", shows(0..3).then_some(p.header.0));
    put(&mut f, "footer distance", shows(3..6).then_some(p.footer.0));
    put(
        &mut f,
        "columns",
        (s.columns.len() > 1).then_some(&s.columns),
    );
    put(
        &mut f,
        "section break",
        unless(Some(s.break_type), &bo_model::SectionBreak::NextPage),
    );
    put(&mut f, "different first page", s.title_page.then_some(()));
    put(&mut f, "page number start", s.page_number_start);
    put(
        &mut f,
        "page number format",
        unless(
            Some(s.layout.page_number_format),
            &bo_model::PageNumberFormat::Decimal,
        ),
    );
    put(
        &mut f,
        "page vertical align",
        unless(Some(s.layout.v_align), &bo_model::PageVAlign::Top),
    );
    put(&mut f, "gutter", unless(Some(s.layout.gutter.0), &0));
    put(
        &mut f,
        "document grid",
        s.layout.doc_grid.filter(|g| g.kind.snaps_lines()),
    );
    // A line without a colour is black.
    let borders = s.page_borders.clone().map(|mut b| {
        let edges = [&mut b.top, &mut b.bottom, &mut b.left, &mut b.right];
        for e in edges.into_iter().flatten() {
            let black = bo_model::Color { r: 0, g: 0, b: 0 };
            e.line.color = e.line.color.or(Some(black));
        }
        b
    });
    put(&mut f, "page borders", borders);
    put(&mut f, "line numbering", s.line_numbers);
    put(
        &mut f,
        "page text direction",
        unless(s.text_direction, &bo_model::TextDirection::LrTb),
    );
    put(
        &mut f,
        "section footnotes",
        Some(&s.footnote_pr).filter(|n| !n.is_empty()),
    );
    put(
        &mut f,
        "section endnotes",
        Some(&s.endnote_pr).filter(|n| !n.is_empty()),
    );
    f
}

fn doc_facts(d: &Document) -> Facts {
    let mut f = Facts::new();
    f.insert("sections", d.sections.len().to_string());
    put(
        &mut f,
        "odd and even headers",
        d.even_and_odd_headers.then_some(()),
    );
    put(
        &mut f,
        "default tab stop",
        d.default_tab_stop.filter(|t| t.0 != 720),
    );
    put(
        &mut f,
        "automatic hyphenation",
        d.hyphenation.auto.then_some(&d.hyphenation),
    );
    put(
        &mut f,
        "document footnotes",
        Some(&d.footnote_pr).filter(|n| !n.is_empty()),
    );
    put(
        &mut f,
        "document endnotes",
        Some(&d.endnote_pr).filter(|n| !n.is_empty()),
    );
    put(
        &mut f,
        "page background",
        d.design
            .background
            .filter(|_| d.design.display_background_shape),
    );
    put(&mut f, "protection", d.protection.as_ref());
    put(&mut f, "track changes on", d.track_revisions.then_some(()));
    put(
        &mut f,
        "mirror margins",
        d.pages.mirror_margins.then_some(()),
    );
    f
}

/// Notes in the order of their references, comments in the order of the list.
fn stories(d: &Document) -> Vec<(&'static str, Vec<&Vec<Block>>)> {
    vec![
        ("footnotes", d.footnotes.values().collect()),
        ("endnotes", d.endnotes.values().collect()),
        ("comments", d.comments.iter().map(|c| &c.blocks).collect()),
    ]
}

/// Default, first and even header, then footer, of a section.
fn own_region(s: &Section, k: usize) -> Option<&Vec<Block>> {
    let r = if k < 3 { &s.headers } else { &s.footers };
    [&r.default, &r.first, &r.even][k % 3].as_ref()
}

/// The one section `i` shows.
fn region(d: &Document, i: usize, k: usize) -> Option<&Vec<Block>> {
    d.sections[..=i].iter().rev().find_map(|s| own_region(s, k))
}

fn compare_docs(t: &mut Tally, file: &str, a: &Document, b: &Document) {
    t.facts(file, &doc_facts(a), &doc_facts(b));
    let all =
        |d: &Document| -> Vec<Block> { d.sections.iter().flat_map(|s| s.blocks.clone()).collect() };
    compare(t, file, &flat(a, &all(a)), &flat(b, &all(b)));
    for (i, s) in a.sections.iter().enumerate() {
        let Some(o) = b.sections.get(i) else { break };
        t.facts(file, &section_facts(a, i), &section_facts(b, i));
        for (k, name) in [
            "header default",
            "header first",
            "header even",
            "footer default",
            "footer first",
            "footer even",
        ]
        .into_iter()
        .enumerate()
        {
            // What the section has, and what it shows of the ones before it (§17.10.5).
            let on =
                |d: &Document, s: &Section| [true, s.title_page, d.even_and_odd_headers][k % 3];
            let y = region(b, i, k);
            let y = if on(a, s) { y.filter(|_| on(b, o)) } else { y };
            let x = if on(a, s) {
                region(a, i, k)
            } else {
                own_region(s, k)
            };
            if let Some(x) = x {
                t.check(
                    file,
                    name,
                    "present",
                    if y.is_some() { "present" } else { "-" },
                );
                if let Some(y) = y {
                    compare(t, file, &flat(a, x), &flat(b, y));
                }
            }
        }
    }
    for ((name, x), (_, y)) in stories(a).into_iter().zip(stories(b)) {
        if !x.is_empty() || !y.is_empty() {
            t.check(file, name, &x.len().to_string(), &y.len().to_string());
        }
        for (x, y) in x.iter().zip(&y) {
            compare(t, file, &flat(a, x), &flat(b, y));
        }
    }
    for (x, y) in a.comments.iter().zip(&b.comments) {
        t.check(file, "comment author", &x.author, &y.author);
        t.check(
            file,
            "comment date",
            &format!("{:?}", x.date),
            &format!("{:?}", y.date),
        );
        if x.done {
            t.check(file, "comment resolved", "true", &y.done.to_string());
        }
        if x.parent_para_id.is_some() {
            t.check(
                file,
                "comment reply",
                "true",
                &y.parent_para_id.is_some().to_string(),
            );
        }
    }
}

/// Losses still known (property, occurrences over the corpus). They only go down.
const KNOWN: &[(&str, usize)] = &[
    ("added document footnotes", 100),
    ("added empty line size", 100),
    ("added highlight", 100),
    ("added paragraphs", 100),
    ("added shape text", 100),
    ("added text box anchor", 100),
    ("added text box insets", 100),
    ("align", 1),
    ("anchor", 31),
    ("anchor align", 100),
    ("bold", 1),
    ("cell inserted/deleted", 100),
    ("cell span", 5),
    ("content control", 16),
    ("content control tag", 40),
    ("content control title", 19),
    ("document endnotes", 100),
    ("document footnotes", 34),
    ("document grid", 100),
    ("drop cap", 40),
    ("east asian layout", 100),
    ("embedded object", 100),
    ("empty line size", 1),
    ("field", 1),
    ("floating frame", 100),
    ("floating table", 100),
    ("inserted", 5),
    ("kerning", 1),
    ("line numbering", 67),
    ("line spacing", 1),
    ("list level", 3),
    ("object description", 34),
    ("object size", 28),
    ("opaque block", 100),
    ("opaque inline", 7),
    ("page borders", 15),
    ("para change", 100),
    ("para mark deleted", 100),
    ("para mark inserted", 100),
    ("paragraph text", 1),
    ("picture data", 37),
    ("picture format", 100),
    ("protection", 100),
    ("row inserted/deleted", 100),
    ("run border", 100),
    ("run change", 100),
    ("run shading", 50),
    ("run shading pattern", 100),
    ("section break", 7),
    ("section endnotes", 100),
    ("section footnotes", 100),
    ("table grid", 2),
    ("table style", 100),
    ("text effects", 1),
    ("word art", 100),
    ("wrap", 31),
    ("wrap distance", 18),
    ("wrap side", 29),
];

#[test]
fn docx_to_odt_and_back() {
    let mut t = Tally::default();
    for path in corpus("doc", "docx") {
        let file = path.file_stem().unwrap().to_string_lossy().into_owned();
        let a = bo_docx::read_docx(&std::fs::read(&path).unwrap()).unwrap();
        let odt = bo_odf::write_odt(&a).unwrap();
        let back = bo_odf::read_odt(&odt).unwrap();
        let docx = bo_docx::write_docx(&back).unwrap();
        let b = bo_docx::read_docx(&docx).unwrap();
        compare_docs(&mut t, &file, &a, &b);
    }
    println!("{}", t.report());
    t.assert_known(KNOWN);
}
