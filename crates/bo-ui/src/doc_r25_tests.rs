//! Round 25 tests: keyboard parity.
use super::super::r23::inv_tests::{window, Ctx};
use crate::ribbon::Item;
use std::fmt::Write as _;

/// `BO_DUMP25=<file>`: every ribbon tab's commands with their labels (tab, group, id, label,
/// kind) — the input of the key tip table.
#[test]
#[ignore = "writes the ribbon command list (BO_DUMP25=<file>)"]
fn dump_ribbon() {
    let Ok(path) = std::env::var("BO_DUMP25") else {
        return;
    };
    let w = window(Ctx::Text);
    let mut tabs = crate::doc_ribbon21::main_tabs();
    tabs.extend(crate::doc_ribbon21::tool_tabs());
    let mut out = String::new();
    for tab in &tabs {
        let tl = w.strings.get(tab.label).to_owned();
        for g in &tab.groups {
            let gl = w.strings.get(g.label).to_owned();
            for it in g.large.iter().chain(g.rows.iter().flatten()) {
                let (id, kind) = match it {
                    Item::Button(id) => (*id, "button"),
                    Item::Large(id) => (*id, "large"),
                    Item::Labeled(id) => (*id, "labeled"),
                    Item::FontBox => ("fontBox", "box"),
                    Item::SizeBox => ("sizeBox", "box"),
                    Item::Gallery => ("gallery", "gallery"),
                };
                let k = format!("commands.{id}");
                let l = w.strings.get(&k).to_owned();
                let _ = writeln!(out, "{tl}\t{}\t{gl}\t{id}\t{l}\t{kind}", tab.label);
            }
        }
    }
    std::fs::write(path, out).expect("write");
}

use super::super::r23::inv_tests::{effect, painted, RICH};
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

#[test]
fn keytip_assignment_is_unique_prefix_free_and_normalizes_vietnamese() {
    use crate::ribbon::{KeyTipTarget, RibbonHit};
    let targets: Vec<_> = (0..120)
        .map(|i| KeyTipTarget {
            hit: RibbonHit::Style(i),
            id: format!("test:{i}"),
            label: if i == 0 {
                "Định dạng".into()
            } else {
                format!("Lệnh {i}")
            },
            rect: [0.0; 4],
        })
        .collect();
    let codes = super::assign("custom", &targets);
    assert_eq!(codes.len(), 120);
    assert_eq!(codes[0], "D");
    for (i, code) in codes.iter().enumerate() {
        assert!(!code.is_empty(), "key tip code is empty");
        for (j, other) in codes.iter().enumerate() {
            if i != j {
                assert!(!other.starts_with(code), "{code} / {other}");
            }
        }
    }
    assert_eq!(codes, super::assign("custom", &targets));
    assert!(codes.iter().any(|code| code.len() == 2));
}

#[test]
fn keytips_select_home_and_bold_then_restore_document_input() {
    let mut w = window(Ctx::Text);
    assert!(!w.view.format().bold);
    assert!(w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed));
    assert_eq!(w.r25.level, Some(super::Level::Tabs));
    let painted = super::super::r23::inv_tests::painted(&mut w);
    assert!(painted.contains("H") && painted.contains("F"));
    assert!(w.handle(Input::Text("h".into()), &Fixed));
    assert_eq!(w.r25.level, Some(super::Level::Items));
    assert!(w.handle(Input::Text("1".into()), &Fixed));
    assert!(!w.r25_active());
    assert!(w.view.format().bold);
    assert!(w.handle(Input::Text("x".into()), &Fixed));
}

#[test]
fn keytips_use_measured_home_sequences_without_prefix_conflicts() {
    let mut w = window(Ctx::Text);
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    w.handle(Input::Text("h".into()), &Fixed);
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (id, expected) in [
        ("edit.paste", "V"),
        ("fontBox", "FF"),
        ("sizeBox", "FS"),
        ("format.bold", "1"),
        ("format.alignLeft", "AL"),
    ] {
        let i = targets.iter().position(|target| target.id == id).expect(id);
        assert_eq!(codes[i], expected, "{id}");
    }
    for (i, code) in codes.iter().enumerate() {
        for (j, other) in codes.iter().enumerate() {
            if i != j {
                assert!(!other.starts_with(code), "{code} / {other}");
            }
        }
    }
}

