//! Round 28 (docs/ui/REPORT.md "Vòng 28"): the Format Shape / Format Picture › Line
//! drop-downs Compound type, Dash type, Begin / End Arrow type and size open picture
//! galleries as the reference word processor does (no text; samples drawn here in the
//! BlueOffice icon style — plain lines, triangles, chevrons, diamonds and dots).
//! Sizes below are device pixels measured at 125 % on the reference, scaled by `s / 1.25`.
use crate::popup::pictures28::SampleFn;
use crate::Painter;
use bo_render::{PathSeg, Rgba};

/// Grid of drop-down `id` of the Format pane: (columns, cell size in logical px, drawer).
pub(crate) fn grid(id: &str) -> Option<(usize, (f32, f32), SampleFn)> {
    Some(match id {
        // 110 × 34 px rows.
        "ln27Compound" => (1, (86.4, 27.2), sample as SampleFn),
        // 159 × 28 px rows.
        "dash" => (1, (125.6, 22.4), sample),
        // 3 × 2 / 3 × 3 cells of 51 × 49 px.
        "ln27BeginType" | "ln27EndType" | "ln27BeginSize" | "ln27EndSize" => {
            (3, (40.8, 39.2), sample)
        }
        _ => return None,
    })
}

/// Draw the sample of a Line gallery entry (`fp21.r27cmpd:…`, `fp21.dash:…`,
/// `fp21.r27bt:…` / `et`, `fp21.r27bs:w:len` / `es`) in cell `r`.
pub(crate) fn sample(p: &mut dyn Painter, choice: &str, r: [f32; 4], s: f32, ink: Rgba) {
    let k = s / 1.25;
    let Some(rest) = choice.strip_prefix("fp21.") else {
        return;
    };
    let (what, val) = rest.split_once(':').unwrap_or((rest, ""));
    let cy = r[1] + r[3] / 2.0;
    match what {
        "r27cmpd" => {
            // Bands (offset, thickness) in px: single 12; double 3 / 3 / 3; thick-thin
            // 6 / 3 / 3; thin-thick 3 / 3 / 6; triple 3 / 3 / 6 / 3 / 3.
            let bands: &[(f32, f32)] = match val {
                "dbl" => &[(0.0, 3.0), (6.0, 3.0)],
                "thickThin" => &[(0.0, 6.0), (9.0, 3.0)],
                "thinThick" => &[(0.0, 3.0), (6.0, 6.0)],
                "tri" => &[(0.0, 3.0), (6.0, 6.0), (15.0, 3.0)],
                _ => &[(0.0, 12.0)],
            };
            let total = bands.last().map_or(0.0, |b| b.0 + b.1);
            let top = (cy - total * k / 2.0).round();
            let (x0, x1) = (r[0] + (9.0 * k).round(), r[0] + r[2] - (9.0 * k).round());
            for (o, t) in bands {
                p.fill_rect(
                    x0,
                    top + (o * k).round(),
                    x1 - x0,
                    (t * k).round().max(1.0),
                    ink,
                );
            }
        }
        "dash" => {
            let i: usize = val.parse().unwrap_or(0);
            let name = crate::doc_fmtpane21::DASHES[i.min(crate::doc_fmtpane21::DASHES.len() - 1)];
            // Pattern in multiples of the 3 px line (§20.1.10.48 ST_PresetLineDashVal).
            let pat: &[f32] = match name {
                "sysDot" => &[1.0, 1.0],
                "sysDash" => &[3.0, 1.0],
                "dash" => &[4.0, 3.0],
                "dashDot" => &[4.0, 3.0, 1.0, 3.0],
                "lgDash" => &[8.0, 3.0],
                "lgDashDot" => &[8.0, 3.0, 1.0, 3.0],
                "lgDashDotDot" => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
                _ => &[],
            };
            let w = (3.0 * k).round().max(1.0);
            let y = (cy - w / 2.0).round();
            let (mut x, end) = (r[0] + (9.0 * k).round(), r[0] + r[2] - (9.0 * k).round());
            if pat.is_empty() {
                p.fill_rect(x, y, end - x, w, ink);
                return;
            }
            let mut i = 0;
            while x < end {
                // The reference's samples are drawn at 1.6 × the line width per unit.
                let len = pat[i % pat.len()] * w * 1.6;
                if i % 2 == 0 {
                    p.fill_rect(x, y, len.min(end - x), w, ink);
                }
                x += len;
                i += 1;
            }
        }
        "r27bt" | "r27et" => arrow(p, r, k, ink, val, ("med", "med"), what == "r27et"),
        "r27bs" | "r27es" => {
            let (w, l) = val.split_once(':').unwrap_or(("med", "med"));
            arrow(p, r, k, ink, "triangle", (w, l), what == "r27es");
        }
        _ => {}
    }
}

