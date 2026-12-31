//! CORE-FMT-003 through the engines: HTML / MHTML save and open (BlueDoc), HTML
//! tables and XML Spreadsheet 2003 (BlueSheet), Flat OPC for the three apps.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::edit::Command;
use bo_engine::slide_edit::SlideCommand;
use bo_engine::{Engine, SheetEngine};
use bo_model::sheet::CellValue;
use bo_opc::{Limits, Package};
use std::path::PathBuf;

fn corpus(rel: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// An XML part without its declaration and surrounding white space.
fn xml_body(data: &[u8]) -> String {
    let s = String::from_utf8_lossy(data);
    let s = s.trim_start_matches('\u{feff}').trim();
    match s.strip_prefix("<?xml") {
        Some(rest) => rest[rest.find("?>").unwrap() + 2..].trim().to_owned(),
        None => s.to_owned(),
    }
}

/// Flat OPC is lossless at part level: the same parts with the same content types;
/// binary parts byte for byte, XML parts up to the XML declaration.
fn assert_same_parts(zip: &[u8], flat: &[u8]) {
    assert!(bo_opc::flat::is_flat_opc(flat));
    let a = Package::read(zip, &Limits::default()).unwrap();
    let b = Package::read(flat, &Limits::default()).unwrap();
    let (cta, ctb) = (a.content_types().unwrap(), b.content_types().unwrap());
    let names = |p: &Package| {
        let mut v: Vec<String> = p
            .parts()
            .iter()
            .map(|x| x.name.clone())
            .filter(|n| n != "/[Content_Types].xml")
            .collect();
        v.sort();
        v
    };
    assert_eq!(names(&a), names(&b));
    for part in a
        .parts()
        .iter()
        .filter(|p| p.name != "/[Content_Types].xml")
    {
        let other = b.part(&part.name).unwrap();
        assert_eq!(cta.get(&part.name), ctb.get(&part.name), "{}", part.name);
        let ty = cta.get(&part.name).unwrap_or("");
        if ty.ends_with("xml") && xml_body(&part.data).starts_with('<') {
            assert_eq!(xml_body(&other.data), xml_body(&part.data), "{}", part.name);
        } else {
            assert_eq!(other.data, part.data, "{}", part.name);
        }
    }
}

#[test]
fn document_saves_and_opens_as_html_and_mhtml() {
    let docx = corpus("doc/phase1-sample.docx");
    let mut e = Engine::with_bundled_fonts();
    let info = e.open(&docx, "Mẫu.docx").unwrap();
    let text = e.document().unwrap().plain_text();
    let tables = |e: &Engine| {
        e.document().unwrap().sections[0]
            .blocks
            .iter()
            .filter(|b| matches!(b, bo_model::Block::Table(_)))
            .count()
    };
    for format in ["html", "mht"] {
        let bytes = e.export_as(format).unwrap();
        // Exporting changes nothing in the open document.
        assert_eq!(e.info().unwrap().page_count, info.page_count);
        let mut back = Engine::with_bundled_fonts();
        let opened = back.open(&bytes, &format!("Mẫu.{format}")).unwrap();
        assert_eq!(opened.name, "Mẫu.docx", "saved as a new .docx");
        assert!(opened.page_count >= 1);
        assert_eq!(
            words(&back.document().unwrap().plain_text()),
            words(&text),
            "{format}"
        );
        assert_eq!(tables(&back), tables(&e), "{format}");
        assert!(back.page_json(0).is_ok());
        // …and saves as a package again.
        let saved = back.save_docx().unwrap();
        assert_eq!(
            words(&bo_docx::read_docx(&saved).unwrap().plain_text()),
            words(&text)
        );
        if let Ok(dir) = std::env::var("BO_WEB_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                PathBuf::from(dir).join(format!("from-{format}.docx")),
                saved,
            )
            .unwrap();
        }
    }
    // Detected by content even under a text name.
    let html = e.export_as("html").unwrap();
    let mut by_content = Engine::with_bundled_fonts();
    by_content.open(&html, "page.txt").unwrap();
    assert_eq!(
        words(&by_content.document().unwrap().plain_text()),
        words(&text)
    );
}

