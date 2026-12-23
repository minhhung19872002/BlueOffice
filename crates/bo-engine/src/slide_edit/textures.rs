//! Textures of the fill pickers (`textures`): BlueOffice's own drawings, computed from noise that
//! repeats at the edges, so a tiled fill (ECMA-376 Part 1, §20.1.8.58 tile) shows no seams.

use base64::Engine as _;
use serde::Serialize;
use std::f64::consts::TAU;

/// Side of a texture in pixels.
const SIDE: u32 = 96;

/// A texture of the picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Texture {
    /// Its name in the pickers.
    pub id: &'static str,
    /// PNG, base64.
    pub png: String,
}

type Rgb = [f64; 3];

const IDS: [&str; 12] = [
    "paper",
    "parchment",
    "canvas",
    "linen",
    "denim",
    "sand",
    "cork",
    "granite",
    "marble",
    "greenMarble",
    "oak",
    "walnut",
];

/// A number in 0..1 that depends on a grid point only.
fn hash(x: u32, y: u32, seed: u32) -> f64 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    f64::from(h ^ (h >> 15)) / f64::from(u32::MAX)
}

/// Smooth noise at (`u`, `v`) in 0..1 on `nx` × `ny` cells that repeat.
fn noise(u: f64, v: f64, (nx, ny): (u32, u32), seed: u32) -> f64 {
    let (x, y) = (u * f64::from(nx), v * f64::from(ny));
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x.fract()), ease(y.fract()));
    let (x0, y0) = (x as u32 % nx, y as u32 % ny);
    let (x1, y1) = ((x0 + 1) % nx, (y0 + 1) % ny);
    let row = |y: u32| {
        let (a, b) = (hash(x0, y, seed), hash(x1, y, seed));
        a + (b - a) * fx
    };
    let (a, b) = (row(y0), row(y1));
    a + (b - a) * fy
}

