//! What a workbook has and ODF does not, in the `.ods`: sparklines in LibreOffice's `calcext:`
//! elements, pattern and gradient cell fills and comment threads in BlueOffice's own `bo:`
//! names beside the plain ODF form (a colour, an annotation) that other programs read.

use crate::dom::{escape, Element};
use crate::ns::{BO, CALCEXT};
use crate::units::fmt_num;
use std::fmt::Write as _;

/// Longest lists read of one element.
const MAX_ITEMS: usize = 100_000;

/// A cell fill that is not one colour (ECMA-376 Part 1, §18.8.32 / §18.8.24); the style's
/// `background` is then the one colour other programs show.
#[derive(Debug, Clone, PartialEq)]
pub enum CellFill {
    /// A pattern (§18.18.55 name) of the first colour over the second (`RRGGBB`).
    Pattern(String, Option<String>, Option<String>),
    /// A gradient.
    Gradient {
        /// `path`: from a rectangle outwards; else linear.
        path: bool,
        /// Angle of a linear gradient, degrees.
        degree: Option<f64>,
        /// Left, right, top and bottom of the inner rectangle of a path (0–1).
        focus: [Option<f64>; 4],
        /// Position (0–1) and colour (`RRGGBB`).
        stops: Vec<(f64, String)>,
    },
}

