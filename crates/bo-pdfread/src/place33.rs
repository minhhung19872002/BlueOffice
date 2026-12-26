//! Where a page is and how it lies, so that what is remembered about a place on a page (a
//! redaction mark not applied yet) finds the same place after pages were moved, turned or cropped.
use crate::{ObjectId, PdfDocument};

/// One page of a document at a certain moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePlace {
    id: ObjectId,
    rotate: u16,
    /// Crop box in user space: x0, y0, x1, y1.
    crop: [f32; 4],
}

/// Turn a box (left, top, right, bottom) of a page of `size` clockwise by quarter turns.
fn turn(mut r: [f32; 4], mut size: (f32, f32), turns: u16) -> [f32; 4] {
    for _ in 0..turns % 4 {
        r = [size.1 - r[3], r[0], size.1 - r[1], r[2]];
        size = (size.1, size.0);
    }
    r
}

impl PagePlace {
    /// Whether both are the same page, wherever it stands now.
    #[must_use]
    pub fn same_page(&self, other: &Self) -> bool {
        self.id == other.id
    }

    fn upright(&self) -> (f32, f32) {
        (self.crop[2] - self.crop[0], self.crop[3] - self.crop[1])
    }

    /// A box in page points of this page as it was, in page points of the page as it is `now`.
    #[must_use]
    pub fn carry(&self, now: &Self, r: [f32; 4]) -> [f32; 4] {
        if self == now {
            return r;
        }
        let (w, h) = self.upright();
        let quarter = self.rotate / 90 % 4;
        let shown = if quarter % 2 == 1 { (h, w) } else { (w, h) };
        let r = turn(r, shown, 4 - quarter);
        let (dx, dy) = (self.crop[0] - now.crop[0], now.crop[3] - self.crop[3]);
        let r = [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
        turn(r, now.upright(), now.rotate / 90 % 4)
    }
}

impl PdfDocument {
    /// The pages in their order.
    #[must_use]
    pub fn page_places(&self) -> Vec<PagePlace> {
        let place = |p: &crate::PageInfo| PagePlace {
            id: p.id,
            rotate: p.rotate,
            crop: p.crop,
        };
        self.pages.iter().map(place).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) {
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3), "{a:?}");
    }

    #[test]
    fn a_box_follows_turns_and_crops() {
        let at = |rotate, crop| PagePlace {
            id: (1, 0),
            rotate,
            crop,
        };
        let full = [0.0, 0.0, 600.0, 800.0];
        let (up, right) = (at(0, full), at(90, full));
        let r = [10.0, 20.0, 110.0, 50.0];
        close(up.carry(&right, r), [750.0, 10.0, 780.0, 110.0]);
        close(right.carry(&up, [750.0, 10.0, 780.0, 110.0]), r);
        let half = at(180, full);
        close(half.carry(&right, half_of(r)), up.carry(&right, r));
        // 5 points cut off on the left, 15 at the top.
        let cut = at(0, [5.0, 0.0, 600.0, 785.0]);
        close(up.carry(&cut, r), [5.0, 5.0, 105.0, 35.0]);
        close(cut.carry(&up, [5.0, 5.0, 105.0, 35.0]), r);
    }

    fn half_of(r: [f32; 4]) -> [f32; 4] {
        [600.0 - r[2], 800.0 - r[3], 600.0 - r[0], 800.0 - r[1]]
    }
}
