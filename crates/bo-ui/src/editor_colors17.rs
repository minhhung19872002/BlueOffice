//! "More Colors…" of the Format pane's colour palette (BlueEditor round 17), laid out as the
//! reference editor's dialog (measured at 125 %, 510 × 505 px): a Standard tab with a hexagon
//! of 127 colours and a row of greys, a Custom tab with a hue and saturation field, a
//! luminance bar and red, green and blue, and a New / Current swatch. The hexagon's colours
//! are computed (hue by direction, luminance by distance), its cells are our own drawing.
//! "Select…" (round 18) hides the dialog and takes the colour of the next click in the window.
use crate::doc_forms::r15::{hsl_to_rgb, rgb_to_hsl};
use crate::editor_format::frame;
use crate::editor_window::{inside, EditorWindow};
use crate::reader_window::rounded;
use crate::{Input, Key, Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

#[path = "editor_colors31.rs"]
mod access31;

const SIZE: (f32, f32) = (510.0, 505.0);
const FIELD: [f32; 4] = [25.0, 112.0, 270.0, 230.0];
const BAR: [f32; 4] = [318.0, 112.0, 22.0, 230.0];
const INK: Rgba = Rgba(30, 30, 30, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const LINE: Rgba = Rgba(204, 204, 204, 255);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Tab(usize),
    Colour([u8; 3]),
    Field,
    Bar,
    /// Red, green or blue box.
    Number(usize),
    /// "Select…".
    Select,
    Ok,
    Cancel,
}

/// The open dialog.
#[derive(Debug, Clone)]
pub(crate) struct Colors17 {
    was: [u8; 3],
    pub new: [u8; 3],
    /// Hue, saturation, luminance of the Custom tab (hue survives grey and black).
    hsl: (f32, f32, f32),
    pub tab: usize,
    /// The number box being typed into and its text.
    typing: Option<(usize, String)>,
    drag: Option<Hit>,
    hover: Option<Hit>,
    hits: Vec<([f32; 4], Hit)>,
}

/// What an input did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Picked {
    Kept,
    Cancel,
    /// Take the colour of the next click.
    Select,
    Ok([u8; 3]),
}

/// Cells of the Standard tab: centre at 125 %, half width, colour.
fn cells() -> Vec<(f32, f32, f32, [u8; 3])> {
    let mut v = Vec::with_capacity(143);
    for row in -6_i32..=6 {
        let n = 13 - row.abs();
        for i in 0..n {
            // Cube coordinates of the cell; the ring is their largest size.
            let q = i - 6 + if row < 0 { -row } else { 0 };
            let ring = q.abs().max(row.abs()).max((q + row).abs());
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (
                202.0 + 23.0 * (q as f32 + row as f32 / 2.0),
                261.5 + 19.0 * row as f32,
            );
            let c = if ring == 0 {
                [255; 3]
            } else {
                let turn = (y - 261.5).atan2(x - 202.0) / std::f32::consts::TAU;
                let l = [0.96, 0.82, 0.66, 0.5, 0.375, 0.25][(ring - 1) as usize];
                let (r, g, b) = hsl_to_rgb(turn.rem_euclid(1.0), 1.0, l);
                [r, g, b]
            };
            v.push((x, y, 11.5, c));
        }
    }
    // Fifteen greys in two rows, then a large black one.
    for k in 0..15_u8 {
        let (col, low) = (f32::from(k / 2), k % 2 == 1);
        let g = 240 - k * 15;
        v.push((
            114.0 + 24.0 * col + if low { 12.0 } else { 0.0 },
            if low { 445.0 } else { 425.0 },
            12.0,
            [g; 3],
        ));
    }
    v.push((329.0, 436.0, 25.0, [0; 3]));
    v
}

/// A pointy-top hexagon of half width `r`.
fn hexagon(x: f32, y: f32, r: f32) -> Vec<PathSeg> {
    let h = r * 1.13;
    vec![
        PathSeg::M(x, y - h),
        PathSeg::L(x + r, y - h / 2.0),
        PathSeg::L(x + r, y + h / 2.0),
        PathSeg::L(x, y + h),
        PathSeg::L(x - r, y + h / 2.0),
        PathSeg::L(x - r, y - h / 2.0),
        PathSeg::Z,
    ]
}

fn rgba(c: [u8; 3]) -> Rgba {
    Rgba(c[0], c[1], c[2], 255)
}

