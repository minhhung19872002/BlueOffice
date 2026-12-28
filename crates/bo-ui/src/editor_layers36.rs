//! Round 36: changes of the Layers panel's menu — merge, flatten and delete layers, and what a
//! layer is called and how it starts. Each is one step of Undo.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{check, combo, edit, label, rlabel, Form, On, Val};
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use bo_pdfread::{LayerInfo, PdfDocument};

impl EditorWindow {
    /// False when `cmd` is not one of these.
    pub(crate) fn layers36_command(&mut self, cmd: &str) -> bool {
        let chosen = self.r.layer_chosen36();
        if cmd == "att36.types" {
            self.open_types36();
            return true;
        }
        match (cmd, chosen) {
            ("layers36.flatten", _) => self.change_layers36(PdfDocument::flatten_layers),
            ("layers36.delete", Some(g)) => self.change_layers36(|d| d.delete_layer(g)),
            ("layers36.merge", Some(g)) => self.open_merge36(g),
            ("layers36.props", Some(g)) => self.open_layer36(g),
            ("layers36.import", _) => self.open_import37(),
            ("layers36.delete" | "layers36.merge" | "layers36.props", None) => {}
            _ => return false,
        }
        true
    }

    pub(crate) fn change_layers36(
        &mut self,
        f: impl FnOnce(&mut PdfDocument) -> Result<(), String>,
    ) {
        match self.doc_edit(f) {
            Ok(()) => {
                self.r.layers_changed36();
                self.after_doc_edit();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// The other layers, by their place in the document.
    fn others36(&self, g: usize) -> Vec<(usize, String)> {
        let rows = self.view().map(|v| v.doc().layers()).unwrap_or_default();
        let mut out: Vec<(usize, String)> = Vec::new();
        for r in rows {
            match r.group {
                Some(i) if i != g && out.iter().all(|o| o.0 != i) => out.push((i, r.label)),
                _ => {}
            }
        }
        out
    }

    fn open_merge36(&mut self, g: usize) {
        let info = self.view().and_then(|v| v.doc().layer_info(g));
        let (Some(info), others) = (info, self.others36(g)) else {
            return;
        };
        if others.is_empty() {
            return;
        }
        let line = self
            .t("pdfLayers36.mergeLine")
            .replace("{{name}}", &info.name);
        let mut c = vec![
            label(24.0, 66.0, line),
            combo(
                "to",
                [24.0, 84.0, 432.0, 28.0],
                others.into_iter().map(|o| o.1).collect(),
                On::Always,
            ),
        ];
        c.extend(self.ok_cancel(132.0, 260.0));
        let title = self.t("pdfLayers36.mergeTitle");
        let f = Form::new(title, (480.0, 180.0), c).with("to", Val::Pick(0));
        self.form8.push((f, FormWhat::D36(Dlg36::MergeLayer(g))));
    }

    fn open_layer36(&mut self, g: usize) {
        let Some(info) = self.view().and_then(|v| v.doc().layer_info(g)) else {
            return;
        };
        let mut c = vec![
            rlabel(110.0, 69.0, self.t("pdfLayers36.name"), On::Always),
            edit("name", [118.0, 55.0, 338.0, 28.0], On::Always),
            check("on", 118.0, 105.0, self.t("pdfLayers36.starts")),
            check("locked", 118.0, 135.0, self.t("pdfLayers36.locked")),
        ];
        c.extend(self.ok_cancel(162.0, 260.0));
        let f = Form::new(self.t("pdfLayers36.propsTitle"), (480.0, 210.0), c)
            .with("name", Val::Text(info.name))
            .with("on", Val::Pick(usize::from(info.on)))
            .with("locked", Val::Pick(usize::from(info.locked)))
            .focused("name");
        self.form8.push((f, FormWhat::D36(Dlg36::Layer(g))));
    }

    /// OK of the two dialogs.
    pub(crate) fn layers36_ok(&mut self, what: Dlg36) {
        let Some((f, _)) = self.form8.pop() else {
            return;
        };
        match what {
            Dlg36::MergeLayer(g) => {
                if let Some((to, _)) = self.others36(g).get(f.pick("to")) {
                    let to = *to;
                    self.change_layers36(|d| d.merge_layers(g, to));
                }
            }
            Dlg36::Layer(g) => {
                let info = LayerInfo {
                    name: f.text("name").trim().to_owned(),
                    on: f.pick("on") == 1,
                    locked: f.pick("locked") == 1,
                };
                if !info.name.is_empty() {
                    self.change_layers36(|d| d.set_layer_info(g, &info));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_form8::Val;
    use crate::editor_round7_tests::build;
    use crate::editor_tests::{window, Fixed, Rec};
    use crate::{EditorWindow, Input};

    /// Two layers on one page, the second under the first in the list.
    fn layered() -> EditorWindow {
        let content = "/OC /a BDC 10 10 20 20 re f EMC /OC /b BDC 40 10 20 20 re f EMC";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R] \
             /D << /OFF [6 0 R] /Order [5 0 R [6 0 R]] >> >> >>"
                .to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R \
             /Resources << /Properties << /a 5 0 R /b 6 0 R >> >> >>"
                .to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /OCG /Name (Walls) >>".to_owned(),
            "<< /Type /OCG /Name (Doors) >>".to_owned(),
        ];
        let doc = bo_pdfread::PdfDocument::open(build(&objs), bo_pdfread::standard_fonts());
        let mut w = window(1);
        w.open(doc.expect("opens"), "layers.pdf", None);
        w.run("panel.layers", &Fixed);
        w
    }

    fn texts(w: &mut EditorWindow) -> Vec<String> {
        let mut p = Rec::default();
        w.paint(&mut p);
        p.texts
    }

    fn on(w: &EditorWindow) -> Vec<bool> {
        let v = w.view().expect("view");
        v.doc().layers().iter().map(|r| r.on).collect()
    }

    /// Press on the name of a layer.
    fn choose(w: &mut EditorWindow, at: usize) {
        texts(w);
        let b = w.r.layer_name_box36(at).expect("row");
        let (x, y) = (b[0] + 20.0, b[1] + b[3] / 2.0);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    }

    /// Open the menu with its button and choose a row, which has to be one that can be used.
    fn pick(w: &mut EditorWindow, cmd: &str) {
        texts(w);
        let (x, y) = w.r.panel_tool_point36("layers36.menu").expect("tool");
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        assert!(w.r.menu_commands26().iter().any(|c| c.1 == cmd), "{cmd}");
        w.r.close_menu26();
        w.r.run_command(cmd, &Fixed);
        w.drain(&Fixed);
    }

    #[test]
    fn layers_are_looked_at_changed_and_deleted() {
        let mut w = layered();
        assert_eq!(on(&w), [true, false]);
        pick(&mut w, "layers36.show");
        assert_eq!(on(&w), [true, true]);
        pick(&mut w, "layers36.reset");
        assert_eq!(on(&w), [true, false]);
        pick(&mut w, "layers36.collapse");
        assert!(!texts(&mut w).iter().any(|t| t == "Doors"));
        pick(&mut w, "layers36.expand");
        assert!(texts(&mut w).iter().any(|t| t == "Doors"));
        // Its name chooses a layer and leaves it as it is.
        choose(&mut w, 1);
        assert_eq!((on(&w), w.r.layer_chosen36()), (vec![true, false], Some(1)));
        pick(&mut w, "layers36.props");
        let f = &mut w.form8.last_mut().expect("dialog").0;
        f.set("name", Val::Text("Windows".into()));
        w.form8_button("ok");
        assert!(texts(&mut w).iter().any(|t| t == "Windows"));
        choose(&mut w, 0);
        pick(&mut w, "layers36.merge");
        w.form8_button("ok");
        assert_eq!(on(&w).len(), 1);
        choose(&mut w, 0);
        pick(&mut w, "layers36.delete");
        assert_eq!(on(&w).len(), 0);
        for _ in 0..3 {
            w.run("edit.undo", &Fixed);
        }
        assert_eq!(on(&w), [true, false]);
    }
}
