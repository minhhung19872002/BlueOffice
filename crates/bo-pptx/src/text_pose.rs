//! How the box of a text lies in its shape (ECMA-376 Part 1, §21.1.2.1.1 bodyPr): `@rot` turns it
//! about its middle, `@upright` keeps it level however the shape is turned. Measured on the
//! reference presentation app: the box keeps the size of the shape, but an upright one lies
//! across a shape turned by 45° to 135° (or 225° to 315°).

use bo_model::slide::BodyProps;

/// The box of a text against its shape.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextPose {
    /// Degrees clockwise about the middle of the shape.
    pub angle: f64,
    /// Quarter turns of the shape an upright text makes up for, 0 to 3.
    quarters: u8,
}

/// 60,000ths of a degree.
fn degrees(v: i32) -> f64 {
    f64::from(v) / 60_000.0
}

/// The pose of the text of a shape turned by `rot` (60,000ths of a degree, as its text is drawn).
pub fn text_pose(bp: &BodyProps, rot: i32) -> TextPose {
    let own = degrees(bp.rot.unwrap_or(0));
    let upright = bp
        .attrs
        .iter()
        .any(|(k, v)| k == "upright" && matches!(v.as_str(), "1" | "true"));
    if !upright {
        return TextPose {
            angle: own,
            quarters: 0,
        };
    }
    let turned = degrees(rot).rem_euclid(360.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let quarters = ((turned + 45.0) / 90.0).floor() as u8 % 4;
    TextPose {
        angle: own - turned,
        quarters,
    }
}

impl TextPose {
    /// The box lies across the shape.
    pub fn across(self) -> bool {
        self.quarters % 2 == 1
    }

    /// Size of the text's box in a shape of this size (and the other way round).
    pub fn size(self, (w, h): (f64, f64)) -> (f64, f64) {
        if self.across() {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// The text rectangle `[l, t, r, b]` of a `w` × `h` shape in the text's box.
    pub(crate) fn rect(self, [l, t, r, b]: [f64; 4], (w, h): (f64, f64)) -> [f64; 4] {
        match self.quarters {
            // What was the bottom of the shape is on the left of the page.
            1 => [h - b, l, h - t, r],
            2 => [w - r, h - b, w - l, h - t],
            3 => [t, w - r, b, w - l],
            _ => [l, t, r, b],
        }
    }

    /// Matrix from the text's box to the `w` × `h` box of the shape; `None`: they are the same.
    pub(crate) fn matrix(self, (w, h): (f64, f64)) -> Option<[f64; 6]> {
        if self.angle.rem_euclid(360.0) == 0.0 && !self.across() {
            return None;
        }
        let (s, c) = self.angle.to_radians().sin_cos();
        let (tw, th) = self.size((w, h));
        let (x, y) = (-tw / 2.0, -th / 2.0);
        Some([
            c,
            s,
            -s,
            c,
            w / 2.0 + c * x - s * y,
            h / 2.0 + s * x + c * y,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upright() -> BodyProps {
        BodyProps {
            attrs: vec![("upright".into(), "1".into())],
            ..BodyProps::default()
        }
    }

    #[test]
    fn upright_text_lies_across_a_shape_on_its_side() {
        for (deg, across) in [(0, false), (30, false), (60, true), (90, true), (120, true)] {
            let p = text_pose(&upright(), deg * 60_000);
            assert_eq!(p.across(), across, "{deg}");
            assert!((p.angle + f64::from(deg)).abs() < 1e-9);
        }
        assert!(!text_pose(&upright(), 180 * 60_000).across());
        assert!(text_pose(&upright(), -90 * 60_000).across());
    }

    #[test]
    fn the_middle_stays_and_a_rectangle_keeps_its_side() {
        let p = text_pose(&upright(), 90 * 60_000);
        let size = (200.0, 80.0);
        assert_eq!(p.size(size), (80.0, 200.0));
        let [a, b, c, d, e, f] = p.matrix(size).unwrap_or_default();
        let at = |x: f64, y: f64| (a * x + c * y + e, b * x + d * y + f);
        let (x, y) = at(40.0, 100.0);
        assert!((x - 100.0).abs() < 1e-9 && (y - 40.0).abs() < 1e-9);
        // The upper left corner of the page is the lower left one of the shape turned by 90°.
        let (x, y) = at(0.0, 0.0);
        assert!(x.abs() < 1e-9 && (y - 80.0).abs() < 1e-9, "{x} {y}");
        assert_eq!(
            p.rect([10.0, 0.0, 200.0, 60.0], size),
            [20.0, 10.0, 80.0, 200.0]
        );
        let turned = BodyProps {
            rot: Some(1_800_000),
            ..BodyProps::default()
        };
        assert!((text_pose(&turned, 0).angle - 30.0).abs() < 1e-9);
        assert_eq!(
            text_pose(&BodyProps::default(), 5_400_000).matrix(size),
            None
        );
    }
}
