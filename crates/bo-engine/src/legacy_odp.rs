//! What an `.odp` deck says beside its shapes: its master pages as the masters of a `.pptx`
//! (`bo_pptx::build`), text as the difference from them, and charts.

use bo_odf::{OdpBackground, OdpChart, OdpDeck, OdpField, OdpLevel, OdpParagraph, OdpRun};
use bo_odf::{OdpFillPicture, OdpMaster, OdpSpacing};
use bo_pptx::build::{
    ChartSpec, LevelSpec, MasterSpec, Paint, ParaSpec, Picture, Placeholder, RunSpec, ShadowSpec,
    ShapeSpec, Spacing,
};

use crate::legacy_slides::{gradient_spec, shadow_spec};
use crate::slide_edit::chart::{self, ChartData, SeriesData};
use crate::slide_edit::chart_kinds::ComboSeries;

/// §19.392 presentation:class.
pub(crate) fn placeholder(class: Option<&str>) -> Option<Placeholder> {
    Some(match class? {
        "title" => Placeholder::Title,
        "subtitle" => Placeholder::SubTitle,
        "outline" | "text" | "object" | "graphic" | "chart" | "table" => Placeholder::Body,
        "date-time" => Placeholder::Date,
        "footer" => Placeholder::Footer,
        "page-number" => Placeholder::Number,
        _ => return None,
    })
}

pub(crate) fn fill_picture(p: &OdpFillPicture) -> Paint {
    let ((data, ext), tile) = p;
    Paint::Picture {
        picture: Picture {
            data: data.clone(),
            ext: ext.clone(),
        },
        tile: *tile,
    }
}

/// The fill of a shape beside its colour: a picture or a colour that lets through.
pub(crate) fn special_fill(s: &bo_odf::OdpShape) -> Option<Paint> {
    if let Some(p) = &s.fill_picture {
        return Some(fill_picture(p));
    }
    match (&s.fill, s.fill_opacity, &s.gradient, &s.hatch) {
        (bo_odf::Paint::Solid(c), Some(o), None, None) => Some(Paint::Clear(c.clone(), o)),
        _ => None,
    }
}

/// The formula of a frame as the text of a box.
pub(crate) fn equation(s: &bo_odf::OdpShape) -> Option<ParaSpec> {
    let zone = bo_math::mathml::from_mathml(s.math.as_deref()?.as_bytes())?;
    let nodes = bo_math::from_omml(&zone)?;
    // ECMA-376 Part 1, §22.1.2.78 oMathPara: the equation is a paragraph of its own.
    let omml = if zone.contains("<m:oMathPara") {
        zone
    } else {
        format!(
            r#"<m:oMathPara xmlns:m="{}">{zone}</m:oMathPara>"#,
            bo_math::omml::NS
        )
    };
    Some(ParaSpec {
        runs: vec![RunSpec {
            text: bo_math::to_linear(&nodes),
            omml: Some(omml),
            ..RunSpec::default()
        }],
        ..ParaSpec::default()
    })
}

fn background(b: &OdpBackground) -> Option<Paint> {
    b.picture
        .as_ref()
        .map(fill_picture)
        .or_else(|| {
            b.gradient
                .as_ref()
                .map(|g| Paint::Gradient(gradient_spec(g)))
        })
        .or_else(|| b.color.clone().map(Paint::Solid))
}

/// The masters of the deck; empty when its pages have none that says anything, for the
/// built-in one.
pub(crate) fn masters(
    deck: &OdpDeck,
    shapes: &dyn Fn(&[bo_odf::OdpShape]) -> Vec<ShapeSpec>,
) -> Vec<MasterSpec> {
    deck.masters
        .iter()
        .map(|m| {
            let font = |l: Option<&OdpLevel>| l.and_then(|l| l.run.font.clone());
            let levels = |l: &[OdpLevel]| -> Vec<LevelSpec> { l.iter().map(level).collect() };
            let title: Vec<LevelSpec> = m.title.iter().map(level).collect();
            MasterSpec {
                name: String::new(),
                major_font: font(m.title.as_ref()),
                minor_font: font(m.body.first()),
                background: background(&m.background),
                shapes: master_shapes(m, shapes),
                center_title: title.clone(),
                title,
                body: levels(&m.body),
                subtitle: levels(&m.subtitle),
                ..MasterSpec::default()
            }
        })
        .collect()
}

