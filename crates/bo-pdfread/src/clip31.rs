//! Clip Path of Edit Object: a picture, shape or form of the page shows only inside a frame
//! (ISO 32000-1 §8.5.4 clipping path operators). The clip is written right around the object's
//! own operators in the object's own space, so it moves, turns and is copied with it, and
//! nothing of the object is lost: taking the clip away shows all of it again.
use crate::interp::{apply, invert, M};
use crate::objects::{ObjectKind, PageObject};
use crate::PdfDocument;

/// Opens the clip this module writes (a comment, §7.2.4, is how it is known again).
const OPEN: &[u8] = b"q %BOClip\n";
const SHUT: &[u8] = b"h W n\n";
const END: &[u8] = b"\nQ";

/// The clip right around bytes `span` of `content`: the bytes with it, and its corners.
fn around(content: &[u8], span: (usize, usize)) -> Option<((usize, usize), [f32; 8])> {
    let before = content.get(..span.0)?;
    let path = before.strip_suffix(SHUT)?;
    if !content.get(span.1..)?.starts_with(END) {
        return None;
    }
    let from = path.len().saturating_sub(400);
    let at = from
        + path
            .get(from..)?
            .windows(OPEN.len())
            .rposition(|w| w == OPEN)?;
    let text = std::str::from_utf8(path.get(at + OPEN.len()..)?).ok()?;
    let mut n = [0.0; 8];
    let mut words = text.split_ascii_whitespace();
    for (i, v) in n.iter_mut().enumerate() {
        *v = words.next()?.parse().ok()?;
        if i % 2 == 1 && words.next()? != (if i == 1 { "m" } else { "l" }) {
            return None;
        }
    }
    words
        .next()
        .is_none()
        .then_some(((at, span.1 + END.len()), n))
}

/// Bytes inside every clip of this module around an object whose bytes with them are `span`.
fn inside(content: &[u8], span: (usize, usize)) -> (usize, usize) {
    let (mut a, mut b) = span;
    while let Some(own) = content.get(a..b) {
        let next = own
            .strip_prefix(OPEN)
            .and_then(|s| s.windows(SHUT.len()).position(|w| w == SHUT))
            .filter(|_| own.ends_with(END));
        let Some(n) = next else { break };
        a += OPEN.len() + n + SHUT.len();
        b -= END.len();
    }
    (a, b)
}

