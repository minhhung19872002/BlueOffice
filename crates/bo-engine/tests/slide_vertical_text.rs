//! Text directions of a shape (ECMA-376 Part 1, §21.1.2.1.1 bodyPr@vert, §20.1.10.83): drawing,
//! caret, selection, clicking and auto-fit. The expected numbers were measured on the reference
//! presentation app: a 175 × 165 pt box, margins 30 / 10 / 5 / 20 (left, top, right, bottom),
//! two paragraphs of 18 pt Calibri (the bundled face has its metrics).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Autofit, ShapeNode};
use bo_render::Command;
use serde_json::{json, Value};
use std::path::PathBuf;

const X: f64 = 100.0;
const Y: f64 = 50.0;
const W: f64 = 175.0;
const H: f64 = 165.0;
/// Height of a line and side of the cell of an upright letter.
const LINE: f64 = 21.6;
const CELL: f64 = 25.64;

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}

fn shape(vert: &str, anchor: &str, text: &str) -> (Engine, u64) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-edit-arrange.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "a.pptx").unwrap();
    let r = run(
        &mut e,
        &json!({"cmd": "insertTextBox", "text": text, "rect": {"x": X, "y": Y, "w": W, "h": H}}),
    );
    let id = r["selection"][0]["id"].as_u64().unwrap();
    let emu = |v: f64| (v * 12_700.0) as i64;
    let node = e.presentation_mut().unwrap().slides[0]
        .data
        .shapes
        .last_mut();
    let Some(ShapeNode::Shape(s)) = node else {
        panic!("the text box is on top");
    };
    let bp = &mut s.text.as_mut().unwrap().body_pr;
    bp.autofit = Some(Autofit::None);
    bp.vert = Some(vert.to_owned());
    bp.anchor = Some(anchor.to_owned());
    bp.wrap = Some("square".to_owned());
    [bp.l_ins, bp.t_ins, bp.r_ins, bp.b_ins] = [30.0, 10.0, 5.0, 20.0].map(|v| Some(emu(v)));
    let x = s.props.xfrm.as_mut().unwrap();
    x.off = Some((emu(X), emu(Y)));
    x.ext = Some((emu(W), emu(H)));
    // A command after the change of the model: the page is drawn again.
    for format in [
        json!({"kind": "size", "points": 18}),
        json!({"kind": "font", "typeface": "Calibri"}),
    ] {
        run(&mut e, &json!({"cmd": "formatText", "format": format}));
    }
    (e, id)
}

fn caret(e: &mut Engine, id: u64, at: usize) -> [f64; 4] {
    let r = run(
        e,
        &json!({"cmd": "textSelect", "id": id, "start": at, "end": at}),
    );
    let c = &r["textEdit"]["caret"];
    std::array::from_fn(|i| c[i].as_f64().unwrap())
}

fn near(got: &[f64], want: &[f64]) {
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.8),
        "{got:?} is not {want:?}"
    );
}

