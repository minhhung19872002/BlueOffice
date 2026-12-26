//! Size and position of a floating object as a percentage of the page or its margins
//! ([MS-DOCX] §2.18 `wp14:sizeRelH`, `wp14:sizeRelV`, `wp14:pctPosHOffset`,
//! `wp14:pctPosVOffset`).
//!
//! The extent and the offsets of the object (ECMA-376 Part 1, §20.4.2.7 extent, §20.4.2.12
//! posOffset) always hold the result, as in the file, where they are what older applications
//! read. A percentage remembers the result it gave: once something else sets the extent or the
//! offset (a drag, a size typed in), it no longer counts.

use crate::{Block, Emu, Image, PageSetup, RunContent};
use serde::{Deserialize, Serialize};

/// Thousandths of a percent in the whole.
const WHOLE: i64 = 100_000;

/// A length as a share of an area of the page.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Percent {
    /// `relativeFrom`: `page`, `margin`, `leftMargin`, …
    pub relative: String,
    /// Thousandths of a percent.
    pub value: i32,
    /// The length it gave (EMU).
    pub gave: Emu,
}

/// The percentages of a floating object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Percents {
    /// Width (`wp14:sizeRelH`).
    pub width: Option<Percent>,
    /// Height (`wp14:sizeRelV`).
    pub height: Option<Percent>,
    /// Horizontal position (`wp14:pctPosHOffset`).
    pub x: Option<Percent>,
    /// Vertical position (`wp14:pctPosVOffset`).
    pub y: Option<Percent>,
}

impl Percents {
    /// Nothing is a percentage.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Percents::default()
    }
}

/// Left edge and width of the area `from` names on the page (`ST_SizeRelFromH`; §20.4.3.4
/// `ST_RelFromH`).
#[must_use]
pub fn area_h(page: &PageSetup, from: &str) -> (Emu, Emu) {
    let (w, l, r) = (page.width.0, page.margin_left.0, page.margin_right.0);
    let (start, size) = match from {
        "page" => (0, w),
        "leftMargin" | "insideMargin" => (0, l),
        "rightMargin" | "outsideMargin" => (w - r, r),
        _ => (l, w - l - r),
    };
    (twips(start), twips(size))
}

/// Top edge and height of the area `from` names on the page (`ST_SizeRelFromV`; §20.4.3.5
/// `ST_RelFromV`).
#[must_use]
pub fn area_v(page: &PageSetup, from: &str) -> (Emu, Emu) {
    // A negative margin lets the text run under the header; its size is the same.
    let (h, t, b) = (
        page.height.0,
        page.margin_top.0.abs(),
        page.margin_bottom.0.abs(),
    );
    let (start, size) = match from {
        "page" => (0, h),
        "topMargin" | "insideMargin" => (0, t),
        "bottomMargin" | "outsideMargin" => (h - b, b),
        _ => (t, h - t - b),
    };
    (twips(start), twips(size))
}

fn twips(v: i32) -> Emu {
    Emu(i64::from(v.max(0)) * 635)
}

/// `value` thousandths of a percent of `area`.
#[must_use]
pub fn share(area: Emu, value: i32) -> Emu {
    Emu((area.0 * i64::from(value) + WHOLE / 2).div_euclid(WHOLE))
}

impl Image {
    /// The percentages that count: those whose result is still the size or offset.
    #[must_use]
    pub fn percents(&self) -> Percents {
        let Some(a) = &self.anchor else {
            return Percents::default();
        };
        let Some(p) = a.percent.as_deref() else {
            return Percents::default();
        };
        let keep = |p: &Option<Percent>, now: Emu| p.clone().filter(|p| p.gave == now);
        Percents {
            width: keep(&p.width, self.width),
            height: keep(&p.height, self.height),
            x: keep(&p.x, a.x).filter(|_| a.h_align.is_none()),
            y: keep(&p.y, a.y).filter(|_| a.v_align.is_none()),
        }
    }

    /// Sets the percentages and the size and offsets (from the page) they give on `page`.
    pub fn set_percents(&mut self, mut p: Percents, page: &PageSetup) {
        let Some(a) = self.anchor.as_mut() else {
            return;
        };
        if let Some(w) = &mut p.width {
            w.gave = Emu(share(area_h(page, &w.relative).1, w.value).0.max(12_700));
            self.width = w.gave;
        }
        if let Some(h) = &mut p.height {
            h.gave = Emu(share(area_v(page, &h.relative).1, h.value).0.max(12_700));
            self.height = h.gave;
        }
        if let Some(x) = &mut p.x {
            let (start, size) = area_h(page, &x.relative);
            x.gave = Emu(start.0 + share(size, x.value).0);
            (a.x, a.h_align) = (x.gave, None);
            "page".clone_into(&mut a.h_relative);
        }
        if let Some(y) = &mut p.y {
            let (start, size) = area_v(page, &y.relative);
            y.gave = Emu(start.0 + share(size, y.value).0);
            (a.y, a.v_align) = (y.gave, None);
            "page".clone_into(&mut a.v_relative);
        }
        a.percent = (!p.is_empty()).then(|| Box::new(p));
    }

    /// The size and offsets follow `page`; `true` when they changed.
    pub fn fit_percents(&mut self, page: &PageSetup) -> bool {
        if self.anchor.as_ref().is_none_or(|a| a.percent.is_none()) {
            return false;
        }
        let p = self.percents();
        let mut new = self.clone();
        new.set_percents(p, page);
        let changed = new != *self;
        if changed {
            *self = new;
        }
        changed
    }
}

/// Fits the floating objects of a block to `page`; `true` when one changed.
pub fn fit_block(block: &mut Block, page: &PageSetup) -> bool {
    let mut changed = false;
    match block {
        Block::Paragraph(p) => {
            for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
                if let RunContent::Image(img) = c {
                    changed |= img.fit_percents(page);
                }
            }
        }
        Block::Table(t) => {
            for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                for b in &mut cell.blocks {
                    changed |= fit_block(b, page);
                }
            }
        }
        Block::Opaque(_) => {}
    }
    changed
}
