//! Round 21: ribbon groups in narrow windows (a child of `reader_window`), measured on the
//! reference editor at widths from 1300 to 500 px: large buttons become rows of small icons
//! with names, the rows lose their names, then whole groups become one button that shows the
//! group below it (from the right; the pointer tools last), and at last the row scrolls.
use super::{inside, Control, Kind, ReaderWindow};
use crate::{Input, Key, Painter, TextMeasure};
use bo_render::Rgba;

type Item = (&'static str, Kind);

/// Commands that become rows, by a command of their group.
const ROWS: [(&str, &[&str]); 26] = [
    (
        "menu.clipboard",
        &["tool.select", "home.snapshot", "menu.clipboard"],
    ),
    (
        "share.emailReview",
        &["share.sharedReview", "share.emailReview", "share.tracker"],
    ),
    (
        "share.emailReview11",
        &["share.emailReview11", "share.manageEmail", "share.tracker"],
    ),
    (
        "home.snapshot",
        &["home.snapshot", "ed.clipboard", "ed.bookmark"],
    ),
    ("menu.zoom", &["menu.fit", "view.reflow", "menu.rotate"]),
    (
        "cm.typewriter",
        &[
            "cm.typewriter",
            "tool.highlight",
            "tool.textbox",
            "cm.callout",
        ],
    ),
    (
        "draw.typewriter",
        &["draw.typewriter", "tool.textbox", "draw.callout"],
    ),
    (
        "conv.create",
        &[
            "conv.create",
            "conv.scanner",
            "conv.clipboard",
            "conv.web",
            "conv.form",
            "conv.portfolio",
            "conv.combine",
            "conv.blank",
            "conv.templateMenu",
        ],
    ),
    (
        "conv.officeMenu",
        &["conv.imageMenu", "conv.html", "conv.otherMenu"],
    ),
    ("conv.ocr", &["conv.ocr", "conv.quickOcr", "conv.suspect"]),
    (
        "ed.linkJoin",
        &["ed.linkJoin", "ed.spell", "ed.searchReplace"],
    ),
    (
        "ed.addText",
        &["ed.addText", "ed.addImageMenu", "ed.addShapes"],
    ),
    ("ed.webLinks", &["ed.link", "ed.bookmark", "ed.crossRef"]),
    ("tool.note", &["tool.note", "cm.file", "comment.file"]),
    ("ed.media", &["ed.imageAnnot", "ed.media", "ed.add3d"]),
    (
        "org.extract",
        &["org.extract", "org.reverse", "org.rearrange"],
    ),
    ("org.crop", &["org.rotateMenu", "org.crop", "org.resize"]),
    (
        "org.watermark",
        &["org.headerFooter", "org.bates", "org.pageNumbers"],
    ),
    (
        "comment.eraser",
        &[
            "menu.drawing",
            "draw.pencil",
            "cm.drawing",
            "cm.pencil",
            "comment.eraser",
        ],
    ),
    ("cm.stamp", &["cm.stamp", "cm.createMenu"]),
    (
        "comment.fdfMail",
        &[
            "comment.summarize",
            "comment.import",
            "menu.commentExport",
            "cm.summary",
            "cm.import",
            "cm.exportMenu",
            "comment.fdfMail",
            "menu.commentOptions",
            "comment.keep",
        ],
    ),
    (
        "view.readMode",
        &["view.reverse", "view.night", "view.textViewer"],
    ),
    (
        "form.reset",
        &[
            "form.toSheet",
            "form.import",
            "form.export",
            "form.toSheetMenu",
            "form.importData",
            "form.exportMenu",
        ],
    ),
    (
        "form.pageTemplates",
        &["form.xfa", "form.calcOrder", "form.tooltip"],
    ),
    (
        "prot.whiteout",
        &["prot.redactMenu", "prot.whiteout", "prot.protRedactMenu"],
    ),
    (
        "prot.timestamp",
        &[
            "prot.sign",
            "prot.signMenu",
            "prot.timestamp",
            "prot.validate",
        ],
    ),
];

/// Rows without a name from the start (the reference's columns of small icons); their names
/// stay as tooltips and in the full-width ribbon.
const NAMELESS: [&str; 32] = [
    "share.emailReview11",
    "share.manageEmail",
    "comment.fdfMail",
    "menu.commentOptions",
    "comment.keep",
    "conv.web",
    "conv.form",
    "conv.portfolio",
    "conv.combine",
    "conv.blank",
    "conv.templateMenu",
    "ed.addText",
    "ed.addImageMenu",
    "ed.addShapes",
    "ed.imageAnnot",
    "ed.media",
    "ed.add3d",
    "view.reverse",
    "view.night",
    "view.textViewer",
    "form.toSheet",
    "form.import",
    "form.export",
    "form.toSheetMenu",
    "form.importData",
    "form.exportMenu",
    "form.xfa",
    "form.calcOrder",
    "form.tooltip",
    "prot.signMenu",
    "prot.timestamp",
    "prot.validate",
];

/// Name of a group's one button, by commands the group has (the first line that fits).
const NAMES: [(&[&str], &str); 34] = [
    (&["tool.hand"], "pdfFold21.tools"),
    (&["menu.zoom"], "pdfFold21.view"),
    (&["cm.typewriter", "tool.highlight"], "pdfFold21.comment"),
    (&["tool.textbox", "tool.highlight"], "pdfFold21.comment"),
    (&["ed.editText"], "pdfFold21.edit"),
    (
        &["org.rotateMenu", "org.insertMenu"],
        "pdfFold21.pageOrganization",
    ),
    (&["ed.scanner"], "pdfFold21.convert"),
    (&["conv.create"], "pdfFold21.create"),
    (&["conv.officeMenu"], "pdfFold21.export"),
    (&["conv.ocr"], "pdfFold21.convert"),
    (&["ed.addText"], "pdfFold21.addContent"),
    (&["ed.webLinks"], "pdfFold21.links"),
    (&["tool.note"], "pdfFold21.pin"),
    (&["ed.media"], "pdfFold21.insert"),
    (&["org.insertMenu"], "pdfFold21.pages"),
    (&["org.crop"], "pdfFold21.transform"),
    (&["org.watermark"], "pdfFold21.pageMarks"),
    (&["tool.highlight"], "pdfFold21.textMarkup"),
    (&["cm.callout"], "pdfReader.typewriter"),
    (&["draw.callout"], "pdfReader.typewriter"),
    (&["comment.eraser"], "pdfDraw.drawing"),
    (&["comment.areaHighlight"], "pdfReader.highlight"),
    (&["cm.measure"], "pdfDraw.measure"),
    (&["cm.stamp"], "pdfFold21.stamps"),
    (&["menu.stamp"], "pdfFold21.stamps"),
    (&["comment.fdfMail"], "pdfFold21.manageComments"),
    (&["view.readMode"], "pdfFold21.documentViews"),
    (&["view.single"], "pdfFold21.displayMode"),
    (&["view.compare"], "pdfFold21.review"),
    (&["form.recognize"], "pdfFold21.formRecognition"),
    (&["fd.button"], "pdfFold21.formFields"),
    (&["form.pageTemplates"], "pdfFold21.edit"),
    (&["form.reset"], "pdfFold21.formData"),
    (&["prot.whiteout"], "pdfFold21.redaction"),
];
const MORE_NAMES: [(&[&str], &str); 5] = [
    (&["prot.batchEncrypt"], "pdfEditor.restrictAccess"),
    (&["prot.timestamp"], "pdfFold21.signature"),
    (&["share.tracker"], "pdfFold21.review"),
    (&["share.folder"], "pdfFold21.sendTo"),
    (&["prot.fillSign"], "pdfFold21.signature"),
];

/// Ids of the groups' one buttons, by the group's place.
const FOLD_IDS: [&str; 14] = [
    "fold.0", "fold.1", "fold.2", "fold.3", "fold.4", "fold.5", "fold.6", "fold.7", "fold.8",
    "fold.9", "fold.10", "fold.11", "fold.12", "fold.13",
];

/// State of the folded ribbon.
#[derive(Debug, Default)]
pub(crate) struct Fold21 {
    /// The group shown below its button, and the ribbon tab it belongs to.
    open: Option<(usize, usize)>,
    /// Its box (window pixels) and its controls in `controls`.
    pub(crate) pop: [f32; 4],
    pub(crate) range: (usize, usize),
    /// Control pressed in it.
    down: Option<&'static str>,
    /// Groups scrolled off at the left, and the tab they belong to.
    skip: (usize, usize),
    /// Scroll buttons shown: left, right.
    scroll: [Option<[f32; 4]>; 2],
}

/// A group: its items and the separator after it.
#[derive(Clone)]
struct Group {
    items: Vec<Item>,
    sep: Option<Item>,
}

fn has(g: &Group, id: &str) -> bool {
    g.items.iter().any(|i| i.0 == id)
}

fn groups(items: Vec<Item>) -> Vec<Group> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for it in items {
        if it.1 == Kind::Sep {
            if !cur.is_empty() {
                out.push(Group {
                    items: std::mem::take(&mut cur),
                    sep: Some(it),
                });
            }
        } else {
            cur.push(it);
        }
    }
    if !cur.is_empty() {
        out.push(Group {
            items: cur,
            sep: None,
        });
    }
    out
}

