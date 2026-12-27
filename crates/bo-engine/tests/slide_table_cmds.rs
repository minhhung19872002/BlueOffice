//! Table Design, Table Layout and bullets: the commands, one undo step each, and the file
//! they are saved to and read from again.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Bullet, Fill, GraphicContent, ShapeNode, Spacing, Table, TextRun};
use bo_pptx::table_presets::{MEDIUM_2_ACCENT_1, PLAIN, PRESETS};
use serde_json::{json, Value};
use std::path::PathBuf;

fn engine() -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-edit-arrange.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "a.pptx").unwrap();
    e
}

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}

fn refused(e: &mut Engine, cmd: &Value) -> String {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    r["error"].as_str().unwrap().to_owned()
}

/// A 3 × 3 table of 300 × 90 points at (100, 100).
fn with_table() -> (Engine, u64) {
    let mut e = engine();
    let r = run(
        &mut e,
        &json!({"cmd": "insertTable", "rows": 3, "cols": 3,
            "rect": {"x": 100, "y": 100, "w": 300, "h": 90}}),
    );
    let id = r["selection"][0]["id"].as_u64().unwrap();
    (e, id)
}

fn table(e: &Engine) -> Table {
    let p = e.presentation().unwrap();
    p.slides[0]
        .data
        .shapes
        .iter()
        .find_map(|n| match n {
            ShapeNode::Frame(f) => match &f.content {
                GraphicContent::Table(t) => Some(t.clone()),
                GraphicContent::Other(_) => None,
            },
            _ => None,
        })
        .unwrap()
}

/// Selects the cells from the one at `a` to the one at `b` (row, column).
fn cells(e: &mut Engine, a: (f64, f64), b: (f64, f64)) -> Value {
    let at = |(r, c): (f64, f64)| (100.0 + c * 100.0 + 50.0, 100.0 + r * 29.2 + 14.0);
    let ((x, y), (u, v)) = (at(a), at(b));
    run(e, &json!({"cmd": "tableHit", "x": x, "y": y}));
    run(
        e,
        &json!({"cmd": "tableHit", "x": u, "y": v, "extend": true}),
    )
}

fn reopened(e: &mut Engine) -> Engine {
    let mut b = Engine::with_bundled_fonts();
    b.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    b
}

fn undo_restores(e: &mut Engine, before: &Table) {
    run(e, &json!({"cmd": "undo"}));
    assert_eq!(&table(e), before);
}

