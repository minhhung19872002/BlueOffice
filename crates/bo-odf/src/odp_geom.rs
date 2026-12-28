//! The outline of a `draw:enhanced-geometry` (ODF 1.3 Part 3, §10.6.2): its path
//! (§19.145 `draw:enhanced-path`) with the formulas (§10.6.3 `draw:equation`) and modifiers
//! (§19.182 `draw:modifiers`) it is written with.

use std::collections::HashMap;

use crate::dom::Element;
use crate::ns::{DRAW, SVG};
use crate::odp_shapes::{OdpPath, OdpSeg};

/// Most equations of a shape, and characters of one formula.
const MAX_EQUATIONS: usize = 4096;
/// How deep brackets and references to later equations may be nested.
const MAX_NESTING: usize = 64;
/// Most points of an outline.
const MAX_SEGS: usize = 100_000;

/// A coordinate of a path or a formula.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    /// `$n`: a modifier.
    Modifier(usize),
    /// `?name`: the result of an equation.
    Equation(String),
    Name(String),
    Sign(char),
}

fn tokens(s: &str) -> Option<Vec<Token>> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let word = |mut i: usize, ok: fn(char) -> bool| {
        let from = i;
        while c.get(i).is_some_and(|c| ok(*c)) {
            i += 1;
        }
        (c[from..i].iter().collect::<String>(), i)
    };
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ch == '.' {
            let (mut w, mut j) = word(i, |c| c.is_ascii_digit() || c == '.');
            // An exponent, when digits follow it.
            if matches!(c.get(j), Some('e' | 'E')) {
                let sign = usize::from(matches!(c.get(j + 1), Some('+' | '-')));
                if c.get(j + 1 + sign).is_some_and(char::is_ascii_digit) {
                    let (e, k) = word(j + 1 + sign, |c| c.is_ascii_digit());
                    w.push('e');
                    w.extend(&c[j + 1..=j + sign]);
                    w.push_str(&e);
                    j = k;
                }
            }
            out.push(Token::Number(w.parse().ok()?));
            i = j;
        } else if ch == '$' {
            let (w, j) = word(i + 1, |c| c.is_ascii_digit());
            out.push(Token::Modifier(w.parse().ok()?));
            i = j;
        } else if ch == '?' {
            let (w, j) = word(i + 1, |c| c.is_alphanumeric() || c == '_');
            out.push(Token::Equation(w));
            i = j;
        } else if ch.is_ascii_alphabetic() {
            let (w, j) = word(i, |c| c.is_ascii_alphanumeric());
            out.push(Token::Name(w));
            i = j;
        } else if "+-*/(),".contains(ch) {
            out.push(Token::Sign(ch));
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

/// The values of the formulas of one geometry.
struct Values<'a> {
    formulas: HashMap<&'a str, &'a str>,
    /// Results; `None` while one is being worked out, so that a circle ends.
    known: HashMap<String, Option<f64>>,
    modifiers: Vec<f64>,
    /// Left, top, width and height of the view box (§19.570).
    view: [f64; 4],
    /// Size of the shape in EMU.
    size: (f64, f64),
}

