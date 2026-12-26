//! Which paths of a push button's drawing are its picture, and which its ground and frame
//! (ISO 32000-1 §12.5.6.19: `/BG`, `/BC`, `/BS`), told apart by where they lie: ground and
//! frame run along the sides of the button's box, a picture has something inside it.
use crate::interp::{apply, mul, IDENTITY, M};
use crate::lexer::Op;
use lopdf::Object;

/// What an operator paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Paint {
    /// Nothing, or no path.
    Other,
    /// A path of the ground or the frame, or one that is only a clip.
    Side,
    /// A path or gradient of the picture.
    Art,
}

/// Follows the operators of a drawing with box `area` (left, bottom, right, top).
pub(super) struct Scan {
    area: [f32; 4],
    /// How far from a side the frame may lie.
    near: f32,
    state: (M, [f32; 4]),
    stack: Vec<(M, [f32; 4])>,
    /// Every point of the path so far is at a side.
    sides: bool,
    /// Bounds of the path (left, bottom, right, top), its last and first point.
    bounds: [f32; 4],
    at: (f32, f32),
    start: (f32, f32),
    clips: bool,
}

/// Bounds that hold no point.
const NONE: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
/// Deepest nesting of saved states followed.
const STATES: usize = 512;

impl Scan {
    pub fn new(area: [f32; 4], border: f32) -> Self {
        let area = [
            area[0].min(area[2]),
            area[1].min(area[3]),
            area[0].max(area[2]),
            area[1].max(area[3]),
        ];
        Self {
            area,
            // A bevel lies inside the border and is as wide.
            near: 2.0 * border.max(1.0) + 0.5,
            state: (IDENTITY, area),
            stack: Vec::new(),
            sides: true,
            bounds: NONE,
            at: (0.0, 0.0),
            start: (0.0, 0.0),
            clips: false,
        }
    }

    fn see(&mut self, (x, y): (f32, f32)) {
        let [l, b, r, t] = self.area;
        let n = self.near;
        let near = x <= l + n || x >= r - n || y <= b + n || y >= t - n;
        self.sides &= near;
        let q = self.bounds;
        self.bounds = [q[0].min(x), q[1].min(y), q[2].max(x), q[3].max(y)];
    }

    /// A straight side: its middle counts too, or a line across the box would be a frame.
    fn line(&mut self, to: (f32, f32)) {
        let from = self.at;
        for k in 1..4_u8 {
            let s = f32::from(k) / 4.0;
            self.see((from.0 + (to.0 - from.0) * s, from.1 + (to.1 - from.1) * s));
        }
        self.see(to);
        self.at = to;
    }

    /// The bounds of all in the picture are the box itself, or nearly.
    fn all(&self, q: [f32; 4]) -> bool {
        let (a, n) = (self.area, self.near);
        q[0] <= a[0] + n && q[1] <= a[1] + n && q[2] >= a[2] - n && q[3] >= a[3] - n
    }

    /// Take the next operator.
    pub fn step(&mut self, op: &Op) -> Paint {
        let mut v = [0.0_f32; 6];
        for (to, o) in v.iter_mut().zip(&op.args) {
            *to = Object::as_float(o).unwrap_or(0.0);
        }
        let m = self.state.0;
        let p = |i: usize| apply(m, v[i], v[i + 1]);
        match op.name.as_slice() {
            b"q" if self.stack.len() < STATES => self.stack.push(self.state),
            b"Q" => self.state = self.stack.pop().unwrap_or(self.state),
            b"cm" => self.state.0 = mul(v, m),
            b"m" => {
                self.at = p(0);
                self.start = self.at;
                self.see(self.at);
            }
            b"l" => self.line(p(0)),
            b"c" => {
                self.see(p(0));
                self.see(p(2));
                self.at = p(4);
                self.see(self.at);
            }
            b"v" | b"y" => {
                self.see(p(0));
                self.at = p(2);
                self.see(self.at);
            }
            b"h" => self.line(self.start),
            b"re" => {
                let [x, y, w, h, ..] = v;
                self.at = apply(m, x, y);
                self.start = self.at;
                for (a, b) in [(x + w, y), (x + w, y + h), (x, y + h), (x, y)] {
                    self.line(apply(m, a, b));
                }
            }
            b"W" | b"W*" => self.clips = true,
            b"n" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" => {
                let q = std::mem::replace(&mut self.bounds, NONE);
                let art = !std::mem::replace(&mut self.sides, true) && op.name != b"n";
                if std::mem::take(&mut self.clips) {
                    let c = self.state.1;
                    self.state.1 = [
                        c[0].max(q[0]),
                        c[1].max(q[1]),
                        c[2].min(q[2]),
                        c[3].min(q[3]),
                    ];
                }
                return if art { Paint::Art } else { Paint::Side };
            }
            b"sh" => {
                return if self.all(self.state.1) {
                    Paint::Side
                } else {
                    Paint::Art
                }
            }
            _ => {}
        }
        Paint::Other
    }
}
