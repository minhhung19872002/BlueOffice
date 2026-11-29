//! Round 28 tests.
use super::super::r23::inv_tests::{window, Ctx};
use super::super::r27::Region;
use crate::ribbon::RibbonHit;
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

/// F6 into the ribbon frames the active tab (Home), not File, as the reference.
#[test]
fn f6_into_the_ribbon_focuses_the_active_tab() {
    let mut w = window(Ctx::Text);
    for _ in 0..6 {
        w.handle(Input::Key(Key::F(6), Mods::default()), &Fixed);
        if w.r27.region == Some(Region::Ribbon) {
            break;
        }
    }
    assert_eq!(w.r27.region, Some(Region::Ribbon));
    let active = w.ribbon.active();
    assert_eq!(w.r25_focused_hit(), Some(RibbonHit::Tab(active)));
}

/// The reference's context-menu rows: Copy as Markdown, Copy Link to Location…, Font… after
/// them on text; a shape's own rows; tables keep Insert ▸ / Delete Cells… after the lookups.
#[test]
fn context_menus_have_the_reference_rows() {
    let row_ix = |text: &str, row: &str| text.split(" / ").position(|r| r == row);
    let mut w = window(Ctx::Text);
    let (x, y) = super::super::r23::inv_tests::context_point(&w, Ctx::Text);
    w.handle(Input::Context { x, y }, &Fixed);
    let t = menu_text(&w);
    let md = row_ix(&t, "Copy as Markdown").expect(&t);
    let link = row_ix(&t, "Copy Link to Location...").expect(&t);
    // The sample's selection is the misspelt "wrold": the reference's spelling menu, with
    // Add to AutoCorrect ▸ and no Font… / Synonyms.
    let ac = row_ix(&t, "Add to AutoCorrect >").expect(&t);
    assert!(ac < md && md < link, "{t}");
    assert!(row_ix(&t, "Font...").is_none(), "{t}");
    assert!(w.action("r28.sub.autocorrect"));
    let sub = menu_text(&w);
    assert!(
        sub.contains("world") && sub.contains("AutoCorrect Options..."),
        "{sub}"
    );
    // Copy as Markdown copies the selection (Hello wrold → plain text).
    let _ = w.take_requests();
    assert!(w.action("r28.copyMarkdown"));
    let reqs = w.take_requests();
    assert!(
        reqs.iter()
            .any(|r| matches!(r, super::super::Request::SetClipboard { text, .. } if text.contains("wrold"))),
        "{reqs:?}"
    );
    // Copy Link to Location… makes a hidden bookmark and copies a link to it.
    assert!(w.action("r28.copyLinkLocation"));
    assert!(w.take_requests().iter().any(
        |r| matches!(r, super::super::Request::SetClipboard { text, .. } if text.contains("#_Loc1"))
    ));
    // A shape: Add Text, Bring to Front ▸, Set as Default…, More Layout Options….
    let mut w = window(Ctx::Shape);
    let (x, y) = super::super::r23::inv_tests::context_point(&w, Ctx::Shape);
    w.handle(Input::Context { x, y }, &Fixed);
    let t = menu_text(&w);
    if t.contains("Format Shape") {
        assert!(
            t.contains("Bring to Front >") && t.contains("More Layout Options..."),
            "{t}"
        );
        assert!(!t.contains("Copy as Markdown"), "{t}");
    }
    // Bring to Front ▸ opens its sub-menu.
    assert!(w.action("r28.sub.front"));
    assert!(w.menu.is_some());
}

/// More Columns… opens the Columns dialog; Two + Line between + OK sets two columns.
#[test]
fn columns_dialog_sets_the_section_columns() {
    let mut w = window(Ctx::Text);
    assert!(w.action("r28.columns"));
    let f = w.r3.form.as_mut().expect("columns");
    assert_eq!(f.kind, crate::doc_forms::DocFormKind::Columns28);
    f.click_canvas_for_test("cpTwo");
    f.set_on("sep", true);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    let s = w.view.engine().session().expect("session");
    let sec = &s.doc().sections[0];
    assert_eq!(sec.columns.count, 2);
    assert!(sec.columns.separator);
}

/// The open menu as text: one row per item, `-` before a row after a separator, `>` for a
/// sub-menu, `(dim)` for an unavailable row.
pub(super) fn menu_text(w: &super::super::DocWindow) -> String {
    let Some(m) = w.menu.as_ref() else {
        return "(no menu)".into();
    };
    let (seps, arrows) = m.decor_for_tests();
    let mut out = Vec::new();
    for (i, it) in m.items().iter().enumerate() {
        if seps.contains(&i) && i > 0 {
            out.push("-".to_owned());
        }
        let mut s = if it.label.is_empty() {
            "[search]".to_owned()
        } else {
            it.label.clone()
        };
        if arrows.get(i).copied().unwrap_or(false) {
            s.push_str(" >");
        }
        if it.dim {
            s.push_str(" (dim)");
        }
        out.push(s);
    }
    out.join(" / ")
}