#[test]
fn measured_keys_are_preserved_for_visible_controls_on_every_main_tab() {
    let mut w = window(Ctx::Text);
    for scope in [
        "ribbon.tabs.home",
        "ribbon.tabs.insert",
        "ribbon.tabs.design",
        "ribbon.tabs.layout",
        "ribbon.tabs.references",
        "ribbon.tabs.mailings",
        "ribbon.tabs.review",
        "ribbon.tabs.view",
    ] {
        let index = w.ribbon.tab_index(scope).expect(scope);
        w.ribbon.set_active_tab(index);
        w.relayout(&Fixed);
        w.r25.level = Some(super::Level::Items);
        let targets = w.r25_targets();
        let codes = w.r25_codes(&targets);
        for (target, code) in targets.iter().zip(&codes) {
            if let Some(expected) = super::measured::fixed(scope, &target.id) {
                assert_eq!(code, expected, "{scope}: {}", target.id);
            }
        }
    }
}

#[test]
fn narrow_ribbon_keytips_remain_unique_and_keep_measured_codes() {
    let mut w = window(Ctx::Text);
    for width in [480.0, 640.0, 900.0, 1500.0] {
        w.handle(
            Input::Resize {
                width,
                height: 800.0,
            },
            &Fixed,
        );
        for scope in [
            "ribbon.tabs.home",
            "ribbon.tabs.insert",
            "ribbon.tabs.layout",
        ] {
            let index = w.ribbon.tab_index(scope).expect(scope);
            w.ribbon.set_active_tab(index);
            w.relayout(&Fixed);
            w.r25.level = Some(super::Level::Items);
            let targets = w.r25_targets();
            let codes = w.r25_codes(&targets);
            assert_eq!(targets.len(), codes.len());
            for (i, (target, code)) in targets.iter().zip(&codes).enumerate() {
                assert!(!code.is_empty(), "{scope}, width {width}");
                if let Some(expected) = super::measured::fixed(scope, &target.id) {
                    assert_eq!(code, expected, "{scope}: {}, width {width}", target.id);
                }
                for (j, other) in codes.iter().enumerate() {
                    assert!(
                        i == j || !other.starts_with(code),
                        "{scope}, width {width}: {code} / {other}"
                    );
                }
            }
        }
    }
}

#[test]
fn holding_alt_for_home_and_bold_is_supported() {
    let mut w = window(Ctx::Text);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('h'), alt), &Fixed));
    assert_eq!(w.r25.level, Some(super::Level::Items));
    assert!(w.handle(Input::Key(Key::Letter('1'), alt), &Fixed));
    assert!(w.view.format().bold);
    assert!(!w.r25_active());
}

