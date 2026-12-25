use super::*;
use crate::editor_ask29::Put29;
use crate::editor_multi28::Dlg28;
use crate::editor_tests::{window, Fixed, Rec};
use crate::reader_tests::pdf;

fn set(w: &mut EditorWindow, id: &'static str, v: Val) {
    w.form8.last_mut().expect("dialog").0.set(id, v);
}

fn ticks(w: &mut EditorWindow, n: usize) {
    for _ in 0..n {
        w.handle(Input::Tick, &Fixed);
    }
}

fn step(cmd: &'static str, ask: bool, vals: &[(&'static str, Val)]) -> Step28 {
    Step28::Tool {
        cmd,
        ask,
        vals: vals.to_vec(),
    }
}

fn with_steps(pages: usize, steps: Vec<Step28>) -> EditorWindow {
    let mut w = window(pages);
    w.ensure_actions28();
    let mut a = w.act28.list[0].clone();
    a.steps = steps;
    w.act28.list.push(a);
    let k = w.act28.list.len() - 1;
    w.open_run29(k);
    w.paint(&mut Rec::default());
    w
}

fn pages(w: &EditorWindow) -> usize {
    w.view().expect("view").page_count()
}

fn text(s: &str) -> Val {
    Val::Text(s.into())
}

/// Click the middle of what runs `cmd` in the pane.
fn click(w: &mut EditorWindow, cmd: &str) {
    w.paint(&mut Rec::default());
    let run = w.act28.run.as_ref().expect("pane");
    let r = run.hits.iter().find(|h| h.1 == cmd).expect("button").0;
    let (x, y) = (r[0] + r[2].min(40.0) / 2.0, r[1] + r[3] / 2.0);
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
}

#[test]
fn page_steps_run_without_asking() {
    let mut w = with_steps(
        4,
        vec![
            Step28::Panel("Clean Up".into()),
            step(
                "org.delete",
                false,
                &[("pages", text("1")), ("subset", Val::Pick(0))],
            ),
            step(
                "org8.add.bates",
                false,
                &[
                    ("digits", text("4")),
                    ("start", text("7")),
                    ("prefix", text("A-")),
                    ("suffix", text("")),
                ],
            ),
            step("act29.open", false, &[("nav", Val::Pick(1))]),
            step("file.reduceSize", false, &[]),
        ],
    );
    assert!(w.r.right_pane_rect()[2] > 0.0, "docked at the right");
    click(&mut w, "run29.go");
    let mut asked = Vec::new();
    for _ in 0..7 {
        ticks(&mut w, 1);
        asked.extend(w.take_requests());
    }
    assert_eq!(pages(&w), 3);
    let run = w.act28.run.as_ref().expect("pane");
    assert!(run.done && run.at.is_none());
    let iv = w.view().expect("view").doc().initial_view();
    assert_eq!(iv.navigation, 1);
    assert!(
        !asked
            .iter()
            .any(|r| matches!(r, ReaderRequest::SaveBytes { .. })),
        "Reduce File Size asks nothing"
    );
    let marks = w.with_doc(|d| d.remove_page_marks(&["Header", "Footer"]));
    assert_eq!(marks.expect("marks"), 3);
    // Finished: closing asks nothing.
    click(&mut w, "run29.close");
    assert!(w.act28.run.is_none());
}

#[test]
fn a_cancelled_step_stands_still_until_resume() {
    let mut w = with_steps(3, vec![step("org.delete", true, &[("pages", text("2"))])]);
    click(&mut w, "run29.go");
    ticks(&mut w, 2);
    assert!(matches!(w.form8.last(), Some((_, FormWhat::Delete9))));
    w.form8_button("cancel");
    ticks(&mut w, 2);
    let run = w.act28.run.as_ref().expect("pane");
    assert_eq!(
        (run.paused, run.warn, run.at),
        (true, Some(0), Some((0, 0)))
    );
    // Leaving now asks; Cancel stays.
    click(&mut w, "run29.close");
    assert!(matches!(
        w.form8.last(),
        Some((_, FormWhat::D29(Dlg29::Leave)))
    ));
    w.form8_button("cancel");
    assert!(w.act28.run.is_some());
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.texts.iter().any(|t| t == "Resume"), "{:?}", p.texts);
    click(&mut w, "run29.go");
    ticks(&mut w, 2);
    w.form8_button("ok");
    ticks(&mut w, 2);
    assert_eq!(pages(&w), 2);
    assert!(w.act28.run.as_ref().expect("pane").done);
}

