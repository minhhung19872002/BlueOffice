//! JPEG 2000 writer (ITU-T T.800 / ISO/IEC 15444-1), written from the recommendation: lossless,
//! with the reversible 5/3 wavelet and colour transform, one tile, one quality layer and
//! 64 × 64 code-blocks, in a JP2 file (Annex I). Reading is the business of others.
use std::sync::atomic::{AtomicUsize, Ordering};

/// Probability states (Table C.2): Qe, next after MPS, next after LPS, switch.
#[rustfmt::skip]
const STATES: [(u16, u8, u8, bool); 47] = [
    (0x5601, 1, 1, true), (0x3401, 2, 6, false), (0x1801, 3, 9, false),
    (0x0AC1, 4, 12, false), (0x0521, 5, 29, false), (0x0221, 38, 33, false),
    (0x5601, 7, 6, true), (0x5401, 8, 14, false), (0x4801, 9, 14, false),
    (0x3801, 10, 14, false), (0x3001, 11, 17, false), (0x2401, 12, 18, false),
    (0x1C01, 13, 20, false), (0x1601, 29, 21, false), (0x5601, 15, 14, true),
    (0x5401, 16, 14, false), (0x5101, 17, 15, false), (0x4801, 18, 16, false),
    (0x3801, 19, 17, false), (0x3401, 20, 18, false), (0x3001, 21, 19, false),
    (0x2801, 22, 19, false), (0x2401, 23, 20, false), (0x2201, 24, 21, false),
    (0x1C01, 25, 22, false), (0x1801, 26, 23, false), (0x1601, 27, 24, false),
    (0x1401, 28, 25, false), (0x1201, 29, 26, false), (0x1101, 30, 27, false),
    (0x0AC1, 31, 28, false), (0x09C1, 32, 29, false), (0x08A1, 33, 30, false),
    (0x0521, 34, 31, false), (0x0441, 35, 32, false), (0x02A1, 36, 33, false),
    (0x0221, 37, 34, false), (0x0141, 38, 35, false), (0x0111, 39, 36, false),
    (0x0085, 40, 37, false), (0x0049, 41, 38, false), (0x0025, 42, 39, false),
    (0x0015, 43, 40, false), (0x0009, 44, 41, false), (0x0005, 45, 42, false),
    (0x0001, 45, 43, false), (0x5601, 46, 46, false),
];

/// Contexts of the run-length and the uniform decisions (Table D.7).
const RUN: usize = 17;
const EVEN: usize = 18;
/// Side of a code-block and its power of two.
const BLOCK: usize = 64;
const GUARD: u8 = 3;
/// Largest side written.
const MOST: u32 = 16_384;

/// The arithmetic coder (Annex C.2).
struct Mq {
    a: u32,
    c: u32,
    ct: u32,
    /// The first byte is a place holder.
    out: Vec<u8>,
    ctx: [(u8, bool); 19],
}

impl Mq {
    fn new() -> Self {
        let mut ctx = [(0, false); 19];
        ctx[0].0 = 4;
        ctx[RUN].0 = 3;
        ctx[EVEN].0 = 46;
        Self {
            a: 0x8000,
            c: 0,
            ct: 12,
            out: vec![0],
            ctx,
        }
    }

    fn code(&mut self, cx: usize, bit: bool) {
        let (state, mps) = self.ctx[cx];
        let (qe, nmps, nlps, switch) = STATES[state as usize];
        let qe = u32::from(qe);
        self.a -= qe;
        if bit == mps {
            if self.a & 0x8000 != 0 {
                self.c += qe;
                return;
            }
            if self.a < qe {
                self.a = qe;
            } else {
                self.c += qe;
            }
            self.ctx[cx].0 = nmps;
        } else {
            if self.a < qe {
                self.c += qe;
            } else {
                self.a = qe;
            }
            self.ctx[cx] = (nlps, mps != switch);
        }
        while self.a & 0x8000 == 0 {
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.ct == 0 {
                self.byte_out();
            }
        }
    }