/// The shapes of a master: of its placeholders the place, not the sample text. A master page
/// has one for each layout, so a subtitle stands where the body does.
fn master_shapes(
    m: &OdpMaster,
    shapes: &dyn Fn(&[bo_odf::OdpShape]) -> Vec<ShapeSpec>,
) -> Vec<ShapeSpec> {
    let of = |s: &bo_odf::OdpShape| placeholder(s.class.as_deref());
    let has_body = m.shapes.iter().any(|s| of(s) == Some(Placeholder::Body));
    // The place of text is the one of the outline, before those of pictures and charts.
    let is_text = |s: &bo_odf::OdpShape| matches!(s.class.as_deref(), Some("outline" | "text"));
    let texts = m.shapes.iter().any(is_text);
    let list: Vec<_> = (m.shapes.iter())
        .filter(|s| !texts || is_text(s) || of(s) != Some(Placeholder::Body))
        .cloned()
        .collect();
    shapes(&list)
        .into_iter()
        .map(|mut s| {
            if s.placeholder == Some(Placeholder::SubTitle) && !has_body {
                s.placeholder = Some(Placeholder::Body);
            }
            if !matches!(s.placeholder, None | Some(Placeholder::Number)) {
                s.text.clear();
            }
            s
        })
        .filter(|s| s.placeholder != Some(Placeholder::SubTitle))
        .collect()
}

fn spacing(s: OdpSpacing) -> Spacing {
    match s {
        OdpSpacing::Percent(v) => Spacing::Percent(v),
        OdpSpacing::Points(v) => Spacing::Points(v),
    }
}

/// The formatting of a level in full.
fn level(l: &OdpLevel) -> LevelSpec {
    LevelSpec {
        para: ParaSpec {
            align: Some(l.paragraph.align.clone().unwrap_or_else(|| "l".into())),
            bullet: Some(l.paragraph.bullet),
            margin_left: Some(l.paragraph.margin_left.unwrap_or(0)),
            indent: Some(l.paragraph.indent.unwrap_or(0)),
            ..looks(&l.paragraph)
        },
        run: run(&l.run, &OdpRun::default(), &|_| None),
    }
}

/// Spacing and bullet of a paragraph.
pub(crate) fn looks(p: &OdpParagraph) -> ParaSpec {
    ParaSpec {
        line_spacing: p.line_spacing.map(spacing),
        space_before: p.space_before.map(spacing),
        space_after: p.space_after.map(spacing),
        bullet_char: p.bullet_char.clone().map(|c| (c, p.bullet_font.clone())),
        bullet_color: p.bullet_color.clone(),
        bullet_size: p.bullet_size.map(|v| v * 1000),
        ..ParaSpec::default()
    }
}

/// A run as far as it differs from `base`.
pub(crate) fn run(
    r: &OdpRun,
    base: &OdpRun,
    link_to: &dyn Fn(&String) -> Option<String>,
) -> RunSpec {
    RunSpec {
        text: r.text.clone(),
        bold: r.bold && !base.bold,
        italic: r.italic && !base.italic,
        underline: r.underline && !base.underline,
        regular: [
            base.bold && !r.bold,
            base.italic && !r.italic,
            base.underline && !r.underline,
        ],
        size: r.size.filter(|v| Some(*v) != base.size),
        color: r.color.clone().filter(|c| Some(c) != base.color.as_ref()),
        font: r.font.clone().filter(|f| Some(f) != base.font.as_ref()),
        link: r.link.as_ref().and_then(link_to),
        hover: None,
        strike: r.strike.as_deref().map(|s| {
            if s == "double" {
                "dblStrike"
            } else {
                "sngStrike"
            }
            .to_owned()
        }),
        highlight: r.highlight.clone(),
        caps: r.caps.clone(),
        spacing: r.spacing,
        omml: r.omml.clone(),
        baseline: r.position * 1000,
        shadow: r.shadow.as_ref().map(|(dx, dy, blur, color)| ShadowSpec {
            blur: *blur,
            ..shadow_spec(&bo_odf::OdpShadow {
                dx: *dx,
                dy: *dy,
                color: color.clone(),
                opacity: 100,
            })
        }),
        field: match r.field {
            Some(OdpField::PageNumber) => Some("slidenum".into()),
            Some(OdpField::Date) => Some("datetime1".into()),
            _ => None,
        },
    }
}

/// The levels placeholders of a page on `m` write with.
pub(crate) fn levels_of(m: &OdpMaster, placeholder: Option<Placeholder>) -> &[OdpLevel] {
    match placeholder {
        Some(Placeholder::Title | Placeholder::CenterTitle) => m.title.as_slice(),
        Some(Placeholder::SubTitle) => &m.subtitle,
        Some(Placeholder::Body) => &m.body,
        _ => &[],
    }
}

