//! Round 14 of BlueEditor: Keep Tool Selected for the editor's own comment tools, the commands of
//! the Security and Fields navigation panels, and the Help tab.
use crate::dialog::{Dialog, DialogButton, DialogKind};
use crate::editor_comment::{tool_command, CommentTool};
use crate::popup::{Choice, MenuItem};
use crate::reader_window::{Kind, Panel, Tool};
use crate::{EditorWindow, Input, TextMeasure};

/// The Help tab's items.
pub(crate) fn help_items14() -> Vec<(&'static str, Kind)> {
    use Kind::{Big, Sep};
    vec![
        ("help.cli", Big("cmdLine", "pdfTabs9.commandLine", false)),
        ("sep1", Sep),
        (
            "help.default",
            Big("defaultApp", "pdfTabs9.setDefault", false),
        ),
        ("sep2", Sep),
        ("help.about", Big("info", "pdfReader.about", false)),
    ]
}

/// `/Tabs` values by the tab order menu's commands (§12.5; none: unspecified).
const TAB_ORDERS: [(&str, &str, &str); 3] = [
    ("fld19.tabs.R", "pdfEditor11.tabRow", "R"),
    ("fld19.tabs.C", "pdfEditor11.tabColumn", "C"),
    ("fld19.tabs.S", "pdfEditor11.tabStructure", "S"),
];

impl EditorWindow {
    /// Handle an input event; true when the window needs a new frame.
    pub fn handle(&mut self, input: Input, m: &dyn TextMeasure) -> bool {
        // Ctrl+Tab is a click on the next tab: whatever a click ends, it ends.
        if let Some(k) = self.r.tab_key32(&input).filter(|_| !self.busy32()) {
            if let Some(clicks) = self.r.tab_clicks32(k) {
                for c in clicks {
                    self.handle(c, m);
                }
            } else {
                self.r.show_tab32(k, m);
                self.sync();
            }
            return true;
        }
        if self.r.spent34(&input) {
            return false;
        }
        let click = self.click34(&input);
        let asking = self.tw.is_some() || self.dialog.is_some() || self.dialog2.is_some();
        let before = self
            .comment
            .tool
            .and_then(|_| self.r.before_keep19(&input, asking));
        let redraw = self.handle_input(input, m);
        if let Some((click, search)) = click {
            self.clicked34(&click, search);
        }
        // The end of a comment's text was handled before the states were worked out again.
        if self.r.placed19(before) {
            // The click that ended the text started another one.
            self.tw = None;
            self.drop_comment14();
        }
        redraw
    }

    /// A dialog is open, or the File page: no other document may come to the front.
    pub(crate) fn busy32(&self) -> bool {
        self.dialog_open() || self.bs.open || self.r.busy32()
    }

    /// Show the tab of the file at `path`; false when it is not open.
    pub(crate) fn show_open32(&mut self, path: &std::path::Path) -> bool {
        let shown = self.r.show_open32(path);
        if shown {
            self.sync();
        }
        shown
    }

    fn drop_comment14(&mut self) {
        self.comment.tool = None;
        self.comment.points = None;
        self.r.set_tool(Tool::Hand);
        self.sync();
    }

    /// A comment of `tool` was added outside an input (a file the host read).
    pub(crate) fn after_comment14(&mut self, tool: CommentTool) {
        if self.comment.tool == Some(tool) && !self.r.kept19(tool_command(tool)) {
            self.drop_comment14();
        }
    }

    /// Keep the reader window's round 19 state in step.
    pub(crate) fn sync14(&mut self) {
        // The pencil stays on by itself, as in the reference.
        self.r.r19.host_tool = self
            .comment
            .tool
            .filter(|t| *t != CommentTool::Pencil)
            .map(tool_command);
        let tools = self.edit_tool().is_some()
            || self.comment.tool.is_some()
            || self.design.tool.is_some()
            || self.tools.tool.is_some();
        if self.f11.show && (tools || self.r.panel() != Some(Panel::Fields)) {
            self.f11.show = false;
            if self.design.tool.is_none() {
                self.f11.selected.clear();
                self.f11.manual = None;
            }
        }
        self.r.r19.field = None;
        if self.r.panel() == Some(Panel::Fields) {
            if let Some(s) = self.f11.selected.first().cloned() {
                self.r.r19.field = self.fields().iter().position(|f| f.same_widget(&s));
            }
        }
    }

