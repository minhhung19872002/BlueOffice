//! Form controls on paper (SHEET-FORMCTL-001): drawn where they are, in the state of their
//! linked cells, on pages that reach them; left out when they are set not to print, which
//! the file keeps.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use bo_engine::print::PrintOptions;
use bo_engine::SheetEngine;
use bo_render::{Command, PageList};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, v: Value) -> Value {
    let out = e.exec_json(&v.to_string());
    serde_json::from_str(&out.unwrap_or_else(|err| panic!("{v}: {err}"))).unwrap_or(Value::Null)
}

fn new_engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("t.xlsx").unwrap();
    e
}

fn insert(e: &mut SheetEngine, kind: &str, row: u32, text: &str, spec: Value) -> usize {
    let r = run(
        e,
        json!({"cmd": "insertFormControl", "sheet": 0, "kind": kind, "row": row, "col": 1,
               "text": text}),
    );
    let i = r["index"].as_u64().unwrap() as usize;
    format(e, i, spec);
    i
}

fn format(e: &mut SheetEngine, index: usize, spec: Value) {
    run(
        e,
        json!({"cmd": "formatFormControl", "sheet": 0, "index": index, "spec": spec}),
    );
}

fn all_pages(e: &mut SheetEngine) -> Vec<PageList> {
    e.print_sheets(&PrintOptions::from_json("{}").unwrap())
        .unwrap()
}

fn page(e: &mut SheetEngine) -> PageList {
    all_pages(e).remove(0)
}

fn texts(p: &PageList) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in &p.commands {
        if let Command::Glyphs { text, .. } = c {
            out.push(text.trim().to_owned());
        }
    }
    out
}

/// Ticks in check boxes: a line of two strokes.
fn on_marks(p: &PageList) -> usize {
    let on = |c: &&Command| matches!(c, Command::Path { segs, fill: None, stroke: Some(_) } if segs.len() == 3);
    p.commands.iter().filter(on).count()
}

fn reopen(e: &mut SheetEngine) -> SheetEngine {
    let bytes = e.save("xlsx", 0).unwrap();
    // `BO_KEEP_FILES=<dir>` keeps the files for `bo-cli validate`.
    if let Some(dir) = std::env::var_os("BO_KEEP_FILES") {
        let n = std::fs::read_dir(&dir).unwrap().count();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("c-{n}.xlsx")),
            &bytes,
        )
        .unwrap();
    }
    let mut f = SheetEngine::with_bundled_fonts();
    f.open(&bytes, "t.xlsx").unwrap();
    f
}

