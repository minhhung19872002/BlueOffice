//! BlueEditor round 26 (a child of `reader_window`): the right-click menus and the tool rows of
//! the Pages and Bookmarks panels with the rows of the reference editor (black-box, 125 %).
//!
//! Pages: insert (a cascade), delete, extract, reverse, replace, rearrange, swap, duplicate,
//! move, split, crop, resize, rotate, transitions and page numbers for the page under the
//! pointer, sent to the editor as `thumb26.<command>`. Bookmarks: add, go to, print, cut,
//! paste, delete, set destination and rename. BlueReader keeps its own, shorter menus.
use super::marks9::parent_of;
use super::menus24::Row24;
use super::{inside, LinkTarget, PanelRow, ReaderRequest, ReaderWindow};
use crate::popup::{Choice, MenuItem};
use crate::TextMeasure;
use bo_pdfread::OutlineItem;

/// Prefix of a page command for the page the thumbnail menu was opened on.
pub(crate) const THUMB26: &str = "thumb26.";

/// State of this module.
#[derive(Debug, Default)]
pub(crate) struct Panels26 {
    /// Page and place of the last thumbnail menu.
    page: Option<(usize, [f32; 2])>,
    /// The bookmark cut last, with everything inside it, and the tab it came from.
    cut: Option<(usize, OutlineItem)>,
}

/// Thumbnail menu rows: command, label key.
const THUMB_ROWS: [(&str, &str); 21] = [
    ("thumb26.pages27.copy", "pdfReader.copy"),
    ("thumb26.pages27.paste", "pdfHome.paste"),
    ("thumb9.larger", "pdfMarks9.enlarge"),
    ("thumb9.smaller", "pdfMarks9.reduce"),
    ("sub24.insertPages", "pdfEditor26.insertPages"),
    ("thumb26.org.delete", "pdfEditor26.deletePages"),
    ("thumb26.org.extract", "pdfEditor26.extractPages"),
    ("thumb26.org.reverse", "pdfEditor26.reversePages"),
    ("thumb26.org.replace", "pdfEditor26.replacePages"),
    ("thumb26.org.rearrange", "pdfEditor26.rearrangePages"),
    ("thumb26.org.swap", "pdfEditor26.swapPages"),
    ("thumb26.org.duplicate", "pdfEditor26.duplicatePages"),
    ("thumb26.org.move", "pdfEditor26.movePages"),
    ("thumb26.org.split", "pdfEditor26.splitDocument"),
    ("thumb26.org.crop", "pdfEditor26.cropPages"),
    ("thumb26.org.resize", "pdfEditor26.resizePages"),
    ("thumb26.conv9.rotateMulti", "pdfEditor26.rotatePages"),
    ("thumb26.view.transitions", "pdfEditor26.transitions"),
    ("thumb26.org.pageNumbers", "pdfEditor26.pageNumbers"),
    ("file.print", "pdfMarks9.printPages"),
    ("file.properties", "pdfMarks9.properties"),
];

impl ReaderWindow {
    /// Page under a point of the Pages panel.
    pub(super) fn thumb_at26(&self, x: f32, y: f32) -> Option<usize> {
        if !inside(self.panel_rect, x, y) {
            return None;
        }
        self.panel_rows.iter().find_map(|(ry, rh, row)| match row {
            PanelRow::Page(i) if y >= *ry && y < ry + rh => Some(*i),
            _ => None,
        })
    }

    /// Show the Pages panel (tests).
    #[cfg(test)]
    pub(crate) fn show_pages26(&mut self) {
        self.set_panel(Some(super::Panel::Pages));
    }

    /// A point on thumbnail `i` (tests).
    #[cfg(test)]
    pub(crate) fn thumb_point26(&self, i: usize) -> Option<(f32, f32)> {
        self.panel_rows.iter().find_map(|(y, h, row)| match row {
            PanelRow::Page(k) if *k == i => Some((self.panel_rect[0] + 60.0, y + h / 2.0)),
            _ => None,
        })
    }

    /// The middle of tool `id` of the Pages panel (tests).
    #[cfg(test)]
    pub(crate) fn thumb_tool_point26(&self, id: &str) -> Option<(f32, f32)> {
        let b = self.marks9.tools.iter().find(|t| t.0 == id)?.1;
        Some((b[0] + b[2] / 2.0, b[1] + b[3] / 2.0))
    }

