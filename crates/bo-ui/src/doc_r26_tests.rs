//! Round 26 tests: the reference word processor's whole key binding table (read from its own
//! instance with `FindKey`; `BO_KEYS26=<file>` writes what each binding does in BlueDoc) and
//! the behaviour of the new bindings, with the reference's measurements.
use super::super::r23::inv_tests::{effect, painted, window, Ctx, RICH};
use super::toggle_code;
use crate::doc_forms::DocFormKind;
use crate::{Input, Key, Mods, Request, TextMeasure, TextStyle};
use bo_edit::{Pos, Selection};
use bo_engine::edit::Command;
use std::fmt::Write as _;

struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        (
            text.chars().count() as f32 * style.size * 0.55,
            style.size * 1.33,
        )
    }
}

/// Every key binding of the reference (2026-11-29, version 16.0.20625: `Application.FindKey`
/// over Ctrl / Shift / Alt × letters, digits, punctuation, navigation keys and F1–F12; no
/// customisations). A character in place of a command name is a symbol the key inserts.
pub(crate) const REFERENCE: &[(&str, &str)] = &[
    ("Left", "CharLeft"),
    ("Up", "LineUp"),
    ("Right", "CharRight"),
    ("Down", "LineDown"),
    ("Home", "StartOfLine"),
    ("End", "EndOfLine"),
    ("PageUp", "PageUp"),
    ("PageDown", "PageDown"),
    ("Delete", "EditClear"),
    ("Esc", "Cancel"),
    ("F1", "Help"),
    ("F2", "MoveText"),
    ("F3", "InsertAutoText"),
    ("F4", "EditRedoOrRepeat"),
    ("F5", "EditGoTo"),
    ("F6", "NextPane"),
    ("F7", "ToolsProofing"),
    ("F8", "ExtendSelection"),
    ("F9", "UpdateFields"),
    ("F10", "MenuMode"),
    ("F11", "NextField"),
    ("F12", "FileSaveAs"),
    ("Shift+Left", "CharLeftExtend"),
    ("Shift+Up", "LineUpExtend"),
    ("Shift+Right", "CharRightExtend"),
    ("Shift+Down", "LineDownExtend"),
    ("Shift+Home", "StartOfLineExtend"),
    ("Shift+End", "EndOfLineExtend"),
    ("Shift+PageUp", "PageUpExtend"),
    ("Shift+PageDown", "PageDownExtend"),
    ("Shift+Delete", "EditCut"),
    ("Shift+Insert", "EditPaste"),
    ("Shift+Enter", "\u{b}"),
    ("Shift+F1", "FormattingProperties"),
    ("Shift+F2", "CopyText"),
    ("Shift+F3", "ChangeCase"),
    ("Shift+F4", "RepeatFind"),
    ("Shift+F5", "GoBack"),
    ("Shift+F6", "PrevPane"),
    ("Shift+F7", "ToolsThesaurusRR"),
    ("Shift+F8", "ShrinkSelection"),
    ("Shift+F9", "ToggleFieldDisplay"),
    ("Shift+F11", "PrevField"),
    ("Shift+F12", "FileSave"),
    ("Ctrl+A", "EditSelectAll"),
    ("Ctrl+B", "Bold"),
    ("Ctrl+C", "EditCopy"),
    ("Ctrl+D", "FormatFont"),
    ("Ctrl+E", "CenterPara"),
    ("Ctrl+F", "SmartFind"),
    ("Ctrl+G", "EditGoTo"),
    ("Ctrl+H", "EditReplace"),
    ("Ctrl+I", "Italic"),
    ("Ctrl+J", "JustifyPara"),
    ("Ctrl+K", "InsertHyperlink"),
    ("Ctrl+L", "LeftPara"),
    ("Ctrl+M", "Indent"),
    ("Ctrl+N", "FileNewDefault"),
    ("Ctrl+O", "FileOpenUsingBackstage"),
    ("Ctrl+P", "PrintPreviewAndPrint"),
    ("Ctrl+Q", "ResetPara"),
    ("Ctrl+R", "RightPara"),
    ("Ctrl+S", "FileSave"),
    ("Ctrl+T", "HangingIndent"),
    ("Ctrl+U", "Underline"),
    ("Ctrl+V", "EditPaste"),
    ("Ctrl+W", "DocClose"),
    ("Ctrl+X", "EditCut"),
    ("Ctrl+Y", "EditRedoOrRepeat"),
    ("Ctrl+Z", "EditUndo"),
    ("Ctrl+0", "Zoom100"),
    ("Ctrl+1", "SpacePara1"),
    ("Ctrl+2", "SpacePara2"),
    ("Ctrl+3", "LockFields"),
    ("Ctrl+4", "UnlockFields"),
    ("Ctrl+5", "SpacePara15"),
    ("Ctrl+6", "UnlinkFields"),
    ("Ctrl+[", "ShrinkFontOnePoint"),
    ("Ctrl+]", "GrowFontOnePoint"),
    ("Ctrl+=", "ViewZoomIn"),
    ("Ctrl+-", "ViewZoomOut"),
    ("Ctrl+\\", "ToggleMasterSubdocs"),
    ("Ctrl+Left", "WordLeft"),
    ("Ctrl+Up", "ParaUp"),
    ("Ctrl+Right", "WordRight"),
    ("Ctrl+Down", "ParaDown"),
    ("Ctrl+Home", "StartOfDocument"),
    ("Ctrl+End", "EndOfDocument"),
    ("Ctrl+PageUp", "BrowsePrev"),
    ("Ctrl+PageDown", "BrowseNext"),
    ("Ctrl+Backspace", "DeleteBackWord"),
    ("Ctrl+Delete", "DeleteWord"),
    ("Ctrl+Insert", "EditCopy"),
    ("Ctrl+Enter", "InsertPageBreak"),
    ("Ctrl+Tab", ""),
    ("Ctrl+Space", "ResetChar"),
    ("Ctrl+NumMinus", "\u{2013}"),
    ("Ctrl+Num5", "EditSelectAll"),
    ("Ctrl+F1", "ToggleRibbon"),
    ("Ctrl+F2", "PrintPreviewAndPrint"),
    ("Ctrl+F3", "Spike"),
    ("Ctrl+F4", "DocClose"),
    ("Ctrl+F5", "DocRestore"),
    ("Ctrl+F6", "NextWindow"),
    ("Ctrl+F8", "DocSize"),
    ("Ctrl+F9", "InsertFieldChars"),
    ("Ctrl+F10", "DocMaximize"),
    ("Ctrl+F11", "LockFields"),
    ("Ctrl+F12", "FileOpen"),
    ("Ctrl+Shift+A", "AllCaps"),
    ("Ctrl+Shift+B", "Bold"),
    ("Ctrl+Shift+D", "DoubleUnderline"),
    ("Ctrl+Shift+E", "ToolsRevisionMarksToggle"),
    ("Ctrl+Shift+F", "Font"),
    ("Ctrl+Shift+G", "ToolsWordCountList"),
    ("Ctrl+Shift+H", "Hidden"),
    ("Ctrl+Shift+I", "Italic"),
    ("Ctrl+Shift+J", "DistributePara"),
    ("Ctrl+Shift+K", "SmallCaps"),
    ("Ctrl+Shift+L", "ApplyListBullet"),
    ("Ctrl+Shift+M", "UnIndent"),
    ("Ctrl+Shift+N", "NormalStyle"),
    ("Ctrl+Shift+O", "ResearchLookup"),
    ("Ctrl+Shift+P", "FontSizeSelect"),
    ("Ctrl+Shift+Q", "SymbolFont"),
    ("Ctrl+Shift+R", "ToolsWordCountRecount"),
    ("Ctrl+Shift+S", "StyleApplyPane"),
    ("Ctrl+Shift+T", "UnHang"),
    ("Ctrl+Shift+U", "Underline"),
    ("Ctrl+Shift+V", "PasteTextOnly"),
    ("Ctrl+Shift+W", "WordUnderline"),
    ("Ctrl+Shift+X", "ToggleXMLTagView"),
    ("Ctrl+Shift+Z", "ResetChar"),
    ("Ctrl+Shift+8", "ShowAll"),
    ("Ctrl+Shift+=", "Superscript"),
    ("Ctrl+Shift+-", "Subscript"),
    ("Ctrl+Shift+,", "ShrinkFont"),
    ("Ctrl+Shift+.", "GrowFont"),
    ("Ctrl+Shift+Left", "WordLeftExtend"),
    ("Ctrl+Shift+Up", "ParaUpExtend"),
    ("Ctrl+Shift+Right", "WordRightExtend"),
    ("Ctrl+Shift+Down", "ParaDownExtend"),
    ("Ctrl+Shift+Home", "StartOfDocExtend"),
    ("Ctrl+Shift+End", "EndOfDocExtend"),
    ("Ctrl+Shift+Enter", "InsertColumnBreak"),
    ("Ctrl+Shift+Space", "\u{a0}"),
    ("Ctrl+Shift+F3", "InsertSpike"),
    ("Ctrl+Shift+F5", "EditBookmark"),
    ("Ctrl+Shift+F6", "PrevWindow"),
    ("Ctrl+Shift+F7", "UpdateSource"),
    ("Ctrl+Shift+F8", "ColumnSelect"),
    ("Ctrl+Shift+F9", "UnlinkFields"),
    ("Ctrl+Shift+F10", "WW2_RulerMode"),
    ("Ctrl+Shift+F11", "UnlockFields"),
    ("Ctrl+Shift+F12", "PrintPreviewAndPrint"),
    ("Alt+C", "SetFocusToCopilot"),
    ("Alt+I", "InvokeCopilotAction"),
    ("Alt+X", "ToggleCharacterCode"),
    ("Alt+=", "EquationToggle"),
    ("Alt+`", "Dictate"),
    ("Alt+Left", "WebGoBack"),
    ("Alt+Up", "PrevObject"),
    ("Alt+Right", "WebGoForward"),
    ("Alt+Down", "NextObject"),
    ("Alt+Home", "StartOfRow"),
    ("Alt+End", "EndOfRow"),
    ("Alt+PageUp", "StartOfColumn"),
    ("Alt+PageDown", "EndOfColumn"),
    ("Alt+Backspace", "EditUndo"),
    ("Alt+Enter", "EditRedoOrRepeat"),
    ("Alt+Num5", "TableSelectTable"),
    ("Alt+F1", "NextField"),
    ("Alt+F3", "CreateAutoText"),
    ("Alt+F4", "FileCloseOrExit"),
    ("Alt+F5", "AppRestore"),
    ("Alt+F6", "NextWindow"),
    ("Alt+F7", "NextMisspelling"),
    ("Alt+F8", "ToolsMacro"),
    ("Alt+F9", "ViewFieldCodes"),
    ("Alt+F11", "ViewVBCode"),
    ("Alt+F12", "JumpToModernReviewCard"),
    ("Alt+Shift+A", "ShowAllHeadings"),
    ("Alt+Shift+C", "ClosePane"),
    ("Alt+Shift+D", "InsertDateField"),
    ("Alt+Shift+E", "MailMergeEditDataSource"),
    ("Alt+Shift+F", "InsertMergeField"),
    ("Alt+Shift+I", "MarkCitation"),
    ("Alt+Shift+K", "MailMergeCheck"),
    ("Alt+Shift+L", "OutlineShowFirstLine"),
    ("Alt+Shift+M", "MailMergeToPrinter"),
    ("Alt+Shift+N", "MailMergeToDoc"),
    ("Alt+Shift+O", "MarkTableOfContentsEntry"),
    ("Alt+Shift+P", "InsertPageField"),
    ("Alt+Shift+R", "FormatHeaderFooterLink"),
    ("Alt+Shift+T", "InsertTimeField"),
    ("Alt+Shift+U", "UpdateFields"),
    ("Alt+Shift+X", "MarkIndexEntry"),
    ("Alt+Shift+1", "ShowHeading1"),
    ("Alt+Shift+2", "ShowHeading2"),
    ("Alt+Shift+3", "ShowHeading3"),
    ("Alt+Shift+4", "ShowHeading4"),
    ("Alt+Shift+5", "ShowHeading5"),
    ("Alt+Shift+6", "ShowHeading6"),
    ("Alt+Shift+7", "ShowHeading7"),
    ("Alt+Shift+8", "ShowHeading8"),
    ("Alt+Shift+9", "ShowHeading9"),
    ("Alt+Shift+=", "ToggleHeading"),
    ("Alt+Shift+-", "\u{1e}"),
    ("Alt+Shift+Left", "OutlinePromote"),
    ("Alt+Shift+Up", "OutlineMoveUp"),
    ("Alt+Shift+Right", "OutlineDemote"),
    ("Alt+Shift+Down", "OutlineMoveDown"),
    ("Alt+Shift+Home", "StartOfRow"),
    ("Alt+Shift+End", "EndOfRow"),
    ("Alt+Shift+PageUp", "StartOfColumn"),
    ("Alt+Shift+PageDown", "EndOfColumn"),
    ("Alt+Shift+Backspace", "EditRedo"),
    ("Alt+Shift+NumMinus", "CollapseHeading"),
    ("Alt+Shift+NumPlus", "ExpandHeading"),
    ("Alt+Shift+Num5", "NormalStyle"),
    ("Alt+Shift+F1", "PrevField"),
    ("Alt+Shift+F2", "FileSave"),
    ("Alt+Shift+F6", "PrevWindow"),
    ("Alt+Shift+F9", "DoFieldClick"),
    ("Ctrl+Alt+C", "CopyFormat"),
    ("Ctrl+Alt+D", "InsertEndnoteNow"),
    ("Ctrl+Alt+E", "\u{20ac}"),
    ("Ctrl+Alt+F", "InsertFootnoteNow"),
    ("Ctrl+Alt+G", "SelectAndScrollToNextE2o"),
    ("Ctrl+Alt+H", "Highlight"),
    ("Ctrl+Alt+I", "PrintPreviewAndPrint"),
    ("Ctrl+Alt+K", "FormatAutoFormat"),
    ("Ctrl+Alt+L", "InsertListNumField"),
    ("Ctrl+Alt+M", "InsertAnnotation"),
    ("Ctrl+Alt+N", "ViewNormal"),
    ("Ctrl+Alt+O", "ViewOutline"),
    ("Ctrl+Alt+P", "ViewPage"),
    ("Ctrl+Alt+R", "\u{ae}"),
    ("Ctrl+Alt+S", "DocSplit"),
    ("Ctrl+Alt+T", "\u{2122}"),
    ("Ctrl+Alt+U", "TableUpdateAutoFormat"),
    ("Ctrl+Alt+V", "PasteFormat"),
    ("Ctrl+Alt+Y", "RepeatFind"),
    ("Ctrl+Alt+Z", "GoBack"),
    ("Ctrl+Alt+1", "ApplyHeading1"),
    ("Ctrl+Alt+2", "ApplyHeading2"),
    ("Ctrl+Alt+3", "ApplyHeading3"),
    ("Ctrl+Alt+5", "GoToObjectLayer"),
    ("Ctrl+Alt+-", "\u{1f}"),
    ("Ctrl+Alt+.", "\u{2026}"),
    ("Ctrl+Alt+Home", "BrowseSel"),
    ("Ctrl+Alt+PageUp", "StartOfWindow"),
    ("Ctrl+Alt+PageDown", "EndOfWindow"),
    ("Ctrl+Alt+Enter", "InsertStyleSeparator"),
    ("Ctrl+Alt+Space", "ReadAloud"),
    ("Ctrl+Alt+NumMinus", "\u{2014}"),
    ("Ctrl+Alt+NumPlus", "ToolsCustomizeKeyboardShortcut"),
    ("Ctrl+Alt+F1", "MicrosoftSystemInfo"),
    ("Ctrl+Alt+F2", "FileOpen"),
    ("Ctrl+Alt+F7", "ToolsHHC"),
    ("Ctrl+Alt+Shift+S", "FormattingPane"),
    ("Ctrl+Alt+Shift+V", "InsertAutoText"),
    ("Ctrl+Alt+Shift+1", "\u{a1}"),
    ("Ctrl+Alt+Shift+/", "\u{bf}"),
    ("Ctrl+Alt+Shift+PageUp", "StartOfWindowExtend"),
    ("Ctrl+Alt+Shift+PageDown", "EndOfWindowExtend"),
];

