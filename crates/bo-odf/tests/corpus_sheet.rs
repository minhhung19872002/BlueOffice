//! `.xlsx` → `.ods` → sheet model over `tests/corpus/sheet`.
//!
//! * [`the_ods_document_round_trips`]: the document given to the writer against what the reader
//!   makes of the file: a loss there is a loss of this crate.
//! * [`xlsx_to_ods_and_back`]: the workbooks before and after, counted per property, with the
//!   conversions of BlueSheet in between.
//!
//! `cargo test -p bo-odf --test corpus_sheet -- --nocapture` prints both tables.
#![allow(clippy::unwrap_used)]

mod support;

use bo_engine::sheet::workbook_to_ods;
use bo_engine::SheetEngine;
use bo_model::sheet::{
    BorderEdge, CellValue, ColumnFilter, Fill, FormulaKind, SheetColor, SheetKind, SheetState,
    Workbook, Worksheet,
};
use std::collections::BTreeMap;
use std::fmt::Debug;
use support::{corpus, Tally};

type Facts = BTreeMap<&'static str, String>;

/// What `v` says, its lengths to a tenth.
fn says<T: Debug>(v: &T) -> String {
    let text = format!("{v:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find(|c: char| c.is_ascii_digit()) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        match rest[..end].parse::<f64>() {
            Ok(v) if rest[..end].contains('.') => out.push_str(&format!("{v:.1}")),
            _ => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out + rest
}

fn put<T: Debug>(f: &mut Facts, k: &'static str, v: Option<T>) {
    if let Some(v) = v {
        f.insert(k, says(&v));
    }
}

fn list<T: Debug>(f: &mut Facts, k: &'static str, v: &[T]) {
    put(f, k, (!v.is_empty()).then_some(v));
}

fn files() -> Vec<(String, Workbook)> {
    corpus("sheet", "xlsx")
        .into_iter()
        .map(|path| {
            let file = path.file_stem().unwrap().to_string_lossy().into_owned();
            let mut e = SheetEngine::new();
            e.open(&std::fs::read(&path).unwrap(), "a.xlsx")
                .unwrap_or_else(|e| panic!("{file}: {e}"));
            (file, e.workbook().unwrap().clone())
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The OpenDocument side
// ---------------------------------------------------------------------------

fn doc_facts(d: &bo_odf::SpreadsheetDoc) -> Facts {
    let mut f = Facts::new();
    list(&mut f, "text styles", &d.text_styles);
    let mut names: Vec<_> = d.names.iter().collect();
    names.sort_by_key(|n| (n.sheet, &n.name));
    list(&mut f, "names", &names);
    let mut validations = d.validations.clone();
    for m in validations.iter_mut().filter_map(|v| v.help.as_mut()) {
        // A help message has no kind (§9.4.6).
        m.kind.clear();
    }
    list(&mut f, "validations", &validations);
    list(&mut f, "database ranges", &d.database_ranges);
    list(&mut f, "data pilots", &d.data_pilots);
    put(
        &mut f,
        "structure protection",
        d.structure_protection.as_ref(),
    );
    let mut files: Vec<_> = d.files.iter().map(|(n, b)| (n, b.len())).collect();
    files.sort();
    list(&mut f, "files", &files);
    f
}

fn sheet_facts(s: &bo_odf::Sheet) -> Facts {
    let mut f = Facts::new();
    // The file has them in the order of the cells.
    let mut merges: Vec<_> = s.merges.iter().collect();
    merges.sort_by_key(|m| (m.row, m.col));
    list(&mut f, "merges", &merges);
    list(&mut f, "comments", &s.comments);
    put(&mut f, "hidden", s.hidden.then_some(()));
    put(&mut f, "page", s.page.as_ref());
    put(&mut f, "print ranges", s.print_ranges.as_ref());
    let mut areas: Vec<_> = s.validations.iter().collect();
    areas.sort_by_key(|v| (v.row, v.col));
    list(&mut f, "validation areas", &areas);
    put(&mut f, "freeze", s.freeze);
    put(&mut f, "zoom", s.zoom.filter(|z| *z != 100));
    put(&mut f, "hide grid", s.hide_grid.then_some(()));
    put(&mut f, "hide headers", s.hide_headers.then_some(()));
    put(&mut f, "tab color", s.tab_color.as_ref());
    put(&mut f, "active", s.active.then_some(()));
    put(&mut f, "rtl", s.rtl.then_some(()));
    put(&mut f, "protection", s.protection.as_ref());
    put(&mut f, "title rows", s.title_rows);
    put(&mut f, "title columns", s.title_cols);
    list(&mut f, "conditional formats", &s.cond_formats);
    list(&mut f, "columns", &s.columns);
    list(&mut f, "rows", &s.rows);
    f
}

fn compare_docs(t: &mut Tally, file: &str, a: &bo_odf::SpreadsheetDoc, b: &bo_odf::SpreadsheetDoc) {
    t.facts(file, &doc_facts(a), &doc_facts(b));
    let count = |d: &bo_odf::SpreadsheetDoc| d.sheets.len().to_string();
    t.check(file, "sheets", &count(a), &count(b));
    let common = |d: &bo_odf::SpreadsheetDoc, n: &str| {
        d.common_styles
            .iter()
            .find(|s| s.name == n)
            .map(|s| format!("{s:?}"))
    };
    for s in &a.common_styles {
        let after = common(b, &s.name).unwrap_or_default();
        t.check(file, "common style", &format!("{s:?}"), &after);
    }
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        t.check(file, "sheet name", &x.name, &y.name);
        t.facts(file, &sheet_facts(x), &sheet_facts(y));
        compare_items(t, file, "image", &x.images, &y.images);
        compare_items(t, file, "chart", &x.charts, &y.charts);
        compare_items(t, file, "shape", &x.shapes, &y.shapes);
        compare_items(t, file, "group", &x.groups, &y.groups);
        let cells: BTreeMap<_, _> = y.cells.iter().map(|c| ((c.row, c.col), c)).collect();
        for c in &x.cells {
            let facts = |d: &bo_odf::SpreadsheetDoc, c: &bo_odf::Cell| {
                let mut f = Facts::new();
                put(&mut f, "value", Some(&c.value));
                put(&mut f, "formula", c.formula.as_ref());
                put(&mut f, "link", c.link.as_ref());
                list(&mut f, "spans", &c.spans);
                // By what it says, not by its name.
                let style = c
                    .style
                    .as_ref()
                    .and_then(|n| d.styles.iter().find(|s| s.name == *n));
                if let Some(s) = style {
                    let code = s.data_style.as_ref().and_then(|n| {
                        d.number_styles
                            .iter()
                            .find(|s| s.name == *n)
                            .map(|s| &s.code)
                    });
                    put(&mut f, "number format", code.filter(|c| *c != "General"));
                    let bare = bo_odf::CellStyle {
                        name: String::new(),
                        data_style: None,
                        ..s.clone()
                    };
                    put(
                        &mut f,
                        "style",
                        (bare != bo_odf::CellStyle::default()).then_some(bare),
                    );
                }
                f
            };
            let before = facts(a, c);
            let after = cells
                .get(&(c.row, c.col))
                .map(|c| facts(b, c))
                .unwrap_or_default();
            t.facts(file, &before, &after);
        }
    }
}

fn compare_items<T: Debug>(t: &mut Tally, file: &str, name: &str, a: &[T], b: &[T]) {
    // The path of an object inside the file is the writer's own.
    let says = |v: &T| {
        let v = says(v);
        match v.split_once("href: \"Object ") {
            Some((a, b)) => format!("{a}href: \"{}", b.trim_start_matches(char::is_numeric)),
            None => v,
        }
    };
    each(t, file, name, a, b, says);
}

/// Losses of the crate still known (property, percent). They only go down.
const KNOWN_DOC: &[(&str, usize)] = &[("group", 34), ("number format", 1), ("value", 1)];

#[test]
fn the_ods_document_round_trips() {
    let mut t = Tally::default();
    let locale = bo_sheet::numfmt::Locale::default();
    for (file, wb) in files() {
        let doc = workbook_to_ods(&wb, &locale);
        let back = bo_odf::read_ods(&bo_odf::write_ods(&doc).unwrap())
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        compare_docs(&mut t, &file, &doc, &back);
    }
    println!("the .ods document\n{}", t.report());
    t.assert_known(KNOWN_DOC);
}

// ---------------------------------------------------------------------------
// The workbook side
// ---------------------------------------------------------------------------

fn color(wb: &Workbook, c: Option<&SheetColor>) -> Option<String> {
    let c = bo_sheet::color::resolve_color(c?, wb.theme.as_ref())?;
    Some(format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2))
}

fn edge(wb: &Workbook, e: &BorderEdge) -> Option<String> {
    let style = e.style.as_deref().filter(|s| *s != "none")?;
    let color = color(wb, e.color.as_ref()).unwrap_or_else(|| "000000".into());
    Some(format!("{style} {color}"))
}

/// The effective format of a cell.
fn format_facts(wb: &Workbook, style: u32) -> Facts {
    let mut f = Facts::new();
    let Some(xf) = wb.styles.xf(style) else {
        return f;
    };
    let base = wb.styles.fonts.first().cloned().unwrap_or_default();
    if let Some(font) = wb.styles.fonts.get(xf.font_id as usize) {
        put(
            &mut f,
            "font",
            font.name
                .as_ref()
                .filter(|n| Some(*n) != base.name.as_ref()),
        );
        put(
            &mut f,
            "font size",
            font.size.filter(|s| Some(*s) != base.size),
        );
        put(&mut f, "bold", font.bold.then_some(()));
        put(&mut f, "italic", font.italic.then_some(()));
        put(
            &mut f,
            "underline",
            font.underline.as_ref().filter(|u| *u != "none"),
        );
        put(&mut f, "strikethrough", font.strike.then_some(()));
        put(
            &mut f,
            "super / subscript",
            font.vert_align.as_ref().filter(|v| *v != "baseline"),
        );
        let c = color(wb, font.color.as_ref());
        put(&mut f, "font color", c.filter(|c| c != "000000"));
    }
    match wb.styles.fills.get(xf.fill_id as usize) {
        Some(Fill::Pattern(p)) => match p.pattern.as_deref() {
            None | Some("none") => {}
            Some("solid") => put(&mut f, "fill", color(wb, p.fg.as_ref())),
            Some(k) => put(&mut f, "pattern fill", Some(k)),
        },
        Some(Fill::Gradient(g)) => put(&mut f, "gradient fill", Some(g.stops.len())),
        None => {}
    }
    if let Some(b) = wb.styles.borders.get(xf.border_id as usize) {
        for (k, e) in [
            ("left border", &b.left),
            ("right border", &b.right),
            ("top border", &b.top),
            ("bottom border", &b.bottom),
        ] {
            put(&mut f, k, edge(wb, e));
        }
        if b.diagonal_up || b.diagonal_down {
            put(&mut f, "diagonal", edge(wb, &b.diagonal));
        }
    }
    let code = wb
        .styles
        .custom_num_fmt(xf.num_fmt_id)
        .map(str::to_owned)
        .or_else(|| {
            bo_sheet::numfmt::builtin_format(xf.num_fmt_id, &bo_sheet::numfmt::Locale::default())
        });
    put(&mut f, "number format", code.filter(|c| c != "General"));
    if let Some(a) = &xf.alignment {
        let h = a.horizontal.as_deref().filter(|h| *h != "general");
        put(&mut f, "horizontal alignment", h);
        let v = a.vertical.as_deref().filter(|v| *v != "bottom");
        put(&mut f, "vertical alignment", v);
        put(&mut f, "wrap", a.wrap_text.then_some(()));
        put(&mut f, "shrink", a.shrink_to_fit.then_some(()));
        put(&mut f, "indent", a.indent.filter(|i| *i > 0));
        put(&mut f, "rotation", a.text_rotation.filter(|r| *r > 0));
        put(&mut f, "reading order", a.reading_order.filter(|r| *r > 0));
    }
    if let Some(p) = &xf.protection {
        put(&mut f, "unlocked", (p.locked == Some(false)).then_some(()));
        put(
            &mut f,
            "hidden formula",
            (p.hidden == Some(true)).then_some(()),
        );
    }
    f
}

fn value(v: &CellValue) -> Option<String> {
    match v {
        CellValue::Empty => None,
        CellValue::Number(n) => Some(format!("{n:.9e}")),
        CellValue::Text(_) | CellValue::RichText(_) => v.as_text().map(|t| format!("{t:?}")),
        v => Some(format!("{v:?}")),
    }
}

fn compare_cells(
    t: &mut Tally,
    file: &str,
    a: (&Workbook, &Worksheet),
    b: (&Workbook, &Worksheet),
) {
    for (at, c) in &a.1.cells {
        let d = b.1.cells.get(at);
        let facts = |wb: &Workbook, c: &bo_model::sheet::Cell| {
            let mut f = format_facts(wb, c.style);
            match &c.value {
                CellValue::Error(e) => put(&mut f, "error value", Some(e)),
                v => put(&mut f, "value", value(v)),
            }
            if let CellValue::RichText(runs) = &c.value {
                put(&mut f, "rich text", (runs.len() > 1).then_some(runs.len()));
            }
            if let Some(x) = &c.formula {
                f.insert("formula", x.text.clone());
                match &x.kind {
                    FormulaKind::Array { range } if x.dynamic => {
                        f.insert("dynamic array", range.clone());
                    }
                    FormulaKind::Array { range } => {
                        f.insert("array formula", range.clone());
                    }
                    FormulaKind::DataTable { range } => {
                        f.insert("data table", range.clone());
                    }
                    FormulaKind::Normal | FormulaKind::Shared { .. } => {}
                }
            }
            f
        };
        let after = d.map(|d| facts(b.0, d)).unwrap_or_default();
        t.facts(file, &facts(a.0, c), &after);
    }
}

fn worksheet_facts(w: &Worksheet) -> Facts {
    let mut f = Facts::new();
    put(
        &mut f,
        "sheet state",
        (w.state != SheetState::Visible).then_some(&w.state),
    );
    let mut merges: Vec<_> = w.merges.iter().map(ToString::to_string).collect();
    merges.sort();
    list(&mut f, "merges", &merges);
    put(&mut f, "tab color", w.props.tab_color.as_ref().map(|_| ()));
    put(
        &mut f,
        "fit to page",
        (w.props.fit_to_page == Some(true)).then_some(()),
    );
    put(
        &mut f,
        "default row height",
        w.format
            .default_row_height
            .filter(|_| w.format.custom_height),
    );
    if let Some(v) = w.views.first() {
        put(&mut f, "zoom", v.zoom_scale.filter(|z| *z != 100));
        put(
            &mut f,
            "grid hidden",
            (v.show_grid_lines == Some(false)).then_some(()),
        );
        put(
            &mut f,
            "headers hidden",
            (v.show_headers == Some(false)).then_some(()),
        );
        put(&mut f, "right to left", v.right_to_left.then_some(()));
        put(
            &mut f,
            "panes",
            v.pane.as_ref().map(|p| (p.x_split, p.y_split, &p.state)),
        );
    }
    let p = &w.page_setup;
    // The same ranges: quotes a name does not need, columns or rows first.
    let ranges = |t: &String| {
        let mut parts: Vec<_> = t.split(',').map(|p| p.replace('\'', "")).collect();
        parts.sort();
        parts
    };
    put(&mut f, "print area", w.print_area.as_ref().map(ranges));
    put(&mut f, "print titles", w.print_titles.as_ref().map(ranges));
    put(
        &mut f,
        "orientation",
        p.orientation.as_ref().filter(|o| *o == "landscape"),
    );
    put(&mut f, "paper size", p.paper_size);
    put(&mut f, "scale", p.scale.filter(|s| *s != 100));
    put(&mut f, "print grid lines", p.print_grid_lines.then_some(()));
    put(&mut f, "print headings", p.print_headings.then_some(()));
    put(
        &mut f,
        "centred on the page",
        (p.horizontal_centered || p.vertical_centered)
            .then_some((p.horizontal_centered, p.vertical_centered)),
    );
    put(
        &mut f,
        "margins",
        p.margins.map(|m| {
            [m.left, m.right, m.top, m.bottom, m.header, m.footer].map(|v| format!("{v:.2}"))
        }),
    );
    put(&mut f, "header", p.odd_header.as_ref());
    put(&mut f, "footer", p.odd_footer.as_ref());
    put(&mut f, "even header", p.even_header.as_ref());
    put(&mut f, "first header", p.first_header.as_ref());
    list(&mut f, "row breaks", &p.row_breaks);
    list(&mut f, "column breaks", &p.col_breaks);
    put(
        &mut f,
        "scenarios",
        w.scenarios.as_ref().map(|s| s.items.len()),
    );
    if let Some(a) = &w.auto_filter {
        f.insert("filter range", a.range.to_string());
        let set = |c: &&bo_model::sheet::FilterColumn| c.filter != ColumnFilter::default();
        let columns: Vec<_> = a
            .columns
            .iter()
            .filter(set)
            .map(|c| (c.col_id, &c.filter))
            .collect();
        list(&mut f, "filter conditions", &columns);
    }
    f
}

/// Every object of a kind: `None` where the result has fewer.
fn each<T>(t: &mut Tally, file: &str, name: &str, a: &[T], b: &[T], says: impl Fn(&T) -> String) {
    let mut left: Vec<String> = b.iter().map(&says).collect();
    for x in a {
        let x = says(x);
        // The same one, or else the one in its place.
        let at = left.iter().position(|y| *y == x);
        let after = match at {
            Some(k) => left.remove(k),
            None => left.first().cloned().unwrap_or_else(|| "-".into()),
        };
        t.check(file, name, &x, &after);
    }
}

fn compare_sheets(
    t: &mut Tally,
    file: &str,
    a: (&Workbook, &Worksheet),
    b: (&Workbook, &Worksheet),
) {
    t.check(file, "sheet name", &a.1.name, &b.1.name);
    if a.1.kind != SheetKind::Worksheet {
        return;
    }
    t.facts(file, &worksheet_facts(a.1), &worksheet_facts(b.1));
    compare_cells(t, file, a, b);
    let (x, y) = (a.1, b.1);
    let points = |h: f64| format!("{h:.1}");
    for (r, i) in &x.rows {
        let j = y.rows.get(r).cloned().unwrap_or_default();
        let facts = |i: &bo_model::sheet::RowInfo| {
            let mut f = Facts::new();
            put(
                &mut f,
                "row height",
                i.height.filter(|_| i.custom_height).map(points),
            );
            put(&mut f, "row hidden", i.hidden.then_some(()));
            put(
                &mut f,
                "row outline",
                (i.outline_level > 0).then_some(i.outline_level),
            );
            f
        };
        t.facts(file, &facts(i), &facts(&j));
    }
    for c in &x.cols {
        for n in c.min..=c.max.min(c.min + 50) {
            let d = y.cols.iter().find(|d| (d.min..=d.max).contains(&n));
            let facts = |c: &bo_model::sheet::ColInfo| {
                let mut f = Facts::new();
                put(&mut f, "column width", c.width.map(points));
                put(&mut f, "column hidden", c.hidden.then_some(()));
                put(
                    &mut f,
                    "column outline",
                    (c.outline_level > 0).then_some(c.outline_level),
                );
                f
            };
            t.facts(file, &facts(c), &d.map(facts).unwrap_or_default());
        }
    }
    each(t, file, "hyperlink", &x.hyperlinks, &y.hyperlinks, |h| {
        format!("{} {:?} {:?}", h.range, h.target, h.location)
    });
    each(
        t,
        file,
        "hyperlink tip",
        &x.hyperlinks,
        &y.hyperlinks,
        |h| format!("{:?}", h.tooltip),
    );
    each(t, file, "comment", &x.comments, &y.comments, |c| {
        let text: String = c.text.iter().map(|r| r.text.as_str()).collect();
        format!("{} {} {text}", c.cell, c.author)
    });
    each(
        t,
        file,
        "threaded comment",
        &x.threaded_comments,
        &y.threaded_comments,
        |c| {
            format!(
                "{} {} {:?} {}",
                c.cell,
                c.text,
                c.parent_id.is_some(),
                c.done
            )
        },
    );
    each(
        t,
        file,
        "validation",
        &x.data_validations,
        &y.data_validations,
        |v| {
            let on: Vec<_> = v.sqref.iter().map(ToString::to_string).collect();
            format!(
                "{on:?} {:?} {:?} {} {:?}",
                v.kind, v.operator, v.allow_blank, v.error_style
            )
        },
    );
    each(
        t,
        file,
        "validation messages",
        &x.data_validations,
        &y.data_validations,
        |v| {
            format!(
                "{:?} {:?} {:?} {:?}",
                v.error_title, v.error, v.prompt_title, v.prompt
            )
        },
    );
    let rules = |w: &Worksheet| {
        let mut out = Vec::new();
        for c in &w.conditional_formats {
            let on: Vec<_> = c.sqref.iter().map(ToString::to_string).collect();
            for r in &c.rules {
                out.push(format!("{} {on:?}", r.kind));
            }
        }
        out
    };
    each(
        t,
        file,
        "conditional format",
        &rules(x),
        &rules(y),
        Clone::clone,
    );
    each(t, file, "table", &x.tables, &y.tables, |c| {
        format!("{} {}", c.display_name, c.range)
    });
    each(t, file, "table style", &x.tables, &y.tables, |c| {
        format!("{:?}", c.style.as_ref().and_then(|s| s.name.clone()))
    });
    each(t, file, "pivot table", &x.pivots, &y.pivots, |p| {
        format!("{}", p.location)
    });
    each(t, file, "chart", &x.charts, &y.charts, |c| {
        let kinds: Vec<_> = c.plots.iter().map(|p| (&p.kind, p.series.len())).collect();
        format!("{:?} {kinds:?}", c.title)
    });
    each(
        t,
        file,
        "drawing",
        &x.other_drawings,
        &y.other_drawings,
        |_| "drawing".into(),
    );
    each(t, file, "slicer", &x.slicers, &y.slicers, |s| {
        s.name.clone()
    });
    each(t, file, "timeline", &x.timelines, &y.timelines, |s| {
        s.name.clone()
    });
    each(t, file, "smart art", &x.diagrams, &y.diagrams, |_| {
        "diagram".into()
    });
    each(
        t,
        file,
        "form control",
        &x.form_controls,
        &y.form_controls,
        |_| "control".into(),
    );
    each(
        t,
        file,
        "sparklines",
        &x.sparkline_groups,
        &y.sparkline_groups,
        |s| format!("{:?} {}", s.kind, s.sparklines.len()),
    );
}

/// Losses still known (property, percent of its places in the corpus that lose it). They only
/// go down.
const KNOWN: &[(&str, usize)] = &[
    ("added bold", 100),
    ("added bottom border", 100),
    ("added fill", 100),
    ("added number format", 100),
    ("added top border", 100),
    ("added value", 100),
    ("array formula", 100),
    ("bold", 20),
    ("bottom border", 38),
    ("chart", 42),
    ("column breaks", 100),
    ("column width", 28),
    ("conditional format", 6),
    ("defined name", 13),
    ("dynamic array", 100),
    ("error value", 100),
    ("fill", 25),
    ("filter conditions", 50),
    ("font color", 33),
    ("footer", 50),
    ("form control", 100),
    ("formula", 19),
    ("gradient fill", 100),
    ("header", 50),
    ("horizontal alignment", 67),
    ("hyperlink", 20),
    ("hyperlink tip", 60),
    ("indent", 73),
    ("left border", 15),
    ("number format", 4),
    ("panes", 17),
    ("pattern fill", 100),
    ("pivot table", 56),
    ("reading order", 100),
    ("row breaks", 100),
    ("scale", 25),
    ("sheet state", 34),
    ("slicer", 100),
    ("smart art", 100),
    ("sparklines", 100),
    ("table", 11),
    ("table style", 16),
    ("threaded comment", 100),
    ("timeline", 100),
    ("top border", 45),
    ("validation", 12),
    ("value", 6),
];

#[test]
fn xlsx_to_ods_and_back() {
    let mut t = Tally::default();
    for (file, before) in files() {
        let locale = bo_sheet::numfmt::Locale::default();
        let ods = bo_odf::write_ods(&workbook_to_ods(&before, &locale)).unwrap();
        let mut e = SheetEngine::new();
        e.open(&ods, "a.ods")
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let after = e.workbook().unwrap();
        let sheets = |w: &Workbook| {
            w.sheets
                .iter()
                .filter(|s| s.kind == SheetKind::Worksheet)
                .count()
                .to_string()
        };
        t.check(&file, "sheets", &sheets(&before), &sheets(after));
        for x in &before.sheets {
            let Some(y) = after.sheets.iter().find(|y| y.name == x.name) else {
                t.check(&file, "sheet", &x.name, "-");
                continue;
            };
            compare_sheets(&mut t, &file, (&before, x), (after, y));
        }
        each(
            &mut t,
            &file,
            "defined name",
            &before.defined_names,
            &after.defined_names,
            |n| format!("{} = {} {:?}", n.name, n.formula, n.local_sheet),
        );
    }
    println!("the workbook\n{}", t.report());
    t.assert_known(KNOWN);
}
