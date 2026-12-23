//! Tests of `editor_check18`: Form, From Web Page, Preflight and the Accessibility tab.
use crate::editor_check18::{moved_to, web_address, Dlg18};
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::Val;
use crate::editor_tests::Fixed;
use crate::{EditorWindow, Input, ReaderRequest};
use bo_pdfread::{standard_fonts, PdfDocument};
use std::io::{Read as _, Write as _};

fn open(html: &str) -> EditorWindow {
    let pdf = crate::editor_conv9b::html_to_pdf(html.as_bytes(), false, true).expect("pdf");
    let mut w = EditorWindow::new("en-US");
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1000.0,
        },
        &Fixed,
    );
    let doc = PdfDocument::open(pdf, standard_fonts()).expect("opens");
    w.open(doc, "page.pdf", None);
    w
}

fn dialog(w: &EditorWindow) -> Option<Dlg18> {
    match w.form8.last() {
        Some((_, FormWhat::C18(d))) => Some(*d),
        _ => None,
    }
}

/// All rows of the open dialog's table, joined.
fn rows(w: &EditorWindow) -> Vec<String> {
    let (f, _) = w.form8.last().expect("dialog");
    let t = f.ctls.iter().find_map(|c| match c {
        crate::editor_form8::Ctl::Table { rows, .. } => Some(rows),
        _ => None,
    });
    t.expect("table").iter().map(|r| r.join(" | ")).collect()
}

const HTML: &str = "<html><head><title>T</title></head><body><h1>First words</h1>\
                    <p>Second words</p></body></html>";

#[test]
fn only_web_addresses_are_fetched() {
    let ok = |s: &str| web_address(s);
    assert_eq!(
        ok("example.com/a").as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(ok(" http://h/x ").as_deref(), Some("http://h/x"));
    assert_eq!(
        ok("localhost:8080").as_deref(),
        Some("https://localhost:8080")
    );
    for bad in [
        "",
        "file:///c:/x.html",
        "javascript:alert(1)",
        "ftp://a.b/c",
        "a b.com",
        "https://",
        "https://user:pw@host/",
        r"\\server\share",
        "word",
    ] {
        assert_eq!(ok(bad), None, "{bad}");
    }
}

#[test]
fn a_relative_redirect_is_shown_in_full() {
    let from = "http://h:81/a/b.html?q#f";
    for (to, full) in [
        ("https://other.example/x", "https://other.example/x"),
        ("//other.example/x", "http://other.example/x"),
        ("/c", "http://h:81/c"),
        ("c?d", "http://h:81/a/c?d"),
        ("?d", "http://h:81/a/b.html?d"),
    ] {
        assert_eq!(moved_to(from, to), full);
    }
    assert_eq!(moved_to("https://h", "c"), "https://h/c");
}

/// A server that answers `answers` one connection each and returns the request lines.
fn server(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
    let at = format!("http://{}/dir/page.html", l.local_addr().expect("address"));
    let t = std::thread::spawn(move || {
        let mut asked = Vec::new();
        for a in answers {
            let (mut s, _) = l.accept().expect("connection");
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).expect("request");
            let text = String::from_utf8_lossy(&buf[..n]).into_owned();
            asked.push(text.lines().next().unwrap_or("").to_owned());
            s.write_all(a.as_bytes()).expect("answer");
        }
        asked
    });
    (at, t)
}

fn answer(w: &mut EditorWindow) {
    for _ in 0..500 {
        if w.tick18() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("no answer");
}

#[test]
fn a_web_page_becomes_a_pdf_from_one_request() {
    let body = "<html><body><h1>Hello page</h1><img src=\"/other.png\">\
                <script>document.title='x'</script><p>Text</p></body></html>";
    let (at, t) = server(vec![format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )]);
    let mut w = open(HTML);
    w.run("conv.web", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Web));
    let (f, _) = w.form8.last_mut().expect("dialog");
    f.set("url", Val::Text(at));
    let (f, _) = w.form8.pop().expect("dialog");
    w.c18_ok(&f, Dlg18::Web);
    answer(&mut w);
    assert_eq!(
        t.join().expect("server"),
        ["GET /dir/page.html HTTP/1.1"],
        "the picture was not asked for"
    );
    let made = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::OpenDocument { name, bytes } => Some((name, bytes)),
        _ => None,
    });
    let (name, bytes) = made.expect("a new PDF");
    assert_eq!(name, "page.pdf");
    let mut d = PdfDocument::open(bytes, standard_fonts()).expect("opens");
    let p = d.render(0, bo_pdfread::RenderOptions::default());
    let text: String = p.expect("page").chars.iter().map(|c| &*c.text).collect();
    assert!(
        text.contains("Hello page") && !text.contains("title"),
        "{text}"
    );
}