#[test]
fn export_file_command_returns_base64_and_keeps_the_document() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("doc/phase1-sample.docx"), "a.docx").unwrap();
    let cmd = |json: &str| serde_json::from_str::<Command>(json).unwrap();
    let r = e
        .command(cmd(r#"{"cmd":"exportFile","format":"html"}"#))
        .unwrap();
    assert!(!r.modified);
    let html = base64::engine::general_purpose::STANDARD
        .decode(r.file.unwrap())
        .unwrap();
    assert!(html.starts_with(b"<!DOCTYPE html>"));
    let r = e
        .command(cmd(r#"{"cmd":"exportFile","format":"mht"}"#))
        .unwrap();
    let mht = base64::engine::general_purpose::STANDARD
        .decode(r.file.unwrap())
        .unwrap();
    assert!(bo_html::is_mht(&mht));
    let r = e
        .command(cmd(r#"{"cmd":"exportFile","format":"xml"}"#))
        .unwrap();
    let flat = base64::engine::general_purpose::STANDARD
        .decode(r.file.unwrap())
        .unwrap();
    assert_same_parts(&e.save_docx().unwrap(), &flat);
    let r = e
        .command(cmd(r#"{"cmd":"exportFile","format":"rtf"}"#))
        .unwrap();
    assert!(r.file.is_none() && r.error.is_some());
    // The serialised result carries the file under `file`.
    let json = serde_json::to_string(
        &e.command(cmd(r#"{"cmd":"exportFile","format":"html"}"#))
            .unwrap(),
    )
    .unwrap();
    assert!(json.contains("\"file\":\""));
}

#[test]
fn html_with_pictures_scripts_and_styles_opens_in_the_engine() {
    // A real PNG so the page renders.
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 8, 4);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[0x80; 8 * 4 * 3]).unwrap();
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let html = format!(
        "<html><head><meta charset=\"utf-8\"><style>h1{{color:#C00000}}</style>\
         <script>alert('x')</script></head><body><h1>Tiêu đề</h1>\
         <p>Ảnh: <img src=\"data:image/png;base64,{b64}\" width=\"80\" height=\"40\" onerror=\"evil()\"></p>\
         <ul><li>một<li>hai</ul><table border=1><tr><td>a<td>b</table></body></html>"
    );
    let mut e = Engine::with_bundled_fonts();
    let info = e.open(html.as_bytes(), "trang.htm").unwrap();
    assert_eq!(info.name, "trang.docx");
    let doc = e.document().unwrap();
    assert_eq!(doc.media.len(), 1);
    assert_eq!(
        doc.media.values().next().unwrap().as_slice(),
        png.as_slice()
    );
    assert!(!doc.plain_text().contains("alert"));
    assert!(e.page_json(0).unwrap().contains("Image") || e.page_json(0).unwrap().contains("image"));
    let saved = e.save_docx().unwrap();
    let pkg = Package::read(&saved, &Limits::default()).unwrap();
    assert!(pkg
        .parts()
        .iter()
        .any(|p| p.name.starts_with("/word/media/")));
    assert!(!pkg
        .parts()
        .iter()
        .any(|p| String::from_utf8_lossy(&p.data).contains("evil()")));
    if let Ok(dir) = std::env::var("BO_WEB_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join("from-foreign-html.docx"), saved).unwrap();
    }
}

#[test]
fn flat_opc_round_trips_for_documents_workbooks_and_presentations() {
    // BlueDoc.
    let mut e = Engine::with_bundled_fonts();
    let info = e.open(&corpus("doc/phase1-sample.docx"), "a.docx").unwrap();
    let flat = e.export_as("xml").unwrap();
    assert_same_parts(&e.save_docx().unwrap(), &flat);
    let mut back = Engine::with_bundled_fonts();
    let opened = back.open(&flat, "a.xml").unwrap();
    assert_eq!(opened.name, "a.docx");
    assert_eq!(opened.page_count, info.page_count);
    assert_eq!(
        back.document().unwrap().plain_text(),
        e.document().unwrap().plain_text()
    );
    // Opening and exporting again gives the same file.
    assert_eq!(back.export_as("xml").unwrap(), flat);

    // BlueSlide.
    let deck_path = std::fs::read_dir(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/slide"),
    )
    .unwrap()
    .filter_map(|e| e.ok().map(|e| e.path()))
    .filter(|p| p.extension().is_some_and(|x| x == "pptx"))
    .min()
    .unwrap();
    let pptx = std::fs::read(&deck_path).unwrap();
    let mut d = Engine::with_bundled_fonts();
    let info = d.open(&pptx, "deck.pptx").unwrap();
    let r = d
        .slide_command(
            serde_json::from_str::<SlideCommand>(r#"{"cmd":"exportFile","format":"xml"}"#).unwrap(),
        )
        .unwrap();
    let flat = base64::engine::general_purpose::STANDARD
        .decode(r.file.unwrap())
        .unwrap();
    assert_same_parts(&d.save_pptx().unwrap(), &flat);
    let mut back = Engine::with_bundled_fonts();
    let opened = back.open(&flat, "deck.xml").unwrap();
    assert_eq!(opened.name, "deck.pptx");
    assert_eq!(opened.page_count, info.page_count);
    assert_eq!(back.slide_count(), d.slide_count());
    // The original file as Flat OPC, without going through the writer.
    assert_same_parts(&pptx, &bo_opc::flat::zip_to_flat(&pptx).unwrap());

    // BlueSheet.
    let xlsx = corpus("sheet/cf-1.xlsx");
    let mut s = SheetEngine::new();
    s.open(&xlsx, "book.xlsx").unwrap();
    let flat = s.save("xml", 0).unwrap();
    assert_same_parts(&s.save("xlsx", 0).unwrap(), &flat);
    let mut back = SheetEngine::new();
    back.open(&flat, "book.xml").unwrap();
    let (a, b) = (s.workbook().unwrap(), back.workbook().unwrap());
    assert_eq!(a.sheets.len(), b.sheets.len());
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        assert_eq!(x.name, y.name);
        assert_eq!(x.cells.len(), y.cells.len());
        for (k, c) in &x.cells {
            assert_eq!(c.value, y.cells[k].value, "{} {k:?}", x.name);
        }
    }
    assert_same_parts(&xlsx, &bo_opc::flat::zip_to_flat(&xlsx).unwrap());
    // A password does not apply to Flat OPC: the file stays readable.
    s.set_save_password(Some("bí mật"));
    assert!(bo_opc::flat::is_flat_opc(&s.save("xml", 0).unwrap()));
}

#[test]
fn workbook_opens_excel_xml_2003_and_html_tables() {
    let mut s = SheetEngine::new();
    let info = s
        .open(&corpus("sheet/xml2003-1-budget.xml"), "budget.xml")
        .unwrap();
    assert_eq!(
        info.sheets
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        ["Ngân sách", "Tham_so", "Ẩn"]
    );
    // Formulas converted from R1C1 calculate.
    let total = s.cell(0, 4, 1).unwrap();
    assert_eq!(total.input, "=SUM(B2:B4)");
    assert_eq!(
        s.workbook().unwrap().sheets[0].cell_a1("B5").unwrap().value,
        CellValue::Number(165_000_000.0)
    );
    assert_eq!(s.cell(0, 1, 3).unwrap().display, "98,75%");
    // The named range resolves across sheets: D8 = Thue_suat * B5.
    assert_eq!(
        s.workbook().unwrap().sheets[0].cell_a1("D8").unwrap().value,
        CellValue::Number(16_500_000.0)
    );
    let xlsx = s.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WEB_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join("from-xml2003.xlsx"), &xlsx).unwrap();
    }

    // Save every sheet as HTML tables, open them again.
    let html = s.save("html", 0).unwrap();
    let text = String::from_utf8(html.clone()).unwrap();
    assert!(text.contains("<caption>Ngân sách</caption>"));
    assert!(text.contains(">98,75%</td>"), "{text}");
    let mut back = SheetEngine::new();
    let info = back.open(&html, "budget.html").unwrap();
    assert_eq!(info.sheets.len(), 3);
    let wb = back.workbook().unwrap();
    assert_eq!(
        wb.sheets[0].cell_a1("B2").unwrap().value,
        CellValue::Number(120_000_000.0)
    );
    assert_eq!(
        wb.sheets[0].cell_a1("A2").unwrap().value,
        CellValue::Text("Lương & thưởng".into())
    );
    assert_eq!(
        wb.sheets[0]
            .cell_a1("B5")
            .unwrap()
            .formula
            .as_ref()
            .unwrap()
            .text,
        "SUM(B2:B4)"
    );
    assert_eq!(wb.sheets[0].merges.len(), 1);
    let from_html = back.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WEB_OUT") {
        std::fs::write(PathBuf::from(dir).join("from-html-tables.xlsx"), &from_html).unwrap();
    }
    // The same tables as a single-file web page (MHTML), opened again.
    let mht = s.save("mht", 0).unwrap();
    assert!(bo_html::is_mht(&mht));
    assert!(mht.is_ascii(), "quoted-printable keeps the file 7-bit");
    let mut from_mht = SheetEngine::new();
    let info = from_mht.open(&mht, "budget.mht").unwrap();
    assert_eq!(
        info.sheets
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        ["Ngân sách", "Tham_so", "Ẩn"]
    );
    let wb = from_mht.workbook().unwrap();
    assert_eq!(
        wb.sheets[0].cell_a1("A2").unwrap().value,
        CellValue::Text("Lương & thưởng".into())
    );
    assert_eq!(
        wb.sheets[0].cell_a1("B2").unwrap().value,
        CellValue::Number(120_000_000.0)
    );
    assert_eq!(
        wb.sheets[0]
            .cell_a1("B5")
            .unwrap()
            .formula
            .as_ref()
            .unwrap()
            .text,
        "SUM(B2:B4)"
    );
    assert_eq!(wb.sheets[0].merges.len(), 1);
    // One sheet only.
    let one = s.save("html-sheet", 1).unwrap();
    let mut single = SheetEngine::new();
    assert_eq!(single.open(&one, "one.html").unwrap().sheets.len(), 1);
    assert!(s.save("html-sheet", 99).is_err());

    // A foreign page with a table.
    let mut f = SheetEngine::new();
    f.open(
        "<html><body><table><tr><th>Mặt hàng</th><th>SL</th></tr><tr><td>Bút</td><td>12</td></tr></table></body></html>".as_bytes(),
        "bang.htm",
    )
    .unwrap();
    let ws = &f.workbook().unwrap().sheets[0];
    assert_eq!(
        ws.cell_a1("A1").unwrap().value,
        CellValue::Text("Mặt hàng".into())
    );
    assert_eq!(ws.cell_a1("B2").unwrap().value, CellValue::Number(12.0));
    // The document engine does not take a workbook.
    let mut e = Engine::with_bundled_fonts();
    assert!(e
        .open(&corpus("sheet/xml2003-1-budget.xml"), "budget.xml")
        .is_err());
}

#[test]
fn smartart_and_charts_export_to_odp_as_shapes_and_pictures() {
    // SmartArt: the shapes of its drawing, with their text.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-smartart-process.pptx"), "s.pptx")
        .unwrap();
    let deck = bo_odf::read_odp_deck(&e.export_odp().unwrap()).unwrap();
    let texts: Vec<String> = deck.slides[0]
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .flat_map(|p| &p.runs)
        .map(|r| r.text.clone())
        .collect();
    for t in ["Tiếp nhận", "Thẩm định", "Trả kết quả"] {
        assert!(texts.iter().any(|x| x == t), "{t}: {texts:?}");
    }
    // They stay together, under the name of the SmartArt.
    let parts: Vec<_> = (deck.slides[0].shapes.iter())
        .filter(|s| !s.group.is_empty())
        .collect();
    assert!(parts.len() > 2);
    assert!(parts.iter().all(|s| s.group == parts[0].group));
    assert_ne!(parts[0].group_looks[0].name, "");
    // A chart: a picture of the frame's size (export_odp draws it; export_as leaves it out).
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-charts-column.pptx"), "c.pptx")
        .unwrap();
    let with = bo_odf::read_odp_deck(&e.export_odp().unwrap()).unwrap();
    let without = bo_odf::read_odp_deck(&e.export_as("odp").unwrap()).unwrap();
    let pics = |d: &bo_odf::OdpDeck| {
        d.slides[0]
            .shapes
            .iter()
            .filter(|s| s.image.is_some())
            .count()
    };
    assert_eq!(pics(&with), pics(&without) + 1);
    let chart = with.slides[0]
        .shapes
        .iter()
        .find(|s| s.image.is_some())
        .unwrap();
    assert!(chart.cx > 0 && chart.cy > 0);
    assert_eq!(&chart.image.as_ref().unwrap().0[..4], b"\x89PNG");
}

#[test]
fn charts_of_a_deck_stay_charts_in_odp() {
    let charts = |e: &Engine| -> Vec<(bo_model::sheet::Chart, [u32; 6])> {
        let mut fonts = bo_text::FontManager::new();
        let flat = bo_pptx::flatten_with(e.presentation().unwrap(), &mut fonts);
        let shapes = flat.slides.into_iter().flat_map(|s| s.shapes);
        shapes.filter_map(|s| s.chart.map(|c| *c)).collect()
    };
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-charts-column.pptx"), "c.pptx")
        .unwrap();
    let want = charts(&e);
    assert_ne!(want.len(), 0);
    let odp = e.export_odp().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "c.odp").unwrap();
    let got = charts(&back);
    assert_eq!(got.len(), want.len());
    for ((a, accents), (b, _)) in want.iter().zip(&got) {
        assert_ne!(accents[0], accents[1]);
        assert_eq!(a.title, b.title);
        let values = |c: &bo_model::sheet::Chart| -> Vec<Vec<Option<f64>>> {
            let series = c.plots.iter().flat_map(|p| &p.series);
            series.map(|s| s.values.clone()).collect()
        };
        assert_eq!(values(a), values(b));
    }
}

#[test]
fn gradients_export_to_odp_and_open_again() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-theme-colormap.pptx"), "g.pptx")
        .unwrap();
    let odp = e.export_odp().unwrap();
    let deck = bo_odf::read_odp_deck(&odp).unwrap();
    let g = deck.slides[0].background_gradient.as_ref().unwrap();
    assert_eq!(g.style, "linear");
    assert_ne!(g.start, g.end);
    // Reopened, the background is a gradient again.
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "g.odp").unwrap();
    let pres = back.presentation().unwrap();
    assert!(
        matches!(
            &pres.slides[0].data.background,
            Some(bo_model::slide::Background::Props {
                fill: bo_model::slide::Fill::Gradient(_),
                ..
            })
        ),
        "{:?}",
        pres.slides[0].data.background
    );
}

#[test]
fn free_outlines_connectors_and_flips_export_to_odp() {
    // A freeform keeps its outline as an enhanced path, a connector stays one between its shapes.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-shapes-lines.pptx"), "l.pptx")
        .unwrap();
    let odp = e.export_odp().unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&odp)).unwrap();
    let xml = std::io::read_to_string(zip.by_name("content.xml").unwrap()).unwrap();
    let shape = xml.split("draw:name=\"Freeform 42\"").nth(1).unwrap();
    let shape = shape.split("</draw:custom-shape>").next().unwrap();
    assert!(shape.contains("draw:enhanced-path=\"M "), "{shape}");
    let elbow = (xml.split("<draw:connector ").skip(1))
        .find(|c| c.contains("draw:name=\"Elbow Connector 39\""))
        .and_then(|c| c.split('>').next())
        .unwrap();
    // source: the .odp of the reference application: from the right of one to the left of the other.
    for part in [
        "draw:type=\"standard\"",
        "draw:start-glue-point=\"1\"",
        "draw:end-glue-point=\"3\"",
    ] {
        assert!(elbow.contains(part), "{part}: {elbow}");
    }
    // Opened again, the freeform is a custom geometry, the connector the preset it was.
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "l.odp").unwrap();
    let geometry = |e: &Engine, name: &str| {
        let shapes = &e.presentation().unwrap().slides[0].data.shapes;
        let props = shapes.iter().find_map(|n| match n {
            bo_model::slide::ShapeNode::Shape(s) if s.nv.name == name => Some(&s.props),
            bo_model::slide::ShapeNode::Connector(c) if c.nv.name == name => Some(&c.props),
            _ => None,
        });
        props.unwrap().geometry.clone().unwrap()
    };
    assert!(matches!(
        geometry(&back, "Freeform 42"),
        bo_model::slide::Geometry::Custom(_)
    ));
    let elbow = geometry(&e, "Elbow Connector 39");
    assert!(matches!(elbow, bo_model::slide::Geometry::Preset { .. }));
    assert_eq!(geometry(&back, "Elbow Connector 39"), elbow);
    // It holds on to the same sites of the same shapes.
    let held = |e: &Engine| {
        let shapes = &e.presentation().unwrap().slides[0].data.shapes;
        let of = |id: u32| {
            let mut all = shapes.iter().filter_map(bo_model::slide::ShapeNode::nv);
            all.find(|n| n.id == id).map(|n| n.name.clone())
        };
        let c = shapes.iter().find_map(|n| match n {
            bo_model::slide::ShapeNode::Connector(c) if c.nv.name == "Elbow Connector 39" => {
                Some(c)
            }
            _ => None,
        });
        [0, 1].map(|end| {
            let (id, site) = bo_engine::slide_edit::connect::cxn_ref(c.unwrap(), end).unwrap();
            (of(id), site)
        })
    };
    assert_eq!(held(&back), held(&e));
    // A flipped shape in a group stays flipped.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-shapes-groups.pptx"), "g.pptx")
        .unwrap();
    let deck = bo_odf::read_odp_deck(&e.export_odp().unwrap()).unwrap();
    assert!(deck.slides[0].shapes.iter().any(|s| s.flip_h));
}