#[test]
fn a_new_table_has_the_usual_style_and_its_state_is_told() {
    let (mut e, id) = with_table();
    let r = run(&mut e, &json!({"cmd": "state"}));
    let f = &r["tableFormat"];
    assert_eq!(f["id"], id);
    assert_eq!(f["style"], MEDIUM_2_ACCENT_1);
    assert_eq!(f["size"], json!([3, 3]));
    assert_eq!(
        (&f["firstRow"], &f["bandRow"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(f["lastRow"], false);
    assert_eq!(f["colWidth"], 100.0);
    assert_eq!(f["margins"], json!([7.2, 3.6, 7.2, 3.6]));
    assert_eq!(f["vert"], "horz");
}

#[test]
fn every_predefined_style_is_in_the_gallery_and_goes_into_the_file() {
    let (mut e, _) = with_table();
    let r = run(&mut e, &json!({"cmd": "tableStyles"}));
    let all = r["tableStyles"].as_array().unwrap();
    assert_eq!(all.len(), PRESETS.len());
    assert!(all
        .iter()
        .all(|s| s["svg"].as_str().unwrap().ends_with("</svg>")));
    let before = table(&e);
    let dark = PRESETS
        .iter()
        .find(|p| p.name() == "Dark Style 1 - Accent 3")
        .unwrap();
    run(&mut e, &json!({"cmd": "setTableStyleId", "id": dark.id}));
    let b = reopened(&mut e);
    let (_, style) = bo_pptx::table_style::table_props(table(&b).props.as_ref());
    assert_eq!(style.as_deref(), Some(dark.id));
    let known = bo_pptx::table_style::deck_styles(b.presentation().unwrap());
    assert!(known.iter().any(|s| s.id == dark.id));
    undo_restores(&mut e, &before);
    assert_eq!(
        refused(&mut e, &json!({"cmd": "setTableStyleId", "id": "{nobody}"})),
        "badStyle"
    );
}

#[test]
fn a_new_style_takes_the_cell_shading_away_unless_it_is_kept() {
    let (mut e, _) = with_table();
    let red = json!({"kind": "solid", "color": {"rgb": "FF0000"}});
    run(&mut e, &json!({"cmd": "tableCellFill", "fill": red}));
    let filled = |e: &Engine| {
        table(e)
            .rows
            .iter()
            .flat_map(|r| &r.cells)
            .filter(|c| c.props.as_ref().is_some_and(|p| p.fill.is_some()))
            .count()
    };
    assert_eq!(filled(&e), 9);
    let id = PRESETS[20].id;
    run(
        &mut e,
        &json!({"cmd": "setTableStyleId", "id": id, "keep": true}),
    );
    assert_eq!(filled(&e), 9);
    run(&mut e, &json!({"cmd": "setTableStyleId"}));
    assert_eq!(filled(&e), 0);
    let r = run(&mut e, &json!({"cmd": "state"}));
    assert_eq!(r["tableFormat"]["style"], PLAIN);
}

#[test]
fn borders_belong_to_both_cells_beside_a_line() {
    let (mut e, _) = with_table();
    let before = table(&e);
    cells(&mut e, (0.0, 0.0), (1.0, 1.0));
    let pen = json!({"color": {"rgb": "000000", "scheme": "accent2"}, "width": 3, "dash": "dash"});
    let r = run(
        &mut e,
        &json!({"cmd": "tableBorders", "which": "outside", "pen": pen}),
    );
    // The cells stay selected.
    assert_eq!(r["table"]["sel"], json!([0, 0, 1, 1]));
    let t = table(&reopened(&mut e));
    let p = |r: usize, c: usize| t.rows[r].cells[c].props.clone().unwrap_or_default();
    let line = p(0, 1).ln_r.unwrap();
    assert_eq!((line.w, line.dash.as_deref()), (Some(38_100), Some("dash")));
    assert_eq!(p(0, 2).ln_l, Some(line.clone()));
    assert_eq!(p(1, 0).ln_b, Some(line.clone()));
    assert_eq!(p(2, 0).ln_t, Some(line));
    assert_eq!((p(0, 0).ln_r, p(0, 0).ln_b), (None, None));
    undo_restores(&mut e, &before);
    // No border hides the one of the style; a diagonal is a line of the cell alone.
    run(&mut e, &json!({"cmd": "tableBorders", "which": "none"}));
    run(
        &mut e,
        &json!({"cmd": "tableBorders", "which": "diagDown", "pen": pen}),
    );
    let t = table(&reopened(&mut e));
    let p = t.rows[1].cells[1].props.clone().unwrap();
    assert_eq!(p.ln_l.unwrap().fill, Some(Fill::None));
    assert!(p.extra.iter().any(|x| x.xml.name == "a:lnTlToBr"));
    assert_eq!(
        refused(&mut e, &json!({"cmd": "tableBorders", "which": "x"})),
        "tableEdit"
    );
}

#[test]
fn text_of_several_cells_is_formatted_at_once() {
    let (mut e, _) = with_table();
    cells(&mut e, (0.0, 0.0), (0.0, 1.0));
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "align", "align": "center"}}),
    );
    run(
        &mut e,
        &json!({"cmd": "tableCells", "anchor": "ctr", "vert": "vert270",
        "margins": [1, 2, 3, 4]}),
    );
    let t = table(&reopened(&mut e));
    for c in 0..3 {
        let cell = &t.rows[0].cells[c];
        let algn = cell.text.as_ref().unwrap().paragraphs[0]
            .props
            .as_ref()
            .and_then(|p| p.algn.clone());
        let p = cell.props.clone().unwrap_or_default();
        let on = c < 2;
        assert_eq!(algn.as_deref(), on.then_some("ctr"));
        assert_eq!(p.anchor.as_deref(), on.then_some("ctr"));
        assert_eq!(bo_pptx::cell_vert(&p), on.then_some("vert270"));
        assert_eq!(p.mar_b, on.then_some(50_800));
    }
}