    fn byte_out(&mut self) {
        let last = self.out.len() - 1;
        if self.out[last] != 0xFF && self.c >= 0x800_0000 {
            self.out[last] += 1;
            if self.out[last] == 0xFF {
                self.c &= 0x7FF_FFFF;
            }
        }
        // After FF only seven bits follow, so that no marker appears in the data.
        if self.out[last] == 0xFF {
            self.out.push((self.c >> 20) as u8);
            self.c &= 0xF_FFFF;
            self.ct = 7;
        } else {
            self.out.push((self.c >> 19) as u8);
            self.c &= 0x7_FFFF;
            self.ct = 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        let top = self.c + self.a;
        self.c |= 0xFFFF;
        if self.c >= top {
            self.c -= 0x8000;
        }
        for _ in 0..2 {
            self.c <<= self.ct;
            self.byte_out();
        }
        if self.out.last() == Some(&0xFF) {
            self.out.pop();
        }
        self.out.remove(0);
        self.out
    }
}

/// Which way a sub-band is filtered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    Ll,
    Hl,
    Lh,
    Hh,
}

/// A coded block: bit-planes with something in them, passes, bytes.
#[derive(Clone, Default)]
struct Coded {
    planes: u8,
    passes: u32,
    data: Vec<u8>,
}

const SIG: u8 = 1;
const NEG: u8 = 2;
/// Coded in this bit-plane already; refined before.
const SEEN: u8 = 4;
const REFINED: u8 = 8;

/// Coefficients of a block with a border of one, for the neighbours' states.
struct Bits<'a> {
    w: usize,
    h: usize,
    mag: &'a [u32],
    flag: Vec<u8>,
    band: Band,
    mq: Mq,
}