/// (class, effect, direction, trigger, delay, duration) of every main-sequence entrance and exit.
fn entrances_and_exits(e: &Engine) -> Vec<String> {
    use bo_model::slide::AnimClass;
    let pres = e.presentation().unwrap();
    pres.slides
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            s.timing
                .iter()
                .flat_map(|t| &t.animations)
                .filter(|a| {
                    a.trigger_shape.is_none()
                        && matches!(a.class, AnimClass::Entrance | AnimClass::Exit)
                })
                .map(move |a| {
                    format!(
                        "{i}: {:?} {:?} {:?} {:?} {} {}",
                        a.class, a.effect, a.direction, a.trigger, a.delay_ms, a.dur_ms
                    )
                })
        })
        .collect()
}

#[test]
fn entrance_and_exit_effects_export_to_odp_and_open_again() {
    for name in ["slide-edit-animations-all", "slide-anim-fly-wipe"] {
        let mut e = Engine::with_bundled_fonts();
        e.open(&corpus(&format!("slide/{name}.pptx")), "a.pptx")
            .unwrap();
        let want = entrances_and_exits(&e);
        assert!(!want.is_empty(), "{name}");
        let odp = e.export_odp().unwrap();
        let mut back = Engine::with_bundled_fonts();
        back.open(&odp, "a.odp").unwrap();
        assert_eq!(entrances_and_exits(&back), want, "{name}");
    }
    // A fly-in from the bottom also keeps its x (`#ppt_x` → `#ppt_x`).
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-anim-fly-wipe.pptx"), "f.pptx")
        .unwrap();
    assert!(entrances_and_exits(&e)[0].contains("FlyIn Some(\"b\")"));
}

