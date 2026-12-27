//! The galleries of the Equation tab and structures inserted from them (CORE-MATH-011).
#![allow(clippy::unwrap_used)]

use super::{find, gallery, GALLERIES};
use crate::edit::{Command, EditResult};
use crate::Engine;

fn run(e: &mut Engine, c: Command) -> EditResult {
    let r = e.command(c).unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    r
}

fn engine() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.load(crate::plain_text_document(""), "t.docx").unwrap();
    e
}

fn pick(e: &mut Engine, id: &str) -> EditResult {
    run(e, Command::MathStructure { id: id.into() })
}

fn typed(e: &mut Engine, text: &str) -> EditResult {
    let mut r = None;
    for c in text.chars() {
        r = Some(run(
            e,
            Command::InsertText {
                text: c.to_string(),
            },
        ));
    }
    r.unwrap()
}

fn linear(e: &mut Engine) -> String {
    run(e, Command::Equation).equation.unwrap().linear
}

// Every structure has a drawing, can be found by its id, and is written so that the equation stays
// editable in place (nothing is lost when it is read back).
#[test]
fn every_structure_is_drawn_and_reads_back() {
    let mut e = engine();
    for g in GALLERIES {
        let r = run(&mut e, Command::MathStructures { gallery: g.into() });
        let sections = r.structures.unwrap();
        assert!(!sections.is_empty(), "{g}");
        for s in sections {
            assert!(!s.items.is_empty(), "{g}/{}", s.id);
            for item in s.items {
                let nodes = find(&item.id).unwrap_or_else(|| panic!("{}", item.id));
                assert!(!nodes.is_empty(), "{}", item.id);
                let xml = crate::equation::wrap(&bo_math::to_omml(&nodes), true);
                assert!(crate::math_edit::lossless(&xml), "{}: {xml}", item.id);
                let p = item.picture.unwrap();
                assert!(p.w > 2.0, "{}", item.id);
                let empty = bo_math::edit::all_slots(&nodes)
                    .iter()
                    .filter(|p| bo_math::edit::slot_at(&nodes, p).is_some_and(<[_]>::is_empty))
                    .count();
                assert_eq!(p.empty.len(), empty, "{}: places to fill in", item.id);
                assert!(
                    !p.glyphs.is_empty() || !p.rules.is_empty() || empty > 0,
                    "{}",
                    item.id
                );
            }
        }
    }
    assert!(gallery("nothing").is_none());
    assert!(find("fraction/fractions/99").is_none());
}

#[test]
fn a_structure_starts_an_equation_and_is_filled_in() {
    let mut e = engine();
    let r = pick(&mut e, "fraction/fractions/0");
    let m = r.math.unwrap();
    assert_eq!((m.path, m.offset), (vec![[0, 0]], 0));
    assert_eq!(m.placeholders.len(), 2);
    assert!(r.equation.unwrap().display, "alone in its paragraph");
    typed(&mut e, "x");
    run(&mut e, Command::Tab { back: false });
    // A structure in a structure.
    let r = pick(&mut e, "radical/radicals/1");
    assert_eq!(r.math.unwrap().path, vec![[0, 1], [0, 0]]);
    typed(&mut e, "3");
    run(&mut e, Command::Tab { back: false });
    typed(&mut e, "y");
    assert_eq!(linear(&mut e), "x/∛y");
    // One undo step for each: the typed letter, the degree, the radical.
    for _ in 0..3 {
        run(&mut e, Command::Undo);
    }
    assert_eq!(linear(&mut e), "x/⬚");
}

#[test]
fn a_structure_splits_the_text_at_the_caret() {
    let mut e = engine();
    run(
        &mut e,
        Command::InsertEquation {
            text: "abcd".into(),
            latex: false,
            display: false,
            replace: false,
            numbered: None,
        },
    );
    run(&mut e, Command::MathEnter { end: false });
    for _ in 0..2 {
        run(
            &mut e,
            Command::MathMove {
                motion: crate::math_edit::MathMotion::Right,
            },
        );
    }
    let r = pick(&mut e, "script/scripts/0");
    assert_eq!(r.math.unwrap().path, vec![[1, 0]]);
    typed(&mut e, "x");
    run(&mut e, Command::Tab { back: false });
    typed(&mut e, "2");
    assert_eq!(linear(&mut e), "abx^2cd");
}