impl Values<'_> {
    fn equation(&mut self, name: &str, depth: usize) -> Option<f64> {
        if let Some(v) = self.known.get(name) {
            return *v;
        }
        let formula = *self.formulas.get(name)?;
        if depth > MAX_NESTING || formula.len() > MAX_EQUATIONS {
            return None;
        }
        self.known.insert(name.to_owned(), None);
        let t = tokens(formula)?;
        let mut at = 0;
        let v = self
            .sum(&t, &mut at, depth + 1)
            .filter(|v| at == t.len() && v.is_finite());
        self.known.insert(name.to_owned(), v);
        v
    }

    fn sum(&mut self, t: &[Token], at: &mut usize, depth: usize) -> Option<f64> {
        let mut v = self.product(t, at, depth)?;
        while let Some(Token::Sign(s @ ('+' | '-'))) = t.get(*at) {
            *at += 1;
            let r = self.product(t, at, depth)?;
            v = if *s == '+' { v + r } else { v - r };
        }
        Some(v)
    }

    fn product(&mut self, t: &[Token], at: &mut usize, depth: usize) -> Option<f64> {
        let mut v = self.value(t, at, depth)?;
        while let Some(Token::Sign(s @ ('*' | '/'))) = t.get(*at) {
            *at += 1;
            let r = self.value(t, at, depth)?;
            v = if *s == '*' {
                v * r
            } else if r == 0.0 {
                0.0
            } else {
                v / r
            };
        }
        Some(v)
    }

    fn value(&mut self, t: &[Token], at: &mut usize, depth: usize) -> Option<f64> {
        let mut minus = false;
        while let Some(Token::Sign(s @ ('+' | '-'))) = t.get(*at) {
            minus ^= *s == '-';
            *at += 1;
        }
        let token = t.get(*at)?;
        *at += 1;
        let v = match token {
            Token::Number(v) => *v,
            Token::Modifier(i) => self.modifiers.get(*i).copied().unwrap_or(0.0),
            Token::Equation(n) => self.equation(n, depth)?,
            Token::Sign('(') if depth < MAX_NESTING => {
                let v = self.sum(t, at, depth + 1)?;
                close(t, at)?;
                v
            }
            Token::Name(n) if t.get(*at) == Some(&Token::Sign('(')) && depth < MAX_NESTING => {
                *at += 1;
                let mut args = [0.0; 3];
                let mut count = 0;
                loop {
                    *args.get_mut(count)? = self.sum(t, at, depth + 1)?;
                    count += 1;
                    if t.get(*at) != Some(&Token::Sign(',')) {
                        break;
                    }
                    *at += 1;
                }
                close(t, at)?;
                function(n, &args[..count])?
            }
            Token::Name(n) => self.name(n)?,
            Token::Sign(_) => return None,
        };
        Some(if minus { -v } else { v })
    }

    /// The identifiers of §19.171 `draw:formula`.
    fn name(&self, n: &str) -> Option<f64> {
        let [x, y, w, h] = self.view;
        Some(match n {
            "pi" => std::f64::consts::PI,
            "left" => x,
            "top" => y,
            "right" => x + w,
            "bottom" => y + h,
            "width" => w,
            "height" => h,
            "logwidth" => self.size.0 / 360.0,
            "logheight" => self.size.1 / 360.0,
            "hasstroke" | "hasfill" => 1.0,
            "xstretch" | "ystretch" => 0.0,
            _ => return None,
        })
    }
}

fn close(t: &[Token], at: &mut usize) -> Option<()> {
    (t.get(*at) == Some(&Token::Sign(')'))).then(|| *at += 1)
}

/// The functions of §19.171 `draw:formula`.
fn function(n: &str, a: &[f64]) -> Option<f64> {
    Some(match (n, a) {
        ("abs", [v]) => v.abs(),
        ("sqrt", [v]) => v.max(0.0).sqrt(),
        ("sin", [v]) => v.sin(),
        ("cos", [v]) => v.cos(),
        ("tan", [v]) => v.tan(),
        ("atan", [v]) => v.atan(),
        ("atan2", [y, x]) => y.atan2(*x),
        ("min", [v, w]) => v.min(*w),
        ("max", [v, w]) => v.max(*w),
        ("if", [c, yes, no]) => {
            if *c > 0.0 {
                *yes
            } else {
                *no
            }
        }
        _ => return None,
    })
}

/// The path being built, in the units of the view box.
struct Pen<F: Fn(f64, f64) -> (i64, i64)> {
    place: F,
    out: Vec<OdpPath>,
    fill: bool,
    stroke: bool,
    segs: Vec<OdpSeg>,
    count: usize,
    at: (f64, f64),
}

impl<F: Fn(f64, f64) -> (i64, i64)> Pen<F> {
    fn line(&mut self, x: f64, y: f64) {
        self.at = (x, y);
        let (x, y) = (self.place)(x, y);
        self.push(if self.segs.is_empty() {
            OdpSeg::Move(x, y)
        } else {
            OdpSeg::Line(x, y)
        });
    }

    fn start(&mut self, x: f64, y: f64) {
        self.at = (x, y);
        let (x, y) = (self.place)(x, y);
        self.push(OdpSeg::Move(x, y));
    }

    fn cubic(&mut self, v: [f64; 6]) {
        self.at = (v[4], v[5]);
        let (a, b) = (self.place)(v[0], v[1]);
        let (c, d) = (self.place)(v[2], v[3]);
        let (x, y) = (self.place)(v[4], v[5]);
        self.push(OdpSeg::Cubic(a, b, c, d, x, y));
    }