/// Where every letter is drawn: its origin and the direction of its baseline, slide points.
fn letters(e: &mut Engine) -> Vec<(char, [f64; 2], [f64; 2])> {
    run(e, &json!({"cmd": "textExit"}));
    let page = e.page(0).unwrap();
    let mut stack = vec![[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
    let mut out = Vec::new();
    for c in &page.commands {
        let m: [f64; 6] = *stack.last().unwrap();
        match c {
            Command::PushTransform { m: n } => {
                let n: [f64; 6] = n.map(f64::from);
                stack.push([
                    m[0] * n[0] + m[2] * n[1],
                    m[1] * n[0] + m[3] * n[1],
                    m[0] * n[2] + m[2] * n[3],
                    m[1] * n[2] + m[3] * n[3],
                    m[0] * n[4] + m[2] * n[5] + m[4],
                    m[1] * n[4] + m[3] * n[5] + m[5],
                ]);
            }
            Command::PopTransform => {
                stack.pop();
            }
            Command::Glyphs {
                x, y, text, glyphs, ..
            } => {
                for g in glyphs {
                    let (x, y) = (f64::from(x + g.1), f64::from(y + g.2));
                    let c = text[g.3 as usize..].chars().next().unwrap();
                    out.push((
                        c,
                        [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]],
                        [m[0], m[1]],
                    ));
                }
            }
            _ => {}
        }
    }
    out
}

/// The first letter of `Tilt` as drawn.
fn first(e: &mut Engine) -> ([f64; 2], [f64; 2]) {
    let l = letters(e).into_iter().find(|l| l.0 == 'T').unwrap();
    (l.1, l.2)
}

#[test]
fn rotated_text_keeps_the_margins_at_their_sides() {
    // The carets at the start of both paragraphs.
    let (top, bottom) = (Y + 10.0, Y + H - 20.0);
    let (left, right) = (X + 30.0, X + W - 5.0);
    let mid = f64::midpoint(left, right);
    for (vert, anchor, edge, y) in [
        ("vert", "t", right, top),
        ("vert", "ctr", mid + LINE, top),
        ("vert", "b", left + 2.0 * LINE, top),
        ("vert270", "t", left, bottom),
        ("vert270", "ctr", mid - LINE, bottom),
        ("vert270", "b", right - 2.0 * LINE, bottom),
    ] {
        let (mut e, id) = shape(vert, anchor, "Tilt words here\nBig");
        let to = if vert == "vert" { -LINE } else { LINE };
        near(&caret(&mut e, id, 0), &[edge, y, edge + to, y]);
        near(&caret(&mut e, id, 16), &[edge + to, y, edge + 2.0 * to, y]);
        // The letters lie with the caret: the baseline is towards the second line.
        let (at, dir) = first(&mut e);
        assert_eq!(dir, if to < 0.0 { [0.0, 1.0] } else { [0.0, -1.0] });
        near(&at, &[edge + to * 0.78, y]);
    }
}

#[test]
fn stacked_letters_stand_upright_in_columns() {
    let (left, right) = (X + 30.0, X + W - 5.0);
    let text = "Tilt words here\nBig";
    for (anchor, x) in [("t", left), ("b", right - 4.0 * CELL)] {
        let (mut e, id) = shape("wordArtVert", anchor, text);
        let y = Y + 10.0;
        // Columns: "Tilt ", "words ", "here", "Big"; the caret lies across the column.
        near(&caret(&mut e, id, 0), &[x + CELL, y, x, y]);
        let two = y + 2.0 * CELL;
        near(&caret(&mut e, id, 2), &[x + CELL, two, x, two]);
        near(&caret(&mut e, id, 5), &[x + 2.0 * CELL, y, x + CELL, y]);
        near(
            &caret(&mut e, id, 16),
            &[x + 4.0 * CELL, y, x + 3.0 * CELL, y],
        );
        let drawn = letters(&mut e);
        let find = |c: char| drawn.iter().find(|l| l.0 == c).unwrap();
        for (c, col, row) in [
            ('T', 0.0, 0.0),
            ('d', 1.0, 3.0),
            ('B', 3.0, 0.0),
            ('g', 3.0, 2.0),
        ] {
            let (_, at, dir) = find(c);
            assert_eq!(*dir, [1.0, 0.0], "{c} is upright");
            // Centred in its cell, the descent of the line below the baseline.
            assert!(
                (at[0] - (x + (col + 0.5) * CELL) + 4.8).abs() < 1.5,
                "{c} {at:?}"
            );
            near(&[at[1]], &[y + (row + 1.0) * CELL - 4.5]);
        }
    }
}

#[test]
fn a_click_and_a_selection_find_the_letters_of_turned_text() {
    for vert in ["vert", "vert270", "wordArtVert"] {
        let (mut e, id) = shape(vert, "ctr", "Tilt words here\nBig");
        for at in [0, 3, 8, 12, 17, 19] {
            let [x1, y1, x2, y2] = caret(&mut e, id, at);
            let r = run(
                &mut e,
                &json!({"cmd": "textHit", "x": f64::midpoint(x1, x2), "y": f64::midpoint(y1, y2)}),
            );
            assert_eq!(r["textEdit"]["start"], at, "{vert}");
        }
        let r = run(
            &mut e,
            &json!({"cmd": "textSelect", "id": id, "start": 16, "end": 19}),
        );
        let te = &r["textEdit"];
        let rects = te["rects"].as_array().unwrap();
        assert_eq!(rects.len(), 1, "{vert}");
        let turn = if vert == "vert270" { 270.0 } else { 90.0 };
        assert_eq!(rects[0]["rot"], turn);
        // Up and Down go by the drawn lines.
        let lines = te["lines"].as_array().unwrap().len();
        assert_eq!(lines, if vert == "wordArtVert" { 4 } else { 2 });
    }
}

#[test]
fn turned_text_grows_the_width_of_its_box() {
    let words = "Auto fit grows more and more words";
    for (vert, lines, keeps_right) in [
        ("vert", 3.0, true),
        ("vert270", 3.0, false),
        ("wordArtVert", 0.0, false),
    ] {
        let (mut e, _) = shape(vert, "t", words);
        let r = run(
            &mut e,
            &json!({"cmd": "setTextBox", "to": {"autofit": "resize"}}),
        );
        let b = &r["selection"][0]["rect"];
        let v = |k: &str| b[k].as_f64().unwrap();
        near(&[v("h"), v("cy")], &[H, Y + H / 2.0]);
        if lines > 0.0 {
            near(&[v("w")], &[lines * LINE + 35.0]);
        }
        let edge = if keeps_right {
            (v("cx") + v("w") / 2.0, X + W)
        } else {
            (v("cx") - v("w") / 2.0, X)
        };
        near(&[edge.0], &[edge.1]);
    }
}

#[test]
fn the_direction_survives_the_file_and_one_undo() {
    let (mut e, id) = shape("vert270", "t", "Up");
    let mut b = Engine::with_bundled_fonts();
    b.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    let at = caret(&mut b, id, 0);
    near(&at, &caret(&mut e, id, 0));
    run(&mut e, &json!({"cmd": "select", "ids": [id]}));
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "body", "vert": "horz"}}),
    );
    assert!(r["textEdit"].is_null());
    run(&mut e, &json!({"cmd": "undo"}));
    near(&caret(&mut e, id, 0), &at);
}