/// The paragraphs of a placeholder whose master has these levels.
pub(crate) fn paragraphs(
    paras: &[OdpParagraph],
    levels: &[OdpLevel],
    link_to: &dyn Fn(&String) -> Option<String>,
) -> Vec<ParaSpec> {
    let none = OdpLevel::default();
    paras
        .iter()
        .map(|p| {
            let base = levels
                .get(usize::from(p.level))
                .or(levels.last())
                .unwrap_or(&none);
            let b = &base.paragraph;
            // What is not said is 0 in this format, but would be the master's in the other.
            let len = |own: Option<i64>, base: Option<i64>| {
                let own = own.unwrap_or(0);
                (own != base.unwrap_or(0)).then_some(own)
            };
            let same_bullet = p.bullet == b.bullet
                && (!p.bullet
                    || (p.bullet_char == b.bullet_char
                        && p.bullet_color == b.bullet_color
                        && p.bullet_size == b.bullet_size));
            let own = looks(p);
            ParaSpec {
                runs: p.runs.iter().map(|r| run(r, &base.run, link_to)).collect(),
                level: p.level,
                // Not said is at the start, which the master may not be.
                align: Some(p.align.as_deref().unwrap_or("l"))
                    .filter(|a| *a != b.align.as_deref().unwrap_or("l"))
                    .map(str::to_owned),
                bullet: (!same_bullet).then_some(p.bullet),
                numbered: p.numbered,
                number_scheme: p.number_scheme.clone(),
                number_start: p.number_start,
                margin_left: len(p.margin_left, b.margin_left),
                indent: len(p.indent, b.indent),
                line_spacing: own
                    .line_spacing
                    .filter(|_| p.line_spacing != b.line_spacing),
                space_before: own
                    .space_before
                    .filter(|_| p.space_before != b.space_before),
                space_after: own.space_after.filter(|_| p.space_after != b.space_after),
                ..own
            }
        })
        .collect()
}