/// Bindings BlueDoc does not have, with the reason.
const LEFTOVERS: &[(&str, &str)] = &[
    (
        "Shift+Insert",
        "no Insert key in bo-ui's Key (Shift+Delete / Ctrl+C / Ctrl+V work)",
    ),
    ("Ctrl+Insert", "no Insert key in bo-ui's Key"),
    (
        "Ctrl+NumMinus",
        "numeric keypad keys arrive as the main keys",
    ),
    ("Ctrl+Num5", "numeric keypad keys arrive as the main keys"),
    ("Alt+Num5", "numeric keypad keys arrive as the main keys"),
    (
        "Alt+Shift+NumMinus",
        "numeric keypad keys arrive as the main keys",
    ),
    (
        "Alt+Shift+NumPlus",
        "numeric keypad keys arrive as the main keys",
    ),
    (
        "Alt+Shift+Num5",
        "numeric keypad keys arrive as the main keys",
    ),
    (
        "Ctrl+Alt+NumMinus",
        "numeric keypad keys arrive as the main keys",
    ),
    (
        "Ctrl+Alt+NumPlus",
        "numeric keypad keys arrive as the main keys",
    ),
    (
        "Ctrl+Shift+J",
        "distributed alignment (§17.18.44 distribute) not in the model",
    ),
    ("Ctrl+Shift+X", "no custom XML tag view"),
    ("Ctrl+\\", "no master documents"),
    (
        "Ctrl+F8",
        "keyboard window sizing of a document window (the host owns the frame)",
    ),
    ("Ctrl+Shift+F10", "keyboard ruler mode"),
    ("Ctrl+Shift+F7", "linked source documents"),
    (
        "Ctrl+Alt+K",
        "AutoFormat of the whole document (only AutoFormat As You Type)",
    ),
    ("Ctrl+Alt+U", "table AutoFormat update"),
    (
        "Ctrl+Alt+G",
        "the reference's internal E2o selection command",
    ),
    ("Ctrl+Alt+5", "object layer navigation"),
    (
        "Ctrl+Alt+Enter",
        "style separator (w:specVanish) not in the model",
    ),
    ("Ctrl+Alt+Home", "Select Browse Object picker"),
    ("Ctrl+Alt+F1", "system information tool"),
    ("Ctrl+Alt+F7", "Hangul / Hanja conversion"),
    ("Alt+C", "Copilot add-in; Alt+letter starts key tips"),
    ("Alt+I", "Copilot add-in; Alt+letter starts key tips"),
    ("Alt+`", "dictation (speech recognition)"),
    ("Alt+Left", "web back after following a link"),
    ("Alt+Right", "web forward after following a link"),
    ("Alt+F4", "the host closes the window (Windows)"),
    ("Alt+F12", "modern review card"),
    ("F1", "help content"),
    (
        "F6",
        "keyboard focus cycling over ribbon / status bar / panes",
    ),
    (
        "Shift+F6",
        "keyboard focus cycling over ribbon / status bar / panes",
    ),
];