/// The groups of `items` (their commands only).
pub(super) fn group_items21(items: Vec<Item>) -> Vec<Vec<Item>> {
    groups(items).into_iter().map(|g| g.items).collect()
}

/// Key of the name of a group with these commands.
pub(super) fn group_name21(items: &[Item]) -> Option<&'static str> {
    let g = Group {
        items: items.to_vec(),
        sep: None,
    };
    let mut names = NAMES.iter().chain(&MORE_NAMES);
    names
        .find(|n| n.0.iter().all(|id| has(&g, id)))
        .map(|n| n.1)
}

/// The last three commands of the Comment tab, which turn into named rows before the others
/// (level 0).
const FIRST_ROWS: [&str; 3] = ["comment.fdfMail", "menu.commentOptions", "comment.keep"];

/// The group with its rows (level 1), or its rows without names (level 2).
fn rows(g: &Group, level: usize) -> Group {
    let ids = if level == 0 {
        &FIRST_ROWS[..]
    } else {
        ROWS.iter().find(|r| has(g, r.0)).map_or(&[][..], |r| r.1)
    };
    let mut g = g.clone();
    for (id, kind) in &mut g.items {
        let small = |label: &'static str| {
            if level > 1 || (level == 1 && NAMELESS.contains(id)) {
                ""
            } else {
                label
            }
        };
        match *kind {
            Kind::Big(icon, label, drop) if ids.contains(id) => {
                *kind = Kind::Row(icon, small(label), drop);
            }
            Kind::Row(icon, label, drop) => *kind = Kind::Row(icon, small(label), drop),
            _ => {}
        }
    }
    g
}

