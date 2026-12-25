//! `.xls` and `.xlsb` keep their look: the same workbook saved in the three formats by a
//! desktop spreadsheet gives the same model, property by property.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::SheetEngine;
use bo_model::sheet::{
    Border, CellValue, ColumnFilter, Fill, Font, SheetColor, Stylesheet, TextRun, ThemeColors,
    Workbook,
};
use std::fmt::Write as _;

fn opened(name: &str) -> SheetEngine {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut e = SheetEngine::new();
    e.open(&std::fs::read(path).unwrap(), name).unwrap();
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
        for v in &ws.views {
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

#[test]
fn what_is_not_read_is_told() {
    const NOTHING: [&str; 0] = [];
    let xls: &[_] = &["pictures", "charts", "shapes"];
    for (ext, all) in [("xls", xls), ("xlsb", &NOTHING[..])] {
        let mut e = opened(&format!("parts.{ext}"));
        assert_eq!(e.info().unwrap().lost, all, "{ext}");
        // The next workbook starts anew.
        e.new_workbook("new.xlsx").unwrap();
        assert_eq!(e.info().unwrap().lost, NOTHING);
        let e = opened(&format!("look.{ext}"));
        assert_eq!(e.info().unwrap().lost, NOTHING);
    }
    assert_eq!(opened("parts.xlsx").info().unwrap().lost, NOTHING);
}
