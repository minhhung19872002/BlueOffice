//! Everyday typing and moving on a slide (docs/parity/office-behaviour-slide.md rows 30, 39, 56,
//! 62 and 68): Duplicate keeps the distance of the last copy, sizing around the centre, tabs
//! inside a text, the lines as drawn, and AutoCorrect while typing — through the JSON commands,
//! undone, saved and reopened.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn open() -> Engine {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-text-bullets.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "a.pptx").unwrap();
    e
}

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}

fn reopen(e: &Engine) -> Engine {
    let mut back = Engine::with_bundled_fonts();
    back.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    back
}

fn text_box(e: &mut Engine, width: f64) -> u64 {
    let r = run(
        e,
        &json!({"cmd": "insertTextBox", "text": "", "rect": {"x": 100, "y": 100, "w": width, "h": 40}}),
    );
    r["selection"][0]["id"].as_u64().unwrap()
}

/// Left, top, width and height of the first selected shape.
fn rect(r: &Value) -> [f64; 4] {
    let b = &r["selection"][0]["rect"];
    let v = |k: &str| b[k].as_f64().unwrap();
    [
        v("cx") - v("w") / 2.0,
        v("cy") - v("h") / 2.0,
        v("w"),
        v("h"),
    ]
    .map(|x| (x * 100.0).round() / 100.0)
}

/// An editor: what a key does to its text, sent as the application sends it.
struct Typing {
    id: u64,
    cell: Option<[usize; 2]>,
    text: String,
    rev: u64,
}

impl Typing {
    fn new(id: u64) -> Self {
        Typing {
            id,
            cell: None,
            text: String::new(),
            rev: 0,
        }
    }

    fn command(&self, typed: char) -> Value {
        let at = self.text.encode_utf16().count();
        json!({"cmd": "setText", "id": self.id, "text": self.text, "merge": true, "sel": [at, at],
               "cell": self.cell, "typed": typed.to_string(), "rev": self.rev})
    }

    fn follow(&mut self, r: &Value) {
        self.text = r["textEdit"]["text"].as_str().unwrap().to_owned();
        self.rev = r["textEdit"]["rev"].as_u64().unwrap();
    }

    fn keys(&mut self, e: &mut Engine, keys: &str) -> Value {
        let mut r = Value::Null;
        for c in keys.chars() {
            self.text.push(c);
            r = run(e, &self.command(c));
            self.follow(&r);
        }
        r
    }

    fn undo(&mut self, e: &mut Engine) -> Value {
        let r = run(e, &json!({"cmd": "undo"}));
        self.follow(&r);
        r
    }
}

fn typing() -> (Engine, Typing) {
    let mut e = open();
    run(&mut e, &json!({"cmd": "autoCorrect", "reset": true}));
    let id = text_box(&mut e, 400.0);
    (e, Typing::new(id))
}

#[test]
fn duplicate_goes_on_with_the_distance_of_the_last_copy() {
    let mut e = open();
    let r = run(
        &mut e,
        &json!({"cmd": "insertShape", "preset": "rect", "rect": {"x": 100, "y": 100, "w": 50, "h": 30}}),
    );
    assert_eq!(rect(&r), [100.0, 100.0, 50.0, 30.0]);
    let dup = json!({"cmd": "duplicate"});
    assert_eq!(rect(&run(&mut e, &dup)), [112.0, 112.0, 50.0, 30.0]);
    let to = |dx: f64, dy: f64| json!({"cmd": "transform", "transform": {"kind": "move", "dx": dx, "dy": dy}, "snap": false});
    run(&mut e, &to(48.0, -12.0));
    assert_eq!(rect(&run(&mut e, &dup)), [220.0, 100.0, 50.0, 30.0]);
    assert_eq!(rect(&run(&mut e, &dup)), [280.0, 100.0, 50.0, 30.0]);
    // Each copy is a step of its own; the row ends with another selection.
    let r = run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(rect(&r), [220.0, 100.0, 50.0, 30.0]);
    let id = r["selection"][0]["id"].clone();
    run(&mut e, &json!({"cmd": "select", "ids": []}));
    run(&mut e, &json!({"cmd": "select", "ids": [id]}));
    assert_eq!(rect(&run(&mut e, &dup)), [232.0, 112.0, 50.0, 30.0]);
}

