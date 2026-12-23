//! Fill and line style of drawn comments (BlueEditor's Format pane, round 18): the fill colour
//! `/IC`, the dash `/BS /S /D` and the cloudy border `/BE` of ISO 32000-1 §12.5.4 and
//! §12.5.6.7–§12.5.6.9, each change one undo step for a whole selection.
use crate::annot_draw::{closed, dashes};
use crate::{Annot, PdfDocument};
use lopdf::{Dictionary, Object};

/// Line style of a drawn comment.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum LineStyle {
    /// An unbroken line.
    #[default]
    Solid,
    /// Dash and gap lengths in points.
    Dashed(Vec<f32>),
    /// A cloudy border of this intensity (1 or 2).
    Cloudy(u8),
}

/// What [`PdfDocument::shape_look`] tells of a drawn comment.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeLook {
    /// Fill colour, `None` without a fill.
    pub fill: Option<[u8; 3]>,
    /// Its outline.
    pub line: LineStyle,
    /// The comment has an inside that can be filled and a border that can be cloudy.
    pub closed: bool,
    /// Its line can be dashed.
    pub dashes: bool,
}

/// Set or take away the fill colour (`/IC`, §12.5.6.8 Table 177).
fn fill_with(d: &mut Dictionary, fill: Option<[u8; 3]>) {
    match fill {
        Some(c) => {
            let v: Vec<Object> = c
                .iter()
                .map(|v| Object::Real(f32::from(*v) / 255.0))
                .collect();
            d.set("IC", v);
        }
        None => {
            d.remove(b"IC");
        }
    }
}

