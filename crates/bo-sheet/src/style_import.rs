//! Formats of one workbook in another (ECMA-376 Part 1, §18.8): cells pasted from another
//! workbook look as they did, their named styles come along.

use bo_model::sheet::{CellStyle, CellXf, Stylesheet};
use std::collections::HashMap;

/// `xf` of `src` with the fonts, fills, borders and number formats of `dst`.
fn parts(dst: &mut Stylesheet, src: &Stylesheet, xf: &CellXf) -> CellXf {
    let font = src.fonts.get(xf.font_id as usize).cloned();
    let fill = src.fills.get(xf.fill_id as usize).cloned();
    let border = src.borders.get(xf.border_id as usize).cloned();
    CellXf {
        num_fmt_id: match src.num_fmts.iter().find(|f| f.id == xf.num_fmt_id) {
            Some(f) => dst.add_num_fmt(&f.code),
            None => xf.num_fmt_id,
        },
        font_id: dst.add_font(font.unwrap_or_default()),
        fill_id: fill.map_or(0, |f| dst.add_fill(f)),
        border_id: dst.add_border(border.unwrap_or_default()),
        ..xf.clone()
    }
}

/// Adds cell style `style` of `src` to `dst` (§18.8.7 `cellStyle`); its `cellStyleXfs` index.
pub(crate) fn cell_style(dst: &mut Stylesheet, src: &Stylesheet, style: &CellStyle) -> Option<u32> {
    let xf = src.cell_style_xfs.get(style.xf_id as usize)?;
    let copied = CellXf {
        xf_id: None,
        ..parts(dst, src, xf)
    };
    let id = u32::try_from(dst.cell_style_xfs.len()).ok()?;
    dst.cell_style_xfs.push(copied);
    dst.cell_styles.push(CellStyle {
        name: style.name.clone(),
        xf_id: id,
        builtin_id: style.builtin_id,
        ..CellStyle::default()
    });
    Some(id)
}

/// Gives cell formats of `src` their place in `dst`.
#[derive(Debug, Default)]
pub struct StyleImport {
    formats: HashMap<u32, u32>,
    dxfs: HashMap<u32, u32>,
}

impl StyleImport {
    /// Format `id` (`cellXfs` index, §18.8.10) of `src` in `dst`.
    pub fn format(&mut self, dst: &mut Stylesheet, src: &Stylesheet, id: u32) -> u32 {
        if let Some(&n) = self.formats.get(&id) {
            return n;
        }
        let Some(xf) = src.cell_xfs.get(id as usize) else {
            return 0;
        };
        let named = |s: &&CellStyle| s.xf_id == xf.xf_id.unwrap_or(0);
        let style = src.cell_styles.iter().find(named);
        let there = style.and_then(|s| {
            let own = |d: &&CellStyle| d.name.eq_ignore_ascii_case(&s.name);
            dst.cell_styles.iter().find(own).map(|d| d.xf_id)
        });
        let parent = match (there, style) {
            (Some(id), _) => id,
            (None, Some(s)) => cell_style(dst, src, s).unwrap_or(0),
            (None, None) => 0,
        };
        let mut new = parts(dst, src, xf);
        new.xf_id = Some(parent);
        // A font that is that of the style is the style's here, too.
        let theirs = src.cell_style_xfs.get(xf.xf_id.unwrap_or(0) as usize);
        if theirs.is_some_and(|t| t.font_id == xf.font_id) {
            if let Some(own) = dst.cell_style_xfs.get(parent as usize) {
                new.font_id = own.font_id;
            }
        }
        let n = dst.add_xf(new);
        self.formats.insert(id, n);
        n
    }

    /// Differential format `id` (§18.8.14 `dxf`) of `src` in `dst`.
    pub fn dxf(&mut self, dst: &mut Stylesheet, src: &Stylesheet, id: u32) -> Option<u32> {
        if let Some(&n) = self.dxfs.get(&id) {
            return Some(n);
        }
        let dxf = src.dxfs.get(id as usize)?;
        let at = dst.dxfs.iter().position(|d| d == dxf).unwrap_or_else(|| {
            dst.dxfs.push(dxf.clone());
            dst.dxfs.len() - 1
        });
        let n = u32::try_from(at).ok()?;
        self.dxfs.insert(id, n);
        Some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::Font;

    #[test]
    fn formats_come_with_their_style() {
        let mut src = Stylesheet::default_styles();
        // Another table order than that of the target.
        src.add_font(Font::default());
        let bold = src.add_font(Font {
            bold: true,
            ..Font::default()
        });
        src.cell_style_xfs.push(CellXf {
            font_id: bold,
            ..CellXf::default()
        });
        src.cell_styles.push(CellStyle {
            name: "Mine".into(),
            xf_id: 1,
            ..CellStyle::default()
        });
        let fmt = src.add_num_fmt("0 \"kg\"");
        let id = src.add_xf(CellXf {
            num_fmt_id: fmt,
            font_id: bold,
            xf_id: Some(1),
            ..CellXf::default()
        });
        let mut dst = Stylesheet::default_styles();
        let mut import = StyleImport::default();
        let n = import.format(&mut dst, &src, id);
        assert_eq!(import.format(&mut dst, &src, id), n);
        let xf = &dst.cell_xfs[n as usize];
        assert!(dst.fonts[xf.font_id as usize].bold);
        assert_eq!(dst.custom_num_fmt(xf.num_fmt_id), Some("0 \"kg\""));
        let style = dst.cell_styles.iter().find(|s| s.name == "Mine").unwrap();
        assert_eq!(Some(style.xf_id), xf.xf_id);
        // An index that is not in the file is the plain format.
        assert_eq!(import.format(&mut dst, &src, 999), 0);
        assert_eq!(import.dxf(&mut dst, &src, 999), None);
    }
}
