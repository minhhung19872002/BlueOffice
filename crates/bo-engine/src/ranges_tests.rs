use super::*;
use serde_json::{json, Value};

const LINES: [&str; 3] = ["alpha beta gamma", "delta epsilon zeta", "eta theta iota"];

fn sel(p: usize, a: usize, b: usize) -> Selection {
    Selection {
        anchor: Pos::new(p, a),
        focus: Pos::new(p, b),
    }
}

/// Three lines with "beta", "delta" and "iota" selected, "iota" last.
fn engine() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").expect("new");
    for (i, line) in LINES.iter().enumerate() {
        if i > 0 {
            e.command(Command::SplitParagraph).expect("enter");
        }
        e.command(Command::InsertText {
            text: (*line).to_owned(),
        })
        .expect("type");
    }
    pick(&mut e);
    e
}

fn picked() -> Vec<Selection> {
    vec![sel(0, 6, 10), sel(1, 0, 5), sel(2, 10, 14)]
}

fn pick(e: &mut Engine) -> EditResult {
    e.command(Command::SelectRanges { ranges: picked() })
        .expect("ranges")
}

// The tests write their commands in place.
#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut Engine, v: Value) -> EditResult {
    let r = e
        .command(serde_json::from_value(v.clone()).expect("command"))
        .expect("run");
    assert!(r.error.is_none(), "{v}: {:?}", r.error);
    r
}

fn text(e: &Engine) -> Vec<String> {
    let s = e.session.as_ref().expect("session");
    (0..s.paragraph_count())
        .map(|i| s.para_text(i).unwrap_or_default())
        .collect()
}

fn undo_steps(e: &Engine) -> usize {
    e.session.as_ref().map_or(0, bo_edit::Session::history_len)
}

/// The format at each range, with the set as it was afterwards.
fn formats(e: &mut Engine, ranges: &[Selection]) -> Vec<bo_edit::FormatState> {
    let s = e.session.as_mut().expect("session");
    let keep = s.selection();
    let out = ranges
        .iter()
        .map(|r| {
            s.set_selection(*r);
            s.format_state()
        })
        .collect();
    s.set_selection(keep);
    out
}

