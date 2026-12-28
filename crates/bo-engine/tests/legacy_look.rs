//! `.xls` and `.xlsb` keep their look: the same workbook saved in the three formats by a
//! desktop spreadsheet gives the same model, property by property.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::SheetEngine;
use bo_model::sheet::{
    Border, CellValue, ChartKind, ColumnFilter, Fill, Font, SheetColor, Stylesheet, TextRun,
    ThemeColors, Workbook,
};
use std::fmt::Write as _;

const NOTHING: [&str; 0] = [];

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

fn opened(name: &str) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.open(&fixture(name), name).unwrap();
    e
}

/// Colours of the palette as RGB, tints without the noise of the file formats.
fn plain(c: &mut SheetColor, theme: Option<&ThemeColors>) {
    if c.indexed.is_some_and(|i| i < 64) {
        let rgb = bo_sheet::color::resolve_color(c, theme).unwrap();
        *c = SheetColor::rgb(&format!("{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2));
    }
    c.tint = c.tint.map(|t| (t * 1000.0).round() / 1000.0);
}

fn font(f: &Font, theme: Option<&ThemeColors>) -> Font {
    let mut f = f.clone();
    if let Some(c) = &mut f.color {
        plain(c, theme);
    }
    // Written by neither the same way: 0 and 1 mean the usual character set.
    f.charset = f.charset.filter(|c| *c > 1);
    f
}

fn fill(f: &Fill, theme: Option<&ThemeColors>) -> Fill {
    let mut f = f.clone();
    match &mut f {
        Fill::Pattern(p) => {
            for c in [&mut p.fg, &mut p.bg].into_iter().flatten() {
                plain(c, theme);
            }
            // The automatic colours.
            p.fg.take_if(|c| c.indexed == Some(64));
            p.bg.take_if(|c| c.indexed == Some(65) || c.indexed == Some(64));
        }
        Fill::Gradient(g) => {
            for (_, c) in &mut g.stops {
                plain(c, theme);
            }
        }
    }
    f
}

fn border(b: &Border, theme: Option<&ThemeColors>) -> String {
    let edge = |e: &bo_model::sheet::BorderEdge| {
        let mut e = e.clone();
        if let Some(c) = &mut e.color {
            plain(c, theme);
        }
        format!("{e:?}")
    };
    format!(
        "{} {} {} {} {} {} {}",
        edge(&b.left),
        edge(&b.right),
        edge(&b.top),
        edge(&b.bottom),
        edge(&b.diagonal),
        b.diagonal_up,
        b.diagonal_down
    )
}

fn style(s: &Stylesheet, at: u32, theme: Option<&ThemeColors>) -> Vec<(&'static str, String)> {
    let xf = &s.cell_xfs[at as usize];
    let named = (s.cell_styles.iter()).find(|n| Some(n.xf_id) == xf.xf_id);
    let code = (s.num_fmts.iter().find(|n| n.id == xf.num_fmt_id))
        .map_or_else(|| format!("#{}", xf.num_fmt_id), |n| n.code.clone());
    vec![
        (
            "font",
            format!("{:?}", font(&s.fonts[xf.font_id as usize], theme)),
        ),
        (
            "fill",
            format!("{:?}", fill(&s.fills[xf.fill_id as usize], theme)),
        ),
        ("border", border(&s.borders[xf.border_id as usize], theme)),
        ("format", code),
        (
            "alignment",
            format!("{:?}", xf.alignment.clone().unwrap_or_default()),
        ),
        (
            "protection",
            format!(
                "{:?}",
                xf.protection.as_ref().map_or((true, false), |p| {
                    (p.locked.unwrap_or(true), p.hidden.unwrap_or(false))
                })
            ),
        ),
        ("apostrophe", xf.quote_prefix.to_string()),
        (
            "style",
            format!("{:?}", named.map(|n| (&n.name, n.builtin_id))),
        ),
    ]
}

/// Every property of the workbook, a line each.
fn listing(wb: &Workbook) -> Vec<String> {
    let theme = wb.theme.as_ref();
    let mut out = vec![format!("theme {theme:?}"), format!("1904 {}", wb.date1904)];
    for n in &wb.defined_names {
        out.push(format!(
            "name {} {:?} {} {}",
            n.name, n.local_sheet, n.hidden, n.formula
        ));
    }
    for ws in &wb.sheets {
        let s = &ws.name;
        let mut add = |what: &str, v: String| out.push(format!("{s} | {what}: {v}"));
        add("state", format!("{:?}", ws.state));
        let mut tab = ws.props.tab_color.clone();
        if let Some(c) = &mut tab {
            plain(c, theme);
        }
        add("tab colour", format!("{tab:?}"));
        let on = |v: Option<bool>| v.unwrap_or(true);
        let p = &ws.props;
        add(
            "outline",
            format!(
                "{} {} {}",
                on(p.summary_below),
                on(p.summary_right),
                p.fit_to_page.unwrap_or(false)
            ),
        );
        let f = &ws.format;
        add(
            "default size",
            format!(
                "{:?} {:?} {} {} {} {}",
                f.default_col_width.map(|w| (w * 100.0).round()),
                f.default_row_height,
                f.custom_height,
                f.zero_height,
                f.outline_level_row,
                f.outline_level_col
            ),
        );
        // A view that says nothing is not kept from an .xlsx.
        let plain = [bo_model::sheet::SheetView::default()];
        let views = if ws.views.is_empty() {
            &plain[..]
        } else {
            &ws.views[..]
        };
        for v in views {
            add(
                "view flags",
                format!("{} {}", v.tab_selected, v.right_to_left),
            );
            add(
                "view lines",
                format!("{} {}", on(v.show_grid_lines), on(v.show_headers)),
            );
            add("zoom", format!("{}", v.zoom_scale.unwrap_or(100)));
            add("corner", format!("{:?}", v.top_left_cell));
            add("pane", format!("{:?}", v.pane));
            for sel in &v.selections {
                let mut sel = sel.clone();
                // A1 is the one meant when nothing is said.
                sel.retain(|a| a.1 != "A1");
                sel.sort();
                if !sel.is_empty() {
                    add("selection", format!("{sel:?}"));
                }
            }
            for a in v.attrs.iter().filter(|a| !a.0.starts_with("zoomScale")) {
                add("view", format!("{a:?}"));
            }
        }
        add("merges", {
            let mut m: Vec<String> = ws.merges.iter().map(ToString::to_string).collect();
            m.sort();
            m.join(" ")
        });
        for h in &ws.hyperlinks {
            add("link", format!("{h:?}"));
        }
        for c in &ws.cols {
            for i in c.min..=c.max.min(c.min + 40) {
                let name = format!("column {i}");
                add(
                    &name,
                    format!(
                        "{:?} {} {} {} {} {}",
                        c.width.map(|w| (w * 100.0).round()),
                        c.hidden,
                        c.custom_width,
                        c.best_fit,
                        c.outline_level,
                        c.collapsed
                    ),
                );
                for (what, v) in style(&wb.styles, c.style.unwrap_or(0), theme) {
                    add(&format!("{name} {what}"), v);
                }
            }
        }
        for (i, r) in &ws.rows {
            let name = format!("row {}", i + 1);
            let r2 = bo_model::sheet::RowInfo {
                style: None,
                attrs: Vec::new(),
                ..r.clone()
            };
            if r2 != bo_model::sheet::RowInfo::default() {
                add(&name, format!("{r2:?}"));
            }
            if let Some(at) = r.style {
                for (what, v) in style(&wb.styles, at, theme) {
                    add(&format!("{name} {what}"), v);
                }
            }
        }
        add("print area", format!("{:?}", ws.print_area));
        add("print titles", format!("{:?}", ws.print_titles));
        let mut page = ws.page_setup.clone();
        // The resolution of the printer, and the settings of its driver.
        page.attrs
            .retain(|a| !matches!(a.0.as_str(), "r:id" | "horizontalDpi" | "verticalDpi"));
        page.attrs.sort();
        page.header_footer_attrs.sort();
        for line in format!("{page:#?}").lines() {
            add("page", line.trim().to_owned());
        }
        for (at, c) in &ws.cells {
            let name = bo_model::sheet::CellRef::new(at.0, at.1).to_string();
            let value = match &c.value {
                CellValue::RichText(runs) => {
                    let mut v = String::new();
                    for TextRun { text, font: f } in runs {
                        let f = f.as_ref().map(|f| font(f, theme));
                        let _ = write!(v, "[{text} {f:?}]");
                    }
                    v
                }
                v => format!("{v:?}"),
            };
            add(&name, value);
            for (what, v) in style(&wb.styles, c.style, theme) {
                add(&format!("{name} {what}"), v);
            }
        }
    }
    out
}

/// A list of ranges in one order.
fn cells(list: &[bo_model::sheet::CellRange]) -> String {
    let mut v: Vec<String> = list.iter().map(ToString::to_string).collect();
    v.sort();
    v.join(" ")
}

/// The conditional formats and rules for typing, a line each property.
fn rules(wb: &Workbook) -> Vec<String> {
    let theme = wb.theme.as_ref();
    let mut out = Vec::new();
    for ws in &wb.sheets {
        for f in &ws.conditional_formats {
            for r in &f.rules {
                // The first cell of the format is the one its formulas are written for.
                let name = format!("{} {} #{}", ws.name, cells(&f.sqref), r.priority);
                let mut add = |what: &str, v: String| out.push(format!("{name} | {what}: {v}"));
                add("kind", format!("{} {:?}", r.kind, r.operator));
                add("stop", r.stop_if_true.to_string());
                add("text", format!("{:?}", r.text));
                add("formulas", format!("{:?}", r.formulas));
                let mut attrs = r.attrs.clone();
                attrs.sort();
                add("more", format!("{attrs:?}"));
                let (mut scale, mut bar) = (r.color_scale.clone(), r.data_bar.clone());
                for c in scale.iter_mut().flat_map(|s| &mut s.colors) {
                    plain(c, theme);
                }
                if let Some(b) = &mut bar {
                    b.x14 = None;
                    if let Some(c) = &mut b.color {
                        plain(c, theme);
                    }
                }
                add("scale", format!("{scale:?}"));
                add("bar", format!("{bar:?}"));
                add("icons", format!("{:?}", r.icon_set));
                let dxf = r.dxf_id.map(|i| &wb.styles.dxfs[i as usize]);
                let Some(d) = dxf else {
                    add("format", "none".into());
                    continue;
                };
                add(
                    "font",
                    format!("{:?}", d.font.as_ref().map(|f| font(f, theme))),
                );
                add(
                    "fill",
                    format!("{:?}", d.fill.as_ref().map(|f| fill(f, theme))),
                );
                add(
                    "border",
                    border(&d.border.clone().unwrap_or_default(), theme),
                );
                add(
                    "number",
                    format!("{:?}", d.num_fmt.as_ref().map(|n| &n.code)),
                );
                add("rest", format!("{:?} {:?}", d.alignment, d.protection));
            }
        }
        for v in &ws.data_validations {
            let name = format!("{} {}", ws.name, cells(&v.sqref));
            let v = bo_model::sheet::DataValidation {
                sqref: Vec::new(),
                attrs: Vec::new(),
                ..v.clone()
            };
            for line in format!("{v:#?}").lines() {
                out.push(format!("{name} | typing: {}", line.trim()));
            }
        }
    }
    out
}

#[test]
fn the_binary_formats_give_the_rules_of_the_xlsx() {
    let expected = rules(opened("parts.xlsx").workbook().unwrap());
    assert!(expected.len() > 300);
    let mut all = String::new();
    for ext in ["xls", "xlsb"] {
        let mut e = opened(&format!("parts.{ext}"));
        let got = rules(e.workbook().unwrap());
        let diff = differences(&expected, &got);
        if !diff.is_empty() {
            let _ = writeln!(all, "== parts.{ext}\n{diff}");
        }
        let saved = e.save("xlsx", 0).unwrap();
        let after = rules(&bo_xlsx::read_xlsx(&saved).unwrap());
        assert_eq!(differences(&got, &after), "", "{ext}");
        if let Ok(dir) = std::env::var("BO_WRITE_SAMPLES") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/parts-{ext}.xlsx"), saved).unwrap();
        }
    }
    assert!(all.is_empty(), "{all}");
}

/// Lines only one of the two has.
fn differences(a: &[String], b: &[String]) -> String {
    let mut out = String::new();
    for (mark, these, those) in [("xlsx ", a, b), ("other", b, a)] {
        for l in these.iter().filter(|l| !those.contains(l)) {
            let _ = writeln!(out, "{mark} {l}");
        }
    }
    out
}

#[test]
fn the_binary_formats_give_the_look_of_the_xlsx() {
    let mut all = String::new();
    for book in ["look", "palette"] {
        let expected = listing(opened(&format!("{book}.xlsx")).workbook().unwrap());
        assert!(expected.len() > 300);
        for ext in ["xls", "xlsb"] {
            let got = listing(opened(&format!("{book}.{ext}")).workbook().unwrap());
            let mut diff = differences(&expected, &got);
            if ext == "xls" {
                // The fonts inside a text only have colours of the palette in an .xls.
                diff = diff.lines().filter(|l| !l.contains("| A9: [")).collect();
            }
            if !diff.is_empty() {
                let _ = writeln!(all, "== {book}.{ext}\n{diff}");
            }
        }
    }
    assert!(all.is_empty(), "{all}");
}

#[test]
fn pieces_of_text_keep_their_fonts() {
    for ext in ["xls", "xlsb"] {
        let e = opened(&format!("look.{ext}"));
        let CellValue::RichText(runs) = &e.workbook().unwrap().sheets[0].cells[&(8, 0)].value
        else {
            panic!("{ext}: plain text");
        };
        let text: Vec<_> = runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, ["plain ", "red bold", " and ", "Việt"], "{ext}");
        let fonts: Vec<_> = runs.iter().map(|r| r.font.as_ref()).collect();
        assert_eq!(fonts[0], None);
        let red = fonts[1].unwrap();
        assert!(red.bold);
        assert_eq!(
            red.color
                .as_ref()
                .map(|c| c.rgb.is_some() || c.indexed == Some(10)),
            Some(true)
        );
        let last = fonts[3].unwrap();
        assert_eq!(
            (last.name.as_deref(), last.size, last.italic),
            (Some("Arial"), Some(14.0), true)
        );
    }
}

