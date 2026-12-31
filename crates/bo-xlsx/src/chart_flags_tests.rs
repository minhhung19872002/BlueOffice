//! Boolean elements of a chart part that a file leaves out or writes without `val`
//! (ECMA-376 Part 1, §21.2.2, CT_Boolean): all three reference apps take both for true. Files of
//! third-party libraries often leave out `varyColors`, `delete`, `roundedCorners` and `overlay`.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use crate::chart::parse_chart_space;
use crate::chart_write::chart_space_xml;
use bo_model::sheet::{Chart, ChartKind, ChartPlot, ChartSeries};

const NAMED: &str =
    "<c:tx><c:strRef><c:f>S!$B$1</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>";
const TITLE: &str = "<c:tx><c:rich><a:p><a:r><a:t>Title</a:t></a:r></a:p></c:rich></c:tx>";

/// How a boolean element of this name is written.
type Write<'a> = &'a dyn Fn(&str) -> String;

/// A column chart of one series; `title` holds the content of its title element.
fn part(set: &dyn Fn(&str) -> String, title: Option<&str>, ser: &str) -> Chart {
    let title = title.map_or_else(String::new, |t| {
        format!("<c:title>{t}{}</c:title>", set("overlay"))
    });
    let axis = |tag: &str, id: u32, other: u32| {
        format!(
            "<c:{tag}><c:axId val=\"{id}\"/>{}<c:crossAx val=\"{other}\"/></c:{tag}>",
            set("delete")
        )
    };
    let xml = format!(
        "<c:chartSpace xmlns:c=\"c\" xmlns:a=\"a\">{}<c:chart>{title}{}<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{ser}<c:val><c:numLit><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>{}{}</c:plotArea><c:legend>{}</c:legend></c:chart></c:chartSpace>",
        set("roundedCorners"),
        set("autoTitleDeleted"),
        set("varyColors"),
        axis("catAx", 1, 2),
        axis("valAx", 2, 1),
        set("overlay"),
    );
    parse_chart_space(xml.as_bytes(), "/c.xml").unwrap()
}

fn flags(c: &Chart) -> [bool; 6] {
    [
        c.plots[0].vary_colors,
        c.axes.cat.deleted,
        c.axes.val.deleted,
        c.format.rounded,
        c.title_overlay,
        c.legend_overlay,
    ]
}

