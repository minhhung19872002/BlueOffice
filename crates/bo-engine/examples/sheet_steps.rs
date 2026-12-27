//! Times the steps of the soak's `shared` cycle on files, one line per file.
use bo_engine::SheetEngine;
use std::time::Instant;

fn main() {
    let block = r#"{"r0":0,"c0":0,"r1":9,"c1":7}"#;
    let row = r#"{"r0":2,"c0":0,"r1":3,"c1":16383}"#;
    let col = r#"{"r0":0,"c0":1,"r1":1048575,"c1":1}"#;
    for file in std::env::args().skip(1) {
        let bytes = std::fs::read(&file).expect("file");
        let mut e = SheetEngine::with_bundled_fonts();
        print!("{file}:");
        let mut t = Instant::now();
        let mut lap = |name: &str, note: String| {
            print!(" {name} {:.2}{note}", t.elapsed().as_secs_f32());
            bo_formula::print_counts();
            t = Instant::now();
        };
        let ok = e.open(&bytes, "fuzz.xlsx").is_ok();
        lap("open", format!("{}", if ok { "" } else { "!" }));
        for (n, c) in [
            ("copy", format!(r#"{{"cmd":"copy","sheet":0,"range":{block}}}"#)),
            ("clip", r#"{"cmd":"clipData","name":"fuzz.xlsx"}"#.to_owned()),
            ("paste", r#"{"cmd":"paste","sheet":0,"row":4,"col":3}"#.to_owned()),
            ("down", format!(r#"{{"cmd":"shiftCells","sheet":0,"range":{row},"down":true,"insert":true}}"#)),
            ("left", format!(r#"{{"cmd":"shiftCells","sheet":0,"range":{col},"down":false,"insert":false}}"#)),
            ("fill", format!(r#"{{"cmd":"fillDir","sheet":0,"range":{block},"dir":"down"}}"#)),
        ] {
            let r = e.exec_json(&c);
            lap(n, if r.is_ok() { String::new() } else { "!".to_owned() });
        }
        let _ = e.set_input(0, 0, 0, "=B2+1");
        lap("type", String::new());
        let _ = e.save("xlsx", 0);
        lap("save", String::new());
        let mut n = 0;
        while matches!(e.undo(), Ok(true)) {
            n += 1;
            lap("undo", format!("#{n}"));
        }
        println!();
    }
}