/// (class, effect, trigger, delay, duration) of every main-sequence emphasis effect and motion
/// path; a path by its motion.
fn emphasis_and_paths(e: &Engine) -> Vec<String> {
    use bo_model::slide::AnimClass;
    let pres = e.presentation().unwrap();
    pres.slides
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            s.timing
                .iter()
                .flat_map(|t| &t.animations)
                .filter(|a| {
                    a.trigger_shape.is_none()
                        && matches!(a.class, AnimClass::Emphasis | AnimClass::Path)
                })
                .map(move |a| {
                    let what = match a.class {
                        AnimClass::Path => a
                            .source
                            .as_ref()
                            .and_then(bo_pptx::anim::motion_path)
                            .unwrap_or_default()
                            .trim_end_matches(['E', ' '])
                            .to_owned(),
                        _ => format!("{:?}", a.effect),
                    };
                    format!(
                        "{i}: {:?} {what} {:?} {} {}",
                        a.class, a.trigger, a.delay_ms, a.dur_ms
                    )
                })
        })
        .collect()
}

#[test]
fn emphasis_effects_and_motion_paths_export_to_odp_and_open_again() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-edit-animations-all.pptx"), "a.pptx")
        .unwrap();
    let want = emphasis_and_paths(&e);
    assert!(want.iter().any(|w| w.contains("Emphasis")));
    assert!(want.iter().any(|w| w.contains("Path")));
    let odp = e.export_odp().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "a.odp").unwrap();
    assert_eq!(emphasis_and_paths(&back), want);
}