    /// Page the thumbnail menu was opened on.
    pub(crate) fn thumb_page26(&self) -> Option<usize> {
        self.panels26.page.map(|p| p.0)
    }

    /// Where the thumbnail menu was opened, for a menu that follows it.
    pub(crate) fn thumb_place26(&self) -> Option<[f32; 4]> {
        self.panels26.page.map(|(_, [x, y])| [x, y, 0.0, 0.0])
    }

    /// The editor's thumbnail menu; the page under the pointer becomes the current one.
    pub(crate) fn thumb_menu26(&mut self, x: f32, y: f32, m: &dyn TextMeasure) {
        let page = self.thumb_at26(x, y);
        if let Some(p) = page {
            if !self.thumbs_chosen31().contains(&p) {
                self.choose_thumbs31([]);
            }
            if let Some(v) = self.view_mut() {
                if v.current_page() != p {
                    v.go_to(p, None);
                }
            }
        }
        let page = page.or_else(|| self.view().map(super::ReaderView::current_page));
        self.panels26.page = page.map(|p| (p, [x, y]));
        let dim = |cmd: &str| {
            cmd.strip_prefix(THUMB26).is_some_and(|c| {
                matches!(c, "org.rearrange" | "pages27.paste")
                    && self.enabled_override.get(c) == Some(&false)
            })
        };
        let items = THUMB_ROWS
            .iter()
            .map(|(c, k)| MenuItem {
                label: self.t(k),
                choice: Choice::Command((*c).to_owned()),
                checked: false,
                dim: dim(c),
            })
            .collect();
        let arrows = THUMB_ROWS
            .iter()
            .map(|r| r.0.starts_with(super::menus24::SUB24))
            .collect();
        let menu = self
            .context_menu9(items, [x, y, 0.0, 0.0])
            .with_decor(Vec::new(), vec![2, 4, 14, 17, 18, 19])
            .with_arrows(arrows, self.theme.hover);
        let menu = self.keyed_menu9(menu, &[], m);
        self.menu = Some((menu, "thumbs9"));
    }

    /// Insert Pages: Organize › Insert's rows for the page of the thumbnail menu.
    pub(crate) fn insert_rows26() -> (Vec<Row24>, Vec<usize>) {
        let row = |c, k, i, dim| (c, k, Some(i), false, dim);
        (
            vec![
                row(
                    "thumb26.org.insertFile",
                    "pdfEditor9.fromFile",
                    "insertPage",
                    false,
                ),
                row(
                    "thumb26.org9.insertFolder",
                    "pdfEditor9.fromFolder",
                    "open",
                    false,
                ),
                row(
                    "thumb26.org9.insertOpen",
                    "pdfEditor9.fromOpenFiles",
                    "pages",
                    false,
                ),
                row(
                    "thumb26.org9.insertWeb",
                    "pdfEditor9.fromWebPage",
                    "fromWeb",
                    false,
                ),
                row(
                    "thumb26.org9.insertScanner",
                    "pdfEditor9.fromScanner",
                    "scanner",
                    false,
                ),
                row(
                    "thumb26.org9.insertClipboard",
                    "pdfEditor9.fromClipboard",
                    "fromClipboard",
                    false,
                ),
                row(
                    "thumb26.org.insertBlank",
                    "pdfEditor9.blankPage",
                    "file",
                    false,
                ),
                row(
                    "thumb26.org9.intoFile",
                    "pdfEditor9.intoFile",
                    "export",
                    false,
                ),
            ],
            vec![7],
        )
    }

    /// A box of the Pages panel's tool row was pressed: `false` for the reader's own.
    pub(crate) fn thumb_tool26(&mut self, id: &'static str, b: [f32; 4]) -> bool {
        match id {
            "tool26.insert" => {
                self.panels26.page = self.view().map(|v| (v.current_page(), [b[0], b[1] + b[3]]));
                let (rows, seps) = Self::insert_rows26();
                self.menu = Some((self.build24(&rows, seps, b), "thumbs9"));
            }
            "org.rotateLeft" | "org.rotateRight" | "org.delete" => {
                self.requests.push(ReaderRequest::Command(id.to_owned()));
            }
            _ => return false,
        }
        true
    }

