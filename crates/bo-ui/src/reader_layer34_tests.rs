//! Round 34: every kind of menu, list, palette and dialog over a page full of check boxes, in
//! both PDF windows: no click, right click, double click or wheel reaches the page.
use super::super::ReaderWindow;
use crate::reader_tests::{Fixed, Rec};
use crate::{EditorWindow, Input};
use bo_pdfread::PdfDocument;

/// Three pages; the first one is covered with check boxes, edge to edge.
fn boxes() -> PdfDocument {
    let kids: Vec<String> = (6..86).map(|i| format!("{i} 0 R")).collect();
    let kids = kids.join(" ");
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{kids}] >> >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{kids}] >>"),
    ];
    for _ in 0..2 {
        objs.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_owned());
    }
    for i in 0..80 {
        let (x, y) = (f64::from(i % 8) * 76.5, f64::from(i / 8) * 79.2);
        objs.push(format!(
            "<< /Subtype /Widget /Rect [{x} {y} {} {}] /P 3 0 R /FT /Btn /T (b{i}) /AS /Off \
             /AP << /N << /Yes 3 0 R /Off 3 0 R >> >> >>",
            x + 76.5,
            y + 79.2
        ));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let (n, at) = (objs.len() + 1, out.len());
    out.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").as_bytes(),
    );
    PdfDocument::open(out, bo_pdfread::standard_fonts()).expect("pdf")
}

/// One of the two windows.
trait Win {
    fn new34(width: f32) -> Self;
    fn send(&mut self, input: Input);
    fn draw(&mut self);
    fn r(&self) -> &ReaderWindow;
    fn over(&self) -> bool;
}

fn size(width: f32) -> Input {
    let height = 1100.0;
    Input::Resize { width, height }
}

impl Win for ReaderWindow {
    fn new34(width: f32) -> Self {
        let mut w = ReaderWindow::new("en-US");
        w.handle(Input::Scale(1.25), &Fixed);
        w.handle(size(width), &Fixed);
        w.open(boxes(), "boxes.pdf", None);
        w
    }
    fn send(&mut self, input: Input) {
        self.handle(input, &Fixed);
    }
    fn draw(&mut self) {
        self.paint(&mut Rec::default());
    }
    fn r(&self) -> &ReaderWindow {
        self
    }
    fn over(&self) -> bool {
        self.over34()
    }
}

impl Win for EditorWindow {
    fn new34(width: f32) -> Self {
        let mut w = EditorWindow::new("en-US");
        w.handle(Input::Scale(1.25), &Fixed);
        w.handle(size(width), &Fixed);
        w.open(boxes(), "boxes.pdf", None);
        w
    }
    fn send(&mut self, input: Input) {
        self.handle(input, &Fixed);
    }
    fn draw(&mut self) {
        self.paint(&mut Rec::default());
    }
    fn r(&self) -> &ReaderWindow {
        &self.r
    }
    fn over(&self) -> bool {
        self.over34()
    }
}

fn press<W: Win>(w: &mut W, (x, y): (f32, f32), count: u8) {
    let shift = false;
    w.send(Input::Press { x, y, count, shift });
    w.send(Input::Release { x, y });
}