#[test]
fn ranges_are_shown_and_queries_keep_them() {
    let mut e = engine();
    let r = e.command(Command::State).expect("state");
    assert_eq!(r.text_ranges, picked());
    assert_eq!(r.rects.len(), 3);
    assert_eq!(r.selection, sel(2, 10, 14));
    let count: Value =
        serde_json::from_str(&e.command_json(r#"{"cmd":"wordCount"}"#).expect("count"))
            .expect("json");
    assert_eq!(count["wordCount"]["selection"]["words"], 3);
    assert_eq!(e.selected_ranges().len(), 3);
    // An arrow key ends the set at the last range.
    let r = run(&mut e, json!({"cmd":"move","motion":"right"}));
    assert_eq!(r.text_ranges, [] as [bo_edit::Selection; 0]);
    assert_eq!(r.selection, sel(2, 14, 14));
}

#[test]
fn formatting_acts_on_all_in_one_step_and_toggles_together() {
    let mut e = engine();
    // One is bold already: all become bold, then none.
    e.command(Command::SetSelection {
        selection: sel(1, 0, 5),
    })
    .expect("one");
    run(&mut e, json!({"cmd":"formatText","format":{"kind":"bold"}}));
    pick(&mut e);
    let before = undo_steps(&e);
    let r = run(&mut e, json!({"cmd":"formatText","format":{"kind":"bold"}}));
    assert_eq!(undo_steps(&e), before + 1);
    assert_eq!(r.text_ranges, picked());
    assert!(formats(&mut e, &picked()).iter().all(|f| f.bold));
    run(&mut e, json!({"cmd":"formatText","format":{"kind":"bold"}}));
    assert!(formats(&mut e, &picked()).iter().all(|f| !f.bold));
    run(&mut e, json!({"cmd":"undo"}));
    assert!(formats(&mut e, &picked()).iter().all(|f| f.bold));
}

#[test]
fn a_paragraph_with_two_ranges_is_changed_once() {
    let mut e = engine();
    let two = vec![sel(0, 0, 5), sel(0, 11, 16), sel(2, 0, 3)];
    e.command(Command::SelectRanges { ranges: two })
        .expect("two");
    run(
        &mut e,
        json!({"cmd":"formatParagraph","format":{"kind":"bullets"}}),
    );
    let f = formats(&mut e, &[sel(0, 0, 1), sel(1, 0, 1), sel(2, 0, 1)]);
    assert_eq!(
        f.iter().map(|f| f.bullets).collect::<Vec<_>>(),
        [true, false, true]
    );
}

#[test]
fn typing_enter_and_backspace_act_on_the_last_range_only() {
    let mut e = engine();
    let r = run(&mut e, json!({"cmd":"insertText","text":"X"}));
    assert_eq!(r.text_ranges, [] as [bo_edit::Selection; 0]);
    assert_eq!(text(&e), [LINES[0], LINES[1], "eta theta X"]);
    let mut e = engine();
    run(&mut e, json!({"cmd":"deleteBackward"}));
    assert_eq!(text(&e), [LINES[0], LINES[1], "eta theta "]);
    let mut e = engine();
    run(&mut e, json!({"cmd":"splitParagraph"}));
    assert_eq!(text(&e), [LINES[0], LINES[1], "eta theta ", ""]);
}

#[test]
fn delete_and_cut_take_all_and_undo_in_one_step() {
    let gone = ["alpha  gamma", " epsilon zeta", "eta theta "];
    for cmd in ["deleteForward", "cut"] {
        let mut e = engine();
        let before = undo_steps(&e);
        let r = run(&mut e, json!({ "cmd": cmd }));
        assert_eq!(text(&e), gone, "{cmd}");
        assert_eq!(r.selection, sel(0, 6, 6));
        assert_eq!(undo_steps(&e), before + 1);
        assert_eq!(
            r.clip.map(|c| c.text),
            (cmd == "cut").then(|| "beta\ndelta\niota".into())
        );
        run(&mut e, json!({"cmd":"undo"}));
        assert_eq!(text(&e), LINES);
    }
}

#[test]
fn copied_ranges_paste_inline_and_paste_replaces_each_range() {
    let mut e = engine();
    let clip = run(&mut e, json!({"cmd":"copy"})).clip.expect("clip");
    assert_eq!(e.selected_ranges(), picked());
    assert_eq!(clip.text, "beta\ndelta\niota");
    let r = run(&mut e, json!({"cmd":"paste","text":"Q7"}));
    assert_eq!(
        text(&e),
        ["alpha Q7 gamma", "Q7 epsilon zeta", "eta theta Q7"]
    );
    assert_eq!(r.selection, sel(2, 12, 12));
    let mut e = engine();
    run(
        &mut e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":0,"o":0},"focus":{"p":0,"o":0}}}),
    );
    run(&mut e, json!({"cmd":"paste","internal":clip.internal}));
    assert!(text(&e)[0].starts_with("betadeltaiota"), "{:?}", text(&e));
    assert_eq!(text(&e).len(), 3);
}

#[test]
fn a_change_of_case_that_changes_the_length_keeps_the_ranges() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").expect("new");
    run(
        &mut e,
        json!({"cmd":"insertText","text":"kırmızı und balık"}),
    );
    let ranges = vec![sel(0, 0, 10), sel(0, 15, 21)];
    e.command(Command::SelectRanges { ranges }).expect("two");
    run(&mut e, json!({"cmd":"changeCase","mode":"upper"}));
    let t = text(&e).remove(0);
    let words: Vec<&str> = e
        .selected_ranges()
        .iter()
        .map(|r| &t[r.anchor.offset..r.focus.offset])
        .collect();
    assert_eq!(words, ["KIRMIZI", "BALIK"], "{t}");
}

#[test]
fn dragging_a_range_moves_or_copies_all_of_them() {
    let to = json!({"p":0,"o":0});
    let mut e = engine();
    let before = undo_steps(&e);
    let r = run(&mut e, json!({"cmd":"moveText","to":to}));
    assert_eq!(
        text(&e),
        ["betadeltaiotaalpha  gamma", " epsilon zeta", "eta theta "]
    );
    assert_eq!(r.selection, sel(0, 0, 13));
    assert_eq!(undo_steps(&e), before + 1);
    let mut e = engine();
    run(
        &mut e,
        json!({"cmd":"moveText","to":{"p":2,"o":9},"copy":true}),
    );
    assert_eq!(
        text(&e),
        [LINES[0], LINES[1], "eta thetabetadeltaiota iota"]
    );
    // Behind two of the ranges.
    let mut e = engine();
    run(&mut e, json!({"cmd":"moveText","to":{"p":1,"o":13}}));
    assert_eq!(
        text(&e),
        ["alpha  gamma", " epsilonbetadeltaiota zeta", "eta theta "]
    );
    // Onto one of them: nothing.
    let mut e = engine();
    run(&mut e, json!({"cmd":"moveText","to":{"p":1,"o":2}}));
    assert_eq!(text(&e), LINES);
}

#[test]
fn a_tracked_change_is_recorded_in_every_range() {
    let mut e = engine();
    e.session.as_mut().expect("session").set_track_changes(true);
    pick(&mut e);
    run(&mut e, json!({"cmd":"deleteForward"}));
    // The text stays, marked as deleted in three places.
    assert_eq!(text(&e), LINES);
    let review = crate::review::review_state(e.session.as_ref().expect("s"), e.markup_options());
    let v = serde_json::to_value(review).expect("review");
    let deleted: Vec<&str> = v["revisions"]
        .as_array()
        .expect("list")
        .iter()
        .filter_map(|r| r["text"].as_str())
        .collect();
    assert_eq!(deleted, ["beta", "delta", "iota"], "{v}");
}

#[test]
fn ctrl_drag_adds_a_range() {
    let mut e = engine();
    let at = |e: &Engine, p: usize, o: usize| {
        let c = nav::caret_rect(e.layout.document(), Pos::new(p, o)).expect("caret");
        (c.page, c.x, c.y + c.h / 2.0)
    };
    e.command(Command::SetSelection {
        selection: sel(0, 6, 10),
    })
    .expect("first");
    let (page, x, y) = at(&e, 1, 6);
    e.command(Command::AddRange { page, x, y }).expect("add");
    // The spelling marks are refreshed while the new range is still empty.
    run(&mut e, json!({"cmd":"spelling"}));
    let (page, x, y) = at(&e, 1, 13);
    let r = e.command(Command::DragTo { page, x, y }).expect("drag");
    assert_eq!(r.text_ranges, [sel(0, 6, 10), sel(1, 6, 13)]);
    assert_eq!(r.selection, sel(1, 6, 13));
    // Back over the first one: joined.
    let (page, x, y) = at(&e, 0, 8);
    let r = e.command(Command::DragTo { page, x, y }).expect("drag");
    assert_eq!(r.text_ranges.len(), 1);
}

#[test]
fn text_with_similar_formatting_is_selected() {
    let mut e = engine();
    run(
        &mut e,
        json!({"cmd":"formatText","format":{"kind":"italic"}}),
    );
    e.command(Command::SetSelection {
        selection: sel(1, 2, 2),
    })
    .expect("caret");
    let r = e.command(Command::SelectSimilar).expect("similar");
    assert_eq!(r.text_ranges, picked());
    assert_eq!(r.selection, sel(1, 0, 5));
}

/// Every command name, from the parser's own list.
fn command_names() -> Vec<String> {
    let e = serde_json::from_value::<Command>(json!({"cmd":"?"}))
        .expect_err("unknown")
        .to_string();
    let list = e.split("expected one of").nth(1).expect("names");
    list.split('`')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

/// A payload the parser takes: the missing fields are filled in one by one.
fn payload(name: &str) -> Option<Command> {
    let guesses = [
        json!(0),
        json!(true),
        json!("x"),
        json!([]),
        json!({"p":0,"o":0}),
        json!({"anchor":{"p":0,"o":0},"focus":{"p":0,"o":3}}),
        json!({"kind":"bold"}),
        json!({"kind":"bullets"}),
        json!("right"),
        json!("upper"),
        json!("print"),
        json!("all"),
        json!("none"),
        json!("left"),
        json!("before"),
        json!("next"),
        json!("deleteRow"),
        json!("document"),
        json!({}),
    ];
    let parse = |v: &Value| serde_json::from_value::<Command>(v.clone());
    let missing = |e: &serde_json::Error| {
        let m = e.to_string();
        m.strip_prefix("missing field `")
            .and_then(|m| m.split('`').next())
            .map(String::from)
    };
    let mut v = json!({ "cmd": name });
    for _ in 0..12 {
        let field = match parse(&v) {
            Ok(c) => return Some(c),
            Err(e) => missing(&e)?,
        };
        let good = guesses.iter().find_map(|g| {
            let mut t = v.clone();
            t[&field] = g.clone();
            match parse(&t) {
                Ok(_) => Some(t),
                // Another field is asked for next, one that is not there yet.
                Err(e) => missing(&e)
                    .filter(|f| *f != field && t.get(f).is_none())
                    .map(|_| t),
            }
        })?;
        v = good;
    }
    None
}

/// Commands with a payload of their own shape.
#[rustfmt::skip]
fn special(name: &str) -> Option<Value> {
    Some(match name {
        "setListNumbering" => json!({"numbering":{"kind":"restart","value":3}}),
        "insertSectionBreak" => json!({"kind":"nextPage"}),
        "selectMatch" => json!({"match":{"p":0,"start":0,"end":3}}),
        "replace" => json!({"match":{"p":0,"start":0,"end":3},"with":"new"}),
        "setRevisionView" => json!({"view":"original"}),
        "setFormField" => {
            let kind = bo_model::FormFieldKind::CheckBox(bo_model::form::FormCheckBox::default());
            json!({ "field": bo_model::FormField::new(kind, None) })
        }
        "setSelection" => json!({"selection":{"anchor":{"p":0,"o":0},"focus":{"p":0,"o":3}}}),
        "formatText" => json!({"format":{"kind":"bold"}}),
        "formatParagraph" => json!({"format":{"kind":"bullets"}}),
        "inspectFix" => json!({"fix":{"kind":"altText","target":{"kind":"paragraph","para":0},"text":"x"}}),
        "convertNotes" => json!({"mode":"swap"}),
        "mergeInsertRule" => json!({"rule":{"kind":"if","field":"a","op":"=","value":"1","then":"x"}}),
        "mergeEnvelope" => json!({"size":{"id":"dl","width":220.0,"height":110.0},"delivery":"x"}),
        "mergeLabels" => json!({"sheet":{"id":"a","pageWidth":210.0,"pageHeight":297.0,"rows":7,
            "cols":3,"top":15.0,"left":7.0,"labelWidth":63.0,"labelHeight":38.0,"hPitch":66.0,
            "vPitch":38.0},"text":"x","mode":"same"}),
        "applyHeadLooks" => {
            let look = json!({"size":32,"bold":true,"caps":false,"spacing":0});
            json!({ "heads": [look, look, look] })
        }
        "tableEdit" => json!({"edit":{"kind":"deleteRow"}}),
        "setPageSetup" => json!({"setup":{"width":12240,"height":15840,"marginTop":1000,
            "marginBottom":1000,"marginLeft":1000,"marginRight":1000,"header":500,"footer":500}}),
        "insertRuby" => json!({"ruby":{"base":"a","guide":"b","align":"center","size":10,
            "raise":10,"baseSize":20,"lang":"en-US"}}),
        "enclose" => json!({"text":"a","shape":"circle","style":"shrink"}),
        "insertAlignTab" => json!({"align":"Right"}),
        "selectDrawing" => json!({"selection":{"anchor":{"p":0,"o":0},"focus":{"p":0,"o":1}}}),
        "setColumns" => json!({"columns":{"count":2}}),
        "setHyphenation" => json!({"hyphenation":{"auto":true,"zone":null,
            "consecutiveLimit":null,"noCaps":false}}),
        _ => return None,
    })
}

/// No command may change the document at one range and leave the others selected as if they
/// had been changed too: it acts on all of them, or it ends the set.
#[test]
fn every_command_acts_on_all_ranges_or_ends_the_set() {
    let names = command_names();
    assert!(names.len() > 200, "{}", names.len());
    let mut unknown = Vec::new();
    let mut wrong = Vec::new();
    for name in &names {
        let cmd = match special(name) {
            Some(mut v) => {
                v["cmd"] = json!(name);
                serde_json::from_value(v).ok()
            }
            None => payload(name),
        };
        let Some(cmd) = cmd else {
            unknown.push(name.clone());
            continue;
        };
        let all = rule(&cmd) == Rule::All;
        let selects = matches!(
            cmd,
            Command::AddRange { .. }
                | Command::DragTo { .. }
                | Command::SelectRanges { .. }
                | Command::SelectSimilar
        );
        let mut e = engine();
        let before = e.session.as_ref().map(bo_edit::Session::version);
        let _ = e.command(cmd);
        let after = e.session.as_ref().map(bo_edit::Session::version);
        let left = e.selected_ranges().len() > 1;
        if before != after && left && !all && !selects {
            wrong.push(name.clone());
        }
    }
    assert!(wrong.is_empty(), "keep the set after a change: {wrong:?}");
    assert!(unknown.is_empty(), "no payload for {unknown:?}");
}

#[test]
fn copied_ranges_bring_their_notes() {
    let mut e = engine();
    run(
        &mut e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":0,"o":8},"focus":{"p":0,"o":8}}}),
    );
    let s = e.session.as_mut().expect("session");
    s.insert_note(false, "ghi chú").expect("note");
    e.command(Command::SelectRanges {
        ranges: vec![sel(0, 6, 13), sel(1, 0, 5)],
    })
    .expect("ranges");
    let clip = run(&mut e, json!({"cmd":"copy"})).clip.expect("clip");
    assert!(clip.internal.contains("ghi chú"), "{}", clip.internal);
    assert!(clip.text.starts_with("beta"), "{:?}", clip.text);
}