    fn push(&mut self, s: OdpSeg) {
        self.count += 1;
        self.segs.push(s);
    }

    /// `N`: ends the sub-paths with one fill and line.
    fn end(&mut self) {
        if !self.segs.is_empty() {
            self.out.push(OdpPath {
                fill: self.fill,
                stroke: self.stroke,
                segs: std::mem::take(&mut self.segs),
            });
        }
        (self.fill, self.stroke) = (true, true);
    }

    /// An arc about `c` with the radii `r` from the angle `from` over `sweep` (radians,
    /// clockwise on the page), in curves of at most a quarter.
    fn arc(&mut self, c: (f64, f64), r: (f64, f64), from: f64, sweep: f64) {
        let parts = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9)
            .ceil()
            .clamp(1.0, 16.0);
        let step = sweep / parts;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let mut a = from;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..parts as usize {
            let ((s0, c0), (s1, c1)) = (a.sin_cos(), (a + step).sin_cos());
            let p = |x: f64, y: f64| (c.0 + r.0 * x, c.1 + r.1 * y);
            let (a1, b1) = (p(c0 - k * s0, s0 + k * c0), p(c1 + k * s1, s1 - k * c1));
            let e = p(c1, s1);
            self.cubic([a1.0, a1.1, b1.0, b1.1, e.0, e.1]);
            a += step;
        }
    }

    /// `A B W V`: the part of the ellipse in a box between the rays to two points.
    fn boxed_arc(&mut self, v: [f64; 8], clockwise: bool, starts: bool) {
        use std::f64::consts::TAU;
        let c = (f64::midpoint(v[0], v[2]), f64::midpoint(v[1], v[3]));
        let r = ((v[2] - v[0]).abs() / 2.0, (v[3] - v[1]).abs() / 2.0);
        if r.0 == 0.0 || r.1 == 0.0 {
            // No ellipse: files name one for the direction that is not drawn.
            return;
        }
        let ray = |x: f64, y: f64| ((y - c.1) / r.1).atan2((x - c.0) / r.0);
        let (from, to) = (ray(v[4], v[5]), ray(v[6], v[7]));
        let mut sweep = (to - from).rem_euclid(TAU);
        if !clockwise && sweep > 0.0 {
            sweep -= TAU;
        }
        if sweep == 0.0 {
            sweep = if clockwise { TAU } else { -TAU };
        }
        let (x, y) = (c.0 + r.0 * from.cos(), c.1 + r.1 * from.sin());
        if starts {
            self.start(x, y);
        } else {
            self.line(x, y);
        }
        self.arc(c, r, from, sweep);
    }
}

/// Letters that start a command, and how many coordinates each takes.
fn arity(c: char) -> Option<usize> {
    Some(match c {
        'M' | 'L' | 'X' | 'Y' => 2,
        'Q' | 'G' => 4,
        'C' | 'T' | 'U' => 6,
        'A' | 'B' | 'W' | 'V' => 8,
        'Z' | 'N' | 'F' | 'S' => 0,
        _ => return None,
    })
}

fn numbers(v: Option<&str>) -> Vec<f64> {
    v.unwrap_or_default()
        .split([' ', ','])
        .filter(|t| !t.is_empty())
        .map(|t| t.parse::<f64>().unwrap_or(0.0))
        .take(MAX_EQUATIONS)
        .collect()
}

/// The next coordinate of a list, with its sign.
fn coordinate(t: &[Token], at: &mut usize, values: &mut Values<'_>) -> Option<f64> {
    let minus = t.get(*at) == Some(&Token::Sign('-'));
    *at += usize::from(matches!(t.get(*at), Some(Token::Sign('-' | '+' | ','))));
    let v = match t.get(*at)? {
        Token::Number(v) => *v,
        Token::Modifier(i) => values.modifiers.get(*i).copied().unwrap_or(0.0),
        Token::Equation(n) => values.equation(n, 0)?,
        _ => return None,
    };
    *at += 1;
    Some(if minus { -v } else { v })
}