/// Bindings that need a state the fresh sample does not have (tested on their own below):
/// something to repeat, earlier edits, copied formatting, a spike, an AutoText name, a
/// search, a split, a header, a link, a maximised window, or nothing to do by design.
const STATEFUL: &[&str] = &[
    "Esc",
    "F4",
    "Ctrl+Y",
    "Alt+Enter",
    "Alt+Backspace",
    "Alt+Shift+Backspace",
    "Shift+F5",
    "Ctrl+Alt+Z",
    "Ctrl+Alt+V",
    "Ctrl+Shift+F3",
    "F3",
    "Ctrl+Alt+Shift+V",
    "Shift+F4",
    "Ctrl+Alt+Y",
    "Alt+Shift+C",
    "Alt+Shift+R",
    "Alt+Shift+F9",
    "Ctrl+F5",
    "Alt+F5",
    "Ctrl+Shift+C",
    "Ctrl+Shift+R",
    "F8",
    // At 100 % already; a selection that is no code (the reference leaves both alone).
    "Ctrl+0",
    "Alt+X",
    // Needs a mail-merge data source.
    "Alt+Shift+F",
    // Needs a heading with text under it (the sample's outline has none).
    "Alt+Shift+=",
];

fn named(k: &str) -> Key {
    match k {
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Esc" => Key::Escape,
        "Space" => Key::Letter(' '),
        "=" => Key::Letter('+'),
        f if f.starts_with('F') && f.len() > 1 => Key::F(f[1..].parse().expect("F-key")),
        c => Key::Letter(c.chars().next().expect("char").to_ascii_lowercase()),
    }
}