impl Bits<'_> {
    fn at(&self, x: usize, y: usize) -> usize {
        (y + 1) * (self.w + 2) + x + 1
    }

    /// Significant neighbours: horizontal, vertical, diagonal.
    fn around(&self, i: usize) -> (u8, u8, u8) {
        let s = self.w + 2;
        let on = |k: usize| self.flag[k] & SIG;
        (
            on(i - 1) + on(i + 1),
            on(i - s) + on(i + s),
            on(i - s - 1) + on(i - s + 1) + on(i + s - 1) + on(i + s + 1),
        )
    }

    /// Context of a significance decision (Table D.1).
    fn zero_ctx(&self, i: usize) -> usize {
        let (mut h, mut v, d) = self.around(i);
        if self.band == Band::Hh {
            let hv = h + v;
            return match (d, hv) {
                (3.., _) => 8,
                (2, 1..) => 7,
                (2, 0) => 6,
                (1, 2..) => 5,
                (1, 1) => 4,
                (1, 0) => 3,
                (0, 2..) => 2,
                (0, 1) => 1,
                (0, 0) => 0,
            };
        }
        if self.band == Band::Hl {
            std::mem::swap(&mut h, &mut v);
        }
        match (h, v, d) {
            (2.., _, _) => 8,
            (1, 1.., _) => 7,
            (1, 0, 1..) => 6,
            (1, 0, 0) => 5,
            (0, 2.., _) => 4,
            (0, 1, _) => 3,
            (0, 0, 2..) => 2,
            (0, 0, 1) => 1,
            (0, 0, 0) => 0,
        }
    }

    /// Code the sign of a coefficient that became significant (Table D.3).
    fn sign(&mut self, i: usize) {
        let s = self.w + 2;
        let one = |k: usize| match self.flag[k] & (SIG | NEG) {
            SIG => 1i32,
            0 | NEG => 0,
            _ => -1,
        };
        let h = (one(i - 1) + one(i + 1)).signum();
        let v = (one(i - s) + one(i + s)).signum();
        let (cx, flip) = match (h, v) {
            (1, 1) => (13, false),
            (1, 0) => (12, false),
            (1, _) => (11, false),
            (0, 1) => (10, false),
            (0, 0) => (9, false),
            (0, _) => (10, true),
            (_, 1) => (11, true),
            (_, 0) => (12, true),
            _ => (13, true),
        };
        let neg = self.flag[i] & NEG != 0;
        self.mq.code(cx, neg != flip);
        self.flag[i] |= SIG;
    }

    fn bit(&self, x: usize, y: usize, plane: u32) -> bool {
        self.mag[y * self.w + x] >> plane & 1 != 0
    }

    /// Every coefficient in the order of the stripes (D.1).
    fn scan(&mut self, mut f: impl FnMut(&mut Self, usize, usize, usize)) {
        for top in (0..self.h).step_by(4) {
            for x in 0..self.w {
                for y in top..(top + 4).min(self.h) {
                    let i = self.at(x, y);
                    f(self, x, y, i);
                }
            }
        }
    }

    /// Significance propagation (D.3.1).
    fn propagate(&mut self, plane: u32) {
        self.scan(|b, x, y, i| {
            if b.flag[i] & SIG != 0 {
                return;
            }
            let cx = b.zero_ctx(i);
            if cx == 0 {
                return;
            }
            let bit = b.bit(x, y, plane);
            b.mq.code(cx, bit);
            b.flag[i] |= SEEN;
            if bit {
                b.sign(i);
            }
        });
    }

    /// Magnitude refinement (D.3.3).
    fn refine(&mut self, plane: u32) {
        self.scan(|b, x, y, i| {
            if b.flag[i] & (SIG | SEEN) != SIG {
                return;
            }
            let cx = if b.flag[i] & REFINED != 0 {
                16
            } else if b.around(i) == (0, 0, 0) {
                14
            } else {
                15
            };
            let bit = b.bit(x, y, plane);
            b.mq.code(cx, bit);
            b.flag[i] |= REFINED;
        });
    }

    /// Cleanup (D.3.4), with whole columns of a stripe told at once.
    fn clean(&mut self, plane: u32) {
        for top in (0..self.h).step_by(4) {
            for x in 0..self.w {
                let mut y = top;
                let quiet = top + 4 <= self.h
                    && (top..top + 4).all(|y| {
                        let i = self.at(x, y);
                        self.flag[i] & (SIG | SEEN) == 0 && self.zero_ctx(i) == 0
                    });
                if quiet {
                    let first = (0..4).find(|k| self.bit(x, top + k, plane));
                    self.mq.code(RUN, first.is_some());
                    let Some(k) = first else { continue };
                    self.mq.code(EVEN, k & 2 != 0);
                    self.mq.code(EVEN, k & 1 != 0);
                    let i = self.at(x, top + k);
                    self.sign(i);
                    y = top + k + 1;
                }
                for y in y..(top + 4).min(self.h) {
                    let i = self.at(x, y);
                    if self.flag[i] & (SIG | SEEN) == 0 {
                        let cx = self.zero_ctx(i);
                        let bit = self.bit(x, y, plane);
                        self.mq.code(cx, bit);
                        if bit {
                            self.sign(i);
                        }
                    }
                }
            }
        }
        for f in &mut self.flag {
            *f &= !SEEN;
        }
    }
}

/// Code a block of `w` × `h` coefficients (Annex D).
fn code_block(v: &[i32], w: usize, h: usize, band: Band) -> Coded {
    let mag: Vec<u32> = v.iter().map(|c| c.unsigned_abs()).collect();
    let planes = 32 - mag.iter().fold(0, |a, b| a | b).leading_zeros();
    if planes == 0 {
        return Coded::default();
    }
    let mut b = Bits {
        w,
        h,
        mag: &mag,
        flag: vec![0; (w + 2) * (h + 2)],
        band,
        mq: Mq::new(),
    };
    for y in 0..h {
        for x in 0..w {
            if v[y * w + x] < 0 {
                let i = b.at(x, y);
                b.flag[i] = NEG;
            }
        }
    }
    for plane in (0..planes).rev() {
        if plane + 1 < planes {
            b.propagate(plane);
            b.refine(plane);
        }
        b.clean(plane);
    }
    Coded {
        planes: planes as u8,
        passes: 3 * planes - 2,
        data: b.mq.finish(),
    }
}

