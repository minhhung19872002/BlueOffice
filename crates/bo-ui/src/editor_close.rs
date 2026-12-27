//! Closing a changed document asks first, as the reference editor: "Do you want to save
//! changes to … before closing?" with Yes (save, then close), No (close without saving) and
//! Cancel. It covers the tab's close button, Ctrl+W, File › Close and the window's close
//! button (each changed document in turn).
use crate::dialog::DialogButton;
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_window::{inside, EditorWindow};
use crate::reader_window::rounded;
use crate::reader_window::ReaderRequest;
use crate::Request;
use crate::{Input, Key, Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

/// The question shown (the reference's message box).
#[derive(Debug, Clone)]
pub(crate) struct CloseBox {
    pub what: Closing,
    text: String,
    labels: [String; 3],
    hover: Option<usize>,
    /// Button boxes of the last paint and their answers.
    hits: Vec<([f32; 4], DialogButton)>,
}

impl CloseBox {
    /// The question about document `name`, in the words of `t`.
    pub(crate) fn new(what: Closing, name: &str, t: &dyn Fn(&str) -> String) -> Self {
        Self {
            what,
            text: t("pdfEditor.saveChangesQ").replace("{name}", name),
            labels: [t("pdfEditor.yes"), t("pdfEditor.no"), t("pdfEditor.cancel")],
            hover: None,
            hits: Vec::new(),
        }
    }

    /// Input the question lets through to the window (resizing); it keeps everything else.
    pub(crate) fn passes(input: &Input) -> bool {
        matches!(
            input,
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick
        )
    }

    /// The answer `input` gives, if it is one.
    pub(crate) fn input(&mut self, input: &Input) -> Option<DialogButton> {
        match input {
            Input::Move { x, y } => {
                self.hover = self.hits.iter().position(|(r, _)| inside(*r, *x, *y));
                None
            }
            Input::Press { x, y, .. } => self
                .hits
                .iter()
                .find(|(r, _)| inside(*r, *x, *y))
                .map(|(_, k)| *k),
            Input::Key(Key::Enter | Key::Letter('y'), _) => Some(DialogButton::Ok),
            Input::Key(Key::Letter('n'), _) => Some(DialogButton::Extra(3)),
            Input::Key(Key::Escape, _) => Some(DialogButton::Cancel),
            _ => None,
        }
    }

    /// The question as the reference's message box: caption with the app name and a close
    /// mark, white body, information mark, the text, and Yes / No / Cancel pill buttons at the
    /// bottom right. Measured at 125 % (pixels / 1.25 here): 634 x 154, caption 25.6, mark 25.6
    /// at (28, 50), text 13.4 from x 70.4, buttons 80 x 28 radius 14, 10.4 apart and from the edges.
    /// `look` is the display scale (the host scales UI text by the Windows text size on top)
    /// and the accent.
    pub(crate) fn paint(
        &mut self,
        p: &mut dyn Painter,
        app: &str,
        look: (f32, Rgba),
        (ww, wh): (f32, f32),
    ) {
        let (k, accent) = look;
        let px = |v: f32| (v * k).round();
        let (w, h) = (px(634.0), px(154.0));
        let x = ((ww - w) / 2.0).round();
        let y = ((wh - h) / 2.0).round();
        // Shadow, body, caption.
        for (d, a) in [(3.0, 18), (2.0, 28), (1.0, 40)] {
            p.fill_rect(
                x - d,
                y - d + 1.0,
                w + 2.0 * d,
                h + 2.0 * d,
                Rgba(0, 0, 0, a),
            );
        }
        p.fill_rect(x, y, w, h, Rgba(255, 255, 255, 255));
        let cap = px(25.6);
        p.fill_rect(x, y, w, cap, Rgba(243, 243, 243, 255));
        let grey = Rgba(145, 145, 145, 255);
        let small = TextStyle {
            size: px(11.0),
            bold: false,
        };
        p.text(app, x + px(6.0), y + px(5.0), small, grey);
        let (cx, cy, r) = (x + w - px(16.0), y + cap / 2.0, px(4.4));
        p.path(
            &[
                PathSeg::M(cx - r, cy - r),
                PathSeg::L(cx + r, cy + r),
                PathSeg::M(cx + r, cy - r),
                PathSeg::L(cx - r, cy + r),
            ],
            None,
            Some((grey, 1.0_f32.max(k))),
        );
        // Information mark (our own drawing: a filled circle with an "i").
        let d = px(25.6);
        let (mx, my) = (x + px(28.0), y + px(50.0));
        p.path(
            &circle(mx + d / 2.0, my + d / 2.0, d / 2.0),
            Some(accent),
            None,
        );
        let white = Rgba(255, 255, 255, 255);
        let sw = px(2.6);
        p.fill_rect(mx + (d - sw) / 2.0, my + px(6.0), sw, sw, white);
        p.fill_rect(mx + (d - sw) / 2.0, my + px(10.5), sw, px(9.0), white);
        let body = TextStyle {
            size: px(13.4),
            bold: false,
        };
        p.text(
            &self.text,
            x + px(70.4),
            (my + d / 2.0 - body.size * 0.66).round(),
            body,
            Rgba(34, 34, 34, 255),
        );
        // Buttons, Yes first; Cancel ends at the right edge.
        self.hits.clear();
        let (bw, bh, gap) = (px(80.0), px(28.0), px(10.4));
        let by = y + h - gap - bh;
        let keys = [
            DialogButton::Ok,
            DialogButton::Extra(3),
            DialogButton::Cancel,
        ];
        for (j, (label, key)) in self.labels.iter().zip(keys).enumerate() {
            let left = 3.0 - j as f32;
            let bx = x + w - gap - left * bw - (left - 1.0) * gap;
            let shape = rounded(bx, by, bw, bh, bh / 2.0);
            let hot = self.hover == Some(j);
            let dark = Rgba(34, 34, 34, 255);
            let (fill, edge, ink) = match (j, hot) {
                (0, _) => (accent, accent, white),
                (_, true) => (Rgba(243, 243, 243, 255), Rgba(190, 190, 190, 255), dark),
                _ => (white, Rgba(213, 213, 213, 255), dark),
            };
            p.path(&shape, Some(fill), Some((edge, 1.0)));
            let tw = label.chars().count() as f32 * body.size * 0.5;
            p.text(
                label,
                (bx + (bw - tw) / 2.0).round(),
                by + (bh - body.size * 1.33) / 2.0,
                body,
                ink,
            );
            self.hits.push(([bx, by, bw, bh], key));
        }
    }

    /// What it says and its buttons, for assistive technology.
    pub(crate) fn access31(&self) -> (&str, Vec<(&str, [f32; 4])>) {
        let rects = self.hits.iter().map(|h| h.0);
        let labels = self.labels.iter().map(String::as_str);
        (&self.text, labels.zip(rects).collect())
    }

    /// Box of button `j` (Yes, No, Cancel) from the last paint.
    #[cfg(test)]
    pub(crate) fn button(&self, j: usize) -> [f32; 4] {
        self.hits.get(j).map_or([0.0; 4], |h| h.0)
    }
}

/// What closes once the question is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closing {
    /// Document tab `i`.
    Tab(usize),
    /// The window: tab `i` is the changed document asked about.
    Window(usize),
}