#[test]
fn a_moved_page_is_not_followed() {
    let (at, t) = server(vec![
        "HTTP/1.1 302 Found\r\nLocation: http://elsewhere.test/\r\nContent-Length: 0\r\n\
         Connection: close\r\n\r\n"
            .into(),
    ]);
    let mut w = open(HTML);
    let mut f = crate::editor_form8::Form::new(String::new(), (1.0, 1.0), Vec::new());
    f.set("url", Val::Text(at));
    w.c18_ok(&f, Dlg18::Web);
    answer(&mut w);
    assert_eq!(t.join().expect("server").len(), 1);
    assert_eq!(dialog(&w), Some(Dlg18::Message));
    w.form8.pop();
    let (f, _) = w.form8.last().expect("the address again");
    assert_eq!(f.text("url"), "http://elsewhere.test/");
}

#[test]
fn preflight_lists_what_it_found_and_saves_a_report() {
    let mut w = open(HTML);
    w.run("conv.preflight", &Fixed);
    assert_eq!(rows(&w), Vec::<String>::new());
    // The plain analysis names facts without judging them.
    assert!(w.c18_button("analyze18"));
    let r = rows(&w);
    assert!(
        r.contains(&"Information | Fonts not embedded | None".to_owned()),
        "{r:?}"
    );
    assert!(r.contains(&"Information | Tagged PDF | Yes".to_owned()));
    w.form8
        .last_mut()
        .expect("dialog")
        .0
        .set("profile", Val::Pick(2));
    assert!(w.c18_button("analyze18"));
    let r = rows(&w);
    assert!(
        r.iter()
            .any(|r| r.starts_with("Passed | All fonts are embedded")),
        "{r:?}"
    );
    assert!(r
        .iter()
        .any(|r| r.starts_with("Failed | The file names its PDF/A part")));
    assert!(w.c18_button("save18"));
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SaveBytes { name, bytes } => Some((name, bytes)),
        _ => None,
    });
    let (name, bytes) = saved.expect("report");
    assert_eq!(name, format!("{}-preflight.html", w.doc_stem()));
    let text = String::from_utf8(bytes).expect("text");
    assert!(text.contains("not a certificate"));
}

#[test]
fn full_check_reading_order_and_alternate_text() {
    let mut w = open(HTML);
    assert!(!w.c18_reported());
    w.run("acc.check", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Access));
    assert!(w.c18_reported());
    let r = rows(&w);
    assert!(
        r.contains(&"Passed | The document is tagged | ".to_owned()),
        "{r:?}"
    );
    assert!(r
        .iter()
        .any(|r| r.starts_with("Check by hand | Colours have")));
    // One category only.
    w.form8
        .last_mut()
        .expect("dialog")
        .0
        .set("cat", Val::Pick(5));
    w.c18_after_input();
    assert_eq!(rows(&w).len(), 3);
    w.form8.clear();
    w.run("acc.order", &Fixed);
    let r = rows(&w);
    let at = |s: &str| r.iter().position(|r| r.contains(s)).expect("listed");
    assert!(at("First words") < at("Second words"), "{r:?}");
    w.form8.clear();
    // No figures here: a message says so.
    w.run("acc.alt", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Message));
}

#[test]
fn a_form_is_made_of_a_file() {
    let mut w = open(HTML);
    let html = b"<html><body><p>Name: ______________________</p></body></html>";
    w.form_picked18(std::path::Path::new("C:/x/ask.html"), html);
    let made = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::OpenDocument { name, bytes } => Some((name, bytes)),
        _ => None,
    });
    let (name, bytes) = made.expect("a PDF");
    assert_eq!(name, "ask.pdf");
    let d = PdfDocument::open(bytes, standard_fonts()).expect("opens");
    assert_eq!(d.form_fields().len(), 1);
}

#[test]
fn typed_text_is_measured_like_it_is_drawn() {
    // 14 px interface text is drawn at 15 px; the drawn address ends at 210 px.
    let w = crate::editor_form8::typed_w("http://localhost:8765/page.html", 14.0);
    assert!((w - 209.7).abs() < 0.5, "{w}");
}
