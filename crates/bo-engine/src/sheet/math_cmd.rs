//! Equations over the cells typed in place (ADR-0015): the object is put on a slide as for its
//! format ([`super::shape_format`]), the math command of slides runs there with the caret the
//! editor holds, and the new equation goes back to the sheet. The engine keeps no caret of its own.

use super::{SheetEngine, UndoEntry};
use crate::slide_edit::math::CaretState;
use crate::{EngineError, Result};
use serde::Deserialize;
use serde_json::{json, Value};

/// `{"cmd":"shapeMath","sheet","index","command":{"cmd":"math…"},"caret"?,"latex"?,"join"?}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ShapeMath {
    pub sheet: usize,
    /// 0-based index in the sheet's list of shapes.
    pub index: usize,
    /// A command of the math caret of slides.
    pub command: Value,
    /// Where the caret is; absent: not in an equation yet.
    #[serde(default)]
    pub(super) caret: Option<CaretState>,
    /// The linear form is LaTeX.
    #[serde(default)]
    pub latex: bool,
    /// What this command types belongs to the undo step before it.
    #[serde(default)]
    pub join: bool,
}

/// Whether a command only types or takes back one character.
fn types(command: &Value) -> bool {
    let text = command.get("text").and_then(Value::as_str);
    match command.get("cmd").and_then(Value::as_str) {
        Some("mathInsert") => text.is_some_and(|t| t != " " && t.chars().count() == 1),
        Some("mathDelete") => true,
        _ => false,
    }
}

impl SheetEngine {
    /// The box of an object of the sheet, points: `[x, y, w, h]`.
    fn object_frame(&mut self, sheet: usize, index: usize) -> Result<[f64; 4]> {
        let geom = self.geometry(sheet)?.clone();
        let g = (self.sheet(sheet)?.shape_groups.get(index))
            .ok_or_else(|| EngineError::Sheet("no such object".into()))?;
        let b = bo_sheet::shapes::shape_box(g, &geom);
        Ok([b.x, b.y, b.w, b.h])
    }