impl EditorWindow {
    fn tab_modified(&mut self, i: usize) -> bool {
        self.r.tab_view_mut(i).is_some_and(|v| v.doc().modified())
    }

    /// `ed.closeTab.N` from the reader window: close tab N, asking first when it changed.
    pub(crate) fn close_tab_command(&mut self, cmd: &str) -> bool {
        let Some(i) = cmd
            .strip_prefix("ed.closeTab.")
            .and_then(|v| v.parse::<usize>().ok())
        else {
            return false;
        };
        self.follow33();
        self.tw_commit();
        self.r.commit_typed20();
        if i == self.r.active_tab() {
            self.edit.finish_typing(self.r.view_mut());
        }
        if self.tab_modified(i) {
            self.ask_close(Closing::Tab(i));
        } else {
            self.keep_place20(i);
            self.r.close_tab_now(i);
            self.after_close();
        }
        true
    }

    /// The window is asked to close: false while a changed document needs an answer.
    pub fn close_requested(&mut self) -> bool {
        self.tw_commit();
        self.r.commit_typed20();
        if !self.leave_tags20() || self.r.unsaved_told36() {
            return false;
        }
        // Preflight holds nothing that could be lost: it closes with the window. Any other
        // dialog has to be answered first and flashes, as the reference's.
        if matches!(
            self.form8.last(),
            Some((_, FormWhat::C18(Dlg18::Preflight)))
        ) {
            self.form8.pop();
        }
        if let Some((f, _)) = self.form8.last_mut() {
            f.flash = 5;
        }
        if self.dialog_open() || self.close_box.is_some() || self.r.typing_dialog20() {
            return false;
        }
        if let Some(i) = (0..self.r.tab_count()).find(|&i| self.tab_modified(i)) {
            self.ask_close(Closing::Window(i));
            return false;
        }
        for i in 0..self.r.tab_count() {
            self.keep_place20(i);
        }
        true
    }