impl PdfDocument {
    /// Fill and line style of a drawn comment; `None` for other comments.
    #[must_use]
    pub fn shape_look(&self, a: &Annot) -> Option<ShapeLook> {
        let shape = self.drawing(a)?.0;
        let k = self.kept(a);
        let inside = closed(&shape);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let line = match k.cloud.filter(|_| inside) {
            Some(i) => LineStyle::Cloudy(if i < 1.5 { 1 } else { 2 }),
            None if k.dash.is_empty() => LineStyle::Solid,
            None => LineStyle::Dashed(k.dash),
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(ShapeLook {
            fill: k.fill.filter(|_| inside).map(|c| c.map(byte)),
            line,
            closed: inside,
            dashes: dashes(&shape),
        })
    }

    fn redraw_all(
        &mut self,
        list: &[Annot],
        fits: fn(&ShapeLook) -> bool,
        change: &dyn Fn(&mut Dictionary),
    ) -> Result<(), String> {
        self.as_one_step(|d| d.redraw_each(list, fits, change))
    }

    fn redraw_each(
        &mut self,
        list: &[Annot],
        fits: fn(&ShapeLook) -> bool,
        change: &dyn Fn(&mut Dictionary),
    ) -> Result<(), String> {
        for a in list {
            if self.shape_look(a).is_some_and(|l| fits(&l)) {
                self.redraw_with(a, change)?;
            }
        }
        Ok(())
    }

    /// Give `list` a line colour and its closed shapes a fill or none; one undo step.
    pub fn set_shape_style(
        &mut self,
        list: &[Annot],
        line: [u8; 3],
        fill: Option<[u8; 3]>,
    ) -> Result<(), String> {
        self.as_one_step(|d| {
            d.restyle_each(list, Some(line), None, None)?;
            let now: Vec<Annot> = list.iter().filter_map(|a| d.annotation_now(a)).collect();
            d.redraw_each(&now, |l| l.closed, &|d| fill_with(d, fill))
        })
    }

    /// Fill the closed shapes among `list` with a colour, or take their fill away.
    pub fn set_shape_fill(&mut self, list: &[Annot], fill: Option<[u8; 3]>) -> Result<(), String> {
        self.redraw_all(list, |l| l.closed, &|d| fill_with(d, fill))
    }

    /// Give the drawings among `list` a line style; a cloudy border only goes on closed ones.
    pub fn set_line_style(&mut self, list: &[Annot], line: &LineStyle) -> Result<(), String> {
        let fits: fn(&ShapeLook) -> bool = if matches!(line, LineStyle::Cloudy(_)) {
            |l| l.closed
        } else {
            |l| l.dashes
        };
        self.redraw_all(list, fits, &|d| {
            d.remove(b"BE");
            let mut bs = d
                .get(b"BS")
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default();
            bs.remove(b"D");
            let mut style = "S";
            match line {
                LineStyle::Solid => {}
                LineStyle::Dashed(v) => {
                    style = "D";
                    bs.set("D", v.iter().map(|x| Object::Real(*x)).collect::<Vec<_>>());
                }
                LineStyle::Cloudy(i) => {
                    let mut be = Dictionary::new();
                    be.set("S", Object::Name(b"C".to_vec()));
                    be.set("I", i64::from(*i));
                    d.set("BE", be);
                }
            }
            bs.set("S", Object::Name(style.as_bytes().to_vec()));
            d.set("BS", bs);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DrawStyle, Shape};

    fn doc() -> PdfDocument {
        let mut d = PdfDocument::open(crate::edit_tests::pages_pdf(1), crate::standard_fonts())
            .expect("pdf");
        for s in [
            Shape::Rect([20.0, 20.0, 80.0, 60.0]),
            Shape::Oval([100.0, 20.0, 160.0, 60.0]),
            Shape::Line {
                a: [20.0, 90.0],
                b: [90.0, 90.0],
                arrow: true,
            },
        ] {
            d.add_drawing(0, &s, &DrawStyle::default(), "", "me")
                .expect("draws");
        }
        d
    }

    fn looks(d: &PdfDocument) -> Vec<ShapeLook> {
        d.annotations()
            .iter()
            .filter_map(|a| d.shape_look(a))
            .collect()
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.2)
    }

    #[test]
    fn a_fill_goes_on_closed_shapes_in_one_step_and_off_again() {
        let mut d = doc();
        let all = d.annotations();
        d.set_shape_fill(&all, Some([10, 200, 30])).expect("fills");
        let l = looks(&d);
        assert_eq!(l[0].fill, Some([10, 200, 30]));
        assert_eq!((l[1].fill, l[2].fill), (Some([10, 200, 30]), None));
        d.set_shape_fill(&d.annotations(), None).expect("clears");
        assert!(looks(&d).iter().all(|l| l.fill.is_none()));
        d.undo();
        d.undo();
        assert_eq!(d.annotations(), all);
    }

    #[test]
    fn line_styles_are_written_read_and_replaced() {
        let mut d = doc();
        let dash = LineStyle::Dashed(vec![4.0, 3.0, 2.0, 3.0]);
        d.set_line_style(&d.annotations(), &dash).expect("dashes");
        assert!(looks(&d).iter().all(|l| l.line == dash));
        // A cloud replaces the dash of the closed shapes; the arrow keeps its own.
        d.set_line_style(&d.annotations(), &LineStyle::Cloudy(2))
            .expect("clouds");
        let l = looks(&d);
        assert_eq!(l[0].line, LineStyle::Cloudy(2));
        assert_eq!((&l[1].line, &l[2].line), (&LineStyle::Cloudy(2), &dash));
        d.set_line_style(&d.annotations(), &LineStyle::Solid)
            .expect("solid");
        assert!(looks(&d).iter().all(|l| l.line == LineStyle::Solid));
    }

    #[test]
    fn a_cloud_grows_the_rectangle_and_resizing_lands_on_the_new_one() {
        let mut d = doc();
        let was = d.annotations().remove(0);
        d.set_line_style(std::slice::from_ref(&was), &LineStyle::Cloudy(1))
            .expect("clouds");
        let now = d.annotations().remove(0);
        assert!(now.rect[0] < was.rect[0] - 3.0 && now.rect[3] > was.rect[3] + 3.0);
        // The shape itself stays, and a restyle does not make it creep.
        for _ in 0..2 {
            let a = d.annotations().remove(0);
            d.restyle_annotations(&[a], Some([0, 0, 255]), None, None)
                .expect("colours");
        }
        let a = d.annotations().remove(0);
        assert!(near(a.rect, now.rect), "{:?} {:?}", a.rect, now.rect);
        let to = [30.0, 30.0, 130.0, 110.0];
        d.resize_annotation(&a, to).expect("resizes");
        let b = d.annotations().remove(0);
        assert!(near(b.rect, to), "{:?}", b.rect);
        d.set_line_style(&[b], &LineStyle::Solid).expect("solid");
        let c = d.annotations().remove(0);
        assert!(c.rect[0] > to[0] + 3.0, "back to the shape: {:?}", c.rect);
    }
}
