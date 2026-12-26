//! Workbook features that ODF has no form of its own for, to and from the `.ods` document:
//! pattern and gradient fills, sparklines, comment threads and totals rows of tables.

use bo_model::sheet::{
    CellRange, CellRef, CellValue, Comment, Fill, GradientFill, PatternFill, Person, SheetColor,
    Sparkline, SparklineAxis, SparklineEmpty, SparklineGroup, SparklineType, ThreadedComment,
    Workbook, Worksheet,
};
use bo_odf::CellFill;

fn hex_of(wb: &Workbook, c: Option<&SheetColor>) -> Option<String> {
    let c = bo_sheet::color::resolve_color(c?, wb.theme.as_ref())?;
    Some(format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2))
}

/// `a` over `b` with weight `share`.
fn mix(a: &str, b: &str, share: f64) -> String {
    let channel = |s: &str, i: usize| {
        s.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .map_or(0.0, f64::from)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [r, g, bl] =
        [0, 2, 4].map(|i| (channel(a, i) * share + channel(b, i) * (1.0 - share)).round() as u8);
    format!("{r:02X}{g:02X}{bl:02X}")
}

/// How much of a pattern (§18.18.55 ST_PatternType) its foreground colour covers.
fn coverage(kind: &str) -> f64 {
    match kind {
        "gray0625" => 0.0625,
        "gray125" => 0.125,
        "lightGray" | "lightHorizontal" | "lightVertical" | "lightDown" | "lightUp" => 0.25,
        "lightGrid" | "lightTrellis" => 0.4,
        "darkGray" | "darkTrellis" => 0.75,
        _ => 0.5,
    }
}

/// The pattern or gradient of cell format `style`, with the one colour nearest to it.
pub(super) fn fill_to_ods(wb: &Workbook, style: u32) -> Option<(CellFill, String)> {
    let xf = wb.styles.xf(style)?;
    match wb.styles.fills.get(xf.fill_id as usize)? {
        Fill::Pattern(p) => {
            let kind = p
                .pattern
                .as_deref()
                .filter(|k| !matches!(*k, "none" | "solid"))?;
            let (fg, bg) = (hex_of(wb, p.fg.as_ref()), hex_of(wb, p.bg.as_ref()));
            // Without colours: black on white (§18.8.32).
            let shown = mix(
                fg.as_deref().unwrap_or("000000"),
                bg.as_deref().unwrap_or("FFFFFF"),
                coverage(kind),
            );
            Some((CellFill::Pattern(kind.to_owned(), fg, bg), shown))
        }
        Fill::Gradient(g) => {
            let stops: Vec<(f64, String)> = g
                .stops
                .iter()
                .filter_map(|(p, c)| Some((*p, hex_of(wb, Some(c))?)))
                .collect();
            let shown = mix(&stops.first()?.1, &stops.last()?.1, 0.5);
            let fill = CellFill::Gradient {
                path: g.kind.as_deref() == Some("path"),
                degree: g.degree,
                focus: [g.left, g.right, g.top, g.bottom],
                stops,
            };
            Some((fill, shown))
        }
    }
}

/// The inverse of [`fill_to_ods`].
pub(super) fn fill_from_ods(f: &CellFill) -> Fill {
    let color = |c: &Option<String>| c.as_deref().map(SheetColor::rgb);
    match f {
        CellFill::Pattern(kind, fg, bg) => Fill::Pattern(PatternFill {
            pattern: Some(if PATTERNS.contains(&kind.as_str()) {
                kind.clone()
            } else {
                "solid".to_owned()
            }),
            fg: color(fg),
            bg: color(bg),
        }),
        CellFill::Gradient {
            path,
            degree,
            focus: [left, right, top, bottom],
            stops,
        } => Fill::Gradient(GradientFill {
            kind: path.then(|| "path".to_owned()),
            degree: *degree,
            left: *left,
            right: *right,
            top: *top,
            bottom: *bottom,
            stops: stops
                .iter()
                .map(|(p, c)| (*p, SheetColor::rgb(c)))
                .collect(),
        }),
    }
}

/// §18.18.55 ST_PatternType.
const PATTERNS: [&str; 19] = [
    "none",
    "solid",
    "mediumGray",
    "darkGray",
    "lightGray",
    "darkHorizontal",
    "darkVertical",
    "darkDown",
    "darkUp",
    "darkGrid",
    "darkTrellis",
    "lightHorizontal",
    "lightVertical",
    "lightDown",
    "lightUp",
    "lightGrid",
    "lightTrellis",
    "gray125",
    "gray0625",
];

/// [MS-XLSX] x14:sparklineGroups → `calcext:sparkline-groups`.
pub(super) fn sparklines_to_ods(wb: &Workbook, ws: &Worksheet) -> Vec<bo_odf::SparklineGroup> {
    let address = |r: &str| Some(bo_odf::a1_to_odf_ranges(r, &ws.name)).filter(|a| !a.is_empty());
    let axis = |a: SparklineAxis| {
        match a {
            SparklineAxis::Individual => "individual",
            SparklineAxis::Group => "group",
            SparklineAxis::Custom => "custom",
        }
        .to_owned()
    };
    ws.sparkline_groups
        .iter()
        .map(|g| {
            // In the order of `bo_odf::SPARKLINE_FLAGS`.
            let on = [
                g.date_axis,
                g.markers,
                g.high,
                g.low,
                g.first,
                g.last,
                g.negative,
                g.display_x_axis,
                g.display_hidden,
                g.right_to_left,
            ];
            let c = &g.colors;
            bo_odf::SparklineGroup {
                kind: match g.kind {
                    SparklineType::Line => "line",
                    SparklineType::Column => "column",
                    SparklineType::Stacked => "stacked",
                }
                .to_owned(),
                empty_as: match g.empty_as {
                    SparklineEmpty::Gap => "gap",
                    SparklineEmpty::Zero => "zero",
                    SparklineEmpty::Span => "span",
                }
                .to_owned(),
                line_width: g.line_weight,
                flags: bo_odf::SPARKLINE_FLAGS
                    .iter()
                    .zip(on)
                    .filter(|(_, on)| *on)
                    .map(|(n, _)| *n)
                    .collect(),
                axis: [axis(g.min_axis), axis(g.max_axis)],
                manual: [g.manual_min, g.manual_max],
                // In the order of `bo_odf::SPARKLINE_COLORS`.
                colors: [
                    &c.series,
                    &c.negative,
                    &c.axis,
                    &c.markers,
                    &c.first,
                    &c.last,
                    &c.high,
                    &c.low,
                ]
                .map(|c| hex_of(wb, c.as_ref())),
                date_range: g.date_range.as_deref().and_then(address),
                sparklines: g
                    .sparklines
                    .iter()
                    .filter_map(|s| {
                        Some((
                            address(&s.location.to_string())?,
                            s.formula.as_deref().and_then(address),
                        ))
                    })
                    .collect(),
            }
        })
        .collect()
}

/// The inverse of [`sparklines_to_ods`].
pub(super) fn sparklines_from_ods(os: &bo_odf::Sheet) -> Vec<SparklineGroup> {
    let range = |r: &str| Some(bo_odf::odf_to_a1_ranges(r, &os.name)).filter(|a| !a.is_empty());
    let axis = |a: &str| match a {
        "group" => SparklineAxis::Group,
        "custom" => SparklineAxis::Custom,
        _ => SparklineAxis::Individual,
    };
    os.sparklines
        .iter()
        .map(|g| {
            let on = |n: &str| g.flags.contains(&n);
            let [series, negative, axis_color, markers, first, last, high, low] = g
                .colors
                .each_ref()
                .map(|c| c.as_deref().map(SheetColor::rgb));
            let date_range = g.date_range.as_deref().and_then(range);
            SparklineGroup {
                kind: match g.kind.as_str() {
                    "column" => SparklineType::Column,
                    "stacked" => SparklineType::Stacked,
                    _ => SparklineType::Line,
                },
                empty_as: match g.empty_as.as_str() {
                    "gap" => SparklineEmpty::Gap,
                    "span" => SparklineEmpty::Span,
                    _ => SparklineEmpty::Zero,
                },
                line_weight: g.line_width.filter(|w| *w > 0.0),
                date_axis: on("date-axis") && date_range.is_some(),
                date_range,
                markers: on("markers"),
                high: on("high"),
                low: on("low"),
                first: on("first"),
                last: on("last"),
                negative: on("negative"),
                display_x_axis: on("display-x-axis"),
                display_hidden: on("display-hidden"),
                right_to_left: on("right-to-left"),
                min_axis: axis(&g.axis[0]),
                max_axis: axis(&g.axis[1]),
                manual_min: g.manual[0],
                manual_max: g.manual[1],
                colors: bo_model::sheet::SparklineColors {
                    series,
                    negative,
                    axis: axis_color,
                    markers,
                    first,
                    last,
                    high,
                    low,
                },
                sparklines: g
                    .sparklines
                    .iter()
                    .filter_map(|(cell, data)| {
                        let (_, a1) = bo_odf::odf_ranges(cell).into_iter().next()?;
                        Some(Sparkline {
                            formula: data.as_deref().and_then(range),
                            location: CellRange::parse(&a1)?.first,
                        })
                    })
                    .collect(),
                attrs: Vec::new(),
            }
        })
        .filter(|g| !g.sparklines.is_empty())
        .collect()
}

/// The thread at `cell` ([MS-XLSX] CT_ThreadedComment), first comment first.
pub(super) fn thread_to_ods(
    wb: &Workbook,
    ws: &Worksheet,
    cell: CellRef,
) -> Vec<bo_odf::ThreadComment> {
    let mut list: Vec<&ThreadedComment> = ws
        .threaded_comments
        .iter()
        .filter(|c| c.cell == cell)
        .collect();
    list.sort_by_key(|c| c.parent_id.is_some());
    if list.first().is_none_or(|c| c.parent_id.is_some()) {
        return Vec::new();
    }
    list.into_iter()
        .map(|c| {
            let person = wb.persons.iter().find(|p| p.id == c.person_id);
            bo_odf::ThreadComment {
                id: c.id.clone(),
                parent: c.parent_id.clone(),
                person_id: c.person_id.clone(),
                author: person.map(|p| p.display_name.clone()).unwrap_or_default(),
                user_id: person.and_then(|p| p.user_id.clone()),
                provider_id: person.and_then(|p| p.provider_id.clone()),
                date: c.date.clone(),
                done: c.done,
                text: c.text.clone(),
                stand_in: (ws.comments.iter())
                    .find(|n| c.parent_id.is_none() && n.cell == cell && n.is_thread())
                    .map(Comment::plain)
                    .filter(|t| *t != c.text),
            }
        })
        .collect()
}

/// What a thread says in one note: the first comment, then every reply after its author.
pub(super) fn talk(thread: &[bo_odf::ThreadComment]) -> Option<String> {
    let (first, replies) = thread.split_first()?;
    let mut out = first.text.clone();
    for r in replies {
        out.push('\n');
        if !r.author.is_empty() {
            out.push_str(&r.author);
            out.push_str(": ");
        }
        out.push_str(&r.text);
    }
    Some(out)
}

/// Notes that keep the comments of a thread → the thread, its authors and the note that stands
/// for it ([MS-XLSX]: by `tc=<id>`). A note whose text says something else than its comments
/// was edited by a program that does not know them: it stays a note.
pub(super) fn threads_from_ods(os: &bo_odf::Sheet, wb: &mut Workbook, ws: &mut Worksheet) {
    for n in &os.comments {
        let Some(root) = n.thread.first() else {
            continue;
        };
        let ids: Vec<&str> = n.thread.iter().map(|c| c.id.as_str()).collect();
        let sound = root.parent.is_none()
            && n.thread[1..]
                .iter()
                .all(|c| c.parent.as_deref() == Some(&root.id))
            && ids.iter().all(|i| is_guid(i))
            && n.thread.iter().all(|c| is_guid(&c.person_id))
            && ws
                .threaded_comments
                .iter()
                .all(|c| !ids.contains(&c.id.as_str()));
        let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !sound || talk(&n.thread).map(|t| words(&t)) != Some(words(&n.text)) {
            continue;
        }
        let cell = CellRef::new(n.row, n.col);
        for c in &n.thread {
            if wb.persons.iter().all(|p| p.id != c.person_id) {
                wb.persons.push(Person {
                    id: c.person_id.clone(),
                    display_name: c.author.clone(),
                    user_id: c.user_id.clone(),
                    provider_id: c.provider_id.clone(),
                });
            }
            ws.threaded_comments.push(ThreadedComment {
                id: c.id.clone(),
                cell,
                person_id: c.person_id.clone(),
                date: c.date.clone(),
                parent_id: c.parent.clone(),
                text: c.text.clone(),
                done: c.done,
                ..ThreadedComment::default()
            });
        }
        if let Some(note) = ws.comments.iter_mut().find(|x| x.cell == cell) {
            *note = Comment {
                author: format!("tc={}", root.id),
                text: vec![bo_model::sheet::TextRun {
                    text: root.stand_in.as_ref().unwrap_or(&root.text).clone(),
                    font: None,
                }],
                ..note.clone()
            };
        }
    }
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` (ST_Guid).
fn is_guid(s: &str) -> bool {
    let s = s.as_bytes();
    s.len() == 38
        && s.iter().enumerate().all(|(i, c)| match i {
            0 => *c == b'{',
            37 => *c == b'}',
            9 | 14 | 19 | 24 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The row below table `ti` is its totals row (§18.5.1.2 totalsRowCount): what its cells say
/// tells each column's label, function or formula (§18.5.1.3).
pub(super) fn totals_from_ods(ws: &mut Worksheet, ti: usize) {
    let Some(mut t) = ws.tables.get(ti).cloned() else {
        return;
    };
    let row = t.range.last.row + 1;
    let taken = ws.tables.iter().enumerate().any(|(k, o)| {
        k != ti
            && (o.range.first.row..=o.range.last.row).contains(&row)
            && o.range.first.col <= t.range.last.col
            && t.range.first.col <= o.range.last.col
    });
    if row >= bo_model::sheet::MAX_ROWS || taken {
        return;
    }
    let first = t.range.first.col;
    for (col, c) in (first..=t.range.last.col).zip(&mut t.columns) {
        let Some(cell) = ws.cells.get(&(row, col)) else {
            continue;
        };
        match (&cell.formula, &cell.value) {
            (Some(f), _) => {
                let function = bo_sheet::table::TOTAL_FUNCTIONS.iter().find(|n| {
                    bo_sheet::table::subtotal_code(n).is_some_and(|code| {
                        f.text
                            .strip_prefix(&format!("SUBTOTAL({code},"))
                            .and_then(|r| r.strip_suffix(')'))
                            .is_some_and(|arg| arg.ends_with(&format!("[{}]", c.name)))
                    })
                });
                if let Some(n) = function {
                    c.totals_row_function = Some((*n).to_owned());
                } else {
                    c.totals_row_function = Some("custom".to_owned());
                    c.totals_row_formula = Some(f.text.clone());
                }
            }
            (None, CellValue::Text(s)) if !s.is_empty() => {
                c.totals_row_label = Some(s.clone());
            }
            _ => {}
        }
    }
    t.range.last.row = row;
    t.totals_row_count = Some(1);
    t.totals_row_shown = Some(true);
    ws.tables[ti] = t;
}
