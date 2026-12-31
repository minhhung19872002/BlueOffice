//! The figures of a chart are those of its data in all three apps: a series on the secondary axis
//! keeps its name, values and cells, and numbers are shown as a cell of the format General does.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::{SheetEngine, ViewRequest};
use bo_engine::Engine;
use bo_model::sheet::{CellValue, Workbook};
use bo_opc::{Limits, Package};
use bo_render::{Command, PageList};
use serde_json::{json, Value};

const DECK: &[u8] = include_bytes!("../../../tests/corpus/slide/slide-text-bullets.pptx");

enum App {
    Slide(Box<Engine>),
    Doc(Box<Engine>),
    Sheet(Box<SheetEngine>),
}

impl App {
    /// A chart of the columns `data` in each app.
    fn all(data: &[&[f64]]) -> [App; 3] {
        let rows = data[0].len();
        let grid = json!({
            "categories": (1..=rows).map(|r| r.to_string()).collect::<Vec<_>>(),
            "series": data.iter().enumerate()
                .map(|(s, v)| json!({"name": format!("S{}", s + 1), "values": v}))
                .collect::<Vec<_>>(),
        });
        let insert = json!({"cmd": "insertChart", "kind": "column", "data": grid}).to_string();
        let mut slide = Engine::with_bundled_fonts();
        slide.open(DECK, "a.pptx").unwrap();
        slide.slide_command_json(&insert).unwrap();
        let mut doc = Engine::with_bundled_fonts();
        doc.open(b"Chart", "new.txt").unwrap();
        doc.command_json(&insert).unwrap();
        let mut sheet = SheetEngine::with_bundled_fonts();
        sheet.new_workbook("Book1.xlsx").unwrap();
        for r in 0..rows {
            let row = r as u32 + 1;
            sheet.set_input(0, row, 0, &format!("K{row}")).unwrap();
        }
        for (c, v) in (1..).zip(data) {
            sheet.set_input(0, 0, c, &format!("S{c}")).unwrap();
            for (r, v) in (1..).zip(*v) {
                // Typed as in Vietnamese.
                let v = v.to_string().replace('.', ",");
                sheet.set_input(0, r, c, &v).unwrap();
            }
        }
        let range = json!({"r0": 0, "c0": 0, "r1": rows, "c1": data.len()});
        let insert = json!({"cmd": "insertChart", "sheet": 0, "kind": "column", "range": range});
        sheet.exec_json(&insert.to_string()).unwrap();
        [
            App::Slide(slide.into()),
            App::Doc(doc.into()),
            App::Sheet(sheet.into()),
        ]
    }

    fn change(&mut self, elements: &Value) {
        let v = json!({"cmd": "setChart", "elements": elements}).to_string();
        let r = match self {
            App::Slide(e) => e.slide_command_json(&v).unwrap(),
            App::Doc(e) => e.command_json(&v).unwrap(),
            App::Sheet(e) => {
                let v = json!({"cmd": "chartDesign", "sheet": 0, "index": 0, "elements": elements});
                e.exec_json(&v.to_string()).unwrap()
            }
        };
        let r: Value = serde_json::from_str(&r).unwrap();
        assert!(r["error"].is_null(), "{r}");
    }

    fn save(&mut self) -> Vec<u8> {
        match self {
            App::Slide(e) => e.save_pptx().unwrap(),
            App::Doc(e) => e.save_docx().unwrap(),
            App::Sheet(e) => e.save("xlsx", 0).unwrap(),
        }
    }

    /// The numbers drawn, with a point before the decimals.
    fn texts(&mut self) -> Vec<String> {
        let of = |p: &PageList| {
            let texts = p.commands.iter().filter_map(|c| match c {
                Command::Glyphs { text, .. } => Some(text.trim().replace(',', ".")),
                _ => None,
            });
            texts.collect()
        };
        match self {
            App::Slide(e) | App::Doc(e) => of(e.page(0).unwrap()),
            App::Sheet(e) => {
                let view = ViewRequest {
                    sheet: 0,
                    scroll_x: 0.0,
                    scroll_y: 0.0,
                    width: 1600.0,
                    height: 1200.0,
                };
                of(&e.render(&view).unwrap())
            }
        }
    }
}

/// The cells of `Sheet1!$B$2:$B$6`, or of one cell, as text.
fn cells(wb: &Workbook, reference: &str) -> Vec<String> {
    let (sheet, range) = reference.rsplit_once('!').unwrap();
    let sheet = wb
        .sheets
        .iter()
        .find(|s| s.name == sheet.trim_matches('\''));
    let range = range.replace('$', "");
    let place = |c: &str| {
        let (col, row) = c.split_at(1);
        let col = u32::from(col.as_bytes()[0] - b'A');
        (row.parse::<u32>().unwrap() - 1, col)
    };
    let (a, z) = range.split_once(':').unwrap_or((&range, &range));
    let ((r0, c), (r1, _)) = (place(a), place(z));
    (r0..=r1)
        .map(|r| match &sheet.unwrap().cell(r, c).unwrap().value {
            CellValue::Number(v) => v.to_string(),
            CellValue::Text(t) => t.clone(),
            v => format!("{v:?}"),
        })
        .collect()
}

