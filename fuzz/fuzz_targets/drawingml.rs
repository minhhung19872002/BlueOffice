#![no_main]
// DrawingML parts (charts, themes, shapes, text, tables) and SVG pictures: every element of
// the part is read as each kind of object, and its geometry is evaluated.
use bo_drawingml::{chart, dom, evaluate_geometry, picture, props, svg, table, text, theme};

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = svg::parse_svg(data);
    let _ = chart::parse_chart(data, "/fuzz.xml");
    let _ = theme::parse_theme(data, "/fuzz.xml");
    let Ok(root) = dom::parse(data, "/fuzz.xml") else {
        return;
    };
    let mut stack = vec![&root];
    while let Some(el) = stack.pop() {
        stack.extend(el.elements());
        match el.name.as_str() {
            "p:spPr" | "a:spPr" | "wps:spPr" | "xdr:spPr" => {
                let sp = props::parse_sp_pr(el);
                for (w, h) in [(120.0, 80.0), (0.0, 0.0), (1e9, 1.0)] {
                    let _ = evaluate_geometry(sp.geometry.as_ref(), w, h, &mut Vec::new());
                }
            }
            "p:style" | "wps:style" => {
                let _ = props::parse_style(el);
            }
            "p:txBody" | "a:txBody" => {
                let _ = text::parse_text_body(el);
            }
            "a:tbl" => {
                let _ = table::parse_table(el);
            }
            "a:blip" => {
                let children: Vec<_> = el.elements().cloned().collect();
                let _ = picture::read_fx(&children);
            }
            _ => {}
        }
    }
    let _ = dom::canonical(&root);
});
