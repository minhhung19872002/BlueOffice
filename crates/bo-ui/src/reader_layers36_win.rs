//! Round 36 (a child of `panels8`): the menu of the Layers panel. Looking — which layers are
//! listed, the states for printing and exporting, open and closed groups — works in both apps;
//! changing the layers is the editor's (`editor_layers36`).
use super::{Choice, Hit, MenuItem, ReaderWindow};
use bo_pdfread::{LayerRow, LayerStates};
use std::collections::HashSet;

/// How the list is shown.
#[derive(Debug, Default)]
pub(crate) struct List36 {
    /// Only the layers of the page in view.
    page_only: bool,
    /// Rows whose children are not shown (index in the whole list).
    closed: HashSet<usize>,
}

/// Commands of the menu: id, text, the editor's only.
const ROWS: [(&str, &str, bool); 13] = [
    ("layers36.all", "pdfLayers36.all", false),
    ("layers36.page", "pdfLayers36.page", false),
    ("layers36.reset", "pdfLayers36.reset", false),
    ("layers36.expand", "pdfLayers36.expand", false),
    ("layers36.collapse", "pdfLayers36.collapse", false),
    ("layers36.print", "pdfLayers36.print", false),
    ("layers36.export", "pdfLayers36.export", false),
    ("layers36.show", "pdfLayers36.show", false),
    ("layers36.import", "pdfImport37.menu", true),
    ("layers36.merge", "pdfLayers36.merge", true),
    ("layers36.flatten", "pdfLayers36.flatten", true),
    ("layers36.delete", "pdfLayers36.delete", true),
    ("layers36.props", "pdfLayers36.props", true),
];

/// Whether row `i` has rows under it.
pub(super) fn parent(rows: &[LayerRow], i: usize) -> bool {
    rows.get(i + 1).is_some_and(|n| n.depth > rows[i].depth)
}