#[test]
fn video_and_audio_clips_export_to_odp_and_open_again() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-edit-media.pptx"), "m.pptx")
        .unwrap();
    let odp = e.export_odp().unwrap();
    let deck = bo_odf::read_odp_deck(&odp).unwrap();
    let clips: Vec<bool> = deck
        .slides
        .iter()
        .flat_map(|s| &s.shapes)
        .filter_map(|s| s.media.as_ref().map(|m| m.video))
        .collect();
    assert!(clips.contains(&true) && clips.contains(&false), "{clips:?}");
    // Opened again, the pictures play their clips from the package.
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "m.odp").unwrap();
    let pres = back.presentation().unwrap();
    let media: Vec<_> = (0..pres.slides.len())
        .flat_map(|i| bo_engine::slide_edit::media::media_out(pres, i))
        .collect();
    assert_eq!(media.len(), clips.len());
    assert!(media.iter().all(|m| m.part.is_some()));
    assert!(media.iter().any(|m| m.kind == "video"));
}

/// A deck of two slides: a link in a text box and one in a table cell, a group with a turned
/// shape and a group inside, an effect on that group; the second slide is hidden.
fn linked_and_grouped_deck() -> Vec<u8> {
    use bo_model::slide::{AnimClass, AnimEffect, AnimOptions, AnimTrigger, Animation};
    use bo_pptx::build::{
        build_pptx, AnimSpec, CellSpec, DeckSpec, Paint, ParaSpec, RowSpec, RunSpec, ShapeSpec,
        SlideSpec, TableSpec,
    };
    let text = |parts: &[(&str, Option<&str>)]| {
        vec![ParaSpec {
            runs: parts
                .iter()
                .map(|(t, l)| RunSpec {
                    text: (*t).into(),
                    link: l.map(str::to_owned),
                    ..RunSpec::default()
                })
                .collect(),
            ..ParaSpec::default()
        }]
    };
    let shape = |x: i64, rot: i32, group: &[u32]| ShapeSpec {
        geometry: "rect".into(),
        x,
        y: 2_000_000,
        cx: 1_200_000,
        cy: 600_000,
        rot,
        fill: Some(Paint::Solid("4472C4".into())),
        group: group.to_vec(),
        ..ShapeSpec::default()
    };
    let link = Some("https://example.com/?a=1&b=2");
    let slide = SlideSpec {
        shapes: vec![
            ShapeSpec {
                text: text(&[
                    ("See ", None),
                    ("the page", link),
                    (".", None),
                    ("two", Some("#2")),
                ]),
                ..shape(300_000, 0, &[])
            },
            ShapeSpec {
                link: Some("#2".into()),
                ..shape(2_000_000, 0, &[7])
            },
            ShapeSpec {
                link: Some("ppaction://hlinkshowjump?jump=lastslide".into()),
                ..shape(4_000_000, 2_700_000, &[7, 9])
            },
            shape(6_000_000, 0, &[7, 9]),
            ShapeSpec {
                table: Some(TableSpec {
                    columns: vec![2_000_000],
                    rows: vec![RowSpec {
                        height: 400_000,
                        cells: vec![CellSpec {
                            text: text(&[("cell", Some("mailto:a@example.com"))]),
                            ..CellSpec::default()
                        }],
                    }],
                    ..TableSpec::default()
                }),
                ..shape(300_000, 0, &[])
            },
        ],
        animations: vec![AnimSpec {
            shape: 1,
            group: true,
            animation: Animation {
                shape_id: 0,
                class: AnimClass::Entrance,
                effect: AnimEffect::Fade,
                direction: None,
                trigger: AnimTrigger::OnClick,
                delay_ms: 0,
                dur_ms: 500,
                preset_id: None,
                preset_subtype: None,
                repeat: None,
                trigger_shape: None,
                trigger_bookmark: None,
                iterate: None,
                opts: AnimOptions::default(),
                source: None,
            },
            motion_path: None,
            media_call: None,
        }],
        ..SlideSpec::default()
    };
    build_pptx(&DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        slides: vec![
            slide,
            SlideSpec {
                hidden: true,
                ..SlideSpec::default()
            },
        ],
        title: None,
        ..DeckSpec::default()
    })
    .unwrap()
}

