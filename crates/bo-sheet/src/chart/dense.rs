//! Charts with more points than a page has places for: two hundred thousand columns are a
//! gigabyte of drawing nobody can tell from ten thousand. Neighbouring points are drawn as the
//! smallest and the largest of them, so every peak stays where it is.

use super::{date_axis, stacked, Ser};
use bo_model::sheet::{ChartKind, ChartPlot};

/// Charts of up to this many categories are drawn point by point.
const MOST: usize = 10_000;

/// Draws bar, line, area and stock charts of more than [`MOST`] categories with fewer. Trend
/// lines and error bars are computed from every point: charts with them stay as they are, and so
/// do those a slide show builds point by point. Returns the first category each drawn place stands
/// for, `None` when nothing was left out.
///
/// On a date axis (`dated`) neighbouring points can be years apart, or in any order, and a peak
/// would stand at the date of another. Such an axis has few places: only charts with more points
/// than those, several to a date, are thinned.
pub(super) fn thin(plots: &mut [(&ChartPlot, Vec<Ser>)], dated: bool) -> Option<Vec<usize>> {
    let most = if dated {
        date_axis::MOST as usize
    } else {
        MOST
    };
    let n = (plots.iter().flat_map(|(_, s)| s))
        .map(|s| s.vals.len())
        .max()
        .unwrap_or(0);
    let plain = plots.iter().all(|(p, ss)| {
        matches!(
            p.kind,
            ChartKind::Bar | ChartKind::Line | ChartKind::Area | ChartKind::Stock
        ) && ss
            .iter()
            .all(|s| s.trendlines.is_empty() && s.err_bars.is_empty() && s.hidden.is_empty())
    });
    if n <= most || !plain {
        return None;
    }
    let size = n.div_ceil(MOST / 2);
    let starts: Vec<usize> = (0..n).step_by(size).collect();
    // The first category of each half of a group; the first series has those of the others too,
    // or their numbers, as on the axis.
    let shown = |s: &Ser, i: usize| s.cats.get(i).filter(|c| !c.is_empty()).cloned();
    let halves = || starts.iter().flat_map(move |a| [*a, *a + size / 2]);
    let axis: Vec<String> = halves()
        .map(|i| {
            (plots.iter().flat_map(|(_, s)| s))
                .find_map(|s| shown(s, i))
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let own =
        |s: &Ser| -> Vec<String> { halves().map(|i| shown(s, i).unwrap_or_default()).collect() };
    let mut cats: Vec<Vec<Vec<String>>> = plots
        .iter()
        .map(|(_, ss)| ss.iter().map(own).collect())
        .collect();
    if let Some(first) = cats.iter_mut().flatten().next() {
        *first = axis;
    }
    for ((p, ss), cats) in plots.iter_mut().zip(cats) {
        // The parts of a stack stay together: the lowest and the highest stack of a group.
        let whole: Option<Vec<[Option<usize>; 2]>> = stacked(p).then(|| {
            let total = |i: usize| {
                let mut all = ss.iter().filter_map(|s| s.vals.get(i).copied().flatten());
                all.next().map(|v| v + all.sum::<f64>())
            };
            starts.iter().map(|a| ends(*a, size, total)).collect()
        });
        for (s, cats) in ss.iter_mut().zip(cats) {
            let at = |i: usize| s.vals.get(i).copied().flatten();
            let kept: Vec<Option<usize>> = match &whole {
                Some(w) => w.iter().flatten().copied().collect(),
                None => starts.iter().flat_map(|a| ends(*a, size, at)).collect(),
            };
            let vals = kept.iter().map(|i| i.and_then(at)).collect();
            let place = || kept.iter().zip(halves()).map(|(i, half)| i.unwrap_or(half));
            for colors in [&mut s.pts, &mut s.marks] {
                if !colors.is_empty() {
                    *colors = place()
                        .map(|i| colors.get(i).copied().unwrap_or(s.color))
                        .collect();
                }
            }
            s.opts.point_labels = std::mem::take(&mut s.opts.point_labels)
                .into_iter()
                .filter_map(|(i, d)| {
                    let from = i / size * 2;
                    let k = kept
                        .get(from..)?
                        .iter()
                        .take(2)
                        .position(|k| *k == Some(i))?;
                    Some((from + k, d))
                })
                .collect();
            s.levels.clear();
            s.vals = vals;
            s.cats = cats;
        }
    }
    let places = halves().map(|i| i.min(n - 1)).collect();
    Some(places)
}

/// The places of the smallest and the largest value of the `size` points from `from`, in their
/// order; an only value is in the half of the group it belongs to.
fn ends(from: usize, size: usize, value: impl Fn(usize) -> Option<f64>) -> [Option<usize>; 2] {
    let mut known = (from..from + size).filter_map(|i| Some((i, value(i)?)));
    let Some(first) = known.next() else {
        return [None, None];
    };
    let (mut lo, mut hi, mut more) = (first, first, false);
    for at in known {
        more = true;
        if at.1 < lo.1 {
            lo = at;
        }
        if at.1 > hi.1 {
            hi = at;
        }
    }
    match (lo.0.min(hi.0), lo.0.max(hi.0)) {
        (a, _) if !more && a < from + size / 2 => [Some(a), None],
        (_, b) if !more => [None, Some(b)],
        (a, b) => [Some(a), Some(b)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_keeps_its_ends() {
        let v = [
            None,
            Some(3.0),
            Some(9.0),
            Some(-1.0),
            None,
            None,
            None,
            Some(2.0),
        ];
        let at = |i: usize| v.get(i).copied().flatten();
        assert_eq!(ends(0, 4, at), [Some(2), Some(3)]);
        assert_eq!(ends(4, 4, at), [None, Some(7)]);
        assert_eq!(ends(0, 2, at), [None, Some(1)]);
        assert_eq!(ends(4, 2, at), [None, None]);
        assert_eq!(ends(8, 4, at), [None, None]);
        assert_eq!(ends(0, 3, |_| Some(1.0)), [Some(0), Some(0)]);
    }
}
