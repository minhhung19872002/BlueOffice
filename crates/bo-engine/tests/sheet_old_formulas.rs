//! Workbooks with formulas as BlueSheet wrote them before 2026-12-27 — sheets without
//! `sheetViews`, newer functions without their `_xlfn.` prefix, no version of the results in
//! `docProps/app.xml` — open with the same formulas and results.
use bo_engine::sheet::SheetEngine;
use std::io::{Cursor, Read, Write};

const FORMULAS: [&str; 14] = [
    "=SUM(A1:A5)",
    "=IF(A1>1,\"big\",\"small\")",
    "=VLOOKUP(3,A1:B5,2,FALSE)",
    "=XLOOKUP(4,A1:A5,B1:B5)",
    "=IFS(A2=1,\"one\",A2=2,\"two\")",
    "=TEXTJOIN(\"-\",TRUE,B1:B5)",
    "=CONCAT(B1:B3)",
    "=LET(x,A5,x*x)",
    "=MAXIFS(A1:A5,A1:A5,\"<4\")",
    "=SUM(FILTER(A1:A5,A1:A5>2))",
    "=SUM(SORT(A1:A5))",
    "=STDEV.S(A1:A5)",
    "=SUM(MAP(A1:A5,LAMBDA(v,v+1)))",
    "=ROUND(AVERAGE(A1:A5)/7,3)",
];

fn engine() -> SheetEngine {
    SheetEngine::with_bundled_fonts()
}

/// The file with the text of its parts changed; `None` leaves a part out.
fn rewritten(data: &[u8], change: impl Fn(&str, String) -> String) -> Vec<u8> {
    let mut from = zip::ZipArchive::new(Cursor::new(data)).expect("zip");
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..from.len() {
        let mut f = from.by_index(i).expect("part");
        let name = f.name().expect("name").into_owned();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).expect("read");
        let bytes = match String::from_utf8(bytes) {
            Ok(s) => change(&name, s).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        to.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .expect("start");
        to.write_all(&bytes).expect("write");
    }
    to.finish().expect("finish").into_inner()
}

fn shown(e: &SheetEngine) -> Vec<(String, String)> {
    (0..FORMULAS.len() as u32)
        .map(|r| {
            let c = e.cell(0, r, 3).expect("cell");
            (c.input, c.display)
        })
        .collect()
}

#[test]
fn old_formulas_open_with_their_results() {
    let mut e = engine();
    e.new_workbook("Book1.xlsx").expect("workbook");
    for r in 0..5u32 {
        e.set_input(0, r, 0, &(r + 1).to_string()).expect("number");
        e.set_input(0, r, 1, ["a", "b", "c", "d", "e"][r as usize])
            .expect("text");
    }
    for (r, f) in FORMULAS.iter().enumerate() {
        e.set_input(0, r as u32, 3, f).expect(f);
    }
    let want = shown(&e);
    assert!(
        want.iter()
            .all(|(_, d)| !d.is_empty() && !d.starts_with('#')),
        "{want:?}"
    );
    let today = e.save("xlsx", 0).expect("save");
    let view = "<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>";
    let old = rewritten(&today, |name, s| match name {
        "docProps/app.xml" => s
            .split_once("<AppVersion>")
            .and_then(|(a, rest)| Some(format!("{a}{}", rest.split_once("</AppVersion>")?.1)))
            .unwrap_or(s),
        _ if name.starts_with("xl/worksheets/sheet") => {
            assert!(s.contains("<sheetViews>"), "{name} has a view today");
            s.replace(view, "")
                .replace("_xlfn._xlws.", "")
                .replace("_xlfn.", "")
                .replace("_xlpm.", "")
        }
        _ => s,
    });
    for data in [&today, &old] {
        let mut e = engine();
        e.open(data, "old.xlsx").expect("open");
        assert_eq!(shown(&e), want);
        // Changed, they are calculated again, and saved they are files of today.
        e.set_input(0, 4, 0, "10").expect("number");
        assert_eq!(e.cell(0, 0, 3).expect("cell").display, "20");
        let again = e.save("xlsx", 0).expect("save");
        let mut z = zip::ZipArchive::new(Cursor::new(&again)).expect("zip");
        let mut xml = String::new();
        z.by_name("xl/worksheets/sheet1.xml")
            .expect("sheet")
            .read_to_string(&mut xml)
            .expect("read");
        assert!(xml.contains("<sheetViews>"));
        assert!(xml.contains("_xlfn.XLOOKUP("), "{xml}");
    }
}
