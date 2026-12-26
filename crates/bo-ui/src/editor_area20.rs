//! Round 20 of BlueEditor: Set, Change and Apply Area Order of the Accessibility tab. The
//! user draws areas over the page, clicks them in the order they should be read, and Apply
//! moves the tagged elements inside them into that order (one undo step). In a document
//! without tags Apply opens the Autotag proposal with that order instead.
use crate::editor_form8::typed_w;
use crate::editor_tags20::{boxed, outline};
use crate::editor_window::{inside, EditorWindow};
use crate::{Input, Key, Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

/// What a click on the page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Draw an area, or choose one.
    Draw,
    /// Number the areas in the order they are clicked.
    Order,
}

/// State of the area commands.
#[derive(Debug, Default)]
pub(crate) struct Areas20 {
    mode: Option<Mode>,
    /// Page and rectangle of each area, in reading order.
    pub list: Vec<(usize, [f32; 4])>,
    /// The document they were drawn on.
    doc: String,
    chosen: Option<usize>,
    drag: Option<(usize, [f32; 2], [f32; 2])>,
    /// Areas numbered since Change Area Order was pressed.
    clicked: usize,
    /// The explanation was shown.
    told: bool,
}

impl EditorWindow {
    /// Areas drawn on the active document.
    pub(crate) fn areas20(&self) -> usize {
        if self.area20.list.is_empty() || self.area20.doc != self.doc_key33() {
            0
        } else {
            self.area20.list.len()
        }
    }

    /// Whether the document has form fields (whether they are tagged is only read on the
    /// command: it takes the whole structure).
    pub(crate) fn fields_untagged20(&self) -> bool {
        self.view().is_some_and(|v| v.doc().has_fields())
    }

