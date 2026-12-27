//! Charts of documents as `OpenDocument` chart objects (ODF 1.3 Part 3, §11): type, titles, legend,
//! series with their colours, and the data in the chart's own table; and back into chart parts
//! (ECMA-376 Part 1, §21.2) with a workbook.

use crate::sheet::ods_chart_class;
use bo_model::sheet::{Chart, ChartColor, ChartKind, ChartSeries};
use bo_model::{Document, Image};
use bo_odf::{OdpChart, OdsChartSeries, SheetChart};
use std::collections::BTreeMap;
use std::sync::Arc;

type Cell = (String, Option<f64>);

/// The table of a chart while its columns are laid down.
#[derive(Default)]
struct Table {
    columns: Vec<Vec<Cell>>,
}

impl Table {
    /// The range of the column with this head and these cells, added unless it is there.
    fn column(&mut self, head: &str, cells: Vec<Cell>) -> usize {
        let mut col = vec![(head.to_owned(), None)];
        col.extend(cells);
        if let Some(i) = self.columns.iter().position(|c| *c == col) {
            return i;
        }
        self.columns.push(col);
        self.columns.len() - 1
    }

    /// The cells below the head of column `i`.
    fn range(&self, i: usize) -> String {
        let last = self.columns.get(i).map_or(1, |c| c.len().max(2) - 1);
        OdpChart::range(i, 1, last)
    }

    fn rows(self) -> Vec<Vec<Cell>> {
        let n = self.columns.iter().map(Vec::len).max().unwrap_or(0);
        (0..n)
            .map(|r| {
                self.columns
                    .iter()
                    .map(|c| c.get(r).cloned().unwrap_or_default())
                    .collect()
            })
            .collect()
    }
}

fn numbers(v: &[Option<f64>]) -> Vec<Cell> {
    v.iter()
        .map(|v| (v.map(|v| v.to_string()).unwrap_or_default(), *v))
        .collect()
}

/// Chart `c` in a frame of `w` × `h` points; series without a colour of their own take the
/// theme's `accents` in turn, as they show. `None`: a kind ODF has no class for.
pub(crate) fn to_odf(c: &Chart, (w, h): (f64, f64), accents: &[u32; 6]) -> Option<OdpChart> {
    let first = c.plots.first()?;
    let class = ods_chart_class(first)?;
    let accent = |i: usize| format!("{:06X}", accents[i % accents.len()] & 0xFF_FFFF);
    let color = |c: Option<&ChartColor>, i: usize| match c {
        None => Some(accent(i)),
        Some(ChartColor::Rgb(v)) => Some(format!("{:06X}", v & 0xFF_FFFF)),
        Some(ChartColor::Scheme(n)) => {
            let n = n.strip_prefix("accent")?.parse::<usize>().ok()?;
            Some(accent(n.checked_sub(1)?))
        }
        Some(ChartColor::SchemeMod(..)) => None,
    };
    let xy = matches!(first.kind, ChartKind::Scatter | ChartKind::Bubble);
    let round = matches!(
        first.kind,
        ChartKind::Pie | ChartKind::OfPie | ChartKind::Doughnut
    );
    let labels = |s: &ChartSeries| -> Vec<Cell> {
        let number = |t: &String| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        s.categories
            .iter()
            .map(|t| (t.clone(), if xy { number(t) } else { None }))
            .collect()
    };
    let mut table = Table::default();
    let all = || {
        c.plots
            .iter()
            .flat_map(|p| p.series.iter().map(move |s| (p, s)))
    };
    // The categories are the first column, there also when the chart has none.
    let categories = if xy {
        None
    } else {
        let cats = all().map(|(_, s)| labels(s)).find(|l| !l.is_empty());
        let given = cats.is_some();
        let i = table.column("", cats.unwrap_or_default());
        given.then(|| table.range(i))
    };
    let mut series = Vec::new();
    let mut points = Vec::new();
    for (i, (p, s)) in all().enumerate() {
        let name = s.name.clone().unwrap_or_default();
        let x = (xy && !s.categories.is_empty()).then(|| table.column("", labels(s)));
        let y = table.columns.len();
        // Two series may have the same values: each has its column.
        table.columns.push(
            std::iter::once((name.clone(), None))
                .chain(numbers(&s.values))
                .collect(),
        );
        let mut values = table.range(y);
        let mut domains: Vec<String> = x.map(|x| table.range(x)).into_iter().collect();
        if p.kind == ChartKind::Bubble {
            let size = table.column("", numbers(&s.sizes));
            domains.insert(0, std::mem::replace(&mut values, table.range(size)));
        }
        let own = ods_chart_class(p).unwrap_or(class);
        let line = matches!(
            p.kind,
            ChartKind::Line | ChartKind::Scatter | ChartKind::Radar
        );
        let look = if line {
            s.line.as_ref().or(s.fill.as_ref())
        } else {
            s.fill.as_ref()
        };
        series.push(OdsChartSeries {
            values: Some(values),
            label: (!name.is_empty()).then(|| OdpChart::range(y, 0, 0)),
            class: (own != class).then(|| own.to_owned()),
            domains,
            secondary: p.secondary,
            color: color(look, i),
        });
        points.push(if round || !s.point_fills.is_empty() {
            let count = if round {
                s.values.len()
            } else {
                s.point_fills.iter().map(|f| f.0 + 1).max().unwrap_or(0)
            };
            (0..count.min(4096))
                .map(|k| {
                    let own = s.point_fills.iter().find(|f| f.0 == k).map(|f| &f.1);
                    (round || own.is_some()).then(|| color(own, k)).flatten()
                })
                .collect()
        } else {
            Vec::new()
        });
    }
    let grouping = first.grouping.as_deref();
    Some(OdpChart {
        chart: SheetChart {
            frame: bo_odf::SheetImage {
                width: w,
                height: h,
                ..bo_odf::SheetImage::default()
            },
            class: class.to_owned(),
            vertical: first.bar_dir.as_deref() == Some("bar"),
            stacked: grouping == Some("stacked"),
            percentage: grouping == Some("percentStacked"),
            three_d: first.three_d,
            title: c.title.clone(),
            legend: c.legend.as_deref().map(crate::sheet::ods_legend),
            x_title: c.x_title.clone(),
            y_title: c.y_title.clone(),
            categories,
            series,
        },
        rows: table.rows(),
        points,
    })
}

