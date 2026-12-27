//! Headless tests of the Edit tab tools, spelling, bookmarks, command search, the reader
//! tool hand-off and Optimize in BlueEditor.
use crate::dialog::DialogButton;
use crate::editor_actions::Ask2;
use crate::editor_tests::{window, Fixed, Rec};
use crate::editor_tools::{BoxTool, ToolAsk};
use crate::{Input, Key, Mods};
use bo_pdfread::LinkTarget;

pub(crate) fn drag(w: &mut crate::EditorWindow, page: usize, r: [f32; 4]) {
    let q = w
        .view()
        .and_then(|v| v.doc_rect_to_window(page, r))
        .expect("page");
    w.handle(
        Input::Press {
            x: q[0],
            y: q[1],
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(
        Input::Drag {
            x: q[0] + q[2],
            y: q[1] + q[3],
        },
        &Fixed,
    );
    w.handle(
        Input::Release {
            x: q[0] + q[2],
            y: q[1] + q[3],
        },
        &Fixed,
    );
}

fn answer(w: &mut crate::EditorWindow, values: &[&str]) {
    let Some((_, what)) = w.dialog2.take() else {
        panic!("no dialog");
    };
    let v: Vec<String> = values.iter().map(|s| (*s).to_owned()).collect();
    let Ask2::Tools(t) = what else {
        panic!("not a tools dialog: {what:?}");
    };
    w.tools_answer(t, DialogButton::Ok, &v);
}

fn links(w: &mut crate::EditorWindow, page: usize) -> Vec<bo_pdfread::Link> {
    let v = w.view_mut().expect("view");
    v.doc_mut()
        .render(page, bo_pdfread::RenderOptions::default())
        .expect("renders")
        .links
}

#[test]
fn link_and_shapes() {
    let mut w = window(3);
    w.run("ed.link", &Fixed);
    assert_eq!(w.tools.tool, Some(BoxTool::Link));
    drag(&mut w, 0, [100.0, 100.0, 200.0, 120.0]);
    answer(&mut w, &["bluestar.vn", "1"]);
    let l = links(&mut w, 0);
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(l[0].target, LinkTarget::Uri("http://bluestar.vn".into()));
    assert!((l[0].rect[0] - 100.0).abs() < 1.0 && (l[0].rect[3] - 120.0).abs() < 1.0);
    // Add Shapes: an ellipse path in the page content.
    w.run("ed.shape.ellipse", &Fixed);
    drag(&mut w, 0, [300.0, 250.0, 400.0, 300.0]);
    let objs = w
        .view_mut()
        .expect("v")
        .doc_mut()
        .page_objects(0)
        .expect("objs");
    assert!(objs.iter().any(|o| o.kind == bo_pdfread::ObjectKind::Path));
    // A reader tool on the ribbon turns the box tool off.
    w.run("ed.link", &Fixed);
    assert!(w.tools.tool.is_some());
    w.run("tool.highlight", &Fixed);
    assert!(w.tools.tool.is_none());
}

#[test]
fn reader_comment_tool_hands_off_editor_tools() {
    let mut w = window(1);
    w.run("cm.rect", &Fixed);
    assert!(w.comment.tool.is_some());
    // Pick the reader's highlight by clicking its ribbon button (Comment tab).
    w.show_tab(4, &Fixed);
    let r = w.r.control_rect("tool.highlight").expect("button");
    for i in [
        Input::Press {
            x: r[0] + 5.0,
            y: r[1] + 5.0,
            count: 1,
            shift: false,
        },
        Input::Release {
            x: r[0] + 5.0,
            y: r[1] + 5.0,
        },
    ] {
        w.handle(i, &Fixed);
    }
    assert!(w.comment.tool.is_none(), "the editor's comment tool is off");
}

#[test]
fn web_links_bookmarks_and_articles() {
    let mut w = window(2);
    // The sample pages have no addresses: nothing is created.
    w.run("ed.webLinks.create", &Fixed);
    assert_eq!(links(&mut w, 0).len(), 0);
    // Bookmarks: add two, add a child, rename, move, delete.
    w.run("ed.bookmark", &Fixed);
    answer(&mut w, &["Một"]);
    w.view_mut().expect("v").go_to(1, None);
    w.run("ed.bm.add", &Fixed);
    answer(&mut w, &["Hai"]);
    let titles = |w: &crate::EditorWindow| -> Vec<String> {
        w.view()
            .expect("v")
            .doc()
            .outline()
            .iter()
            .map(|i| i.title.clone())
            .collect()
    };
    assert_eq!(titles(&w), ["Một", "Hai"]);
    assert_eq!(w.r.selected_outline, Some(vec![1]));
    w.run("ed.bm.up", &Fixed);
    assert_eq!(titles(&w), ["Hai", "Một"]);
    w.run("ed.bm.child", &Fixed);
    answer(&mut w, &["Con"]);
    assert_eq!(
        w.view().expect("v").doc().outline()[0].children[0].title,
        "Con"
    );
    w.run("ed.bm.rename", &Fixed);
    answer(&mut w, &["Hai (sửa)"]);
    assert_eq!(titles(&w), ["Hai (sửa)", "Một"]);
    w.run("ed.bm.delete", &Fixed);
    assert_eq!(titles(&w), ["Một"]);
    // Article: two boxes, Enter, title.
    w.run("ed.articleBox", &Fixed);
    assert_eq!(w.tools.tool, Some(BoxTool::Article));
    w.view_mut().expect("v").go_to(0, None);
    drag(&mut w, 0, [200.0, 150.0, 400.0, 300.0]);
    drag(&mut w, 0, [200.0, 320.0, 400.0, 450.0]);
    assert_eq!(w.tools.beads.len(), 2);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    answer(&mut w, &["Bài viết"]);
    let found = w.view().expect("v").doc().articles();
    assert_eq!(
        (found[0].title.as_str(), found[0].beads.len()),
        ("Bài viết", 2)
    );
}

#[test]
fn spelling_finds_and_changes_words() {
    let mut w = window(1);
    // The sample page says "Page 1": write a misspelt word.
    let v = w.view_mut().expect("v");
    v.doc_mut()
        .add_text(0, [72.0, 300.0], "Thiss sentense", 12.0, [0, 0, 0])
        .expect("text");
    w.run("ed.spell", &Fixed);
    let words: Vec<String> = w.tools.spell.iter().map(|m| m.word.clone()).collect();
    assert_eq!(words, ["Thiss", "sentense"]);
    let Some((d, Ask2::Tools(ToolAsk::Spell))) = w.dialog2.take() else {
        panic!("no spelling dialog");
    };
    assert_eq!(d.values()[0], "Thiss");
    // Change the first to "This", ignore the second.
    w.tools_answer(
        ToolAsk::Spell,
        DialogButton::Ok,
        &["Thiss".into(), "This".into()],
    );
    let Some((_, Ask2::Tools(ToolAsk::Spell))) = w.dialog2.take() else {
        panic!("no second word");
    };
    w.tools_answer(
        ToolAsk::Spell,
        DialogButton::FindNext,
        &["sentense".into(), "sentence".into()],
    );
    assert!(w.dialog2.is_none());
    let objs = w
        .view_mut()
        .expect("v")
        .doc_mut()
        .page_objects(0)
        .expect("o");
    let text: String = bo_pdfread::text_blocks(&objs)
        .iter()
        .map(|b| b.text.clone())
        .collect::<Vec<_>>()
        .join("|");
    assert!(text.contains("This sentense"), "{text}");
}

#[test]
fn command_search_runs_a_command() {
    let mut w = window(1);
    let b = w.search_box();
    w.handle(
        Input::Press {
            x: b[0] + 10.0,
            y: b[1] + 5.0,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    assert!(w.tools.search_on);
    w.handle(Input::Text("cross".into()), &Fixed);
    let m = w.matches();
    assert_eq!(m.first().map(|x| x.0), Some("ed.crossRef"), "{m:?}");
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert_eq!(w.tools.tool, Some(BoxTool::CrossRef));
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(
        rec.texts.iter().any(|t| t == "Commands…"),
        "{:?}",
        rec.texts
    );
}

#[test]
fn recognize_fields_and_new_field_kinds() {
    let mut w = window(1);
    let v = w.view_mut().expect("v");
    v.doc_mut()
        .add_text(0, [72.0, 300.0], "Name: ________________", 12.0, [0, 0, 0])
        .expect("text");
    w.run("form.recognize", &Fixed);
    let fields = w.view().expect("v").doc().form_fields();
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert_eq!(fields[0].name, "Name");
    for (i, (cmd, ft)) in [
        ("fd.signature", "/FT /Sig"),
        ("fd.barcode", "Barcode1"),
        ("fd.image", "buttonImportIcon"),
    ]
    .into_iter()
    .enumerate()
    {
        w.run(cmd, &Fixed);
        assert!(w.design.tool.is_some(), "{cmd} on");
        // Round 11: a press on a field selects it, so each new field goes elsewhere.
        let y = 150.0 + 80.0 * i as f32;
        drag(&mut w, 0, [300.0, y, 450.0, y + 50.0]);
        let Some((d, what)) = w.dialog2.take() else {
            panic!("no properties dialog for {cmd}");
        };
        w.answer2(what, &d.values());
        let saved = w.view_mut().expect("v").doc_mut().save().expect("saves");
        let saved = String::from_utf8_lossy(&saved).replace(' ', "");
        assert!(saved.contains(&ft.replace(' ', "")), "{cmd}");
        w.run(cmd, &Fixed);
    }
    assert_eq!(w.view().expect("v").doc().form_fields().len(), 4);
}

#[test]
fn optimize_saves_a_smaller_copy() {
    let mut w = window(2);
    w.run("file.optimize", &Fixed);
    // Round 9: the reference's PDF Optimizer (Compress Images panel, 150 ppi above 225).
    let mut rec = Rec::default();
    w.paint(&mut rec);
    for t in [
        "PDF Optimizer",
        "Compress Images",
        "Color/Grayscale Images:",
        "Clean Up",
    ] {
        assert!(rec.texts.iter().any(|x| x == t), "{t}: {:?}", rec.texts);
    }
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    let saves: Vec<_> = w
        .take_requests()
        .into_iter()
        .filter(|r| matches!(r, crate::ReaderRequest::SaveBytes { .. }))
        .collect();
    assert_eq!(saves.len(), 1);
}

#[test]
fn file_page_like_the_reference() {
    let mut w = window(2);
    let file = w.r.tab_boxes()[0];
    let click = |w: &mut crate::EditorWindow, x: f32, y: f32| {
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
    };
    click(&mut w, file[0] + 4.0, file[1] + 4.0);
    assert!(w.bs.open && w.r.backstage_open);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    for t in [
        "Properties",
        "PDF Optimizer",
        "Recent Documents",
        "Computer",
    ] {
        assert!(rec.texts.iter().any(|x| x == t), "{t}: {:?}", rec.texts);
    }
    // Properties of the document.
    let r =
        w.bs.hits
            .iter()
            .find(|h| h.1 == "bs.properties")
            .map(|h| h.0)
            .expect("item");
    click(&mut w, r[0] + 5.0, r[1] + 5.0);
    assert_eq!(w.bs.page, "bs.properties");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    for t in ["Description", "Initial View", "Pages", "2", "add a title"] {
        assert!(rec.texts.iter().any(|x| x == t), "{t}: {:?}", rec.texts);
    }
    // Save As shows its folders; Browse asks the host (a command of the reader window).
    w.backstage_command("bs.saveAs");
    w.paint(&mut Rec::default());
    let r =
        w.bs.hits
            .iter()
            .find(|h| h.1 == "file.saveAs")
            .map(|h| h.0)
            .expect("item");
    click(&mut w, r[0] + 5.0, r[1] + 5.0);
    assert!(!w.bs.open);
    assert!(w
        .take_requests()
        .iter()
        .any(|r| matches!(r, crate::ReaderRequest::SaveAs)));
    click(&mut w, file[0] + 4.0, file[1] + 4.0);
    assert!(w.bs.open);
    // Another tab closes the page.
    let home = w.r.tab_boxes()[1];
    click(&mut w, home[0] + 4.0, home[1] + 4.0);
    assert!(!w.bs.open && !w.r.backstage_open);
}

/// A store that notes full draws and band draws.
#[derive(Default)]
pub(crate) struct BandStore {
    full: usize,
    bands: Vec<[u32; 4]>,
}

impl crate::PdfStore for BandStore {
    fn update(
        &mut self,
        _: usize,
        _: &bo_render::PageList,
        _: &bo_text::FontManager,
        _: &std::collections::HashMap<String, std::sync::Arc<bo_pdfread::Image>>,
        _: f32,
    ) -> Result<(), String> {
        self.full += 1;
        Ok(())
    }

    fn update_band(
        &mut self,
        _: usize,
        _: &bo_render::PageList,
        _: &bo_text::FontManager,
        _: &std::collections::HashMap<String, std::sync::Arc<bo_pdfread::Image>>,
        _: f32,
        band: [u32; 4],
    ) -> Result<(), String> {
        self.bands.push(band);
        Ok(())
    }

    fn remove(&mut self, _: usize) {}
}

#[test]
fn typing_draws_only_the_paragraph_band() {
    let mut w = window(1);
    let mut store = BandStore::default();
    while w.prepare(&mut store) {}
    w.run("ed.editText", &Fixed);
    while w.prepare(&mut store) {}
    let (x, y) = {
        let v = w.view_mut().expect("view");
        let objs = v.doc_mut().page_objects(0).expect("objects");
        let line = bo_pdfread::text_lines(&objs)
            .into_iter()
            .next()
            .expect("line");
        let r = v.doc_rect_to_window(0, line.bbox).expect("on screen");
        (r[0] + 3.0, r[1] + r[3] / 2.0)
    };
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
    // The session starts with one full draw (the paragraph is taken out of the content).
    w.handle(Input::Text("x".into()), &Fixed);
    while w.prepare(&mut store) {}
    let full = store.full;
    for t in ["y", "z"] {
        w.handle(Input::Text(t.into()), &Fixed);
        while w.prepare(&mut store) {}
    }
    assert_eq!(store.full, full, "no full page draw while typing");
    let b = *store.bands.last().expect("a band");
    let page_h = w.view().map(|v| v.page_size(0).1 * v.scale()).expect("v");
    assert!((b[3] as f32) < page_h / 4.0, "{b:?} of {page_h}");
}

#[test]
fn whiteout_crop_and_comment_summary() {
    let mut w = window(2);
    w.run("prot.whiteout", &Fixed);
    assert_eq!(w.tools.tool, Some(BoxTool::Whiteout));
    drag(&mut w, 0, [100.0, 100.0, 200.0, 150.0]);
    let objs = w
        .view_mut()
        .expect("v")
        .doc_mut()
        .page_objects(0)
        .expect("o");
    assert!(objs.iter().any(|o| o.kind == bo_pdfread::ObjectKind::Path));
    // Round 9: Set Page Dimensions as the reference's (margins in the chosen unit, range);
    // the Crop Pages tool opens it on a click (a drawn box fills the margins in).
    w.run("org.crop", &Fixed);
    drag(&mut w, 0, [100.0, 100.0, 101.0, 101.0]);
    {
        use crate::editor_form8::Val;
        let f = &mut w.form8.last_mut().expect("Set Page Dimensions").0;
        for s in ["left", "top", "right", "bottom"] {
            f.set(s, Val::Text("10".into()));
        }
        f.set("units", Val::Pick(2));
        f.set("range", Val::Pick(1));
        f.set("pages", Val::Text("2".into()));
    }
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    let (a, b) = {
        let d = w.view().expect("v").doc();
        (
            d.page_info(0).expect("p").width,
            d.page_info(1).expect("p").width,
        )
    };
    assert!(
        (a - 612.0).abs() < 0.1 && (b - (612.0 - 20.0 * 72.0 / 25.4)).abs() < 0.1,
        "{a} {b}"
    );
    w.run("org.crop", &Fixed);
    w.run("cm.rect", &Fixed);
    drag(&mut w, 0, [300.0, 300.0, 400.0, 350.0]);
    let text = w.comment_summary();
    assert!(text.contains("Page 1"), "{text}");
    w.run("cm.summary", &Fixed);
    assert!(w
        .take_requests()
        .iter()
        .any(|r| matches!(r, crate::ReaderRequest::SaveBytes { name, .. } if name.ends_with("-comments.txt"))));
    // The View tab is the reference's (Read Mode, Night Mode, Word Count…).
    w.show_tab(5, &Fixed);
    for id in [
        "view.readMode",
        "view.night",
        "view.wordCount",
        "view.autoScroll",
    ] {
        assert!(w.r.control_rect(id).is_some(), "{id}");
    }
}

#[test]
fn revert_and_preferences() {
    let mut w = window(2);
    w.run("org.rotateRight", &Fixed);
    assert!(w.view().expect("v").doc().modified());
    w.revert();
    assert!(!w.view().expect("v").doc().modified());
    w.ask_preferences();
    answer(&mut w, &["Kiểm thử", "Fit Width", "Single", "in"]);
    assert_eq!(w.prefs.author, "Kiểm thử");
    assert_eq!(w.prefs.units, "in");
    assert_eq!(w.view().expect("v").layout(), crate::Layout::Single);
    w.run("cm.rect", &Fixed);
    drag(&mut w, 0, [300.0, 300.0, 400.0, 350.0]);
    let a = w.view().expect("v").doc().annotations();
    assert_eq!(a.last().map(|a| a.author.as_str()), Some("Kiểm thử"));
}

/// CPU cost per keystroke typing into a paragraph of a real PDF (`BO_TYPING_PDF`): the
/// editor's input handling, the page's preparation (band draw into a recording store) and
/// the window paint into a recorder. `cargo test --release -p bo-ui typing_cost_split --
/// --ignored --nocapture`.
#[test]
#[ignore = "timing"]
fn typing_cost_split() {
    let Ok(path) = std::env::var("BO_TYPING_PDF") else {
        return;
    };
    let bytes = std::fs::read(path).expect("pdf");
    let doc = bo_pdfread::PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = crate::editor_window::EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1536.0,
            height: 1054.0,
        },
        &Fixed,
    );
    w.open(doc, "type.pdf", None);
    let mut store = BandStore::default();
    while w.prepare(&mut store) {}
    w.run("ed.editText", &Fixed);
    while w.prepare(&mut store) {}
    let (x, y) = {
        let v = w.view_mut().expect("view");
        let objs = v.doc_mut().page_objects(0).expect("objects");
        let b = bo_pdfread::text_blocks(&objs)
            .into_iter()
            .find(|b| b.lines > 2)
            .expect("paragraph");
        let r = v.doc_rect_to_window(0, b.bbox).expect("on screen");
        (r[0] + 30.0, r[1] + 6.0)
    };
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
    let (mut h, mut pr, mut pa) = (Vec::new(), Vec::new(), Vec::new());
    for c in "nhanh hon nua di, go thu them mot doan dai hon".chars() {
        let t = std::time::Instant::now();
        w.handle(Input::Text(c.to_string()), &Fixed);
        h.push(t.elapsed().as_secs_f64() * 1e3);
        let t = std::time::Instant::now();
        while w.prepare(&mut store) {}
        pr.push(t.elapsed().as_secs_f64() * 1e3);
        let t = std::time::Instant::now();
        w.paint(&mut Rec::default());
        pa.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let q = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() * 95 / 100])
    };
    eprintln!(
        "handle {:?} prepare {:?} paint {:?} (p50, p95 ms; full draws {})",
        q(&mut h),
        q(&mut pr),
        q(&mut pa),
        store.full
    );
}

