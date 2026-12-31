//! How the names of a category axis are set under the plot when they do not fit side by side: on
//! several lines, turned by 45° or 90°, or not every one of them. Measured through the object model of
//! the reference spreadsheet on 870 column charts (eight lists of names, 3 to 100 of them, charts 180
//! to 760 pt wide, labels of 9 and 14 pt).

use super::{auto_layout, date_axis::Dates, text_width, Align, LabelFn, TEXT};
use bo_render::Command;

/// Cosine of 45°.
const C45: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// How the names are set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Way {
    /// Level, on as many lines as the longest needs.
    Level(usize),
    /// Rising to the right by 45°.
    Slant,
    /// Read from the bottom up.
    Upright,
}

/// The names of a category axis as they are drawn.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Names {
    /// Every how many categories one is named (§21.2.2.208 tickLblSkip, automatic).
    pub every: usize,
    /// The places that are named and have a mark on a date axis, instead of `every`.
    pub marks: Option<Vec<usize>>,
    /// The room of one name.
    pub pitch: f64,
    pub way: Way,
    /// The lines of each name (one each unless level).
    pub lines: Vec<Vec<String>>,
    /// Room under the plot next to the margin.
    pub below: f64,
    /// How far the first name reaches left of the middle of its category.
    pub left: f64,
}

/// `text` broken between its words into lines at most `room` wide.
fn wrap(text: &str, room: f64, font: f64, label: &mut LabelFn<'_>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(last) = lines.last_mut() {
            let joined = format!("{last} {word}");
            if text_width(label, &joined, font) <= room {
                *last = joined;
                continue;
            }
        }
        lines.push(word.to_owned());
    }
    lines
}

/// `text` cut to `room` with an ellipsis.
fn cut(text: &str, room: f64, font: f64, label: &mut LabelFn<'_>) -> String {
    if text_width(label, text, font) <= room {
        return text.to_owned();
    }
    let mut s: Vec<char> = text.chars().collect();
    while s.pop().is_some() {
        let t: String = s.iter().collect::<String>().trim_end().to_owned() + "…";
        if text_width(label, &t, font) <= room {
            return t;
        }
    }
    "…".into()
}

/// Sets `names`, one each `slot` points, in a chart with `height` points from the top of the plot to
/// the lower margin.
pub(super) fn set(
    names: &[String],
    slot: f64,
    height: f64,
    font: f64,
    label: &mut LabelFn<'_>,
) -> Names {
    let line = auto_layout::line(font);
    // One line across (11.1 pt at 9 pt, 17.2 at 14) is the least a name takes.
    let every = ((line + 0.2) / slot.max(1e-6)).ceil().clamp(1.0, 1e6) as usize;
    let pitch = slot * every as f64;
    let shown: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if i % every == 0 {
                n.clone()
            } else {
                String::new()
            }
        })
        .collect();
    // Turned by 45° where a line of text fits between two names.
    lay(
        shown,
        every,
        pitch,
        every > 1,
        line / C45,
        height,
        font,
        label,
    )
}

/// Sets the names of a date axis: those a step of [`Dates::steps`] apart.
pub(super) fn set_dates(
    dates: &Dates,
    slot: f64,
    height: f64,
    font: f64,
    label: &mut LabelFn<'_>,
) -> Names {
    let line = auto_layout::line(font);
    let names = &dates.names;
    let mut marks = vec![0];
    let mut pitch = slot * names.len() as f64;
    for step in dates.steps() {
        let room = slot * dates.length(step);
        let turned = room >= step.turned * line;
        if !turned && room < step.level * line - 0.1 {
            continue;
        }
        let at = dates.marks(step);
        // 200 whole dates on 365 pt are a month apart, not 21 days, though those would fit.
        let most = if step.narrow { 1.2 * line } else { room };
        let level = |label: &mut LabelFn<'_>| {
            at.iter()
                .filter_map(|i| names.get(*i))
                .all(|n| text_width(label, n, font) <= most)
        };
        if turned || level(label) {
            (marks, pitch) = (at, room);
            break;
        }
    }
    let mut shown = vec![String::new(); names.len()];
    for i in &marks {
        if let (Some(to), Some(n)) = (shown.get_mut(*i), names.get(*i)) {
            to.clone_from(n);
        }
    }
    // Dates are turned by 90° up to a wider room than other names: 17.8 pt at 9 pt, not 18.3.
    let mut n = lay(shown, 1, pitch, true, 1.65 * line, height, font, label);
    n.marks = Some(marks);
    n
}