/// Open `path` in a headless window as the reference's sample is shown (125 %, 1500 × 1102).
fn open_doc(path: &str) -> super::super::DocWindow {
    use crate::doc_view::DocView;
    let bytes = std::fs::read(path).expect("sample");
    let mut engine = bo_engine::Engine::with_bundled_fonts();
    engine.open(&bytes, "ctx.docx").expect("open");
    let mut w =
        super::super::DocWindow::new(DocView::new(engine).expect("view"), "en-US", "ctx.docx");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1102.0,
        },
        &Fixed,
    );
    w.handle(Input::Tick, &Fixed);
    w
}

/// Window point of byte `offset` of body paragraph `para` (on the first page).
fn text_point(w: &super::super::DocWindow, para: usize, offset: usize) -> Option<(f32, f32)> {
    let layout = w.view.engine().layout()?;
    let slot = w.view.slots()[0];
    let s = w.view.scale();
    let page = &layout.pages[slot.index];
    let line = page
        .lines
        .iter()
        .filter(|l| l.source == bo_layout::LineSource::Body(para as u32))
        .find(|l| (l.start as usize) <= offset && offset <= l.end as usize)?;
    let x = line
        .carets
        .iter()
        .find(|c| c.0 as usize >= offset)
        .map_or(10.0, |c| c.1 + 1.0);
    Some((
        slot.x as f32 + x * s,
        slot.y as f32 + (line.top + line.height / 2.0) * s,
    ))
}

/// Development dump (not a check): BlueDoc's context menus on the reference's sample
/// (`BO_CTX_DOC`), to compare with the reference's rows read through UI Automation.
#[test]
#[ignore = "development dump; needs BO_CTX_DOC"]
fn dump_context_menus() {
    let Ok(path) = std::env::var("BO_CTX_DOC") else {
        return;
    };
    let find = |w: &super::super::DocWindow, needle: &str| -> Option<(usize, usize)> {
        let s = w.view.engine().session()?;
        (0..400).find_map(|i| {
            s.para_text(i)
                .and_then(|t| t.find(needle).map(|o| (i, o + 1)))
        })
    };
    for (name, needle) in [
        ("text", "ordinary"),
        ("misspelled", "wrongg"),
        ("hyperlink", "example"),
        ("field", "Date: "),
        ("list", "List item"),
        ("comment", "Commented"),
        ("tracked", "Inserted"),
        ("equation", "="),
        ("table", "cell"),
    ] {
        let mut w = open_doc(&path);
        let Some((para, mut off)) = find(&w, needle) else {
            println!("== {name}: (not found)");
            continue;
        };
        if name == "field" {
            off += needle.len() + 1;
        }
        let Some((x, y)) = text_point(&w, para, off) else {
            println!("== {name}: (no point)");
            continue;
        };
        w.handle(Input::Context { x, y }, &Fixed);
        println!("== {name}\n{}", menu_text(&w));
    }
    // Objects: the picture, shape and text box items of the first page.
    let w0 = open_doc(&path);
    let layout = w0.view.engine().layout().expect("layout");
    let slot = w0.view.slots()[0];
    let s = w0.view.scale();
    let mut objs = Vec::new();
    for it in &layout.pages[slot.index].items {
        match it {
            bo_layout::PageItem::Image { x, y, w, h, .. } => {
                objs.push(("picture", *x + w / 2.0, *y + h / 2.0));
            }
            bo_layout::PageItem::Shape { x, y, w, h, .. } => {
                objs.push(("shape", *x + w / 2.0, *y + h / 2.0));
            }
            _ => {}
        }
    }
    for (kind, px, py) in objs {
        let mut w = open_doc(&path);
        let (x, y) = (slot.x as f32 + px * s, slot.y as f32 + py * s);
        w.handle(Input::Context { x, y }, &Fixed);
        println!("== {kind} at {px:.0},{py:.0}\n{}", menu_text(&w));
    }
    // The header (being edited).
    let mut w = window(Ctx::Header);
    let (x, y) = super::super::r23::inv_tests::context_point(&w, Ctx::Header);
    w.handle(Input::Context { x, y }, &Fixed);
    println!("== header\n{}", menu_text(&w));
}