    /// The page the tab order menu changes: the selected field's, else the current one.
    fn tab_page14(&self) -> Option<usize> {
        self.f11.selected.first().map(|f| f.page).or_else(|| {
            self.view()
                .map(crate::reader_view::ReaderView::current_page)
        })
    }

    fn show_fields14(&mut self) {
        self.edit_off14();
        self.f11.show = true;
    }

    fn edit_off14(&mut self) {
        self.set_tool(None);
        self.comment.tool = None;
        self.design.tool = None;
        self.tools.tool = None;
        self.r.set_tool(Tool::Hand);
    }

    /// Select field `i` of the document and show it on the page.
    fn pick_field14(&mut self, i: usize) -> bool {
        let Some(f) = self.fields().get(i).cloned() else {
            return false;
        };
        self.show_fields14();
        let (page, top) = (f.page, f.rect[1]);
        self.f11.selected = vec![f];
        if let Some(v) = self.r.view_mut() {
            if !v.visible_pages().contains(&page) {
                v.go_to(page, Some((top - 40.0).max(0.0)));
            }
        }
        true
    }

    /// Commands of the round 19 panels; false when `cmd` is not one.
    pub(crate) fn command14(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        if cmd == "sec19.details" {
            self.open_backstage();
            self.bs.page = "bs.properties";
            self.bsp12.sub = 2;
            return true;
        }
        if self.calc14_command(cmd) {
            return true;
        }
        if cmd == "cm.calculator" {
            self.open_calc14();
            return true;
        }
        if cmd == "help.cli" {
            let text = vec![
                self.t("pdfRound19.commandLineIntro"),
                "blueeditor-native.exe [file.pdf ...]".to_owned(),
                "--render in.pdf <page> out.png [zoom%]".to_owned(),
                "--bench in.pdf".to_owned(),
            ];
            let mut d = Dialog::new(
                DialogKind::WordCount,
                self.t("pdfTabs9.commandLine"),
                Vec::new(),
                vec![(self.t("pdfReader.ok"), DialogButton::Ok)],
                text,
            );
            d.layout(m, self.window_size(), self.ui_scale());
            self.dialog2 = Some((d, crate::editor_actions::Ask2::Info));
            return true;
        }
        let Some(rest) = cmd.strip_prefix("fld19.") else {
            return false;
        };
        let number = |p: &str| rest.strip_prefix(p).and_then(|v| v.parse::<usize>().ok());
        if let Some(i) = number("select.") {
            self.pick_field14(i);
            return true;
        }
        if let Some(i) = number("menu.") {
            if self.pick_field14(i) {
                let (x, y) = self.pointer();
                self.field_menu12(x, y, m);
            }
            return true;
        }
        match rest {
            "orderMenu" => self.order_menu14(),
            "tabs.manual" => {
                self.show_fields14();
                self.fields11_command("fd11.tabManual");
            }
            "tabs.numbers" => {
                self.show_fields14();
                self.f11.numbers = !self.f11.numbers;
            }
            _ => {
                let order = TAB_ORDERS.iter().find(|o| o.0 == cmd).map(|o| o.2);
                if let Some(page) = self.tab_page14() {
                    match self.doc_edit(|d| d.set_tab_order(page, order)) {
                        Ok(()) => self.after_doc_edit(),
                        Err(e) => self.set_status(&e),
                    }
                }
            }
        }
        true
    }

    fn order_menu14(&mut self) {
        let now = self
            .tab_page14()
            .and_then(|p| self.view().map(|v| v.doc().tab_order(p)))
            .unwrap_or_default();
        let item = |key: &str, cmd: &str, checked: bool| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.to_owned()),
            checked,
            dim: false,
        };
        let mut items: Vec<MenuItem> = TAB_ORDERS
            .iter()
            .map(|(cmd, key, v)| item(key, cmd, now == *v))
            .collect();
        items.push(item("pdfEditor11.tabManual", "fld19.tabs.manual", false));
        items.push(item(
            "pdfRound19.orderUnspecified",
            "fld19.tabs.none",
            now.is_empty(),
        ));
        items.push(item(
            "pdfRound19.tabNumbers",
            "fld19.tabs.numbers",
            self.f11.numbers,
        ));
        let (x, y) = self.pointer();
        self.r.menu_at(items, [x, y, 0.0, 0.0], "tabOrder14");
    }
}

#[cfg(test)]
#[path = "editor_r14_tests.rs"]
mod tests;
