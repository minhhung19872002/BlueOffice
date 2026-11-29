//! Round 27 tests: Insert / overtype, the keypad bindings, F6 regions, F1 help.
use super::super::r23::inv_tests::{window, Ctx};
use super::Region;
use crate::doc_forms::DocFormKind;
use crate::{Input, Key, Mods, TextMeasure, TextStyle};

struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        (
            text.chars().count() as f32 * style.size * 0.55,
            style.size * 1.33,
        )
    }
}

fn m(ctrl: bool, alt: bool, shift: bool) -> Mods {
    Mods { shift, ctrl, alt }
}

fn para0(w: &super::super::DocWindow) -> String {
    w.view
        .engine()
        .session()
        .and_then(|s| s.para_text(0))
        .unwrap_or_default()
}

#[test]
fn keypad_dashes_and_select_all() {
    let mut w = window(Ctx::Text);
    let before = para0(&w);
    assert!(w.handle(Input::Key(Key::NumMinus, m(true, false, false)), &Fixed));
    assert!(w.handle(Input::Key(Key::NumMinus, m(true, true, false)), &Fixed));
    let after = para0(&w);
    assert!(
        after.contains("\u{2013}\u{2014}"),
        "{before:?} -> {after:?}"
    );
    w.handle(Input::Key(Key::Num5, m(true, false, false)), &Fixed);
    let sel = w.view.engine().session().map(|s| s.selection().ordered());
    assert!(sel.is_some_and(|(a, b)| a != b));
}

#[test]
fn insert_key_follows_the_options() {
    let mut w = window(Ctx::Text);
    // The reference's defaults: Insert does nothing.
    assert!(!w.handle(Input::Key(Key::Insert, Mods::default()), &Fixed));
    assert!(!w.r6.prefs.extra.overtype);
    w.r6.prefs.extra.insert_overtype = true;
    w.handle(Input::Key(Key::Insert, Mods::default()), &Fixed);
    assert!(w.r6.prefs.extra.overtype);
    // Overtype: "XY" replaces the two characters after the caret.
    w.handle(Input::Key(Key::Home, m(true, false, false)), &Fixed);
    let before = para0(&w);
    w.handle(Input::Text("XY".into()), &Fixed);
    let after = para0(&w);
    assert_eq!(after.chars().count(), before.chars().count());
    assert!(after.starts_with("XY"));
    assert_eq!(
        after.chars().skip(2).collect::<String>(),
        before.chars().skip(2).collect::<String>()
    );
    // Insert again: back to inserting.
    w.handle(Input::Key(Key::Insert, Mods::default()), &Fixed);
    w.handle(Input::Text("Z".into()), &Fixed);
    assert_eq!(para0(&w).chars().count(), before.chars().count() + 1);
}

#[test]
fn f6_walks_status_bar_and_ribbon_then_back() {
    let mut w = window(Ctx::Text);
    assert_eq!(w.r27.region, None);
    w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Status(0)));
    // Arrows move along the status bar.
    w.handle(Input::Key(Key::Right, Mods::default()), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Status(1)));
    w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Ribbon));
    assert!(w.r25_active(), "the ribbon shows its key tips");
    w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
    assert_eq!(w.r27.region, None);
    assert!(!w.r25_active());
    // Shift+F6 goes the other way: the ribbon first.
    w.handle(Input::Key(Key::F(6), m(false, false, true)), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Ribbon));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
}

#[test]
fn f6_stops_at_open_panes() {
    let mut w = window(Ctx::Text);
    assert!(w.action("view.navigationPane"));
    w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Nav));
    assert!(w.nav.as_ref().is_some_and(|n| n.focus));
    w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
    assert_eq!(w.r27.region, Some(Region::Status(0)));
    assert!(w.nav.as_ref().is_some_and(|n| !n.focus));
}

#[test]
fn f1_opens_help_with_topics() {
    let mut w = window(Ctx::Text);
    assert!(w.handle(Input::Key(Key::F(1), Mods::default()), &Fixed));
    let f = w.r3.form.as_ref().expect("help");
    assert_eq!(f.kind, DocFormKind::Help27);
    assert_eq!(
        f.items_for_test("topics").len(),
        crate::doc_forms::r27::TOPICS.len()
    );
}

