//! Clip Path of Edit Object: draw a frame, and the selected pictures, shapes and forms show
//! only inside it; Remove Clip Path shows them whole again. In the menu of the selection.
use crate::editor_tools::BoxTool;
use crate::editor_window::{EditTool, EditorWindow};
use crate::popup::{Choice, MenuItem};
use crate::Painter;
use bo_pdfread::ObjectKind;

/// What the frame being drawn is for.
#[derive(Debug, Clone)]
pub(crate) struct Clip31 {
    page: usize,
    objects: Vec<([f32; 4], ObjectKind)>,
}

impl EditorWindow {
    /// Clip items of the Edit Object context menu; none when only text is selected.
    pub(crate) fn clip_menu31(&mut self) -> Vec<MenuItem> {
        let Some((page, ids, _)) = self.selected_graphics() else {
            return Vec::new();
        };
        let has = self.with_doc(|d| Ok(d.has_clip(page, &ids)));
        [
            ("obj31.clip", "pdfEditor31.clipDraw", false),
            ("obj31.unclip", "pdfEditor31.clipRemove", has != Ok(true)),
        ]
        .into_iter()
        .map(|(cmd, key, dim)| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.into()),
            checked: false,
            dim,
        })
        .collect()
    }

    fn graphics31(&mut self) -> Vec<([f32; 4], ObjectKind)> {
        let items = self.selected_items().1;
        items
            .iter()
            .filter(|i| i.kind != ObjectKind::Text)
            .map(|i| (i.bbox, i.kind))
            .collect()
    }

    /// `obj31.clip` and `obj31.unclip`; false when `cmd` is neither.
    pub(crate) fn clip31_command(&mut self, cmd: &str) -> bool {
        if cmd != "obj31.clip" && cmd != "obj31.unclip" {
            return false;
        }
        let Some((page, ids, _)) = self.selected_graphics() else {
            return true;
        };
        if cmd == "obj31.clip" {
            let objects = self.graphics31();
            self.choose_box_tool(BoxTool::Clip);
            self.clip31 = Some(Clip31 { page, objects });
            let s = self.t("pdfEditor31.clipHint");
            self.set_status(&s);
            return true;
        }
        let r = self.doc_edit(|d| d.unclip_objects(page, &ids));
        // The boxes grow: the objects are found again by their place in the page.
        let boxes: Result<Vec<_>, String> = self.with_doc(|d| d.page_objects(page)).map(|o| {
            ids.iter()
                .filter_map(|&i| o.get(i).map(|o| (o.bbox, o.kind)))
                .collect()
        });
        self.clip_done31(page, r, &boxes.unwrap_or_default());
        true
    }

    fn clip_done31(
        &mut self,
        page: usize,
        r: Result<(), String>,
        select: &[([f32; 4], ObjectKind)],
    ) {
        if let Err(e) = r {
            self.set_status(&e);
        }
        if let Some(v) = self.r.view_mut() {
            v.invalidate_page(page);
        }
        self.after_doc_edit();
        if let Some(v) = self.r.view_mut() {
            self.edit.page = Some(page);
            self.edit.reselect(v, page, select);
        }
    }

    /// The frame was drawn on `page`.
    pub(crate) fn clip_drawn31(&mut self, page: usize, frame: [f32; 4]) {
        self.tools.tool = None;
        self.set_tool(Some(EditTool::Object));
        // The hint has done its work.
        self.set_status("");
        let Some(c) = self.clip31.take() else { return };
        // Found again: the document may have changed since (Undo).
        if let Some(v) = self.r.view_mut() {
            self.edit.page = Some(c.page);
            self.edit.reselect(v, c.page, &c.objects);
        }
        let small = frame[2] - frame[0] < 1.0 || frame[3] - frame[1] < 1.0;
        let found = self.selected_graphics().filter(|_| !small);
        let Some((_, ids, _)) = found else { return };
        let miss = self.t("pdfEditor31.clipMiss");
        if page != c.page {
            self.set_status(&miss);
            return;
        }
        match self.doc_edit(|d| d.clip_objects(page, &ids, frame)) {
            Ok(_) => {
                let now = self.with_doc(|d| d.page_objects(page)).unwrap_or_default();
                let boxes: Vec<_> = ids
                    .iter()
                    .filter_map(|&i| now.get(i).map(|o| (o.bbox, o.kind)))
                    .collect();
                self.clip_done31(page, Ok(()), &boxes);
            }
            Err(_) => self.set_status(&miss),
        }
    }

    /// The objects the frame is drawn for.
    pub(crate) fn paint_clip31(&self, p: &mut dyn Painter) {
        if self.tools.tool != Some(BoxTool::Clip) {
            return;
        }
        if let Some(c) = &self.clip31 {
            for (b, _) in &c.objects {
                self.mark_place20(p, c.page, *b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{window, Fixed};
    use crate::editor_window::{EditTool, EditorWindow};
    use crate::{Input, Key, Mods};
    use bo_pdfread::{ObjectKind, ShapeKind};

    fn shape(w: &mut EditorWindow) -> [f32; 4] {
        let d = w.view_mut().expect("view").doc_mut();
        let o = d.page_objects(0).expect("objects");
        let o = o.iter().find(|o| o.kind == ObjectKind::Path);
        o.expect("shape").bbox
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.5)
    }

    fn labels(w: &mut EditorWindow) -> Vec<(String, bool)> {
        let m = w.clip_menu31();
        m.into_iter().map(|i| (i.label, i.dim)).collect()
    }

    fn drag(w: &mut EditorWindow, b: [f32; 4]) {
        let v = w.view().expect("view");
        let r = v.doc_rect_to_window(0, b).expect("shown");
        w.handle(
            Input::Press {
                x: r[0],
                y: r[1],
                count: 1,
                shift: false,
            },
            &Fixed,
        );
        let (x, y) = (r[0] + r[2], r[1] + r[3]);
        w.handle(Input::Drag { x, y }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    }

    #[test]
    fn a_drawn_frame_clips_the_selected_shape() {
        let mut w = window(1);
        w.doc_edit(|d| {
            let red = Some([200, 0, 0]);
            let b = [40.0, 100.0, 140.0, 160.0];
            d.add_shape(0, ShapeKind::Rectangle, b, None, red, 0.0)
        })
        .expect("shape");
        w.after_doc_edit();
        w.run("ed.editObject", &Fixed);
        w.handle(
            Input::Key(
                Key::Letter('a'),
                Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            ),
            &Fixed,
        );
        assert_eq!(
            labels(&mut w),
            [
                ("Clip Path...".to_owned(), false),
                ("Remove Clip Path".to_owned(), true)
            ]
        );
        w.run("obj31.clip", &Fixed);
        // A click makes no clip; the selection is back.
        drag(&mut w, [60.0, 110.0, 60.2, 110.2]);
        assert!(near(shape(&mut w), [40.0, 100.0, 140.0, 160.0]));
        assert_eq!(w.edit_tool(), Some(EditTool::Object));
        w.run("obj31.clip", &Fixed);
        drag(&mut w, [60.0, 110.0, 100.0, 140.0]);
        let b = shape(&mut w);
        assert!(near(b, [60.0, 110.0, 100.0, 140.0]), "{b:?}");
        assert!(!labels(&mut w)[1].1);
        w.run("edit.undo", &Fixed);
        assert!(near(shape(&mut w), [40.0, 100.0, 140.0, 160.0]));
        w.run("edit.redo", &Fixed);
        w.handle(
            Input::Key(
                Key::Letter('a'),
                Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            ),
            &Fixed,
        );
        w.run("obj31.unclip", &Fixed);
        assert!(near(shape(&mut w), [40.0, 100.0, 140.0, 160.0]));
        assert!(labels(&mut w)[1].1);
    }
}