impl Colors17 {
    pub(crate) fn new(was: [u8; 3]) -> Self {
        Self {
            was,
            new: was,
            hsl: rgb_to_hsl((was[0], was[1], was[2])),
            tab: 0,
            typing: None,
            drag: None,
            hover: None,
            hits: Vec::new(),
        }
    }

    /// A colour picked in the window.
    pub(crate) fn pick(&mut self, c: [u8; 3]) {
        self.set(c);
        self.typing = None;
    }

    fn set(&mut self, c: [u8; 3]) {
        self.new = c;
        let (h, s, l) = rgb_to_hsl((c[0], c[1], c[2]));
        // Grey has no hue and black or white no saturation: keep the marker where it is.
        let grey = c[0] == c[1] && c[1] == c[2];
        self.hsl = (if grey { self.hsl.0 } else { h }, s, l);
    }

    fn at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|h| inside(h.0, x, y))
            .map(|h| h.1)
    }

    /// Follow the pointer over the field or the bar.
    fn slide(&mut self, what: Hit, x: f32, y: f32) {
        let Some(r) = self.hits.iter().find(|h| h.1 == what).map(|h| h.0) else {
            return;
        };
        let u = ((x - r[0]) / r[2]).clamp(0.0, 1.0);
        let v = 1.0 - ((y - r[1]) / r[3]).clamp(0.0, 1.0);
        if what == Hit::Field {
            // A field press on black or white would show nothing: start from half light.
            let l = if self.hsl.2 < 0.02 || self.hsl.2 > 0.98 {
                0.5
            } else {
                self.hsl.2
            };
            self.hsl = (u, v, l);
        } else {
            self.hsl.2 = v;
        }
        let (r, g, b) = hsl_to_rgb(self.hsl.0, self.hsl.1, self.hsl.2);
        self.new = [r, g, b];
        self.typing = None;
    }

    fn type_into(&mut self, i: usize, text: String) {
        if let Ok(v) = text.parse::<u16>() {
            let mut c = self.new;
            c[i] = u8::try_from(v.min(255)).unwrap_or(255);
            self.set(c);
        }
        self.typing = Some((i, text));
    }

    /// Input; the dialog keeps everything while it is open.
    pub(crate) fn input(&mut self, input: &Input) -> Picked {
        match input {
            Input::Move { x, y } => self.hover = self.at(*x, *y),
            Input::Press { x, y, count, .. } => match self.at(*x, *y) {
                Some(Hit::Ok) => return Picked::Ok(self.new),
                Some(Hit::Cancel) => return Picked::Cancel,
                Some(Hit::Select) => return Picked::Select,
                Some(Hit::Tab(t)) => {
                    self.tab = t;
                    self.typing = None;
                }
                Some(Hit::Colour(c)) => {
                    self.set(c);
                    if *count >= 2 {
                        return Picked::Ok(c);
                    }
                }
                Some(h @ (Hit::Field | Hit::Bar)) => {
                    self.drag = Some(h);
                    self.slide(h, *x, *y);
                }
                Some(Hit::Number(i)) => self.typing = Some((i, String::new())),
                None => self.typing = None,
            },
            Input::Drag { x, y } => {
                if let Some(h) = self.drag {
                    self.slide(h, *x, *y);
                }
            }
            Input::Release { .. } => self.drag = None,
            Input::Text(t) => {
                if let Some((i, mut s)) = self.typing.clone() {
                    s.extend(t.chars().filter(char::is_ascii_digit));
                    s.truncate(3);
                    self.type_into(i, s);
                }
            }
            Input::Key(Key::Backspace, _) => {
                if let Some((i, mut s)) = self.typing.clone() {
                    if s.is_empty() {
                        s = self.new[i].to_string();
                    }
                    s.pop();
                    self.type_into(i, s);
                }
            }
            Input::Key(Key::Tab, k) if self.tab == 1 => {
                let i = self.typing.as_ref().map_or(2, |t| t.0);
                let next = if k.shift { i + 2 } else { i + 1 } % 3;
                self.typing = Some((next, String::new()));
            }
            Input::Key(Key::Enter, _) => return Picked::Ok(self.new),
            Input::Key(Key::Escape, _) => return Picked::Cancel,
            _ => {}
        }
        Picked::Kept
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint(
        &mut self,
        p: &mut dyn Painter,
        t: &dyn Fn(&str) -> String,
        scale: f32,
        accent: Rgba,
        win: (f32, f32),
    ) {
        let s = scale / 1.25;
        let q = |v: f32| (v * s).round();
        let (w, h) = (q(SIZE.0), q(SIZE.1));
        let x0 = ((win.0 - w) / 2.0).round().max(0.0);
        let y0 = ((win.1 - h) / 2.0).round().max(0.0);
        let at = |r: [f32; 4]| [x0 + q(r[0]), y0 + q(r[1]), q(r[2]), q(r[3])];
        let st = TextStyle {
            size: (14.4 * s).round(),
            bold: false,
        };
        let mut hits = Vec::with_capacity(150);
        p.fill_rect(0.0, 0.0, win.0, win.1, Rgba(0, 0, 0, 40));
        p.fill_rect(
            x0 - 1.0,
            y0 - 1.0,
            w + 2.0,
            h + 2.0,
            Rgba(160, 160, 160, 255),
        );
        p.fill_rect(x0, y0, w, h, WHITE);
        p.fill_rect(x0, y0, w, q(32.0), Rgba(0xF2, 0xF3, 0xF3, 255));
        p.text(&t("pdfEditor17.colors"), x0 + q(7.0), y0 + q(7.0), st, INK);
        let (cx, cy, r) = (x0 + w - q(23.0), y0 + q(16.0), q(5.5));
        p.path(
            &[
                PathSeg::M(cx - r, cy - r),
                PathSeg::L(cx + r, cy + r),
                PathSeg::M(cx + r, cy - r),
                PathSeg::L(cx - r, cy + r),
            ],
            None,
            Some((INK, s.max(1.0))),
        );
        hits.push(([x0 + w - q(46.0), y0, q(46.0), q(32.0)], Hit::Cancel));
        // The page and its tabs.
        frame(p, at([13.0, 70.0, 365.0, 422.0]), LINE);
        for (i, (x, tw, key)) in [
            (15.0, 70.0, "pdfEditor17.standardTab"),
            (86.0, 62.0, "pdfEditor17.customTab"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = at([x, 47.0, tw, 24.0]);
            if i == self.tab {
                frame(p, r, LINE);
                p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3], WHITE);
            }
            let ink = if self.hover == Some(Hit::Tab(i)) && i != self.tab {
                accent
            } else {
                INK
            };
            p.text(&t(key), r[0] + q(4.0), r[1] + q(2.0), st, ink);
            hits.push((r, Hit::Tab(i)));
        }
        p.text(
            &t("pdfEditor17.colorsLabel"),
            x0 + q(25.0),
            y0 + q(83.0),
            st,
            INK,
        );
        if self.tab == 0 {
            let mut chosen = None;
            for (cx, cy, r, c) in cells() {
                let (x, y) = (x0 + cx * s, y0 + cy * s);
                p.path(&hexagon(x, y, r * s), Some(rgba(c)), Some((WHITE, 1.0)));
                if c == self.new && chosen.is_none() {
                    chosen = Some((x, y, r * s));
                }
                hits.push((
                    [x - r * s, y - r * s, 2.0 * r * s, 2.0 * r * s],
                    Hit::Colour(c),
                ));
            }
            if let Some((x, y, r)) = chosen {
                p.path(&hexagon(x, y, r), None, Some((WHITE, 4.0 * s)));
                p.path(&hexagon(x, y, r), None, Some((Rgba(0, 0, 0, 255), 2.0 * s)));
            }
        } else {
            self.paint_custom(p, t, &at, st, accent, &mut hits);
        }
        // New over Current.
        let mid = x0 + q(440.0);
        let cw = |l: &str| crate::editor_form8::text_w(l, st.size);
        let label = t("pdfEditor17.new");
        p.text(
            &label,
            mid - (cw(&label) / 2.0).round(),
            y0 + q(279.0),
            st,
            INK,
        );
        let r = at([388.0, 307.0, 105.0, 103.0]);
        let half = (r[3] / 2.0).round();
        p.fill_rect(r[0], r[1], r[2], half, rgba(self.new));
        p.fill_rect(r[0], r[1] + half, r[2], r[3] - half, rgba(self.was));
        frame(p, r, Rgba(100, 100, 100, 255));
        let label = t("pdfEditor17.current");
        p.text(
            &label,
            mid - (cw(&label) / 2.0).round(),
            y0 + q(420.0),
            st,
            INK,
        );
        for (y, key, hit) in [
            (48.0, "pdfReader.ok", Hit::Ok),
            (88.0, "pdfReader.cancel", Hit::Cancel),
            (168.0, "pdfEditor18.select", Hit::Select),
        ] {
            let r = at([389.0, y, 103.0, 33.0]);
            let hot = self.hover == Some(hit);
            let face = if hot { Rgba(243, 243, 243, 255) } else { WHITE };
            let edge = if hit == Hit::Ok { accent } else { LINE };
            p.path(
                &rounded(r[0], r[1], r[2], r[3], q(4.0)),
                Some(face),
                Some((edge, 1.0)),
            );
            let l = t(key);
            p.text(
                &l,
                (r[0] + (r[2] - cw(&l)) / 2.0).round(),
                r[1] + ((r[3] - st.size * 1.33) / 2.0).round(),
                st,
                INK,
            );
            hits.push((r, hit));
        }
        self.hits = hits;
    }

    fn paint_custom(
        &self,
        p: &mut dyn Painter,
        t: &dyn Fn(&str) -> String,
        at: &dyn Fn([f32; 4]) -> [f32; 4],
        st: TextStyle,
        accent: Rgba,
        hits: &mut Vec<([f32; 4], Hit)>,
    ) {
        const N: u16 = 72;
        let n = f32::from(N);
        let (hue, sat, lum) = self.hsl;
        let r = at(FIELD);
        let edge = |i: u16, a: f32, len: f32| (a + len * f32::from(i) / n).round();
        for j in 0..N {
            let (y0, y1) = (edge(j, r[1], r[3]), edge(j + 1, r[1], r[3]));
            for i in 0..N {
                let (x0, x1) = (edge(i, r[0], r[2]), edge(i + 1, r[0], r[2]));
                let u = (f32::from(i) + 0.5) / n;
                let v = 1.0 - (f32::from(j) + 0.5) / n;
                let (a, b, c) = hsl_to_rgb(u, v, 0.5);
                p.fill_rect(x0, y0, x1 - x0, y1 - y0, Rgba(a, b, c, 255));
            }
        }
        hits.push((r, Hit::Field));
        let (mx, my) = (r[0] + r[2] * hue, r[1] + r[3] * (1.0 - sat));
        let m = r[2] / 45.0;
        p.path(
            &crate::reader_window::circle(mx, my, m),
            None,
            Some((WHITE, 3.0)),
        );
        p.path(
            &crate::reader_window::circle(mx, my, m),
            None,
            Some((INK, 1.0)),
        );
        let b = at(BAR);
        for j in 0..N {
            let (y0, y1) = (edge(j, b[1], b[3]), edge(j + 1, b[1], b[3]));
            let l = 1.0 - (f32::from(j) + 0.5) / n;
            let (x, y, z) = hsl_to_rgb(hue, sat, l);
            p.fill_rect(b[0], y0, b[2], y1 - y0, Rgba(x, y, z, 255));
        }
        hits.push((b, Hit::Bar));
        let (ax, ay, a) = (b[0] + b[2] + 3.0, b[1] + b[3] * (1.0 - lum), b[2] * 0.4);
        p.path(
            &[
                PathSeg::M(ax, ay),
                PathSeg::L(ax + a, ay - a),
                PathSeg::L(ax + a, ay + a),
                PathSeg::Z,
            ],
            Some(INK),
            None,
        );
        for (i, key) in ["pdfEditor17.red", "pdfEditor17.green", "pdfEditor17.blue"]
            .into_iter()
            .enumerate()
        {
            let y = 368.0 + 38.0 * [0.0, 1.0, 2.0][i];
            let l = at([25.0, y + 5.0, 80.0, 20.0]);
            p.text(&t(key), l[0], l[1], st, INK);
            let r = at([110.0, y, 72.0, 28.0]);
            let on = self.typing.as_ref().is_some_and(|t| t.0 == i);
            frame(p, r, if on { accent } else { LINE });
            let text = match &self.typing {
                Some((k, s)) if *k == i && !s.is_empty() => s.clone(),
                _ => self.new[i].to_string(),
            };
            let tw = crate::editor_form8::text_w(&text, st.size);
            let (tx, ty) = (
                r[0] + st.size * 0.5,
                r[1] + ((r[3] - st.size * 1.33) / 2.0).round(),
            );
            if on && self.typing.as_ref().is_some_and(|t| t.1.is_empty()) {
                // The whole number is selected: typing replaces it.
                p.fill_rect(
                    tx - 1.0,
                    ty,
                    tw + 2.0,
                    st.size * 1.33,
                    Rgba(180, 213, 254, 255),
                );
            } else if on {
                p.fill_rect(tx + tw + 1.0, ty, 1.0, st.size * 1.33, INK);
            }
            p.text(&text, tx, ty, st, INK);
            hits.push((r, Hit::Number(i)));
        }
    }

    /// Centre of what is painted for a test.
    #[cfg(test)]
    fn centre(&self, what: Hit) -> (f32, f32) {
        let r = self.hits.iter().find(|h| h.1 == what).expect("shown").0;
        (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
    }
}

