//! Assistive technology in BlueEditor.
use crate::editor_tests::{window, Fixed, Rec};
use crate::{AccessItem, AccessRole, EditorWindow, PdfWindow};

fn items(w: &mut EditorWindow) -> Vec<AccessItem> {
    w.paint(&mut Rec::default());
    PdfWindow::accessibility(w)
}

fn get(w: &mut EditorWindow, name: &str) -> AccessItem {
    let all = items(w);
    let found = all.iter().find(|i| i.name == name).cloned();
    let names = || all.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    found.unwrap_or_else(|| panic!("{name}: {:?}", names()))
}

fn invoke(w: &mut EditorWindow, key: &str) -> bool {
    PdfWindow::invoke(w, key, &Fixed)
}

#[test]
fn ribbon_page_and_text_are_there() {
    let mut w = window(2);
    let all = items(&mut w);
    assert!(all.iter().any(|i| i.role == AccessRole::Tab));
    assert!(all.iter().any(|i| i.key == "doc"));
    let text = PdfWindow::access_text(&mut w).expect("text").text;
    assert!(text.contains("Page 1"), "{text}");
    // A command of the editor's own runs from here.
    w.show_tab(2, &Fixed);
    let all = items(&mut w);
    assert!(all.iter().any(|i| i.key == "cmd:ed.editText"));
    assert!(invoke(&mut w, "cmd:ed.editText"));
    assert_eq!(w.edit_tool(), Some(crate::editor_window::EditTool::Text));
}

#[test]
fn a_form_dialog_is_read_and_used() {
    use crate::editor_dlg8::FormWhat;
    use crate::editor_form8::{button, check, combo, edit, label, radio, spin, Form, On, Val};
    let mut w = window(1);
    let below = items(&mut w);
    let below = below
        .iter()
        .find(|i| i.key.starts_with("cmd:") && i.enabled);
    let below = below.expect("command").key.clone();
    let s = str::to_owned;
    let f = Form::new(
        s("Test"),
        (400.0, 300.0),
        vec![
            label(20.0, 60.0, s("Name:")),
            edit("name", [120.0, 45.0, 200.0, 30.0], On::Always),
            label(20.0, 100.0, s("Secret:")),
            edit("pin", [120.0, 85.0, 200.0, 30.0], On::Always),
            label(20.0, 140.0, s("Copies:")),
            spin("n", [120.0, 125.0, 80.0, 30.0], 1.0, (1.0, 9.0), On::Always),
            combo(
                "c",
                [220.0, 125.0, 100.0, 30.0],
                vec![s("One"), s("Two")],
                On::Always,
            ),
            check("k", 20.0, 175.0, s("Keep")),
            radio("r", 1, 120.0, 175.0, s("Right")),
            label(20.0, 215.0, s("Only a note.")),
            button("cancel", [150.0, 250.0, 100.0, 30.0], s("OK"), On::Always),
        ],
    );
    let mut f = f
        .with("name", Val::Text(s("An")))
        .with("pin", Val::Text(s("1234")))
        .with("n", Val::Text(s("2")))
        .with("c", Val::Pick(1))
        .focused("name");
    f.secret = vec!["pin"];
    w.form8.push((f, FormWhat::Background));
    let first = items(&mut w);
    assert_eq!(first.iter().filter(|i| i.name.contains("1234")).count(), 0);
    let edit = get(&mut w, "Name: An");
    assert_eq!(edit.role, AccessRole::Edit);
    assert_eq!(PdfWindow::access_focus(&w), Some(edit.key));
    get(&mut w, "Secret, password");
    get(&mut w, "Test. Only a note.");
    let up = get(&mut w, "Copies, increase");
    assert!(invoke(&mut w, &up.key));
    get(&mut w, "Copies: 3");
    let keep = get(&mut w, "Keep, check box, not checked");
    assert!(invoke(&mut w, &keep.key));
    assert!(get(&mut w, "Keep, check box, checked").selected);
    let list = get(&mut w, "Copies, combo box: Two");
    assert!(invoke(&mut w, &list.key));
    let one = get(&mut w, "One");
    assert_eq!(one.role, AccessRole::MenuItem);
    assert!(invoke(&mut w, &one.key));
    get(&mut w, "Copies, combo box: One");
    // What lies under the dialog cannot be used.
    assert!(!invoke(&mut w, &below));
    let ok = get(&mut w, "OK");
    assert!(invoke(&mut w, &ok.key));
    assert!(w.form8.is_empty());
}

#[test]
fn a_question_and_the_page_grid() {
    let mut w = window(3);
    w.show_tab(crate::editor_window::TAB_ORGANIZE, &Fixed);
    w.grid_cell(0);
    let second = get(&mut w, "Page 2");
    assert!(!items(&mut w).iter().any(|i| i.key == "doc"));
    assert!(invoke(&mut w, &second.key));
    assert_eq!(w.selected_pages(), [1]);
    assert!(get(&mut w, "Page 2").selected);
    w.run("org.delete", &Fixed);
    if w.dialog2.is_some() || !w.form8.is_empty() {
        let ok = get(&mut w, "OK");
        assert!(invoke(&mut w, &ok.key));
    }
    assert_eq!(w.view().expect("view").page_count(), 2);
    assert!(!PdfWindow::close_requested(&mut w));
    let no = get(&mut w, "No");
    let all = items(&mut w);
    assert!(all.iter().any(|i| i.role == AccessRole::Window));
    assert!(invoke(&mut w, &no.key));
    assert!(w.close_box.is_none());
}
