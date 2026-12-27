//! Automatic line breaks of display equations: an equation wider than its column goes on in the next
//! line at a relation or a binary operator (ECMA-376 Part 1, §22.1.2.16 brkBin, §22.1.2.17 brkBinSub,
//! §22.1.2.119 wrapIndent, §22.1.2.120 wrapRight) or where the document says (§22.1.2.15 brk).

use crate::math::{run_text, MathBox, MathLine, MathRun};
use bo_model::slide::XmlElement;
use bo_model::MathSettings;
use bo_text::FaceId;

/// Less than this over the room is not too wide (widths come back rounded from the layout).
const SLACK: f32 = 0.1;
/// Space between the lines, in ems.
const LEADING: f32 = 0.25;

const RELATIONS: &str = "=<>≤≥≠≈≡∼≅∝→←⇒⇔∈∉⊂⊆⊃⊇";
const BINARY: &str = "+-−±∓×÷·∪∩";

/// Where a line may or must begin.
struct Place {
    /// Caret stop of the operator.
    at: usize,
    op: char,
    forced: bool,
}

/// The places of the zone by caret stop: one stop per character of its runs and per structure.
fn places(zone: &XmlElement) -> Vec<Place> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut before: Option<char> = None;
    for el in zone.elements() {
        match el.local() {
            "r" => {
                let forced = el
                    .elements()
                    .filter(|p| p.local() == "rPr")
                    .any(|p| p.elements().any(|b| b.local() == "brk"));
                for (i, c) in run_text(el).chars().enumerate() {
                    let relation = RELATIONS.contains(c);
                    // A sign after an operator or a bracket belongs to what follows it.
                    let sign = BINARY.contains(c)
                        && before.is_some_and(|p| {
                            !RELATIONS.contains(p) && !BINARY.contains(p) && !"([{,".contains(p)
                        });
                    let forced = forced && i == 0;
                    if at > 0 && (relation || sign || forced) {
                        out.push(Place { at, op: c, forced });
                    }
                    if !c.is_whitespace() {
                        before = Some(c);
                    }
                    at += 1;
                }
            }
            l if l.ends_with("Pr") => {}
            _ => {
                before = Some('x');
                at += 1;
            }
        }
    }
    out
}

/// The part of `r` between `from` and `to` (x in the unbroken equation), if it has any.
fn cut(r: &MathRun, from: f32, to: f32) -> Option<MathRun> {
    let inside = |g: &&(u16, f32, f32, u32)| {
        let x = r.x + g.1 + 0.01;
        x >= from && x < to
    };
    let kept: Vec<_> = r.glyphs.iter().filter(inside).copied().collect();
    if kept.len() == r.glyphs.len() {
        return (!kept.is_empty() || (r.x >= from && r.x < to)).then(|| r.clone());
    }
    let first = kept.first()?;
    let (x0, c0) = (first.1, first.3);
    // Ends of the text and of the glyphs: where the next glyph that is left out begins.
    let next = r
        .glyphs
        .iter()
        .filter(|g| r.x + g.1 + 0.01 >= to)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let (x1, c1) = next.map_or((r.width, r.text.len()), |g| (g.1, g.3 as usize));
    Some(MathRun {
        x: r.x + x0,
        text: r.text.get(c0 as usize..c1).unwrap_or_default().to_owned(),
        glyphs: kept
            .iter()
            .map(|g| (g.0, g.1 - x0, g.2, g.3 - c0))
            .collect(),
        width: x1 - x0,
        ..r.clone()
    })
}