fn caret(w: &mut super::super::DocWindow, para: usize, offset: usize) {
    let p = bo_edit::Pos { para, offset };
    w.view.run_command(bo_engine::edit::Command::SetSelection {
        selection: bo_edit::Selection {
            anchor: p,
            focus: p,
        },
    });
}

#[test]
fn ctrl_shift_j_distributes() {
    let mut w = window(Ctx::Text);
    assert!(w.handle(Input::Key(Key::Letter('j'), m(true, false, true)), &Fixed));
    assert_eq!(w.view.format().align, bo_model::Alignment::Distribute);
}

#[test]
fn ctrl_alt_enter_inserts_a_style_separator() {
    let mut w = window(Ctx::Text);
    let n = w
        .view
        .engine()
        .session()
        .map_or(0, bo_edit::Session::paragraph_count);
    caret(&mut w, 0, 2);
    assert!(w.handle(Input::Key(Key::Enter, m(true, true, false)), &Fixed));
    let s = w.view.engine().session().expect("session");
    assert_eq!(s.paragraph_count(), n + 1);
    let doc = w.view.engine().document().expect("doc");
    let first = match doc.sections[0].blocks.first() {
        Some(bo_model::Block::Paragraph(p)) => p.props.mark_run.clone(),
        _ => None,
    };
    assert!(bo_edit::stylesep27::is_style_separator(first.as_deref()));
}

#[test]
fn autoformat_now_makes_quotes_smart() {
    let mut w = window(Ctx::Text);
    caret(&mut w, 0, 0);
    w.view.run_command(bo_engine::edit::Command::InsertText {
        text: "\"quoted\" 1st ".into(),
    });
    assert!(w.handle(Input::Key(Key::Letter('k'), m(true, true, false)), &Fixed));
    assert_eq!(
        w.r3.form.as_ref().map(|f| f.kind),
        Some(DocFormKind::AutoFormat27)
    );
    w.r3.form = None;
    assert!(w.action("r27.autoFormatNow"));
    let t = para0(&w);
    assert!(t.starts_with("\u{201C}quoted\u{201D}"), "{t:?}");
}

#[test]
fn record_macro_button_puts_it_on_the_quick_access_toolbar() {
    let mut w = window(Ctx::Text);
    assert!(w.action(r#"r27.recordButton:{"name":"Hello","description":""}"#));
    assert!(w
        .r6
        .prefs
        .quick
        .iter()
        .any(|q| q.starts_with("macro:Hello|")));
    assert_eq!(w.view.recording(), Some(false));
    caret(&mut w, 0, 0);
    w.handle(Input::Text("Hey ".into()), &Fixed);
    assert!(w.action("view.macros.record"));
    assert_eq!(w.view.recording(), None);
    let before = para0(&w);
    // The toolbar button runs it.
    assert!(w.action("macro:Hello|Hello|view.macros"));
    assert_eq!(para0(&w).chars().count(), before.chars().count() + 4);
}

#[test]
fn record_macro_keyboard_assigns_a_key_that_runs_it() {
    let mut w = window(Ctx::Text);
    assert!(w.action(r#"r27.recordKeyboard:{"name":"Typer","description":""}"#));
    assert_eq!(
        w.r3.form.as_ref().map(|f| f.kind),
        Some(DocFormKind::CustomizeKeyboard)
    );
    assert!(w.action("r17.key.assign:Ctrl+Alt+M\u{1f}macro:Typer"));
    assert_eq!(w.view.recording(), Some(false));
    caret(&mut w, 0, 0);
    w.handle(Input::Text("ab".into()), &Fixed);
    assert!(w.action("view.macros.record"));
    let before = para0(&w);
    assert!(w.handle(Input::Key(Key::Letter('m'), m(true, true, false)), &Fixed));
    assert_eq!(para0(&w).chars().count(), before.chars().count() + 2);
}