/// One line of the reversible 5/3 filter (F.4.8.1), low half first.
fn lift(line: &mut [i32], tmp: &mut Vec<i32>) {
    let n = line.len();
    if n < 2 {
        return;
    }
    // The signal goes on as in a mirror at both ends.
    let mirror = |i: usize| if i < n { i } else { 2 * (n - 1) - i };
    for i in (1..n).step_by(2) {
        line[i] -= (line[i - 1] + line[mirror(i + 1)]) >> 1;
    }
    for i in (0..n).step_by(2) {
        let before = line[if i == 0 { 1 } else { i - 1 }];
        line[i] += (before + line[mirror(i + 1)] + 2) >> 2;
    }
    tmp.clear();
    tmp.extend(line.iter().step_by(2));
    tmp.extend(line.iter().skip(1).step_by(2));
    line.copy_from_slice(tmp);
}

/// `levels` of the wavelet transform in place; rows are `stride` long.
fn wavelet(v: &mut [i32], stride: usize, (w, h): (usize, usize), levels: u32) {
    let (mut w, mut h) = (w, h);
    let mut tmp = Vec::new();
    for _ in 0..levels {
        // Columns first (F.4.2), sixteen at a time to stay in the cache.
        let mut cols = vec![0; 16 * h];
        for x0 in (0..w).step_by(16) {
            let n = (w - x0).min(16);
            for y in 0..h {
                for k in 0..n {
                    cols[k * h + y] = v[y * stride + x0 + k];
                }
            }
            for k in 0..n {
                lift(&mut cols[k * h..(k + 1) * h], &mut tmp);
            }
            for y in 0..h {
                for k in 0..n {
                    v[y * stride + x0 + k] = cols[k * h + y];
                }
            }
        }
        for y in 0..h {
            lift(&mut v[y * stride..y * stride + w], &mut tmp);
        }
        w = w.div_ceil(2);
        h = h.div_ceil(2);
    }
}

/// Bits of a packet header (B.10.1): a byte after FF starts with a zero bit.
#[derive(Default)]
struct HeadBits {
    out: Vec<u8>,
    cur: u8,
    used: u8,
}

impl HeadBits {
    fn put(&mut self, bit: bool) {
        let room = if self.out.last() == Some(&0xFF) { 7 } else { 8 };
        self.cur = self.cur << 1 | u8::from(bit);
        self.used += 1;
        if self.used == room {
            self.out.push(self.cur);
            (self.cur, self.used) = (0, 0);
        }
    }

    fn number(&mut self, v: u32, bits: u32) {
        for k in (0..bits).rev() {
            self.put(v >> k & 1 != 0);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        while self.used > 0 {
            self.put(false);
        }
        if self.out.last() == Some(&0xFF) {
            self.out.push(0);
        }
        self.out
    }
}

/// A tag tree (B.10.2): level by level, each a grid of the least values below.
struct Tree {
    levels: Vec<(usize, Vec<Node>)>,
}

#[derive(Clone, Copy)]
struct Node {
    value: u32,
    low: u32,
    known: bool,
}

impl Tree {
    fn new(w: usize, h: usize, leaves: &[u32]) -> Self {
        let node = |value| Node {
            value,
            low: 0,
            known: false,
        };
        let mut levels = vec![(w, leaves.iter().map(|v| node(*v)).collect::<Vec<_>>())];
        let (mut w, mut h) = (w, h);
        while w * h > 1 {
            let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
            let mut up = vec![node(u32::MAX); nw * nh];
            if let Some((_, below)) = levels.last() {
                for (k, n) in below.iter().enumerate() {
                    let u = &mut up[k / w / 2 * nw + k % w / 2];
                    u.value = u.value.min(n.value);
                }
            }
            levels.push((nw, up));
            (w, h) = (nw, nh);
        }
        Self { levels }
    }