fn hex(v: &str) -> Option<String> {
    let h = v.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

/// The `bo:` attributes of a fill on `style:table-cell-properties`.
pub(crate) fn write_fill(out: &mut String, f: &CellFill) {
    match f {
        CellFill::Pattern(kind, fg, bg) => {
            let _ = write!(out, r#" bo:fill-pattern="{}""#, escape(kind));
            for (name, c) in [("fill-color", fg), ("fill-background-color", bg)] {
                if let Some(c) = c {
                    let _ = write!(out, r##" bo:{name}="#{}""##, escape(c));
                }
            }
        }
        CellFill::Gradient {
            path,
            degree,
            focus,
            stops,
        } => {
            let _ = write!(
                out,
                r#" bo:fill-gradient="{}""#,
                if *path { "path" } else { "linear" }
            );
            if let Some(d) = degree {
                let _ = write!(out, r#" bo:fill-gradient-angle="{}""#, fmt_num(*d, 4));
            }
            if focus.iter().any(Option::is_some) {
                let f: Vec<String> = focus
                    .iter()
                    .map(|v| v.map_or_else(|| "-".to_owned(), |v| fmt_num(v, 6)))
                    .collect();
                let _ = write!(out, r#" bo:fill-gradient-focus="{}""#, f.join(" "));
            }
            let s: Vec<String> = stops
                .iter()
                .map(|(p, c)| format!("{} #{}", fmt_num(*p, 6), escape(c)))
                .collect();
            let _ = write!(out, r#" bo:fill-gradient-stops="{}""#, s.join(" "));
        }
    }
}

/// The fill of a `style:table-cell-properties`, when it has more than a colour.
pub(crate) fn read_fill(e: &Element) -> Option<CellFill> {
    let own = |n: &str| e.attr(BO, n);
    let num = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite());
    if let Some(kind) = own("fill-pattern") {
        return Some(CellFill::Pattern(
            kind.to_owned(),
            own("fill-color").and_then(hex),
            own("fill-background-color").and_then(hex),
        ));
    }
    let kind = own("fill-gradient")?;
    let words: Vec<&str> = own("fill-gradient-stops")?.split_whitespace().collect();
    let stops: Vec<(f64, String)> = words
        .chunks_exact(2)
        .take(256)
        .filter_map(|w| Some((num(w[0])?.clamp(0.0, 1.0), hex(w[1])?)))
        .collect();
    let mut focus = [None; 4];
    for (f, w) in focus.iter_mut().zip(
        own("fill-gradient-focus")
            .unwrap_or_default()
            .split_whitespace(),
    ) {
        *f = num(w);
    }
    (stops.len() > 1).then(|| CellFill::Gradient {
        path: kind == "path",
        degree: own("fill-gradient-angle").and_then(num),
        focus,
        stops,
    })
}

/// Sparklines sharing their settings (`calcext:sparkline-group`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SparklineGroup {
    /// `line`, `column` or `stacked`.
    pub kind: String,
    /// `gap`, `zero` or `span`.
    pub empty_as: String,
    /// Line width, pt.
    pub line_width: Option<f64>,
    /// The switches that are on, by attribute name ([`SPARKLINE_FLAGS`]).
    pub flags: Vec<&'static str>,
    /// `individual`, `group` or `custom` for the lower and the upper bound.
    pub axis: [String; 2],
    /// The custom lower and upper bound.
    pub manual: [Option<f64>; 2],
    /// Colours (`RRGGBB`) in the order of [`SPARKLINE_COLORS`].
    pub colors: [Option<String>; 8],
    /// The dates of a date axis (ODF range address), which `calcext` has no attribute for.
    pub date_range: Option<String>,
    /// Cell address and data range address of each.
    pub sparklines: Vec<(String, Option<String>)>,
}

/// The switches of a sparkline group.
pub const SPARKLINE_FLAGS: [&str; 10] = [
    "date-axis",
    "markers",
    "high",
    "low",
    "first",
    "last",
    "negative",
    "display-x-axis",
    "display-hidden",
    "right-to-left",
];

/// The colours of a sparkline group.
pub const SPARKLINE_COLORS: [&str; 8] = [
    "series", "negative", "axis", "markers", "first", "last", "high", "low",
];

/// `calcext:sparkline-groups` of a table.
pub(crate) fn write_sparklines(out: &mut String, groups: &[SparklineGroup]) {
    if groups.is_empty() {
        return;
    }
    out.push_str("<calcext:sparkline-groups>");
    for g in groups {
        let _ = write!(
            out,
            r#"<calcext:sparkline-group calcext:id="{{00000000-0000-0000-0000-000000000000}}" calcext:type="{}""#,
            escape(&g.kind)
        );
        if let Some(w) = g.line_width {
            let _ = write!(out, r#" calcext:line-width="{}pt""#, fmt_num(w, 3));
        }
        if !g.empty_as.is_empty() {
            let _ = write!(
                out,
                r#" calcext:display-empty-cells-as="{}""#,
                escape(&g.empty_as)
            );
        }
        for f in &g.flags {
            let _ = write!(out, r#" calcext:{f}="true""#);
        }
        for (name, v) in ["min-axis-type", "max-axis-type"].iter().zip(&g.axis) {
            if !v.is_empty() {
                let _ = write!(out, r#" calcext:{name}="{}""#, escape(v));
            }
        }
        for (name, v) in ["manual-min", "manual-max"].iter().zip(g.manual) {
            if let Some(v) = v {
                let _ = write!(out, r#" calcext:{name}="{v}""#);
            }
        }
        for (name, c) in SPARKLINE_COLORS.iter().zip(&g.colors) {
            if let Some(c) = c {
                let _ = write!(out, r##" calcext:color-{name}="#{}""##, escape(c));
            }
        }
        if let Some(r) = &g.date_range {
            let _ = write!(out, r#" bo:date-range="{}""#, escape(r));
        }
        out.push_str("><calcext:sparklines>");
        for (cell, data) in &g.sparklines {
            let _ = write!(
                out,
                r#"<calcext:sparkline calcext:cell-address="{}""#,
                escape(cell)
            );
            if let Some(d) = data {
                let _ = write!(out, r#" calcext:data-range="{}""#, escape(d));
            }
            out.push_str("/>");
        }
        out.push_str("</calcext:sparklines></calcext:sparkline-group>");
    }
    out.push_str("</calcext:sparkline-groups>");
}

/// The sparkline groups of a table.
pub(crate) fn read_sparklines(table: &Element) -> Vec<SparklineGroup> {
    let num = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite());
    let mut left = MAX_ITEMS;
    let mut out = Vec::new();
    for g in table
        .children_named(CALCEXT, "sparkline-groups")
        .flat_map(|l| l.children_named(CALCEXT, "sparkline-group"))
        .take(10_000)
    {
        let text = |n: &str| g.attr(CALCEXT, n).unwrap_or_default().to_owned();
        let flag = |n: &str| g.attr(CALCEXT, n) == Some("true");
        let sparklines: Vec<_> = g
            .children_named(CALCEXT, "sparklines")
            .flat_map(|l| l.children_named(CALCEXT, "sparkline"))
            .filter_map(|s| {
                Some((
                    s.attr(CALCEXT, "cell-address")?.to_owned(),
                    s.attr(CALCEXT, "data-range").map(str::to_owned),
                ))
            })
            .take(left)
            .collect();
        left -= sparklines.len();
        out.push(SparklineGroup {
            kind: text("type"),
            empty_as: text("display-empty-cells-as"),
            line_width: g
                .attr(CALCEXT, "line-width")
                .and_then(crate::units::parse_length)
                .map(|t| f64::from(t.0) / 20.0),
            flags: SPARKLINE_FLAGS
                .iter()
                .copied()
                .filter(|n| flag(n))
                .collect(),
            axis: [text("min-axis-type"), text("max-axis-type")],
            manual: [
                g.attr(CALCEXT, "manual-min").and_then(num),
                g.attr(CALCEXT, "manual-max").and_then(num),
            ],
            colors: SPARKLINE_COLORS.map(|n| g.attr(CALCEXT, &format!("color-{n}")).and_then(hex)),
            date_range: g.attr(BO, "date-range").map(str::to_owned),
            sparklines,
        });
    }
    out
}

/// One comment of a thread ([MS-XLSX] threaded comments): beside the annotation that says the
/// whole talk, empty `bo:comment` elements keep who said what.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThreadComment {
    /// Id of the comment.
    pub id: String,
    /// The first comment of the thread; `None` for that one.
    pub parent: Option<String>,
    /// Id, name, account and provider of the author.
    pub person_id: String,
    /// Display name.
    pub author: String,
    /// Account.
    pub user_id: Option<String>,
    /// Provider of the account.
    pub provider_id: Option<String>,
    /// When (xsd:dateTime).
    pub date: Option<String>,
    /// The thread is resolved.
    pub done: bool,
    /// What it says.
    pub text: String,
    /// Of the first comment: what the note standing for the thread says in the workbook, when
    /// that is something else.
    pub stand_in: Option<String>,
}

/// The `bo:comment`s of an annotation.
pub(crate) fn write_thread(out: &mut String, thread: &[ThreadComment]) {
    for c in thread {
        out.push_str("<bo:comment");
        for (name, v) in [
            ("id", Some(&c.id)),
            ("parent", c.parent.as_ref()),
            ("person-id", Some(&c.person_id)),
            ("author", Some(&c.author)),
            ("user-id", c.user_id.as_ref()),
            ("provider-id", c.provider_id.as_ref()),
            ("date", c.date.as_ref()),
            ("text", Some(&c.text)),
            ("stand-in", c.stand_in.as_ref()),
        ] {
            if let Some(v) = v {
                let v = escape(v)
                    .replace('\r', "&#13;")
                    .replace('\n', "&#10;")
                    .replace('\t', "&#9;");
                let _ = write!(out, r#" bo:{name}="{v}""#);
            }
        }
        if c.done {
            out.push_str(r#" bo:done="true""#);
        }
        out.push_str("/>");
    }
}

/// The thread of an annotation, when it has one.
pub(crate) fn read_thread(note: &Element) -> Vec<ThreadComment> {
    note.children_named(BO, "comment")
        .take(1000)
        .filter_map(|c| {
            let own = |n: &str| c.attr(BO, n).map(str::to_owned);
            Some(ThreadComment {
                id: own("id")?,
                parent: own("parent"),
                person_id: own("person-id")?,
                author: own("author").unwrap_or_default(),
                user_id: own("user-id"),
                provider_id: own("provider-id"),
                date: own("date"),
                done: c.attr(BO, "done") == Some("true"),
                text: own("text")?,
                stand_in: own("stand-in"),
            })
        })
        .collect()
}