#[test]
fn missing_booleans_are_true_and_are_written_out() {
    let absent = |_: &str| String::new();
    let bare = |n: &str| format!("<c:{n}/>");
    let off = |n: &str| format!("<c:{n} val=\"0\"/>");
    let on = |n: &str| format!("<c:{n} val=\"1\"/>");
    let states: [(Write<'_>, bool); 4] =
        [(&absent, true), (&bare, true), (&on, true), (&off, false)];
    for (set, want) in states {
        let c = part(set, Some(TITLE), NAMED);
        assert_eq!(flags(&c), [want; 6]);
        // Written by us they are all there, so the look no longer rests on a default.
        let xml = chart_space_xml(&c);
        let v = u8::from(want);
        let count = |n: &str| xml.matches(&format!("<c:{n} val=\"{v}\"/>")).count();
        assert_eq!(count("varyColors"), 1, "{xml}");
        assert_eq!(count("roundedCorners"), 1, "{xml}");
        assert_eq!(count("delete"), 2, "{xml}");
        assert_eq!(count("overlay"), 2, "{xml}");
        let back = parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert_eq!(flags(&back), [want; 6]);
        assert_eq!(chart_space_xml(&back), xml);
    }
}

#[test]
fn titles_without_text_follow_the_reference() {
    let absent = |_: &str| String::new();
    let off = |n: &str| format!("<c:{n} val=\"0\"/>");
    let shown = |c: &Chart| (c.auto_title, c.title.clone());
    let default = Some("Chart Title".to_owned());
    // An empty title: the name of the series, the default text once the automatic one is deleted.
    assert_eq!(shown(&part(&absent, Some(""), NAMED)), (false, default));
    assert_eq!(shown(&part(&off, Some(""), NAMED)), (true, None));
    // No title: that name too unless it is deleted or there is none.
    assert_eq!(shown(&part(&absent, None, NAMED)), (false, None));
    assert_eq!(shown(&part(&off, None, NAMED)), (true, None));
    assert_eq!(shown(&part(&off, None, "")), (false, None));
}

#[test]
fn labels_show_what_they_do_not_switch_off() {
    let off = |n: &str| format!("<c:{n} val=\"0\"/>");
    let labels = |xml: &str| {
        let ser = format!("{NAMED}<c:dLbls>{xml}</c:dLbls>");
        let l = part(&off, None, &ser).plots[0].series[0]
            .labels
            .clone()
            .unwrap_or_default();
        [l.value, l.percent, l.category, l.series]
    };
    assert_eq!(labels("<c:showVal val=\"1\"/>"), [true; 4]);
    assert_eq!(labels(""), [true; 4]);
    assert_eq!(labels("<c:delete val=\"1\"/>"), [false; 4]);
    assert_eq!(
        labels("<c:showVal/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/>"),
        [true, false, false, false]
    );
}

#[test]
fn varied_colours_are_written_for_the_points() {
    let one = |kind: ChartKind, vary: bool| {
        let c = Chart {
            plots: vec![ChartPlot {
                kind,
                vary_colors: vary,
                series: vec![ChartSeries {
                    values: vec![Some(1.0), Some(2.0)],
                    ..ChartSeries::default()
                }],
                ..ChartPlot::default()
            }],
            ..Chart::default()
        };
        chart_space_xml(&c)
    };
    // Bars: a colour for each point, none for the series; a pie of one colour stays one.
    assert_eq!(one(ChartKind::Bar, true).matches("<c:dPt>").count(), 2);
    assert_eq!(one(ChartKind::Bar, false).matches("<c:dPt>").count(), 0);
    let pie = one(ChartKind::Pie, false);
    let colours: Vec<&str> = pie.split("<c:dPt>").skip(1).collect();
    let fill = |s: &str| s[s.find("<c:spPr>").unwrap()..s.find("</c:spPr>").unwrap()].to_owned();
    assert_eq!(fill(colours[0]), fill(colours[1]));
    // A line does not name a colour then, only its width.
    let (varied, plain) = (one(ChartKind::Line, true), one(ChartKind::Line, false));
    assert!(varied.contains("cap=\"rnd\"><a:round/>") && !plain.contains("cap=\"rnd\"><a:round/>"));
}

/// Titles on 22 parts opened in the reference spreadsheet and presentation apps, sizes and weights
/// read from their vector exports: with default run properties, or without text, they are bold and
/// take their size from the chart, else 18 pt and plain.
#[test]
fn titles_take_what_they_leave_out_from_the_chart() {
    const STYLE: &str = "<mc:AlternateContent xmlns:mc=\"m\"><mc:Choice Requires=\"c14\"><c14:style xmlns:c14=\"s\" val=\"102\"/></mc:Choice><mc:Fallback><c:style val=\"2\"/></mc:Fallback></mc:AlternateContent>";
    const DEFAULTS: &str = "<a:pPr><a:defRPr/></a:pPr>";
    const TEXT: &str = "<c:txPr><a:p><a:pPr><a:defRPr sz=\"1400\"/></a:pPr></a:p></c:txPr>";
    let title = |ppr: &str, rpr: &str| {
        format!("<c:title><c:tx><c:rich><a:p>{ppr}<a:r><a:rPr{rpr}/><a:t>T</a:t></a:r></a:p></c:rich></c:tx></c:title>")
    };
    let read = |style: &str, title: &str, axis: &str, text: &str| {
        let xml = format!(
            "<c:chartSpace xmlns:c=\"c\" xmlns:a=\"a\">{style}<c:chart>{title}<c:plotArea><c:barChart><c:barDir val=\"col\"/><c:ser><c:idx val=\"0\"/></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:catAx><c:axId val=\"1\"/>{axis}<c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:crossAx val=\"1\"/></c:valAx></c:plotArea></c:chart>{text}</c:chartSpace>"
        );
        parse_chart_space(xml.as_bytes(), "/c.xml").unwrap()
    };
    let empty = "<c:title/>".to_owned();
    for (style, title, text, want) in [
        (STYLE, title("", ""), "", (None, false)),
        ("", title("", ""), "", (None, false)),
        (STYLE, title("", ""), TEXT, (None, false)),
        (STYLE, title("<a:pPr/>", ""), "", (None, false)),
        (STYLE, title(DEFAULTS, ""), "", (Some(1_800), true)),
        ("", title(DEFAULTS, ""), "", (Some(1_000), true)),
        (STYLE, title(DEFAULTS, ""), TEXT, (Some(1_680), true)),
        ("", title(DEFAULTS, ""), TEXT, (Some(1_680), true)),
        ("", title(DEFAULTS, " sz=\"2400\""), "", (Some(2_400), true)),
        ("", title(DEFAULTS, " b=\"0\""), "", (Some(1_000), false)),
        (STYLE, empty.clone(), "", (Some(1_800), true)),
        ("", empty.clone(), "", (Some(1_000), true)),
        ("", empty, TEXT, (Some(1_680), true)),
    ] {
        let c = read(style, &title, "", text);
        assert_eq!((c.format.title_size, c.format.title_bold), want, "{title}");
        assert_eq!(c.format.tinted, !style.is_empty());
        // The look is kept when we write the part.
        let xml = chart_space_xml(&c);
        let back = parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert_eq!(back.format.tinted, c.format.tinted);
        assert_eq!(back.format.title_bold, c.format.title_bold, "{xml}");
        if c.title.is_some() {
            let size = |c: &Chart| c.format.title_size.unwrap_or(1_800);
            assert_eq!(size(&back), size(&c), "{xml}");
        }
    }
    // A plain title is written with default run properties that say what it is, whatever the text of
    // the chart: without them the reference spreadsheet saves no `.ods`.
    for text in ["", TEXT, "<c:txPr><a:p><a:pPr><a:defRPr><a:latin typeface=\"Times New Roman\"/></a:defRPr></a:pPr></a:p></c:txPr>"] {
        let c = read("", &title("", ""), &title("", " b=\"1\""), text);
        let xml = chart_space_xml(&c);
        for b in [0, 1] {
            let own = format!("<a:p><a:pPr><a:defRPr sz=\"1800\" b=\"{b}\" i=\"0\" kern=\"0\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:latin typeface=\"Arial\"/></a:defRPr></a:pPr><a:r>");
            assert!(xml.contains(&own), "{xml}");
        }
        let back = parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert_eq!(back.format.title_plain, c.format.title_plain, "{xml}");
        assert_eq!(back.axes.cat.title_plain, c.axes.cat.title_plain);
        assert_eq!((back.format.title_bold, back.axes.cat.title_bold), (false, true));
    }
    // An axis title is in the size of the chart's text.
    let axis = |ppr: &str, text: &str| {
        let c = read(STYLE, "", &title(ppr, ""), text);
        (c.axes.cat.title_size, c.axes.cat.title_bold)
    };
    assert_eq!(axis("", TEXT), (None, false));
    assert_eq!(axis(DEFAULTS, ""), (Some(1_000), true));
    assert_eq!(axis(DEFAULTS, TEXT), (Some(1_400), true));
}