/// The chart of a document part.
pub(crate) fn of_part(
    bytes: &[u8],
    name: &str,
    size: (f64, f64),
    accents: &[u32; 6],
) -> Option<OdpChart> {
    if bo_model::chart_part::is_chartex_xml(bytes) {
        return None;
    }
    to_odf(
        &bo_xlsx::chart_write::parse_chart_part(bytes, name)?,
        size,
        accents,
    )
}

/// An `.odt` file with its charts as chart parts; of a kind there is no part for, the picture
/// beside it stays.
///
/// # Errors
/// The file is no OpenDocument text or is damaged.
pub fn read_odt(bytes: &[u8]) -> bo_odf::Result<Document> {
    let (mut doc, charts) = bo_odf::read_odt_with_charts(bytes)?;
    if charts.is_empty() {
        return Ok(doc);
    }
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (key, chart) in &charts {
        let Some(spec) = crate::legacy_odp::chart_spec(chart) else {
            continue;
        };
        let name = bo_model::chart_part::chart_name(names.len() + 1, false);
        doc.media.insert(
            bo_model::chart_part::workbook_of(&name),
            Arc::new(spec.workbook),
        );
        doc.media.insert(name.clone(), Arc::new(spec.xml));
        names.insert(key.clone(), name);
    }
    let bytes_of: std::collections::BTreeSet<String> = doc.media.keys().cloned().collect();
    crate::doc_ink::retain_all_images(&mut doc, &mut |i: &mut Image| {
        if let Some(n) = names.get(&i.media) {
            i.media.clone_from(n);
            i.crop = None;
            return true;
        }
        !charts.contains_key(&i.media) || bytes_of.contains(&i.media)
    });
    for key in names.keys() {
        doc.media.remove(key);
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::ChartPlot;

    fn plot(kind: ChartKind, series: Vec<ChartSeries>) -> ChartPlot {
        ChartPlot {
            kind,
            series,
            ..ChartPlot::default()
        }
    }

    fn one(name: &str, cats: &[&str], values: &[f64]) -> ChartSeries {
        ChartSeries {
            name: Some(name.into()),
            categories: cats.iter().map(|s| (*s).to_owned()).collect(),
            values: values.iter().map(|v| Some(*v)).collect(),
            ..ChartSeries::default()
        }
    }

    #[test]
    fn series_name_their_cells_in_the_table() {
        let c = Chart {
            title: Some("Doanh thu".into()),
            plots: vec![plot(
                ChartKind::Bar,
                vec![
                    one("A", &["x", "y"], &[1.0, 2.5]),
                    one("B", &[], &[3.0, 4.0]),
                ],
            )],
            ..Chart::default()
        };
        let o = to_odf(&c, (300.0, 200.0), &[1, 2, 3, 4, 5, 6]).unwrap();
        let cats = o.chart.categories.as_ref().unwrap();
        let text: Vec<String> = o.cells(cats).into_iter().map(|c| c.0).collect();
        assert_eq!(text, ["x", "y"]);
        let b = &o.chart.series[1];
        assert_eq!(o.cells(b.label.as_ref().unwrap())[0].0, "B");
        let v: Vec<Option<f64>> = o
            .cells(b.values.as_ref().unwrap())
            .into_iter()
            .map(|c| c.1)
            .collect();
        assert_eq!(v, [Some(3.0), Some(4.0)]);
        assert_eq!(b.color.as_deref(), Some("000002"));
        // And as a chart part again.
        let xml = String::from_utf8(crate::legacy_odp::chart_spec(&o).unwrap().xml).unwrap();
        assert!(
            xml.contains("Doanh thu") && xml.contains("<c:v>2.5</c:v>"),
            "{xml}"
        );
    }

    #[test]
    fn scatter_series_have_their_own_x() {
        let c = Chart {
            plots: vec![plot(
                ChartKind::Scatter,
                vec![
                    one("A", &["1", "2"], &[5.0, 6.0]),
                    one("B", &["3", "4"], &[7.0, 8.0]),
                ],
            )],
            ..Chart::default()
        };
        let o = to_odf(&c, (300.0, 200.0), &[0; 6]).unwrap();
        assert!(o.chart.categories.is_none());
        let x = |i: usize| o.cells(&o.chart.series[i].domains[0]);
        assert_eq!(x(0)[1].1, Some(2.0));
        assert_eq!(x(1)[1].1, Some(4.0));
    }
}
