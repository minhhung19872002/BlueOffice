//! `bo-cli commands`: drive the engines with the JSON commands of the applications, one per
//! line of standard input, one answer line each. For checks that edit many files the way a
//! person does and open the saved copies elsewhere.
//!
//! Lines with `do` are for the session: `{"do":"open","file":F}`, `{"do":"save","file":F}`,
//! `{"do":"render"}` (lay out every page or slide). Any other line is a command of the open
//! file: `bo_engine::edit::Command`, `SheetCommand` or `SlideCommand`.

use bo_script::Document;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

type Error = Box<dyn std::error::Error>;

/// Runs until the end of `input`. A command that fails answers `{"error":…}` and the session
/// goes on.
pub fn run(input: impl BufRead, mut output: impl Write) -> Result<(), Error> {
    let mut doc: Option<Document> = None;
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match step(&mut doc, &line) {
            Ok(v) => v,
            Err(e) => json!({ "error": e.to_string() }).to_string(),
        };
        writeln!(output, "{}", answer.replace(['\r', '\n'], " "))?;
        output.flush()?;
    }
    Ok(())
}

fn step(doc: &mut Option<Document>, line: &str) -> Result<String, Error> {
    let v: Value = serde_json::from_str(line)?;
    let file = || v["file"].as_str().ok_or("no \"file\"");
    match v["do"].as_str() {
        Some("open") => {
            let path = Path::new(file()?);
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let opened = Document::open(&std::fs::read(path)?, name, "en-US")?;
            let app = opened.app().as_str();
            *doc = Some(opened);
            Ok(json!({ "app": app }).to_string())
        }
        Some("save") => {
            let path = Path::new(file()?);
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let bytes = doc.as_mut().ok_or("no open file")?.save(ext)?;
            std::fs::write(path, &bytes)?;
            Ok(json!({ "size": bytes.len() }).to_string())
        }
        Some("render") => {
            let pages = match doc.as_ref().ok_or("no open file")? {
                Document::Doc(e) => {
                    let n = e.page_count();
                    for i in 0..n {
                        e.page_json(i)?;
                    }
                    n
                }
                Document::Slide(e) => {
                    let n = e.slide_count();
                    for i in 0..n {
                        e.slide_json(i)?;
                    }
                    n
                }
                Document::Sheet(_) => 0,
            };
            Ok(json!({ "pages": pages }).to_string())
        }
        Some(other) => Err(format!("unknown step '{other}'").into()),
        None => Ok(match doc.as_mut().ok_or("no open file")? {
            Document::Doc(e) => e.command_json(line)?,
            Document::Slide(e) => e.slide_command_json(line)?,
            Document::Sheet(e) => e.exec_json(line)?,
        }),
    }
}