// The limits a structure came with stay places to fill in after the document is saved.
#[test]
fn limits_and_their_place_are_kept() {
    let mut e = engine();
    pick(&mut e, "largeOperator/summations/2");
    let bytes = e.save_docx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "t.docx").unwrap();
    let r = run(&mut back, Command::MathEnter { end: false });
    assert_eq!(r.math.unwrap().placeholders.len(), 3);
    let s = back.session.as_ref().unwrap();
    let xml = s.equation_at(bo_edit::Pos::new(0, 0)).unwrap();
    assert!(xml.contains(r#"<m:limLoc m:val="subSup"/>"#), "{xml}");
}

#[test]
fn ordinary_text_in_an_equation() {
    let mut e = engine();
    pick(&mut e, "fraction/fractions/0");
    assert!(!typed(&mut e, "x").math.unwrap().text);
    let r = run(&mut e, Command::MathText { on: true });
    assert!(r.math.unwrap().text);
    // A space is a space, not a build-up.
    typed(&mut e, " if a/b ");
    run(&mut e, Command::MathText { on: false });
    let r = typed(&mut e, "y");
    assert!(!r.math.unwrap().text);
    assert_eq!(linear(&mut e), "(x\" if a/b \"y)/⬚");
}

#[test]
fn latex_is_typed_and_written() {
    let mut e = engine();
    pick(&mut e, "fraction/fractions/0");
    let r = run(&mut e, Command::MathLatex { on: true });
    assert!(r.math.is_some(), "the caret stays in the equation");
    typed(&mut e, r"\sqrt{x} ");
    assert_eq!(linear(&mut e), "√x/⬚");
    typed(&mut e, r"\alpha ");
    assert_eq!(linear(&mut e), "(√xα)/⬚");
    let format = |linear, all| Command::EquationFormat { linear, all };
    let r = run(&mut e, format(true, false)).equation.unwrap();
    assert!(r.is_linear && r.latex);
    assert_eq!(r.linear, r"\frac{\sqrt{x}\alpha}{}");
    let r = run(&mut e, format(false, false)).equation.unwrap();
    assert!(!r.is_linear);
    assert_eq!(r.linear, "(√xα)/⬚");
}

#[test]
fn all_equations_change_form_in_one_step() {
    let mut e = engine();
    for text in ["a/b", "x^2"] {
        run(
            &mut e,
            Command::InsertEquation {
                text: text.into(),
                latex: false,
                display: false,
                replace: false,
                numbered: None,
            },
        );
        run(&mut e, Command::InsertText { text: " ".into() });
    }
    let forms = |e: &Engine| -> Vec<bool> {
        e.session
            .as_ref()
            .unwrap()
            .equations()
            .iter()
            .map(|(_, xml)| crate::equation::info(xml, false).unwrap().is_linear)
            .collect()
    };
    let format = |linear, all| Command::EquationFormat { linear, all };
    run(&mut e, format(true, true));
    assert_eq!(forms(&e), [true, true]);
    run(&mut e, Command::Undo);
    assert_eq!(forms(&e), [false, false]);
    run(&mut e, Command::Redo);
    run(&mut e, format(false, true));
    assert_eq!(forms(&e), [false, false]);
}

#[test]
fn an_equation_goes_to_its_own_line_and_back() {
    let mut e = engine();
    pick(&mut e, "fraction/fractions/0");
    typed(&mut e, "x");
    for display in [false, true] {
        let r = run(
            &mut e,
            Command::EquationDisplay {
                display,
                justify: None,
            },
        );
        assert_eq!(r.equation.unwrap().display, display);
        let m = r.math.unwrap();
        assert_eq!(
            (m.path, m.offset),
            (vec![[0, 0]], 1),
            "still in the numerator"
        );
    }
    assert_eq!(linear(&mut e), "x/⬚");
    let left = Some(crate::equation::Justify::Left);
    let r = run(
        &mut e,
        Command::EquationDisplay {
            display: true,
            justify: left,
        },
    );
    assert_eq!(r.equation.unwrap().justify, left);
    // Typing in it keeps the place on the line.
    assert_eq!(typed(&mut e, "y").equation.unwrap().justify, left);
}