    /// Runs a command of the math caret in object `index` →
    /// `{ math, frame, caret, changed, typed, gone, error?, structures? }`; `math` as slides answer it, in
    /// points of the sheet, `null` when the caret is outside.
    pub(super) fn shape_math(&mut self, c: &ShapeMath) -> Result<Value> {
        let name = c.command.get("cmd").and_then(Value::as_str);
        if !name.is_some_and(|n| n.starts_with("math")) {
            return Err(EngineError::BadCommand("not a math command".into()));
        }
        let depth = self.undo.len();
        let mut caret = Some((c.caret.clone(), c.latex));
        let mut command = c.command.clone();
        let corner = self.object_frame(c.sheet, c.index)?;
        // `mathEnter@at` counts from the corner of the object.
        if let Some(Value::Array(at)) = command.get_mut("at") {
            for (v, by) in at.iter_mut().zip(corner) {
                *v = json!(v.as_f64().unwrap_or_default() + by);
            }
        }
        let r = self.run_on_slide(c.sheet, &[c.index], &command, &mut caret)?;
        let changed = r["changed"] == true;
        // An empty equation that was left goes, and its box with it.
        let gone = r["gone"] == true;
        if gone {
            self.exec_json(
                &json!({ "cmd": "deleteShape", "sheet": c.sheet, "index": c.index }).to_string(),
            )?;
        }
        let typed = changed && types(&c.command);
        if typed && c.join && depth > 0 && self.undo.len() == depth + 1 {
            // The entry before holds the workbook as it was when the typing began.
            if matches!(self.undo[depth - 1], UndoEntry::Workbook(_)) {
                self.undo.truncate(depth);
            }
        }
        let result = &r["result"];
        let frame = if gone {
            corner
        } else {
            self.object_frame(c.sheet, c.index)?
        };
        Ok(json!({
            "math": result.get("math"),
            "frame": frame,
            "caret": caret.and_then(|(c, _)| c),
            "changed": changed || gone,
            "typed": typed,
            "gone": gone,
            "error": result.get("error"),
            "structures": result.get("structures"),
        }))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    struct Typing {
        e: SheetEngine,
        caret: Value,
        join: bool,
        last: Value,
    }

    impl Typing {
        fn run(&mut self, command: &Value) -> &Value {
            let cmd = json!({ "cmd": "shapeMath", "sheet": 0, "index": 0, "command": command,
                "caret": self.caret, "join": self.join });
            self.last = serde_json::from_str(&self.e.exec_json(&cmd.to_string()).unwrap()).unwrap();
            self.caret = self.last["caret"].clone();
            self.join = self.last["typed"] == true;
            &self.last
        }

        fn linear(&mut self) -> Value {
            let v = self
                .e
                .exec_json(r#"{"cmd":"equation","sheet":0,"index":0}"#)
                .unwrap();
            serde_json::from_str::<Value>(&v).unwrap()["items"][0]["linear"].clone()
        }
    }

    fn sheet(text: &str) -> Typing {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        let cmd = json!({ "cmd": "insertEquation", "sheet": 0, "cell": [2, 1], "text": text,
            "blank": text.is_empty(), "name": "TextBox" });
        e.exec_json(&cmd.to_string()).unwrap();
        Typing {
            e,
            caret: Value::Null,
            join: false,
            last: Value::Null,
        }
    }

    #[test]
    fn keys_go_into_the_equation_and_one_undo_takes_a_word_back() {
        let mut t = sheet("a/b");
        let r = t.run(&json!({ "cmd": "mathEnter", "end": true }));
        assert!(r["math"]["caret"].is_array(), "{r}");
        assert_eq!(r["changed"], false);
        let depth = t.e.undo.len();
        for c in ["+", "x", "y"] {
            t.run(&json!({ "cmd": "mathInsert", "text": c }));
        }
        assert_eq!(t.linear(), "a/b+xy");
        assert_eq!(t.e.undo.len(), depth + 1);
        // Into the fraction: the caret has a path there.
        for _ in 0..5 {
            t.run(&json!({ "cmd": "mathMove", "motion": "left" }));
        }
        assert_eq!(t.last["math"]["path"].as_array().unwrap().len(), 1);
        t.run(&json!({ "cmd": "mathInsert", "text": "c" }));
        assert_eq!(t.linear(), "a/(cb)+xy");
        t.e.undo().unwrap();
        assert_eq!(t.linear(), "a/b+xy");
        t.e.undo().unwrap();
        assert_eq!(t.linear(), "a/b");
        let file = t.e.save("xlsx", 0).unwrap();
        let mut again = SheetEngine::with_bundled_fonts();
        again.open(&file, "a.xlsx").unwrap();
    }

    #[test]
    fn a_new_equation_is_typed_and_an_empty_one_goes() {
        let mut t = sheet("");
        t.run(&json!({ "cmd": "mathEnter" }));
        for c in "x^2".chars() {
            t.run(&json!({ "cmd": "mathInsert", "text": c.to_string() }));
        }
        t.run(&json!({ "cmd": "mathInsert", "text": " " }));
        assert_eq!(t.linear(), "x^2");
        let r = t.run(&json!({ "cmd": "mathMove", "motion": "exit" }));
        assert!(r["math"].is_null() && r["gone"] == false, "{r}");

        let mut t = sheet("");
        t.run(&json!({ "cmd": "mathEnter" }));
        let r = t.run(&json!({ "cmd": "mathMove", "motion": "exit" }));
        assert_eq!(r["gone"], true, "{r}");
        assert_eq!(t.e.workbook().unwrap().sheets[0].shape_groups.len(), 0);
    }

    #[test]
    fn a_click_puts_the_caret_beside_the_letter() {
        let mut t = sheet("abcdef");
        let r = t.run(&json!({ "cmd": "mathEnter" })).clone();
        let n = |v: &Value| v.as_f64().unwrap();
        let (z, f) = (&r["math"]["zone"], &r["frame"]);
        let at = [n(&z["cx"]) - n(&f[0]), n(&z["cy"]) - n(&f[1])];
        t.caret = Value::Null;
        let r = t.run(&json!({ "cmd": "mathEnter", "at": at }));
        assert_eq!(r["math"]["offset"], 3, "{r}");
    }
}
