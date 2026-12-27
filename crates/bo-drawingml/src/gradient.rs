//! How a gradient between two colours is shaded (ECMA-376 Part 1, §20.1.8.33 gradFill).
//!
//! Black-box measurement on exports of the three reference applications (lines and paths alike):
//! more than two colours, or stops that do not begin and end at the ends, are mixed evenly in sRGB,
//! but a run between two colours over the whole length, also one that goes back to the first, is
//! mixed in linear light along a bell-shaped curve. Black to white is 105 at a quarter, 186 in the
//! middle and 238 at three quarters.

/// A stop: place in 0..=1 and red, green, blue, opacity.
pub type Stop = (f32, [u8; 4]);

/// Steps that stand for the curve of one run.
const STEPS: u8 = 16;
/// Spread of the bell curve around the middle of the run (fitted, within 1 % of the light).
const SPREAD: f64 = 0.25;

/// The normal distribution up to `z` standard deviations.
fn normal(z: f64) -> f64 {
    // Abramowitz & Stegun 26.2.17, error below 1e-7.
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let sum = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let tail = (-z * z / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt() * sum;
    if z < 0.0 {
        tail
    } else {
        1.0 - tail
    }
}

/// Share of the second colour at `t` of a run.
fn share(t: f64) -> f64 {
    let low = normal(-0.5 / SPREAD);
    (normal((t - 0.5) / SPREAD) - low) / (1.0 - 2.0 * low)
}

/// IEC 61966-2-1 (sRGB) to linear light.
fn linear(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light to sRGB.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn encoded(v: f64) -> u8 {
    let v = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The stops to interpolate evenly for a gradient with `stops` (in order): those themselves unless
/// it is one between two colours.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn shaded(stops: Vec<Stop>) -> Vec<Stop> {
    let whole = |a: &Stop, b: &Stop| a.0 <= 0.0 && b.0 >= 1.0;
    let two = match stops.as_slice() {
        [a, b] => whole(a, b),
        [a, m, b] => whole(a, b) && a.1 == b.1 && m.0 > 0.0 && m.0 < 1.0,
        _ => false,
    };
    if !two {
        return stops;
    }
    let mut out: Vec<Stop> = stops.first().copied().into_iter().collect();
    for run in stops.windows(2) {
        let [a, b] = run else { continue };
        if a.1[..3] != b.1[..3] {
            for i in 1..STEPS {
                let t = f32::from(i) / f32::from(STEPS);
                let k = share(f64::from(t));
                let mut c = [0; 4];
                for (c, (x, y)) in c.iter_mut().zip(a.1.into_iter().zip(b.1)).take(3) {
                    *c = encoded(linear(x) + (linear(y) - linear(x)) * k);
                }
                // The opacity runs evenly.
                let (x, y) = (f32::from(a.1[3]), f32::from(b.1[3]));
                c[3] = (x + (y - x) * t).round() as u8;
                out.push((a.0 + (b.0 - a.0) * t, c));
            }
        }
        out.push(*b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];

    /// The colour of `stops` at `t`.
    fn at(stops: &[Stop], t: f32) -> [f32; 4] {
        let i = stops.iter().rposition(|s| s.0 <= t).unwrap();
        let (a, b) = (stops[i], stops[(i + 1).min(stops.len() - 1)]);
        let k = if b.0 > a.0 {
            (t - a.0) / (b.0 - a.0)
        } else {
            0.0
        };
        std::array::from_fn(|c| f32::from(a.1[c]) + (f32::from(b.1[c]) - f32::from(a.1[c])) * k)
    }

    // Slide export, 960 pt wide at 2 px/pt: the red channel along a bar from black to white, and
    // the green one from FFC000 to C00000.
    #[test]
    fn two_colours_follow_the_measured_curve() {
        let s = shaded(vec![(0.0, BLACK), (1.0, WHITE)]);
        for (t, want) in [
            (0.1, 55.0),
            (0.25, 105.0),
            (0.4, 155.0),
            (0.5, 186.0),
            (0.6, 212.0),
            (0.75, 238.0),
            (0.9, 251.0),
        ] {
            let got = at(&s, t)[0];
            assert!((got - want).abs() < 4.0, "{t}: {got} for {want}");
        }
        let s = shaded(vec![(0.0, [255, 192, 0, 255]), (1.0, [192, 0, 0, 255])]);
        for (t, want) in [(0.25, 179.0), (0.5, 140.0), (0.75, 77.0)] {
            let got = at(&s, t)[1];
            assert!((got - want).abs() < 6.0, "{t}: {got} for {want}");
        }
    }

    // There and back: 88, 156, 212, 244 at 5, 10, 15, 20 % of a run that turns at 25 %.
    #[test]
    fn there_and_back_is_curved_and_more_colours_are_not() {
        let s = shaded(vec![(0.0, BLACK), (0.25, WHITE), (1.0, BLACK)]);
        for (t, want) in [(0.05, 88.0), (0.1, 156.0), (0.15, 212.0), (0.7, 155.0)] {
            let got = at(&s, t)[0];
            assert!((got - want).abs() < 4.0, "{t}: {got} for {want}");
        }
        let grey = [128, 128, 128, 255];
        for plain in [
            vec![(0.0, BLACK), (0.5, grey), (1.0, WHITE)],
            vec![(0.2, BLACK), (0.8, WHITE)],
            vec![(0.0, [0, 0, 0, 0]), (1.0, BLACK)],
        ] {
            assert_eq!(shaded(plain.clone()), plain);
        }
    }
}