/// The outline of the geometry for a shape of `w` × `h` EMU, and the left, top, right and bottom
/// of its text (§19.227 `draw:text-areas`, the first one); `None` when it has none or one that
/// cannot be read.
pub(crate) fn outline(geo: &Element, w: i64, h: i64) -> Option<(Vec<OdpPath>, Option<[i64; 4]>)> {
    let d = geo.attr(DRAW, "enhanced-path")?;
    let view = <[f64; 4]>::try_from(numbers(geo.attr(SVG, "viewBox")))
        .ok()
        .filter(|v| v[2] > 0.0 && v[3] > 0.0)
        .unwrap_or([0.0, 0.0, 21_600.0, 21_600.0]);
    #[allow(clippy::cast_precision_loss)]
    let size = (w as f64, h as f64);
    // §19.194 / §19.195 path-stretchpoint at the edge of a view box the outline follows by its
    // formulas alone: the view box itself takes the proportions of the shape, so that a slant or
    // corner measured on the shorter side stays one.
    let mut view = view;
    let by_formulas = tokens(d)?
        .iter()
        .all(|t| !matches!(t, Token::Number(v) if *v != 0.0))
        && w > 0
        && h > 0;
    let edge = |a: &str, end: f64| {
        by_formulas
            && geo
                .attr(DRAW, a)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .is_some_and(|p| p >= end)
    };
    if size.0 * view[3] > size.1 * view[2] {
        if edge("path-stretchpoint-x", view[0] + view[2]) {
            view[2] = view[3] * size.0 / size.1;
        }
    } else if edge("path-stretchpoint-y", view[1] + view[3]) {
        view[3] = view[2] * size.1 / size.0;
    }
    let mut values = Values {
        formulas: geo
            .children_named(DRAW, "equation")
            .take(MAX_EQUATIONS)
            .filter_map(|e| Some((e.attr(DRAW, "name")?, e.attr(DRAW, "formula")?)))
            .collect(),
        known: HashMap::new(),
        modifiers: numbers(geo.attr(DRAW, "modifiers")),
        view,
        size,
    };
    // Equations mostly build on earlier ones: in this order references are never deep.
    for e in geo.children_named(DRAW, "equation").take(MAX_EQUATIONS) {
        if let Some(n) = e.attr(DRAW, "name") {
            values.equation(n, 0);
        }
    }

    // §19.194 / §19.195 path-stretchpoint: the shape keeps the proportions of the view box,
    // and what is longer is let in at this point.
    let (mut sx, mut sy) = (size.0 / view[2], size.1 / view[3]);
    let mut stretch = [None; 2];
    // At the edge nothing is behind it: the outline is stretched as a whole.
    let point = |a: &str, end: f64| {
        geo.attr(DRAW, a)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|p| *p < end)
    };
    if sx > sy {
        if let Some(p) = point("path-stretchpoint-x", view[0] + view[2]) {
            stretch[0] = Some((p, size.0 - view[2] * sy));
            sx = sy;
        }
    } else if let Some(p) = point("path-stretchpoint-y", view[1] + view[3]).filter(|_| sy > sx) {
        stretch[1] = Some((p, size.1 - view[3] * sx));
        sy = sx;
    }
    let add = |v: f64, s: Option<(f64, f64)>| s.filter(|(p, _)| v > *p).map_or(0.0, |(_, d)| d);
    #[allow(clippy::cast_possible_truncation)]
    let place = |x: f64, y: f64| {
        (
            ((x - view[0]) * sx + add(x, stretch[0])).round() as i64,
            ((y - view[1]) * sy + add(y, stretch[1])).round() as i64,
        )
    };

    let mut pen = Pen {
        place,
        out: Vec::new(),
        fill: true,
        stroke: true,
        segs: Vec::new(),
        count: 0,
        at: (0.0, 0.0),
    };
    // Commands may stand together (`ZN`) and take their coordinates several times.
    let t: Vec<Token> = tokens(d)?
        .into_iter()
        .flat_map(|t| match t {
            Token::Name(n) => n
                .chars()
                .map(|c| Token::Name(c.to_string()))
                .collect::<Vec<_>>(),
            t => vec![t],
        })
        .collect();
    let mut at = 0;
    while let Some(token) = t.get(at) {
        let Token::Name(n) = token else {
            return None;
        };
        let cmd = n.chars().next()?;
        let count = arity(cmd)?;
        at += 1;
        let mut round = 0usize;
        while round == 0
            || (count > 0 && matches!(t.get(at), Some(t) if !matches!(t, Token::Name(_))))
        {
            let mut v = [0.0; 8];
            for slot in v.iter_mut().take(count) {
                *slot = coordinate(&t, &mut at, &mut values)?;
            }
            command(&mut pen, cmd, &v, round);
            round += 1;
            if pen.count > MAX_SEGS {
                return None;
            }
        }
    }
    pen.end();
    let text = geo
        .attr(DRAW, "text-areas")
        .and_then(tokens)
        .and_then(|t| {
            let mut at = 0;
            let mut v = [0.0; 4];
            for slot in &mut v {
                *slot = coordinate(&t, &mut at, &mut values)?;
            }
            let (left, top) = (pen.place)(v[0], v[1]);
            let (right, bottom) = (pen.place)(v[2], v[3]);
            (left < right && top < bottom).then_some([left, top, right, bottom])
        })
        .filter(|v| *v != [0, 0, w, h]);
    let out = pen.out;
    (!out.is_empty()).then_some((out, text))
}