#[test]
fn the_look_is_still_there_after_saving() {
    for name in ["look.xls", "look.xlsb", "palette.xls", "palette.xlsb"] {
        let mut e = opened(name);
        let before = listing(e.workbook().unwrap());
        let saved = e.save("xlsx", 0).unwrap();
        let after = listing(&bo_xlsx::read_xlsx(&saved).unwrap());
        let diff = differences(&before, &after);
        assert!(diff.is_empty(), "{name}\n{diff}");
        if let Ok(dir) = std::env::var("BO_WRITE_SAMPLES") {
            std::fs::create_dir_all(&dir).unwrap();
            let file = name.replace('.', "-");
            std::fs::write(format!("{dir}/{file}.xlsx"), saved).unwrap();
        }
    }
}

/// Filters and protection of a workbook.
fn guards(wb: &Workbook, xls: bool) -> Vec<String> {
    let attributes = |xml: &str| {
        let mut a: Vec<&str> = (xml.split_whitespace())
            .map(|a| a.trim_end_matches("/>"))
            // A `.xls` has no place for these.
            .filter(|a| {
                !xls || !["algorithm", "hash", "salt", "spin"]
                    .iter()
                    .any(|n| a.starts_with(n))
            })
            .collect();
        a.sort_unstable();
        a.join(" ")
    };
    let mut out = Vec::new();
    for u in &wb.unknown {
        if u.xml.starts_with("<workbookProtection") {
            out.push(attributes(&u.xml));
        }
    }
    for ws in &wb.sheets {
        for u in &ws.unknown {
            if u.xml.starts_with("<sheetProtection") {
                out.push(format!("{} {}", ws.name, attributes(&u.xml)));
            }
        }
        let Some(f) = &ws.auto_filter else { continue };
        out.push(format!("{} {:?}", ws.name, f.range));
        for c in &f.columns {
            let mut c = c.clone();
            // The arrow that is not there is an object that is not there.
            c.hidden_button &= !xls;
            let mut color = String::new();
            match &mut c.filter {
                ColumnFilter::Color { dxf_id, .. } => {
                    let dxf = &wb.styles.dxfs[dxf_id.take().unwrap() as usize];
                    color = format!("{:?}", dxf.fill.as_ref().map(|f| fill(f, None)));
                }
                ColumnFilter::Custom { and, conditions } => *and &= conditions.len() > 1,
                _ => {}
            }
            out.push(format!("{} {c:?} {color}", ws.name));
        }
    }
    out
}

