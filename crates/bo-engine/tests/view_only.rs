//! Commands a hosted read-only viewer may run (`DOC_VIEW_COMMANDS`, `DOC_QUERY_COMMANDS` and
//! `DOC_READ_COMMANDS` of the TypeScript packages) change nothing in the document.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, v: &Value) -> Value {
    serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap()
}

/// Text with a heading, a table, a field, a bookmark, a header and a note.
fn doc() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    for c in [
        json!({"cmd": "insertText", "text": "Title"}),
        json!({"cmd": "applyStyle", "id": "Heading1"}),
        json!({"cmd": "bookmarkAdd", "name": "here"}),
        json!({"cmd": "splitParagraph"}),
        json!({"cmd": "insertText", "text": "Some words of the text. "}),
        json!({"cmd": "insertField", "instr": "PAGE"}),
        json!({"cmd": "insertNote", "endnote": false, "text": "note"}),
        json!({"cmd": "closeHeaderFooter"}),
        json!({"cmd": "insertTable", "rows": 2, "cols": 2}),
        json!({"cmd": "editHeaderFooter", "page": 0, "header": true}),
        json!({"cmd": "insertText", "text": "head"}),
        json!({"cmd": "closeHeaderFooter"}),
    ] {
        let r = run(&mut e, &c);
        assert!(r["error"].is_null(), "{c}: {}", r["error"]);
    }
    e
}

#[test]
fn view_commands_and_queries_change_no_content() {
    let sel = |o: usize| json!({"anchor": {"p": 1, "o": o}, "focus": {"p": 1, "o": o + 4}});
    let mut e = doc();
    let was = e.document().unwrap().clone();
    let bytes = e.save_docx().unwrap();
    let steps = run(&mut e, &json!({"cmd": "historyLen"}))["count"].clone();
    for c in [
        json!({"cmd": "setViewLayout", "mode": "web", "width": 400}),
        json!({"cmd": "setViewLayout", "mode": "draft"}),
        json!({"cmd": "setViewLayout", "mode": "read", "width": 300, "height": 400}),
        json!({"cmd": "setViewLayout", "mode": "print"}),
        json!({"cmd": "showFormattingMarks", "on": true}),
        json!({"cmd": "showTableGridlines", "on": true}),
        json!({"cmd": "highlightMergeFields", "on": true}),
        json!({"cmd": "showFieldCodes", "on": true}),
        json!({"cmd": "showFieldCodes", "on": false}),
        json!({"cmd": "findResults", "query": "words"}),
        json!({"cmd": "tableLineAt", "page": 0, "x": 100, "y": 100, "reach": 5}),
        json!({"cmd": "equation"}),
        json!({"cmd": "equationTemplates"}),
        json!({"cmd": "pageLayout"}),
        json!({"cmd": "design"}),
        json!({"cmd": "revealFormatting"}),
        json!({"cmd": "styleInspector"}),
        json!({"cmd": "signatureLines"}),
        json!({"cmd": "blockSelect", "page": 0, "x": 100, "y": 100}),
        json!({"cmd": "blockSelect", "page": 0, "x": 160, "y": 130, "extend": true}),
        json!({"cmd": "blockClear"}),
        json!({"cmd": "selectRanges", "ranges": [sel(0), sel(6)]}),
        json!({"cmd": "addRange", "page": 0, "x": 120, "y": 100}),
        json!({"cmd": "selectSimilar"}),
        json!({"cmd": "selectSentence", "page": 0, "x": 120, "y": 100}),
        json!({"cmd": "bookmarkGoTo", "name": "here"}),
        json!({"cmd": "nextField", "forward": true}),
        json!({"cmd": "styleSelectAll", "id": "Heading1"}),
        json!({"cmd": "exportFile", "format": "html"}),
        json!({"cmd": "saveThemeFile"}),
        json!({"cmd": "saveFormat", "ext": "docx"}),
    ] {
        let r = run(&mut e, &c);
        // A new document has no theme part to save.
        let none = c["cmd"] == "saveThemeFile" && r["error"] == "noTheme";
        assert!(none || r["error"].is_null(), "{c}: {}", r["error"]);
        assert!(*e.document().unwrap() == was, "{c} changed the document");
    }
    assert_eq!(run(&mut e, &json!({"cmd": "historyLen"}))["count"], steps);
    assert_eq!(e.save_docx().unwrap(), bytes);
}