    /// The area command shown pressed.
    pub(crate) fn area20_command_on(&self) -> Option<&'static str> {
        Some(match self.area20.mode? {
            Mode::Draw => "acc.area",
            Mode::Order => "acc.areaChange",
        })
    }

    /// The area commands, Reading Option and Setup Assistant; false when `cmd` is another.
    pub(crate) fn area20_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "acc.area" => {
                let on = self.area20.mode == Some(Mode::Draw);
                self.no_tools20();
                if self.area20.doc != self.doc_key33() {
                    self.area20.list.clear();
                    self.area20.doc = self.doc_key33();
                }
                self.area20.mode = (!on).then_some(Mode::Draw);
                if !on && !self.area20.told {
                    self.area20.told = true;
                    let text = self.t("pdfEditor20.areaHelp");
                    self.message18("pdfEditor18.area", &text);
                }
            }
            "acc.areaChange" => {
                let on = self.area20.mode == Some(Mode::Order);
                self.no_tools20();
                self.area20.mode = (!on).then_some(Mode::Order);
                if !on {
                    let text = self.t("pdfEditor20.areaClick");
                    self.set_status(&text);
                }
            }
            "acc.areaApply" => self.apply_areas20(),
            "acc.option" => self.open_read_option20(),
            "acc.setup" => self.open_setup20(),
            _ => return false,
        }
        true
    }

    /// Put away whatever else a click on the page would do.
    fn no_tools20(&mut self) {
        self.set_tool(None);
        self.comment.tool = None;
        self.design.tool = None;
        self.tools.tool = None;
        self.r.set_tool(crate::reader_window::Tool::Select);
        self.area20.chosen = None;
        self.area20.clicked = 0;
        self.area20.drag = None;
    }

    /// A command that is not about areas ends drawing them.
    pub(crate) fn area20_leave(&mut self, cmd: &str) {
        let keeps = ["acc.area", "view.", "zoom", "edit.", "file.save", "tab."];
        if self.area20.mode.is_some() && !keeps.iter().any(|k| cmd.starts_with(k)) {
            self.area20.mode = None;
        }
    }

    fn apply_areas20(&mut self) {
        let list = std::mem::take(&mut self.area20.list);
        self.no_tools20();
        self.area20.mode = None;
        if self.with_doc(|d| Ok(d.structure().is_empty())) == Ok(true) {
            self.autotag20_areas(&list);
            return;
        }
        let mut pages: Vec<usize> = list.iter().map(|a| a.0).collect();
        pages.sort_unstable();
        pages.dedup();
        let mut moved = 0;
        let r = self.doc_edit(|d| {
            let mut out = Vec::new();
            for page in pages {
                let Some(mut tags) = d.page_tags(page)? else {
                    continue;
                };
                let mine: Vec<[f32; 4]> =
                    list.iter().filter(|a| a.0 == page).map(|a| a.1).collect();
                let n = tags.order_areas(&mine);
                if n > 0 {
                    moved += n;
                    out.push(tags);
                }
            }
            if out.is_empty() {
                return Ok(());
            }
            d.apply_page_tags(&out, false)
        });
        match r {
            Ok(()) if moved == 0 => {
                let text = self.t("pdfEditor20.areaSame");
                self.set_status(&text);
            }
            Ok(()) => {
                self.edit_result(Ok(()));
                let text = self
                    .t("pdfEditor20.areaDone")
                    .replace("{{count}}", &moved.to_string());
                self.set_status(&text);
            }
            Err(e) => {
                self.area20.list = list;
                self.set_status(&e);
            }
        }
    }

    /// The topmost area at a point of page `page`.
    fn area_at20(&self, page: usize, x: f32, y: f32) -> Option<usize> {
        self.area20
            .list
            .iter()
            .rposition(|(p, r)| *p == page && r[0] <= x && x <= r[2] && r[1] <= y && y <= r[3])
    }

    /// Input over the document while areas are drawn or numbered.
    pub(crate) fn area20_input(&mut self, input: &Input) -> bool {
        let Some(mode) = self.area20.mode else {
            return false;
        };
        let area = self.doc_area();
        match *input {
            Input::Press { x, y, .. } if inside(area, x, y) => {
                let Some((page, px, py)) = self.view().and_then(|v| v.window_to_doc(x, y)) else {
                    return true;
                };
                let hit = self.area_at20(page, px, py);
                if mode == Mode::Draw {
                    self.area20.chosen = hit;
                    if hit.is_none() {
                        self.area20.drag = Some((page, [px, py], [px, py]));
                    }
                } else if let Some(i) = hit {
                    let s = &mut self.area20;
                    // After the last one the numbering starts again.
                    let to = s.clicked % s.list.len();
                    if i >= to {
                        let a = s.list.remove(i);
                        s.list.insert(to, a);
                        s.clicked = to + 1;
                        s.chosen = Some(to);
                    }
                }
                true
            }
            Input::Drag { x, y } => {
                let Some((page, a, _)) = self.area20.drag else {
                    return false;
                };
                if let Some(b) = self.to_doc20(page, x, y) {
                    self.area20.drag = Some((page, a, b));
                }
                true
            }
            Input::Release { .. } => {
                let Some((page, a, b)) = self.area20.drag.take() else {
                    return false;
                };
                let r = boxed(a, b);
                if r[2] - r[0] > 3.0 && r[3] - r[1] > 3.0 {
                    self.area20.list.push((page, r));
                    self.area20.chosen = Some(self.area20.list.len() - 1);
                    self.refresh20();
                }
                true
            }
            Input::Key(Key::Delete, _) => {
                let Some(i) = self.area20.chosen.take() else {
                    return false;
                };
                if i < self.area20.list.len() {
                    self.area20.list.remove(i);
                }
                self.area20.clicked = 0;
                self.refresh20();
                true
            }
            Input::Key(Key::Escape, _) => {
                self.no_tools20();
                self.area20.mode = None;
                self.area20.list.clear();
                self.refresh20();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn paint_areas20(&self, p: &mut dyn Painter) {
        let Some(mode) = self.area20.mode else { return };
        if !self.showing_doc() || self.area20.doc != self.doc_key33() {
            return;
        }
        let Some(v) = self.view() else { return };
        let area = self.doc_area();
        p.push_clip(area[0], area[1], area[2], area[3]);
        let mut middle: Option<(usize, [f32; 2])> = None;
        for (i, (page, r)) in self.area20.list.iter().enumerate() {
            let Some(w) = v.doc_rect_to_window(*page, *r) else {
                continue;
            };
            let chosen = self.area20.chosen == Some(i);
            let numbered = mode == Mode::Order && i < self.area20.clicked;
            p.fill_rect(w[0], w[1], w[2], w[3], Rgba(0x9F, 0xE6, 0xF0, 90));
            let edge = if chosen {
                Rgba(0xE8, 0x11, 0x23, 255)
            } else {
                Rgba(0, 0, 0, 255)
            };
            outline(p, w, edge);
            if mode == Mode::Draw {
                continue;
            }
            // The number, at the top right corner.
            let n = (i + 1).to_string();
            let style = TextStyle {
                size: 14.0,
                bold: false,
            };
            let tw = typed_w(&n, 14.0) + 10.0;
            let plate = [w[0] + w[2] - tw, w[1], tw, 20.0];
            let (paper, ink) = if numbered {
                (Rgba(0xE8, 0x11, 0x23, 255), Rgba(255, 255, 255, 255))
            } else {
                (Rgba(255, 255, 255, 255), Rgba(0, 0, 0, 255))
            };
            p.fill_rect(plate[0], plate[1], plate[2], plate[3], paper);
            outline(p, plate, edge);
            p.text(&n, plate[0] + 5.0, plate[1] + 1.0, style, ink);
            // The way from the number before to this one.
            let to = [plate[0] + plate[2] / 2.0, plate[1] + plate[3] / 2.0];
            if numbered {
                if let Some((_, from)) = middle.filter(|m| m.0 == *page) {
                    arrow(p, from, to);
                }
                middle = Some((*page, to));
            }
        }
        if let Some((page, a, b)) = self.area20.drag {
            if let Some(w) = v.doc_rect_to_window(page, boxed(a, b)) {
                p.fill_rect(w[0], w[1], w[2], w[3], Rgba(0x9F, 0xE6, 0xF0, 60));
                outline(p, w, Rgba(0, 0, 0, 255));
            }
        }
        p.pop_clip();
    }
}

fn arrow(p: &mut dyn Painter, a: [f32; 2], b: [f32; 2]) {
    let red = Rgba(0xE8, 0x11, 0x23, 255);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    // Between the edges of the two numbers.
    let off = 13.0_f32.min(len / 4.0);
    let a = [a[0] + off * ux, a[1] + off * uy];
    let b = [b[0] - off * ux, b[1] - off * uy];
    p.path(
        &[PathSeg::M(a[0], a[1]), PathSeg::L(b[0], b[1])],
        None,
        Some((red, 1.5)),
    );
    let back = [b[0] - 11.0 * ux, b[1] - 11.0 * uy];
    p.path(
        &[
            PathSeg::M(b[0], b[1]),
            PathSeg::L(back[0] - 4.5 * uy, back[1] + 4.5 * ux),
            PathSeg::L(back[0] + 4.5 * uy, back[1] - 4.5 * ux),
            PathSeg::Z,
        ],
        Some(red),
        None,
    );
}
