//! Round 27 (docs/ui/REPORT.md "Vòng 27"): the rest of Format Shape › Fill & Line › Line —
//! Gradient line (preset gradients, type, angle, stops, stop colour and position), Compound
//! type, Cap type, Join type, Begin / End Arrow type and size (engine `shapeLineFormat`,
//! ECMA-376 Part 1, §20.1.2.2.24 ln) — and Format Picture › Picture Color › Color Tone
//! (Temperature, [MS-ODRAWXML] `a14:colorTemperature`). A child module of the round-21
//! pane, so it sees the pane's fields.
use super::{rgba, stop_marker, FmtPane, Row, RowKind, Target};
use crate::{Painter, TextStyle};
use bo_model::shape_style::{LineArrow, LineFormat};
use bo_render::{PathSeg, Rgba};
use serde_json::{json, Value};

/// A gradient line as the pane edits it: stops (position %, colour, transparency %), the
/// chosen stop, type (0 linear, 1 radial) and angle (degrees).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LineGrad {
    pub(crate) stops: Vec<(f64, u32, f64)>,
    pub(crate) stop: usize,
    pub(crate) kind: usize,
    pub(crate) angle: f64,
}

impl Default for LineGrad {
    fn default() -> Self {
        LineGrad {
            stops: vec![(0.0, 0x44_72C4, 0.0), (100.0, 0xB4_C7E7, 0.0)],
            stop: 0,
            kind: 0,
            angle: 0.0,
        }
    }
}

/// Compound types (§20.1.10.15 ST_CompoundLine; label key, English).
pub(crate) const COMPOUNDS: [(&str, &str, &str); 5] = [
    ("sng", "doc27.cmpSingle", "Single"),
    ("dbl", "doc27.cmpDouble", "Double"),
    ("thickThin", "doc27.cmpThickThin", "Thick Thin"),
    ("thinThick", "doc27.cmpThinThick", "Thin Thick"),
    ("tri", "doc27.cmpTriple", "Triple"),
];
/// Cap types (§20.1.10.31 ST_LineCap), in the reference's order.
pub(crate) const CAPS: [(&str, &str, &str); 3] = [
    ("sq", "doc27.capSquare", "Square"),
    ("rnd", "doc27.capRound", "Round"),
    ("flat", "doc27.capFlat", "Flat"),
];
/// Join types (§20.1.8.52 round, §20.1.8.9 bevel, §20.1.8.43 miter).
pub(crate) const JOINS: [(&str, &str, &str); 3] = [
    ("round", "doc27.joinRound", "Round"),
    ("bevel", "doc27.joinBevel", "Bevel"),
    ("miter", "doc27.joinMiter", "Miter"),
];
/// Arrow types (§20.1.10.33 ST_LineEndType), the reference's gallery order.
pub(crate) const ARROWS: [(&str, &str, &str); 6] = [
    ("none", "doc27.arNone", "No arrow"),
    ("triangle", "doc27.arArrow", "Arrow"),
    ("arrow", "doc27.arOpen", "Open Arrow"),
    ("stealth", "doc27.arStealth", "Stealth Arrow"),
    ("diamond", "doc27.arDiamond", "Diamond Arrow"),
    ("oval", "doc27.arOval", "Oval Arrow"),
];
/// Arrow sizes: (width, length), the reference's 3 × 3 gallery (rows = width).
const SIZES: [&str; 3] = ["sm", "med", "lg"];

/// Color Tone presets (K), as the reference's gallery.
pub(crate) const TONES: [i32; 7] = [4700, 5300, 5900, 6500, 7200, 8800, 11_200];

/// The arrow at the begin (`head`) or end of `f`.
fn arrow_of(f: &LineFormat, end: bool) -> Option<&LineArrow> {
    if end {
        f.tail.as_ref()
    } else {
        f.head.as_ref()
    }
}

impl FmtPane {
    /// Rows of a Gradient line (before Width).
    pub(super) fn r27_gradient_rows(push: &mut dyn FnMut(RowKind, f32)) {
        push(
            RowKind::Choice("ln27Preset", "doc21.fpPresetGradients", "Preset gradients"),
            28.0,
        );
        push(RowKind::Choice("ln27Kind", "doc21.fpType", "Type"), 28.0);
        push(RowKind::Spin("ln27Angle", "doc21.fpAngle", "Angle"), 29.0);
        push(RowKind::LineStops, 58.0);
        push(
            RowKind::Color("ln27StopColor", "doc21.fpColor", "Color"),
            31.0,
        );
        push(
            RowKind::Spin("ln27StopPos", "doc21.fpPosition", "Position"),
            29.0,
        );
        push(
            RowKind::Spin("ln27StopTransp", "doc21.fpTransparency", "Transparency"),
            29.0,
        );
    }