    /// Tell whether the leaf's value is below `limit`, and which it is if so.
    fn tell(&mut self, x: usize, y: usize, limit: u32, out: &mut HeadBits) {
        let mut low = 0;
        for (k, (w, nodes)) in self.levels.iter_mut().enumerate().rev() {
            let n = &mut nodes[(y >> k) * *w + (x >> k)];
            low = low.max(n.low);
            while low < limit {
                if low >= n.value {
                    if !n.known {
                        out.put(true);
                        n.known = true;
                    }
                    break;
                }
                out.put(false);
                low += 1;
            }
            n.low = low;
        }
    }
}

/// Code words of the number of passes (Table B.4).
fn put_passes(n: u32, out: &mut HeadBits) {
    match n {
        1 => out.number(0, 1),
        2 => out.number(0b10, 2),
        3..=5 => out.number(0b1100 | (n - 3), 4),
        6..=36 => out.number(0b1111 << 5 | (n - 6), 9),
        _ => out.number(0b1_1111_1111 << 7 | (n - 37), 16),
    }
}

/// A sub-band of a component in the transformed picture.
struct Sub {
    band: Band,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// The sub-bands by resolution, lowest first.
fn subbands(w: usize, h: usize, levels: u32) -> Vec<Vec<Sub>> {
    let size = |v: usize, l: u32| v.div_ceil(1 << l);
    let mut out = vec![vec![Sub {
        band: Band::Ll,
        x: 0,
        y: 0,
        w: size(w, levels),
        h: size(h, levels),
    }]];
    for l in (1..=levels).rev() {
        let (lw, lh) = (size(w, l), size(h, l));
        let (hw, hh) = (size(w, l - 1) - lw, size(h, l - 1) - lh);
        let sub = |band, x, y, w, h| Sub { band, x, y, w, h };
        out.push(vec![
            sub(Band::Hl, lw, 0, hw, lh),
            sub(Band::Lh, 0, lh, lw, hh),
            sub(Band::Hh, lw, lh, hw, hh),
        ]);
    }
    out
}

fn gain(b: Band) -> u8 {
    match b {
        Band::Ll => 0,
        Band::Hl | Band::Lh => 1,
        Band::Hh => 2,
    }
}

/// Header and bodies of a packet: the blocks of one resolution of one component (B.9, B.10).
fn packet(bands: &[(&Sub, &[Coded])], out: &mut Vec<u8>) {
    let mut head = HeadBits::default();
    head.put(true);
    for (s, blocks) in bands {
        if blocks.is_empty() {
            continue;
        }
        let (bw, bh) = (s.w.div_ceil(BLOCK), s.h.div_ceil(BLOCK));
        // Exponent as in the QCD marker; planes the block can have (E-2).
        let most = GUARD + 8 + gain(s.band) - 1;
        let absent: Vec<u32> = blocks.iter().map(|b| u32::from(b.passes == 0)).collect();
        let empty: Vec<u32> = blocks
            .iter()
            .map(|b| u32::from(most.saturating_sub(b.planes)))
            .collect();
        let mut inside = Tree::new(bw, bh, &absent);
        let mut zeros = Tree::new(bw, bh, &empty);
        for (k, b) in blocks.iter().enumerate() {
            let (x, y) = (k % bw, k / bw);
            inside.tell(x, y, 1, &mut head);
            if b.passes == 0 {
                continue;
            }
            zeros.tell(x, y, empty[k] + 1, &mut head);
            put_passes(b.passes, &mut head);
            // Length in Lblock + log2(passes) bits; Lblock starts at three (B.10.7).
            let n = b.data.len() as u32;
            let extra = b.passes.ilog2();
            let need = 32 - n.leading_zeros();
            let mut lblock = 3;
            while lblock + extra < need {
                head.put(true);
                lblock += 1;
            }
            head.put(false);
            head.number(n, lblock + extra);
        }
    }
    out.extend(head.finish());
    for (_, blocks) in bands {
        for b in *blocks {
            out.extend(&b.data);
        }
    }
}

/// Write straight RGBA pixels (transparency falls on white) as a lossless JP2 file; a picture
/// without colour gets one component. `None` for sizes that do not fit.
#[must_use]
pub fn encode_jp2(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if width == 0 || height == 0 || width > MOST || height > MOST || rgba.len() != w * h * 4 {
        return None;
    }
    let over = |c: u8, a: u8| {
        let (c, a) = (i32::from(c), i32::from(a));
        (c * a + 255 * (255 - a) + 127) / 255
    };
    let grey = rgba.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]);
    let mut comps: Vec<Vec<i32>> = vec![Vec::with_capacity(w * h); if grey { 1 } else { 3 }];
    for p in rgba.chunks_exact(4) {
        let c = [over(p[0], p[3]), over(p[1], p[3]), over(p[2], p[3])];
        if grey {
            comps[0].push(c[0] - 128);
        } else {
            // Reversible colour transform after the level shift (G.1.2, G.2.1).
            let [r, g, b] = c.map(|v| v - 128);
            comps[0].push((r + 2 * g + b) >> 2);
            comps[1].push(b - g);
            comps[2].push(r - g);
        }
    }
    let levels = width.min(height).ilog2().min(5);
    let subs = subbands(w, h, levels);
    // Every block of every component, coded on all the processor's threads.
    let mut tasks: Vec<(usize, Band, [usize; 4])> = Vec::new();
    for c in 0..comps.len() {
        for s in subs.iter().flatten() {
            for y in (0..s.h).step_by(BLOCK) {
                for x in (0..s.w).step_by(BLOCK) {
                    let (bw, bh) = ((s.w - x).min(BLOCK), (s.h - y).min(BLOCK));
                    tasks.push((c, s.band, [s.x + x, s.y + y, bw, bh]));
                }
            }
        }
    }
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|sc| {
        for c in &mut comps {
            sc.spawn(|| wavelet(c, w, (w, h), levels));
        }
    });
    let next = AtomicUsize::new(0);
    let mut coded = vec![Coded::default(); tasks.len()];
    let parts: Vec<Vec<(usize, Coded)>> = std::thread::scope(|sc| {
        let runs: Vec<_> = (0..threads.min(tasks.len()))
            .map(|_| {
                sc.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some((c, band, [x, y, bw, bh])) = tasks.get(k).copied() else {
                            return out;
                        };
                        let mut v = Vec::with_capacity(bw * bh);
                        for row in y..y + bh {
                            v.extend(&comps[c][row * w + x..row * w + x + bw]);
                        }
                        out.push((k, code_block(&v, bw, bh, band)));
                    }
                })
            })
            .collect();
        runs.into_iter().filter_map(|r| r.join().ok()).collect()
    });
    for (k, c) in parts.into_iter().flatten() {
        coded[k] = c;
    }
    // One packet per resolution and component (LRCP, B.12.1.1).
    let n_blocks = |s: &Sub| s.w.div_ceil(BLOCK) * s.h.div_ceil(BLOCK);
    let per_comp: usize = subs.iter().flatten().map(n_blocks).sum();
    let mut body = Vec::new();
    let mut before = 0;
    for bands in &subs {
        let here: usize = bands.iter().map(n_blocks).sum();
        for c in 0..comps.len() {
            let mut at = c * per_comp + before;
            let mut list = Vec::new();
            for s in bands {
                list.push((s, &coded[at..at + n_blocks(s)]));
                at += n_blocks(s);
            }
            packet(&list, &mut body);
        }
        before += here;
    }
    let stream = codestream((width, height), comps.len() as u16, levels as u8, &body);
    Some(file((width, height), comps.len() as u16, &stream))
}