impl EditorWindow {
    /// Input while More Colors is open; true when it is.
    pub(crate) fn colors17_input(&mut self, input: &Input) -> bool {
        let Some(d) = self.colors17.as_mut() else {
            self.k18.picking = false;
            return false;
        };
        if self.k18.picking {
            match *input {
                Input::Press { x, y, .. } => {
                    self.push(crate::ReaderRequest::PickColour { x, y });
                }
                Input::Key(Key::Escape, _) => self.k18.picking = false,
                Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick => {
                    return false;
                }
                _ => {}
            }
            return true;
        }
        if matches!(
            input,
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick
        ) {
            return false;
        }
        match d.input(input) {
            Picked::Kept => {}
            Picked::Cancel => self.colors17 = None,
            Picked::Select => self.k18.picking = true,
            Picked::Ok(c) => {
                self.colors17 = None;
                self.pick_colour16(c);
            }
        }
        true
    }

    pub(crate) fn paint_colors17(&mut self, p: &mut dyn Painter) {
        if self.k18.picking {
            return;
        }
        let Some(mut d) = self.colors17.take() else {
            return;
        };
        let (scale, accent) = (self.r.ui_scale(), self.r.theme().accent);
        d.paint(p, &|k| self.t(k), scale, accent, self.r.window_size());
        self.colors17 = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor_tests::Rec;
    use crate::Mods;

    fn shown(c: [u8; 3]) -> Colors17 {
        let mut d = Colors17::new(c);
        show(&mut d);
        d
    }

    fn show(d: &mut Colors17) {
        let t = |k: &str| k.to_owned();
        d.paint(
            &mut Rec::default(),
            &t,
            1.25,
            Rgba(0, 0, 200, 255),
            (1500.0, 1100.0),
        );
    }

    fn press(d: &mut Colors17, what: Hit) -> Picked {
        let (x, y) = d.centre(what);
        d.input(&Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        })
    }