#[test]
fn pages_of_a_kept_file_are_inserted_and_print_only_asks() {
    let dir = std::env::temp_dir().join(format!("bo-run29-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("more.pdf");
    std::fs::write(&file, pdf(2)).expect("file");
    let kept = text(&file.to_string_lossy());
    let mut w = with_steps(
        1,
        vec![
            step(
                "org.insertFile",
                false,
                &[(FILE29, kept.clone()), ("where", Val::Pick(3))],
            ),
            step("file.print", false, &[]),
        ],
    );
    click(&mut w, "run29.go");
    ticks(&mut w, 2);
    assert_eq!(pages(&w), 3);
    assert!(w.take_requests().contains(&ReaderRequest::Print));
    // Gone: the action stands still there and says so.
    let _ = std::fs::remove_dir_all(&dir);
    ticks(&mut w, 2);
    click(&mut w, "run29.go");
    ticks(&mut w, 2);
    assert_eq!(w.act28.run.as_ref().expect("pane").warn, Some(0));
    assert_eq!(w.form8.len(), 1, "a message");
}

#[test]
fn the_editor_opens_the_chosen_step() {
    let mut w = window(2);
    w.act28_command("act28.create");
    assert!(matches!(
        w.form8.last(),
        Some((_, FormWhat::D28(Dlg28::Action)))
    ));
    w.act28.draft.steps.push(step("org.delete", true, &[]));
    // The dialog takes the step in, as after a click on Add.
    w.action_after_input28();
    set(&mut w, "lines29", Val::Pick(2));
    w.action_after_input28();
    let lines = |w: &EditorWindow| w.form8[0].0.looks["lines29"].rows.len();
    assert_eq!(lines(&w), 4, "panel, step, its settings and its box");
    // The box: the step asks no more; then the settings.
    set(&mut w, "lines29", Val::Pick(4));
    w.action_after_input28();
    assert!(matches!(
        w.act28.draft.steps[1],
        Step28::Tool { ask: false, .. }
    ));
    set(&mut w, "lines29", Val::Pick(3));
    w.action_after_input28();
    set(&mut w, "pages", text("2"));
    w.form8_button("ok");
    let Step28::Tool { vals, .. } = &w.act28.draft.steps[1] else {
        panic!("a tool");
    };
    assert!(vals.contains(&("pages", text("2"))));
    assert_eq!(pages(&w), 2, "only its settings");
    w.act29_picked("act29", Path::new("C:/x/one.pdf"));
    w.act29_picked("act29", Path::new("C:/x/two.pdf"));
    set(&mut w, "files29", Val::Pick(1));
    w.form8_button("dropFile29");
    assert_eq!(w.act28.draft.files, [PathBuf::from("C:/x/two.pdf")]);
}

#[test]
fn fields_with_the_same_names_are_asked_about() {
    let mut w = window(1);
    w.with_doc(|d| {
        d.add_field(&bo_pdfread::NewField {
            kind: bo_pdfread::NewFieldKind::Text,
            page: 0,
            rect: [50.0, 50.0, 150.0, 70.0],
            name: "Name".into(),
            tooltip: String::new(),
            options: Vec::new(),
            required: false,
            read_only: false,
        })
    })
    .expect("field");
    let bytes = w.with_doc(bo_pdfread::PdfDocument::save).expect("bytes");
    let put = |at| Put29::Insert {
        at,
        name: "again.pdf".into(),
    };
    assert_eq!(w.put29(put(Some(1)), bytes.clone()), None);
    w.put29(put(None), bytes);
    w.form8_button("cancel");
    assert_eq!(pages(&w), 1, "No: left out");
    // The second file asks by itself.
    w.form8_button("ok");
    assert_eq!(pages(&w), 2);
    assert_eq!(w.form8.len(), 0);
    let names: Vec<String> = w
        .with_doc(|d| Ok(d.form_fields().into_iter().map(|f| f.name).collect()))
        .expect("fields");
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1]);
}