/// The markers around the packets (Annex A).
fn codestream((w, h): (u32, u32), comps: u16, levels: u8, body: &[u8]) -> Vec<u8> {
    let mut o = vec![0xFF, 0x4F, 0xFF, 0x51];
    let n16 = |o: &mut Vec<u8>, v: u16| o.extend(v.to_be_bytes());
    let n32 = |o: &mut Vec<u8>, v: u32| o.extend(v.to_be_bytes());
    // SIZ: one tile as large as the picture, eight unsigned bits a component.
    n16(&mut o, 38 + 3 * comps);
    n16(&mut o, 0);
    for v in [w, h, 0, 0, w, h, 0, 0] {
        n32(&mut o, v);
    }
    n16(&mut o, comps);
    for _ in 0..comps {
        o.extend([7, 1, 1]);
    }
    // COD: LRCP, one layer, colour transform, blocks of 2^6, 5/3 filter.
    o.extend([0xFF, 0x52, 0, 12, 0, 0, 0, 1, u8::from(comps == 3)]);
    o.extend([levels, 4, 4, 0, 1]);
    // QCD: no quantization, the exponent of each sub-band.
    o.extend([0xFF, 0x5C]);
    n16(&mut o, 4 + 3 * u16::from(levels));
    o.push(GUARD << 5);
    o.push(8 << 3);
    for _ in 0..levels {
        o.extend([9 << 3, 9 << 3, 10 << 3]);
    }
    // SOT and SOD of the only tile-part.
    o.extend([0xFF, 0x90, 0, 10, 0, 0]);
    n32(&mut o, body.len() as u32 + 14);
    o.extend([0, 1, 0xFF, 0x93]);
    o.extend(body);
    o.extend([0xFF, 0xD9]);
    o
}