    /// The editor's menu of a bookmark, also under the panel's options button.
    pub(crate) fn bookmark_menu26(&mut self, r: [f32; 4], m: &dyn TextMeasure) {
        let has = self.selected_outline.is_some();
        let page = self.bookmark_has_page17();
        let none = self
            .tabs
            .get(self.active)
            .is_none_or(|t| t.outline.is_empty());
        let rows = [
            ("bm9.add", "pdfMarks9.add", false),
            ("bm17.go", "pdfReader17.goBookmark", !page),
            ("bm17.printPages", "pdfReader17.printPages", !page),
            ("bm17.printSection", "pdfReader17.printSection", !page),
            ("bm26.cut", "pdfHome.cut", !has),
            ("bm26.paste", "pdfHome.paste", self.panels26.cut.is_none()),
            ("bm9.delete", "pdfMarks9.delete", !has),
            ("bm26.destination", "pdfEditor26.setDestination", !has),
            ("bm9.rename", "pdfMarks9.rename", !has),
            ("bm27.newLook", "pdfRound27.newLook", !has),
            ("bm9.promote", "pdfMarks9.promote", !has),
            ("bm9.demote", "pdfMarks9.demote", !has),
            ("bm27.wrap", "pdfRound27.wrap", false),
            ("bm17.toggleAll", "pdfReader17.toggleAll", none),
            ("bm27.import", "pdfRound27.import", false),
            ("bm27.export", "pdfRound27.exportSelected", !has),
            ("bm27.exportAll", "pdfRound27.exportAll", none),
            ("bm27.contents", "pdfRound27.contents", none),
            ("bm27.properties", "pdfMarks9.properties", !has),
        ];
        let items = rows
            .iter()
            .map(|(c, k, dim)| MenuItem {
                label: self.t(k),
                choice: Choice::Command((*c).to_owned()),
                checked: *c == "bm27.wrap" && self.wrapped27(),
                dim: *dim,
            })
            .collect();
        let menu = self
            .context_menu9(items, r)
            .with_decor(Vec::new(), vec![1, 4, 10, 12, 14, 17, 18]);
        let keys = ["Ctrl+B", "", "", "", "", "", "Del", "", "F2"];
        let menu = self.keyed_menu9(menu, &keys, m);
        self.menu = Some((menu, "bookmarks17"));
    }

    /// Commands of this module; `true` when handled.
    pub(crate) fn panels26_command(&mut self, cmd: &str) -> bool {
        let sel = self.selected_outline.clone();
        if !cmd.starts_with("bm26.") {
            return false;
        }
        let mut items = self.outline9();
        let tab = self.key_base().unwrap_or(0);
        match cmd {
            "bm26.cut" => {
                let Some(p) = sel else { return true };
                if let Some((list, i)) = parent_of(&mut items, &p) {
                    self.panels26.cut = Some((tab, list.remove(i)));
                    self.write_outline9(&items, None);
                }
            }
            "bm26.paste" => {
                let Some((from, item)) = self.panels26.cut.clone() else {
                    return true;
                };
                // In another document it is a new bookmark: its objects stay behind.
                let item = if from == tab { item } else { item.detached() };
                // After the selected bookmark, else at the end.
                let mut path = sel.unwrap_or_default();
                if let Some((list, i)) = parent_of(&mut items, &path) {
                    list.insert(i + 1, item);
                    if let Some(l) = path.last_mut() {
                        *l = i + 1;
                    }
                } else {
                    items.push(item);
                    path = vec![items.len() - 1];
                }
                self.write_outline9(&items, Some(path));
            }
            "bm26.destination" => {
                let Some(p) = sel else { return true };
                let index = self.view().map_or(0, super::ReaderView::current_page);
                if let Some((list, i)) = parent_of(&mut items, &p) {
                    list[i].target = Some(LinkTarget::Page { index, top: None });
                    self.write_outline9(&items, Some(p));
                    self.status = self
                        .t("pdfEditor26.destinationSet")
                        .replace("{{n}}", &(index + 1).to_string());
                }
            }
            _ => return false,
        }
        true
    }
}
