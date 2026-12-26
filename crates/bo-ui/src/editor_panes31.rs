//! What the File page and the Format pane tell assistive technology (round 31): the boxes of
//! their last paint, called by the words in or beside them, or by what an icon does.
use crate::editor_format16::{LINES, TILES};
use crate::editor_window::{EditTool, EditorWindow};
use crate::{AccessItem, AccessRole};
use bo_pdfread::NOTE_ICONS;

/// Names of the pane's commands without a label.
const NAMES: [(&str, &str); 36] = [
    ("fmt.close", "pdfEditor.close"),
    ("fmt.font", "pdfEditor.font"),
    ("fmt.size", "pdfEditor.fontSize"),
    ("fmt.color", "pdfEditor.fontColor"),
    ("fmt.bold", "pdfEditor.bold"),
    ("fmt.italic", "pdfEditor.italic"),
    ("fmt.underline", "pdfReader.underline"),
    ("fmt.strike", "pdfReader.strikeout"),
    ("fmt.super", "pdfEditor31.pane.superscript"),
    ("fmt.sub", "pdfEditor31.pane.subscript"),
    ("fmt.alignLeft", "pdfEditor.alignLeft"),
    ("fmt.alignCenter", "pdfEditor.alignCenter"),
    ("fmt.alignRight", "pdfEditor.alignRight"),
    ("fmt.justify", "pdfEditor.justify"),
    ("fmt.indent", "pdfEditor31.pane.indent"),
    ("fmt.outdent", "pdfEditor31.pane.outdent"),
    ("fmt.bullets", "pdfEditor31.pane.bullets"),
    ("fmt.numbering", "pdfEditor31.pane.numbering"),
    ("fmt.lineSp", "pdfEditor.lineSpacing"),
    ("fmt.paraSp", "pdfEditor31.pane.paraSpacing"),
    ("fmt.scale", "pdfEditor.charScale"),
    ("fmt.charSp", "pdfEditor.charSpacing"),
    ("fmt.wordSp", "pdfEditor.wordSpacing"),
    ("fmt.cColor", "pdfEditor.fontColor"),
    ("fmt.cOpacity", "pdfEditor.opacity"),
    ("fmt.cWidth", "pdfEditor.thickness"),
    ("fmt.m.color", "pdfDraw.color"),
    ("fmt.m.opacity", "pdfEditor.opacity"),
    ("fmt.n.more", "pdfEditor31.pane.moreIcons"),
    ("fmt.s.width", "pdfEditor.thickness"),
    ("fmt.s.fill", "pdfEditor11.fillColorPane"),
    ("fmt.s.line", "pdfEditor11.lineStyle"),
    ("obj.opacity", "pdfEditor.opacity"),
    ("obj.shear", "pdfEditor.shear"),
    ("obj.toShapes", "pdfEditor.toShapes"),
    ("obj.replace", "pdfEditor.replaceImage"),
];

/// Commands of the File page whose box shows a value, named by the label before it.
fn valued(cmd: &str) -> bool {
    let plain = ["sub", "check.", "custom", "more", "pick.", "font", "change"];
    cmd.strip_prefix("bsp12.")
        .is_some_and(|c| !plain.iter().any(|p| c.starts_with(p)))
}

/// `name: value`, or the one there is.
pub(crate) fn with31(name: &str, value: &str) -> String {
    match (name.is_empty(), value.is_empty()) {
        (_, true) => name.to_owned(),
        (true, false) => value.to_owned(),
        _ => format!("{name}: {value}"),
    }
}

pub(crate) fn item31(key: String, name: String, role: AccessRole, rect: [f32; 4]) -> AccessItem {
    AccessItem {
        key,
        name,
        role,
        rect,
        enabled: true,
        selected: false,
    }
}

/// Number the keys that come again (the caption's × and a Cancel button do the same).
pub(crate) fn unlike31(items: &mut [AccessItem]) {
    for i in 1..items.len() {
        let (before, rest) = items.split_at_mut(i);
        let n = before.iter().filter(|b| {
            b.key
                .strip_prefix(rest[0].key.as_str())
                .is_some_and(|r| r.is_empty() || r.starts_with('#'))
        });
        let n = n.count();
        if n > 0 {
            rest[0].key = format!("{}#{n}", rest[0].key);
        }
    }
}