#[test]
fn file_page_kinds_and_arrow_keys() {
    let mut w = window(2);
    w.open_backstage();
    w.backstage_command("bs.export");
    w.paint(&mut Rec::default());
    let has = |w: &crate::EditorWindow, cmd: &str| w.bs.hits.iter().any(|h| h.1 == cmd);
    // The tile saves as the chosen kind.
    assert!(has(&w, "conv.imageJpeg") && !has(&w, "conv9.tiff"));
    w.backstage_command("f27.pick2");
    w.paint(&mut Rec::default());
    assert!(has(&w, "conv9.jpeg2000"));
    w.backstage_command("f27.pick3");
    w.paint(&mut Rec::default());
    assert!(has(&w, "conv9.tiff"));
    w.backstage_command("f27.sub1");
    w.paint(&mut Rec::default());
    assert!(has(&w, "conv.word"));
    let down = Input::Key(crate::Key::Down, crate::Mods::default());
    w.handle(down.clone(), &Fixed);
    assert_eq!(w.bs.page, "bs.index");
    w.handle(down.clone(), &Fixed);
    assert_eq!(w.bs.page, "bs.share");
    w.backstage_command("bs.create");
    w.paint(&mut Rec::default());
    assert!(has(&w, "conv.blank"));
    w.backstage_command("bs.saveIn.D:\\somewhere");
    assert!(!w.bs.open);
    assert!(w
        .r
        .take_requests()
        .iter()
        .any(|r| matches!(r, crate::ReaderRequest::SaveAsIn(d) if *d == *std::path::Path::new(r"D:\somewhere"))));
}