#[test]
fn controls_print_with_the_state_of_their_cells() {
    let mut e = new_engine();
    for (r, t) in ["Đỏ", "Xanh", "Vàng"].iter().enumerate() {
        e.set_input(0, r as u32, 7, t).unwrap();
    }
    insert(&mut e, "checkBox", 1, "Đã duyệt", json!({"link": "$F$1"}));
    insert(&mut e, "optionButton", 3, "Chuyển khoản", json!({}));
    insert(
        &mut e,
        "comboBox",
        5,
        "",
        json!({"inputRange": "$H$1:$H$3", "link": "$F$2"}),
    );
    insert(&mut e, "listBox", 7, "", json!({"inputRange": "$H$1:$H$3"}));
    insert(&mut e, "groupBox", 14, "Nhóm", json!({}));
    insert(&mut e, "label", 22, "Nhãn", json!({}));
    insert(&mut e, "scrollBar", 24, "", json!({}));
    insert(&mut e, "spinner", 32, "", json!({}));
    let p = page(&mut e);
    let t = texts(&p);
    for want in ["Đã duyệt", "Chuyển khoản", "Nhóm", "Nhãn"] {
        assert!(t.iter().any(|x| x == want), "{want}: {t:?}");
    }
    // The cells and the list; the combo box shows nothing yet.
    assert_eq!(t.iter().filter(|x| *x == "Xanh").count(), 2, "{t:?}");
    assert_eq!(on_marks(&p), 0);
    // The linked cells decide.
    e.set_input(0, 0, 5, "TRUE").unwrap();
    e.set_input(0, 1, 5, "2").unwrap();
    let p = page(&mut e);
    assert_eq!(on_marks(&p), 1);
    assert_eq!(texts(&p).iter().filter(|x| *x == "Xanh").count(), 3);
    reopen(&mut e);
    // PDF as well.
    let pdf = e.print_pdf_json("{}").unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[test]
fn a_control_is_where_its_cells_are() {
    let mut e = new_engine();
    e.set_input(0, 0, 0, "x").unwrap();
    insert(&mut e, "checkBox", 3, "Ở đây", json!({}));
    let p = page(&mut e);
    let info = run(&mut e, json!({"cmd": "pageLayout", "sheet": 0}));
    // Origin of A1 on the page: the margins (0.7 in, 0.75 in) and the 0.48 pt cells stand inside
    // them; B4 is one column and three
    // rows further.
    let cells = &info["pages"][0]["cells"];
    let (x, y) = (cells["x"].as_f64().unwrap(), cells["y"].as_f64().unwrap());
    assert!(
        (x - 50.88).abs() < 1e-3 && (y - 54.48).abs() < 1e-3,
        "{x} {y}"
    );
    let (col, row) = (
        cells["colW"][0][1].as_f64().unwrap(),
        cells["rowH"][0][1].as_f64().unwrap(),
    );
    // Its own clip, within the transform of the cells.
    let i = p
        .commands
        .iter()
        .position(|c| matches!(c, Command::Glyphs { text, .. } if text.trim() == "Ở đây"))
        .unwrap();
    let clip = p.commands[..i].iter().rev().find_map(|c| match c {
        Command::PushClip { x, y, w, h } => Some([*x, *y, *w, *h].map(f64::from)),
        _ => None,
    });
    let want = [col, 3.0 * row, 2.0 * col, row];
    for (a, b) in clip.unwrap().iter().zip(want) {
        assert!((a - b).abs() < 0.01, "{clip:?} {want:?}");
    }
}

#[test]
fn pages_reach_controls_beyond_the_data() {
    let mut e = new_engine();
    e.set_input(0, 0, 0, "x").unwrap();
    let i = insert(&mut e, "checkBox", 60, "Xa", json!({}));
    let pages = |e: &mut SheetEngine| all_pages(e).len();
    assert_eq!(pages(&mut e), 2);
    format(&mut e, i, json!({"print": false}));
    assert_eq!(pages(&mut e), 1);
    e.undo().unwrap();
    assert_eq!(pages(&mut e), 2);
    // Draft quality leaves objects out (§18.3.1.63 pageSetup/@draft).
    run(
        &mut e,
        json!({"cmd": "setPageSetup", "sheet": 0, "draft": true, "printArea": {"r0": 54, "c0": 0, "r1": 64, "c1": 5}}),
    );
    assert_eq!(texts(&page(&mut e)), [""; 0]);
}

#[test]
fn not_printing_is_kept_in_the_file() {
    let mut e = new_engine();
    e.set_input(0, 0, 0, "x").unwrap();
    insert(&mut e, "button", 1, "Tính", json!({}));
    insert(&mut e, "checkBox", 4, "Có in", json!({}));
    let state = |e: &mut SheetEngine| -> Vec<bool> {
        let l = run(e, json!({"cmd": "formControls", "sheet": 0}));
        let l = l.as_array().unwrap().clone();
        l.iter().map(|c| c["print"].as_bool().unwrap()).collect()
    };
    // A new button is for the screen only.
    assert_eq!(state(&mut e), [false, true]);
    assert_eq!(texts(&page(&mut e)), ["x", "Có in"]);
    let mut f = reopen(&mut e);
    assert_eq!(state(&mut f), [false, true]);
    assert_eq!(texts(&page(&mut f)), ["x", "Có in"]);
    // The other way round on controls that are in the file already.
    format(&mut f, 0, json!({"print": true}));
    format(&mut f, 1, json!({"print": false}));
    assert_eq!(texts(&page(&mut f)), ["x", "Tính"]);
    let mut g = reopen(&mut f);
    assert_eq!(state(&mut g), [true, false]);
    assert_eq!(texts(&page(&mut g)), ["x", "Tính"]);
    let bytes = g.save("xlsx", 0).unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let sheet = pkg.part("/xl/worksheets/sheet1.xml").unwrap();
    let xml = String::from_utf8_lossy(&sheet.data);
    assert_eq!(xml.matches("print=\"0\"").count(), 1, "{xml}");
}

/// First glyph run saying `text`: its left end, baseline and size.
fn run_at(p: &PageList, text: &str) -> (f32, f32, f32) {
    p.commands
        .iter()
        .find_map(|c| match c {
            Command::Glyphs {
                x,
                y,
                size,
                text: t,
                ..
            } if t.trim() == text => Some((*x, *y, *size)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn a_caption_stands_where_the_file_says() {
    let mut e = new_engine();
    insert(&mut e, "button", 1, "Nut", json!({"print": true}));
    insert(&mut e, "checkBox", 6, "Dau", json!({}));
    let first = page(&mut e);
    // The same in the file as in the window that made it: a button in the middle.
    let mut f = reopen(&mut e);
    for want in ["Nut", "Dau"] {
        assert_eq!(run_at(&page(&mut f), want), run_at(&first, want), "{want}");
    }
    assert!((run_at(&first, "Dau").2 - 8.0).abs() < 1e-3);
    // A file that names no place has the caption at the top left.
    let bytes = f.save("xlsx", 0).unwrap();
    let mut pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let name = pkg
        .parts()
        .iter()
        .map(|p| p.name.clone())
        .find(|n| n.ends_with(".vml"))
        .unwrap();
    let vml = String::from_utf8(pkg.part(&name).unwrap().data.clone()).unwrap();
    assert!(vml.contains("<x:TextHAlign>Center</x:TextHAlign>"), "{vml}");
    let vml = vml
        .replace("<x:TextHAlign>Center</x:TextHAlign>", "")
        .replace("<x:TextVAlign>Center</x:TextVAlign>", "");
    pkg.put_part(&name, vml.into_bytes());
    let mut g = SheetEngine::with_bundled_fonts();
    g.open(&pkg.write().unwrap(), "t.xlsx").unwrap();
    let (old, new) = (run_at(&first, "Nut"), run_at(&page(&mut g), "Nut"));
    assert!(new.0 < old.0 && new.1 < old.1, "{old:?} {new:?}");
}