impl EditorWindow {
    /// How a colour is told.
    pub(crate) fn colour31(&self, c: Option<[u8; 3]>) -> String {
        match c {
            Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
            None => self.t("pdfEditor31.a11yNoColour"),
        }
    }

    /// The File page: the entries of its column, then those of the page chosen.
    pub(crate) fn file_items31(&self) -> Vec<AccessItem> {
        let said = &self.bs.said31;
        let theme = self.r.theme();
        let mut out = Vec::with_capacity(self.bs.hits.len() + 1);
        for (r, cmd) in &self.bs.hits {
            let mut name = said.within(*r);
            let mut on = *cmd == self.bs.page;
            if valued(cmd) {
                name = with31(&said.before(*r), &name);
            } else if name.is_empty() {
                name = said.before(*r);
            }
            if ["f27.sub", "bsp12.sub", "bs.opt.row"]
                .iter()
                .any(|p| cmd.starts_with(p))
            {
                on = said.has_color(*r, theme.accent) || said.has_color(*r, theme.accent_text);
            } else if cmd.starts_with("bsp12.check.") {
                on = self.bsp12.checked31.contains(cmd);
                let state = if on { "checked" } else { "unchecked" };
                let box_ = self.r.state31(&name, "pdfA11y31.checkBox");
                name = self.r.state31(&box_, &format!("pdfA11y31.{state}"));
            } else if cmd.starts_with("bsp12.combo.") || cmd == "bsp12.secMenu" {
                let (label, value) = (said.before(*r), said.within(*r));
                name = with31(&self.r.state31(&label, "pdfA11y31.combo"), &value);
            } else if let Some(k) = cmd.strip_prefix("bs.skin.") {
                let (colour, now) = self.r.skin_colour31(k);
                on = now;
                if said.within(*r).is_empty() {
                    name = with31(
                        &self.t("pdfDraw.color"),
                        &colour.map_or_else(
                            || {
                                let own = self.t("pdfEditor17.moreColors");
                                own.trim_end_matches(['.', '…']).to_owned()
                            },
                            |c| self.colour31(Some(c)),
                        ),
                    );
                }
            }
            let role = if cmd.starts_with("bsp12.pick.") {
                AccessRole::MenuItem
            } else if ["bsp12.openPage", "bsp12.printPages"].contains(&cmd.as_str()) {
                AccessRole::Edit
            } else {
                AccessRole::Button
            };
            let mut i = item31(format!("file:{cmd}"), name, role, *r);
            i.selected = on;
            out.push(i);
        }
        unlike31(&mut out);
        let top = self.r.tabs_bottom();
        let (w, h) = self.window_size();
        let rect = [0.0, top, w, h - top];
        let name = self.t("pdfReader.tabs.file");
        out.push(item31("file".into(), name, AccessRole::Window, rect));
        out
    }