    /// Rows after Dash type: compound comes before it (see `rows`); cap, join and arrows.
    pub(super) fn r27_line_rows(push: &mut dyn FnMut(RowKind, f32)) {
        push(RowKind::Choice("ln27Cap", "doc27.fpCap", "Cap type"), 31.0);
        push(
            RowKind::Choice("ln27Join", "doc27.fpJoin", "Join type"),
            31.0,
        );
        push(
            RowKind::Choice("ln27BeginType", "doc27.fpBeginType", "Begin Arrow type"),
            31.0,
        );
        push(
            RowKind::Choice("ln27BeginSize", "doc27.fpBeginSize", "Begin Arrow size"),
            31.0,
        );
        push(
            RowKind::Choice("ln27EndType", "doc27.fpEndType", "End Arrow type"),
            31.0,
        );
        push(
            RowKind::Choice("ln27EndSize", "doc27.fpEndSize", "End Arrow size"),
            31.0,
        );
    }

    /// The gradient command of the line.
    fn r27_gradient_cmd(&self) -> Value {
        let g = &self.vals.lgrad;
        let stops: Vec<Value> = g
            .stops
            .iter()
            .map(|(p, c, t)| json!({ "pos": p, "color": format!("{c:06X}"), "alpha": 100.0 - t }))
            .collect();
        json!({
            "cmd": "shapeLineFormat",
            "gradient": {
                "kind": if g.kind == 1 { "circle" } else { "linear" },
                "angle": g.angle,
                "stops": stops,
            }
        })
    }

    /// Line › option button `val` (0 none, 1 solid, 2 gradient) of a shape.
    pub(super) fn r27_line_radio(&mut self, val: u8) -> Option<Vec<Value>> {
        if self.target != Target::Shape {
            return None;
        }
        match val {
            2 => {
                self.vals.line = 2;
                let c = self.vals.line_color;
                if self.vals.lgrad.stops.len() < 2 {
                    self.vals.lgrad = LineGrad::default();
                }
                self.vals.lgrad.stops[0].1 = c;
                Some(vec![self.r27_gradient_cmd()])
            }
            _ if self.vals.line == 2 => {
                // Leaving a gradient line: the solid line keeps the first stop's colour.
                let mut cmds = vec![json!({ "cmd": "shapeLineFormat", "gradient": "none" })];
                if val == 1 {
                    self.vals.line = 1;
                    cmds.push(json!({ "cmd": "pictureShapeOutline",
                        "color": format!("{:06X}", self.vals.line_color),
                        "weight": self.vals.line_width.max(0.25) }));
                } else {
                    self.vals.line = 0;
                    cmds.push(json!({ "cmd": "pictureShapeOutline", "color": "none" }));
                }
                Some(cmds)
            }
            _ => None,
        }
    }

    /// Value, step, range and unit of the round-27 spin boxes.
    pub(super) fn r27_spin(&self, id: &str) -> (f64, f64, f64, f64, &'static str) {
        let g = &self.vals.lgrad;
        let stop = g.stops.get(g.stop).copied().unwrap_or((0.0, 0, 0.0));
        match id {
            "ln27Angle" => (g.angle, 1.0, 0.0, 359.9, "\u{B0}"),
            "ln27StopPos" => (stop.0, 1.0, 0.0, 100.0, "%"),
            "ln27StopTransp" => (stop.2, 1.0, 0.0, 100.0, "%"),
            "fx27Temp" => (
                f64::from(self.vals.raw_fx.temperature.unwrap_or(6500)),
                100.0,
                1500.0,
                11_500.0,
                "",
            ),
            _ => (0.0, 1.0, 0.0, 100.0, ""),
        }
    }

    /// A round-27 spin box set to `x`.
    pub(super) fn r27_set_spin(&mut self, id: &str, x: f64) -> Vec<Value> {
        let g = &mut self.vals.lgrad;
        match id {
            "ln27Angle" => g.angle = x,
            "ln27StopPos" | "ln27StopTransp" => {
                let i = g.stop;
                if let Some(s) = g.stops.get_mut(i) {
                    if id == "ln27StopPos" {
                        s.0 = x;
                    } else {
                        s.2 = x;
                    }
                }
            }
            "fx27Temp" => {
                #[allow(clippy::cast_possible_truncation)]
                let t = x.round() as i32;
                self.vals.raw_fx.temperature = (t != 6500).then_some(t);
                return vec![self.fx_cmd()];
            }
            _ => return Vec::new(),
        }
        vec![self.r27_gradient_cmd()]
    }