#[test]
fn sizes_are_set_shared_and_never_below_the_text() {
    let (mut e, _) = with_table();
    let points = |e: &Engine| {
        let t = table(e);
        (
            t.grid.iter().map(|c| c.w / 12_700).collect::<Vec<_>>(),
            t.rows.iter().map(|r| r.h / 12_700).collect::<Vec<_>>(),
        )
    };
    cells(&mut e, (1.0, 0.0), (1.0, 0.0));
    let r = run(
        &mut e,
        &json!({"cmd": "tableCellSize", "height": 60, "width": 160}),
    );
    assert_eq!(points(&e), (vec![160, 100, 100], vec![29, 60, 29]));
    assert_eq!(r["tableFormat"]["rowHeight"], 60.0);
    // One cell: all rows share the height.
    run(&mut e, &json!({"cmd": "tableDistribute", "rows": true}));
    run(&mut e, &json!({"cmd": "tableDistribute", "rows": false}));
    assert_eq!(points(&e), (vec![120; 3], vec![39; 3]));
    // A line inside moves, the table keeps its width; the last one widens it.
    let id = r["tableFormat"]["id"].clone();
    run(
        &mut e,
        &json!({"cmd": "tableMoveLine", "id": id, "column": true, "index": 0, "by": 30}),
    );
    run(
        &mut e,
        &json!({"cmd": "tableMoveLine", "id": id, "column": true, "index": 2, "by": 10}),
    );
    assert_eq!(points(&e).0, vec![150, 90, 130]);
    // The left border: the first column takes it, the right border stays.
    let at = |e: &Engine| {
        let n = e.presentation().unwrap().slides[0]
            .data
            .shapes
            .iter()
            .find_map(|n| match n {
                bo_model::slide::ShapeNode::Frame(f) => f.xfrm.off,
                _ => None,
            });
        let (x, y) = n.unwrap();
        (x / 12_700, y / 12_700)
    };
    let (from, rows) = (at(&e), points(&e).1);
    for (column, by) in [(true, -20), (false, -15)] {
        run(
            &mut e,
            &json!({"cmd": "tableMoveLine", "id": id, "column": column, "index": 0, "by": by, "outer": true}),
        );
    }
    assert_eq!(points(&e).0, vec![170, 90, 130]);
    assert_eq!(points(&e).1[0], rows[0] + 15);
    assert_eq!(at(&e), (from.0 - 20, from.1 - 15));
    // Down past what the text needs: the row stops there, and so does the border.
    run(
        &mut e,
        &json!({"cmd": "tableMoveLine", "id": id, "column": false, "index": 0, "by": 500, "outer": true}),
    );
    let row = points(&e).1[0];
    assert!((25..=31).contains(&row), "{row}");
    assert!((at(&e).1 - (from.1 + rows[0] - row)).abs() <= 1);
    run(&mut e, &json!({"cmd": "undo"}));
    run(&mut e, &json!({"cmd": "undo"}));
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(at(&e), from);
    // Text of 18 points needs its line and the margins.
    run(&mut e, &json!({"cmd": "tableCellSize", "height": 5}));
    let h = points(&e).1[1];
    assert!((25..=31).contains(&h), "{h}");
    run(
        &mut e,
        &json!({"cmd": "tableSize", "width": 740, "height": 300}),
    );
    assert_eq!(points(&e).0, vec![300, 180, 260]);
    let t = table(&e);
    assert_eq!(t.rows.iter().map(|r| r.h).sum::<i64>(), 300 * 12_700);
}

#[test]
fn rows_grow_with_what_is_typed() {
    let (mut e, id) = with_table();
    let before = table(&e).rows[1].h;
    run(
        &mut e,
        &json!({"cmd": "setText", "id": id, "cell": [1, 1], "text": "a\nb\nc"}),
    );
    let t = table(&e);
    assert!(t.rows[1].h > before * 2, "{}", t.rows[1].h);
    assert_eq!(t.rows[0].h, before);
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(table(&e).rows[1].h, before);
}