/// Noise of four sizes added up, 0..1.
fn layered(u: f64, v: f64, (nx, ny): (u32, u32), seed: u32) -> f64 {
    let (mut sum, mut part) = (0.0, 0.5);
    for k in 0..4_u32 {
        sum += noise(u, v, (nx << k, ny << k), seed + k) * part;
        part /= 2.0;
    }
    sum / 0.9375
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Threads over and under each other, `n` pixels wide: how light the pixel is, 0..1.
fn weave(x: u32, y: u32, n: u32) -> f64 {
    let over = (x / n + y / n).is_multiple_of(2);
    let at = |v: u32| (f64::from(v % n) + 0.5) / f64::from(n);
    let round = |t: f64| (t * std::f64::consts::PI).sin();
    if over {
        0.45 + 0.55 * round(at(y))
    } else {
        0.25 + 0.55 * round(at(x))
    }
}

/// Dark lines where a warped wave passes zero: 1 on the line.
fn vein(u: f64, v: f64, seed: u32) -> f64 {
    let warp = layered(u, v, (3, 3), seed);
    (1.0 - (TAU * (u + v + 1.6 * warp)).sin().abs()).powi(5)
}

/// Growth rings of a board that runs from left to right.
fn grain(u: f64, v: f64, seed: u32) -> f64 {
    let warp = layered(u, v, (2, 3), seed);
    let ring = 0.5 + 0.5 * (TAU * (5.0 * v + 1.4 * warp)).sin();
    0.65 * ring + 0.35 * noise(u, v, (3, 48), seed + 9)
}

fn pixel(id: &str, x: u32, y: u32) -> Rgb {
    let (u, v) = (
        f64::from(x) / f64::from(SIDE),
        f64::from(y) / f64::from(SIDE),
    );
    let speck = |seed: u32| hash(x, y, seed);
    match id {
        "paper" => mix(
            [236.0, 234.0, 228.0],
            [252.0, 251.0, 248.0],
            0.6 * layered(u, v, (12, 12), 1) + 0.4 * speck(2),
        ),
        "parchment" => mix(
            [221.0, 198.0, 152.0],
            [250.0, 238.0, 208.0],
            layered(u, v, (3, 3), 11) * 1.3 - 0.1 + 0.08 * speck(12),
        ),
        "canvas" => mix(
            [176.0, 160.0, 130.0],
            [240.0, 230.0, 208.0],
            weave(x, y, 4) * (0.85 + 0.15 * speck(21)),
        ),
        "linen" => mix(
            [188.0, 192.0, 196.0],
            [244.0, 245.0, 247.0],
            0.5 * noise(u, v, (96, 6), 31) + 0.5 * noise(u, v, (6, 96), 32),
        ),
        "denim" => {
            let twill = f64::from((x + y) % 6) / 5.0;
            mix(
                [36.0, 58.0, 104.0],
                [104.0, 134.0, 184.0],
                0.55 * twill + 0.45 * speck(41),
            )
        }
        "sand" => mix(
            [190.0, 158.0, 108.0],
            [240.0, 218.0, 172.0],
            0.45 * layered(u, v, (4, 4), 51) + 0.55 * speck(52),
        ),
        "cork" => {
            let base = mix(
                [172.0, 118.0, 66.0],
                [222.0, 172.0, 112.0],
                layered(u, v, (12, 12), 61),
            );
            let spot = noise(u, v, (16, 16), 62);
            mix(base, [104.0, 62.0, 32.0], (spot - 0.7) * 5.0)
        }
        "granite" => {
            let base = mix(
                [122.0, 122.0, 126.0],
                [206.0, 204.0, 202.0],
                noise(u, v, (32, 32), 71),
            );
            let dark = noise(u, v, (24, 24), 72);
            mix(base, [48.0, 48.0, 54.0], (dark - 0.68) * 6.0)
        }
        "marble" => mix(
            mix(
                [228.0, 228.0, 230.0],
                [252.0, 252.0, 252.0],
                layered(u, v, (3, 3), 81),
            ),
            [150.0, 152.0, 160.0],
            0.8 * vein(u, v, 82),
        ),
        "greenMarble" => mix(
            mix(
                [14.0, 62.0, 46.0],
                [42.0, 112.0, 84.0],
                layered(u, v, (4, 4), 91),
            ),
            [186.0, 218.0, 200.0],
            0.75 * vein(u, v, 92),
        ),
        "oak" => mix(
            [188.0, 138.0, 82.0],
            [232.0, 192.0, 136.0],
            grain(u, v, 101),
        ),
        _ => mix([62.0, 36.0, 22.0], [122.0, 78.0, 48.0], grain(u, v, 111)),
    }
}

/// Every texture.
pub fn textures() -> Vec<Texture> {
    IDS.iter()
        .filter_map(|&id| {
            let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let c = pixel(id, x, y).map(|c| c.round().clamp(0.0, 255.0) as u8);
                    pixels.extend([c[0], c[1], c[2], 255]);
                }
            }
            let png = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
                width: SIDE,
                height: SIDE,
                pixels,
            })?;
            Some(Texture {
                id,
                png: base64::engine::general_purpose::STANDARD.encode(png),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_repeat_without_a_seam() {
        // The step across the edge is like the steps inside.
        for id in IDS.iter().filter(|i| !matches!(**i, "sand" | "denim")) {
            let step = |a: Rgb, b: Rgb| (a[0] - b[0]).abs();
            let (mut edge, mut inside) = (0.0, 0.0);
            for y in 0..SIDE {
                edge += step(pixel(id, SIDE - 1, y), pixel(id, 0, y));
                inside += (0..SIDE - 1)
                    .map(|x| step(pixel(id, x, y), pixel(id, x + 1, y)))
                    .sum::<f64>()
                    / f64::from(SIDE - 1);
            }
            assert!(edge < inside * 3.0 + 200.0, "{id}: {edge} / {inside}");
        }
        assert_eq!(textures().len(), IDS.len());
    }
}