#[test]
fn ctrl_sizes_around_the_centre() {
    let mut e = open();
    let shape = |x: f64| json!({"cmd": "insertShape", "preset": "rect", "rect": {"x": x, "y": 200, "w": 100, "h": 50}});
    let a = run(&mut e, &shape(200.0))["selection"][0]["id"].clone();
    let size = |handle: &str, dx: f64, dy: f64, keep: bool, preview: bool| {
        json!({"cmd": "transform", "snap": false, "preview": preview,
               "transform": {"kind": "resizeCenter", "handle": handle, "dx": dx, "dy": dy, "keepAspect": keep}})
    };
    let r = run(&mut e, &size("se", 10.0, 5.0, false, true));
    assert_eq!(r["preview"]["boxes"][0]["w"], 120.0);
    let r = run(&mut e, &size("se", 10.0, 5.0, false, false));
    assert_eq!(rect(&r), [190.0, 195.0, 120.0, 60.0]);
    let r = run(&mut e, &size("e", 60.0, 0.0, true, false));
    assert_eq!(rect(&r), [130.0, 165.0, 240.0, 120.0]);
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(
        rect(&run(&mut e, &json!({"cmd": "undo"}))),
        [200.0, 200.0, 100.0, 50.0]
    );
    // Several shapes: around the centre of all of them (200..500 wide, centre 350).
    let b = run(&mut e, &shape(400.0))["selection"][0]["id"].clone();
    run(&mut e, &json!({"cmd": "select", "ids": [a, b]}));
    let r = run(&mut e, &size("w", -30.0, 0.0, false, false));
    let bounds = &r["bounds"];
    assert_eq!(
        (&bounds["cx"], &bounds["w"]),
        (&json!(350.0), &json!(360.0))
    );
    assert_eq!(rect(&r), [170.0, 200.0, 120.0, 50.0]);
}

#[test]
fn autocorrect_waits_for_the_options() {
    let mut e = open();
    let id = text_box(&mut e, 400.0);
    let mut t = Typing::new(id);
    t.keys(&mut e, "teh \"a\" ");
    assert_eq!(t.text, "teh \"a\" ");
    let r = run(&mut e, &json!({"cmd": "autoCorrect"}));
    assert_eq!(r["autocorrect"]["enabled"], false);
    // One rule switched off, the others work.
    let mut options =
        run(&mut e, &json!({"cmd": "autoCorrect", "reset": true}))["autocorrect"].clone();
    options["smartQuotes"] = json!(false);
    run(&mut e, &json!({"cmd": "autoCorrect", "options": options}));
    t.keys(&mut e, "teh \"a\" ");
    assert_eq!(t.text, "teh \"a\" the \"a\" ");
}

#[test]
fn text_is_corrected_and_one_undo_takes_only_the_correction_back() {
    let (mut e, mut t) = typing();
    let r = t.keys(&mut e, "hello ");
    assert_eq!(
        (t.text.as_str(), &r["corrected"]),
        ("Hello ", &json!("capitalize"))
    );
    let r = t.keys(&mut e, "wiht ");
    assert_eq!(
        (t.text.as_str(), &r["corrected"]),
        ("Hello with ", &json!("replace"))
    );
    t.keys(&mut e, "\"it's\" (c)");
    assert_eq!(t.text, "Hello with “it’s” ©");
    // The correction alone, with the caret after what was typed.
    let r = t.undo(&mut e);
    assert_eq!(t.text, "Hello with “it’s” (c)");
    assert_eq!(r["textEdit"]["end"], 21);
    t.undo(&mut e);
    assert_eq!(t.text, "Hello with “it’s”");
    let r = run(&mut e, &json!({"cmd": "redo"}));
    assert_eq!(r["textEdit"]["text"], "Hello with “it’s” (c)");
}

#[test]
fn a_correction_keeps_the_formatting_around_it() {
    let (mut e, mut t) = typing();
    t.keys(&mut e, "One ");
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bold", "value": true}, "range": [0, 3]}),
    );
    t.keys(&mut e, "- wiht ");
    assert_eq!(t.text, "One – with ");
    let r = run(
        &mut e,
        &json!({"cmd": "textSelect", "id": t.id, "start": 1, "end": 2}),
    );
    assert_eq!(r["format"]["bold"], true);
    let r = run(
        &mut e,
        &json!({"cmd": "textSelect", "id": t.id, "start": 7, "end": 8}),
    );
    assert_eq!(r["format"]["bold"], false);
    // The suffix of an ordinal is raised.
    t.keys(&mut e, "21st ");
    let r = run(
        &mut e,
        &json!({"cmd": "textSelect", "id": t.id, "start": 13, "end": 15}),
    );
    assert_eq!(r["format"]["baseline"], 30000);
    let r = run(
        &mut e,
        &json!({"cmd": "textSelect", "id": t.id, "start": 16, "end": 16}),
    );
    assert_eq!(r["format"]["baseline"], 0);
}