#[test]
fn a_cell_is_divided_into_equal_parts() {
    let (mut e, _) = with_table();
    let before = table(&e);
    cells(&mut e, (1.0, 1.0), (1.0, 1.0));
    run(&mut e, &json!({"cmd": "tableCellSize", "height": 100}));
    let r = run(
        &mut e,
        &json!({"cmd": "tableSplitCells", "rows": 2, "cols": 3}),
    );
    assert_eq!(r["table"]["sel"], json!([1, 1, 2, 3]));
    let t = table(&reopened(&mut e));
    assert_eq!((t.rows.len(), t.grid.len()), (4, 5));
    let w: Vec<i64> = t.grid.iter().map(|c| c.w).collect();
    assert_eq!(w.iter().sum::<i64>(), 300 * 12_700);
    assert!((w[1] - w[3]).abs() <= 1, "{w:?}");
    assert_eq!(t.rows[1].h, 50 * 12_700);
    // The cells beside it cover the new lines.
    assert_eq!(t.rows[0].cells[1].grid_span, Some(3));
    assert_eq!(t.rows[1].cells[0].row_span, Some(2));
    assert_eq!(t.rows[2].cells[0].v_merge, Some(true));
    assert_eq!(t.rows[2].cells[2].v_merge, None);
    run(&mut e, &json!({"cmd": "undo"}));
    undo_restores(&mut e, &before);
    // A merged cell is divided along the lines it covers.
    cells(&mut e, (0.0, 0.0), (0.0, 1.0));
    run(&mut e, &json!({"cmd": "tableMerge"}));
    run(
        &mut e,
        &json!({"cmd": "tableSplitCells", "rows": 1, "cols": 2}),
    );
    let t = table(&e);
    assert_eq!(t.grid.len(), 3);
    assert_eq!(
        (t.rows[0].cells[0].grid_span, t.rows[0].cells[1].h_merge),
        (None, None)
    );
}

#[test]
fn the_eraser_joins_the_cells_beside_a_line() {
    let (mut e, id) = with_table();
    let r = run(
        &mut e,
        &json!({"cmd": "tableEraseLine", "id": id, "column": true, "index": 0, "at": 2}),
    );
    assert_eq!(r["table"]["sel"], json!([2, 0, 2, 1]));
    assert_eq!(table(&e).rows[2].cells[0].grid_span, Some(2));
}

#[test]
fn the_pen_paints_lines_and_divides_cells() {
    let (mut e, id) = with_table();
    let pen = json!({"color": {"rgb": "FF0000"}, "width": 2.25});
    let draw = |e: &mut Engine, from: [f64; 2], to: [f64; 2]| {
        run(
            e,
            &json!({"cmd": "tableDraw", "id": id, "from": from, "to": to, "pen": pen}),
        );
    };
    // Along the line under the first row, over two columns.
    draw(&mut e, [105.0, 129.0], [295.0, 130.0]);
    let t = table(&e);
    let under = |t: &Table, c: usize| t.rows[0].cells[c].props.clone().and_then(|p| p.ln_b);
    assert_eq!((t.rows.len(), t.grid.len()), (3, 3));
    assert_eq!(under(&t, 1).unwrap().w, Some(28_575));
    assert_eq!(under(&t, 2), None);
    // Down through the first two cells of the second column.
    draw(&mut e, [240.0, 102.0], [240.0, 156.0]);
    let t = table(&e);
    assert_eq!(t.grid.len(), 4);
    assert_eq!(t.grid[1].w, 40 * 12_700);
    assert_eq!(
        (t.rows[0].cells[1].grid_span, t.rows[0].cells[2].h_merge),
        (None, None)
    );
    assert_eq!(t.rows[2].cells[1].grid_span, Some(2));
    assert!(t.rows[1].cells[1].props.clone().unwrap().ln_r.is_some());
}

#[test]
fn select_takes_rows_columns_or_the_frame() {
    let (mut e, _) = with_table();
    cells(&mut e, (1.0, 1.0), (1.0, 1.0));
    let r = run(&mut e, &json!({"cmd": "tableSelectPart", "what": "row"}));
    assert_eq!(r["table"]["sel"], json!([1, 0, 1, 2]));
    let r = run(&mut e, &json!({"cmd": "tableSelectPart", "what": "column"}));
    assert_eq!(r["table"]["sel"], json!([0, 0, 2, 2]));
    let r = run(&mut e, &json!({"cmd": "tableSelectPart", "what": "table"}));
    assert!(r["table"].is_null());
    assert_eq!(r["tableFormat"]["size"], json!([3, 3]));
}

