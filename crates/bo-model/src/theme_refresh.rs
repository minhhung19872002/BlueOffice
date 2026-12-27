//! Colours that follow the document theme. A themed fill, border, underline or page colour
//! keeps its theme reference ([`ThemeColorRef`]) next to the colour it gives in the present
//! theme; [`Document::refresh_theme_colors`] brings those colours up to date when the theme
//! changes, so nothing that draws or exports them has to know about themes.

use crate::theme_color::ThemeColorRef;
use crate::{
    Block, Border, Borders, CellProps, Color, Document, ParaProps, RunContent, RunProps, Table,
    TableProps,
};
use std::cell::RefCell;

/// Programs round the tints of a theme colour in different ways: this much per channel.
const ROUNDING: u8 = 2;

fn near(a: Color, b: Color, slack: u8) -> bool {
    [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
        .iter()
        .all(|(a, b)| a.abs_diff(*b) <= slack)
}

/// Called with each colour that has a theme reference, always in the same order.
type Visit<'a> = dyn FnMut(&mut Option<Color>, &ThemeColorRef) + 'a;

/// Walks the colours with a theme reference.
struct Visitor<'a, 'b> {
    visit: RefCell<&'a mut Visit<'b>>,
}

impl Visitor<'_, '_> {
    fn set(&self, color: &mut Option<Color>, theme: Option<&ThemeColorRef>) {
        if let Some(t) = theme {
            (self.visit.borrow_mut())(color, t);
        }
    }

    fn border(&self, b: &mut Border) {
        self.set(&mut b.color, b.theme.as_ref());
    }

    fn borders(&self, b: &mut Borders) {
        for e in [
            &mut b.top,
            &mut b.left,
            &mut b.bottom,
            &mut b.right,
            &mut b.inside_h,
            &mut b.inside_v,
        ]
        .into_iter()
        .flatten()
        {
            self.border(e);
        }
    }

    fn pattern(&self, p: &mut Option<crate::run_fx::ShadingPattern>) {
        if let Some(p) = p {
            self.set(&mut p.color, p.theme.as_ref());
        }
    }

    fn run(&self, r: &mut RunProps) {
        self.set(&mut r.color, r.theme_color.as_ref());
        self.set(&mut r.underline_color, r.underline_theme.as_ref());
        self.set(&mut r.shading, r.shading_theme.as_ref());
        self.pattern(&mut r.shading_pattern);
        if let Some(b) = &mut r.border {
            self.border(b);
        }
        if let Some(c) = &mut r.change {
            self.run(&mut c.old);
        }
    }

    fn para(&self, p: &mut ParaProps) {
        self.set(&mut p.shading, p.shading_theme.as_ref());
        self.pattern(&mut p.shading_pattern);
        if let Some(b) = &mut p.borders {
            self.borders(b);
        }
        if let Some(r) = &mut p.mark_run {
            self.run(r);
        }
        if let Some(c) = &mut p.change {
            self.para(&mut c.old);
        }
    }

    fn table_props(&self, t: &mut TableProps) {
        if let Some(b) = &mut t.borders {
            self.borders(b);
        }
        if let Some(c) = &mut t.change {
            self.table_props(&mut c.old);
        }
    }

    fn cell(&self, c: &mut CellProps) {
        self.set(&mut c.shading, c.shading_theme.as_ref());
        self.pattern(&mut c.shading_pattern);
        if let Some(b) = &mut c.borders {
            self.borders(b);
        }
        for d in c.diagonals.iter_mut().flatten() {
            self.border(d);
        }
        if let Some(o) = &mut c.change {
            self.cell(&mut o.old);
        }
    }

    fn table(&self, t: &mut Table) {
        self.table_props(&mut t.props);
        for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
            self.cell(&mut cell.props);
            self.blocks(&mut cell.blocks);
        }
    }

    fn blocks(&self, blocks: &mut [Block]) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    self.para(&mut p.props);
                    for r in &mut p.runs {
                        self.run(&mut r.props);
                        for c in &mut r.content {
                            let RunContent::Image(img) = c else { continue };
                            if let Some(t) = img.shape.as_mut().and_then(|s| s.text.as_mut()) {
                                self.blocks(t);
                            }
                        }
                    }
                }
                Block::Table(t) => self.table(t),
                Block::Opaque(_) => {}
            }
        }
    }
}

impl Document {
    /// Bring the colours with a theme reference up to date with the theme of the document.
    /// References the theme cannot resolve keep the colour stored with them.
    pub fn refresh_theme_colors(&mut self) {
        self.refresh(&self.theme_slots(), 0);
    }

    /// The same for a file just read: a stored colour that differs only by rounding stays, so
    /// that an untouched paragraph is written back as it was.
    pub fn refresh_theme_colors_read(&mut self) {
        if !self.design.theme_colors.is_empty() {
            self.refresh(&self.design.theme_colors.clone(), ROUNDING);
        }
    }