/// Sets the names `shown` (the others are empty) in `pitch` points each.
#[allow(clippy::too_many_arguments)]
fn lay(
    shown: Vec<String>,
    every: usize,
    pitch: f64,
    skipped: bool,
    slant_from: f64,
    height: f64,
    font: f64,
    label: &mut LabelFn<'_>,
) -> Names {
    let line = auto_layout::line(font);
    let mut width = |t: &str| text_width(label, t, font);
    let widest = shown.iter().fold(0.0_f64, |w, n| w.max(width(n)));
    let word = shown
        .iter()
        .flat_map(|n| n.split_whitespace())
        .fold(0.0_f64, |w, n| w.max(width(n)));
    let one = |v: Vec<String>| v.into_iter().map(|n| vec![n]).collect::<Vec<_>>();
    let level = auto_layout::labels_below(font);
    if widest <= pitch {
        return Names {
            every,
            marks: None,
            pitch,
            way: Way::Level(1),
            lines: one(shown),
            below: level,
            left: 0.0,
        };
    }
    // Names of which some are left out are wrapped only with room to spare: 100 names "No 1"… at
    // 14 pt are with 9 pt labels, at 15.4 pt with 12 pt labels they are turned.
    let spare = if skipped { 0.3 * font } else { 0.0 };
    if word + spare <= pitch {
        let lines: Vec<Vec<String>> = shown.iter().map(|n| wrap(n, pitch, font, label)).collect();
        let n = lines.iter().map(Vec::len).max().unwrap_or(1).max(1);
        return Names {
            every,
            marks: None,
            pitch,
            way: Way::Level(n),
            lines,
            below: level + (n - 1) as f64 * line,
            left: 0.0,
        };
    }
    // Turned names take at most 43 % of the height.
    let most = 0.43 * height;
    let gap = level - line;
    let slant = pitch >= slant_from;
    let room = if slant { most / C45 - line } else { most }.max(font);
    let shown: Vec<String> = shown.iter().map(|n| cut(n, room, font, label)).collect();
    let mut width = |t: &str| text_width(label, t, font);
    let widest = shown.iter().fold(0.0_f64, |w, n| w.max(width(n)));
    let first = shown.first().map_or(0.0, |n| width(n));
    let (way, below, left) = if slant {
        (Way::Slant, gap + (widest + line) * C45, first * C45)
    } else {
        (Way::Upright, gap + widest, 0.0)
    };
    Names {
        every,
        marks: None,
        pitch,
        way,
        lines: one(shown),
        below,
        left,
    }
}