/// The group's one button; `None` when it is one already.
fn button(g: &Group, place: usize) -> Option<Item> {
    if g.items.len() < 2 {
        return None;
    }
    let label = NAMES
        .iter()
        .chain(&MORE_NAMES)
        .find(|n| n.0.iter().all(|id| has(g, id)))?
        .1;
    let (Kind::Big(icon, ..) | Kind::Small(icon) | Kind::Row(icon, ..)) = g.items.first()?.1 else {
        return None;
    };
    Some((FOLD_IDS.get(place)?, Kind::Big(icon, label, true)))
}

fn flat(groups: &[Group]) -> Vec<Item> {
    groups
        .iter()
        .flat_map(|g| g.items.iter().copied().chain(g.sep))
        .collect()
}

impl ReaderWindow {
    /// Lay out `items` in the ribbon body, folding groups until they fit.
    pub(crate) fn fit_ribbon21(&mut self, items: Vec<Item>, m: &dyn TextMeasure) {
        self.r21.fold.scroll = [None; 2];
        let first = self.controls.len();
        let limit = self.size.0 - self.ox18(32.0);
        let full = groups(items);
        let mut now = full.clone();
        if self.lay_items(&flat(&now), m) <= limit {
            self.r21.fold.skip = (0, self.ribbon_tab);
            return;
        }
        // The signature gallery of Fill & Sign has its own layout.
        if full.iter().any(|g| has(g, "fill.gallery")) {
            return;
        }
        let comment = full.iter().any(|g| has(g, "comment.fdfMail"));
        let n = full.len();
        let mut steps: Vec<(usize, usize)> = (0..n).rev().map(|i| (i, 1)).collect();
        if let Some(i) = full.iter().position(|g| has(g, FIRST_ROWS[0])) {
            steps.insert(0, (i, 0));
        }
        if !comment {
            steps.extend((0..n).rev().map(|i| (i, 2)));
        }
        steps.extend((0..n).rev().map(|i| (i, 3)));
        for (i, level) in steps {
            if level < 3 {
                let g = rows(&full[i], level);
                if g.items == now[i].items {
                    continue;
                }
                now[i] = g;
            } else if let Some(b) = button(&full[i], i) {
                now[i].items = vec![b];
            } else {
                continue;
            }
            self.controls.truncate(first);
            if self.lay_items(&flat(&now), m) <= limit {
                self.r21.fold.skip = (0, self.ribbon_tab);
                return;
            }
        }
        // One button each and still too wide: whole groups scroll.
        if self.r21.fold.skip.1 != self.ribbon_tab {
            self.r21.fold.skip = (0, self.ribbon_tab);
        }
        let skip = self.r21.fold.skip.0.min(n.saturating_sub(1));
        let arrow = self.px(16.0);
        let limit = limit - arrow;
        let from = self.ox18(11.2) + if skip > 0 { arrow } else { 0.0 };
        let mut end = n;
        while end > skip + 1 {
            self.controls.truncate(first);
            if self.lay_items_from(&flat(&now[skip..end]), m, from, self.body_y21()) <= limit {
                break;
            }
            end -= 1;
        }
        let (y, h) = (self.body_y21() - self.px(2.4), self.px(self.look.body_h));
        if skip > 0 {
            self.r21.fold.scroll[0] = Some([self.ox18(1.6), y, arrow, h]);
        }
        if end < n {
            self.r21.fold.scroll[1] = Some([limit + self.px(1.6), y, arrow, h]);
        }
        for (id, r) in ["fold.prev", "fold.next"]
            .into_iter()
            .zip(self.r21.fold.scroll)
        {
            if let Some(r) = r {
                self.controls.push(Control {
                    id,
                    kind: Kind::Small(""),
                    r,
                });
            }
        }
    }