#[test]
fn the_binary_formats_give_the_filters_and_the_protection_of_the_xlsx() {
    let xlsx = opened("filt.xlsx");
    for ext in ["xls", "xlsb"] {
        let name = format!("filt.{ext}");
        let want = guards(xlsx.workbook().unwrap(), ext == "xls");
        assert!(want.len() > 60, "{want:?}");
        let mut e = opened(&name);
        assert_eq!(e.info().unwrap().lost, Vec::<&str>::new(), "{name}");
        let got = guards(e.workbook().unwrap(), ext == "xls");
        assert!(got == want, "{name}\n{}", differences(&want, &got));
        // And in the file saved from it.
        let saved = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::new();
        back.open(&saved, "back.xlsx").unwrap();
        let got = guards(back.workbook().unwrap(), ext == "xls");
        assert!(got == want, "saved {name}\n{}", differences(&want, &got));
    }
}

/// Charts, pictures and shapes, a line each property.
fn drawings(wb: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    for ws in &wb.sheets {
        for c in &ws.charts {
            out.extend(format!("{c:#?}").lines().map(ToOwned::to_owned));
        }
        for g in &ws.shape_groups {
            out.extend(format!("{g:#?}").lines().map(ToOwned::to_owned));
        }
    }
    out
}

#[test]
fn an_xlsb_keeps_its_charts_and_pictures() {
    let expected = drawings(opened("parts.xlsx").workbook().unwrap());
    let mut e = opened("parts.xlsb");
    let wb = e.workbook().unwrap();
    assert_eq!(wb.sheets[0].charts.len(), 1);
    assert_eq!(wb.sheets[0].charts[0].title.as_deref(), Some("Qty"));
    let got = drawings(wb);
    assert_eq!(differences(&expected, &got), "");
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    let after = back.workbook().unwrap();
    assert_eq!(differences(&got, &drawings(after)), "");
    let picture = |p: &&bo_model::sheet::OpaquePart| p.name.ends_with(".png");
    assert_eq!(after.opaque.parts.iter().filter(picture).count(), 1);
}