impl Names {
    /// Draws the name of category `i` around `x`, under the line at `y`.
    pub(super) fn draw(
        &self,
        i: usize,
        (x, y): (f64, f64),
        font: f64,
        label: &mut LabelFn<'_>,
        out: &mut Vec<Command>,
    ) {
        let shown = match &self.marks {
            Some(m) => m.binary_search(&i).is_ok(),
            None => i.is_multiple_of(self.every),
        };
        let Some(lines) = self.lines.get(i).filter(|_| shown) else {
            return;
        };
        let half = 0.6 * font;
        let line = auto_layout::line(font);
        // Turned names end where they are 6 pt from the edge of the chart at most.
        let gap = auto_layout::labels_below(font) - line + auto_layout::MARGIN - auto_layout::EDGE;
        let (m, at) = match self.way {
            Way::Level(_) => {
                for (k, t) in lines.iter().enumerate() {
                    let mid = y + auto_layout::label_middle(font) + k as f64 * line;
                    // A little wider than its place: no name is cut by rounding.
                    let w = self.pitch / 2.0 + font;
                    let r = [x - w, mid - half, x + w, mid + half];
                    label(t, r, Align::Center, font, TEXT, out);
                }
                return;
            }
            Way::Slant => ([C45, -C45, C45, C45], (x, y + gap + line / 2.0 * C45)),
            Way::Upright => ([0.0, -1.0, 1.0, 0.0], (x, y + gap)),
        };
        let Some(t) = lines.first().filter(|t| !t.is_empty()) else {
            return;
        };
        out.push(Command::PushTransform {
            m: [
                m[0] as f32,
                m[1] as f32,
                m[2] as f32,
                m[3] as f32,
                at.0 as f32,
                at.1 as f32,
            ],
        });
        let lift = auto_layout::LIFT * font;
        let r = [-40.0 * font, -half - lift, 0.0, half - lift];
        label(t, r, Align::Right, font, TEXT, out);
        out.push(Command::PopTransform);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Labels half an em a character wide.
    fn setting(names: &[&str], slot: f64, font: f64) -> Names {
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        set(&names, slot, 238.0, font, &mut |_, _, _, _, _, _| {})
    }

    /// Rows of the sweep, with the widths of the letters used here instead of those measured.
    #[test]
    fn names_are_wrapped_turned_and_skipped_as_measured() {
        // Side by side, then on two lines (23.2 pt under the plot at 9 pt, 38.6 at 14).
        let two = ["Category 1", "Category 2"];
        let n = setting(&two, 45.7, 9.0);
        assert!(
            n.way == Way::Level(1) && (n.below - 12.17).abs() < 0.05,
            "{n:?}"
        );
        let n = setting(&two, 38.3, 9.0);
        assert!(
            n.way == Way::Level(2) && (n.below - 23.2).abs() < 0.1,
            "{n:?}"
        );
        let n = setting(&two, 58.3, 14.0);
        assert!(
            n.way == Way::Level(2) && (n.below - 38.6).abs() < 0.1,
            "{n:?}"
        );
        assert_eq!(n.lines[0], ["Category", "1"]);
        // No room for a word: 45° while a turned line fits (15.6 pt at 9 pt, not 12.5), else 90°.
        let month = ["September", "May"];
        let n = setting(&month, 15.6, 9.0);
        // The longest name is 40.5 pt here (40.4 measured: 37.5 pt under the plot).
        assert!(n.way == Way::Slant && (n.below - 37.5).abs() < 0.2, "{n:?}");
        let n = setting(&month, 12.5, 9.0);
        // 41.6 measured.
        assert!(
            n.way == Way::Upright && (n.below - 41.6).abs() < 0.2,
            "{n:?}"
        );
        // At 14 pt the change is between 23.7 and 25.1 pt.
        assert_eq!(setting(&month, 23.7, 14.0).way, Way::Upright);
        assert_eq!(setting(&month, 25.1, 14.0).way, Way::Slant);
        // Every one of 40 names at 11.2 pt each, every second at 9.7, every fourth at 3.7.
        let item = vec!["Item 40"; 40];
        for (slot, every) in [(11.2, 1), (9.7, 2), (5.7, 2), (4.7, 3), (3.72, 4)] {
            assert_eq!(setting(&item, slot, 9.0).every, every, "{slot}");
        }
        assert_eq!(setting(&item, 8.7, 14.0).every, 2);
        assert_eq!(setting(&item, 7.5, 14.0).every, 3);
    }

    #[test]
    fn names_that_are_skipped_are_wrapped_or_turned() {
        // "No 1" … "No 99" at 4.67 pt each, 9 pt labels: every third one, on two lines.
        let n = setting(&["No 1"; 100], 4.67, 9.0);
        assert!(n.every == 3 && n.way == Way::Level(2), "{n:?}");
        // At 7.7 pt each, 12 pt labels: every second one, read upwards.
        let n = setting(&["No 1"; 100], 7.7, 11.97);
        assert!(n.every == 2 && n.way == Way::Upright, "{n:?}");
    }

    /// Dates from 1 January 2024 on 365 pt, labels half an em a character wide.
    #[test]
    fn dates_are_named_in_the_measured_steps() {
        let steps = |n: u32, chars: usize| {
            let serials: Vec<_> = (0..n).map(|k| Some(45292.0 + f64::from(k))).collect();
            let d = Dates::new(&serials, None, false, &mut |_| "8".repeat(chars)).unwrap();
            let slot = 365.0 / f64::from(n);
            let n = set_dates(&d, slot, 200.0, 9.0, &mut |_, _, _, _, _, _| {});
            (n.marks.unwrap_or_default(), n.way)
        };
        // Whole dates: every day, every second one, every week, every month.
        let (m, way) = steps(20, 8);
        assert_eq!((&m[..3], way), (&[0, 1, 2][..], Way::Slant));
        let (m, way) = steps(45, 8);
        assert_eq!((&m[..3], way), (&[0, 2, 4][..], Way::Upright));
        let (m, way) = steps(60, 8);
        assert_eq!((&m[..3], way), (&[0, 7, 14][..], Way::Level(1)));
        let (m, way) = steps(100, 8);
        assert_eq!((&m[..3], way), (&[0, 7, 14][..], Way::Slant));
        let (m, way) = steps(200, 8);
        assert_eq!((&m[..3], way), (&[0, 31, 60][..], Way::Level(1)));
        let (m, way) = steps(800, 8);
        assert_eq!((&m[..3], way), (&[0, 31, 60][..], Way::Upright));
        // Days of the month only: level, also every 14.
        let (m, way) = steps(100, 2);
        assert_eq!((&m[..3], way), (&[0, 7, 14][..], Way::Level(1)));
        let (m, way) = steps(400, 2);
        assert_eq!((&m[..3], way), (&[0, 14, 28][..], Way::Level(1)));
    }

    #[test]
    fn very_long_names_are_cut() {
        let long = "x".repeat(400);
        let n = setting(&[&long, "b"], 20.0, 9.0);
        assert!(
            n.lines[0][0].ends_with('…') && n.below < 0.45 * 238.0 + 2.0,
            "{}",
            n.below
        );
    }
}