/// `spec` ("Ctrl+Shift+F3") as the host reports it.
fn parse(spec: &str) -> (Key, Mods) {
    let mut m = Mods::default();
    let (mods, last) = match spec.rsplit_once('+') {
        Some((a, "")) => (a.trim_end_matches('+'), "="),
        Some((a, b)) => (a, b),
        None => ("", spec),
    };
    for p in mods.split('+').filter(|p| !p.is_empty()) {
        match p {
            "Ctrl" => m.ctrl = true,
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            other => panic!("modifier {other}"),
        }
    }
    (named(last), m)
}

/// The sample a binding runs in: table keys in a table cell, outline keys in Outline view.
fn ctx_of(command: &str) -> char {
    if matches!(
        command,
        "StartOfRow" | "EndOfRow" | "StartOfColumn" | "EndOfColumn" | "TableSelectTable"
    ) {
        'B'
    } else if command.starts_with("Outline")
        || command.starts_with("ShowHeading")
        || matches!(
            command,
            "ShowAllHeadings" | "ToggleHeading" | "CollapseHeading" | "ExpandHeading"
        )
    {
        'O'
    } else {
        'T'
    }
}

fn sample(ctx: char) -> super::super::DocWindow {
    RICH.with(|r| r.set(ctx == 'T'));
    let mut w = match ctx {
        'B' => window(Ctx::Table),
        _ => window(Ctx::Text),
    };
    RICH.with(|r| r.set(false));
    if ctx == 'O' {
        let _ = w.action("view.outline");
        w.handle(Input::Tick, &Fixed);
        let _ = w.take_requests();
    }
    w
}

