//! How the shapes of `.ppt`, `.doc` and `.xls` drawings are turned.

use crate::ppt_draw::Props;

/// The turn of a shape ([MS-ODRAW] §2.3.18.5 rotation, 16.16 fixed-point degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Turn {
    /// Degrees clockwise, 0 to 360, as the shape is seen after it is mirrored: what ECMA-376
    /// Part 1, §20.1.7.6 xfrm@rot has.
    pub shown: f64,
    /// The anchor is the box of the shape on its side: width and height are exchanged about the
    /// centre.
    pub on_side: bool,
}

impl Turn {
    /// `shown` in 60 000ths of a degree (ECMA-376 Part 1, §20.1.10.3 ST_Angle).
    #[allow(clippy::cast_possible_truncation)] // below 21 600 000
    pub fn angle(self) -> i32 {
        ((self.shown * 60_000.0).round() as i32).rem_euclid(21_600_000)
    }
}

/// The turn of a shape with the `flags` of its OfficeArtFSP (§2.2.40: 0x40 fFlipH, 0x80 fFlipV).
///
/// Measured with shapes the reference applications saved in all three formats: a shape mirrored
/// in one direction has its angle the other way round in the file (30° is -30°), one that is not
/// mirrored or in both has it as it is. Whether the anchor is that of the shape on its side goes
/// by the angle in the file: at 135° it is for a shape mirrored once (225° there) and is not for
/// the others.
pub(crate) fn turn(props: &Props, flags: u32) -> Turn {
    turned_by(props.get(0x0004).unwrap_or(0).cast_signed(), flags)
}

/// The turn of a shape whose rotation property is `fixed`.
pub(crate) fn turned_by(fixed: i32, flags: u32) -> Turn {
    let told = (f64::from(fixed) / 65_536.0).rem_euclid(360.0);
    let once = (flags & 0x40 != 0) != (flags & 0x80 != 0);
    Turn {
        shown: if once { -told } else { told }.rem_euclid(360.0),
        on_side: (45.0..135.0).contains(&told) || (225.0..315.0).contains(&told),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // source: decks and documents of the reference applications: what a shape turned by `shown`
    // has in the file with neither, one and both ways of mirroring, and whether its box is on
    // its side.
    #[test]
    fn a_shape_mirrored_once_turns_the_other_way() {
        let cases = [
            (
                30,
                [
                    (0, 30, false),
                    (0x40, -30, false),
                    (0x80, -30, false),
                    (0xC0, 30, false),
                ],
            ),
            (
                90,
                [
                    (0, 90, true),
                    (0x40, -90, true),
                    (0x80, -90, true),
                    (0xC0, 90, true),
                ],
            ),
            (
                135,
                [
                    (0, 135, false),
                    (0x40, 225, true),
                    (0x80, 225, true),
                    (0xC0, 135, false),
                ],
            ),
            (
                200,
                [
                    (0, -160, false),
                    (0x40, 160, false),
                    (0x80, 160, false),
                    (0xC0, -160, false),
                ],
            ),
        ];
        for (shown, files) in cases {
            for (flags, told, on_side) in files {
                let mut props = Props::default();
                props.set(0x0004, i32::cast_unsigned(told << 16));
                let t = turn(&props, flags);
                assert!(
                    (t.shown - f64::from(shown)).abs() < 1e-6,
                    "{shown} {flags:x}"
                );
                assert_eq!(t.on_side, on_side, "{shown} {flags:x}");
            }
        }
        let still = turn(&Props::default(), 0x40);
        assert!(still.shown == 0.0 && !still.on_side);
    }
}