/// The elements of a shape one by one, without what depends on where it is in the file.
fn elements(xml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in xml.split('<').skip(1) {
        let (tag, text) = piece.split_once('>').unwrap_or((piece, ""));
        let mut words: Vec<&str> = tag.trim_end_matches('/').split(' ').collect();
        words.retain(|w| !w.starts_with("xmlns:") && !w.is_empty());
        let place = ["a:off", "a:ext", "a:chOff", "a:chExt"].contains(&words[0]);
        if words[0].starts_with('/') || place && tag.contains("=\"") && !tag.contains("uri") {
            continue;
        }
        if words[0] == "xdr:cNvPr" {
            words.retain(|w| !w.starts_with("id="));
        }
        out.push(format!("{}>{text}", words.join(" ")));
    }
    if xml.starts_with("<xdr:pic>") {
        // Excel's own drawing file does not say what a picture has without being told.
        out.retain(|l| l != "a:ln>" && l != "a:noFill>");
        for l in &mut out {
            *l = l.replace(" noChangeAspect=\"1\"", "");
            // Of 65536 parts in an .xls: the last digit of 100000 is not in it.
            if let Some(cut) = l.strip_prefix("a:srcRect") {
                let tens = |w: &str| {
                    let digits = w.trim_matches(|c: char| !c.is_ascii_digit());
                    let v = digits.parse::<i64>().map(|v| (v + 5) / 10);
                    v.map_or(w.to_owned(), |v| format!("{}{v}", &w[..1]))
                };
                *l = cut.split(' ').map(tens).collect::<Vec<_>>().join(" ");
            }
        }
    }
    out
}