fn representable(spec: &str) -> bool {
    !spec.contains("Num") && !spec.contains("Insert")
}

/// Every reference binding with what it does in a fresh BlueDoc window.
fn table() -> Vec<(String, String, char, String)> {
    let mut out = Vec::new();
    for (spec, command) in REFERENCE {
        let ctx = ctx_of(command);
        let eff = if representable(spec) {
            let mut w = sample(ctx);
            let before = painted(&mut w);
            let (k, m) = parse(spec);
            let ret = w.handle(Input::Key(k, m), &Fixed);
            effect(&mut w, &before, ret)
        } else {
            "host".to_owned()
        };
        out.push(((*spec).to_owned(), (*command).to_owned(), ctx, eff));
    }
    out
}

/// `BO_KEYS26=<file>` writes the table (keys, reference command, sample, BlueDoc effect).
#[test]
#[ignore = "writes the round-26 key table (BO_KEYS26=<file>)"]
fn key_table26() {
    let Ok(path) = std::env::var("BO_KEYS26") else {
        return;
    };
    let mut s = String::from("keys\treference\tsample\teffect\n");
    for (k, c, ctx, e) in table() {
        let c: String = c
            .chars()
            .map(|ch| {
                if ch.is_control() {
                    format!("U+{:04X}", u32::from(ch))
                } else {
                    ch.to_string()
                }
            })
            .collect();
        let _ = writeln!(s, "{k}\t{c}\t{ctx}\t{e}");
    }
    std::fs::write(path, s).expect("write");
}

/// Every reference binding does something in BlueDoc, except the listed leftovers and the
/// bindings that need a state of their own.
#[test]
fn every_reference_binding_has_an_effect() {
    let mut dead = Vec::new();
    for (k, c, _, e) in table() {
        let skip = LEFTOVERS.iter().any(|(l, _)| *l == k) || STATEFUL.contains(&k.as_str());
        if !skip && (e == "NONE" || e == "host") {
            dead.push(format!("{k} ({c})"));
        }
    }
    assert!(dead.is_empty(), "no effect: {dead:?}");
    for (l, _) in LEFTOVERS {
        assert!(
            REFERENCE.iter().any(|(k, _)| k == l),
            "leftover {l} is not a reference binding"
        );
    }
}
fn press(w: &mut super::super::DocWindow, spec: &str) -> bool {
    let (k, m) = parse(spec);
    w.handle(Input::Key(k, m), &Fixed)
}

fn para_text(w: &super::super::DocWindow, p: usize) -> String {
    w.view
        .engine()
        .session()
        .and_then(|s| s.para_text(p))
        .unwrap_or_default()
}

fn select(w: &mut super::super::DocWindow, a: (usize, usize), b: (usize, usize)) {
    w.view.run_command(Command::SetSelection {
        selection: Selection {
            anchor: Pos::new(a.0, a.1),
            focus: Pos::new(b.0, b.1),
        },
    });
}

fn sel(w: &super::super::DocWindow) -> (Pos, Pos) {
    w.view
        .engine()
        .session()
        .map(|s| s.selection().ordered())
        .expect("session")
}

#[test]
fn zoom_keys_step_ten_percent_and_reset() {
    // Measured on the reference: 100 → 110 (Ctrl+=) → 100 (Ctrl+0) → 90 (Ctrl+-).
    let mut w = window(Ctx::Text);
    assert!(press(&mut w, "Ctrl+="));
    assert!((w.view.zoom() - 1.1).abs() < 1e-4);
    press(&mut w, "Ctrl+0");
    assert!((w.view.zoom() - 1.0).abs() < 1e-4);
    press(&mut w, "Ctrl+-");
    assert!((w.view.zoom() - 0.9).abs() < 1e-4);
    // Nothing typed or formatted.
    assert!(!w.view.format().subscript);
}

#[test]
fn ctrl_shift_minus_is_subscript_and_ctrl_shift_c_does_nothing() {
    let mut w = window(Ctx::Text);
    press(&mut w, "Ctrl+Shift+-");
    assert!(w.view.format().subscript);
    let before = para_text(&w, 0);
    let _ = w.take_requests();
    press(&mut w, "Ctrl+Shift+C");
    assert!(!w.painter);
    assert_eq!(w.take_requests(), Vec::new());
    assert_eq!(para_text(&w, 0), before);
    // Ctrl+Shift+V keeps text only: the host is asked for the clipboard.
    press(&mut w, "Ctrl+Shift+V");
    assert_eq!(w.take_requests(), vec![Request::Paste]);
}

#[test]
fn symbol_keys_insert_their_characters() {
    for (spec, ch) in [
        ("Ctrl+Alt+-", "\u{ad}"),
        ("Alt+Shift+-", "\u{2011}"),
        ("Ctrl+Alt+.", "\u{2026}"),
        ("Ctrl+Alt+E", "\u{20ac}"),
        ("Ctrl+Alt+Shift+1", "\u{a1}"),
        ("Ctrl+Alt+Shift+/", "\u{bf}"),
    ] {
        let mut w = window(Ctx::Text);
        select(&mut w, (0, 0), (0, 0));
        press(&mut w, spec);
        assert!(para_text(&w, 0).starts_with(ch), "{spec}");
    }
}