fn meet(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let r = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

/// Take the clips around `o` into it: its bytes and the box it shows in.
pub(crate) fn take_in(content: &[u8], o: &mut PageObject) {
    if o.kind == ObjectKind::Text {
        return;
    }
    while let Some((span, n)) = around(content, o.rec.span) {
        o.rec.span = span;
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in n.chunks_exact(2) {
            let (x, y) = apply(o.rec.ctm, p[0], p[1]);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        o.bbox = meet(o.bbox, b).unwrap_or(o.bbox);
    }
}

/// The operators of `own` in place of those of the object at `span`, inside its clips.
pub(crate) fn replaced(content: &[u8], span: (usize, usize), own: &[u8]) -> Vec<u8> {
    let (a, b) = inside(content, span);
    let mut out = content.get(span.0..a).unwrap_or(&[]).to_vec();
    out.extend_from_slice(own);
    out.extend_from_slice(content.get(b..span.1).unwrap_or(&[]));
    out
}

impl PdfDocument {
    /// Show objects `ids` of page `index` only inside `frame` (page points; one undo step).
    /// Text runs and objects the frame does not touch stay as they are. Returns the boxes the
    /// clipped ones show in.
    pub fn clip_objects(
        &mut self,
        index: usize,
        ids: &[usize],
        frame: [f32; 4],
    ) -> Result<Vec<[f32; 4]>, String> {
        self.begin("clip");
        let r = self.clip_inner(index, ids, frame);
        self.commit();
        r
    }

    fn clip_inner(
        &mut self,
        index: usize,
        ids: &[usize],
        frame: [f32; 4],
    ) -> Result<Vec<[f32; 4]>, String> {
        let objs = self.page_objects(index)?;
        let touched = |o: &PageObject| {
            (o.kind != ObjectKind::Text)
                .then(|| meet(o.bbox, frame))
                .flatten()
        };
        if !ids.iter().any(|&i| objs.get(i).and_then(touched).is_some()) {
            return Err("no object there".into());
        }
        let (sid, content, objs) = self.edit_page(index, ids)?;
        let mut edits = Vec::new();
        let mut boxes = Vec::new();
        for &i in ids {
            let Some(shown) = touched(&objs[i]) else {
                continue;
            };
            let rec = &objs[i].rec;
            let back: M = invert(rec.ctm).ok_or("singular matrix")?;
            let mut with = OPEN.to_vec();
            let [x0, y0, x1, y1] = frame;
            for (n, (x, y)) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                .into_iter()
                .enumerate()
            {
                let (u, v) = apply(back, x, y);
                let op = if n == 0 { "m" } else { "l" };
                with.extend(format!("{u:.7} {v:.7} {op} ").into_bytes());
            }
            with.extend_from_slice(SHUT);
            with.extend_from_slice(content.get(rec.span.0..rec.span.1).unwrap_or(&[]));
            with.extend_from_slice(END);
            edits.push((rec.span, with));
            boxes.push(shown);
        }
        self.write_page(sid, content, edits, &[]);
        Ok(boxes)
    }

    /// Whether objects `ids` of page `index` have a clip [`Self::clip_objects`] made.
    pub fn has_clip(&mut self, index: usize, ids: &[usize]) -> bool {
        self.clipped(index, ids).is_ok_and(|c| !c.2.is_empty())
    }

    /// Bytes to put in place of each clipped object of `ids`: the object without its clips.
    #[allow(clippy::type_complexity)]
    fn clipped(
        &mut self,
        index: usize,
        ids: &[usize],
    ) -> Result<(lopdf::ObjectId, Vec<u8>, Vec<((usize, usize), Vec<u8>)>), String> {
        let (sid, content, objs) = self.edit_page(index, ids)?;
        let edits = ids
            .iter()
            .filter(|&&i| objs[i].kind != ObjectKind::Text)
            .filter_map(|&i| {
                let span = objs[i].rec.span;
                let (a, b) = inside(&content, span);
                ((a, b) != span).then(|| (span, content[a..b].to_vec()))
            })
            .collect();
        Ok((sid, content, edits))
    }

    /// Take the clips of [`Self::clip_objects`] from objects `ids` (one undo step).
    pub fn unclip_objects(&mut self, index: usize, ids: &[usize]) -> Result<(), String> {
        self.begin("remove clip");
        let r = self.clipped(index, ids).map(|(sid, content, edits)| {
            if !edits.is_empty() {
                self.write_page(sid, content, edits, &[]);
            }
        });
        self.commit();
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::NewImage;
    use crate::tests::build_pdf;
    use crate::{standard_fonts, RenderOptions};
    use bo_render::Command;

    fn doc() -> PdfDocument {
        // A red square turned and scaled by its own matrix, and a line of text.
        let c =
            "q 0 2 -2 0 180 20 cm 1 0 0 rg 0 0 50 50 re f Q BT /F1 12 Tf 10 180 Td (Text) Tj ET";
        let content = format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len());
        PdfDocument::open(
            build_pdf(&[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
                &content,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            ]),
            standard_fonts(),
        )
        .expect("opens")
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02)
    }

    fn shape(d: &mut PdfDocument) -> (usize, [f32; 4]) {
        let o = d.page_objects(0).expect("objects");
        let i = o.iter().position(|o| o.kind == ObjectKind::Path);
        let i = i.expect("path");
        (i, o[i].bbox)
    }

    fn clips(d: &mut PdfDocument) -> usize {
        let p = d.render(0, RenderOptions::default()).expect("draws");
        p.list
            .commands
            .iter()
            .filter(|c| matches!(c, Command::PushClip { .. } | Command::PushClipPath { .. }))
            .count()
    }

    #[test]
    fn a_shape_is_clipped_moved_with_its_clip_and_shown_whole_again() {
        let mut d = doc();
        let (i, whole) = shape(&mut d);
        assert!(near(whole, [80.0, 80.0, 180.0, 180.0]), "{whole:?}");
        let before = clips(&mut d);
        assert!(!d.has_clip(0, &[i]));
        let b = d.clip_objects(0, &[i], [60.0, 100.0, 120.0, 130.0]);
        assert!(near(b.expect("clips")[0], [80.0, 100.0, 120.0, 130.0]));
        assert_eq!(clips(&mut d), before + 1);
        let mut d = PdfDocument::open(d.save().expect("saves"), standard_fonts()).expect("opens");
        let (i, b) = shape(&mut d);
        assert!(near(b, [80.0, 100.0, 120.0, 130.0]), "{b:?}");
        d.transform_objects(0, &[i], [1.0, 0.0, 0.0, 1.0, 10.0, -20.0])
            .expect("moves");
        let (i, b) = shape(&mut d);
        assert!(near(b, [90.0, 80.0, 130.0, 110.0]), "{b:?}");
        // A second clip narrows the first; one undo step each.
        d.clip_objects(0, &[i], [100.0, 0.0, 200.0, 200.0])
            .expect("clips");
        assert!(near(shape(&mut d).1, [100.0, 80.0, 130.0, 110.0]));
        assert!(d.undo());
        assert!(near(shape(&mut d).1, [90.0, 80.0, 130.0, 110.0]));
        assert!(d.redo());
        assert!(d.has_clip(0, &[i]));
        d.unclip_objects(0, &[i]).expect("unclips");
        let (i, b) = shape(&mut d);
        assert!(near(b, [90.0, 60.0, 190.0, 160.0]), "{b:?}");
        assert!(!d.has_clip(0, &[i]));
        assert_eq!(clips(&mut d), before);
    }

    #[test]
    fn text_and_frames_beside_the_object_change_nothing() {
        let mut d = doc();
        let (i, _) = shape(&mut d);
        let bytes = d.save().expect("saves");
        assert!(d.clip_objects(0, &[i], [0.0, 0.0, 20.0, 20.0]).is_err());
        let text = 1 - i;
        assert!(d
            .clip_objects(0, &[text], [0.0, 0.0, 200.0, 200.0])
            .is_err());
        assert_eq!(d.save().expect("saves"), bytes);
    }

    #[test]
    fn a_clipped_picture_stays_clipped_when_replaced() {
        let png = |n: u32| {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, n, n);
            e.set_color(png::ColorType::Rgb);
            let mut w = e.write_header().expect("header");
            w.write_image_data(&vec![9; (n * n * 3) as usize])
                .expect("data");
            drop(w);
            out
        };
        let mut d = doc();
        d.add_image(0, [20.0, 40.0, 60.0, 80.0], NewImage(&png(2)))
            .expect("adds");
        let image = |d: &mut PdfDocument| {
            let o = d.page_objects(0).expect("objects");
            let i = o.iter().position(|o| o.kind == ObjectKind::Image);
            let i = i.expect("image");
            (i, o[i].bbox)
        };
        let (i, _) = image(&mut d);
        d.clip_objects(0, &[i], [30.0, 30.0, 50.0, 60.0])
            .expect("clips");
        d.replace_image(0, i, NewImage(&png(3))).expect("replaces");
        let (_, b) = image(&mut d);
        assert!(near(b, [30.0, 40.0, 50.0, 60.0]), "{b:?}");
    }

    #[test]
    fn redaction_reaches_what_a_clip_hides() {
        let mut d = doc();
        let (i, _) = shape(&mut d);
        d.clip_objects(0, &[i], [80.0, 80.0, 100.0, 100.0])
            .expect("clips");
        d.apply_redactions(0, &[[150.0, 150.0, 170.0, 170.0]])
            .expect("redacts");
        let o = d.page_objects(0).expect("objects");
        assert!(
            !o.iter().any(|o| near(o.bbox, [80.0, 80.0, 100.0, 100.0])),
            "the hidden part of the shape is still in the file"
        );
    }
}
