//! Round 38: Edit › Add Images › Draw New Image. First the size (as the reference asks: width,
//! height, resolution, fill colour), then a sheet to draw on with brush, eraser, paint bucket
//! and eyedropper; Save puts the picture at the top left of the page in view.
use crate::editor_colors17::Colors17;
use crate::editor_dlg8::FormWhat;
use crate::editor_edit::EditTool;
use crate::editor_form8::{
    button, check, circle, combo, label, radio, rlabel, spin, Ctl, Form, On, Val,
};
use crate::editor_more::blank_pdf_sized;
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::reader_view::{Fit, Layout, PdfStore};
use crate::reader_window::{paint_view29, prepare_view29};
use crate::{Input, Key, Painter, ReaderView};
use bo_pdfread::{NewImage, PdfDocument};
use bo_raster::codecs;
use bo_render::{PathSeg, Rgba};

/// Units of the size, and how many make an inch; pixels depend on the resolution.
const UNITS: [(&str, f32); 5] = [
    ("pdfDraw38.cm", 2.54),
    ("pdfDraw38.inches", 1.0),
    ("pdfDraw38.mm", 25.4),
    ("pdfDraw38.pixels", 0.0),
    ("pdfDraw38.points", 72.0),
];
const PIXELS: usize = 3;
/// Longest side in pixels.
const MOST: f32 = 5000.0;
/// Bytes of earlier states kept to go back to.
const KEPT: usize = 256 << 20;
/// The sheet's place in the dialog, and the colours'.
const SHEET: [f32; 4] = [16.0, 88.0, 640.0, 480.0];
const COLOURS: [f32; 4] = [676.0, 132.0, 150.0, 90.0];
/// Difference of a colour part up to which the bucket goes on.
const NEAR: i32 = 24;

const PALETTE: [[u8; 3]; 15] = [
    [0, 0, 0],
    [89, 89, 89],
    [166, 166, 166],
    [217, 217, 217],
    [255, 255, 255],
    [192, 0, 0],
    [255, 0, 0],
    [237, 125, 49],
    [255, 192, 0],
    [255, 255, 0],
    [112, 173, 71],
    [0, 128, 80],
    [0, 176, 240],
    [0, 80, 192],
    [112, 48, 160],
];

/// The sheet and what is drawn on it.
struct Sheet {
    img: codecs::Rgba,
    dpi: f32,
    compress: bool,
    /// Earlier states, the oldest first.
    back: Vec<Vec<u8>>,
    colour: [u8; 3],
    /// Points of the line being drawn, in pixels of the picture.
    line: Vec<(f32, f32)>,
    view: Option<ReaderView>,
}

#[derive(Default)]
pub(crate) struct Draw38 {
    sheet: Option<Sheet>,
    /// Units the size was shown in last.
    units: [usize; 2],
    /// Key of the picture of the sheet.
    key: Option<usize>,
}

impl Draw38 {
    /// Whether `colours` (More Colors) is open for the sheet.
    pub(crate) fn over_form(&self, colours: bool) -> bool {
        colours && self.sheet.is_some()
    }
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy)]
struct Brush {
    /// None rubs out.
    colour: Option<[u8; 3]>,
    width: f32,
    /// Part of the width that is full, 0–1.
    hard: f32,
    opacity: f32,
}

/// Distance of `p` from the line between `a` and `b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Draw the line through `points` on `img`; a point crossed twice is not drawn twice.
fn stroke(img: &mut codecs::Rgba, points: &[(f32, f32)], b: Brush) {
    let (w, h) = (img.width as usize, img.height as usize);
    let r = (b.width / 2.0).max(0.5);
    let soft = (r * (1.0 - b.hard)).max(1.0);
    let mut cover = vec![0f32; w * h];
    let dot = [points[0], points[0]];
    let parts: Vec<&[(f32, f32)]> = if points.len() < 2 {
        vec![&dot[..]]
    } else {
        points.windows(2).collect()
    };
    for s in parts {
        let (a, z) = (s[0], s[1]);
        let span = |a: f32, z: f32, most: usize| {
            let from = (a.min(z) - r - 1.0).max(0.0) as usize;
            let to = (a.max(z) + r + 2.0).max(0.0) as usize;
            from..to.min(most)
        };
        for y in span(a.1, z.1, h) {
            for x in span(a.0, z.0, w) {
                let d = distance((x as f32 + 0.5, y as f32 + 0.5), a, z);
                let c = ((r + 0.5 - d) / soft).clamp(0.0, 1.0);
                let at = &mut cover[y * w + x];
                *at = at.max(c);
            }
        }
    }
    for (px, c) in img.pixels.chunks_exact_mut(4).zip(cover) {
        let a = c * b.opacity;
        if a <= 0.0 {
            continue;
        }
        let under = f32::from(px[3]) / 255.0;
        let Some(colour) = b.colour else {
            px[3] = (f32::from(px[3]) * (1.0 - a)).round() as u8;
            continue;
        };
        let all = a + under * (1.0 - a);
        for (p, c) in px.iter_mut().zip(colour) {
            let mixed = f32::from(c) * a + f32::from(*p) * under * (1.0 - a);
            *p = (mixed / all).round() as u8;
        }
        px[3] = (all * 255.0).round() as u8;
    }
}