fn middle(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// Checked boxes, and where and how large the first page is; `None` when the document is closed.
fn page<W: Win>(w: &W) -> Option<(usize, [f32; 4])> {
    let v = w.r().view()?;
    let on = v.doc().form_fields().iter().filter(|f| f.checked).count();
    Some((on, v.page_rect(0)?))
}

/// Places on the first page: near its corners and in the middle.
fn places<W: Win>(w: &W) -> Vec<(f32, f32)> {
    let (d, p) = (w.r().doc_area(), page(w).expect("page").1);
    let (x0, x1) = (d[0].max(p[0]) + 24.0, (d[0] + d[2]).min(p[0] + p[2]) - 24.0);
    let (y0, y1) = (d[1].max(p[1]) + 24.0, (d[1] + d[3]).min(p[1] + p[3]) - 24.0);
    let mid = (x0.midpoint(x1), y0.midpoint(y1));
    vec![(x0, y1), (x1, y1), (x0, y0), (x1, y0), mid]
}

/// What an open menu, list, palette or dialog must keep from the page; the faults go to `bad`.
/// `live`: a click beside it closes it, and the click after that one fills the field there.
fn keeps<W: Win>(what: &Opener<W>, bad: &mut Vec<String>) {
    let (name, width, live, open) = *what;
    let fresh = || {
        let mut w = W::new34(width);
        w.draw();
        open(&mut w);
        w.draw();
        w
    };
    if !fresh().over() {
        bad.push(format!("{name}: does not open"));
        return;
    }
    let mut lives = false;
    for i in 0..5 {
        let mut w = fresh();
        let (at, before) = (places(&w)[i], page(&w));
        let boxes = |w: &W| page(w).map(|p| p.0);
        // A control under the pointer may close the document.
        let same = |w: &W| boxes(w).is_none_or(|n| Some(n) == before.map(|p| p.0));
        press(&mut w, at, 1);
        let closed = !w.over();
        if !same(&w) {
            bad.push(format!("{name}: click at {at:?}"));
        }
        press(&mut w, at, 2);
        if !same(&w) {
            bad.push(format!("{name}: double click at {at:?}"));
        }
        if closed && !w.over() {
            press(&mut w, at, 1);
            lives |= !same(&w);
        }

        let mut w = fresh();
        let before = page(&w);
        let (x, y) = at;
        w.send(Input::Move { x, y });
        w.send(Input::Wheel(120.0));
        w.send(Input::Zoom(1.0));
        if page(&w) != before || !w.over() {
            bad.push(format!("{name}: wheel at {at:?}"));
        }
        let menu = w.r().menu.as_ref().map(|m| m.0.rect());
        w.send(Input::Context { x, y });
        let after = w.r().menu.as_ref().map(|m| m.0.rect());
        if page(&w) != before || (after.is_some() && after != menu) {
            bad.push(format!("{name}: right click at {at:?}"));
        }
    }
    if lives != live {
        bad.push(format!("{name}: the click after the closing one: {lives}"));
    }
}

type Opener<W> = (&'static str, f32, bool, fn(&mut W));

const WIDE: f32 = 1500.0;

fn right_click<W: Win>(w: &mut W) {
    let (x, y) = places(w)[4];
    w.send(Input::Context { x, y });
}

fn tab_menu<W: Win>(w: &mut W) {
    let (x, y) = middle(w.r().doc_tab_rects9().1[0]);
    w.send(Input::Context { x, y });
}

/// Narrow the window until a group of the ribbon folds, and open that group.
fn folded<W: Win>(w: &mut W) {
    for step in 0..40 {
        w.send(size(700.0 - 10.0 * step as f32));
        let is_group = |id: &str| id.starts_with("fold.") && !id.ends_with(['t', 'v']);
        let group = w.r().controls.iter().find(|c| is_group(c.id)).map(|c| c.r);
        if let Some(r) = group {
            press(w, middle(r), 1);
            return;
        }
    }
}

#[test]
fn nothing_over_the_page_lets_a_click_through_in_the_reader() {
    let all: [Opener<ReaderWindow>; 21] = [
        ("page menu", WIDE, true, right_click),
        ("tab menu", WIDE, true, tab_menu),
        ("pages list", WIDE, true, ReaderWindow::open_page_menu),
        ("zoom list", WIDE, true, |w| w.open_zoom_menu(w.zoom_box)),
        ("file menu", WIDE, true, |w| {
            w.open_file_menu(w.tab_rects[0]);
        }),
        ("folded group", 700.0, true, folded),
        ("search list", WIDE, true, |w| {
            let at = middle(w.search);
            press(w, at, 1);
            w.send(Input::Text("rotate".into()));
        }),
        ("stamps", WIDE, true, ReaderWindow::toggle_palette24),
        ("new stamp", WIDE, false, |w| {
            w.run_command("st24.create", &Fixed);
        }),
        ("preferences", WIDE, false, |w| {
            w.run_command("bs.prefs", &Fixed);
        }),
        ("properties", WIDE, false, |w| {
            w.run_command("file.properties", &Fixed);
        }),
        ("print", WIDE, false, |w| {
            w.open_print(vec!["Printer A".into()], None, &Fixed);
        }),
        ("search and highlight", WIDE, false, |w| {
            w.run_command("comment.searchHighlight", &Fixed);
        }),
        ("signature", WIDE, false, |w| w.open_sig_dialog11(false)),
        ("signatures", WIDE, false, ReaderWindow::open_sigs31),
        ("comment filter", WIDE, false, |w| {
            w.panel_command8("cm.filter", &Fixed);
        }),
        ("web link", WIDE, false, |w| {
            w.confirm_url("https://example.com".into(), &Fixed);
        }),
        ("certify", WIDE, false, |w| {
            w.run_command("sign.certifyInvisible", &Fixed);
        }),
        ("comment text", WIDE, false, |w| {
            w.ask_text(
                super::super::Pending::Note {
                    page: 0,
                    x: 9.0,
                    y: 9.0,
                },
                "pdfReader.commentText",
            );
        }),
        ("word count", WIDE, false, |w| {
            w.run_command("view.wordCount", &Fixed);
        }),
        ("save question", WIDE, false, |w| {
            let at = places(w)[0];
            press(w, at, 1);
            w.close_tab(0);
        }),
    ];
    let mut bad = Vec::new();
    for what in &all {
        keeps(what, &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Choose `tool`, open the Format pane and press its control `cmd`.
fn pane(w: &mut EditorWindow, tool: &str, cmd: &str) {
    w.run(tool, &Fixed);
    let strip = w.r.right_pane_rect();
    if strip[2] < 100.0 {
        press(w, (strip[0] + 8.0, strip[1] + 200.0), 1);
    }
    w.draw();
    if let Some(at) = w.pane.hits.iter().find(|h| h.1 == cmd).map(|h| middle(h.0)) {
        press(w, at, 1);
    }
}

#[test]
fn nothing_over_the_page_lets_a_click_through_in_the_editor() {
    let all: [Opener<EditorWindow>; 21] = [
        ("page menu", WIDE, true, right_click),
        ("tab menu", WIDE, true, tab_menu),
        ("pages list", WIDE, true, |w| w.r.open_page_menu()),
        ("folded group", 700.0, true, folded),
        ("command search", WIDE, true, |w| {
            let b = w.search_box();
            press(w, middle(b), 1);
            w.send(Input::Text("rotate".into()));
        }),
        ("shapes", WIDE, true, |w| {
            w.toggle_shapes11();
            w.s11.grid.get_or_insert([300.0, 170.0, 200.0, 200.0]);
        }),
        ("stamps", WIDE, true, EditorWindow::toggle_palette12),
        // A tool stays on after it, so the next click does not fill the field.
        ("colours", WIDE, false, |w| {
            pane(w, "tool.underline", "fmt.m.color");
        }),
        ("opacity", WIDE, false, |w| {
            pane(w, "tool.underline", "fmt.m.opacity");
        }),
        ("line styles", WIDE, true, |w| {
            w.k18.menu = Some(([900.0, 500.0, 150.0, 140.0], 0));
        }),
        ("more colours", WIDE, false, |w| {
            w.colors17 = Some(crate::editor_colors17::Colors17::new([1, 1, 1]));
        }),
        ("transitions", WIDE, false, EditorWindow::open_transitions),
        ("background", WIDE, false, |w| {
            w.run("org8.add.background", &Fixed);
        }),
        ("save question", WIDE, false, |w| {
            let at = places(w)[0];
            press(w, at, 1);
            w.run("ed.closeTab.0", &Fixed);
        }),
        ("properties", WIDE, false, |w| {
            w.r.run_command("file.properties", &Fixed);
        }),
        ("preferences", WIDE, false, |w| {
            w.r.run_command("bs.prefs", &Fixed);
        }),
        ("print", WIDE, false, |w| {
            w.open_print31(vec!["Printer A".into()], None, &Fixed);
        }),
        ("search and highlight", WIDE, false, |w| {
            w.r.run_command("comment.searchHighlight", &Fixed);
        }),
        ("signature", WIDE, false, |w| w.r.open_sig_dialog11(false)),
        ("certify", WIDE, false, |w| {
            w.r.run_command("sign.certifyInvisible", &Fixed);
        }),
        ("web link", WIDE, false, |w| {
            w.r.confirm_url("https://example.com".into(), &Fixed);
        }),
    ];
    let mut bad = Vec::new();
    for what in &all {
        keeps(what, &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
