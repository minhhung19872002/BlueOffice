//! What a copy of all of a document puts on the clipboard, as files, to look at it in other
//! programs without the app:
//!
//! ```bash
//! cargo run --release -p bo-engine --example clip_forms -- out a.docx b.docx
//! ```
//!
//! For `a.docx`: `out/a.html`, `a.txt`, and where there are such forms `a.rtf`, `a.gvml` (the
//! drawing office programs share) and `a.png`; `a.object` when the copy is one embedded object.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use bo_engine::Engine;
use serde_json::{json, Value};
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(out) = args.next() else {
        eprintln!("clip_forms out a.docx…");
        return;
    };
    std::fs::create_dir_all(&out).expect("folder");
    for path in args {
        let name = Path::new(&path).file_stem().expect("name");
        let name = name.to_string_lossy();
        let mut e = Engine::with_bundled_fonts();
        e.open(&std::fs::read(&path).expect("file"), &path)
            .expect("opens");
        let mut run = |cmd: Value| -> Value {
            let r = e.command_json(&cmd.to_string()).expect("command");
            serde_json::from_str(&r).expect("result")
        };
        run(json!({"cmd": "selectAll"}));
        let copy = run(json!({"cmd": "copy"}));
        let clip = &copy["clip"];
        let forms = run(json!({"cmd": "clipForms", "internal": clip["internal"]}));
        let forms = &forms["clip"];
        let put = |ext: &str, data: &[u8]| {
            std::fs::write(Path::new(&out).join(format!("{name}.{ext}")), data).expect("written");
        };
        for (ext, v) in [("html", &clip["html"]), ("txt", &clip["text"])] {
            put(ext, v.as_str().unwrap_or_default().as_bytes());
        }
        for (ext, v) in [
            ("rtf", &forms["rtf"]),
            ("gvml", &forms["drawing"]),
            ("png", &clip["png"]),
        ] {
            if let Some(data) = v.as_str().and_then(|t| STANDARD.decode(t).ok()) {
                put(ext, &data);
            }
        }
        if forms["object"] == true {
            put("object", b"");
        }
        println!("{name}");
    }
}