#[test]
fn the_find_box_has_its_buttons_and_marks_one_place() {
    let mut w = window(3);
    w.handle(
        Input::Key(
            Key::Letter('f'),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
        ),
        &Fixed,
    );
    w.handle(Input::Text("Page".into()), &Fixed);
    let b = w.r.box_buttons38().expect("buttons");
    let press = |w: &mut crate::EditorWindow, i: usize| {
        let r: [f32; 4] = b[i];
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    };
    let at = |w: &crate::EditorWindow| w.view().and_then(crate::ReaderView::current_hit);
    press(&mut w, 1);
    for _ in 0..20 {
        w.handle(Input::Tick, &Fixed);
    }
    assert_eq!(at(&w), Some(0));
    press(&mut w, 1);
    assert_eq!(at(&w), Some(1));
    press(&mut w, 0);
    assert_eq!(at(&w), Some(0));
    // The place it is at is selected; the others are marked on request, which is kept.
    assert!(w.view().is_some_and(|v| v.selection().is_some()));
    assert_eq!(
        (w.r.hit_colour15(true), w.r.hit_colour15(false)),
        (None, None)
    );
    w.run("find19.all", &Fixed);
    assert_eq!(w.r.hit_colour15(false), Some(crate::reader_view::HIT));
    assert!(w
        .take_requests()
        .iter()
        .any(|r| matches!(r, crate::ReaderRequest::SavePreferences(t) if t.contains("findAll=1"))));
    press(&mut w, 2);
    assert!(at(&w).is_none() && w.r.box_buttons38().is_none());
}