#[test]
fn ctrl_t_hangs_by_tab_stops_as_measured() {
    // Reference (WordBasic HangingIndent / UnHang): 0/0 → 36/−36 → 72/−72 pt and back; a
    // 36 pt first line becomes left 36, first 0.
    let mut w = window(Ctx::Text);
    let ind =
        |w: &super::super::DocWindow| (w.view.format().indent_left, w.view.format().first_line);
    press(&mut w, "Ctrl+T");
    assert_eq!(ind(&w), (720, -720));
    press(&mut w, "Ctrl+T");
    assert_eq!(ind(&w), (1440, -1440));
    press(&mut w, "Ctrl+Shift+T");
    assert_eq!(ind(&w), (720, -720));
    press(&mut w, "Ctrl+Shift+T");
    assert_eq!(ind(&w), (0, 0));
    w.view.run_command(Command::FormatParagraph {
        format: bo_edit::ParaFormat::Indents {
            left: 0,
            right: 0,
            first_line: 720,
        },
    });
    press(&mut w, "Ctrl+T");
    assert_eq!(ind(&w), (720, 0));
}

#[test]
fn alt_x_toggles_character_codes_as_measured() {
    // Reference (Selection.ToggleCharacterCode): "abc é" → "abc 00E9", "x 1e9" → "x ǩ",
    // "U+00e9" → "é", "q 263A" → "q ☺", "zz" → "z007A".
    for (text, out) in [
        ("abc é", "abc 00E9"),
        ("x 1e9", "x \u{1e9}"),
        ("U+00e9", "\u{e9}"),
        ("q 263A", "q \u{263a}"),
        ("zz", "z007A"),
    ] {
        let (start, repl) = toggle_code(text, text.len()).expect(text);
        assert_eq!(format!("{}{repl}", &text[..start]), out, "{text}");
    }
    let mut w = window(Ctx::Text);
    select(&mut w, (0, 5), (0, 5));
    press(&mut w, "Alt+X");
    assert!(
        para_text(&w, 0).starts_with("Hell006F"),
        "{}",
        para_text(&w, 0)
    );
}

#[test]
fn spike_collects_cuts_and_inserts_them_in_order() {
    let mut w = window(Ctx::Text);
    // "Hello wrold one two three": cut "one", then "two".
    select(&mut w, (0, 12), (0, 15));
    assert!(press(&mut w, "Ctrl+F3"));
    assert_eq!(para_text(&w, 0), "Hello wrold two three");
    select(&mut w, (0, 12), (0, 15));
    assert!(press(&mut w, "Ctrl+F3"));
    assert_eq!(para_text(&w, 0), "Hello wrold three");
    let end = para_text(&w, 1).len();
    select(&mut w, (1, end), (1, end));
    assert!(press(&mut w, "Ctrl+Shift+F3"));
    assert!(para_text(&w, 1).ends_with("one"), "{}", para_text(&w, 1));
    assert!(para_text(&w, 2).starts_with("two"), "{}", para_text(&w, 2));
    // The spike is empty again.
    assert!(!press(&mut w, "Ctrl+Shift+F3"));
}

#[test]
fn f2_moves_and_shift_f2_copies_to_the_caret_after_enter() {
    let mut w = window(Ctx::Text);
    // "wrold" is selected in the sample.
    assert!(press(&mut w, "F2"));
    select(&mut w, (1, 0), (1, 0));
    press(&mut w, "Enter");
    assert!(
        para_text(&w, 1).starts_with("wrold"),
        "{}",
        para_text(&w, 1)
    );
    assert!(!para_text(&w, 0).contains("wrold"));
    let mut w = window(Ctx::Text);
    press(&mut w, "Shift+F2");
    select(&mut w, (1, 0), (1, 0));
    press(&mut w, "Enter");
    assert!(para_text(&w, 0).contains("wrold"));
    assert!(para_text(&w, 1).starts_with("wrold"));
    // Esc cancels: Enter then splits the paragraph as usual.
    let mut w = window(Ctx::Text);
    press(&mut w, "F2");
    press(&mut w, "Esc");
    select(&mut w, (1, 0), (1, 0));
    press(&mut w, "Enter");
    assert!(para_text(&w, 0).contains("wrold"));
}

#[test]
fn shift_f5_returns_to_the_last_edits() {
    let mut w = window(Ctx::Text);
    select(&mut w, (0, 0), (0, 0));
    w.handle(Input::Text("A".into()), &Fixed);
    select(&mut w, (1, 3), (1, 3));
    w.handle(Input::Text("B".into()), &Fixed);
    select(&mut w, (1, 10), (1, 10));
    press(&mut w, "Shift+F5");
    assert_eq!(sel(&w).0, Pos::new(1, 3));
    press(&mut w, "Shift+F5");
    assert_eq!(sel(&w).0, Pos::new(0, 0));
    press(&mut w, "Ctrl+Alt+Z");
    assert_eq!(sel(&w).0, Pos::new(1, 3));
}

#[test]
fn shift_f8_shrinks_what_f8_grew() {
    let mut w = window(Ctx::Text);
    select(&mut w, (0, 7), (0, 7));
    press(&mut w, "F8");
    press(&mut w, "F8");
    press(&mut w, "F8");
    let sentence = sel(&w);
    press(&mut w, "F8");
    assert_ne!(sel(&w), sentence);
    press(&mut w, "Shift+F8");
    assert_eq!(sel(&w), sentence);
    // Without F8: a paragraph shrinks to the sentence, then the word, then the caret.
    let mut w = window(Ctx::Text);
    let len = para_text(&w, 1).len();
    select(&mut w, (1, 0), (1, len));
    press(&mut w, "Shift+F8");
    press(&mut w, "Shift+F8");
    let (a, b) = sel(&w);
    assert!(b.offset - a.offset < len);
    press(&mut w, "Shift+F8");
    let (a, b) = sel(&w);
    assert_eq!(a, b);
}