/// A shape of 200 × 80 pt at (100, 100) turned by `deg`, its text at the top left.
fn posed(deg: i32, set: impl Fn(&mut bo_model::slide::BodyProps), text: &str) -> (Engine, u64) {
    let (mut e, id) = shape("horz", "t", text);
    let shapes = &mut e.presentation_mut().unwrap().slides[0].data.shapes;
    let Some(ShapeNode::Shape(s)) = shapes.last_mut() else {
        panic!("the text box is on top");
    };
    let bp = &mut s.text.as_mut().unwrap().body_pr;
    [bp.l_ins, bp.t_ins, bp.r_ins, bp.b_ins] = [Some(0); 4];
    set(bp);
    let x = s.props.xfrm.as_mut().unwrap();
    x.off = Some((1_270_000, 1_270_000));
    x.ext = Some((2_540_000, 1_016_000));
    x.rot = Some(deg * 60_000);
    // The page is drawn again when a command changes something.
    for points in [17, 18] {
        run(
            &mut e,
            &json!({"cmd": "formatText", "format": {"kind": "size", "points": points}}),
        );
    }
    (e, id)
}

/// The first letter stands on the caret before it, 78 % down the line.
fn letter_at_caret(e: &mut Engine, id: u64, dir: [f64; 2]) -> [f64; 4] {
    let c = caret(e, id, 0);
    let (at, drawn) = first(e);
    near(&drawn, &dir);
    assert!((drawn[0] - dir[0]).abs() < 0.01 && (drawn[1] - dir[1]).abs() < 0.01);
    near(
        &at,
        &[c[0] + (c[2] - c[0]) * 0.78, c[1] + (c[3] - c[1]) * 0.78],
    );
    c
}

#[test]
fn text_turns_in_its_shape_and_stays_level_when_upright() {
    let text = "Top left words that wrap here";
    let (s, c) = 30.0_f64.to_radians().sin_cos();
    // bodyPr@rot turns the box about the middle of the shape, (200, 140).
    let (mut e, id) = posed(0, |bp| bp.rot = Some(30 * 60_000), text);
    let at = letter_at_caret(&mut e, id, [c, s]);
    let corner = [200.0 - 100.0 * c + 40.0 * s, 140.0 - 100.0 * s - 40.0 * c];
    near(&at[..2], &corner);
    // bodyPr@upright: level, in a box across the shape from a turn of 45° on.
    let upright = |bp: &mut bo_model::slide::BodyProps| {
        bp.attrs.push(("upright".into(), "1".into()));
    };
    for (deg, left, top) in [(30, 100.0, 100.0), (60, 160.0, 40.0), (90, 160.0, 40.0)] {
        let (mut e, id) = posed(deg, upright, text);
        let at = letter_at_caret(&mut e, id, [1.0, 0.0]);
        near(&at[..2], &[left, top]);
        // The file keeps the attribute.
        let bytes = e.save_pptx().unwrap();
        let mut back = Engine::with_bundled_fonts();
        back.open(&bytes, "b.pptx").unwrap();
        let drawn = letters(&mut back);
        assert!(drawn
            .iter()
            .any(|l| l.0 == 'T' && (l.1[0] - left).abs() < 1.0 && l.2 == [1.0, 0.0]));
    }
}

#[test]
fn east_asian_letters_stand_in_turned_text() {
    let (mut e, id) = posed(
        0,
        |bp| bp.vert = Some("eaVert".into()),
        "\u{6F22}\u{5B57}Tab",
    );
    let drawn = letters(&mut e);
    let find = |c: char| drawn.iter().find(|l| l.0 == c).unwrap();
    let (one, two) = (find('\u{6F22}'), find('\u{5B57}'));
    assert_eq!((one.2, two.2), ([1.0, 0.0], [1.0, 0.0]));
    assert_eq!(find('T').2, [0.0, 1.0]);
    // One below the other, the column at the right edge of the shape.
    // As far apart as the text is high: no font of the tests has vertical metrics.
    let (dx, dy) = (two.1[0] - one.1[0], two.1[1] - one.1[1]);
    assert!((dy - 18.0).abs() < 0.01 && dx.abs() < 0.1, "{dx} {dy}");
    assert!(one.1[0] > 275.0 && one.1[0] < 300.0, "{:?}", one.1);
    // The letter after them starts where the caret stands.
    let at = caret(&mut e, id, 2);
    assert!((find('T').1[1] - at[1]).abs() < 0.8, "{at:?}");
}