/// The charts and shapes, without the exact offsets in their cells: an .xls has them in
/// 1024ths of a column and 256ths of a row.
fn drawn(wb: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    for ws in &wb.sheets {
        for c in &ws.charts {
            let mut c = c.clone();
            c.part = String::new();
            (c.from_off, c.to_off) = ((0, 0), (0, 0));
            for p in &mut c.plots {
                let pie = matches!(p.kind, ChartKind::Pie | ChartKind::Doughnut);
                for s in &mut p.series {
                    // The usual width, said or not.
                    s.line_w = s.line_w.filter(|w| *w != 28_575);
                    // Only the labels of pies have lines.
                    if let Some(l) = s.labels.as_mut().filter(|_| !pie) {
                        l.leader_lines = None;
                    }
                }
            }
            let name = c.z.unwrap_or_default();
            let lines = format!("{c:#?}");
            out.extend(lines.lines().map(|l| format!("chart {name}: {l}")));
        }
        for g in &ws.shape_groups {
            let list = elements(&g.grp_sp);
            let place = (g.from, g.to, g.placement, g.hidden);
            let name = list.iter().find(|l| l.starts_with("xdr:cNvPr"));
            out.push(format!("{name:?}: {place:?}"));
            out.push(format!("{list:#?}"));
        }
    }
    out
}

#[test]
fn an_xls_keeps_its_charts_and_shapes() {
    let xlsx = opened("draw.xlsx");
    let want = xlsx.workbook().unwrap();
    let mut e = opened("draw.xls");
    let got = e.workbook().unwrap();
    assert_eq!(e.info().unwrap().lost, NOTHING);
    // One of the standard themes: the file has it all the same.
    assert!(want.theme.is_some());
    assert_eq!(got.theme, want.theme);
    assert_eq!(differences(&drawn(want), &drawn(got)), "");
    // The offsets: a column is as wide as a whole number of pixels only on one of the screens.
    for (a, b) in want.sheets.iter().zip(&got.sheets) {
        for (a, b) in a.shape_groups.iter().zip(&b.shape_groups) {
            for (a, b) in [(a.from_off, b.from_off), (a.to_off, b.to_off)] {
                let off = (a.0 - b.0).abs().max((a.1 - b.1).abs());
                assert!(off <= 5 * 9525, "{a:?} {b:?}");
            }
        }
    }
    let before = drawn(got);
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    assert_eq!(differences(&before, &drawn(back.workbook().unwrap())), "");
}

/// An .xls written before Excel had the newer format: only the older records say how its
/// charts and shapes look.
#[test]
fn an_older_xls_keeps_its_charts_and_shapes() {
    let mut data = fixture("draw.xls");
    // ShapePropsStream, CrtMlFrt and CrtLayout12 become records nobody knows.
    for id in [0xA4u8, 0x9E, 0x9D] {
        // Records follow one another in the stream, header and first two bytes.
        let at: Vec<usize> = (0..data.len() - 6)
            .filter(|&k| data[k..k + 2] == [id, 8] && data[k + 4..k + 6] == [id, 8])
            .collect();
        assert_ne!(at.len(), 0);
        for k in at {
            data[k + 1] = 0x7F;
        }
    }
    let mut e = SheetEngine::new();
    e.open(&data, "old.xls").unwrap();
    let new = opened("draw.xlsx");
    let new = new.workbook().unwrap();
    let k = (new.sheets.iter().position(|s| !s.charts.is_empty())).unwrap();
    let (ws, new) = (&e.workbook().unwrap().sheets[k], &new.sheets[k]);
    let kinds = |ws: &bo_model::sheet::Worksheet| -> Vec<_> {
        let of = |c: &bo_model::sheet::Chart| {
            (c.plots[0].kind.clone(), c.legend.clone(), c.title.clone())
        };
        ws.charts.iter().map(of).collect()
    };
    assert_eq!(kinds(ws), kinds(new));
    // The nearest colours of the palette stand for those of the newer format.
    let first = &ws.charts[0];
    assert!(first.plots[0].series.iter().all(|s| s.fill.is_some()));
    assert!(!first.format.classic);
}