/// Name and values of every series in the chart part; the cells they refer to have to hold the same.
fn series(file: &[u8]) -> Vec<(String, Vec<String>)> {
    let p = Package::read(file, &Limits::default()).unwrap();
    let book = p.parts().iter().find(|p| p.name.ends_with(".xlsx"));
    let wb = bo_xlsx::read_xlsx(book.map_or(file, |b| &b.data)).unwrap();
    let mut out = Vec::new();
    for part in p
        .parts()
        .iter()
        .filter(|p| p.name.contains("/charts/chart"))
    {
        let xml = String::from_utf8_lossy(&part.data);
        for s in xml.split("<c:ser>").skip(1) {
            let s = s.split_once("</c:ser>").unwrap().0;
            let of = |tag: &str| {
                let s = s.split_once(&format!("<c:{tag}>")).unwrap().1;
                let s = s.split_once(&format!("</c:{tag}>")).unwrap().0;
                let f = s.split_once("<c:f>").unwrap().1.split_once('<').unwrap().0;
                let v = s.split("<c:v>").skip(1);
                let v: Vec<String> = v.map(|v| v.split('<').next().unwrap().to_owned()).collect();
                assert_eq!(cells(&wb, f), v, "{f}");
                v
            };
            out.push((of("tx").remove(0), of("val")));
        }
    }
    out.sort();
    out
}

/// The names of the series of each group of columns: the second group is on the secondary axis.
fn groups(file: &[u8]) -> Vec<Vec<String>> {
    let p = Package::read(file, &Limits::default()).unwrap();
    let part = (p.parts().iter()).find(|p| p.name.contains("/charts/chart"));
    let xml = String::from_utf8_lossy(&part.unwrap().data).into_owned();
    let names = |g: &str| {
        let sers = g.split("<c:ser>").skip(1);
        let name = |s: &str| {
            s.split("<c:v>")
                .nth(1)
                .unwrap()
                .split('<')
                .next()
                .unwrap()
                .to_owned()
        };
        let mut names: Vec<String> = sers.map(name).collect();
        names.sort();
        names
    };
    let groups = xml.split("<c:barChart>").skip(1);
    groups
        .map(|g| names(g.split("</c:barChart>").next().unwrap()))
        .collect()
}

#[test]
fn a_series_on_the_other_axis_keeps_its_data() {
    let data: [&[f64]; 4] = [
        &[120.0, 90.0, 150.0],
        &[44.0, 48.0, 52.0],
        &[55.0, 58.0, 57.0],
        &[32.0, 41.0, 39.0],
    ];
    for mut app in App::all(&data) {
        let was = series(&app.save());
        assert_eq!(was.len(), 4);
        let one: [&[&str]; 2] = [&["S1", "S3", "S4"], &["S2"]];
        let two: [&[&str]; 2] = [&["S3", "S4"], &["S1", "S2"]];
        for (change, want) in [
            (json!({"series": [{"index": 1, "secondary": true}]}), one),
            (json!({"labels": {"value": true}}), one),
            (json!({"series": [{"index": 0, "secondary": true}]}), two),
            (json!({"dataTable": {"show": true}}), two),
        ] {
            app.change(&change);
            let file = app.save();
            assert_eq!(series(&file), was, "{change}");
            // The one that was asked for is on the axis, not another in its place.
            assert_eq!(groups(&file), want, "{change}");
        }
    }
}

/// Read off the reference spreadsheet: 5.0496 and 9.333333333 in full, 4E+43, steps of 0.005.
#[test]
fn numbers_are_shown_as_a_cell_does() {
    let labels = json!({"labels": {"value": true}});
    let cases: [(&[f64], &[&str]); 4] = [
        (&[5.006, 5.019, 5.0496], &["5.006", "5.019", "5.0496"]),
        (&[28.0 / 3.0, 14.0], &["9.333333333", "14"]),
        (&[1e43, 3.9e43], &["1E+43", "3.9E+43", "4E+43"]),
        (&[0.012, 0.034], &["0.012", "0.034", "0.005", "0.015"]),
    ];
    for (values, want) in cases {
        for (i, app) in App::all(&[values]).iter_mut().enumerate() {
            app.change(&labels);
            let texts = app.texts();
            for w in want {
                assert!(texts.iter().any(|t| t == w), "app {i}, {w}: {texts:?}");
            }
        }
    }
}