#[test]
fn markers_start_lists() {
    for (marker, kind, scheme) in [
        ("1. ", "numbering", "arabicPeriod"),
        ("a) ", "numbering", "alphaLcParenR"),
        ("* ", "bullets", ""),
    ] {
        let (mut e, mut t) = typing();
        let r = t.keys(&mut e, marker);
        assert_eq!(
            (t.text.as_str(), &r["format"][kind]),
            ("", &json!(true)),
            "{marker}"
        );
        // Undone: the marker as typed, the caret after it.
        let r = t.undo(&mut e);
        assert_eq!(
            (t.text.as_str(), &r["format"][kind]),
            (marker, &json!(false))
        );
        assert_eq!(r["textEdit"]["start"], marker.len());
        run(&mut e, &json!({"cmd": "redo"}));
        t.text.clear();
        t.keys(&mut e, "One\nTwo");
        let back = reopen(&e);
        let xml = json!(back.presentation().unwrap().slides[0].data).to_string();
        assert!(xml.contains("Two"));
        assert!(xml.contains(scheme), "{scheme}");
    }
    // Only at the start of a paragraph, and not in a list again.
    let (mut e, mut t) = typing();
    t.keys(&mut e, "A 1. ");
    assert_eq!(t.text, "A 1. ");
    t.keys(&mut e, "\n1. 1. ");
    assert_eq!(t.text, "A 1. \n1. ");
}

#[test]
fn enter_ends_a_word_and_addresses_become_links() {
    let (mut e, mut t) = typing();
    t.keys(&mut e, "I saw teh\n");
    assert_eq!(t.text, "I saw the\n");
    let r = t.keys(&mut e, "See www.example.com ");
    assert_eq!(
        (t.text.as_str(), &r["corrected"]),
        ("I saw the\nSee www.example.com ", &json!("link"))
    );
    let back = reopen(&e);
    let xml = json!(back.presentation().unwrap().slides[0].data).to_string();
    assert!(xml.contains("hlinkClick"));
    // Undone: plain text, and the next space does not link it again.
    t.undo(&mut e);
    let xml = json!(e.presentation().unwrap().slides[0].data).to_string();
    assert!(!xml.contains("hlinkClick"));
}

#[test]
fn keys_typed_before_the_editor_saw_the_correction_stay() {
    let (mut e, mut t) = typing();
    t.keys(&mut e, "I saw teh");
    // The space and the next two letters leave the editor before an answer comes back.
    let mut answers = Vec::new();
    for c in " do".chars() {
        t.text.push(c);
        answers.push(run(&mut e, &t.command(c)));
    }
    let last = answers.last().unwrap();
    assert_eq!(last["textEdit"]["text"], "I saw the do");
    assert_eq!(last["textEdit"]["end"], 12);
    t.follow(last);
    t.keys(&mut e, "g.");
    assert_eq!(t.text, "I saw the dog.");
    // A correction undone at once is not put back by the next key.
    t.keys(&mut e, " hte ");
    let typed = t.text.clone();
    assert_eq!(typed, "I saw the dog. The ");
    run(&mut e, &json!({"cmd": "undo"}));
    t.text = "I saw the dog. hte x".into();
    t.rev -= 1;
    let r = run(&mut e, &t.command('x'));
    assert_eq!(r["textEdit"]["text"], "I saw the dog. hte x");
}

#[test]
fn table_cells_are_corrected_too() {
    let mut e = open();
    run(&mut e, &json!({"cmd": "autoCorrect", "reset": true}));
    let r = run(&mut e, &json!({"cmd": "insertTable", "rows": 2, "cols": 2}));
    let mut t = Typing::new(r["selection"][0]["id"].as_u64().unwrap());
    t.cell = Some([1, 0]);
    let r = t.keys(&mut e, "total ");
    assert_eq!(
        (t.text.as_str(), &r["corrected"]),
        ("Total ", &json!("capitalizeCell"))
    );
    t.keys(&mut e, "\"x\" ");
    assert_eq!(t.text, "Total “x” ");
    let r = t.undo(&mut e);
    assert_eq!(r["textEdit"]["cell"], json!([1, 0]));
}

