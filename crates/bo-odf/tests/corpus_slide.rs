//! `.pptx` → `.odp` → `.pptx` over `tests/corpus/slide`: what every slide *shows*
//! ([`bo_pptx::flatten`]: inheritance and theme resolved) before and after, counted per
//! property; then how much of the formatting the flat slide does not carry is still there.
//!
//! `cargo test -p bo-odf --test corpus_slide -- --nocapture` prints the table.
#![allow(clippy::unwrap_used)]

mod support;

use bo_engine::Engine;
use bo_model::slide::{
    Bullet, Effect, GraphicContent, ParaProps, Presentation, RunProps, ShapeNode, TextBody, TextRun,
};
use bo_pptx::{FlatPaint, FlatParagraph, FlatShape, FlatSlide};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::hash::{DefaultHasher, Hash, Hasher};
use support::{corpus, Tally};

type Facts = BTreeMap<&'static str, String>;

fn put<T: Debug>(f: &mut Facts, k: &'static str, v: Option<T>) {
    if let Some(v) = v {
        f.insert(k, format!("{v:?}"));
    }
}

/// Lengths a twentieth of a point apart are the same: the reader counts in twips.
fn near(a: i64, b: i64) -> bool {
    (a - b).abs() <= 1300
}

fn paint(p: &FlatPaint) -> Option<String> {
    match p {
        FlatPaint::None => None,
        FlatPaint::Solid(c) => Some(format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])),
    }
}