/// The JP2 file around the codestream (Annex I).
fn file((w, h): (u32, u32), comps: u16, stream: &[u8]) -> Vec<u8> {
    fn part(o: &mut Vec<u8>, kind: &str, data: &[u8]) {
        o.extend((data.len() as u32 + 8).to_be_bytes());
        o.extend(kind.as_bytes());
        o.extend(data);
    }
    let mut head = Vec::new();
    let mut ihdr = Vec::new();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(comps.to_be_bytes());
    ihdr.extend([7, 7, 0, 0]);
    part(&mut head, "ihdr", &ihdr);
    // Enumerated colour space: 16 sRGB, 17 grey.
    let space = if comps == 3 { 16 } else { 17 };
    part(&mut head, "colr", &[1, 0, 0, 0, 0, 0, space]);
    let mut o = Vec::new();
    part(&mut o, "jP  ", &[0x0D, 0x0A, 0x87, 0x0A]);
    part(&mut o, "ftyp", b"jp2 \0\0\0\0jp2 ");
    part(&mut o, "jp2h", &head);
    part(&mut o, "jp2c", stream);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Undo [`lift`].
    fn unlift(line: &mut [i32]) {
        let n = line.len();
        if n < 2 {
            return;
        }
        let lows = n.div_ceil(2);
        let at = |i: usize| {
            if i.is_multiple_of(2) {
                i / 2
            } else {
                lows + i / 2
            }
        };
        let mut v: Vec<i32> = (0..n).map(|i| line[at(i)]).collect();
        let mirror = |i: usize| if i < n { i } else { 2 * (n - 1) - i };
        for i in (0..n).step_by(2) {
            v[i] -= (v[if i == 0 { 1 } else { i - 1 }] + v[mirror(i + 1)] + 2) >> 2;
        }
        for i in (1..n).step_by(2) {
            v[i] += (v[i - 1] + v[mirror(i + 1)]) >> 1;
        }
        line.copy_from_slice(&v);
    }

    #[test]
    fn the_filter_loses_nothing() {
        for n in 1..40 {
            let line: Vec<i32> = (0..n).map(|i| (i * i * 37 + i * 11) % 511 - 255).collect();
            let mut v = line.clone();
            lift(&mut v, &mut Vec::new());
            unlift(&mut v);
            assert_eq!(v, line);
        }
    }

    #[test]
    fn files_have_the_parts_a_reader_looks_for() {
        assert!(encode_jp2(&[0; 4], 2, 1).is_none());
        let grey = encode_jp2(&[90, 90, 90, 255].repeat(35), 7, 5).expect("grey");
        assert_eq!(&grey[4..8], b"jP  ");
        assert!(grey.windows(4).any(|w| w == b"jp2c"));
        assert_eq!(&grey[grey.len() - 2..], [0xFF, 0xD9]);
        let colour = encode_jp2(&[90, 91, 92, 0].repeat(35), 7, 5).expect("colour");
        assert_eq!(colour[colour.len() - 1], 0xD9);
    }
}