    /// Top of the ribbon body's buttons.
    pub(crate) fn body_y21(&self) -> f32 {
        self.tabs_y() + self.px(self.look.tab_h) + self.px(self.look.body_gap)
    }

    /// Lay out the open group below its button; the last step of a layout.
    pub(crate) fn lay_fold21(&mut self, m: &dyn TextMeasure) {
        self.r21.fold.range = (0, 0);
        let Some((i, tab)) = self.r21.fold.open else {
            return;
        };
        let b = self.control_rect(FOLD_IDS[i]);
        let g = groups(self.ribbon_items()).into_iter().nth(i);
        let (Some(b), Some(g), true) = (b, g, tab == self.ribbon_tab) else {
            self.r21.fold.open = None;
            return;
        };
        let first = self.controls.len();
        let y = self.ribbon_bottom();
        let pad = self.px(6.4);
        let mut x = (b[0] - self.px(6.4)).max(1.0);
        let mut end = self.lay_items_from(&g.items, m, x + pad, y + pad);
        let over = end + pad - (self.size.0 - 2.0);
        if over > 0.0 && x > 1.0 {
            x = (x - over).max(1.0).round();
            self.controls.truncate(first);
            end = self.lay_items_from(&g.items, m, x + pad, y + pad);
        }
        let h = self.px(self.look.body_h) + 2.0 * pad;
        self.r21.fold.pop = [x, y, (end + pad - x).round(), h.round()];
        self.r21.fold.range = (first, self.controls.len());
    }

    pub(crate) fn fold_open21(&self) -> bool {
        self.r21.fold.open.is_some()
    }

    pub(super) fn close_fold21(&mut self, m: &dyn TextMeasure) {
        self.r21.fold.open = None;
        self.r21.fold.down = None;
        self.hover = None;
        self.relayout(m);
    }

    /// The control of the open group at a point.
    pub(crate) fn fold_control21(&self, x: f32, y: f32) -> Option<Control> {
        let (a, b) = self.r21.fold.range;
        self.controls
            .get(a..b)?
            .iter()
            .find(|c| !matches!(c.kind, Kind::Sep) && inside(c.r, x, y))
            .copied()
    }