fn text(s: &[FlatParagraph]) -> String {
    let line = |p: &FlatParagraph| p.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    s.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn hash(v: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// What a shape looks like, its place apart.
fn shape_facts(s: &FlatShape) -> Facts {
    let mut f = Facts::new();
    f.insert("text", text(&s.paragraphs));
    // A preset without an element in ODF comes back as the path it draws; a line is a line
    // whether it was a connector or a shape.
    if s.path.is_none() || s.geometry == "line" {
        f.insert("geometry", s.geometry.clone());
    } else {
        put(&mut f, "outline path", Some(()));
    }
    let title = |p: &str| if p == "ctrTitle" { "title" } else { p }.to_owned();
    put(
        &mut f,
        "placeholder",
        s.placeholder
            .as_deref()
            .map(title)
            .filter(|p| !p.is_empty()),
    );
    put(
        &mut f,
        "rotation",
        (s.rotation != 0).then_some(s.rotation / 600),
    );
    put(
        &mut f,
        "flip",
        (s.flip_h || s.flip_v).then_some((s.flip_h, s.flip_v)),
    );
    if s.gradient.is_none() && s.pattern.is_none() {
        put(&mut f, "fill", paint(&s.fill));
    }
    put(&mut f, "gradient", s.gradient.as_ref());
    put(&mut f, "pattern", s.pattern.as_ref());
    put(&mut f, "line", paint(&s.line));
    if s.line != FlatPaint::None {
        put(&mut f, "line width", Some(s.line_width / 1270));
        put(
            &mut f,
            "line dash",
            s.dash.as_ref().filter(|d| *d != "solid"),
        );
        let end = |e: &Option<bo_model::slide::LineEnd>| {
            e.as_ref()
                .and_then(|e| e.kind.clone())
                .filter(|k| k != "none")
        };
        put(&mut f, "line start", end(&s.head));
        put(&mut f, "line end", end(&s.tail));
    }
    put(
        &mut f,
        "shadow",
        s.shadow
            .as_ref()
            .map(|s| (s.dx / 6350, s.dy / 6350, s.color, s.alpha / 8)),
    );
    put(
        &mut f,
        "shadow blur",
        s.shadow.as_ref().map(|s| s.blur / 6350).filter(|b| *b > 0),
    );
    put(&mut f, "picture", s.picture.as_ref().map(|p| hash(&p.0)));
    put(
        &mut f,
        "clip",
        s.media.as_ref().map(|m| (hash(&m.data), m.video)),
    );
    if !s.paragraphs.is_empty() {
        let anchor = s.anchor.as_deref().unwrap_or("t");
        put(&mut f, "text anchor", Some(anchor).filter(|a| *a != "t"));
        put(&mut f, "text autofit", s.autofit.as_ref());
    }
    put(
        &mut f,
        "in groups",
        (!s.group.is_empty()).then_some(s.group.len()),
    );
    f
}

/// Paragraph and character formatting: value by value over the characters.
fn paragraph_facts(p: &FlatParagraph) -> Facts {
    let mut f = Facts::new();
    if p.runs.iter().all(|r| r.text.is_empty()) {
        return f;
    }
    let align = p.align.as_deref().unwrap_or("l");
    put(&mut f, "align", Some(align).filter(|a| *a != "l"));
    put(&mut f, "level", (p.level > 0).then_some(p.level));
    put(&mut f, "bullet", p.bullet.then_some(()));
    put(&mut f, "numbered", p.numbered.then_some(()));
    put(&mut f, "number scheme", p.number_scheme.as_ref());
    put(&mut f, "first number", p.number_start);
    let mut over = |name: &'static str, value: &dyn Fn(&bo_pptx::FlatRun) -> Option<String>| {
        let mut parts: Vec<(String, usize)> = Vec::new();
        for r in p.runs.iter().filter(|r| !r.text.is_empty()) {
            let v = value(r).unwrap_or_default();
            let n = r.text.chars().count();
            match parts.last_mut() {
                Some((prev, k)) if *prev == v => *k += n,
                _ => parts.push((v, n)),
            }
        }
        if parts.iter().any(|(v, _)| !v.is_empty()) {
            f.insert(name, format!("{parts:?}"));
        }
    };
    let on = |b: bool| b.then(|| "on".to_owned());
    over("bold", &|r| on(r.bold));
    over("italic", &|r| on(r.italic));
    over("underline", &|r| on(r.underline));
    over("size", &|r| Some(r.size.to_string()));
    over("color", &|r| r.color.map(|c| format!("{c:02X?}")));
    over("font", &|r| r.font.clone());
    over("link", &|r| r.link.clone());
    f
}

fn compare_text(t: &mut Tally, file: &str, a: &[FlatParagraph], b: &[FlatParagraph]) {
    if text(a) != text(b) {
        return;
    }
    for (x, y) in a.iter().zip(b) {
        t.facts(file, &paragraph_facts(x), &paragraph_facts(y));
        if x.runs.iter().all(|r| r.text.is_empty()) {
            continue;
        }
        for (name, m, n) in [
            ("left margin", x.margin_left, y.margin_left),
            ("first line indent", x.indent, y.indent),
        ] {
            let (m, n) = (m.unwrap_or(0), n.unwrap_or(0));
            let n = if near(m, n) { m } else { n };
            t.check(file, name, &m.to_string(), &n.to_string());
        }
    }
}

/// How unlike two shapes are; `None`: not the same shape at all.
fn distance(a: &FlatShape, b: &FlatShape) -> Option<i64> {
    let d = (a.x - b.x).abs() + (a.y - b.y).abs() + (a.cx - b.cx).abs() + (a.cy - b.cy).abs();
    let kind = |s: &FlatShape| (s.table.is_some(), s.picture.is_some());
    if kind(a) != kind(b) {
        return None;
    }
    let (x, y) = (text(&a.paragraphs), text(&b.paragraphs));
    if x == y && !x.is_empty() {
        return Some(d / 10);
    }
    (d < 200_000 && x.is_empty() == y.is_empty()).then_some(d + 1)
}

/// The two colours of a pattern background, or of the small repeated picture it was written as.
fn pattern_colours(s: &FlatSlide) -> Option<[[u8; 3]; 2]> {
    let mut two = if let Some(p) = &s.background_pattern {
        [p.fg, p.bg]
    } else {
        let (data, _, repeated) = s.background_picture.as_ref()?;
        let mut png = png::Decoder::new(std::io::Cursor::new(data))
            .read_info()
            .ok()?;
        let mut dots = vec![0; png.output_buffer_size()?];
        let size = png.next_frame(&mut dots).ok()?;
        let step = size.color_type.samples();
        if !repeated || (size.width, size.height) != (8, 8) || step < 3 {
            return None;
        }
        let mut seen: Vec<[u8; 3]> = (dots[..size.buffer_size()].chunks_exact(step))
            .map(|d| [d[0], d[1], d[2]])
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen.try_into().ok()?
    };
    two.sort_unstable();
    Some(two)
}

fn compare_slides(t: &mut Tally, file: &str, a: &FlatSlide, b: &FlatSlide) {
    let mut page = [Facts::new(), Facts::new()];
    for (f, s) in page.iter_mut().zip([a, b]) {
        put(f, "hidden slide", s.hidden.then_some(()));
        if s.background_gradient.is_none() && s.background_pattern.is_none() {
            put(f, "background", s.background);
        }
        put(f, "background gradient", s.background_gradient.as_ref());
        // ODF has no preset patterns: one is written as a small picture that is repeated, and
        // counts as kept only when that picture is in the two colours of the pattern.
        put(f, "background pattern", pattern_colours(s));
        let drawn = s.background_picture.is_some() || s.background_pattern.is_some();
        put(f, "background picture", drawn.then_some(()));
        let notes = s.notes.join("\n");
        put(f, "notes", (!notes.trim().is_empty()).then_some(notes));
        if let Some(tr) = &s.transition {
            put(f, "transition", tr.kind.as_ref());
            put(f, "transition direction", tr.dir.as_ref());
            put(f, "advance after", tr.advance_after_ms);
            put(f, "transition sound", tr.sound.as_ref().map(|_| ()));
        }
        put(
            f,
            "animations",
            (!s.animations.is_empty()).then_some(s.animations.len()),
        );
    }
    t.facts(file, &page[0], &page[1]);
    if a.animations.len() == b.animations.len() {
        for (x, y) in a.animations.iter().zip(&b.animations) {
            t.check(
                file,
                "animation effect",
                &format!("{:?} {:?}", x.class, x.effect),
                &format!("{:?} {:?}", y.class, y.effect),
            );
            t.check(
                file,
                "animation timing",
                &format!("{:?} {} {}", x.trigger, x.delay_ms, x.dur_ms),
                &format!("{:?} {} {}", y.trigger, y.delay_ms, y.dur_ms),
            );
        }
    }
    let mut left: Vec<(usize, &FlatShape)> = b.shapes.iter().enumerate().collect();
    let mut last = 0;
    for x in &a.shapes {
        let best = left
            .iter()
            .enumerate()
            .filter_map(|(k, (i, y))| Some((distance(x, y)?, i.abs_diff(last), k)))
            .min();
        let what = format!("{} {:?}", x.geometry, text(&x.paragraphs));
        t.check(
            file,
            "shape",
            &what,
            if best.is_some() { &what } else { "-" },
        );
        let Some((_, _, k)) = best else { continue };
        let (i, y) = left.remove(k);
        last = i;
        t.facts(file, &shape_facts(x), &shape_facts(y));
        let place = |s: &FlatShape| format!("{} {} {}x{}", s.x, s.y, s.cx, s.cy);
        let same = near(x.x, y.x) && near(x.y, y.y) && near(x.cx, y.cx) && near(x.cy, y.cy);
        t.check(
            file,
            "place",
            &place(x),
            &if same { place(x) } else { place(y) },
        );
        compare_text(t, file, &x.paragraphs, &y.paragraphs);
        if let (Some(x), Some(y)) = (&x.table, &y.table) {
            compare_tables(t, file, x, y);
        }
    }
    for (_, y) in left {
        let what = format!("{} {:?}", y.geometry, text(&y.paragraphs));
        t.check(file, "added shape", "-", &what);
    }
}

fn compare_tables(t: &mut Tally, file: &str, a: &bo_pptx::FlatTable, b: &bo_pptx::FlatTable) {
    let same =
        |a: &[i64], b: &[i64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b));
    t.check(
        file,
        "table columns",
        &format!("{:?}", a.columns),
        &format!(
            "{:?}",
            if same(&a.columns, &b.columns) {
                &a.columns
            } else {
                &b.columns
            }
        ),
    );
    for (r, s) in a.rows.iter().zip(&b.rows) {
        let near = if near(r.height, s.height) {
            r.height
        } else {
            s.height
        };
        t.check(file, "row height", &r.height.to_string(), &near.to_string());
        for (c, d) in r.cells.iter().zip(&s.cells) {
            let facts = |c: &bo_pptx::FlatCell| {
                let mut f = Facts::new();
                if c.h_merge || c.v_merge {
                    f.insert("merged cell", format!("{} {}", c.h_merge, c.v_merge));
                    return f;
                }
                f.insert("cell text", text(&c.paragraphs));
                put(
                    &mut f,
                    "cell span",
                    (c.col_span > 1 || c.row_span > 1).then_some((c.col_span, c.row_span)),
                );
                put(&mut f, "cell fill", paint(&c.fill));
                for (k, (p, w)) in ["left", "right", "top", "bottom"].iter().zip(&c.borders) {
                    let _ = k;
                    if let Some(p) = paint(p) {
                        f.entry("cell borders")
                            .or_default()
                            .push_str(&format!("{k} {p} {} ", w / 1270));
                    }
                }
                f.insert(
                    "cell margins",
                    format!("{:?}", c.margins.map(|m| (m + 635) / 1270)),
                );
                let anchor = c.anchor.as_deref().unwrap_or("t");
                put(&mut f, "cell anchor", Some(anchor).filter(|a| *a != "t"));
                f
            };
            t.facts(file, &facts(c), &facts(d));
            compare_text(t, file, &c.paragraphs, &d.paragraphs);
        }
    }
}