#[test]
fn contextual_table_tabs_use_measured_prefixes() {
    let mut w = window(Ctx::Table);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('j'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (id, expected) in [
        ("ribbon.tabs.tableDesign", "JT"),
        ("ribbon.tabs.tableLayout", "JL"),
    ] {
        let index = targets.iter().position(|target| target.id == id).expect(id);
        assert_eq!(codes[index], expected);
    }
    assert!(w.handle(Input::Key(Key::Letter('l'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "ribbon.tabs.tableLayout");
    assert_eq!(w.r25.level, Some(super::Level::Items));
    for scope in ["ribbon.tabs.tableDesign", "ribbon.tabs.tableLayout"] {
        let index = w.ribbon.tab_index(scope).expect(scope);
        w.ribbon.set_active_tab(index);
        w.relayout(&Fixed);
        let targets = w.r25_targets();
        let codes = w.r25_codes(&targets);
        for (target, code) in targets.iter().zip(&codes) {
            if let Some(expected) = super::measured::fixed(scope, &target.id) {
                assert_eq!(code, expected, "{scope}: {}", target.id);
            }
        }
    }
}

#[test]
fn picture_context_uses_measured_tab_and_command_keys() {
    let mut w = window(Ctx::Picture);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('j'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    let index = targets
        .iter()
        .position(|target| target.id == "ribbon.tabs.pictureFormat")
        .expect("picture tab");
    assert_eq!(codes[index], "JP");
    assert!(w.handle(Input::Key(Key::Letter('p'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "ribbon.tabs.pictureFormat");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("ribbon.tabs.pictureFormat", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn shape_context_uses_measured_tab_and_command_keys() {
    let mut w = window(Ctx::Shape);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('j'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    let index = targets
        .iter()
        .position(|target| target.id == "ribbon.tabs.shapeFormat")
        .expect("shape tab");
    assert_eq!(codes[index], "JD");
    assert!(w.handle(Input::Key(Key::Letter('d'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "ribbon.tabs.shapeFormat");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("ribbon.tabs.shapeFormat", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn header_context_uses_measured_tab_and_command_keys() {
    let mut w = window(Ctx::Header);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('j'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    let index = targets
        .iter()
        .position(|target| target.id == "ribbon.tabs.headerFooter")
        .expect("header tab");
    assert_eq!(codes[index], "JH");
    assert!(w.handle(Input::Key(Key::Letter('h'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "ribbon.tabs.headerFooter");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("ribbon.tabs.headerFooter", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn equation_context_uses_measured_tab_and_command_keys() {
    RICH.with(|rich| rich.set(true));
    let mut w = window(Ctx::Equation);
    RICH.with(|rich| rich.set(false));
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('j'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    let index = targets
        .iter()
        .position(|target| target.id == "ribbon.tabs.equation")
        .expect("equation tab");
    assert_eq!(codes[index], "JE");
    assert!(w.handle(Input::Key(Key::Letter('e'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "ribbon.tabs.equation");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("ribbon.tabs.equation", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn outline_context_uses_measured_tab_and_command_keys() {
    let mut w = window(Ctx::Text);
    assert!(w.action("view.outline"));
    w.handle(Input::Tick, &Fixed);
    assert!(w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed));
    assert_eq!(w.r25.level, Some(super::Level::Tabs));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('u'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "docR3.tabOutlining");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("docR3.tabOutlining", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn immersive_context_uses_measured_tab_and_command_keys() {
    let mut w = window(Ctx::Text);
    assert!(w.action("view.immersiveReader"));
    w.handle(Input::Tick, &Fixed);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert!(w.handle(Input::Key(Key::Letter('y'), alt), &Fixed));
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    let index = targets
        .iter()
        .position(|target| target.id == "doc17.tabImmersive")
        .expect("immersive tab");
    assert_eq!(codes[index], "Y3");
    assert!(w.handle(Input::Key(Key::Letter('3'), alt), &Fixed));
    assert_eq!(w.ribbon.active_label(), "doc17.tabImmersive");
    let targets = w.r25_targets();
    let codes = w.r25_codes(&targets);
    for (target, code) in targets.iter().zip(&codes) {
        if let Some(expected) = super::measured::fixed("doc17.tabImmersive", &target.id) {
            assert_eq!(code, expected, "{}", target.id);
        }
    }
}

#[test]
fn keytips_keep_auto_hidden_ribbon_open_until_font_menu_closes() {
    let mut w = window(Ctx::Text);
    assert!(w.action("r24.ribbon:auto"));
    w.handle(Input::Tick, &Fixed);
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    w.handle(Input::Text("hff".into()), &Fixed);
    assert!(w.menu.is_some());
    assert!(w.r24.auto_shown);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.handle(Input::Tick, &Fixed);
    assert!(w.menu.is_none());
    assert!(!w.r24.auto_shown);
}

#[test]
fn keytips_work_with_collapsed_and_auto_hidden_ribbon() {
    for auto in [false, true] {
        let mut w = window(Ctx::Text);
        if auto {
            assert!(w.action("r24.ribbon:auto"));
        } else {
            assert!(w.action("r24.ribbon:tabs"));
        }
        w.handle(Input::Tick, &Fixed);
        let top = w.view_top();
        w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
        assert!(w.r25_active());
        if auto {
            assert!(w.r24.auto_shown);
        }
        w.handle(Input::Text("h".into()), &Fixed);
        if !auto {
            assert!(w.ribbon.peek());
        }
        assert!((w.view_top() - top).abs() < 0.5);
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        assert_eq!(w.r25.level, Some(super::Level::Tabs));
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        assert!(!w.r25_active());
        assert!(!w.r24.auto_shown && !w.ribbon.peek());
        assert!((w.view_top() - top).abs() < 0.5);
    }
}

#[test]
fn keytips_do_not_block_a_mouse_click_on_the_revealed_ribbon() {
    let mut w = window(Ctx::Text);
    assert!(w.action("r24.ribbon:auto"));
    w.handle(Input::Tick, &Fixed);
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    let hit = w
        .ribbon
        .rect_of(crate::ribbon::RibbonHit::Command("format.bold"))
        .expect("bold");
    let (x, y) = (hit[0] + 4.0, hit[1] + hit[3] / 2.0);
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
    assert!(w.view.format().bold);
    assert!(!w.r25_active());
}

#[test]
fn keytips_escape_clears_prefix_then_returns_to_tabs() {
    let mut w = window(Ctx::Text);
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    w.handle(Input::Text("h".into()), &Fixed);
    let codes = w.r25_codes(&w.r25_targets());
    let prefix = codes
        .iter()
        .find(|c| c.len() > 1)
        .expect("overflow tip")
        .chars()
        .next()
        .expect("prefix");
    w.handle(Input::Text(prefix.to_string()), &Fixed);
    assert_eq!(w.r25.prefix, prefix.to_string());
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(w.r25.prefix.is_empty(), "prefix cleared");
    assert_eq!(w.r25.level, Some(super::Level::Items));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(w.r25.level, Some(super::Level::Tabs));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(!w.r25_active());
}

#[test]
fn keytips_do_not_intercept_modal_dialog_input() {
    let mut w = window(Ctx::Text);
    assert!(w.action("format.fontSettings"));
    let form = w.r3_form_kind();
    assert!(form.is_some());
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    assert!(!w.r25_active());
    assert_eq!(w.r3_form_kind(), form);
}

#[test]
fn keytips_respect_protected_view() {
    let mut w = window(Ctx::Text);
    w.set_download_zone(3);
    w.handle(Input::Tick, &Fixed);
    assert!(w.protected_view());
    let before = w.view.modified();
    let bold = w.view.format().bold;
    w.handle(Input::Key(Key::F(10), Mods::default()), &Fixed);
    w.handle(Input::Text("h".into()), &Fixed);
    w.handle(Input::Text("1".into()), &Fixed);
    assert_eq!(w.view.format().bold, bold);
    assert_eq!(w.view.modified(), before);
    assert!(w.protected_view());
}

/// The documented Windows shortcuts of the reference word processor (its public "Keyboard
/// shortcuts" page) with the sample they run in: `T` text (the rich sample: notes, a list, a
/// link, a field, an equation, a comment, a tracked change, a chart), `B` a table cell, `O`
/// outline view, `S` a shape selected.
pub(crate) const SHORTCUTS: &[(&str, char, &str)] = &[
    // Frequently used.
    ("Ctrl+O", 'T', "open"),
    ("Ctrl+N", 'T', "new document"),
    ("Ctrl+S", 'T', "save"),
    ("Ctrl+W", 'T', "close"),
    ("Ctrl+X", 'T', "cut"),
    ("Ctrl+C", 'T', "copy"),
    ("Ctrl+V", 'T', "paste"),
    ("Ctrl+A", 'T', "select all"),
    ("Ctrl+B", 'T', "bold"),
    ("Ctrl+I", 'T', "italic"),
    ("Ctrl+U", 'T', "underline"),
    ("Ctrl+[", 'T', "font size -1"),
    ("Ctrl+]", 'T', "font size +1"),
    ("Ctrl+E", 'T', "center"),
    ("Ctrl+L", 'T', "align left"),
    ("Ctrl+R", 'T', "align right"),
    ("Ctrl+J", 'T', "justify"),
    ("Ctrl+Z", 'T', "undo"),
    ("Ctrl+Y", 'T', "redo / repeat"),
    ("Ctrl+Alt+S", 'T', "split window"),
    ("Alt+Shift+C", 'T', "remove split / close pane"),
    ("Ctrl+P", 'T', "print (backstage)"),
    ("Ctrl+K", 'T', "hyperlink"),
    // Ribbon.
    ("F10", 'T', "key tips"),
    ("Ctrl+F1", 'T', "collapse ribbon"),
    ("Shift+F10", 'T', "context menu"),
    ("Alt+Q", 'T', "search box"),
    // Navigation.
    ("Ctrl+Left", 'T', "word left"),
    ("Ctrl+Right", 'T', "word right"),
    ("Ctrl+Up", 'T', "paragraph up"),
    ("Ctrl+Down", 'T', "paragraph down"),
    ("Ctrl+Home", 'T', "document start"),
    ("Ctrl+End", 'T', "document end"),
    ("Ctrl+Alt+PageUp", 'T', "top of screen"),
    ("Ctrl+Alt+PageDown", 'T', "bottom of screen"),
    ("Ctrl+PageUp", 'T', "previous page / browse object"),
    ("Ctrl+PageDown", 'T', "next page / browse object"),
    ("Ctrl+F", 'T', "navigation pane"),
    ("Ctrl+G", 'T', "go to"),
    ("F5", 'T', "go to"),
    ("Shift+F5", 'T', "previous edit"),
    ("Ctrl+Alt+Z", 'T', "go back"),
    // Selection.
    ("Shift+Right", 'T', "extend char"),
    ("Shift+Down", 'T', "extend line"),
    ("Ctrl+Shift+Right", 'T', "extend word"),
    ("Ctrl+Shift+Down", 'T', "extend paragraph"),
    ("Shift+End", 'T', "extend to line end"),
    ("Ctrl+Shift+End", 'T', "extend to document end"),
    ("F8", 'T', "extend mode"),
    ("Shift+F8", 'T', "shrink selection"),
    ("Ctrl+Shift+F8", 'T', "column selection"),
    // Editing.
    ("Ctrl+Backspace", 'T', "delete word left"),
    ("Ctrl+Delete", 'T', "delete word right"),
    ("F2", 'T', "move text"),
    ("Shift+F2", 'T', "copy text"),
    ("Ctrl+F3", 'T', "cut to spike"),
    ("Ctrl+Shift+F3", 'T', "insert spike"),
    ("Ctrl+Shift+C", 'T', "copy formatting"),
    ("Ctrl+Shift+V", 'T', "paste formatting"),
    ("Ctrl+Alt+V", 'T', "paste special"),
    ("Alt+F3", 'T', "create building block"),
    ("F3", 'T', "insert AutoText"),
    ("Ctrl+H", 'T', "replace"),
    ("Ctrl+M", 'T', "indent"),
    ("Ctrl+Shift+M", 'T', "outdent"),
    ("Ctrl+T", 'T', "hanging indent"),
    ("Ctrl+Shift+T", 'T', "reduce hanging indent"),
    ("Ctrl+Q", 'T', "reset paragraph"),
    ("Ctrl+1", 'T', "single spacing"),
    ("Ctrl+2", 'T', "double spacing"),
    ("Ctrl+5", 'T', "1.5 spacing"),
    ("Ctrl+0", 'T', "space before 12 pt"),
    ("Ctrl+Alt+K", 'T', "AutoFormat"),
    ("Ctrl+Shift+N", 'T', "Normal style"),
    ("Ctrl+Alt+1", 'T', "Heading 1"),
    ("Ctrl+Alt+2", 'T', "Heading 2"),
    ("Ctrl+Alt+3", 'T', "Heading 3"),
    ("Ctrl+Shift+S", 'T', "Apply Styles"),
    ("Ctrl+Alt+Shift+S", 'T', "Styles pane"),
    ("Ctrl+Shift+L", 'T', "List Bullet"),
    // Character formatting.
    ("Ctrl+D", 'T', "Font dialog"),
    ("Ctrl+Shift+F", 'T', "Font dialog / font box"),
    ("Ctrl+Shift+P", 'T', "font size box"),
    ("Ctrl+Shift+.", 'T', "grow font"),
    ("Ctrl+Shift+,", 'T', "shrink font"),
    ("Shift+F3", 'T', "change case"),
    ("Ctrl+Shift+A", 'T', "all caps"),
    ("Ctrl+Shift+H", 'T', "hidden"),
    ("Ctrl+Shift+W", 'T', "underline words"),
    ("Ctrl+Shift+D", 'T', "double underline"),
    ("Ctrl+Shift+K", 'T', "small caps"),
    ("Ctrl+=", 'T', "subscript"),
    ("Ctrl+Shift+=", 'T', "superscript"),
    ("Ctrl+Space", 'T', "clear character formatting"),
    ("Ctrl+Shift+Q", 'T', "Symbol font"),
    ("Shift+F1", 'T', "Reveal Formatting"),
    ("Ctrl+Shift+8", 'T', "show formatting marks"),
    // Special characters.
    ("Shift+Enter", 'T', "line break"),
    ("Ctrl+Enter", 'T', "page break"),
    ("Ctrl+Shift+Enter", 'T', "column break"),
    ("Ctrl+Shift+Space", 'T', "nonbreaking space"),
    ("Ctrl+-", 'T', "optional hyphen"),
    ("Ctrl+Shift+-", 'T', "nonbreaking hyphen"),
    ("Ctrl+Alt+-", 'T', "em dash"),
    ("Ctrl+Alt+C", 'T', "copyright"),
    ("Ctrl+Alt+R", 'T', "registered"),
    ("Ctrl+Alt+T", 'T', "trademark"),
    ("Ctrl+Alt+.", 'T', "ellipsis"),
    ("Alt+X", 'T', "Unicode toggle"),
    // Tables.
    ("Alt+Home", 'B', "first cell in row"),
    ("Alt+End", 'B', "last cell in row"),
    ("Alt+PageUp", 'B', "first cell in column"),
    ("Alt+PageDown", 'B', "last cell in column"),
    ("Alt+Shift+Up", 'B', "move row up"),
    ("Alt+Shift+Down", 'B', "move row down"),
    ("Ctrl+Tab", 'B', "tab in cell"),
    ("Tab", 'B', "next cell"),
    ("Shift+Tab", 'B', "previous cell"),
    // Review, references, mail merge, fields.
    ("Ctrl+Alt+M", 'T', "new comment"),
    ("Ctrl+Shift+E", 'T', "track changes"),
    ("Alt+Shift+O", 'T', "mark TOC entry"),
    ("Alt+Shift+I", 'T', "mark citation"),
    ("Alt+Shift+X", 'T', "mark index entry"),
    ("Ctrl+Alt+F", 'T', "footnote"),
    ("Ctrl+Alt+D", 'T', "endnote"),
    ("Alt+Shift+.", 'T', "next footnote"),
    ("Alt+Shift+,", 'T', "previous footnote"),
    ("Alt+Shift+K", 'T', "preview merge"),
    ("Alt+Shift+N", 'T', "merge"),
    ("Alt+Shift+M", 'T', "print merged"),
    ("Alt+Shift+E", 'T', "edit data source"),
    ("Alt+Shift+F", 'T', "merge field"),
    ("Alt+Shift+D", 'T', "DATE field"),
    ("Alt+Shift+P", 'T', "PAGE field"),
    ("Alt+Shift+T", 'T', "TIME field"),
    ("Ctrl+Alt+L", 'T', "LISTNUM field"),
    ("Ctrl+F9", 'T', "empty field"),
    ("F9", 'T', "update field"),
    ("Shift+F9", 'T', "toggle field code"),
    ("Alt+F9", 'T', "toggle all field codes"),
    ("Ctrl+Shift+F9", 'T', "unlink field"),
    ("F11", 'T', "next field"),
    ("Shift+F11", 'T', "previous field"),
    ("Ctrl+F11", 'T', "lock field"),
    ("Ctrl+Shift+F11", 'T', "unlock field"),
    // Views and outline.
    ("Ctrl+Alt+P", 'T', "Print Layout"),
    ("Ctrl+Alt+O", 'T', "Outline"),
    ("Ctrl+Alt+N", 'T', "Draft"),
    ("Ctrl+Alt+I", 'T', "print preview"),
    ("Ctrl+F2", 'T', "print preview"),
    ("Alt+Shift+Left", 'O', "promote"),
    ("Alt+Shift+Right", 'O', "demote"),
    ("Alt+Shift+A", 'O', "expand / collapse all"),
    ("Alt+Shift+L", 'O', "first line only"),
    ("Alt+Shift+1", 'O', "show Heading 1"),
    ("Alt+Shift+=", 'O', "expand"),
    ("Alt+Shift+-", 'O', "collapse"),
    // Function keys.
    ("F1", 'T', "help"),
    ("F4", 'T', "repeat"),
    ("Ctrl+F4", 'T', "close document"),
    ("Ctrl+Shift+F5", 'T', "bookmark"),
    ("F6", 'T', "next pane"),
    ("Shift+F6", 'T', "previous pane"),
    ("Ctrl+F6", 'T', "next window"),
    ("Ctrl+Shift+F6", 'T', "previous window"),
    ("F7", 'T', "spelling"),
    ("Shift+F7", 'T', "thesaurus"),
    ("Alt+F7", 'T', "next misspelling"),
    ("Alt+Shift+F7", 'T', "translate"),
    ("Ctrl+F10", 'T', "maximize"),
    ("Alt+F10", 'T', "selection pane"),
    ("F12", 'T', "Save As"),
    ("Shift+F12", 'T', "save"),
    ("Ctrl+F12", 'T', "open"),
    ("Ctrl+Shift+F12", 'T', "print"),
    ("Alt+Ctrl+F2", 'T', "open"),
    ("Alt+F8", 'T', "macros"),
    ("Alt+F11", 'T', "VBA editor"),
];

/// `spec` ("Ctrl+Shift+F3") as the window gets it from the host (`win32::key`).
pub(crate) fn parse(spec: &str) -> (Key, Mods) {
    let mut m = Mods::default();
    let plus_key = spec.ends_with('+');
    let mut key = plus_key.then_some(Key::Letter('+'));
    let modifiers_and_key = if plus_key {
        spec.trim_end_matches('+')
    } else {
        spec
    };
    for p in modifiers_and_key.split('+').filter(|p| !p.is_empty()) {
        match p {
            "Ctrl" => m.ctrl = true,
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            k => key = Some(named(k)),
        }
    }
    // "Ctrl+=" / "Alt+Shift+=": the host reports the plus key as '+'.
    (key.expect("key"), m)
}

#[test]
fn shortcut_specs_parse_modifiers_and_keys() {
    for (spec, _, _) in SHORTCUTS {
        let _ = parse(spec);
    }
    let (key, mods) = parse("Ctrl+Shift++");
    assert_eq!(key, Key::Letter('+'));
    assert!(mods.ctrl && mods.shift && !mods.alt);
    let (key, mods) = parse("Alt+Shift+=");
    assert_eq!(key, Key::Letter('+'));
    assert!(mods.alt && mods.shift && !mods.ctrl);
    let (key, mods) = parse("Ctrl+-");
    assert_eq!(key, Key::Letter('-'));
    assert!(mods.ctrl && !mods.alt && !mods.shift);
}

#[test]
fn ctrl_alt_shortcuts_open_paste_special_and_create_comment_and_notes() {
    let mods = Mods {
        ctrl: true,
        alt: true,
        shift: false,
    };
    // Round 26: Ctrl+Alt+V pastes formatting on the reference (FindKey PasteFormat; no dialog\n    // opened when pressed for real).
    let mut w = window(Ctx::Text);
    w.handle(Input::Key(Key::Letter('v'), mods), &Fixed);
    assert_eq!(w.r3_form_kind(), None);

    let mut w = window(Ctx::Text);
    assert!(w.handle(Input::Key(Key::Letter('m'), mods), &Fixed));
    w.handle(Input::Text("Review this".into()), &Fixed);
    w.handle(
        Input::Key(
            Key::Enter,
            Mods {
                ctrl: true,
                ..Mods::default()
            },
        ),
        &Fixed,
    );
    assert_eq!(
        w.view.comments().last().map(|c| c.text.as_str()),
        Some("Review this")
    );

    for (letter, part, reference) in [
        ('f', "/word/footnotes.xml", "footnoteReference"),
        ('d', "/word/endnotes.xml", "endnoteReference"),
    ] {
        let mut w = window(Ctx::Text);
        assert!(w.handle(Input::Key(Key::Letter(letter), mods), &Fixed));
        let bytes = w.view.save_docx().expect("save");
        let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
        assert!(pkg.part(part).is_some(), "{part}");
        let doc = &pkg.part("/word/document.xml").expect("document").data;
        assert!(
            String::from_utf8_lossy(doc).contains(reference),
            "{reference}"
        );
    }
}

#[test]
fn shifted_shortcuts_do_not_run_unshifted_save_or_paste() {
    let mods = Mods {
        ctrl: true,
        shift: true,
        alt: false,
    };
    for c in ['s', 'x', 'h'] {
        let mut w = window(Ctx::Text);
        let _ = w.take_requests();
        w.handle(Input::Key(Key::Letter(c), mods), &Fixed);
        assert!(w.take_requests().is_empty(), "Ctrl+Shift+{c}");
        assert!(w.nav.is_none(), "Ctrl+Shift+{c} opened navigation");
    }
}

#[test]
fn keyboard_format_copy_waits_for_paste_and_can_be_reused() {
    use bo_edit::{CharFormat, Pos, Selection};
    use bo_engine::edit::Command;

    let mut w = window(Ctx::Text);
    let select = |w: &mut super::super::DocWindow, a, b| {
        w.view.run_command(Command::SetSelection {
            selection: Selection {
                anchor: Pos::new(0, a),
                focus: Pos::new(0, b),
            },
        });
    };
    select(&mut w, 0, 5);
    w.view.run_command(Command::FormatText {
        format: CharFormat::Bold,
    });
    assert!(w.action("format.painter"));
    assert!(w.painter);
    // Round 26: Ctrl+Alt+C / Ctrl+Alt+V on the reference (Ctrl+Shift+C is unbound there).
    let mods = Mods {
        ctrl: true,
        shift: false,
        alt: true,
    };
    w.handle(Input::Key(Key::Letter('c'), mods), &Fixed);
    assert!(!w.painter, "keyboard copy must not arm the mouse painter");
    select(&mut w, 6, 11);
    assert!(!w.view.format().bold);
    w.handle(Input::Key(Key::Letter('v'), mods), &Fixed);
    assert!(w.view.format().bold);
    w.view.run_command(Command::Undo);
    assert!(!w.view.format().bold);
    w.handle(Input::Key(Key::Letter('v'), mods), &Fixed);
    assert!(w.view.format().bold);
}

#[test]
fn file_and_goto_shortcuts_route_to_their_expected_destinations() {
    use crate::doc_backstage6::BsPage;
    use crate::Request;

    for (key, mods, expected) in [
        (
            Key::Letter('n'),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            Request::New,
        ),
        (
            Key::Letter('w'),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            Request::Close,
        ),
        (
            Key::F(4),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            Request::Close,
        ),
        (Key::F(12), Mods::default(), Request::SaveAs),
        (
            Key::F(12),
            Mods {
                shift: true,
                ..Mods::default()
            },
            Request::Save,
        ),
        (
            Key::F(12),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            Request::Open,
        ),
    ] {
        let mut w = window(Ctx::Text);
        let _ = w.take_requests();
        assert!(w.handle(Input::Key(key, mods), &Fixed));
        assert_eq!(w.take_requests(), vec![expected]);
    }
    for (key, mods, page) in [
        (
            Key::Letter('o'),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            BsPage::Open,
        ),
        (
            Key::Letter('p'),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            BsPage::Print,
        ),
        (
            Key::F(12),
            Mods {
                ctrl: true,
                shift: true,
                alt: false,
            },
            BsPage::Print,
        ),
    ] {
        let mut w = window(Ctx::Text);
        assert!(w.handle(Input::Key(key, mods), &Fixed));
        assert_eq!(w.r6.bs.as_ref().map(|b| b.page), Some(page));
    }
    let mut w = window(Ctx::Text);
    assert!(w.handle(Input::Key(Key::F(5), Mods::default()), &Fixed));
    assert!(w.find_dialog.is_some());
    let mut w = window(Ctx::Text);
    assert!(w.handle(
        Input::Key(
            Key::Letter('f'),
            Mods {
                alt: true,
                ..Mods::default()
            }
        ),
        &Fixed
    ));
    assert_eq!(w.r6.bs.as_ref().map(|b| b.page), Some(BsPage::Home));
}

#[test]
fn alt_shift_shortcuts_insert_fields_and_open_reference_forms() {
    use crate::doc_forms::DocFormKind;
    let mods = Mods {
        alt: true,
        shift: true,
        ctrl: false,
    };
    for (letter, instr) in [('d', "DATE"), ('p', "PAGE"), ('t', "TIME")] {
        let mut w = window(Ctx::Text);
        assert!(w.handle(Input::Key(Key::Letter(letter), mods), &Fixed));
        let bytes = w.view.save_docx().expect("save");
        let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
        let doc = &pkg.part("/word/document.xml").expect("document").data;
        let xml = String::from_utf8_lossy(doc);
        assert!(
            xml.contains("w:fldSimple") && xml.contains(&format!("w:instr=\" {instr} \"")),
            "{instr}: {xml}"
        );
    }
    for (letter, kind) in [
        ('i', DocFormKind::MarkCitation),
        ('x', DocFormKind::MarkEntry),
    ] {
        let mut w = window(Ctx::Text);
        assert!(w.handle(Input::Key(Key::Letter(letter), mods), &Fixed));
        assert_eq!(w.r3_form_kind(), Some(kind));
    }
}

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

/// A fresh window for a shortcut's sample.
pub(crate) fn sample(ctx: char) -> super::super::DocWindow {
    RICH.with(|r| r.set(ctx == 'T'));
    let mut w = match ctx {
        'B' => window(Ctx::Table),
        'S' => window(Ctx::Shape),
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

/// Every documented shortcut with what it did in a fresh window.
pub(crate) fn shortcut_table() -> String {
    let mut out = String::from("keys\tsample\twhat\teffect\n");
    for (spec, ctx, what) in SHORTCUTS {
        let mut w = sample(*ctx);
        let before = painted(&mut w);
        let (k, m) = parse(spec);
        let ret = w.handle(Input::Key(k, m), &Fixed);
        let eff = effect(&mut w, &before, ret);
        let _ = writeln!(out, "{spec}\t{ctx}\t{what}\t{eff}");
    }
    out
}

/// `BO_KEYS25=<file>` writes the shortcut table.
#[test]
#[ignore = "writes the shortcut table (BO_KEYS25=<file>)"]
fn shortcut_inventory() {
    let Ok(path) = std::env::var("BO_KEYS25") else {
        return;
    };
    std::fs::write(path, shortcut_table()).expect("write");
}