    /// A click on a group's one button or on a scroll button; true when it was one.
    pub(crate) fn click_fold21(&mut self, id: &str, m: &dyn TextMeasure) -> bool {
        let skip = &mut self.r21.fold.skip.0;
        match id {
            "fold.prev" => *skip = skip.saturating_sub(1),
            "fold.next" => *skip += 1,
            _ => {
                let Some(i) = FOLD_IDS.iter().position(|f| *f == id) else {
                    return false;
                };
                self.r21.fold.open = Some((i, self.ribbon_tab));
            }
        }
        self.relayout(m);
        true
    }

    /// Input while a group shows below its button; `Some(redraw)` when taken.
    pub(crate) fn fold_input21(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if !self.fold_open21() || self.modal_open() {
            return None;
        }
        match *input {
            Input::Move { x, y } | Input::Drag { x, y } => {
                let id = self.fold_control21(x, y).map(|c| c.id);
                self.pointer = (x, y);
                Some(std::mem::replace(&mut self.hover, id) != id)
            }
            Input::Press { x, y, .. } => {
                if inside(self.r21.fold.pop, x, y) {
                    self.r21.fold.down = self.fold_control21(x, y).map(|c| c.id);
                    self.hover = self.r21.fold.down;
                    return Some(true);
                }
                // A press elsewhere closes it; on the ribbon it also does its own work.
                let own = self.r21.fold.open.map(|o| FOLD_IDS[o.0]);
                let again = own
                    .and_then(|id| self.control_rect(id))
                    .is_some_and(|r| inside(r, x, y));
                self.close_fold21(m);
                (again || y > self.ribbon_bottom()).then_some(true)
            }
            Input::Release { x, y } => {
                let down = self.r21.fold.down.take();
                if let Some(c) = self.fold_control21(x, y).filter(|c| Some(c.id) == down) {
                    if self.enabled(c.id) {
                        self.click(c.id, c.r, m);
                        // A drop-down opens over the group, which stays until it closes.
                        if self.menu.is_none() && !self.asks_menu21(c.kind) {
                            self.close_fold21(m);
                        }
                    }
                }
                Some(true)
            }
            Input::Key(Key::Escape, _) => {
                self.close_fold21(m);
                Some(true)
            }
            Input::Key(..) | Input::Wheel(_) => {
                self.close_fold21(m);
                None
            }
            _ => None,
        }
    }

    /// A drop-down whose menu the product window opens when it gets the command.
    fn asks_menu21(&self, kind: Kind) -> bool {
        self.profile.is_some() && matches!(kind, Kind::Big(_, _, true) | Kind::Row(_, _, true))
    }

    /// After an input: a group closes with the menu opened from it.
    pub(crate) fn after_fold21(&mut self, had_menu: bool, m: &dyn TextMeasure) {
        if had_menu && self.fold_open21() && self.menu.is_none() {
            self.close_fold21(m);
        }
    }

    /// The scroll buttons of a ribbon that is too wide even folded.
    pub(crate) fn paint_scroll21(&self, p: &mut dyn Painter) {
        for (r, dir) in self.r21.fold.scroll.iter().zip([-1.0_f32, 1.0]) {
            let Some(r) = *r else { continue };
            let edge = Rgba(126, 157, 185, 255);
            p.fill_rect(r[0], r[1], r[2], r[3], edge);
            let face = self.look.chrome;
            p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, face);
            let (cx, cy, a) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, self.px(4.0));
            let tri = [
                bo_render::PathSeg::M(cx - dir * a / 2.0, cy - a),
                bo_render::PathSeg::L(cx + dir * a / 2.0, cy),
                bo_render::PathSeg::L(cx - dir * a / 2.0, cy + a),
                bo_render::PathSeg::Z,
            ];
            p.path(&tri, Some(self.look.label_ink), None);
        }
    }

    /// The open group, over the document.
    pub(crate) fn paint_fold21(&mut self, p: &mut dyn Painter) {
        if !self.fold_open21() {
            return;
        }
        let r = self.r21.fold.pop;
        p.fill_rect(r[0], r[1], r[2], r[3], self.look.edge);
        let face = self.look.chrome;
        p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, face);
        let (a, b) = self.r21.fold.range;
        let list = self.controls.get(a..b).unwrap_or_default().to_vec();
        self.paint_controls(p, &list);
    }
}

#[cfg(test)]
#[path = "reader_fold21_tests.rs"]
mod tests;