/// `b` (the whole zone in one line) in lines no wider than `room`; `plus` gives the glyph of a plus sign. As it is when it fits or has no
/// place to break. The broken box is as wide as the room.
pub(crate) fn broken(
    b: MathBox,
    zone: &XmlElement,
    room: Option<f32>,
    size: f32,
    set: &MathSettings,
    plus: &mut dyn FnMut(FaceId) -> Option<u16>,
) -> MathBox {
    let places = places(zone);
    let room = room.unwrap_or(f32::INFINITY);
    let wide = b.w > room + SLACK && room > size * 4.0;
    if places.is_empty() || !(wide || places.iter().any(|p| p.forced)) {
        return b;
    }
    let Some(stops) = b.slots.iter().find(|s| s.0 == 0).map(|s| s.1.stops.clone()) else {
        return b;
    };
    let x_of = |k: usize| stops.get(k).copied().unwrap_or(b.w);
    let (after, repeat) = (set.break_bin == "after", set.break_bin == "repeat");
    let indent = if set.wrap_right {
        0.0
    } else {
        set.wrap_indent.to_pt()
    };
    // Each line: first stop, first stop of the next one, and the operator that broke it.
    let mut lines: Vec<(usize, usize, Option<char>)> = Vec::new();
    let mut from = 0;
    loop {
        // A line further on is indented, but never so far that it has too little room.
        let limit = if lines.is_empty() {
            room
        } else {
            room - indent.min(room * 0.5)
        };
        let ends = |p: &Place| {
            if (after || repeat) && !p.forced {
                p.at + 1
            } else {
                p.at
            }
        };
        let open = places
            .iter()
            .filter(|p| p.at > from && ends(p) < stops.len() - 1);
        let forced = open.clone().find(|p| p.forced);
        let fits = |p: &&Place| x_of(ends(p)) - x_of(from) <= limit + SLACK;
        let rest = b.w - x_of(from) <= limit + SLACK;
        let pick = match forced {
            Some(f) if fits(&f) => Some(f),
            _ if rest => None,
            // The last that fits, else the first there is.
            _ => open.clone().rfind(fits).or_else(|| open.clone().next()),
        };
        let Some(p) = pick else {
            lines.push((from, stops.len(), None));
            break;
        };
        // A repeated operator stands at the end of the line and at the start of the next.
        let next = if repeat && !p.forced { p.at } else { ends(p) };
        lines.push((from, ends(p), (repeat && !p.forced).then_some(p.op)));
        from = next;
    }
    if lines.len() < 2 {
        return b;
    }
    let whole = if room.is_finite() {
        room.max(size)
    } else {
        b.w
    };
    let mut out = MathBox {
        w: whole,
        ..MathBox::default()
    };
    let Some(zone_box) = b.slots.iter().find(|s| s.0 == 0).map(|s| s.1.clone()) else {
        return b;
    };
    let mut slot = zone_box.clone();
    slot.items.clear();
    let mut y = 0.0;
    let mut bottom = 0.0f32;
    let mut op_before: Option<char> = None;
    for (n, &(first, end, op)) in lines.iter().enumerate() {
        let last = n + 1 == lines.len();
        let x0 = if n == 0 { 0.0 } else { x_of(first) };
        let x1 = if last { b.w } else { x_of(end) };
        // The height of what stands on the line.
        let (mut asc, mut desc) = (size * 0.7, size * 0.2);
        for i in &zone_box.items {
            if i[1] > x0 + 0.01 && i[0] < x1 - 0.01 {
                asc = asc.max(-i[2]);
                desc = desc.max(i[3]);
            }
        }
        if n == 0 {
            out.asc = asc;
        } else {
            y += bottom + size * LEADING + asc;
        }
        bottom = desc;
        out.desc = y + desc;
        let w = x1 - x0;
        let left = match (n, set.wrap_right) {
            (0, _) => 0.0,
            (_, true) => (whole - w).max(0.0),
            _ => indent.min((whole - w).max(0.0)),
        };
        let dx = left - x0;
        // §22.1.2.17 brkBinSub: which sign of a repeated subtraction shows as a plus.
        let sign = |c: Option<char>, k: usize| {
            c.is_some_and(|c| "-−".contains(c)) && set.break_bin_sub.chars().nth(k) == Some('+')
        };
        for r in &b.runs {
            let Some(mut r) = cut(r, x0, x1) else {
                continue;
            };
            r.x += dx;
            r.y += y;
            out.runs.push(r);
        }
        if sign(op, 0) {
            swap_sign(&mut out.runs, y, true, plus);
        }
        if sign(op_before, 1) {
            swap_sign(&mut out.runs, y, false, plus);
        }
        op_before = op;
        for r in &b.rules {
            let mid = f32::midpoint(r.0, r.2);
            if mid >= x0 && mid < x1 {
                out.rules.push((r.0 + dx, r.1 + y, r.2 + dx, r.3 + y, r.4));
            }
        }
        for (id, s) in b.slots.iter().filter(|s| s.0 != 0) {
            if s.x >= x0 - 0.01 && s.x < x1 {
                let mut s = s.clone();
                s.shift(dx, y);
                out.slots.push((*id, s));
            }
        }
        // An item over the end of the line has a part on both; the first one stands for it.
        for i in &zone_box.items {
            if i[0] >= x0 - 0.01 && i[0] < x1 - 0.01 {
                slot.items
                    .push([i[0] + dx, i[1].min(x1) + dx, i[2] + y, i[3] + y]);
            }
        }
        // The stops between two lines belong to the later one.
        let until = if last {
            stops.len()
        } else {
            end.min(stops.len())
        };
        for (to, x) in (slot.stops.iter_mut().zip(&stops)).take(until).skip(first) {
            *to = x + dx;
        }
        slot.lines.push(MathLine {
            from: first,
            top: y - asc,
            bottom: y + desc,
        });
    }
    slot.x = 0.0;
    slot.w = whole;
    slot.top = -out.asc;
    slot.bottom = out.desc;
    out.slots.insert(0, (0, slot));
    out
}