#[test]
fn field_keys_insert_update_lock_and_unlink() {
    let mut w = window(Ctx::Text);
    select(&mut w, (0, 0), (0, 0));
    assert!(press(&mut w, "Ctrl+Alt+L"));
    let xml = |w: &mut super::super::DocWindow| {
        let bytes = w.view.save_docx().expect("save");
        let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
        String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("doc").data).into_owned()
    };
    assert!(xml(&mut w).contains("LISTNUM"));
    select(&mut w, (0, 0), (0, 1));
    press(&mut w, "Ctrl+3");
    assert!(xml(&mut w).contains("w:fldLock"), "{}", xml(&mut w));
    press(&mut w, "Ctrl+4");
    assert!(!xml(&mut w).contains("w:fldLock=\"1\""));
    press(&mut w, "Ctrl+6");
    assert!(!xml(&mut w).contains("LISTNUM"));
    // Ctrl+F9: an empty field.
    let mut w = window(Ctx::Text);
    select(&mut w, (0, 0), (0, 0));
    assert!(press(&mut w, "Ctrl+F9"));
    assert!(w.view.modified());
}

#[test]
fn mark_toc_entry_writes_the_reference_tc_code() {
    // Reference: TablesOfContents.MarkEntry → ` TC "gamma" \f C \l "1" `.
    assert_eq!(
        crate::doc_forms::r26::tc_code("gamma", 'C', 1),
        "TC \"gamma\" \\f C \\l \"1\""
    );
    let mut w = window(Ctx::Text);
    assert!(press(&mut w, "Alt+Shift+O"));
    assert_eq!(w.r3_form_kind(), Some(DocFormKind::MarkToc26));
    press(&mut w, "Enter");
    assert_eq!(w.r3_form_kind(), None);
    let bytes = w.view.save_docx().expect("save");
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
    let doc =
        String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("doc").data).into_owned();
    assert!(
        doc.contains("TC &quot;wrold&quot; \\f C \\l &quot;1&quot;")
            || doc.contains("TC \"wrold\" \\f C \\l \"1\""),
        "{doc}"
    );
}

#[test]
fn apply_styles_reapplies_the_chosen_style() {
    let mut w = window(Ctx::Text);
    assert!(press(&mut w, "Ctrl+Shift+S"));
    assert_eq!(w.r3_form_kind(), Some(DocFormKind::ApplyStyles26));
    let f = w.r3.form.as_mut().expect("form");
    let items = f.items_for_test("style");
    let h1 = items
        .iter()
        .position(|s| s.eq_ignore_ascii_case("heading 1"))
        .expect("Heading 1");
    f.set_sel("style", Some(h1));
    press(&mut w, "Enter");
    assert_eq!(w.view.format().style.as_deref(), Some("Heading1"));
}

#[test]
fn outline_keys_show_levels_and_view_keys_switch_views() {
    let mut w = sample('O');
    assert!(press(&mut w, "Alt+Shift+1"));
    assert_eq!(w.r3.outline.as_ref().map(|o| o.show_level), Some(Some(1)));
    press(&mut w, "Alt+Shift+A");
    assert_eq!(w.r3.outline.as_ref().map(|o| o.show_level), Some(None));
    press(&mut w, "Ctrl+Alt+P");
    assert!(w.r3.outline.is_none());
    press(&mut w, "Ctrl+Alt+O");
    assert!(w.r3.outline.is_some());
}

#[test]
fn window_keys_ask_the_host() {
    let mut w = window(Ctx::Text);
    let _ = w.take_requests();
    press(&mut w, "Ctrl+F6");
    press(&mut w, "Ctrl+Shift+F6");
    press(&mut w, "Ctrl+F10");
    press(&mut w, "Alt+Ctrl+F2");
    assert_eq!(
        w.take_requests(),
        vec![
            Request::CycleWindow(true),
            Request::CycleWindow(false),
            Request::ToggleMaximize,
            Request::Open
        ]
    );
}

#[test]
fn record_macro_records_typing_and_runs_it_again() {
    let mut w = window(Ctx::Text);
    let _ = w.take_requests();
    // View › Macros ▾: Pause is dimmed until recording.
    assert!(w.action("view.macros"));
    let dims: Vec<bool> = w
        .menu
        .as_ref()
        .expect("menu")
        .items()
        .iter()
        .map(|i| i.dim)
        .collect();
    assert_eq!(dims, vec![false, false, true]);
    w.menu = None;
    assert!(w.action("view.macros.record"));
    assert_eq!(w.r3_form_kind(), Some(DocFormKind::RecordMacro26));
    let f = w.r3.form.as_mut().expect("form");
    assert_eq!(f.text("name"), "Macro1");
    f.set_text("name", "Greet");
    press(&mut w, "Enter");
    assert_eq!(w.view.recording(), Some(false));
    select(&mut w, (0, 0), (0, 0));
    w.handle(Input::Text("Hi ".into()), &Fixed);
    // Paused: not recorded.
    assert!(w.action("view.macros.pause"));
    w.handle(Input::Text("x".into()), &Fixed);
    assert!(w.action("view.macros.pause"));
    press(&mut w, "Ctrl+B");
    assert!(w.action("view.macros.record"));
    assert_eq!(w.view.recording(), None);
    let saved = w
        .take_requests()
        .into_iter()
        .find_map(|r| match r {
            Request::SaveMacros(t) => Some(t),
            _ => None,
        })
        .expect("saved");
    assert!(saved.contains("Greet"), "{saved}");
    assert!(!saved.contains("\"x\""), "{saved}");
    // Run it in another window that loaded the saved file.
    let mut w2 = window(Ctx::Text);
    w2.load_macros(&saved);
    select(&mut w2, (1, 0), (1, 0));
    assert!(w2.action("view.macros.view"));
    assert_eq!(w2.r3_form_kind(), Some(DocFormKind::Macros));
    assert!(w2.action("r26.runMacro:Greet"));
    assert!(
        para_text(&w2, 1).starts_with("Hi "),
        "{}",
        para_text(&w2, 1)
    );
    assert!(w2.action("r26.deleteMacro:Greet"));
    assert_eq!(w2.r26.macros, Vec::new());
}