/// How often each formatting the flat slide leaves out is set on the shapes of the slides.
#[derive(Default)]
struct Set(BTreeMap<&'static str, usize>);

impl Set {
    fn add(&mut self, name: &'static str, on: bool) {
        *self.0.entry(name).or_default() += usize::from(on);
    }

    fn run(&mut self, r: &RunProps) {
        self.add(
            "+strikethrough",
            r.strike.as_deref().is_some_and(|s| s != "noStrike"),
        );
        self.add("+super / subscript", r.baseline.is_some_and(|b| b != 0));
        self.add("+letter spacing", r.spc.is_some_and(|s| s != 0));
        self.add("+capitals", r.cap.as_deref().is_some_and(|c| c != "none"));
        self.add("+highlight", r.highlight.is_some());
        self.add("+text outline", r.line.is_some());
        let line = r.u.as_deref().unwrap_or("none");
        self.add("+underline style", !matches!(line, "none" | "sng"));
        self.add("+east asian font", r.ea.is_some());
        self.add("+complex script font", r.cs.is_some());
        self.add("+language", r.lang.is_some());
    }

    fn paragraph(&mut self, p: &ParaProps) {
        self.add("+line spacing", p.ln_spc.is_some());
        self.add("+space before", p.spc_bef.is_some());
        self.add("+space after", p.spc_aft.is_some());
        self.add("+left indent", p.mar_l.is_some());
        self.add("+first line indent", p.indent.is_some());
        self.add("+right to left", p.rtl == Some(true));
        self.add("+tab stops", p.tabs.as_ref().is_some_and(|t| !t.is_empty()));
        self.add("+bullet colour", matches!(p.bu_clr, Some(Some(_))));
        self.add("+bullet size", matches!(p.bu_sz, Some(Some(_))));
        self.add(
            "+bullet character",
            matches!(&p.bullet, Some(Bullet::Char(c)) if c != "•"),
        );
        let scheme = matches!(
            &p.bullet,
            Some(Bullet::AutoNum { scheme, .. }) if scheme != "arabicPeriod"
        );
        self.add("+numbering scheme", scheme);
        self.add("+picture bullet", matches!(p.bullet, Some(Bullet::Blip(_))));
    }

    fn body(&mut self, b: &TextBody) {
        let p = &b.body_pr;
        let own = |v: Option<i64>, d: i64| v.is_some_and(|v| v != d);
        self.add(
            "+text insets",
            own(p.l_ins, 91_440)
                || own(p.r_ins, 91_440)
                || own(p.t_ins, 45_720)
                || own(p.b_ins, 45_720),
        );
        self.add("+text columns", p.num_col.is_some_and(|n| n > 1));
        self.add(
            "+vertical text",
            p.vert.as_deref().is_some_and(|v| v != "horz"),
        );
        self.add("+no wrap", p.wrap.as_deref() == Some("none"));
        self.add("+autofit", p.autofit.is_some());
        for p in &b.paragraphs {
            if let Some(p) = &p.props {
                self.paragraph(p);
            }
            for r in &p.runs {
                match r {
                    TextRun::Run { props, .. } | TextRun::Break { props } => self.run(props),
                    TextRun::Field { props, .. } => {
                        self.add("+field", true);
                        self.run(props);
                    }
                    TextRun::Other(_) => self.add("+equation", true),
                }
            }
        }
    }

    fn node(&mut self, n: &ShapeNode) {
        if let Some(nv) = n.nv() {
            self.add(
                "+alternative text",
                nv.descr.as_ref().is_some_and(|d| !d.is_empty()),
            );
            self.add("+hidden shape", nv.hidden == Some(true));
        }
        let props = match n {
            ShapeNode::Shape(s) => {
                if let Some(b) = &s.text {
                    self.body(b);
                }
                &s.props
            }
            ShapeNode::Picture(p) => {
                let crop = p.blip.src_rect.is_some_and(|r| r != [0; 4]);
                self.add("+picture crop", crop);
                self.add("+picture effects", !p.blip.blip_children.is_empty());
                &p.props
            }
            ShapeNode::Connector(c) => &c.props,
            ShapeNode::Group(g) => {
                for c in &g.children {
                    self.node(c);
                }
                &g.props
            }
            ShapeNode::Frame(f) => {
                if let GraphicContent::Table(t) = &f.content {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        if let Some(b) = &c.text {
                            self.body(b);
                        }
                    }
                }
                return;
            }
            ShapeNode::Other(_) => return,
        };
        for e in props.effects.iter().flatten() {
            self.add(
                "+glow and other effects",
                !matches!(e, Effect::OuterShadow(_)),
            );
        }
    }
}

