//! Round 21 of the PDF windows (a child of `reader_window`; `docs/ui/REPORT-reader.md`,
//! "Vòng 21"): the look of new text markup, documents made here, and what shows over a pane
//! the product paints.
use super::{rounded, ReaderWindow, COLOR_HIGHLIGHT, COLOR_MARK, MUTED, TEXT, WHITE};
use crate::reader_icons::{self, Ink};
use crate::Painter;
use bo_pdfread::{AnnotKind, PdfDocument};
use bo_render::Rgba;

/// Round 21 state of the window.
#[derive(Debug, Default)]
pub(crate) struct R21 {
    /// Opacity of new text markup in per cent, by kind (100 when not listed).
    opacity: Vec<(AnnotKind, u8)>,
    /// Ribbon groups folded in a narrow window.
    pub(crate) fold: super::fold21::Fold21,
}

impl ReaderWindow {
    /// Open a document made here (blank, converted, signed…): it is in no file yet, so it
    /// counts as changed and closing asks to save it, as measured on the reference.
    pub fn open_new(&mut self, mut doc: PdfDocument, name: &str) {
        doc.mark_unsaved();
        self.open(doc, name, None);
    }

    /// The colour text markup `kind` starts with (BlueEditor: measured on the reference).
    pub(crate) fn markup_colour21(&self, kind: AnnotKind) -> [u8; 3] {
        match (self.profile.is_some(), kind) {
            (true, AnnotKind::Underline | AnnotKind::Squiggly) => [75, 153, 255],
            (true, AnnotKind::StrikeOut) => [249, 66, 68],
            (_, AnnotKind::Highlight) => COLOR_HIGHLIGHT,
            (false, AnnotKind::Underline) => [51, 158, 0],
            (false, AnnotKind::Squiggly) => [45, 98, 244],
            (false, AnnotKind::StrikeOut) => [255, 0, 0],
            _ => COLOR_MARK,
        }
    }

    /// Colour and opacity (per cent) of new text markup of `kind`.
    pub(crate) fn markup_look21(&self, kind: AnnotKind) -> ([u8; 3], u8) {
        let colour = self
            .nine
            .default_color(kind)
            .unwrap_or_else(|| self.markup_colour21(kind));
        let opacity = self.r21.opacity.iter().find(|o| o.0 == kind);
        (colour, opacity.map_or(100, |o| o.1))
    }

    pub(crate) fn set_markup_look21(
        &mut self,
        kind: AnnotKind,
        colour: Option<[u8; 3]>,
        opacity: Option<u8>,
    ) {
        if let Some(c) = colour {
            self.nine.set_default_color(kind, c);
        }
        if let Some(v) = opacity {
            self.r21.opacity.retain(|o| o.0 != kind);
            self.r21.opacity.push((kind, v.min(100)));
        }
    }

    /// What shows over everything else: the open menu, dialogs and the tooltip.
    pub(crate) fn paint_top21(&mut self, p: &mut dyn Painter) {
        self.paint_fold21(p);
        self.paint_open_menu(p);
        self.paint17(p);
        if let Some((d, _)) = &self.dialog {
            d.paint(p, &self.theme, self.size, true);
        }
        self.paint_caret24(p);
        self.paint_extra_dialogs(p);
        self.paint_stamps24(p);
        self.heard31(super::access32::Own::Filter, p, |w, p| {
            w.paint_panels8_overlay(p);
        });
        self.paint_tip9(p);
        if self.profile.is_none() {
            self.paint_box25(p);
            self.paint_dialogs25(p);
        }
    }

    // ---- Title bar of a narrow window ---------------------------------------------------------

    /// Where the window buttons start.
    fn window_buttons21(&self) -> f32 {
        self.size.0 - self.frame18() - 3.0 * self.px(41.6)
    }

    /// The quick access commands with room beside the start of the title: the last ones go
    /// first, as in the reference.
    pub(crate) fn quick_that_fits21(
        &self,
        mut list: Vec<(&'static str, &'static str)>,
    ) -> Vec<(&'static str, &'static str)> {
        // The menu button (24 after a gap of 9.6) and some of the title.
        let room = self.window_buttons21() - self.ox18(self.look.quick_x) - self.px(33.6 + 80.0);
        let step = self.px(self.quick_step19());
        let width = |list: &[(&'static str, &'static str)]| {
            list.iter()
                .map(|q| step + self.px(self.quick_arrow19(q.0)))
                .sum::<f32>()
        };
        while !list.is_empty() && width(&list) > room {
            list.pop();
        }
        list
    }

    /// Width of the title bar's search box; 0 (no box) when it would reach the window buttons.
    pub(crate) fn search_width21(&self) -> f32 {
        let least = self.px(120.0);
        let room = self.window_buttons21() - self.px(8.0) - self.ox18(464.0);
        if room < least {
            return 0.0;
        }
        self.px(366.4)
            .min((self.size.0 - self.px(560.0)).max(least))
            .min(room)
    }

    /// Type in the search box, or in the search pane when the window has no room for the box.
    pub(crate) fn focus_search21(&mut self) {
        if self.search[2] > 0.0 {
            self.search_focus = true;
        } else {
            self.open_search9();
        }
    }

    pub(crate) fn paint_search21(&self, p: &mut dyn Painter) {
        if self.search[2] <= 0.0 {
            return;
        }
        let s = self.search;
        let edge = if self.search_focus {
            self.theme.accent
        } else {
            self.look.edge
        };
        p.path(
            &rounded(
                s[0] + 0.5,
                s[1] + 0.5,
                s[2] - 1.0,
                s[3] - 1.0,
                self.search_radius18(),
            ),
            Some(WHITE),
            Some((edge, 1.0)),
        );
        let si = self.px(19.2);
        reader_icons::draw(
            p,
            "search",
            s[0] + self.px(6.4),
            s[1] + ((s[3] - si) / 2.0).round(),
            si,
            Ink {
                ink: Rgba(90, 90, 92, 255),
                accent: TEXT,
            },
        );
        let sst = self.style(self.search_font18(), false);
        let (stext, scol) = if self.search_text.is_empty() && !self.search_focus {
            (self.t(self.look.search_hint), MUTED)
        } else {
            (self.search_text.clone(), TEXT)
        };
        let sty = s[1] + ((s[3] - sst.size * 1.33) / 2.0).round();
        // Words longer than the box: their end is shown, where they are typed.
        let room = self.box_room38() - self.px(33.6);
        let left = s[0] + self.px(33.6);
        let wide = self.width_of(&self.search_text, sst) + 2.0;
        let typed = self.search_focus && !self.search_text.is_empty();
        let over = if typed { (wide - room).max(0.0) } else { 0.0 };
        p.push_clip(left, s[1], room, s[3]);
        p.text(&stext, left - over, sty, sst, scol);
        if self.search_focus {
            let cx = (left - over + wide - 1.0).round();
            p.fill_rect(cx, sty, 1.0, sst.size * 1.33, TEXT);
        }
        p.pop_clip();
    }
}