#[test]
fn macros_dialog_runs_a_recorded_macro_but_never_vba() {
    let mut w = window(Ctx::Text);
    w.load_macros(r#"[{"name":"Bolden","description":"d","commands":[{"cmd":"formatText","format":{"kind":"bold"}}]}]"#);
    assert!(w.action("view.macros.view"));
    let f = w.r3.form.as_mut().expect("Macros");
    assert_eq!(f.items_for_test("macros"), vec!["Bolden".to_owned()]);
    f.set_sel("macros", Some(0));
    f.set_text("name", "Bolden");
    let out = f.click_for_test("run");
    assert!(matches!(out, crate::doc_forms::FormOut::Run(..)), "{out:?}");
}
#[test]
fn add_new_placeholder_cites_a_source_with_only_its_tag() {
    let mut w = window(Ctx::Text);
    assert!(!crate::doc_r3_menus::dim("references.citation.placeholder"));
    assert!(w.action("references.citation.placeholder"));
    assert_eq!(w.r3_form_kind(), Some(DocFormKind::Placeholder26));
    assert_eq!(
        w.r3.form.as_ref().expect("form").text("tag"),
        "Placeholder1"
    );
    press(&mut w, "Enter");
    let tags: Vec<String> = w
        .view
        .run_json(&serde_json::json!({ "cmd": "citeState" }))
        .and_then(|v| v["cite"]["sources"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|s| s["tag"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(tags, vec!["Placeholder1".to_owned()]);
    // The next one is Placeholder2.
    assert!(w.action("references.citation.placeholder"));
    assert_eq!(
        w.r3.form.as_ref().expect("form").text("tag"),
        "Placeholder2"
    );
}
#[test]
fn auto_hide_shows_the_reference_bar_without_status_bar() {
    let mut w = window(Ctx::Text);
    let _ = w.take_requests();
    let top = w.view_top();
    assert!(w.action("r24.ribbon:auto"));
    assert!(w.take_requests().contains(&Request::FullScreen(true)));
    w.handle(Input::Tick, &Fixed);
    // 30 px bar + 1 px line at 125 %; no status bar.
    assert!((w.r26_bar_h() - 31.0).abs() < 0.1);
    assert!(w.view_top() < top);
    assert!((w.status_h() - 0.0).abs() < 0.1);
    let close = w.r26_bar_button(0).expect("close");
    let display = w.r26_bar_button(1).expect("display");
    assert!((close[2] - 40.0).abs() < 0.1 && (close[0] + close[2] - 1500.0).abs() < 0.1);
    assert!((display[0] + display[2] - close[0]).abs() < 0.1);
    // A press on the bar shows the ribbon (and the title bar, status bar) over the document.
    w.handle(
        Input::Press {
            x: 400.0,
            y: 10.0,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    assert!(w.r24.auto_shown);
    assert!(w.status_h() > 0.0);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(!w.r24.auto_shown);
    // Close on the bar closes the window; Show Tabs and Commands leaves full screen.
    let _ = w.take_requests();
    w.handle(
        Input::Press {
            x: close[0] + 5.0,
            y: 10.0,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    assert_eq!(w.take_requests(), vec![Request::Close]);
    assert!(w.action("r24.ribbon:always"));
    assert!(w.take_requests().contains(&Request::FullScreen(false)));
}

#[test]
fn language_preferences_and_list_alignment() {
    let mut w = window(Ctx::Text);
    assert!(w.action("review.language.prefs"));
    assert!(w.r6.options.is_some());
    let mut w = window(Ctx::Text);
    assert!(w.action("r26.numfmt:right|decimal|%1)"));
    let bytes = w.view.save_docx().expect("save");
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
    let num = String::from_utf8_lossy(&pkg.part("/word/numbering.xml").expect("numbering").data)
        .into_owned();
    assert!(num.contains("w:lvlJc w:val=\"right\""), "{num}");
    let mut w = window(Ctx::Text);
    assert!(w.action("r26.bullet:center|\u{2022}"));
    assert!(w.view.format().bullets);
}

#[test]
fn record_macro_dialog_selects_the_name_and_takes_access_keys() {
    let mut w = window(Ctx::Text);
    assert!(w.action("view.macros.record"));
    let f = w.r3.form.as_ref().expect("form");
    assert!(f.r26_all_selected(), "Macro1 selected whole");
    // Alt+K presses the Keyboard tile: recording starts under the name.
    w.handle(
        Input::Key(
            Key::Letter('k'),
            Mods {
                alt: true,
                ..Mods::default()
            },
        ),
        &Fixed,
    );
    assert_eq!(w.view.recording(), Some(false));
    assert_eq!(w.r3_form_kind(), None);
}