#[test]
fn an_xlsb_keeps_its_notes_and_comments() {
    let notes = |wb: &Workbook| -> Vec<String> {
        let mut out = vec![format!("{:?}", wb.persons)];
        for ws in &wb.sheets {
            for c in &ws.comments {
                let mut c = c.clone();
                // The number of its shape in the file.
                c.note.as_mut().unwrap().shape_id = 0;
                out.push(format!("{}: {c:#?}", ws.name));
            }
            out.push(format!("{:#?}", ws.threaded_comments));
        }
        out
    };
    let want = notes(opened("notes.xlsx").workbook().unwrap());
    assert!(want.len() > 4 && want[0].len() > 4);
    let mut e = opened("notes.xlsb");
    assert_eq!(e.info().unwrap().lost, NOTHING);
    let got = notes(e.workbook().unwrap());
    assert_eq!(differences(&want, &got), "");
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    let after = notes(back.workbook().unwrap());
    assert_eq!(differences(&got, &after), "");
}

/// Error bars, and the charts that are sheets of their own.
#[test]
fn error_bars_and_chart_sheets_are_kept() {
    let xlsx = opened("chart-sheets.xlsx");
    let want = xlsx.workbook().unwrap();
    let bars = |wb: &Workbook| -> Vec<String> {
        let mut out = Vec::new();
        for ws in &wb.sheets {
            for (k, s) in (ws.charts.iter().flat_map(|c| &c.plots))
                .flat_map(|p| &p.series)
                .enumerate()
            {
                let e = &s.err_bars;
                out.push(format!("{} {k} {:?} {e:?}", ws.name, s.val_ref));
            }
        }
        out
    };
    assert_eq!(
        bars(want).iter().filter(|l| l.contains("Some(E")).count(),
        7
    );
    for ext in ["xls", "xlsb"] {
        let mut e = opened(&format!("chart-sheets.{ext}"));
        let info = e.info().unwrap();
        // One series has bars of both directions; a chart has one of them.
        let lost: &[&str] = if ext == "xls" { &["charts"] } else { &NOTHING };
        assert_eq!(info.lost, lost, "{ext}");
        let of = |s: &bo_engine::sheet::SheetInfo| (s.name.clone(), s.no_cells, s.charts);
        assert_eq!(
            info.sheets.iter().map(of).collect::<Vec<_>>(),
            [
                ("Big chart".into(), true, 1),
                ("Pie".into(), true, 1),
                ("After".into(), false, 0),
                ("Data".into(), false, 5),
            ]
        );
        assert_eq!(info.sheets[1].tab_color.as_deref(), Some("00FF00"));
        let got = bars(e.workbook().unwrap());
        assert_eq!(differences(&bars(want), &got), "", "{ext}");
        // A chart sheet stays one, and nothing is typed on it.
        assert!(e.set_input(0, 0, 0, "1").is_err());
        let saved = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::new();
        back.open(&saved, "back.xlsx").unwrap();
        let after = bars(back.workbook().unwrap());
        assert_eq!(differences(&bars(want), &after), "", "{ext}");
        assert!(back.info().unwrap().sheets[1].no_cells);
    }
}

#[test]
fn an_xlsb_keeps_its_tables() {
    let tables = |wb: &Workbook| -> Vec<String> {
        let mut out = Vec::new();
        for ws in &wb.sheets {
            let mut tables = ws.tables.clone();
            tables.sort_by_key(|t| t.id);
            for t in &mut tables {
                t.rels.clear();
                // The numbers of revisions.
                let own = |k: &str| !["uid", "xmlns", "Ignorable"].iter().any(|n| k.contains(n));
                t.attrs.retain(|(k, _)| own(k));
                if let Some(f) = &mut t.auto_filter {
                    if let Some(at) = f.find(" xr:uid=\"") {
                        let end = at + 9 + f[at + 9..].find('"').unwrap() + 1;
                        f.replace_range(at..end, "");
                    }
                }
                for c in &mut t.columns {
                    c.attrs.retain(|(k, _)| !k.contains("uid"));
                    c.attrs.sort();
                }
                let lines = format!("{t:#?}");
                out.extend(lines.lines().map(|l| format!("{}: {l}", t.name)));
            }
            for ((r, c), cell) in &ws.cells {
                if let Some(f) = &cell.formula {
                    out.push(format!("{} {r} {c} {}", ws.name, f.text));
                }
            }
        }
        out
    };
    let want = opened("tables.xlsx");
    let mut e = opened("tables.xlsb");
    assert_eq!(e.info().unwrap().lost, NOTHING);
    let got = tables(e.workbook().unwrap());
    assert_eq!(differences(&tables(want.workbook().unwrap()), &got), "");
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    assert_eq!(differences(&got, &tables(back.workbook().unwrap())), "");
}