fn command<F: Fn(f64, f64) -> (i64, i64)>(pen: &mut Pen<F>, cmd: char, v: &[f64; 8], round: usize) {
    match cmd {
        'M' if round == 0 => pen.start(v[0], v[1]),
        'M' | 'L' => pen.line(v[0], v[1]),
        'C' => pen.cubic([v[0], v[1], v[2], v[3], v[4], v[5]]),
        'Q' => {
            pen.at = (v[2], v[3]);
            let (a, b) = (pen.place)(v[0], v[1]);
            let (x, y) = (pen.place)(v[2], v[3]);
            pen.push(OdpSeg::Quad(a, b, x, y));
        }
        'A' | 'B' | 'W' | 'V' => {
            pen.boxed_arc(*v, matches!(cmd, 'W' | 'V'), matches!(cmd, 'B' | 'V'));
        }
        // Quarters of an ellipse that leave along the x or y axis, in turn.
        'X' | 'Y' => {
            /// Handle of a quarter circle.
            const K: f64 = 0.552_284_749_830_793_4;
            let (x0, y0) = pen.at;
            let (dx, dy) = (v[0] - x0, v[1] - y0);
            pen.cubic(if (cmd == 'X') == round.is_multiple_of(2) {
                [x0 + dx * K, y0, v[0], v[1] - dy * K, v[0], v[1]]
            } else {
                [x0, y0 + dy * K, v[0] - dx * K, v[1], v[0], v[1]]
            });
        }
        'T' | 'U' => {
            let (from, to) = (v[4].to_radians(), v[5].to_radians());
            let (x, y) = (v[0] + v[2] * from.cos(), v[1] + v[3] * from.sin());
            if cmd == 'U' {
                pen.start(x, y);
            } else {
                pen.line(x, y);
            }
            if to != from {
                pen.arc((v[0], v[1]), (v[2], v[3]), from, to - from);
            }
        }
        // Radii, start and sweep from where the path is.
        'G' => {
            let (from, sweep) = (v[2].to_radians(), v[3].to_radians());
            let c = (pen.at.0 - v[0] * from.cos(), pen.at.1 - v[1] * from.sin());
            if sweep != 0.0 {
                pen.arc(c, (v[0], v[1]), from, sweep);
            }
        }
        'Z' => pen.push(OdpSeg::Close),
        'F' => pen.fill = false,
        'S' => pen.stroke = false,
        _ => pen.end(),
    }
}