#[test]
fn a_table_has_a_shadow_a_reflection_and_a_background() {
    let (mut e, _) = with_table();
    let shadow = json!({"kind": "shadow", "color": {"rgb": "000000", "transparency": 60},
        "size": 100, "blur": 4, "angle": 45, "distance": 3});
    let reflection = json!({"kind": "reflection", "transparency": 50, "size": 40, "blur": 0,
        "distance": 2});
    run(&mut e, &json!({"cmd": "tableEffect", "effect": shadow}));
    run(&mut e, &json!({"cmd": "tableEffect", "effect": reflection}));
    run(
        &mut e,
        &json!({"cmd": "tableBackground",
        "fill": {"kind": "solid", "color": {"rgb": "00FF00"}}}),
    );
    let b = reopened(&mut e);
    let pr = table(&b).props.unwrap();
    let order: Vec<&str> = pr
        .elements()
        .map(bo_model::slide::XmlElement::local)
        .collect();
    assert_eq!(order, ["solidFill", "effectLst", "tableStyleId"]);
    b.page_json(0).unwrap();
    let r = run(&mut e, &json!({"cmd": "tableEffect", "clear": "shadow"}));
    let kinds: Vec<&Value> = r["tableFormat"]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| &x["kind"])
        .collect();
    assert_eq!(kinds, [&json!("reflection")]);
}

#[test]
fn cells_have_a_bevel_of_their_own() {
    let mut e = engine();
    run(&mut e, &json!({"cmd": "insertTable", "rows": 2, "cols": 2}));
    let plain = e.page_json(0).unwrap();
    let r = run(
        &mut e,
        &json!({"cmd": "tableCellBevel", "preset": "circle"}),
    );
    assert_eq!(r["tableFormat"]["bevel"], "circle");
    let raised = e.page_json(0).unwrap();
    assert!(raised.len() > plain.len());
    let b = reopened(&mut e);
    let cell = table(&b).rows[0].cells[0].props.clone().unwrap();
    assert!(cell.extra.iter().any(|x| x.xml.local() == "cell3D"));
    assert_eq!(b.page_json(0).unwrap(), raised);
    let bad = json!({"cmd": "tableCellBevel", "preset": "none"}).to_string();
    let r: Value = serde_json::from_str(&e.slide_command_json(&bad).unwrap()).unwrap();
    assert_eq!(r["error"], "badPreset");
    run(&mut e, &json!({"cmd": "tableCellBevel"}));
    assert_eq!(e.page_json(0).unwrap(), plain);
}

#[test]
fn bullets_have_a_character_a_colour_a_size_and_a_first_number() {
    let mut e = engine();
    let r = run(
        &mut e,
        &json!({"cmd": "insertTextBox", "text": "one\ntwo\nthree",
            "rect": {"x": 50, "y": 50, "w": 200, "h": 80}}),
    );
    let id = u32::try_from(r["selection"][0]["id"].as_u64().unwrap()).unwrap();
    let paragraphs = |e: &Engine| {
        let p = e.presentation().unwrap();
        p.slides[0]
            .data
            .shapes
            .iter()
            .find_map(|n| match n {
                ShapeNode::Shape(s) if s.nv.id == id => s.text.clone(),
                _ => None,
            })
            .unwrap()
            .paragraphs
    };
    let before = paragraphs(&e);
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"kind": "char", "char": "■", "font": "Arial", "size": 75,
         "color": {"rgb": "", "scheme": "accent2"}}}}),
    );
    for p in paragraphs(&reopened(&mut e)) {
        let pp = p.props.unwrap();
        assert_eq!(pp.bullet, Some(Bullet::Char("■".into())));
        assert_eq!(pp.bu_sz, Some(Some(Spacing::Percent(75_000))));
        assert_eq!(pp.bu_font.unwrap().unwrap().typeface, "Arial");
        assert!(pp.bu_clr.unwrap().is_some());
        assert_eq!((pp.mar_l, pp.indent), (Some(342_900), Some(-342_900)));
    }
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(paragraphs(&e), before);
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"kind": "number", "scheme": "romanUcPeriod", "startAt": 4}}}),
    );
    let b = &r["format"]["bullet"];
    assert_eq!((&b["kind"], &b["startAt"]), (&json!("number"), &json!(4)));
    // Only the size: the numbers stay.
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"size": 120, "textColor": true}}}),
    );
    let b = &r["format"]["bullet"];
    assert_eq!(
        (&b["scheme"], &b["size"]),
        (&json!("romanUcPeriod"), &json!(120.0))
    );
    let r = run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"kind": "none"}}}),
    );
    assert_eq!(r["format"]["bullet"]["kind"], "none");
    assert_eq!(r["format"]["paragraph"]["beforeText"], 0.0);
}

/// A 2 × 1 PNG.
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