/// What the deck of `linked_and_grouped_deck` must hold, whichever file it was opened from.
fn assert_links_groups_and_hidden(e: &Engine, from: &str) {
    use bo_model::slide::ShapeNode;
    let pres = e.presentation().unwrap();
    assert_ne!(pres.slides[0].show, Some(false), "{from}");
    assert_eq!(pres.slides[1].show, Some(false), "{from}");
    let slide = &pres.slides[0];
    let group = slide
        .data
        .shapes
        .iter()
        .find_map(|n| match n {
            ShapeNode::Group(g) => Some(g),
            _ => None,
        })
        .expect(from);
    assert_eq!(group.children.len(), 2, "{from}");
    assert!(
        matches!(&group.children[1], ShapeNode::Group(g) if g.children.len() == 2),
        "{from}"
    );
    // One effect, on the group.
    let targets: Vec<u32> = slide
        .timing
        .iter()
        .flat_map(|t| &t.animations)
        .map(|a| a.shape_id)
        .collect();
    assert_eq!(targets, [group.nv.id], "{from}");
    let flat = bo_pptx::flatten_slide(pres, 0).unwrap();
    // The group's box is the one around its shapes: they stand where they stood.
    let grouped: Vec<_> = flat
        .shapes
        .iter()
        .filter(|s| !s.group.is_empty())
        .map(|s| (s.group.len(), s.rotation, [s.x, s.y, s.cx, s.cy]))
        .collect();
    let want = [
        (1, 0, 2_000_000),
        (2, 2_700_000, 4_000_000),
        (2, 0, 6_000_000),
    ];
    assert_eq!(grouped.len(), want.len(), "{from}");
    for ((depth, rot, b), (d, r, x)) in grouped.iter().zip(want) {
        assert_eq!((*depth, *rot), (d, r), "{from}");
        // The .odp reader keeps whole twips (635 EMU).
        for (got, w) in b.iter().zip([x, 2_000_000, 1_200_000, 600_000]) {
            assert!((got - w).abs() <= 318, "{from}: {b:?}");
        }
    }
    let cells = flat
        .shapes
        .iter()
        .filter_map(|s| s.table.as_ref())
        .flat_map(|t| &t.rows)
        .flat_map(|r| &r.cells)
        .flat_map(|c| &c.paragraphs);
    let links: Vec<_> = flat
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .chain(cells)
        .flat_map(|p| &p.runs)
        .filter_map(|r| Some((r.text.as_str(), r.link.as_deref()?)))
        .collect();
    assert_eq!(
        links,
        [
            ("the page", "https://example.com/?a=1&b=2"),
            ("two", "#2"),
            ("cell", "mailto:a@example.com"),
        ],
        "{from}"
    );
    let clicks: Vec<_> = flat
        .shapes
        .iter()
        .filter_map(|s| Some((s.group.len(), s.link.as_deref()?)))
        .collect();
    assert_eq!(
        clicks,
        [(1, "#2"), (2, "ppaction://hlinkshowjump?jump=lastslide")],
        "{from}"
    );
}