/// The outline of a `draw:polygon`, `draw:polyline` (§10.3.4, §10.3.5: `draw:points`) or
/// `draw:path` (§10.3.7: `svg:d`, SVG 1.1 §8.3 without arcs) of `w` × `h` EMU.
pub(crate) fn drawn(e: &Element, w: i64, h: i64) -> Option<Vec<OdpPath>> {
    let view = <[f64; 4]>::try_from(numbers(e.attr(SVG, "viewBox")))
        .ok()
        .filter(|v| v[2] > 0.0 && v[3] > 0.0)?;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let place = |x: f64, y: f64| {
        (
            ((x - view[0]) * w as f64 / view[2]).round() as i64,
            ((y - view[1]) * h as f64 / view[3]).round() as i64,
        )
    };
    let mut segs = Vec::new();
    if e.name == "path" {
        segs = svg_path(e.attr(SVG, "d")?, &place)?;
    } else {
        let p = numbers(e.attr(DRAW, "points"));
        for (i, c) in p.chunks_exact(2).enumerate() {
            let (x, y) = place(c[0], c[1]);
            segs.push(if i == 0 {
                OdpSeg::Move(x, y)
            } else {
                OdpSeg::Line(x, y)
            });
        }
        if e.name == "polygon" {
            segs.push(OdpSeg::Close);
        }
    }
    let fill = segs.contains(&OdpSeg::Close);
    (segs.len() > 1).then(|| {
        vec![OdpPath {
            fill,
            stroke: true,
            segs,
        }]
    })
}

fn svg_path(d: &str, place: &dyn Fn(f64, f64) -> (i64, i64)) -> Option<Vec<OdpSeg>> {
    // Numbers may stand together: `10-5`, `.5.5`.
    let mut t: Vec<Result<char, f64>> = Vec::new();
    let c: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let from = i;
        if c[i].is_whitespace() || c[i] == ',' {
            i += 1;
        } else if c[i].is_ascii_alphabetic() {
            t.push(Ok(c[i]));
            i += 1;
        } else {
            i += usize::from(matches!(c[i], '-' | '+'));
            let mut dot = false;
            while let Some(ch) = c.get(i) {
                if ch.is_ascii_digit() || (*ch == '.' && !dot) {
                    dot |= *ch == '.';
                    i += 1;
                } else if matches!(ch, 'e' | 'E')
                    && c.get(i + 1)
                        .is_some_and(|n| n.is_ascii_digit() || matches!(n, '-' | '+'))
                {
                    i += 2;
                } else {
                    break;
                }
            }
            t.push(Err(c[from..i].iter().collect::<String>().parse().ok()?));
        }
        if t.len() > MAX_SEGS * 6 {
            return None;
        }
    }
    let mut out = Vec::new();
    let (mut at, mut start, mut handle) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0));
    let mut before = ' ';
    let mut i = 0;
    while i < t.len() {
        let cmd = match t[i] {
            Ok(c) => {
                i += 1;
                c
            }
            // More numbers repeat the command; after a move they are lines.
            Err(_) => match before {
                'M' => 'L',
                'm' => 'l',
                'z' | 'Z' | ' ' => return None,
                c => c,
            },
        };
        let up = cmd.to_ascii_uppercase();
        let n = match up {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'Z' => 0,
            _ => return None,
        };
        let mut v = [0.0; 6];
        for slot in v.iter_mut().take(n) {
            *slot = (*t.get(i)?).err()?;
            i += 1;
        }
        let o = if cmd.is_ascii_lowercase() {
            at
        } else {
            (0.0, 0.0)
        };
        let p = |k: usize| (v[k] + o.0, v[k + 1] + o.1);
        // The handle of a smooth curve mirrors the last one of its own kind.
        let mirrored = |kinds: &str| {
            if kinds.contains(before.to_ascii_uppercase()) {
                (2.0 * at.0 - handle.0, 2.0 * at.1 - handle.1)
            } else {
                at
            }
        };
        let (end, first, second) = match up {
            'H' => ((v[0] + o.0, at.1), None, None),
            'V' => ((at.0, v[0] + o.1), None, None),
            'C' => (p(4), Some(p(0)), Some(p(2))),
            'S' => (p(2), Some(mirrored("CS")), Some(p(0))),
            'Q' => (p(2), Some(p(0)), None),
            'T' => (p(0), Some(mirrored("QT")), None),
            'Z' => (start, None, None),
            _ => (p(0), None, None),
        };
        let (x, y) = place(end.0, end.1);
        out.push(match (up, first, second) {
            ('M', ..) => {
                start = end;
                OdpSeg::Move(x, y)
            }
            ('Z', ..) => OdpSeg::Close,
            (_, Some(a), Some(b)) => {
                let ((ax, ay), (bx, by)) = (place(a.0, a.1), place(b.0, b.1));
                OdpSeg::Cubic(ax, ay, bx, by, x, y)
            }
            (_, Some(a), None) => {
                let (ax, ay) = place(a.0, a.1);
                OdpSeg::Quad(ax, ay, x, y)
            }
            _ => OdpSeg::Line(x, y),
        });
        handle = second.or(first).unwrap_or(end);
        at = end;
        before = cmd;
    }
    Some(out)
}