/// The minus at the `end` (or start) of the line at `y` as a plus.
fn swap_sign(runs: &mut [MathRun], y: f32, end: bool, plus: &mut dyn FnMut(FaceId) -> Option<u16>) {
    const MINUS: char = '\u{2212}';
    let is_sign = |r: &&mut MathRun| (r.y - y).abs() < 0.01 && r.text.contains(MINUS);
    let mut line = runs.iter_mut().filter(is_sign);
    let Some(run) = (if end { line.next_back() } else { line.next() }) else {
        return;
    };
    let at = if end {
        run.text.rfind(MINUS)
    } else {
        run.text.find(MINUS)
    };
    let (Some(at), Some(id)) = (at, plus(run.face)) else {
        return;
    };
    run.text.replace_range(at..at + MINUS.len_utf8(), "+");
    let less = (MINUS.len_utf8() - 1) as u32;
    for g in &mut run.glyphs {
        match (g.3 as usize).cmp(&at) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => g.0 = id,
            std::cmp::Ordering::Greater => g.3 -= less,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::MathSlotBox;

    const M: &str = "xmlns:m='http://schemas.openxmlformats.org/officeDocument/2006/math'";

    fn zone(runs: &str) -> XmlElement {
        bo_drawingml::dom::parse(format!("<m:oMath {M}>{runs}</m:oMath>").as_bytes(), "/m").unwrap()
    }

    /// `text` in one run, 10 pt per character.
    fn row(text: &str) -> MathBox {
        let n = text.chars().count();
        let x = |i: usize| i as f32 * 10.0;
        MathBox {
            w: x(n),
            asc: 7.0,
            desc: 2.0,
            runs: vec![MathRun {
                x: 0.0,
                y: 0.0,
                face: FaceId(0),
                size: 10.0,
                text: text.to_owned(),
                glyphs: text
                    .char_indices()
                    .enumerate()
                    .map(|(i, (at, _))| (i as u16, x(i), 0.0, at as u32))
                    .collect(),
                width: x(n),
                color: None,
            }],
            rules: Vec::new(),
            slots: vec![(
                0,
                MathSlotBox {
                    w: x(n),
                    top: -7.0,
                    bottom: 2.0,
                    stops: (0..=n).map(x).collect(),
                    items: vec![[0.0, x(n), -7.0, 2.0]],
                    ..MathSlotBox::default()
                },
            )],
        }
    }

    fn lines(text: &str, room: f32, set: &MathSettings) -> (Vec<(String, f32)>, MathBox) {
        let z = zone(&format!("<m:r><m:t>{text}</m:t></m:r>"));
        let b = broken(row(text), &z, Some(room), 10.0, set, &mut |_| Some(99));
        let l = b.runs.iter().map(|r| (r.text.clone(), r.x)).collect();
        (l, b)
    }

    #[test]
    fn a_wide_equation_goes_on_before_an_operator() {
        let set = MathSettings {
            wrap_indent: bo_model::Twips(200),
            ..MathSettings::default()
        };
        let (l, b) = lines("y=aa+bb\u{2212}cc", 60.0, &set);
        assert_eq!(
            l,
            [
                ("y=aa".into(), 0.0),
                ("+bb".into(), 10.0),
                ("\u{2212}cc".into(), 10.0)
            ]
        );
        assert!((b.w - 60.0).abs() < 0.01);
        // The caret before the plus stands at the start of the second line.
        let zone = &b.slots[0].1;
        assert!((zone.stops[4] - 10.0).abs() < 0.01);
        assert!(zone.band(4).0 > zone.band(3).1);
        assert_eq!(zone.stop_at(11.0, zone.band(4).0 + 1.0), 4);
        // One that fits stays as it is.
        let (l, _) = lines("y=aa", 60.0, &set);
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn operators_stay_or_are_repeated_as_the_document_says() {
        let mut set = MathSettings {
            break_bin: "after".into(),
            wrap_right: true,
            ..MathSettings::default()
        };
        let (l, _) = lines("aaa\u{2212}bbb", 50.0, &set);
        assert_eq!(l, [("aaa\u{2212}".into(), 0.0), ("bbb".into(), 20.0)]);
        set.break_bin = "repeat".into();
        let (l, _) = lines("aaa\u{2212}bbb", 50.0, &set);
        assert_eq!(l[0].0, "aaa\u{2212}");
        assert_eq!(l[1].0, "\u{2212}bbb");
        set.break_bin_sub = "+-".into();
        let (l, _) = lines("aaa\u{2212}bbb", 50.0, &set);
        assert_eq!((l[0].0.as_str(), l[1].0.as_str()), ("aaa+", "\u{2212}bbb"));
    }

    #[test]
    fn signs_and_brackets_are_no_places_to_break_and_a_manual_break_is() {
        let z = zone("<m:r><m:t>a=\u{2212}b(\u{2212}c)</m:t></m:r><m:f/><m:r><m:rPr><m:brk/></m:rPr><m:t>+d</m:t></m:r>");
        let p: Vec<_> = places(&z).iter().map(|p| (p.at, p.forced)).collect();
        assert_eq!(p, [(1, false), (9, true)]);
    }
}