    #[test]
    fn the_hexagon_has_127_colours_with_red_to_the_right() {
        let c = cells();
        assert_eq!(c.len(), 127 + 15 + 1);
        // The middle row reaches pure red four cells right of white, as the reference's.
        assert!(c
            .iter()
            .any(|(x, y, _, c)| *c == [255, 0, 0] && (*x - 294.0).abs() < 1.0 && *y == 261.5));
        // The first row is seven cells wide and starts at x 133 like the reference's.
        assert!((c[0].0 - 133.0).abs() < 0.1 && (c[6].0 - 271.0).abs() < 0.1);
    }

    #[test]
    fn a_cell_is_picked_and_ok_gives_it() {
        let mut d = shown([10, 20, 30]);
        assert_eq!(press(&mut d, Hit::Colour([255, 0, 0])), Picked::Kept);
        assert_eq!((d.new, d.was), ([255, 0, 0], [10, 20, 30]));
        assert_eq!(press(&mut d, Hit::Ok), Picked::Ok([255, 0, 0]));
        let mut d = shown([10, 20, 30]);
        press(&mut d, Hit::Colour([255, 0, 0]));
        assert_eq!(press(&mut d, Hit::Cancel), Picked::Cancel);
    }

    #[test]
    fn custom_numbers_field_and_bar_set_the_colour() {
        let mut d = shown([255, 0, 0]);
        press(&mut d, Hit::Tab(1));
        show(&mut d);
        press(&mut d, Hit::Number(1));
        d.input(&Input::Text("128".into()));
        assert_eq!(d.new, [255, 128, 0]);
        d.input(&Input::Key(Key::Tab, Mods::default()));
        d.input(&Input::Text("999".into()));
        assert_eq!(d.new, [255, 128, 255]);
        d.input(&Input::Key(Key::Backspace, Mods::default()));
        assert_eq!(d.new, [255, 128, 99]);
        // The bar's middle is half light, the field's middle cyan at half saturation.
        press(&mut d, Hit::Bar);
        press(&mut d, Hit::Field);
        let c = d.new;
        assert!(c[0] < 80 && c[1] > 180 && c[2] > 180, "{c:?}");
        assert_eq!(
            d.input(&Input::Key(Key::Enter, Mods::default())),
            Picked::Ok(c)
        );
    }
}