#[test]
fn links_groups_and_hidden_slides_export_to_odp_and_open_again() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&linked_and_grouped_deck(), "a.pptx").unwrap();
    assert_links_groups_and_hidden(&e, "pptx");
    let odp = e.export_odp().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "a.odp").unwrap();
    assert_links_groups_and_hidden(&back, "odp");
    // Saved from there as a .pptx, the same again.
    let mut last = Engine::with_bundled_fonts();
    last.open(&back.save_pptx().unwrap(), "b.pptx").unwrap();
    assert_links_groups_and_hidden(&last, "pptx again");
}

#[test]
fn deck_tables_export_to_odp_and_open_again() {
    // A table with a merged block (gridSpan + rowSpan) and its table style: the .odp table
    // keeps the grid, the spans, the cell colours and the text, and opening it gives a
    // table back with the same merges.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-tables-merge.pptx"), "t.pptx")
        .unwrap();
    let odp = e.export_as("odp").unwrap();
    let deck = bo_odf::read_odp_deck(&odp).unwrap();
    let t = deck.slides[0]
        .shapes
        .iter()
        .find_map(|s| s.table.as_ref())
        .expect("table");
    assert_eq!(t.columns.len(), 3);
    assert_eq!(t.rows.len(), 3);
    assert_eq!(t.rows[0].cells[0].col_span, 2);
    assert!(t.rows[0].cells[1].covered);
    assert_eq!(t.rows[1].cells[0].row_span, 2);
    assert!(t.rows[2].cells[0].covered);
    // Its own colour stays; the style of the deck (no style, no grid) gives none.
    assert!(matches!(t.rows[0].cells[0].fill, bo_odf::Paint::Solid(_)));
    assert!(!matches!(t.rows[0].cells[2].fill, bo_odf::Paint::Solid(_)));
    assert_eq!(t.rows[1].cells[1].paragraphs[0].runs[0].text, "B2");
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "t.odp").unwrap();
    let pres = back.presentation().unwrap();
    let table = pres.slides[0]
        .data
        .shapes
        .iter()
        .find_map(|n| match n {
            bo_model::slide::ShapeNode::Frame(f) => match &f.content {
                bo_model::slide::GraphicContent::Table(t) => Some(t.clone()),
                bo_model::slide::GraphicContent::Other(_) => None,
            },
            _ => None,
        })
        .expect("table after reopening");
    assert_eq!(table.rows[0].cells[0].grid_span, Some(2));
    assert_eq!(table.rows[0].cells[1].h_merge, Some(true));
    assert_eq!(table.rows[1].cells[0].row_span, Some(2));
    assert_eq!(table.rows[2].cells[0].v_merge, Some(true));
}