    /// A colour for a round-27 colour box.
    pub(super) fn r27_set_color(&mut self, id: &str, rgb: u32) -> Vec<Value> {
        if id != "ln27StopColor" {
            return Vec::new();
        }
        let g = &mut self.vals.lgrad;
        let i = g.stop;
        if let Some(s) = g.stops.get_mut(i) {
            s.1 = rgb;
        }
        vec![self.r27_gradient_cmd()]
    }

    /// The colour shown in a round-27 colour box.
    pub(super) fn r27_color_of(&self, id: &str) -> u32 {
        let g = &self.vals.lgrad;
        match id {
            "ln27StopColor" => g.stops.get(g.stop).map_or(0, |s| s.1),
            _ => 0,
        }
    }

    /// Entries of the round-27 drop-downs: (choice, label key, English, checked).
    pub(super) fn r27_menu(&self, id: &str) -> Vec<(String, String, String, bool)> {
        let f = &self.vals.line_fmt;
        let e = |c: String, k: &str, en: &str, on: bool| (c, k.to_owned(), en.to_owned(), on);
        let list = |prefix: &str, items: &[(&str, &str, &str)], cur: &str| {
            items
                .iter()
                .map(|(v, k, en)| e(format!("fp21.{prefix}:{v}"), k, en, *v == cur))
                .collect::<Vec<_>>()
        };
        match id {
            "ln27Compound" => list(
                "r27cmpd",
                &COMPOUNDS,
                if f.compound.is_empty() {
                    "sng"
                } else {
                    &f.compound
                },
            ),
            "ln27Cap" => list(
                "r27cap",
                &CAPS,
                if f.cap.is_empty() { "flat" } else { &f.cap },
            ),
            "ln27Join" => list(
                "r27join",
                &JOINS,
                if f.join.is_empty() { "miter" } else { &f.join },
            ),
            "ln27BeginType" | "ln27EndType" => {
                let end = id == "ln27EndType";
                let cur = arrow_of(f, end).map_or("none", |a| a.kind.as_str());
                list(if end { "r27et" } else { "r27bt" }, &ARROWS, cur)
            }
            "ln27BeginSize" | "ln27EndSize" => {
                let end = id == "ln27EndSize";
                let a = arrow_of(f, end);
                let norm = |s: &str| if s.is_empty() { "med" } else { s }.to_owned();
                let cur = a.map(|a| (norm(&a.w), norm(&a.len)));
                let mut out = Vec::new();
                for (i, w) in SIZES.iter().enumerate() {
                    for (j, l) in SIZES.iter().enumerate() {
                        out.push(e(
                            format!("fp21.r27{}:{w}:{l}", if end { "es" } else { "bs" }),
                            "",
                            &format!("Arrow size {}", i * 3 + j + 1),
                            cur.as_ref().is_some_and(|c| c.0 == *w && c.1 == *l),
                        ));
                    }
                }
                out
            }
            "ln27Kind" => [("doc21.fpLinear", "Linear"), ("doc21.fpRadial", "Radial")]
                .iter()
                .enumerate()
                .map(|(i, (k, en))| e(format!("fp21.r27gk:{i}"), k, en, self.vals.lgrad.kind == i))
                .collect(),
            "fx27Tone" => TONES
                .iter()
                .map(|t| {
                    e(
                        format!("fp21.r27tone:{t}"),
                        "",
                        &format!("Temperature: {t} K"),
                        self.vals.raw_fx.temperature.unwrap_or(6500) == *t,
                    )
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A round-27 choice (`fp21.r27…`): the commands it runs.
    pub(super) fn r27_choose(&mut self, choice: &str) -> Vec<Value> {
        let Some(rest) = choice.strip_prefix("fp21.r27") else {
            return Vec::new();
        };
        let (what, val) = rest.split_once(':').unwrap_or((rest, ""));
        let f = &mut self.vals.line_fmt;
        match what {
            "cmpd" => {
                f.compound = val.to_owned();
                vec![json!({ "cmd": "shapeLineFormat", "compound": val })]
            }
            "cap" => {
                f.cap = val.to_owned();
                vec![json!({ "cmd": "shapeLineFormat", "cap": val })]
            }
            "join" => {
                f.join = val.to_owned();
                vec![json!({ "cmd": "shapeLineFormat", "join": val })]
            }
            "bt" | "et" => {
                let end = what == "et";
                let old = arrow_of(f, end).cloned().unwrap_or_default();
                let a = (val != "none").then(|| LineArrow {
                    kind: val.to_owned(),
                    ..old
                });
                let spec = a.as_ref().map_or(json!({ "kind": "none" }), |a| {
                    json!({ "kind": a.kind,
                        "w": if a.w.is_empty() { "med" } else { &a.w },
                        "len": if a.len.is_empty() { "med" } else { &a.len } })
                });
                if end {
                    f.tail = a;
                } else {
                    f.head = a;
                }
                vec![json!({ "cmd": "shapeLineFormat", if end { "tail" } else { "head" }: spec })]
            }
            "bs" | "es" => {
                let end = what == "es";
                let (w, l) = val.split_once(':').unwrap_or(("med", "med"));
                // A size alone gives the plain arrow, as the reference does.
                let mut a = arrow_of(f, end).cloned().unwrap_or_else(|| LineArrow {
                    kind: "triangle".into(),
                    ..LineArrow::default()
                });
                a.w = w.to_owned();
                a.len = l.to_owned();
                let spec = json!({ "kind": a.kind, "w": w, "len": l });
                if end {
                    f.tail = Some(a);
                } else {
                    f.head = Some(a);
                }
                vec![json!({ "cmd": "shapeLineFormat", if end { "tail" } else { "head" }: spec })]
            }
            "gk" => {
                self.vals.lgrad.kind = val.parse().unwrap_or(0).min(1);
                vec![self.r27_gradient_cmd()]
            }
            "gv" => {
                let (var, i) = val.split_once(':').unwrap_or(("light", "0"));
                let i: usize = i.parse().unwrap_or(0);
                let g =
                    bo_engine::doc_shapestyle::variation(self.vals.line_color, var == "dark", i);
                let lg = &mut self.vals.lgrad;
                lg.kind = usize::from(g.kind != "linear");
                lg.angle = f64::from(g.angle) / 60_000.0;
                lg.stops = g
                    .stops
                    .iter()
                    .map(|s| {
                        (
                            f64::from(s.pos) / 1000.0,
                            s.color,
                            100.0 - f64::from(s.alpha) / 1000.0,
                        )
                    })
                    .collect();
                lg.stop = 0;
                self.vals.line = 2;
                vec![self.r27_gradient_cmd()]
            }
            "tone" => {
                let t: i32 = val.parse().unwrap_or(6500);
                self.vals.raw_fx.temperature = (t != 6500).then_some(t);
                vec![self.fx_cmd()]
            }
            _ => Vec::new(),
        }
    }

    /// The text of a round-27 drop-down box.
    pub(super) fn r27_choice_text(&self, id: &str, t: &dyn Fn(&str, &str) -> String) -> String {
        let f = &self.vals.line_fmt;
        let pick = |items: &[(&str, &str, &str)], cur: &str| {
            items
                .iter()
                .find(|(v, ..)| *v == cur)
                .map(|(_, k, en)| t(k, en))
                .unwrap_or_default()
        };
        match id {
            "ln27Compound" => pick(
                &COMPOUNDS,
                if f.compound.is_empty() {
                    "sng"
                } else {
                    &f.compound
                },
            ),
            "ln27Cap" => pick(&CAPS, if f.cap.is_empty() { "flat" } else { &f.cap }),
            "ln27Join" => pick(&JOINS, if f.join.is_empty() { "miter" } else { &f.join }),
            "ln27Kind" => {
                if self.vals.lgrad.kind == 1 {
                    t("doc21.fpRadial", "Radial")
                } else {
                    t("doc21.fpLinear", "Linear")
                }
            }
            _ => String::new(),
        }
    }

    /// Drop-downs drawn as a sample (arrows, preset gradient, colour tone).
    pub(super) fn r27_is_swatch(id: &str) -> bool {
        matches!(
            id,
            "ln27BeginType"
                | "ln27BeginSize"
                | "ln27EndType"
                | "ln27EndSize"
                | "ln27Preset"
                | "fx27Tone"
                | "ln27Compound"
                | "dash"
        )
    }

    /// Round 27: the access key of a pane label (the reference underlines one letter of
    /// each: No line, Solid line, Cap type's "a", Begin Arrow size's "s"…), by its English
    /// text; `None` when the label has none or is translated differently.
    pub(super) fn r27_access(en: &str) -> Option<usize> {
        Some(match en {
            "Cap type" | "End Arrow size" => 1,
            "Begin Arrow size" => 12,
            "No line"
            | "Solid line"
            | "Gradient line"
            | "Color"
            | "Transparency"
            | "Width"
            | "Compound type"
            | "Dash type"
            | "Join type"
            | "Begin Arrow type"
            | "End Arrow type"
            | "No fill"
            | "Solid fill"
            | "Gradient fill"
            | "Picture or texture fill"
            | "Pattern fill"
            | "Angle"
            | "Position"
            | "Size"
            | "Blur"
            | "Distance"
            | "Presets"
            | "Brightness"
            | "Contrast"
            | "Saturation"
            | "Temperature" => 0,
            _ => return None,
        })
    }

    /// Underline the access key of label `text` (English `en`) drawn at (`x`, `y`) in a
    /// `size` px font (widths of the interface face estimated per character).
    pub(super) fn r27_paint_access(
        &self,
        p: &mut dyn Painter,
        (text, en): (&str, &str),
        (x, y): (f32, f32),
        size: f32,
    ) {
        let Some(i) = Self::r27_access(en).map(|i| if text == en { i } else { 0 }) else {
            return;
        };
        // Segoe UI advance widths (em) of the letters the labels use; others 0.55.
        let em = |c: char| -> f32 {
            match c {
                'i' | 'l' | 'j' | '\'' => 0.24,
                'f' | 't' => 0.32,
                'r' => 0.35,
                ' ' => 0.27,
                's' | 'z' | 'c' | 'x' => 0.44,
                'v' | 'y' | 'k' => 0.48,
                'a' | 'e' => 0.52,
                'w' => 0.73,
                'm' => 0.85,
                'J' => 0.34,
                'W' => 0.89,
                'C' | 'G' => 0.65,
                'D' | 'N' => 0.72,
                'S' | 'T' | 'E' | 'B' | 'P' => 0.55,
                _ => 0.56,
            }
        };
        let pre: f32 = text.chars().take(i).map(em).sum::<f32>() * size;
        let Some(ch) = text.chars().nth(i) else {
            return;
        };
        let w = (em(ch) * size).max(1.0);
        let k = self.scale;
        p.fill_rect(
            (x + pre).round(),
            (y + size * 1.33 - 2.0 * k).round(),
            w.round(),
            k.round().max(1.0),
            Rgba(0x26, 0x26, 0x26, 255),
        );
    }

    /// The sample inside a round-27 swatch button `sw`.
    pub(super) fn r27_paint_sample(&self, p: &mut dyn Painter, id: &str, sw: [f32; 4]) {
        let k = self.scale;
        let ink = Rgba(0x40, 0x40, 0x40, 255);
        match id {
            "ln27Compound" => {
                // The compound bands across the sample, as the line would draw them.
                let f = &self.vals.line_fmt;
                let bands: &[(f32, f32)] = match f.compound.as_str() {
                    "dbl" => &[(0.0, 1.0 / 3.0), (2.0 / 3.0, 1.0 / 3.0)],
                    "thickThin" => &[(0.0, 0.6), (0.8, 0.2)],
                    "thinThick" => &[(0.0, 0.2), (0.4, 0.6)],
                    "tri" => &[
                        (0.0, 1.0 / 6.0),
                        (1.0 / 3.0, 1.0 / 3.0),
                        (5.0 / 6.0, 1.0 / 6.0),
                    ],
                    _ => &[(0.0, 1.0)],
                };
                let (h, top) = ((7.0 * k).round(), (sw[1] + sw[3] / 2.0 - 3.5 * k).round());
                for (o, t) in bands {
                    p.fill_rect(
                        sw[0] + 2.0 * k,
                        top + (o * h).round(),
                        sw[2] - 4.0 * k,
                        (t * h).round().max(1.0),
                        Rgba(0x2B, 0x57, 0x9A, 255),
                    );
                }
            }
            "dash" => {
                // The dash pattern (§20.1.10.48) at 2 px, in the accent blue.
                let d = super::DASHES[self.vals.dash.min(super::DASHES.len() - 1)];
                let pat: &[f32] = match d {
                    "sysDot" => &[1.0, 1.0],
                    "sysDash" => &[3.0, 1.0],
                    "dash" => &[4.0, 3.0],
                    "dashDot" => &[4.0, 3.0, 1.0, 3.0],
                    "lgDash" => &[8.0, 3.0],
                    "lgDashDot" => &[8.0, 3.0, 1.0, 3.0],
                    "lgDashDotDot" => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
                    _ => &[],
                };
                let (y, w) = ((sw[1] + sw[3] / 2.0 - k).round(), (2.0 * k).round());
                let (mut x, end) = (sw[0] + 2.0 * k, sw[0] + sw[2] - 2.0 * k);
                let blue = Rgba(0x2B, 0x57, 0x9A, 255);
                if pat.is_empty() {
                    p.fill_rect(x, y, end - x, w, blue);
                }
                let mut i = 0;
                while !pat.is_empty() && x < end {
                    let len = pat[i % pat.len()] * w;
                    if i % 2 == 0 {
                        p.fill_rect(x, y, len.min(end - x), w, blue);
                    }
                    x += len;
                    i += 1;
                }
            }
            "ln27Preset" => {
                let n = 12;
                for q in 0..n {
                    #[allow(clippy::cast_precision_loss)]
                    let f = q as f32 / (n - 1) as f32;
                    let c = self.r27_color_at(f64::from(f) * 100.0);
                    #[allow(clippy::cast_precision_loss)]
                    p.fill_rect(
                        sw[0] + sw[2] * q as f32 / n as f32,
                        sw[1],
                        sw[2] / n as f32 + 1.0,
                        sw[3],
                        rgba(c),
                    );
                }
            }
            "fx27Tone" => {
                // A warm-to-cool bar with the chosen tone marked (own drawing).
                let n = 12;
                for q in 0..n {
                    #[allow(clippy::cast_precision_loss)]
                    let f = q as f32 / (n - 1) as f32;
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let c = Rgba(
                        (0x5B as f32 + (0xF4 - 0x5B) as f32 * f) as u8,
                        (0x9B as f32 + (0xB1 - 0x9B) as f32 * f) as u8,
                        (0xD5 as f32 + (0x83 - 0xD5) as f32 * f) as u8,
                        255,
                    );
                    #[allow(clippy::cast_precision_loss)]
                    p.fill_rect(
                        sw[0] + sw[2] * q as f32 / n as f32,
                        sw[1],
                        sw[2] / n as f32 + 1.0,
                        sw[3],
                        c,
                    );
                }
            }
            _ => {
                let end = id.starts_with("ln27End");
                let f = &self.vals.line_fmt;
                let a = arrow_of(f, end);
                let cy = (sw[1] + sw[3] / 2.0).round() + 0.5;
                let (x0, x1) = (sw[0] + 2.0 * k, sw[0] + sw[2] - 2.0 * k);
                let Some(a) = a else {
                    // No arrow: the gallery's own picture — sizes as three lines of
                    // growing weight, types as two arrows in opposite directions.
                    let blue = Rgba(0x2B, 0x57, 0x9A, 255);
                    if id.ends_with("Size") {
                        for (i, t) in [1.0f32, 2.0, 3.0].iter().enumerate() {
                            #[allow(clippy::cast_precision_loss)]
                            let y = (sw[1] + 3.0 * k + 6.0 * k * i as f32).round();
                            p.fill_rect(x0 + 2.0 * k, y, x1 - x0 - 4.0 * k, (t * k).round(), blue);
                        }
                    } else {
                        let (y1, y2) = ((cy - 4.0 * k).round(), (cy + 4.0 * k).round());
                        let (a0, a1) = (x0 + 2.0 * k, x1 - 2.0 * k);
                        p.path(
                            &[PathSeg::M(a0, y1), PathSeg::L(a1, y1)],
                            None,
                            Some((blue, k)),
                        );
                        p.path(
                            &[
                                PathSeg::M(a1 - 4.0 * k, y1 - 3.0 * k),
                                PathSeg::L(a1, y1),
                                PathSeg::L(a1 - 4.0 * k, y1 + 3.0 * k),
                            ],
                            None,
                            Some((blue, k)),
                        );
                        p.path(
                            &[PathSeg::M(a0, y2), PathSeg::L(a1, y2)],
                            None,
                            Some((blue, k)),
                        );
                        p.path(
                            &[
                                PathSeg::M(a0 + 4.0 * k, y2 - 3.0 * k),
                                PathSeg::L(a0, y2),
                                PathSeg::L(a0 + 4.0 * k, y2 + 3.0 * k),
                            ],
                            None,
                            Some((blue, k)),
                        );
                    }
                    return;
                };
                p.path(
                    &[PathSeg::M(x0, cy), PathSeg::L(x1, cy)],
                    None,
                    Some((ink, 1.0 * k)),
                );
                let sizes = |s: &str| match s {
                    "sm" => 2.5,
                    "lg" => 5.0,
                    _ => 3.5,
                };
                let (hw, l) = (sizes(&a.w) * k, sizes(&a.len) * 1.6 * k);
                // The tip at the begin (left) or end (right) of the sample line.
                let (tx, dir) = if end { (x1, 1.0) } else { (x0, -1.0) };
                let at = |along: f32, across: f32| (tx - dir * along, cy + across);
                let poly = |pts: &[(f32, f32)]| {
                    let mut v: Vec<PathSeg> = pts
                        .iter()
                        .enumerate()
                        .map(|(i, &(x, y))| {
                            if i == 0 {
                                PathSeg::M(x, y)
                            } else {
                                PathSeg::L(x, y)
                            }
                        })
                        .collect();
                    v.push(PathSeg::Z);
                    v
                };
                match a.kind.as_str() {
                    "triangle" => p.path(
                        &poly(&[at(0.0, 0.0), at(l, hw), at(l, -hw)]),
                        Some(ink),
                        None,
                    ),
                    "stealth" => p.path(
                        &poly(&[at(0.0, 0.0), at(l, hw), at(l * 0.6, 0.0), at(l, -hw)]),
                        Some(ink),
                        None,
                    ),
                    "diamond" => p.path(
                        &poly(&[at(0.0, 0.0), at(l / 2.0, hw), at(l, 0.0), at(l / 2.0, -hw)]),
                        Some(ink),
                        None,
                    ),
                    "oval" => {
                        let (cx, r) = (at(l / 2.0, 0.0).0, hw.min(l / 2.0));
                        super::circle(p, cx, cy, r, Some(ink), None);
                    }
                    "arrow" => {
                        let (a1, t0, a2) = (at(l, hw), at(0.0, 0.0), at(l, -hw));
                        p.path(
                            &[
                                PathSeg::M(a1.0, a1.1),
                                PathSeg::L(t0.0, t0.1),
                                PathSeg::L(a2.0, a2.1),
                            ],
                            None,
                            Some((ink, 1.0 * k)),
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    /// The line gradient's colour at `pos` %.
    fn r27_color_at(&self, pos: f64) -> u32 {
        let s = &self.vals.lgrad.stops;
        let Some(first) = s.first() else {
            return self.vals.line_color;
        };
        if pos <= first.0 {
            return first.1;
        }
        for w in s.windows(2) {
            if pos <= w[1].0 {
                let f = if (w[1].0 - w[0].0).abs() < f64::EPSILON {
                    0.0
                } else {
                    (pos - w[0].0) / (w[1].0 - w[0].0)
                };
                let mix = |sh: u32| {
                    let a = f64::from((w[0].1 >> sh) & 0xFF);
                    let b = f64::from((w[1].1 >> sh) & 0xFF);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let c = (a + (b - a) * f).round() as u32;
                    c << sh
                };
                return mix(16) | mix(8) | mix(0);
            }
        }
        s.last().map_or(0, |l| l.1)
    }

    /// A press on the line gradient's stop bar.
    pub(super) fn r27_press_stops(&mut self, x: f32, y: f32, row: &Row) -> super::PaneAct {
        let (bar, add, remove) = self.stop_rects(row);
        let inr = |r: [f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        let g = &mut self.vals.lgrad;
        if inr(add) {
            let a = g.stops.get(g.stop).copied();
            let b = g.stops.get(g.stop + 1).copied();
            let new = match (a, b) {
                (Some(a), Some(b)) => (f64::midpoint(a.0, b.0), a.1, a.2),
                (Some(a), None) => (f64::midpoint(a.0, 100.0), a.1, a.2),
                _ => (50.0, 0x80_8080, 0.0),
            };
            let at = (g.stop + 1).min(g.stops.len());
            g.stops.insert(at, new);
            g.stop = at;
            return super::PaneAct::Run(vec![self.r27_gradient_cmd()]);
        }
        if inr(remove) {
            if g.stops.len() > 2 {
                g.stops.remove(g.stop);
                g.stop = g.stop.min(g.stops.len() - 1);
                return super::PaneAct::Run(vec![self.r27_gradient_cmd()]);
            }
            return super::PaneAct::None;
        }
        let k = self.scale;
        if x >= bar[0] - 6.0 * k
            && x < bar[0] + bar[2] + 6.0 * k
            && y >= bar[1]
            && y < bar[1] + bar[3] + 14.0 * k
        {
            let pos = f64::from(((x - bar[0]) / bar[2]).clamp(0.0, 1.0) * 100.0);
            if let Some(i) = g
                .stops
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 .0 - pos).abs().total_cmp(&(b.1 .0 - pos).abs()))
                .map(|(i, _)| i)
            {
                g.stop = i;
            }
            return super::PaneAct::Redraw;
        }
        super::PaneAct::None
    }

    /// Paint the line gradient's stop bar row.
    pub(super) fn r27_paint_stops(
        &self,
        p: &mut dyn Painter,
        row: &Row,
        (lx, ry): (f32, f32),
        st: TextStyle,
        t: &dyn Fn(&str, &str) -> String,
    ) {
        let k = self.scale;
        let ink = Rgba(0x26, 0x26, 0x26, 255);
        let grey = Rgba(0x60, 0x60, 0x60, 255);
        p.text(
            &t("doc21.fpStops", "Gradient stops"),
            lx,
            ry + (2.0 * k).round(),
            st,
            ink,
        );
        let (bar, add, remove) = self.stop_rects(row);
        let n = 48;
        for i in 0..n {
            let f = f64::from(i) / f64::from(n - 1) * 100.0;
            let c = self.r27_color_at(f);
            #[allow(clippy::cast_precision_loss)]
            let sx = bar[0] + bar[2] * i as f32 / n as f32;
            #[allow(clippy::cast_precision_loss)]
            p.fill_rect(sx, bar[1], bar[2] / n as f32 + 1.0, bar[3], rgba(c));
        }
        let g = &self.vals.lgrad;
        for (i, s) in g.stops.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let sx = bar[0] + bar[2] * (s.0 / 100.0) as f32;
            let sel = i == g.stop;
            p.path(
                &stop_marker(sx, bar[1] - 2.0 * k, k),
                Some(rgba(s.1)),
                Some(if sel {
                    (Rgba(0xD2, 0x6E, 0x00, 255), 2.0 * k)
                } else {
                    (grey, k)
                }),
            );
        }
        for (r, plus) in [(add, true), (remove, false)] {
            p.fill_rect(r[0], r[1], r[2], r[3], Rgba(0xAD, 0xAD, 0xAD, 255));
            p.fill_rect(
                r[0] + 1.0,
                r[1] + 1.0,
                r[2] - 2.0,
                r[3] - 2.0,
                Rgba(0xFF, 0xFF, 0xFF, 255),
            );
            p.path(
                &stop_marker(r[0] + 9.0 * k, r[1] + 4.0 * k, k),
                Some(Rgba(0xFF, 0xFF, 0xFF, 255)),
                Some((Rgba(0x60, 0x60, 0x60, 255), k)),
            );
            let (cx, cy) = (r[0] + 17.0 * k, r[1] + 8.0 * k);
            if plus {
                let gr = Rgba(0x10, 0x7C, 0x10, 255);
                p.fill_rect(cx - 3.5 * k, cy - 0.75 * k, 7.0 * k, 1.5 * k, gr);
                p.fill_rect(cx - 0.75 * k, cy - 3.5 * k, 1.5 * k, 7.0 * k, gr);
            } else {
                p.path(
                    &[
                        PathSeg::M(cx - 3.0 * k, cy - 3.0 * k),
                        PathSeg::L(cx + 3.0 * k, cy + 3.0 * k),
                        PathSeg::M(cx + 3.0 * k, cy - 3.0 * k),
                        PathSeg::L(cx - 3.0 * k, cy + 3.0 * k),
                    ],
                    None,
                    Some((Rgba(0xC4, 0x2B, 0x1C, 255), 1.5 * k)),
                );
            }
        }
    }
}

/// The line format and gradient of a shape as the pane shows them.
pub(super) fn read(sh: &bo_model::Shape, v: &mut super::Vals) {
    let Some(f) = sh.style.as_deref().and_then(|s| s.line_format.as_ref()) else {
        return;
    };
    v.line_fmt = f.clone();
    if let (Some(g), true) = (&f.gradient, sh.line.is_some()) {
        v.line = 2;
        v.lgrad = LineGrad {
            stops: g
                .stops
                .iter()
                .map(|s| {
                    (
                        f64::from(s.pos) / 1000.0,
                        s.color,
                        100.0 - f64::from(s.alpha) / 1000.0,
                    )
                })
                .collect(),
            stop: 0,
            kind: usize::from(g.kind != "linear"),
            angle: f64::from(g.angle) / 60_000.0,
        };
    }
}