/// Fill what has the colour at `x`, `y` and hangs together with it.
fn pour(img: &mut codecs::Rgba, x: usize, y: usize, colour: [u8; 3]) {
    let (w, h) = (img.width as usize, img.height as usize);
    if x >= w || y >= h {
        return;
    }
    let at = |i: usize| -> [u8; 4] { img.pixels[i * 4..i * 4 + 4].try_into().unwrap_or_default() };
    let was = at(y * w + x);
    let mut hit = vec![false; w * h];
    let mut open = vec![y * w + x];
    while let Some(i) = open.pop() {
        let near = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs() <= NEAR;
        let p = at(i);
        let same = p[3] == 0 && was[3] == 0 || p.iter().zip(was).all(|(a, b)| near(*a, b));
        if hit[i] || !same {
            continue;
        }
        hit[i] = true;
        if i % w > 0 {
            open.push(i - 1);
        }
        if i % w + 1 < w {
            open.push(i + 1);
        }
        if i >= w {
            open.push(i - w);
        }
        if i + w < w * h {
            open.push(i + w);
        }
    }
    for (px, _) in img.pixels.chunks_exact_mut(4).zip(hit).filter(|p| p.1) {
        px.copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
    }
}

impl Sheet {
    fn keep(&mut self) {
        self.back.push(self.img.pixels.clone());
        while self.back.len() > 1 && self.back.len() * self.img.pixels.len() > KEPT {
            self.back.remove(0);
        }
    }

    /// The picture as a file: JPEG on white when it is to be small.
    fn file(&self) -> Option<Vec<u8>> {
        if !self.compress {
            return bo_raster::rgba_to_png(self.img.clone());
        }
        let mut img = self.img.clone();
        for p in img.pixels.chunks_exact_mut(4) {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
        bo_raster::jpeg::encode(&img, 85)
    }

    /// Window pixels to pixels of the picture.
    fn point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let r = self.view.as_ref()?.page_rect(0)?;
        let k = self.img.width as f32 / r[2].max(1.0);
        Some(((x - r[0]) * k, (y - r[1]) * k))
    }
}

