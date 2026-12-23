//! Round 21 of the PDF windows (a child of `reader_window`; `docs/ui/REPORT-reader.md`,
//! "Vòng 21"): the look of new text markup, documents made here, and what shows over a pane
//! the product paints.
use super::{ReaderWindow, COLOR_HIGHLIGHT, COLOR_MARK};
use crate::Painter;
use bo_pdfread::{AnnotKind, PdfDocument};

/// Round 21 state of the window.
#[derive(Debug, Default)]
pub(crate) struct R21 {
    /// Opacity of new text markup in per cent, by kind (100 when not listed).
    opacity: Vec<(AnnotKind, u8)>,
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
            (true, AnnotKind::Highlight) => [255, 237, 0],
            (true, AnnotKind::Underline | AnnotKind::Squiggly) => [75, 153, 255],
            (true, AnnotKind::StrikeOut) => [249, 66, 68],
            (_, AnnotKind::Highlight) => COLOR_HIGHLIGHT,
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
        self.paint_open_menu(p);
        self.paint17(p);
        if let Some((d, _)) = &self.dialog {
            d.paint(p, &self.theme, self.size, true);
        }
        self.paint_extra_dialogs(p);
        self.paint_panels8_overlay(p);
        self.paint_tip9(p);
    }
}