    /// The colours with a theme reference are those of the present theme (the default one when
    /// the document has none), but for rounding.
    pub fn themed_colors_fit(&mut self) -> bool {
        let (now, new) = self.themed_colors();
        now.iter().zip(&new).all(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => near(*a, *b, ROUNDING),
            _ => a == b,
        })
    }

    fn refresh(&mut self, slots: &[(String, Color)], slack: u8) {
        let map = self.design.color_map.clone();
        self.visit_theme_colors(&mut |color, theme| {
            let Some(new) = theme.resolve_mapped(slots, &map) else {
                return;
            };
            if !color.is_some_and(|c| near(c, new, slack)) {
                *color = Some(new);
            }
        });
    }

    /// The colours with a theme reference, in the order of the document: as they are, and as
    /// its present theme gives them.
    pub fn themed_colors(&mut self) -> (Vec<Option<Color>>, Vec<Option<Color>>) {
        let slots = self.theme_slots();
        let map = self.design.color_map.clone();
        let (mut now, mut new) = (Vec::new(), Vec::new());
        self.visit_theme_colors(&mut |color, theme| {
            now.push(*color);
            new.push(theme.resolve_mapped(&slots, &map).or(*color));
        });
        (now, new)
    }

    /// Replace the colours with a theme reference by `new`, when they are `old`
    /// ([`Self::themed_colors`]); `false`, and nothing changed, when they are not.
    pub fn replace_themed_colors(&mut self, old: &[Option<Color>], new: &[Option<Color>]) -> bool {
        let mut seen = 0;
        let mut same = old.len() == new.len();
        self.visit_theme_colors(&mut |color, _| {
            same &= old.get(seen) == Some(&*color);
            seen += 1;
        });
        if !same || seen != old.len() {
            return false;
        }
        let mut next = new.iter();
        self.visit_theme_colors(&mut |color, _| {
            if let Some(c) = next.next() {
                *color = *c;
            }
        });
        true
    }

    fn visit_theme_colors(&mut self, visit: &mut Visit<'_>) {
        let r = Visitor {
            visit: RefCell::new(visit),
        };
        r.set(
            &mut self.design.background,
            self.design.background_theme.as_ref(),
        );
        r.run(&mut self.default_run);
        r.para(&mut self.default_para);
        for s in &mut self.styles.styles {
            r.para(&mut s.ppr);
            r.run(&mut s.rpr);
            if let Some(t) = &mut s.tblpr {
                r.table_props(t);
            }
            for p in &mut s.table_parts {
                r.para(&mut p.ppr);
                r.run(&mut p.rpr);
                r.cell(&mut p.cell);
            }
        }
        for l in self
            .numbering
            .abstracts
            .iter_mut()
            .flat_map(|a| &mut a.levels)
        {
            r.para(&mut l.ppr);
            r.run(&mut l.rpr);
        }
        for s in &mut self.sections {
            r.blocks(&mut s.blocks);
            for hf in [&mut s.headers, &mut s.footers] {
                for b in [&mut hf.default, &mut hf.first, &mut hf.even]
                    .into_iter()
                    .flatten()
                {
                    r.blocks(b);
                }
            }
            if let Some(pb) = &mut s.page_borders {
                for e in [&mut pb.top, &mut pb.left, &mut pb.bottom, &mut pb.right]
                    .into_iter()
                    .flatten()
                {
                    r.border(&mut e.line);
                }
            }
        }
        for b in self
            .footnotes
            .values_mut()
            .chain(self.endnotes.values_mut())
        {
            r.blocks(b);
        }
        if let Some(b) = &mut self.continuation_notice {
            r.blocks(b);
        }
        for c in &mut self.comments {
            r.blocks(&mut c.blocks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_color::ColorSpec;
    use crate::{Paragraph, Run, Section};

    #[test]
    fn themed_colours_follow_the_theme_and_others_stay() {
        let blue = |hex: &str| vec![("accent1".to_owned(), Color::from_hex(hex).unwrap())];
        let spec = ColorSpec::parse("D9E2F3@accent1+33").unwrap();
        let line = Border {
            color: Some(spec.color),
            theme: spec.theme.clone(),
            ..Border::single(4)
        };
        let para = ParaProps {
            shading: Some(spec.color),
            shading_theme: spec.theme.clone(),
            borders: Some(Borders::all(&line)),
            ..ParaProps::default()
        };
        let run = RunProps {
            shading: Color::from_hex("123456"),
            ..RunProps::default()
        };
        let p = Paragraph::new(para, vec![Run::text("x", run)]);
        let mut d = Document {
            sections: vec![Section::new(vec![Block::Paragraph(p)])],
            ..Document::default()
        };
        d.design.theme_colors = blue("4472C4");
        let before = d.clone();
        d.refresh_theme_colors();
        assert_eq!(d, before, "the stored colour is the theme's");
        d.design.theme_colors = blue("C00000");
        d.refresh_theme_colors();
        let Block::Paragraph(p) = &d.sections[0].blocks[0] else {
            panic!("paragraph")
        };
        let red = spec.theme.unwrap().resolve(&d.design.theme_colors);
        assert_ne!(red, Some(spec.color));
        assert_eq!(p.props.shading, red);
        assert_eq!(
            p.props
                .borders
                .as_ref()
                .unwrap()
                .top
                .as_ref()
                .unwrap()
                .color,
            red
        );
        assert_eq!(p.runs[0].props.shading, Color::from_hex("123456"));
        d.design.theme_colors = blue("4472C4");
        d.refresh_theme_colors();
        assert_eq!(d, before, "and back");
    }
}