/// The parts of a workbook whose names hold `kind`: every element with its attributes, without
/// extensions, revision numbers and the program's own marks.
fn elements_of(file: &[u8], kind: &str) -> Vec<Vec<String>> {
    let pkg = bo_opc::Package::read(file, &bo_opc::Limits::default()).unwrap();
    let mut out = Vec::new();
    for p in pkg.parts().iter().filter(|p| p.name.contains(kind)) {
        if !p.name.ends_with(".xml") {
            continue;
        }
        let text = String::from_utf8(p.data.clone()).unwrap();
        // The cache of a slicer over a table is nothing but its extension.
        let text = if kind.contains("slicer") {
            &text
        } else {
            text.split("<extLst").next().unwrap()
        };
        let mut lines = Vec::new();
        for tag in text.split('<').skip(1) {
            let tag = tag.trim_end().trim_end_matches(['/', '>']);
            if tag.starts_with(['?', '/']) {
                continue;
            }
            let mut words: Vec<String> = (tag.split("\" "))
                .map(|w| w.trim_end_matches('"').to_owned())
                .filter(|w| {
                    !["xmlns", "mc:", "xr:", "xr10:"]
                        .iter()
                        .any(|n| w.contains(n))
                })
                .filter(|w| !w.contains("r:id"))
                .collect();
            words.sort();
            lines.push(words.join(" | "));
        }
        out.push(lines);
    }
    out.sort();
    out
}

#[test]
fn an_xlsb_keeps_its_pivot_tables() {
    for name in ["pivots", "tables", "later"] {
        let mut e = opened(&format!("{name}.xlsb"));
        assert_eq!(e.info().unwrap().lost, NOTHING);
        let saved = e.save("xlsx", 0).unwrap();
        let xlsx = fixture(&format!("{name}.xlsx"));
        for kind in [
            "/pivotTables/pivotTable",
            "/pivotCacheRecords",
            "/slicers/",
            "/slicerCaches/",
            "/timelines/",
            "/timelineCaches/",
        ] {
            let (want, got) = (elements_of(&xlsx, kind), elements_of(&saved, kind));
            assert_eq!(want.len(), got.len(), "{kind}");
            for (a, b) in want.iter().zip(&got) {
                assert_eq!(differences(a, b), "", "{name} {kind}");
            }
        }
        let count = |e: &SheetEngine| -> Vec<usize> {
            e.info().unwrap().sheets.iter().map(|s| s.pivots).collect()
        };
        let mut twin = SheetEngine::new();
        twin.open(&xlsx, "twin.xlsx").unwrap();
        assert_eq!(count(&twin), count(&e));
        // The engine works with it as with one of an .xlsx.
        let counts = count(&e);
        for k in (0..counts.len()).filter(|k| counts[*k] > 0) {
            let ask = format!("{{\"cmd\":\"pivots\",\"sheet\":{k}}}");
            let lines = |e: &mut SheetEngine| -> Vec<String> {
                let text = e.exec_json(&ask).unwrap();
                // Tables of one sheet are in the order of the file's parts.
                let mut words: Vec<String> =
                    text.split(['[', '{', ',']).map(str::to_owned).collect();
                words.sort();
                words
            };
            let (a, b) = (lines(&mut twin), lines(&mut e));
            assert_eq!(differences(&a, &b), "", "{name} {k}");
        }
    }
}

/// Slicers, timelines, sparklines, and the rules and validation of later versions.
#[test]
fn an_xlsb_keeps_what_later_versions_added() {
    fn later(wb: &Workbook) -> Vec<String> {
        let mut out = Vec::new();
        for ws in &wb.sheets {
            let mut put = |what: &str, text: String| {
                out.extend(text.lines().map(|l| format!("{} {what}: {l}", ws.name)));
            };
            for s in &ws.slicers {
                put("slicer", format!("{s:#?}"));
            }
            for t in &ws.timelines {
                put("timeline", format!("{t:#?}"));
            }
            for g in &ws.sparkline_groups {
                let mut g = g.clone();
                g.attrs.retain(|(k, _)| !k.contains("uid"));
                put("sparklines", format!("{g:#?}"));
            }
            let mut rules: Vec<_> = (ws.conditional_formats.iter())
                .flat_map(|f| f.rules.iter().map(move |r| (f, r)))
                .collect();
            rules.sort_by_key(|(_, r)| r.priority);
            for (f, r) in rules {
                let dxf = r.format(&wb.styles).map(|d| {
                    let theme = wb.theme.as_ref();
                    let look = |f: &Option<Fill>| f.as_ref().map(|f| fill(f, theme));
                    (d.font.as_ref().map(|f| font(f, theme)), look(&d.fill))
                });
                let mut r = r.clone();
                (r.dxf, r.dxf_id) = (None, None);
                r.unknown.clear();
                put("rule", format!("{:?} {} {dxf:#?} {r:#?}", f.sqref, f.ext));
            }
            for v in &ws.data_validations {
                let mut v = v.clone();
                v.attrs.retain(|(k, _)| !k.contains("uid"));
                put("validation", format!("{v:#?}"));
            }
        }
        out
    }
    let want = opened("later.xlsx");
    let mut e = opened("later.xlsb");
    assert_eq!(e.info().unwrap().lost, NOTHING);
    let got = later(e.workbook().unwrap());
    assert!(got.iter().any(|l| l.contains("sparklines")));
    assert_eq!(differences(&later(want.workbook().unwrap()), &got), "");
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    assert_eq!(differences(&got, &later(back.workbook().unwrap())), "");
}