#[test]
fn a_picture_bullet_is_a_part_of_the_deck() {
    let mut e = engine();
    run(
        &mut e,
        &json!({"cmd": "insertTextBox", "text": "one",
            "rect": {"x": 50, "y": 50, "w": 200, "h": 40}}),
    );
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"kind": "picture", "picture": PNG}}}),
    );
    let b = reopened(&mut e);
    let p = b.presentation().unwrap();
    let blip = p.slides[0]
        .data
        .shapes
        .iter()
        .filter_map(|n| match n {
            ShapeNode::Shape(s) => s.text.as_ref(),
            _ => None,
        })
        .flat_map(|t| &t.paragraphs)
        .find_map(|p| match p.props.as_ref()?.bullet.as_ref()? {
            Bullet::Blip(x) => x.child("a:blip")?.attr("r:embed").map(str::to_owned),
            _ => None,
        })
        .unwrap();
    assert!(p.slides[0].info.rels.iter().any(|r| r.id == blip));
    let page = b.page_json(0).unwrap();
    assert!(page.contains("/ppt/media/"), "the picture is drawn");
}

#[test]
fn text_of_a_cell_can_be_numbered() {
    let (mut e, id) = with_table();
    run(
        &mut e,
        &json!({"cmd": "setText", "id": id, "cell": [1, 1], "text": "a\nb"}),
    );
    run(&mut e, &json!({"cmd": "tableSelectPart", "what": "row"}));
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "bullet", "bullet":
        {"kind": "number"}}}),
    );
    let t = table(&e);
    let tb = t.rows[1].cells[1].text.clone().unwrap();
    assert!(tb.paragraphs.iter().all(|p| matches!(
        p.props.as_ref().and_then(|p| p.bullet.as_ref()),
        Some(Bullet::AutoNum { .. })
    )));
    assert!(matches!(tb.paragraphs[0].runs[0], TextRun::Run { .. }));
}

#[test]
fn grids_name_the_edges_without_a_border_and_options_keep_the_cells() {
    let (mut e, id) = with_table();
    run(&mut e, &json!({"cmd": "setTableStyleId"}));
    let r = run(
        &mut e,
        &json!({"cmd": "tableSelect", "id": id, "r0": 0, "c0": 0, "r1": 0, "c1": 1}),
    );
    let grid = &r["tableGrids"][0];
    assert_eq!(grid["cols"].as_array().unwrap().len(), 3);
    // A cleared table has no border at all: 4 lines of 3 edges each way.
    assert_eq!(grid["plain"].as_array().unwrap().len(), 24);
    let r = run(&mut e, &json!({"cmd": "tableMerge"}));
    assert_eq!(r["tableGrids"][0]["plain"].as_array().unwrap().len(), 23);
    let r = run(
        &mut e,
        &json!({"cmd": "tableOptions", "lastRow": true, "firstCol": true, "bandCol": true}),
    );
    let f = &r["tableFormat"];
    assert_eq!(
        (&f["lastRow"], &f["firstCol"], &f["lastCol"], &f["bandCol"]),
        (&json!(true), &json!(true), &json!(false), &json!(true))
    );
    assert_eq!(r["table"]["sel"], json!([0, 0, 0, 1]));
}

#[test]
fn word_art_and_text_outline_reach_the_selected_cells_only() {
    let (mut e, id) = with_table();
    for c in 0..2 {
        run(
            &mut e,
            &json!({"cmd": "tableSelect", "id": id, "r0": 0, "c0": c}),
        );
        run(&mut e, &json!({"cmd": "setCellText", "text": "Text"}));
    }
    run(
        &mut e,
        &json!({"cmd": "tableTextPaint", "line": {
        "fill": {"kind": "solid", "color": {"rgb": "FF0000"}}, "width": 1.0}}),
    );
    let line = |e: &Engine, c: usize| {
        let t = table(e);
        let tb = t.rows[0].cells[c].text.clone().unwrap();
        match &tb.paragraphs[0].runs[0] {
            bo_model::slide::TextRun::Run { props, .. } => props.line.clone().and_then(|l| l.w),
            _ => None,
        }
    };
    assert_eq!((line(&e, 0), line(&e, 1)), (None, Some(12_700)));
    let r = run(&mut e, &json!({"cmd": "tableWordArt"}));
    assert_eq!(line(&e, 1), None);
    assert_eq!(r["table"]["sel"], json!([0, 1, 0, 1]));
}