fn set(p: &Presentation) -> BTreeMap<&'static str, usize> {
    let mut s = Set::default();
    for n in p.slides.iter().flat_map(|s| &s.data.shapes) {
        s.node(n);
    }
    s.0
}

/// Losses still known (property, percent of its places in the corpus that lose it). They only
/// go down. `+…`: formatting the deck given to the writer does not have.
const KNOWN: &[(&str, usize)] = &[
    ("+glow and other effects", 100),
    ("added background", 100),
    ("animations", 2),
    ("background gradient", 50),
    ("shadow blur", 100),
    // Text that shrinks without a stored scale gets one when a converted deck is opened
    // (`slide_edit::fit::store_missing`); a .pptx without one is shown at full size.
    ("text autofit", 1),
    ("transition sound", 100),
];

fn compare_file(t: &mut Tally, path: &std::path::Path) {
    let file = path.file_stem().unwrap().to_string_lossy().into_owned();
    let open = |bytes: &[u8], name: &str| {
        let mut e = Engine::with_bundled_fonts();
        e.open(bytes, name)
            .unwrap_or_else(|e| panic!("{file} as {name}: {e}"));
        e
    };
    let e = open(&std::fs::read(path).unwrap(), "a.pptx");
    let before = e.presentation().unwrap();
    let back = open(&e.export_as("odp").unwrap(), "a.odp");
    let again = open(&back.save_pptx().unwrap(), "b.pptx");
    let after = again.presentation().unwrap();
    let (x, y) = (bo_pptx::flatten(before), bo_pptx::flatten(after));
    let count = |d: &bo_pptx::FlatDeck| d.slides.len().to_string();
    t.check(&file, "slides", &count(&x), &count(&y));
    for (a, b) in x.slides.iter().zip(&y.slides) {
        compare_slides(t, &file, a, b);
    }
    let after = set(after);
    for (name, n) in set(before) {
        let m = after.get(name).copied().unwrap_or(0);
        for k in 0..n {
            t.check(&file, name, "set", if k < m { "set" } else { "-" });
        }
    }
}

#[test]
fn pptx_to_odp_and_back() {
    let files = corpus("slide", "pptx");
    // Rendering the charts takes most of the time: four at once.
    let parts: Vec<Tally> = std::thread::scope(|s| {
        let work: Vec<_> = (0..4)
            .map(|k| {
                let files = &files;
                s.spawn(move || {
                    let mut t = Tally::default();
                    for path in files.iter().skip(k).step_by(4) {
                        compare_file(&mut t, path);
                    }
                    t
                })
            })
            .collect();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let mut t = Tally::default();
    for p in parts {
        t.merge(p);
    }
    println!("{}", t.report());
    t.assert_known(KNOWN);
}