/// Whether the outline is just the box of a shape of `w` × `h`.
pub(crate) fn is_box(p: &[OdpPath], w: i64, h: i64) -> bool {
    let corners = [
        OdpSeg::Move(0, 0),
        OdpSeg::Line(w, 0),
        OdpSeg::Line(w, h),
        OdpSeg::Line(0, h),
        OdpSeg::Close,
    ];
    matches!(p, [one] if one.fill && one.stroke && one.segs == corners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn read(attrs: &str, equations: &[&str], w: i64, h: i64) -> Option<Vec<OdpPath>> {
        let mut eq = String::new();
        for (i, f) in equations.iter().enumerate() {
            let _ = write!(
                eq,
                r#"<draw:equation draw:name="f{i}" draw:formula="{f}"/>"#
            );
        }
        let xml = format!(
            r#"<draw:enhanced-geometry xmlns:draw="{DRAW}" xmlns:svg="{SVG}" {attrs}>{eq}</draw:enhanced-geometry>"#
        );
        outline(&crate::dom::parse(xml.as_bytes(), "t").unwrap(), w, h).map(|o| o.0)
    }

    #[test]
    fn the_text_has_its_own_place_in_the_outline() {
        // As the reference writes a triangle.
        let of = |areas: &str| {
            let xml = format!(
                r#"<draw:enhanced-geometry xmlns:draw="{DRAW}" xmlns:svg="{SVG}" svg:viewBox="0 0 21600 21600" draw:enhanced-path="M 0 21600 L 10800 0 21600 21600 Z N" draw:text-areas="{areas}"><draw:equation draw:name="f0" draw:formula="bottom / 2"/></draw:enhanced-geometry>"#
            );
            let geo = crate::dom::parse(xml.as_bytes(), "t").unwrap();
            outline(&geo, 2000, 1000).unwrap().1
        };
        assert_eq!(of("5400 ?f0 16200 21600"), Some([500, 500, 1500, 1000]));
        // The whole box, nothing, and what cannot be read.
        assert_eq!(of("0 0 21600 21600"), None);
        assert_eq!(of("16200 0 5400 21600"), None);
        assert_eq!(of("1 2"), None);
    }

    #[test]
    fn formulas_and_modifiers_give_points() {
        // A triangle whose tip stands at a quarter: `if` takes the second value above 0.
        let p = read(
            r#"svg:viewBox="0 0 100 100" draw:modifiers="25" draw:enhanced-path="M ?f1 0 L right bottom Z N""#,
            &["$0 * 2", "if(?f0 - 40, ?f0 / 2, 0 - 1)"],
            1000,
            2000,
        );
        assert_eq!(p, None, "names are for formulas only");
        let p = read(
            r#"svg:viewBox="0 0 100 100" draw:modifiers="25" draw:enhanced-path="M ?f1 0 L 100 100 0 100 ZN""#,
            &["$0 * 2", "if(?f0 - 40, ?f0 / 2, 0 - 1)"],
            1000,
            2000,
        )
        .unwrap();
        assert_eq!(
            p[0].segs,
            [
                OdpSeg::Move(250, 0),
                OdpSeg::Line(1000, 2000),
                OdpSeg::Line(0, 2000),
                OdpSeg::Close
            ]
        );
    }

    #[test]
    fn circles_of_references_and_bad_formulas_end() {
        let path = r#"draw:enhanced-path="M ?f0 0 L 1 1 N""#;
        assert_eq!(read(path, &["?f1 + 1", "?f0 + 1"], 10, 10), None);
        assert_eq!(read(path, &["1 +"], 10, 10), None);
        assert_eq!(read(path, &["nothing(1)"], 10, 10), None);
        let deep = format!("{}1{}", "(".repeat(2000), ")".repeat(2000));
        assert_eq!(read(path, &[&deep], 10, 10), None);
    }

    #[test]
    fn the_corners_of_a_long_shape_stay_round() {
        // §19.194: 25 of 100 at the ends of a shape twice as wide as high.
        let p = read(
            r#"svg:viewBox="0 0 100 100" draw:path-stretchpoint-x="50" draw:path-stretchpoint-y="50" draw:enhanced-path="M 25 0 X 0 25 L 0 100 100 100 100 25 Y 75 0 Z N""#,
            &[],
            2000,
            1000,
        )
        .unwrap();
        let s = &p[0].segs;
        assert_eq!(s[0], OdpSeg::Move(250, 0));
        assert!(
            matches!(s[1], OdpSeg::Cubic(_, 0, 0, _, 0, 250)),
            "{:?}",
            s[1]
        );
        assert_eq!(s[3], OdpSeg::Line(2000, 1000));
        assert!(
            matches!(s[5], OdpSeg::Cubic(2000, _, _, 0, 1750, 0)),
            "{:?}",
            s[5]
        );
    }

    #[test]
    fn a_stretch_point_at_the_edge_does_nothing() {
        // As the reference writes it: a shape twice as wide as high fills its box.
        let p = read(
            r#"svg:viewBox="0 0 21600 21600" draw:path-stretchpoint-x="21600" draw:path-stretchpoint-y="21600" draw:enhanced-path="M 0 21600 L 10800 0 21600 21600 Z N""#,
            &[],
            2000,
            1000,
        )
        .unwrap();
        assert_eq!(
            p[0].segs[..3],
            [
                OdpSeg::Move(0, 1000),
                OdpSeg::Line(1000, 0),
                OdpSeg::Line(2000, 1000),
            ]
        );
    }

    #[test]
    fn arcs_go_their_way_round_the_box() {
        let arc = |cmd: &str| {
            let p = read(
                &format!(
                    r#"svg:viewBox="0 0 100 100" draw:enhanced-path="M 0 50 {cmd} 0 0 100 100 0 50 50 0 N""#
                ),
                &[],
                100,
                100,
            );
            p.unwrap().remove(0).segs
        };
        // From the left to the top: a quarter clockwise, three the other way.
        let count = |s: &[OdpSeg]| s.iter().filter(|s| matches!(s, OdpSeg::Cubic(..))).count();
        assert_eq!((count(&arc("W")), count(&arc("A"))), (1, 3));
        for a in [arc("W"), arc("A")] {
            assert!(matches!(a.last(), Some(OdpSeg::Cubic(.., 50, 0))));
        }
        // The box without a size stands for the direction not taken.
        let p = read(
            r#"svg:viewBox="0 0 100 100" draw:enhanced-path="M 0 50 A 5 5 5 5 0 0 1 1 L 100 50 N""#,
            &[],
            100,
            100,
        )
        .unwrap();
        assert_eq!(p[0].segs.len(), 2);
    }

    #[test]
    fn drawn_paths_and_polygons() {
        let read = |name: &str, attrs: &str| {
            let xml = format!(
                r#"<draw:{name} xmlns:draw="{DRAW}" xmlns:svg="{SVG}" svg:viewBox="0 0 10 10" {attrs}/>"#
            );
            drawn(&crate::dom::parse(xml.as_bytes(), "t").unwrap(), 100, 200)
        };
        let p = read("polygon", r#"draw:points="0,0 10,0 5,10""#).unwrap();
        assert!(p[0].fill);
        assert_eq!(p[0].segs[2], OdpSeg::Line(50, 200));
        assert!(!read("polyline", r#"draw:points="0,0 10,0""#).unwrap()[0].fill);
        // Relative commands, a repeated one and a smooth curve.
        let p = read("path", r#"svg:d="m1 1 2-1h1c0 1 1 1 1 2s1 1 1 2z""#).unwrap();
        assert_eq!(
            p[0].segs,
            [
                OdpSeg::Move(10, 20),
                OdpSeg::Line(30, 0),
                OdpSeg::Line(40, 0),
                OdpSeg::Cubic(40, 20, 50, 20, 50, 40),
                OdpSeg::Cubic(50, 60, 60, 60, 60, 80),
                OdpSeg::Close
            ]
        );
        assert_eq!(read("path", r#"svg:d="M0 0A1 1 0 0 0 5 5""#), None);
    }

    #[test]
    fn a_box_is_known() {
        let d = r#"draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N""#;
        assert!(is_box(&read(d, &[], 300, 200).unwrap(), 300, 200));
    }
}