#[test]
fn what_is_not_read_is_told() {
    for ext in ["xls", "xlsb"] {
        let e = opened(&format!("parts.{ext}"));
        assert_eq!(e.info().unwrap().lost, NOTHING, "{ext}");
        let mut e = opened(&format!("lost.{ext}"));
        assert_eq!(e.info().unwrap().lost, NOTHING, "{ext}");
        // The next workbook starts anew.
        e.new_workbook("new.xlsx").unwrap();
        assert_eq!(e.info().unwrap().lost, NOTHING);
        let e = opened(&format!("look.{ext}"));
        assert_eq!(e.info().unwrap().lost, NOTHING);
    }
    assert_eq!(opened("parts.xlsx").info().unwrap().lost, NOTHING);
    // `lost.xlsb` with its pivot cache over an outside connection ([MS-XLSB]
    // BrtBeginPCDSource, iSrcType 1), which is not read.
    let mut e = opened("pivot-outside.xlsb");
    assert_eq!(e.info().unwrap().lost, ["pivotTables"]);
    e.new_workbook("new.xlsx").unwrap();
    assert_eq!(e.info().unwrap().lost, NOTHING);
}

#[test]
fn every_format_keeps_the_places_of_its_sheets() {
    let places = |e: &mut SheetEngine| e.exec_json(r#"{"cmd":"places"}"#).unwrap();
    let want = places(&mut opened("look.xlsx"));
    for ext in ["xls", "xlsb"] {
        let mut e = opened(&format!("look.{ext}"));
        assert_eq!(places(&mut e), want, "{ext}");
        let set = r#"{"cmd":"setPlaces","active":0,"sheets":[
            {"sheet":0,"active":[7,2],"range":[5,1,7,2],"topLeft":[4,1]}]}"#;
        e.exec_json(set).unwrap();
        let now = places(&mut e);
        assert_ne!(now, want);
        let saved = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::new();
        back.open(&saved, "back.xlsx").unwrap();
        assert_eq!(places(&mut back), now);
    }
}

/// Every kind of form control, with its links, ranges, values and captions.
#[test]
fn an_xls_keeps_its_form_controls() {
    use bo_model::sheet::{ControlAnchor, FormControl, FormControlKind};
    let shown = |wb: &Workbook| -> Vec<String> {
        let mut out = Vec::new();
        for ws in &wb.sheets {
            for c in &ws.form_controls {
                let mut c = FormControl {
                    name: String::new(),
                    text_font: None,
                    text_size: None,
                    // The offsets differ by the width of a column on the screen.
                    anchor: ControlAnchor {
                        from_off: (0, 0),
                        to_off: (0, 0),
                        ..c.anchor
                    },
                    shape_id: 0,
                    ctrl_prop_part: String::new(),
                    vml_part: String::new(),
                    dirty: false,
                    first_button: false,
                    ..c.clone()
                };
                // The first button has the cell of its group.
                if c.kind == FormControlKind::OptionButton {
                    c.link = None;
                }
                // These have no caption.
                if matches!(
                    c.kind,
                    FormControlKind::ComboBox
                        | FormControlKind::ListBox
                        | FormControlKind::ScrollBar
                        | FormControlKind::Spinner
                ) {
                    c.text.clear();
                }
                out.push(format!("{}: {c:#?}", ws.name));
            }
        }
        out
    };
    let want = shown(opened("controls.xlsx").workbook().unwrap());
    assert_eq!(want.len(), 10);
    let mut e = opened("controls.xls");
    assert_eq!(e.info().unwrap().lost, NOTHING);
    let got = shown(e.workbook().unwrap());
    assert_eq!(differences(&want, &got), "");
    let saved = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "back.xlsx").unwrap();
    assert_eq!(differences(&got, &shown(back.workbook().unwrap())), "");
}