#[test]
fn a_tab_inside_a_text_stands_at_its_stop_and_is_saved() {
    let mut e = open();
    let id = text_box(&mut e, 400.0);
    let mut t = Typing::new(id);
    let r = t.keys(&mut e, "a\tb");
    let line = &r["textEdit"]["lines"][0];
    let x = |i: usize, r: &Value| r["textEdit"]["lines"][0]["xs"][i].as_f64().unwrap();
    // The default stops are an inch apart, from the left edge of the text.
    assert_eq!(
        (line["start"].as_u64(), line["end"].as_u64()),
        (Some(0), Some(3))
    );
    assert_eq!(x(2, &r) - x(0, &r), 72.0);
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "tabs",
                "values": {"stops": [{"pos": 100, "align": "left"}], "every": 72}}}),
    );
    assert_eq!(x(2, &r) - x(0, &r), 100.0);
    // A tab alone in its run survives too.
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bold", "value": true}, "range": [1, 2]}),
    );
    let mut back = reopen(&e);
    let r = run(
        &mut back,
        &json!({"cmd": "textSelect", "id": id, "start": 3, "end": 3}),
    );
    assert_eq!(r["textEdit"]["text"], "a\tb");
    assert_eq!(x(2, &r) - x(0, &r), 100.0);
}

#[test]
fn the_lines_of_the_text_as_drawn() {
    let mut e = open();
    let id = text_box(&mut e, 120.0);
    let text = "Kế hoạch 😀 quý bốn của phòng kinh doanh\nHai";
    let n = text.encode_utf16().count();
    let r = run(
        &mut e,
        &json!({"cmd": "setText", "id": id, "text": text, "sel": [n, n]}),
    );
    let lines = r["textEdit"]["lines"].as_array().unwrap();
    assert!(lines.len() > 3);
    let at = |l: &Value, k: &str| l[k].as_u64().unwrap() as usize;
    for (a, b) in lines.iter().zip(&lines[1..]) {
        // A wrapped line ends where the next one starts, a paragraph one before it.
        let gap = at(b, "start") - at(a, "end");
        assert_eq!(gap, usize::from(at(b, "start") == n - 3));
    }
    for l in lines {
        let xs = l["xs"].as_array().unwrap();
        assert_eq!(xs.len(), at(l, "end") - at(l, "start") + 1);
        assert!(xs.windows(2).all(|w| w[0].as_f64() <= w[1].as_f64()));
    }
    assert_eq!(at(lines.last().unwrap(), "end"), n);
    // Turned text has them too, across the page.
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "body", "vert": "vert"}}),
    );
    assert_ne!(r["textEdit"]["lines"].as_array().unwrap().len(), 0);
}

#[test]
fn paragraphs_change_places_with_their_neighbours() {
    let mut e = open();
    let id = text_box(&mut e, 300.0);
    let texts = |e: &Engine| {
        let mut back = reopen(e);
        run(
            &mut back,
            &json!({"cmd": "textSelect", "id": id, "start": 0, "end": 0}),
        )["textEdit"]["text"]
            .clone()
    };
    run(
        &mut e,
        &json!({"cmd": "setText", "id": id, "text": "một\nhai 😀\nba\nbốn", "sel": [5, 6]}),
    );
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "align", "align": "right"}}),
    );
    let step = |e: &mut Engine, up: bool| {
        let r = run(e, &json!({"cmd": "moveParagraphs", "up": up}));
        let t = &r["textEdit"];
        (t["text"].clone(), t["start"].clone(), t["end"].clone())
    };
    // The alignment and the selection go along; at the first place nothing happens.
    let first = (json!("hai 😀\nmột\nba\nbốn"), json!(1), json!(2));
    assert_eq!(step(&mut e, true), first);
    assert_eq!(step(&mut e, true), first);
    let r = run(&mut e, &json!({"cmd": "state"}));
    assert_eq!(r["format"]["align"], "right");
    assert_eq!(texts(&e), "hai 😀\nmột\nba\nbốn");
    // Two paragraphs, down.
    run(
        &mut e,
        &json!({"cmd": "textSelect", "id": id, "start": 1, "end": 9}),
    );
    assert_eq!(
        step(&mut e, false),
        (json!("ba\nhai 😀\nmột\nbốn"), json!(4), json!(12))
    );
    // One step each.
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(texts(&e), "hai 😀\nmột\nba\nbốn");
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(texts(&e), "một\nhai 😀\nba\nbốn");
}

#[test]
fn paragraphs_of_a_table_cell_change_places() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "insertTable", "rows": 2, "cols": 2}));
    let id = r["selection"][0]["id"].as_u64().unwrap();
    run(
        &mut e,
        &json!({"cmd": "setText", "id": id, "text": "a\nbc", "sel": [0, 0], "cell": [1, 0]}),
    );
    let r = run(&mut e, &json!({"cmd": "moveParagraphs", "up": false}));
    assert_eq!(r["textEdit"]["text"], "bc\na");
    assert_eq!(r["textEdit"]["start"], 3);
    run(&mut e, &json!({"cmd": "textExit"}));
    let r = e
        .slide_command_json(r#"{"cmd":"moveParagraphs","up":true}"#)
        .unwrap();
    assert!(r.contains("noText"));
}