/// `r` of the dialog at `frame` in the window.
fn placed(r: [f32; 4], frame: [f32; 4], scale: f32) -> [f32; 4] {
    let q = |v: f32| (v * scale / 1.25).round();
    [frame[0] + q(r[0]), frame[1] + q(r[1]), q(r[2]), q(r[3])]
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// Box `k` of the colours in `r`.
fn colour_box(r: [f32; 4], k: usize) -> [f32; 4] {
    let (w, h) = (r[2] / 5.0, r[3] / 3.0);
    let (x, y) = ((k % 5) as f32, (k / 5) as f32);
    [r[0] + x * w + 2.0, r[1] + y * h + 2.0, w - 4.0, h - 4.0]
}

impl EditorWindow {
    /// Add New Image: how large.
    pub(crate) fn open_draw38(&mut self) {
        let t = |k: &str| self.t(k);
        let units: Vec<String> = UNITS.iter().map(|u| self.t(u.0)).collect();
        let field = |y: f32| [138.0, y, 150.0, 28.0];
        let unit = |y: f32| [313.0, y, 152.0, 28.0];
        let mut c = vec![
            rlabel(113.0, 70.0, t("pdfDraw38.width"), On::Always),
            spin("w", field(56.0), 1.0, (0.01, MOST), On::Always),
            combo("wu", unit(56.0), units.clone(), On::Always),
            rlabel(113.0, 111.0, t("pdfDraw38.height"), On::Always),
            spin("h", field(97.0), 1.0, (0.01, MOST), On::Always),
            combo("hu", unit(97.0), units, On::Always),
            rlabel(113.0, 152.0, t("pdfDraw38.resolution"), On::Always),
            spin("dpi", field(138.0), 1.0, (10.0, 1200.0), On::Always),
            label(313.0, 152.0, t("pdfDraw38.perInch")),
            rlabel(113.0, 192.0, t("pdfDraw38.fill"), On::Always),
            Ctl::Swatch {
                id: "fill",
                r: [138.0, 179.0, 25.0, 25.0],
            },
            check("compress", 31.0, 252.0, t("pdfDraw38.compress")),
        ];
        c.extend(self.ok_cancel(238.0, 309.0));
        let text = |s: &str| Val::Text(s.into());
        let f = Form::new(t("pdfDraw38.sizeTitle"), (518.0, 284.0), c)
            .with("w", text("300"))
            .with("h", text("300"))
            .with("dpi", text("96"))
            .with("wu", Val::Pick(PIXELS))
            .with("hu", Val::Pick(PIXELS))
            .with("fill", Val::Color([255; 3]))
            .focused("w");
        self.draw38.units = [PIXELS; 2];
        self.form8.push((f, FormWhat::D36(Dlg36::DrawSize)));
    }

    /// The size stays the same when its unit changes.
    pub(crate) fn draw38_after_input(&mut self) {
        let Some((f, FormWhat::D36(Dlg36::DrawSize))) = self.form8.last_mut() else {
            return;
        };
        let dpi = f.num("dpi", 96.0).max(1.0);
        for (k, (v, u)) in [("w", "wu"), ("h", "hu")].into_iter().enumerate() {
            let (was, now) = (self.draw38.units[k], f.pick(u));
            if was == now || now >= UNITS.len() {
                continue;
            }
            let per = |i: usize| if i == PIXELS { dpi } else { UNITS[i].1 };
            let to = f.num(v, 1.0) / per(was) * per(now);
            let shown = if now == PIXELS {
                format!("{to:.0}")
            } else {
                format!("{to:.2}")
            };
            f.set(v, Val::Text(shown));
            self.draw38.units[k] = now;
        }
    }

    /// Buttons of the size dialog and of the sheet.
    pub(crate) fn draw38_button(&mut self, what: Dlg36, id: &str) {
        match (what, id) {
            (Dlg36::DrawSize, "ok") => self.start_draw38(),
            (Dlg36::Draw, "undo") => self.back38(),
            (Dlg36::Draw, "colours") => {
                let now = self.draw38.sheet.as_ref().map_or([0; 3], |s| s.colour);
                self.colors17 = Some(Colors17::new(now));
            }
            (Dlg36::Draw, "ok") => self.save_draw38(),
            (_, "cancel") => {
                self.form8.pop();
                self.draw38.sheet = None;
            }
            _ => {}
        }
    }

    fn start_draw38(&mut self) {
        let Some((f, _)) = self.form8.last() else {
            return;
        };
        let dpi = f.num("dpi", 96.0).clamp(10.0, 1200.0);
        let side = |v: &str, u: &str| {
            let unit = f.pick(u).min(UNITS.len() - 1);
            let n = f.num(v, 0.0);
            let px = if unit == PIXELS {
                n
            } else {
                n / UNITS[unit].1 * dpi
            };
            px.round()
        };
        let (w, h) = (side("w", "wu"), side("h", "hu"));
        if !(1.0..=MOST).contains(&w) || !(1.0..=MOST).contains(&h) {
            self.notice36(self.t("pdfDraw38.sizeTitle"), self.t("pdfDraw38.tooLarge"));
            return;
        }
        let fill = f.color("fill");
        let compress = f.pick("compress") == 1;
        self.form8.pop();
        let (width, height) = (w as u32, h as u32);
        let img = codecs::Rgba {
            width,
            height,
            pixels: [fill[0], fill[1], fill[2], 255].repeat(width as usize * height as usize),
        };
        if self.draw38.key.is_none() {
            self.draw38.key = Some(self.r.new_key29());
        }
        self.draw38.sheet = Some(Sheet {
            img,
            dpi,
            compress,
            back: Vec::new(),
            colour: [0; 3],
            line: Vec::new(),
            view: None,
        });
        let t = |k: &str| self.t(k);
        let hundred = || Val::Text("100".into());
        let mut c = vec![
            radio("tool", 0, 16.0, 62.0, t("pdfDraw38.brush")),
            radio("tool", 1, 156.0, 62.0, t("pdfDraw38.eraser")),
            radio("tool", 2, 296.0, 62.0, t("pdfDraw38.bucket")),
            radio("tool", 3, 456.0, 62.0, t("pdfDraw38.dropper")),
            Ctl::Frame { r: SHEET },
            label(676.0, 102.0, t("pdfDraw38.colour")),
            button(
                "colours",
                [676.0, 234.0, 150.0, 28.0],
                t("pdfDraw38.moreColours"),
                On::Always,
            ),
        ];
        for (y, key, id, range) in [
            (286.0, "pdfDraw38.diameter", "size", (1.0, 200.0)),
            (346.0, "pdfDraw38.hardness", "hard", (0.0, 100.0)),
            (406.0, "pdfDraw38.opacity", "opacity", (1.0, 100.0)),
        ] {
            c.push(label(676.0, y, t(key)));
            c.push(spin(
                id,
                [676.0, y + 14.0, 150.0, 28.0],
                1.0,
                range,
                On::Always,
            ));
        }
        let undo = [16.0, 584.0, 110.0, 28.0];
        c.push(button("undo", undo, t("pdfDraw38.undo"), On::Always));
        c.extend(self.ok_cancel(584.0, 637.0));
        let f = Form::new(t("pdfDraw38.title"), (844.0, 628.0), c)
            .with("size", Val::Text("5".into()))
            .with("hard", hundred())
            .with("opacity", hundred());
        self.form8.push((f, FormWhat::D36(Dlg36::Draw)));
    }

    fn back38(&mut self) {
        if let Some(s) = self.draw38.sheet.as_mut() {
            if let Some(p) = s.back.pop() {
                s.img.pixels = p;
                s.view = None;
            }
        }
    }

    fn save_draw38(&mut self) {
        self.form8.pop();
        let Some(s) = self.draw38.sheet.take() else {
            return;
        };
        let Some(bytes) = s.file() else { return };
        let k = 72.0 / s.dpi;
        let rect = [0.0, 0.0, s.img.width as f32 * k, s.img.height as f32 * k];
        let Some(page) = self.view().map(ReaderView::current_page) else {
            return;
        };
        let r = self.doc_edit(|d| d.add_image(page, rect, NewImage(&bytes)));
        if r.is_ok() {
            self.edit.reset(None);
            self.tool = Some(EditTool::Object);
        }
        self.page_done(page, r);
    }

    /// The colour chosen in More Colors, for the sheet; false when it is for something else.
    pub(crate) fn colour38(&mut self, c: [u8; 3]) -> bool {
        let Some(s) = self.draw38.sheet.as_mut() else {
            return false;
        };
        s.colour = c;
        true
    }

    /// Drawing on the sheet and choosing a colour; true when used.
    pub(crate) fn draw38_input(&mut self, input: &Input) -> bool {
        let Some((f, FormWhat::D36(Dlg36::Draw))) = self.form8.last() else {
            return false;
        };
        let scale = self.r.ui_scale();
        let (area, colours) = (
            placed(SHEET, f.frame, scale),
            placed(COLOURS, f.frame, scale),
        );
        let tool = f.pick("tool");
        let part = |id: &str| f.num(id, 100.0).clamp(0.0, 100.0) / 100.0;
        let mut brush = Brush {
            colour: None,
            width: f.num("size", 5.0).clamp(1.0, 200.0),
            hard: part("hard"),
            opacity: part("opacity"),
        };
        let Some(s) = self.draw38.sheet.as_mut() else {
            return false;
        };
        match *input {
            Input::Press { x, y, .. } if inside(colours, x, y) => {
                let hit = (0..PALETTE.len()).find(|k| inside(colour_box(colours, *k), x, y));
                if let Some(k) = hit {
                    s.colour = PALETTE[k];
                }
                true
            }
            Input::Press { x, y, .. } if inside(area, x, y) => {
                let Some((px, py)) = s.point(x, y) else {
                    return true;
                };
                if tool < 2 {
                    s.line = vec![(px, py)];
                    return true;
                }
                let (w, h) = (s.img.width as f32, s.img.height as f32);
                if px < 0.0 || py < 0.0 || px >= w || py >= h {
                    return true;
                }
                let (px, py) = (px as usize, py as usize);
                if tool == 2 {
                    s.keep();
                    pour(&mut s.img, px, py, s.colour);
                    s.view = None;
                } else {
                    let at = (py * s.img.width as usize + px) * 4;
                    if let Some(&[r, g, b, a]) = s.img.pixels.get(at..at + 4) {
                        if a > 0 {
                            s.colour = [r, g, b];
                        }
                    }
                }
                true
            }
            Input::Drag { x, y } if !s.line.is_empty() => {
                s.line.extend(s.point(x, y));
                true
            }
            Input::Release { .. } if !s.line.is_empty() => {
                let line = std::mem::take(&mut s.line);
                if tool == 0 {
                    brush.colour = Some(s.colour);
                }
                s.keep();
                stroke(&mut s.img, &line, brush);
                s.view = None;
                true
            }
            Input::Key(Key::Letter('z'), m) if m.ctrl => {
                self.back38();
                true
            }
            _ => false,
        }
    }

    /// The picture of the sheet; true when more is to do.
    pub(crate) fn prepare_draw38(&mut self, store: &mut dyn PdfStore) -> bool {
        let Some((f, FormWhat::D36(Dlg36::Draw))) = self.form8.last() else {
            return false;
        };
        let scale = self.r.ui_scale();
        let area = placed(SHEET, f.frame, scale);
        let (Some(key), Some(s)) = (self.draw38.key, self.draw38.sheet.as_mut()) else {
            return false;
        };
        if s.view.is_none() {
            let (w, h) = (s.img.width as f32, s.img.height as f32);
            let made = bo_raster::rgba_to_png(s.img.clone()).and_then(|png| {
                let blank = blank_pdf_sized(w, h);
                let mut d = PdfDocument::open(blank, bo_pdfread::standard_fonts()).ok()?;
                d.add_image(0, [0.0, 0.0, w, h], NewImage(&png)).ok()?;
                Some(d)
            });
            s.view = made.map(|d| {
                let mut v = ReaderView::new(d);
                v.set_layout(Layout::Single);
                v.set_fit(Fit::Page);
                v.set_gap(1.0);
                v
            });
        }
        let Some(v) = s.view.as_mut() else {
            return false;
        };
        let inner = [area[0] + 1.0, area[1] + 1.0, area[2] - 2.0, area[3] - 2.0];
        v.set_frame(inner, scale);
        prepare_view29(v, key, store, 24)
    }

    /// The sheet with the line being drawn, and the colours.
    pub(crate) fn paint_draw38(&self, p: &mut dyn Painter) {
        let shown = |f: &&(Form, FormWhat)| matches!(f.1, FormWhat::D36(Dlg36::Draw));
        let (Some((f, _)), Some(s)) = (self.form8.last().filter(shown), self.draw38.sheet.as_ref())
        else {
            return;
        };
        let scale = self.r.ui_scale();
        let a = placed(SHEET, f.frame, scale);
        p.fill_rect(a[0] + 1.0, a[1] + 1.0, a[2] - 2.0, a[3] - 2.0, GREY);
        p.raw_colours(true);
        let solid = |c: [u8; 3], a: u8| Rgba(c[0], c[1], c[2], a);
        if let (Some(key), Some(v)) = (self.draw38.key, s.view.as_ref()) {
            paint_view29(p, v, key);
            if let (Some(r), Some(first)) = (v.page_rect(0), s.line.first()) {
                let k = r[2] / (s.img.width as f32).max(1.0);
                let at = |q: &(f32, f32)| (r[0] + q.0 * k, r[1] + q.1 * k);
                let wide = (f.num("size", 5.0) * k).max(1.0);
                let ink = if f.pick("tool") == 0 {
                    let a = f.num("opacity", 100.0).clamp(1.0, 100.0) * 2.55;
                    solid(s.colour, a as u8)
                } else {
                    Rgba(255, 255, 255, 255)
                };
                p.push_clip(r[0], r[1], r[2], r[3]);
                let (x, y) = at(first);
                if s.line.len() == 1 {
                    p.path(&circle(x, y, wide / 2.0), Some(ink), None);
                } else {
                    let mut path = vec![PathSeg::M(x, y)];
                    path.extend(s.line[1..].iter().map(at).map(|q| PathSeg::L(q.0, q.1)));
                    p.path(&path, None, Some((ink, wide)));
                }
                p.pop_clip();
            }
        }
        let r = placed(COLOURS, f.frame, scale);
        // The colour in use, beside the word.
        let q = |v: f32| (v * scale / 1.25).round();
        let now = [r[0] + r[2] - q(60.0), r[1] - q(40.0), q(56.0), q(24.0)];
        for (b, c, on) in std::iter::once((now, s.colour, false)).chain(
            PALETTE
                .iter()
                .enumerate()
                .map(|(k, c)| (colour_box(r, k), *c, *c == s.colour)),
        ) {
            let edge = if on { self.r.theme().accent } else { EDGE };
            let e = if on { 2.0 } else { 1.0 };
            p.fill_rect(b[0] - e, b[1] - e, b[2] + 2.0 * e, b[3] + 2.0 * e, edge);
            p.fill_rect(b[0], b[1], b[2], b[3], solid(c, 255));
        }
        p.raw_colours(false);
    }
}

const GREY: Rgba = Rgba(200, 200, 200, 255);
const EDGE: Rgba = Rgba(150, 150, 150, 255);

#[cfg(test)]
#[path = "editor_draw38_tests.rs"]
mod tests;
