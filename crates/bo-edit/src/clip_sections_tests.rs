//! Three sections: `one one` + break, `two two` + break, `three`; the results are those of the
//! reference.

use super::*;
use bo_model::{ParaProps, Run, RunProps, SectionBreak, Twips};

fn para(t: &str) -> Block {
    let runs = if t.is_empty() {
        Vec::new()
    } else {
        vec![Run::text(t, RunProps::default())]
    };
    Block::Paragraph(Paragraph::new(ParaProps::default(), runs))
}

fn section(texts: &[&str], left: i32, head: &str, kind: SectionBreak) -> Section {
    let mut s = Section::new(texts.iter().map(|t| para(t)).collect());
    s.page.margin_left = Twips(left);
    s.headers.default = (!head.is_empty()).then(|| vec![para(head)]);
    s.break_type = kind;
    s
}

fn source() -> Session {
    Session::new(Document {
        sections: vec![
            section(&["one one", ""], 100, "H1", SectionBreak::NextPage),
            section(&["two two", ""], 50, "H2", SectionBreak::NextPage),
            section(&["three"], 60, "H3", SectionBreak::Continuous),
        ],
        ..Document::default()
    })
}

fn other() -> Session {
    Session::new(Document {
        sections: vec![section(&["XXYY"], 30, "HD", SectionBreak::NextPage)],
        ..Document::default()
    })
}

fn select(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    });
}

/// Text, left margin and header of every section.
fn shown(s: &Session) -> Vec<(String, i32, String)> {
    let text = |b: &[Block]| {
        let p = |b: &Block| b.as_paragraph().map(Paragraph::plain_text);
        b.iter().filter_map(p).collect::<Vec<_>>().join("/")
    };
    (0..s.doc().sections.len())
        .map(|i| {
            let x = &s.doc().sections[i];
            let h = effective_hf(s.doc(), i, true, HfVariant::Default).unwrap_or_default();
            (text(&x.blocks), x.page.margin_left.0, text(&h))
        })
        .collect()
}

fn is(got: &[(String, i32, String)], want: &[(&str, i32, &str)]) {
    let got: Vec<_> = (got.iter())
        .map(|(t, l, h)| (t.as_str(), *l, h.as_str()))
        .collect();
    assert_eq!(got, want);
}

/// Copies `a..b` of the source and pastes it into the middle of another document.
fn across(a: (usize, usize), b: (usize, usize)) -> Session {
    let mut s = source();
    s.set_clip_key("a");
    select(&mut s, a, b);
    let clip = s.copy();
    let mut d = other();
    d.set_clip_key("b");
    select(&mut d, (0, 2), (0, 2));
    let before = d.doc().clone();
    d.paste_internal(&clip.internal).unwrap();
    let after = d.doc().clone();
    assert_eq!(d.history_len(), 1);
    d.undo();
    assert_eq!(*d.doc(), before);
    d.redo();
    assert_eq!(*d.doc(), after);
    d
}

#[test]
fn a_break_brings_the_section_it_ends() {
    // Only the break.
    let d = across((0, 7), (2, 0));
    is(&shown(&d), &[("XX/", 100, "H1"), ("YY", 30, "HD")]);
    let d = across((0, 4), (2, 3));
    is(&shown(&d), &[("XXone/", 100, "H1"), ("twoYY", 30, "HD")]);
    let d = across((0, 0), (4, 0));
    let want = [
        ("XXone one/", 100, "H1"),
        ("two two/", 50, "H2"),
        ("YY", 30, "HD"),
    ];
    is(&shown(&d), &want);
    let d = across((2, 4), (4, 5));
    is(&shown(&d), &[("XXtwo/", 50, "H2"), ("threeYY", 30, "HD")]);
}

#[test]
fn within_the_document_and_cut() {
    let mut s = source();
    select(&mut s, (0, 4), (2, 3));
    let clip = s.copy();
    select(&mut s, (4, 2), (4, 2));
    s.paste_internal(&clip.internal).unwrap();
    let want = [
        ("one one/", 100, "H1"),
        ("two two/", 50, "H2"),
        ("thone/", 100, "H1"),
        ("tworee", 60, "H3"),
    ];
    is(&shown(&s), &want);
    assert_eq!(s.doc().sections[2].break_type, SectionBreak::Continuous);
    let mut s = source();
    let was = s.doc().clone();
    select(&mut s, (0, 4), (2, 3));
    s.cut().unwrap();
    is(&shown(&s), &[("one / two/", 50, "H2"), ("three", 60, "H3")]);
    s.undo();
    assert_eq!(*s.doc(), was);
}

#[test]
fn a_section_without_headers_stays_without() {
    let mut s = source();
    for x in &mut s.doc.sections {
        x.headers.default = None;
    }
    s.set_clip_key("a");
    select(&mut s, (0, 0), (2, 0));
    let clip = s.copy();
    let mut d = other();
    d.set_clip_key("b");
    d.paste_internal(&clip.internal).unwrap();
    is(&shown(&d), &[("one one/", 100, ""), ("XXYY", 30, "HD")]);
    // A header of the document stays that of its sections.
    let mut d = source();
    d.set_clip_key("b");
    d.doc.sections[1].headers.default = None;
    select(&mut d, (2, 0), (2, 0));
    d.paste_internal(&clip.internal).unwrap();
    let want = [
        ("one one/", 100, "H1"),
        ("one one/", 100, ""),
        ("two two/", 50, "H1"),
        ("three", 60, "H3"),
    ];
    is(&shown(&d), &want);
}

#[test]
fn a_cell_takes_the_text_only() {
    let mut s = source();
    select(&mut s, (0, 0), (4, 5));
    let clip = s.copy();
    let mut t = bo_model::Table::simple(1, 1, Twips(5000));
    t.rows[0].cells[0].blocks = vec![para("c")];
    let mut d = Session::new(Document {
        sections: vec![Section::new(vec![Block::Table(t), para("")])],
        ..Document::default()
    });
    d.paste_internal(&clip.internal).unwrap();
    assert_eq!(d.doc().sections.len(), 1);
    assert_eq!(d.para_text(0).as_deref(), Some("one one"));
}