    /// Close All / Others / Left / Right of the tab menu: the next tab, once the question about
    /// the one before is answered. Cancel (or a save that did not happen) ends it.
    pub(crate) fn close_next25(&mut self) {
        if self.close_box.is_some() || self.close_after_save.is_some() {
            return;
        }
        if let Some(key) = self.closing25.take() {
            if self.r.key_of25(key).is_some() {
                self.r.stop_closing25();
                return;
            }
        }
        while let Some(i) = self.r.next_closing25() {
            let key = self.r.tab_key25(i);
            self.close_tab_command(&format!("ed.closeTab.{i}"));
            if self.close_box.is_some() {
                self.closing25 = key;
                return;
            }
        }
    }

    fn ask_close(&mut self, what: Closing) {
        let (Closing::Tab(i) | Closing::Window(i)) = what;
        self.r.select_tab(i);
        let name = self.r.doc_tab_name(i).unwrap_or_default().to_owned();
        self.close_box = Some(CloseBox::new(what, &name, &|k| self.t(k)));
    }

    /// Input while the question is shown: it keeps everything but resizing.
    pub(crate) fn close_box_input(&mut self, input: &Input) -> bool {
        let Some(b) = self.close_box.as_mut() else {
            return false;
        };
        let what = b.what;
        if CloseBox::passes(input) {
            return false;
        }
        let pick = b.input(input);
        if let Some(k) = pick {
            self.close_box = None;
            self.close_answer(what, k);
        }
        true
    }

    pub(crate) fn paint_close_box(&mut self, p: &mut dyn Painter) {
        let look = (self.r.ui_scale(), self.r.theme().accent_strong);
        let size = self.r.window_size();
        if let Some(b) = self.close_box.as_mut() {
            b.paint(p, "BlueEditor", look, size);
        }
    }

    /// The answer to the question.
    pub(crate) fn close_answer(&mut self, what: Closing, b: DialogButton) {
        let (Closing::Tab(i) | Closing::Window(i)) = what;
        match b {
            DialogButton::Ok => {
                // Save (the host writes it now), then close: the tab once it is saved
                // (`close_pending`), the window by asking again (the next changed one).
                self.r.select_tab(i);
                self.requests.push(ReaderRequest::Save);
                match what {
                    Closing::Tab(_) => self.close_after_save = self.r.tab_key25(i),
                    Closing::Window(_) => self.requests.push(ReaderRequest::Window(Request::Close)),
                }
            }
            DialogButton::Extra(3) => {
                // Close without saving.
                self.keep_place20(i);
                self.r.close_tab_now(i);
                self.after_close();
                if let Closing::Window(_) = what {
                    self.requests.push(ReaderRequest::Window(Request::Close));
                }
            }
            _ => {}
        }
    }

    /// After a Yes: close the tab once the host saved it (a failed or cancelled save keeps it).
    pub(crate) fn close_pending(&mut self) -> bool {
        let after = self.close_after_save.take();
        let Some(i) = after.and_then(|k| self.r.key_of25(k)) else {
            return false;
        };
        if self.tab_modified(i) {
            return false;
        }
        self.keep_place20(i);
        self.r.close_tab_now(i);
        self.after_close();
        true
    }

    /// The page shown of tab `i` is where its file opens again.
    fn keep_place20(&mut self, i: usize) {
        if self.r.keep_place20(i) {
            self.push(ReaderRequest::SavePreferences(self.r.preferences()));
        }
    }

    fn after_close(&mut self) {
        self.follow33();
    }
}

/// A circle of radius `r` around (`cx`, `cy`) as four cubic arcs.
fn circle(cx: f32, cy: f32, r: f32) -> Vec<PathSeg> {
    let k = r * 0.552_285;
    vec![
        PathSeg::M(cx + r, cy),
        PathSeg::C(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
        PathSeg::C(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
        PathSeg::C(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
        PathSeg::C(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
        PathSeg::Z,
    ]
}