impl ReaderWindow {
    /// The rows shown, with their place in the whole list.
    pub(super) fn layer_rows36(&self) -> Vec<(usize, LayerRow)> {
        let Some(v) = self.view() else {
            return Vec::new();
        };
        let rows = v.doc().layers();
        let list = &self.panels8.layers36;
        let on_page = list
            .page_only
            .then(|| v.doc().layers_on_page(v.current_page()));
        let mut under: Option<usize> = None;
        let mut out = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if under.is_some_and(|d| r.depth > d) {
                continue;
            }
            under = list.closed.contains(&i).then_some(r.depth);
            let used = |r: &LayerRow| {
                r.group
                    .is_none_or(|g| on_page.as_ref().is_none_or(|p| p.contains(&g)))
            };
            // A heading stays while something under it does.
            let below = rows[i + 1..].iter().take_while(|n| n.depth > r.depth);
            let shown = match r.group {
                Some(_) => used(r) || below.clone().any(used),
                None => on_page.is_none() || below.clone().any(|n| n.group.is_some() && used(n)),
            };
            if shown {
                out.push((i, r.clone()));
            }
        }
        out
    }

    /// Whether the rows under row `i` are not shown.
    pub(super) fn layer_closed36(&self, i: usize) -> bool {
        self.panels8.layers36.closed.contains(&i)
    }

    /// The triangle of row `i`.
    pub(super) fn fold_layer36(&mut self, i: usize) {
        let closed = &mut self.panels8.layers36.closed;
        if !closed.remove(&i) {
            closed.insert(i);
        }
    }

    /// The layer chosen in the panel.
    pub(crate) fn layer_chosen36(&self) -> Option<usize> {
        let n = self.view().map_or(0, |v| v.doc().layer_count());
        self.panels8.layer_selected.filter(|g| *g < n)
    }

    /// Where the name of layer `g` was painted.
    #[cfg(test)]
    pub(crate) fn layer_name_box36(&self, g: usize) -> Option<[f32; 4]> {
        let rows = &self.panels8.rows;
        rows.iter().find(|r| r.1 == Hit::LayerName(g)).map(|r| r.0)
    }

    /// The middle of a panel's tool (tests).
    #[cfg(test)]
    pub(crate) fn panel_tool_point36(&self, id: &str) -> Option<(f32, f32)> {
        let b = self.panels8.tools.iter().find(|t| t.0 == id)?.1;
        Some((b[0] + b[2] / 2.0, b[1] + b[3] / 2.0))
    }

    /// Layers came, went or have another order.
    pub(crate) fn layers_changed36(&mut self) {
        self.panels8.layer_selected = None;
        self.panels8.layers36.closed.clear();
    }

    /// The menu under its button.
    pub(super) fn layer_menu36(&mut self) {
        let Some(b) = self.panels8.tools.iter().find(|t| t.0 == "layers36.menu") else {
            return;
        };
        let b = b.1;
        let Some(d) = self.view().map(crate::ReaderView::doc) else {
            return;
        };
        let rows = d.layers();
        let (n, folds) = (d.layer_count(), (0..rows.len()).any(|i| parent(&rows, i)));
        let page_only = self.panels8.layers36.page_only;
        let editor = self.profile.is_some();
        let (locked, chosen) = (self.locked33("ed.link"), self.layer_chosen36().is_some());
        let items = (ROWS.iter())
            .filter(|r| editor || !r.2)
            .map(|(id, key, _)| MenuItem {
                label: self.t(key),
                choice: Choice::Command((*id).to_owned()),
                checked: match *id {
                    "layers36.all" => !page_only,
                    "layers36.page" => page_only,
                    _ => false,
                },
                dim: match *id {
                    "layers36.expand" | "layers36.collapse" => !folds,
                    "layers36.import" => locked,
                    "layers36.flatten" => locked || n == 0,
                    "layers36.merge" => locked || !chosen || n < 2,
                    "layers36.delete" | "layers36.props" => locked || !chosen,
                    _ => n == 0,
                },
            })
            .collect();
        let seps = if editor {
            vec![2, 3, 5, 8, 9, 12]
        } else {
            vec![2, 3, 5]
        };
        let menu = self
            .reader_menu(items, b)
            .with_decor(vec![None; if editor { 13 } else { 8 }], seps);
        self.set_menu9(menu, "layers36.menu");
    }

    /// A command of the menu that changes nothing in the file; false for others.
    pub(super) fn layer_command36(&mut self, cmd: &str) -> bool {
        let states = match cmd {
            "layers36.menu" => {
                self.layer_menu36();
                return true;
            }
            "layers36.all" | "layers36.page" => {
                self.panels8.layers36.page_only = cmd == "layers36.page";
                return true;
            }
            "layers36.expand" => {
                self.panels8.layers36.closed.clear();
                return true;
            }
            "layers36.collapse" => {
                let rows = self.view().map(|v| v.doc().layers()).unwrap_or_default();
                let all = (0..rows.len()).filter(|i| parent(&rows, *i));
                self.panels8.layers36.closed = all.collect();
                return true;
            }
            "layers36.reset" => LayerStates::Initial,
            "layers36.print" => LayerStates::Print,
            "layers36.export" => LayerStates::Export,
            "layers36.show" => LayerStates::All,
            _ => return false,
        };
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.view.doc_mut().set_layer_states(states);
            t.view.document_changed();
        }
        true
    }

    /// A press on a layer: its box shows or hides it, its name chooses it.
    pub(super) fn press_layer36(&mut self, hit: &Hit) {
        match hit {
            Hit::Layer(g) => {
                self.panels8.layer_selected = Some(*g);
                self.toggle_layer(*g);
            }
            Hit::LayerName(g) => self.panels8.layer_selected = Some(*g),
            Hit::LayerFold(i) => self.fold_layer36(*i),
            _ => {}
        }
    }
}
