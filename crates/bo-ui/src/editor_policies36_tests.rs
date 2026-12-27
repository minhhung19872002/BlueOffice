use super::{parse_policies, policies_text, Dlg36, Method, PasswordPlan, Policy};
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::Val;
use crate::editor_tests::{window, Fixed, Rec};
use crate::editor_window::EditorWindow;
use crate::reader_window::ids25::{CertPlan, Recipient};
use bo_pdfread::Permissions;

fn texts(w: &mut EditorWindow) -> Vec<String> {
    let mut p = Rec::default();
    w.paint(&mut p);
    p.texts
}

fn plan() -> PasswordPlan {
    PasswordPlan {
        open: false,
        restrict: true,
        allow: Permissions {
            copy: false,
            ..Permissions::default()
        },
        cipher: 1,
        plain: true,
    }
}

#[test]
fn policies_survive_the_file_and_broken_rights_are_not_all_rights() {
    let one = Policy {
        name: "Mine\tand yours".into(),
        note: "two\nlines".into(),
        changed: 1_700_000_000,
        method: Method::Password(plan()),
    };
    let to = vec![
        Recipient {
            cert: vec![1, 2, 0xAB],
            allow: None,
        },
        Recipient {
            cert: vec![4],
            allow: Some(plan().allow),
        },
    ];
    let two = Policy {
        method: Method::Certificates(CertPlan {
            to,
            aes128: true,
            plain: false,
        }),
        ..one.clone()
    };
    let list = vec![one, two];
    let text = policies_text(&list);
    assert_eq!(parse_policies(&text), list);
    let broken = parse_policies(&text.replace("all:", "al:"));
    let Method::Certificates(c) = &broken[1].method else {
        panic!("certificates");
    };
    assert_eq!(c.to.len(), 1);
    assert_eq!(parse_policies("BluePolicies 1\nx\ny\t\t\n").len(), 0);
}

#[test]
fn a_policy_is_made_copied_applied_and_removed() {
    let mut w = window(1);
    w.run("prot.policies", &Fixed);
    assert!(texts(&mut w)
        .iter()
        .any(|t| t == "Manage Security Policies"));
    w.form8_button("new");
    let set = |w: &mut EditorWindow, id, v| w.form8.last_mut().expect("dialog").0.set(id, v);
    set(&mut w, "name", Val::Text("No copying".into()));
    w.form8_button("ok");
    assert!(matches!(
        w.form8.last(),
        Some((_, FormWhat::D36(Dlg36::Password)))
    ));
    for (id, on) in [("openOn", 0), ("restrictOn", 1), ("copy", 0), ("meta", 1)] {
        set(&mut w, id, Val::Pick(on));
    }
    w.form8_button("ok");
    assert_eq!(w.policies36.list.len(), 1);
    let Method::Password(p) = &w.policies36.list[0].method else {
        panic!("password");
    };
    assert!(p.restrict && !p.open && !p.allow.copy && p.plain && p.cipher == 1);
    w.form8_button("copy");
    assert_eq!(w.policies36.list[1].name, "No copying (2)");
    w.form8_button("remove");
    assert_eq!(w.policies36.list.len(), 1);
    // Applying asks for the password and sets the rest.
    w.form8_button("apply");
    assert!(w.form8.is_empty());
    w.run("prot.policyApply", &Fixed);
    let f = &w.form8.last().expect("dialog").0;
    assert!(f.pick("restrictOn") == 1 && f.pick("alg") == 1 && f.pick("meta") == 1);
    for id in ["owner", "owner2"] {
        set(&mut w, id, Val::Text("test-only".into()));
    }
    w.form8_button("ok");
    let d = w.view_mut().expect("view").doc_mut();
    let bytes = d.save().expect("saves");
    let d = bo_pdfread::PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    assert!(d.owner_needed() && d.rights().print && !d.rights().copy);
}