/// A 3 px line across the cell with an arrow head of `kind` at its begin (left) or end
/// (right), `size` = (width, length) as sm / med / lg.
fn arrow(
    p: &mut dyn Painter,
    r: [f32; 4],
    k: f32,
    ink: Rgba,
    kind: &str,
    size: (&str, &str),
    end: bool,
) {
    let t = (3.0 * k).round().max(1.0);
    let cy = (r[1] + r[3] / 2.0).round();
    let (x0, x1) = (r[0] + (8.0 * k).round(), r[0] + r[2] - (8.0 * k).round());
    let f = |v: &str| match v {
        "sm" => 0.72,
        "lg" => 1.3,
        _ => 1.0,
    };
    // Half height and length of the head, px.
    // Measured on the reference's galleries: a medium head 15 px tall, 13 px long.
    let (hh, hl) = (7.5 * f(size.0) * k, 13.0 * f(size.1) * k);
    // Tip at `tip`, pointing outwards (dir = -1 left, +1 right).
    let (tip, dir) = if end { (x1, 1.0) } else { (x0, -1.0) };
    let back = tip - dir * hl;
    let line_to = match kind {
        "triangle" | "stealth" => back + dir * k,
        "diamond" | "oval" => tip - dir * hl / 2.0,
        _ => tip,
    };
    let (a, b) = if end { (x0, line_to) } else { (line_to, x1) };
    p.fill_rect(a, cy - t / 2.0, b - a, t, ink);
    match kind {
        "triangle" => p.path(
            &[
                PathSeg::M(tip, cy),
                PathSeg::L(back, cy - hh),
                PathSeg::L(back, cy + hh),
                PathSeg::Z,
            ],
            Some(ink),
            None,
        ),
        "stealth" => p.path(
            &[
                PathSeg::M(tip, cy),
                PathSeg::L(back - dir * hl * 0.15, cy - hh),
                PathSeg::L(back + dir * hl * 0.3, cy),
                PathSeg::L(back - dir * hl * 0.15, cy + hh),
                PathSeg::Z,
            ],
            Some(ink),
            None,
        ),
        "arrow" => p.path(
            &[
                PathSeg::M(back, cy - hh),
                PathSeg::L(tip, cy),
                PathSeg::L(back, cy + hh),
            ],
            None,
            Some((ink, t * 0.8)),
        ),
        "diamond" => {
            let c = tip - dir * hl / 2.0;
            let d = hl.min(2.0 * hh) / 2.0;
            p.path(
                &[
                    PathSeg::M(c - d, cy),
                    PathSeg::L(c, cy - d),
                    PathSeg::L(c + d, cy),
                    PathSeg::L(c, cy + d),
                    PathSeg::Z,
                ],
                Some(ink),
                None,
            );
        }
        "oval" => {
            let c = tip - dir * hl / 2.0;
            let d = hl.min(2.0 * hh) / 2.0;
            // A circle from four quarter Béziers.
            let m = d * 0.552;
            p.path(
                &[
                    PathSeg::M(c - d, cy),
                    PathSeg::C(c - d, cy - m, c - m, cy - d, c, cy - d),
                    PathSeg::C(c + m, cy - d, c + d, cy - m, c + d, cy),
                    PathSeg::C(c + d, cy + m, c + m, cy + d, c, cy + d),
                    PathSeg::C(c - m, cy + d, c - d, cy + m, c - d, cy),
                    PathSeg::Z,
                ],
                Some(ink),
                None,
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup::{Choice, Menu, MenuItem};

    #[test]
    fn line_galleries_are_picture_grids_with_reference_cells() {
        let items: Vec<MenuItem> = ["none", "triangle", "arrow", "stealth", "diamond", "oval"]
            .iter()
            .map(|k| MenuItem {
                label: (*k).into(),
                choice: Choice::Command(format!("fp21.r27bt:{k}")),
                checked: *k == "triangle",
                dim: false,
            })
            .collect();
        let (cols, cell, f) = grid("ln27BeginType").expect("grid");
        let m = Menu::open(items, [1430.0, 725.0, 61.0, 39.0], (1500.0, 1100.0), 1.25)
            .with_pictures(cols, cell, f);
        // 3 × 2 cells of 51 × 49 px plus the frame: 155 × 100, as the reference.
        assert_eq!(m.rect()[2..], [155.0, 100.0]);
        assert!(grid("ln27Compound").is_some() && grid("dash").is_some());
        assert!(grid("ln27Cap").is_none(), "Cap type stays a text list");
        let mut m = m;
        let [x, y, ..] = m.rect();
        m.press(x + 60.0, y + 60.0);
        assert_eq!(
            m.release(x + 60.0, y + 60.0),
            Some(Choice::Command("fp21.r27bt:diamond".into()))
        );
    }
}