#[test]
fn decks_export_to_odp_with_their_drawing() {
    // A deck of preset shapes, a picture deck and a text deck: every slide comes back with
    // its shapes in place, its pictures and its text.
    for (name, min_shapes) in [
        ("slide/slide-shapes-presets.pptx", 20),
        ("slide/slide-images-shapes.pptx", 3),
        ("slide/slide-edit-rich.pptx", 2),
    ] {
        let mut e = Engine::with_bundled_fonts();
        e.open(&corpus(name), "deck.pptx").unwrap();
        let odp = e.export_as("odp").unwrap();
        let deck = bo_odf::read_odp_deck(&odp).unwrap();
        let pres = e.presentation().unwrap();
        assert_eq!(deck.slides.len(), pres.slides.len(), "{name}");
        assert_eq!(deck.width, pres.slide_size.cx);
        assert_eq!(deck.height, pres.slide_size.cy);
        assert!(
            deck.slides[0].shapes.len() >= min_shapes,
            "{name}: {}",
            deck.slides[0].shapes.len()
        );
        // Opening the .odp shows the same slides again.
        let mut back = Engine::with_bundled_fonts();
        back.open(&odp, "deck.odp").unwrap();
        assert_eq!(back.presentation().unwrap().slides.len(), pres.slides.len());
    }
    // Pictures keep their bytes; titles keep their text and placeholder class.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-images-shapes.pptx"), "p.pptx")
        .unwrap();
    let deck = bo_odf::read_odp_deck(&e.export_as("odp").unwrap()).unwrap();
    assert!(deck.slides[0].shapes.iter().any(|s| s.image.is_some()));
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-edit-rich.pptx"), "r.pptx")
        .unwrap();
    let deck = bo_odf::read_odp_deck(&e.export_as("odp").unwrap()).unwrap();
    let title = deck.slides[0]
        .shapes
        .iter()
        .find(|s| s.class.as_deref() == Some("title"))
        .unwrap();
    assert_eq!(
        title.paragraphs[0].runs[0].text,
        "Báo cáo kết quả kinh doanh"
    );
    // A numbered list stays numbered, a bulleted one bulleted.
    let numbered: Vec<bool> = deck.slides[2]
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .filter(|p| p.bullet)
        .map(|p| p.numbered)
        .collect();
    assert!(
        !numbered.is_empty() && numbered.iter().all(|n| *n),
        "{numbered:?}"
    );
    assert!(deck.slides[1]
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .any(|p| p.bullet && !p.numbered));
}

#[test]
fn backgrounds_masters_and_layouts_export_to_odp() {
    // slide-theme-colormap: slides with a gradient, a gradient and a pattern of their own.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus("slide/slide-theme-colormap.pptx"), "c.pptx")
        .unwrap();
    let layouts = e.presentation().unwrap().layouts.len();
    let deck = bo_odf::read_odp_deck(&e.export_odp().unwrap()).unwrap();
    let own: Vec<_> = (deck.slides.iter())
        .map(|s| {
            (
                s.background_gradient.is_some(),
                s.background_picture.as_ref().map(|(_, tiled)| *tiled),
            )
        })
        .collect();
    assert_eq!(own, [(true, None), (true, None), (false, Some(true))]);
    let odp = e.export_odp().unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&odp)).unwrap();
    let styles = std::io::read_to_string(zip.by_name("styles.xml").unwrap()).unwrap();
    let pages = |start: &str| styles.matches(&format!(r#"style:name="{start}"#)).count();
    assert!(pages("Master1-Layout") >= 1);
    assert!(styles.matches("-Layout").count() >= layouts);
    let mut back = Engine::new();
    back.open(&odp, "c.odp").unwrap();
    assert_eq!(back.presentation().unwrap().slides.len(), 3);
}