    /// What a command of the Format pane is called, with the value its box `r` shows.
    fn pane_name31(&self, cmd: &str, r: [f32; 4]) -> String {
        let value = self.pane.said31.within(r);
        let index = |p: &str| cmd.strip_prefix(p).and_then(|k| k.parse::<usize>().ok());
        let named = |key: &str, v: &str| {
            let name = self.t(key);
            with31(name.trim_end_matches(':'), v)
        };
        if let Some(k) = index("fmt.n.icon.") {
            let icon = NOTE_ICONS.get(k).copied().unwrap_or_default();
            return named(
                "pdfEditor31.pane.icon",
                &self.t(&format!("pdfEditor31.icons.{icon}")),
            );
        }
        if let Some(k) = index("fmt.m.tile.") {
            return named(
                "pdfEditor16.highlightStyle",
                &self.colour31(TILES.get(k).copied()),
            );
        }
        if let Some((line, fill)) = index("fmt.s.tile.").and_then(|k| LINES.get(k)) {
            let v = format!("{}, {}", self.colour31(Some(*line)), self.colour31(*fill));
            return named("pdfEditor17.shapeStyle", &v);
        }
        for (p, key) in [
            ("sh11.stroke.", "pdfEditor11.lineColor"),
            ("sh11.fill.", "pdfEditor11.fillColorPane"),
        ] {
            if let Some(k) = cmd.strip_prefix(p) {
                let c = k.parse().ok().and_then(|k: usize| {
                    let colors = &crate::editor_shapes11::COLORS;
                    colors.get(k).copied()
                });
                return named(key, &self.colour31(c));
            }
        }
        for (p, key) in [
            ("sh11.width.", "pdfEditor11.lineWidth"),
            ("sh11.opacity.", "pdfEditor11.opacity"),
            ("sh11.dash.", "pdfEditor11.lineStyle"),
        ] {
            if cmd.starts_with(p) {
                return named(key, &value);
            }
        }
        if let Some((_, key)) = NAMES.iter().find(|n| n.0 == cmd) {
            let value = match cmd {
                "fmt.color" => self.colour31(self.pane.style31.as_ref().map(|s| s.0.color)),
                "fmt.cColor" => self.colour31(Some(self.comment.color)),
                "fmt.m.color" => self.colour31(self.look_kind16().map(|k| self.look16(k).0)),
                "fmt.m.opacity" => self
                    .look_kind16()
                    .map_or_else(String::new, |k| format!("{}%", self.look16(k).1)),
                "fmt.s.fill" => self.colour31(self.k18.shown.look.fill),
                "obj.toShapes" | "obj.replace" => String::new(),
                _ => value,
            };
            return named(key, &value);
        }
        // `obj.alignLeft` is `pdfEditor.objAlignLeft`; Split and Merge have their own names.
        let id = cmd.strip_prefix("obj.").unwrap_or(cmd);
        if ["mergeText", "splitText", "removeKerning"].contains(&id) {
            return self.t(&format!("pdfEditor.{id}"));
        }
        let mut c = id.chars();
        let first = c.next().map(|c| c.to_ascii_uppercase());
        let id: String = first.into_iter().chain(c).collect();
        self.t(&format!("pdfEditor.obj{id}"))
    }

    /// The Format pane beside the document.
    pub(crate) fn pane_items31(&self) -> Vec<AccessItem> {
        let r = self.r.right_pane_rect();
        if r[2] <= 0.0 || self.r.search_pane19() > 0.0 {
            return Vec::new();
        }
        let title = self.t("pdfEditor.format");
        if self.pane.hits.is_empty() {
            // The folded strip; a running action has the place without boxes here.
            if self.run29_width().is_some() {
                return Vec::new();
            }
            let name = self.r.state31(&title, "pdfA11y31.collapsed");
            return vec![item31("pane".into(), name, AccessRole::Button, r)];
        }
        let style = self.pane.style31.as_ref();
        let mut out: Vec<AccessItem> = Vec::with_capacity(self.pane.hits.len());
        for (b, cmd) in &self.pane.hits {
            let name = self.pane_name31(cmd, *b);
            let mut i = item31(format!("pane:{cmd}"), name, AccessRole::Button, *b);
            i.enabled = self.pane_takes31(cmd);
            i.selected = style.is_some_and(|(s, a)| crate::editor_format::on31(s, *a, cmd));
            out.push(i);
        }
        out
    }

    /// Whether a click on `cmd` of the Format pane does something now.
    pub(crate) fn pane_takes31(&self, cmd: &str) -> bool {
        let typing = self.edit.typing.as_ref().is_some_and(|t| t.block.is_some());
        let own = ["sh11.", "obj.", "fmt.m.", "fmt.n.", "fmt.s."];
        typing
            || cmd == "fmt.close"
            || own.iter().any(|p| cmd.starts_with(p))
            || self.comment.tool.is_some()
            || self.look_kind16().is_some()
            || (self.edit_tool() == Some(EditTool::Object)
                && self.pane.style31.is_some()
                && crate::editor_objtext::OBJECT_TEXT_CMDS.contains(&cmd))
    }
}

#[cfg(test)]
#[path = "editor_panes31_tests.rs"]
mod tests;
