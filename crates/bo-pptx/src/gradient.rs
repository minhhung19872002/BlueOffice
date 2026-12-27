//! How the colours of a gradient fill (ECMA-376 Part 1, §20.1.8.33 gradFill) run between its
//! stops. The standard leaves it open; measured on the reference application, 2026-12-27.

use bo_drawingml::color::{lin_to_srgb, srgb_to_lin};
use bo_render::{GradientStop, Rgba};

/// Part of the way between two stops → part of the light, over the way from one to the other.
const CURVE: [(f32, f64); 16] = [
    (0.031_25, 0.0116),
    (0.0625, 0.0232),
    (0.125, 0.0497),
    (0.1875, 0.0887),
    (0.25, 0.1413),
    (0.3125, 0.2122),
    (0.375, 0.2918),
    (0.4375, 0.3916),
    (0.5, 0.491),
    (0.5625, 0.5972),
    (0.625, 0.6939),
    (0.6875, 0.7835),
    (0.75, 0.855),
    (0.8125, 0.9131),
    (0.875, 0.956),
    (0.9375, 0.9823),
];

/// The stops (in order) with the ones between them that a plain blend needs to run like the
/// reference: opaque colours over the whole length blend in linear light, slowly at both ends of
/// each part. Stops that begin or end inside the shape, and transparent ones, blend plainly.
pub(crate) fn eased(stops: Vec<GradientStop>) -> Vec<GradientStop> {
    let whole = stops.first().is_some_and(|s| s.offset <= 0.0)
        && stops.last().is_some_and(|s| s.offset >= 1.0)
        && stops.iter().all(|s| s.color.3 == 255);
    if !whole {
        return stops;
    }
    let mut out: Vec<GradientStop> = Vec::with_capacity(stops.len() * (CURVE.len() + 1));
    for s in stops {
        if let Some(from) = out.last().copied() {
            let (a, b) = (from.color, s.color);
            let way = s.offset - from.offset;
            if a != b && way > 0.0 {
                out.extend(CURVE.iter().map(|&(t, light)| GradientStop {
                    offset: from.offset + way * t,
                    color: Rgba(
                        blend(a.0, b.0, light),
                        blend(a.1, b.1, light),
                        blend(a.2, b.2, light),
                        255,
                    ),
                }));
            }
        }
        out.push(s);
    }
    out
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn blend(a: u8, b: u8, light: f64) -> u8 {
    let (a, b) = (
        srgb_to_lin(f64::from(a) / 255.0),
        srgb_to_lin(f64::from(b) / 255.0),
    );
    (lin_to_srgb(a + (b - a) * light) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(stops: &[(f32, [u8; 3], u8)]) -> Vec<GradientStop> {
        eased(
            stops
                .iter()
                .map(|&(offset, [r, g, b], a)| GradientStop {
                    offset,
                    color: Rgba(r, g, b, a),
                })
                .collect(),
        )
    }

    fn at(stops: &[GradientStop], t: f32) -> Rgba {
        stops
            .iter()
            .find(|s| (s.offset - t).abs() < 1e-4)
            .unwrap()
            .color
    }

    fn close(c: Rgba, r: u8, g: u8, b: u8) -> bool {
        c.0.abs_diff(r) <= 2 && c.1.abs_diff(g) <= 2 && c.2.abs_diff(b) <= 2
    }

    /// The colours the reference shows (other pairs than the curve was read from).
    #[test]
    fn colours_blend_as_measured() {
        let s = run(&[(0.0, [68, 114, 196], 255), (1.0, [255, 255, 255], 255)]);
        assert!(close(at(&s, 0.25), 120, 145, 206), "{:?}", at(&s, 0.25));
        assert!(close(at(&s, 0.5), 191, 200, 228), "{:?}", at(&s, 0.5));
        assert!(close(at(&s, 0.75), 239, 241, 248), "{:?}", at(&s, 0.75));
        let s = run(&[(0.0, [200, 100, 50], 255), (1.0, [50, 100, 200], 255)]);
        assert!(close(at(&s, 0.25), 187, 100, 93), "{:?}", at(&s, 0.25));
        assert!(close(at(&s, 0.5), 149, 100, 149), "{:?}", at(&s, 0.5));
        assert!(s.windows(2).all(|w| w[0].offset < w[1].offset));
    }

    #[test]
    fn each_part_of_three_stops_has_the_curve() {
        let (black, white) = ([0, 0, 0], [255, 255, 255]);
        let s = run(&[(0.0, black, 255), (0.4, white, 255), (1.0, black, 255)]);
        assert!(close(at(&s, 0.2), 186, 186, 186));
        assert!(close(at(&s, 0.7), 186, 186, 186));
    }

    #[test]
    fn short_and_transparent_gradients_blend_plainly() {
        let (a, b) = ([0, 0, 0], [255, 255, 255]);
        assert_eq!(run(&[(0.2, a, 255), (0.8, b, 255)]).len(), 2);
        assert_eq!(run(&[(0.0, a, 255), (0.99, b, 255)]).len(), 2);
        assert_eq!(run(&[(0.0, a, 255), (1.0, a, 0)]).len(), 2);
        // One colour needs nothing between.
        assert_eq!(run(&[(0.0, a, 255), (1.0, a, 255)]).len(), 2);
    }
}