/// The chart of a frame as a chart part with its workbook; `None` for a kind there is none for.
pub(crate) fn chart_spec(o: &OdpChart) -> Option<ChartSpec> {
    let c = &o.chart;
    let first = c.series.first()?;
    // The X values of a scatter chart stand where others have their categories.
    let scatter = matches!(c.class.as_str(), "scatter" | "bubble");
    let labels = if scatter {
        first.domains.last()
    } else {
        c.categories.as_ref()
    };
    let mut data = ChartData {
        categories: labels
            .map(|r| o.cells(r).into_iter().map(|c| c.0).collect())
            .unwrap_or_default(),
        series: Vec::new(),
    };
    for s in &c.series {
        let name = s.label.as_ref().map(|l| o.cells(l));
        let values = s.values.as_ref().map(|r| o.cells(r)).unwrap_or_default();
        data.series.push(SeriesData {
            name: name
                .and_then(|n| n.into_iter().next())
                .map(|n| n.0)
                .unwrap_or_default(),
            values: values.into_iter().map(|c| c.1).collect(),
        });
    }
    let longest = data.series.iter().map(|s| s.values.len()).max()?;
    for i in data.categories.len()..longest {
        data.categories.push((i + 1).to_string());
    }
    let one = |class: &str| -> Option<String> {
        let name = match class {
            "bar" if c.vertical => "Bar",
            "bar" => "Column",
            "line" => "Line",
            "area" => "Area",
            "circle" => return Some("pie".into()),
            "ring" => return Some("doughnut".into()),
            "scatter" => return Some("scatter".into()),
            "radar" => return Some("radar".into()),
            "filled-radar" => return Some("radarFilled".into()),
            _ => return None,
        };
        Some(if c.percentage {
            format!("percent{name}")
        } else if c.stacked {
            format!("stacked{name}")
        } else {
            name.to_lowercase()
        })
    };
    let kind = one(&c.class)?;
    let combo: Option<Vec<ComboSeries>> = c
        .series
        .iter()
        .any(|s| s.class.is_some() || s.secondary)
        .then(|| {
            c.series
                .iter()
                .map(|s| {
                    Some(ComboSeries {
                        kind: one(s.class.as_ref().unwrap_or(&c.class))?,
                        secondary: s.secondary,
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .flatten();
    let legend = match c.legend.as_deref() {
        None => "none",
        Some("start" | "top-start" | "bottom-start") => "l",
        Some("top") => "t",
        Some("bottom") => "b",
        Some("top-end") => "tr",
        Some(_) => "r",
    };
    let new = |combo: Option<&[ComboSeries]>| {
        chart::new_chart(
            (&kind, combo),
            c.title.clone(),
            Some(legend),
            Some(data.clone()),
            None,
            bo_sheet::chart_style::LayoutTexts::default(),
            &chart::accents_of(None),
        )
    };
    let (mut out, data) = combo
        .as_deref()
        .and_then(|l| new(Some(l)).ok())
        .or_else(|| new(None).ok())?;
    chart::first_look(&mut out, Some(legend));
    let color = |c: &String| {
        u32::from_str_radix(c, 16)
            .ok()
            .map(bo_model::sheet::ChartColor::Rgb)
    };
    // The groups of a combination take the series out of their order: they know their names.
    for s in out.plots.iter_mut().flat_map(|p| &mut p.series) {
        let Some(i) = data
            .series
            .iter()
            .position(|d| Some(&d.name) == s.name.as_ref())
        else {
            continue;
        };
        let Some(own) = c.series.get(i) else { continue };
        s.fill = own.color.as_ref().and_then(color);
        if matches!(
            own.class.as_ref().unwrap_or(&c.class).as_str(),
            "line" | "scatter" | "radar"
        ) {
            s.line = s.fill.clone();
        }
        s.point_fills = o
            .points
            .get(i)
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(k, c)| Some((k, color(c.as_ref()?)?)))
            .filter(|(_, c)| Some(c) != s.fill.as_ref() || kind == "pie" || kind == "doughnut")
            .collect();
    }
    out.axes.cat.title = c.x_title.clone();
    out.axes.val.title = c.y_title.clone();
    Some(ChartSpec {
        workbook: chart::workbook(&data, scatter).ok()?,
        xml: chart::chart_xml(&out, "rId1"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_says_only_what_differs() {
        let base = OdpLevel {
            paragraph: OdpParagraph {
                bullet: true,
                margin_left: Some(228_600),
                indent: Some(-228_600),
                space_before: Some(OdpSpacing::Points(1000)),
                ..OdpParagraph::default()
            },
            run: OdpRun {
                size: Some(2800),
                font: Some("Calibri".into()),
                bold: true,
                ..OdpRun::default()
            },
        };
        let mut p = OdpParagraph {
            runs: vec![OdpRun {
                text: "x".into(),
                ..base.run.clone()
            }],
            ..base.paragraph.clone()
        };
        let no_link = |_: &String| None;
        let same = paragraphs(
            std::slice::from_ref(&p),
            std::slice::from_ref(&base),
            &no_link,
        );
        assert_eq!(same, [ParaSpec::plain("x")]);
        p.bullet = false;
        (p.margin_left, p.indent) = (None, None);
        p.runs[0].bold = false;
        let own = paragraphs(&[p], &[base], &no_link).remove(0);
        assert_eq!(own.bullet, Some(false));
        assert_eq!((own.margin_left, own.indent), (Some(0), Some(0)));
        assert_eq!(own.runs[0].regular, [true, false, false]);
        assert_eq!(own.space_before, None);
    }

    #[test]
    fn a_chart_takes_its_data_from_its_table() {
        let cell = |t: &str| (t.to_owned(), t.parse::<f64>().ok());
        let o = OdpChart {
            chart: bo_odf::SheetChart {
                class: "bar".into(),
                stacked: true,
                title: Some("Sales".into()),
                legend: Some("bottom".into()),
                categories: Some("local-table.$A$2:.$A$3".into()),
                series: vec![bo_odf::OdsChartSeries {
                    values: Some("local-table.$B$2:.$B$3".into()),
                    label: Some("local-table.$B$1".into()),
                    color: Some("ED7D31".into()),
                    ..bo_odf::OdsChartSeries::default()
                }],
                ..bo_odf::SheetChart::default()
            },
            rows: vec![
                vec![cell(""), cell("East")],
                vec![cell("Q1"), cell("8.2")],
                vec![cell("Q2"), cell("3")],
            ],
            points: Vec::new(),
        };
        let xml = String::from_utf8(chart_spec(&o).unwrap().xml).unwrap();
        for part in ["Sales", "East", "Q2", "8.2", "ED7D31", r#"val="stacked""#] {
            assert!(xml.contains(part), "{part}: {xml}");
        }
        let none = OdpChart::default();
        assert!(chart_spec(&none).is_none());
    }
}
