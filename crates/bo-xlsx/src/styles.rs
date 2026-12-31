//! Styles part — ECMA-376 Part 1, §18.8 Styles.

use crate::xml::{
    a, a_opt, a_optb, a_optf, a_true, attrs, capture, emit_ordered, for_children, lname, pbool,
    push_unknown, root, take, take_bool, take_f64, take_u32,
};
use crate::Result;
use bo_model::sheet::{
    Border, BorderEdge, CellAlignment, CellProtection, CellStyle, CellXf, Dxf, Fill, Font,
    GradientFill, NumFmt, PatternFill, SheetColor, Stylesheet,
};
use bo_opc::xml::{escape, XmlReader};
use quick_xml::events::BytesStart;
use std::fmt::Write as _;

/// Child sequence of `styleSheet` (§18.8.39 CT_Stylesheet).
const STYLESHEET_SCHEMA: &[&str] = &[
    "numFmts",
    "fonts",
    "fills",
    "borders",
    "cellStyleXfs",
    "cellXfs",
    "cellStyles",
    "dxfs",
    "tableStyles",
    "colors",
    "extLst",
];

pub(crate) const SML_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// §18.8.27 indexedColors: the workbook's own palette, empty when it has none.
fn own_palette(ss: &Stylesheet) -> Vec<SheetColor> {
    let colors = ss.unknown.iter().find(|u| u.xml.contains("indexedColors"));
    let Some(dom) = colors.and_then(|u| crate::chart::parse_dom(u.xml.as_bytes(), "styles")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    dom.descendants("rgbColor", &mut found);
    (found.iter().take(64))
        .map(|c| {
            let rgb = c.attr("rgb").unwrap_or_default();
            // The first two digits are no opacity here: they are usually 00.
            SheetColor::rgb(rgb.get(rgb.len().saturating_sub(6)..).unwrap_or_default())
        })
        .collect()
}

/// `c` as a colour of `palette`; numbers 0 to 7 are the same in every workbook.
fn from_palette(c: &mut SheetColor, palette: &[SheetColor]) {
    let own = (c.indexed.filter(|i| *i >= 8)).and_then(|i| palette.get(i as usize));
    if let Some(own) = own {
        *c = SheetColor {
            tint: c.tint,
            ..own.clone()
        };
    }
}

/// Numbered colours of a workbook with its own palette become the colours they stand for.
fn use_palette(ss: &mut Stylesheet) {
    let palette = own_palette(ss);
    if palette.is_empty() {
        return;
    }
    let (mut fonts, mut fills, mut borders) = (Vec::new(), Vec::new(), Vec::new());
    for d in &mut ss.dxfs {
        fonts.extend(d.font.as_mut());
        fills.extend(d.fill.as_mut());
        borders.extend(d.border.as_mut());
    }
    let mut colors: Vec<&mut SheetColor> = Vec::new();
    for f in ss.fonts.iter_mut().chain(fonts) {
        colors.extend(f.color.as_mut());
    }
    for f in ss.fills.iter_mut().chain(fills) {
        match f {
            Fill::Pattern(p) => colors.extend(p.fg.as_mut().into_iter().chain(p.bg.as_mut())),
            Fill::Gradient(g) => colors.extend(g.stops.iter_mut().map(|s| &mut s.1)),
        }
    }
    for b in ss.borders.iter_mut().chain(borders) {
        let sides = [
            &mut b.left,
            &mut b.right,
            &mut b.top,
            &mut b.bottom,
            &mut b.diagonal,
        ];
        colors.extend(sides.into_iter().filter_map(|e| e.color.as_mut()));
    }
    for c in colors {
        from_palette(c, &palette);
    }
}

/// Parse the styles part.
pub(crate) fn read_styles(data: &[u8], part: &str) -> Result<Stylesheet> {
    let mut r = XmlReader::new(data, part);
    let (rootel, empty) = root(&mut r)?;
    let mut ss = Stylesheet {
        root_attrs: crate::read::root_attrs_of(&rootel, false),
        ..Stylesheet::default()
    };
    if empty {
        return Ok(ss);
    }
    let mut prev = String::new();
    for_children(&mut r, |r, e, empty| {
        let name = lname(e);
        match name.as_str() {
            // §18.8.31 numFmts / §18.8.30 numFmt
            "numFmts" if !empty => for_children(r, |_, e, _| {
                if lname(e) == "numFmt" {
                    let mut at = attrs(e);
                    if let (Some(id), Some(code)) =
                        (take_u32(&mut at, "numFmtId"), take(&mut at, "formatCode"))
                    {
                        ss.num_fmts.push(NumFmt { id, code });
                    }
                }
                Ok(())
            })?,
            // §18.8.23 fonts
            "fonts" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "font" {
                    ss.fonts.push(read_font(r, empty)?);
                }
                Ok(())
            })?,
            // §18.8.21 fills
            "fills" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "fill" {
                    ss.fills.push(read_fill(r, empty)?);
                }
                Ok(())
            })?,
            // §18.8.5 borders
            "borders" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "border" {
                    ss.borders.push(read_border(r, e, empty)?);
                }
                Ok(())
            })?,
            // §18.8.9 cellStyleXfs
            "cellStyleXfs" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "xf" {
                    ss.cell_style_xfs.push(read_xf(r, e, empty)?);
                }
                Ok(())
            })?,
            // §18.8.10 cellXfs
            "cellXfs" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "xf" {
                    ss.cell_xfs.push(read_xf(r, e, empty)?);
                }
                Ok(())
            })?,
            // §18.8.8 cellStyles / §18.8.7 cellStyle
            "cellStyles" if !empty => for_children(r, |_, e, _| {
                if lname(e) == "cellStyle" {
                    let mut at = attrs(e);
                    ss.cell_styles.push(CellStyle {
                        name: take(&mut at, "name").unwrap_or_default(),
                        xf_id: take_u32(&mut at, "xfId").unwrap_or(0),
                        builtin_id: take_u32(&mut at, "builtinId"),
                        i_level: take_u32(&mut at, "iLevel"),
                        hidden: take_bool(&mut at, "hidden").unwrap_or(false),
                        custom_builtin: take_bool(&mut at, "customBuiltin").unwrap_or(false),
                    });
                }
                Ok(())
            })?,
            // §18.8.15 dxfs
            "dxfs" if !empty => for_children(r, |r, e, empty| {
                if lname(e) == "dxf" && !empty {
                    ss.dxfs.push(read_dxf(r)?);
                } else if lname(e) == "dxf" {
                    ss.dxfs.push(Dxf::default());
                }
                Ok(())
            })?,
            "numFmts" | "fonts" | "fills" | "borders" | "cellStyleXfs" | "cellXfs"
            | "cellStyles" | "dxfs" => {}
            _ => {
                let xml = capture(r, e, empty)?;
                push_unknown(&mut ss.unknown, &mut prev, STYLESHEET_SCHEMA, &name, xml);
                return Ok(());
            }
        }
        prev = name;
        Ok(())
    })?;
    use_palette(&mut ss);
    ss.frame_styles = frame_styles(&ss);
    ss.table_styles = table_styles(&ss);
    ss.default_table_style = default_table_style(&ss);
    Ok(ss)
}

/// §18.3.1.15 / §18.8.19 color.
pub(crate) fn read_color(e: &BytesStart<'_>) -> SheetColor {
    let mut at = attrs(e);
    SheetColor {
        rgb: take(&mut at, "rgb"),
        theme: take_u32(&mut at, "theme"),
        indexed: take_u32(&mut at, "indexed"),
        tint: take_f64(&mut at, "tint"),
        auto: take_bool(&mut at, "auto").unwrap_or(false),
    }
}

pub(crate) fn write_color(out: &mut String, tag: &str, c: &SheetColor) {
    out.push('<');
    out.push_str(tag);
    a_true(out, "auto", c.auto);
    a_opt(out, "indexed", c.indexed.as_ref());
    a_opt(out, "rgb", c.rgb.as_ref());
    a_opt(out, "theme", c.theme.as_ref());
    a_optf(out, "tint", c.tint);
    out.push_str("/>");
}

fn val(e: &BytesStart<'_>) -> Option<String> {
    let mut at = attrs(e);
    take(&mut at, "val")
}

/// Boolean property element (`CT_BooleanProperty`, §18.17.? — `val` defaults to true).
fn bool_prop(e: &BytesStart<'_>) -> bool {
    val(e).is_none_or(|v| pbool(&v))
}

/// §18.8.22 font, also §18.4.7 rPr (run properties use `rFont` for the name).
pub(crate) fn read_font(r: &mut XmlReader<'_>, empty: bool) -> Result<Font> {
    let mut f = Font::default();
    if empty {
        return Ok(f);
    }
    for_children(r, |_, e, _| {
        match lname(e).as_str() {
            "b" => f.bold = bool_prop(e),
            "i" => f.italic = bool_prop(e),
            "strike" => f.strike = bool_prop(e),
            "outline" => f.outline = bool_prop(e),
            "shadow" => f.shadow = bool_prop(e),
            "condense" => f.condense = bool_prop(e),
            "extend" => f.extend = bool_prop(e),
            // §18.4.13 u — default value "single".
            "u" => f.underline = Some(val(e).unwrap_or_else(|| "single".into())),
            "vertAlign" => f.vert_align = val(e),
            "sz" => {
                f.size = val(e)
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f64| v.is_finite());
            }
            "color" => f.color = Some(read_color(e)),
            "name" | "rFont" => f.name = val(e),
            "family" => f.family = val(e).and_then(|v| v.parse().ok()),
            "charset" => f.charset = val(e).and_then(|v| v.parse().ok()),
            "scheme" => f.scheme = val(e),
            _ => {}
        }
        Ok(())
    })?;
    Ok(f)
}

/// Write a font as `font` (styles) or `rPr` (rich text, `rich = true`).
pub(crate) fn write_font(out: &mut String, f: &Font, rich: bool) {
    out.push_str(if rich { "<rPr>" } else { "<font>" });
    let flag = |out: &mut String, tag: &str, on: bool| {
        if on {
            let _ = write!(out, "<{tag}/>");
        }
    };
    flag(out, "b", f.bold);
    flag(out, "i", f.italic);
    flag(out, "strike", f.strike);
    flag(out, "condense", f.condense);
    flag(out, "extend", f.extend);
    flag(out, "outline", f.outline);
    flag(out, "shadow", f.shadow);
    if let Some(u) = &f.underline {
        if u == "single" {
            out.push_str("<u/>");
        } else {
            let _ = write!(out, "<u val=\"{}\"/>", escape(u));
        }
    }
    if let Some(v) = &f.vert_align {
        let _ = write!(out, "<vertAlign val=\"{}\"/>", escape(v));
    }
    if let Some(sz) = f.size {
        let _ = write!(out, "<sz val=\"{}\"/>", crate::xml::fmt_f64(sz));
    }
    if let Some(c) = &f.color {
        write_color(out, "color", c);
    }
    if let Some(n) = &f.name {
        let _ = write!(
            out,
            "<{} val=\"{}\"/>",
            if rich { "rFont" } else { "name" },
            escape(n)
        );
    }
    if let Some(v) = f.family {
        let _ = write!(out, "<family val=\"{v}\"/>");
    }
    if let Some(v) = f.charset {
        let _ = write!(out, "<charset val=\"{v}\"/>");
    }
    if let Some(v) = &f.scheme {
        let _ = write!(out, "<scheme val=\"{}\"/>", escape(v));
    }
    out.push_str(if rich { "</rPr>" } else { "</font>" });
}

/// §18.8.20 fill (patternFill §18.8.32, gradientFill §18.8.24).
fn read_fill(r: &mut XmlReader<'_>, empty: bool) -> Result<Fill> {
    let mut fill = Fill::default();
    if empty {
        return Ok(fill);
    }
    for_children(r, |r, e, empty| {
        match lname(e).as_str() {
            "patternFill" => {
                let mut at = attrs(e);
                let mut p = PatternFill {
                    pattern: take(&mut at, "patternType"),
                    ..PatternFill::default()
                };
                if !empty {
                    for_children(r, |_, e, _| {
                        match lname(e).as_str() {
                            "fgColor" => p.fg = Some(read_color(e)),
                            "bgColor" => p.bg = Some(read_color(e)),
                            _ => {}
                        }
                        Ok(())
                    })?;
                }
                fill = Fill::Pattern(p);
            }
            "gradientFill" => {
                let mut at = attrs(e);
                let mut g = GradientFill {
                    kind: take(&mut at, "type"),
                    degree: take_f64(&mut at, "degree"),
                    left: take_f64(&mut at, "left"),
                    right: take_f64(&mut at, "right"),
                    top: take_f64(&mut at, "top"),
                    bottom: take_f64(&mut at, "bottom"),
                    stops: Vec::new(),
                };
                if !empty {
                    for_children(r, |r, e, empty| {
                        if lname(e) == "stop" {
                            let mut at = attrs(e);
                            let pos = take_f64(&mut at, "position").unwrap_or(0.0);
                            let mut color = SheetColor::default();
                            if !empty {
                                for_children(r, |_, e, _| {
                                    if lname(e) == "color" {
                                        color = read_color(e);
                                    }
                                    Ok(())
                                })?;
                            }
                            g.stops.push((pos, color));
                        }
                        Ok(())
                    })?;
                }
                fill = Fill::Gradient(g);
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(fill)
}

fn write_fill(out: &mut String, f: &Fill) {
    out.push_str("<fill>");
    match f {
        Fill::Pattern(p) => {
            out.push_str("<patternFill");
            a_opt(out, "patternType", p.pattern.as_ref());
            if p.fg.is_none() && p.bg.is_none() {
                out.push_str("/>");
            } else {
                out.push('>');
                if let Some(c) = &p.fg {
                    write_color(out, "fgColor", c);
                }
                if let Some(c) = &p.bg {
                    write_color(out, "bgColor", c);
                }
                out.push_str("</patternFill>");
            }
        }
        Fill::Gradient(g) => {
            out.push_str("<gradientFill");
            a_opt(out, "type", g.kind.as_ref());
            a_optf(out, "degree", g.degree);
            a_optf(out, "left", g.left);
            a_optf(out, "right", g.right);
            a_optf(out, "top", g.top);
            a_optf(out, "bottom", g.bottom);
            out.push('>');
            for (pos, c) in &g.stops {
                let _ = write!(out, "<stop position=\"{}\">", crate::xml::fmt_f64(*pos));
                write_color(out, "color", c);
                out.push_str("</stop>");
            }
            out.push_str("</gradientFill>");
        }
    }
    out.push_str("</fill>");
}

/// §18.8.4 border.
fn read_border(r: &mut XmlReader<'_>, e: &BytesStart<'_>, empty: bool) -> Result<Border> {
    let mut at = attrs(e);
    let mut b = Border {
        diagonal_up: take_bool(&mut at, "diagonalUp").unwrap_or(false),
        diagonal_down: take_bool(&mut at, "diagonalDown").unwrap_or(false),
        outline: take_bool(&mut at, "outline"),
        ..Border::default()
    };
    if empty {
        return Ok(b);
    }
    for_children(r, |r, e, empty| {
        let mut at = attrs(e);
        let mut edge = BorderEdge {
            style: take(&mut at, "style"),
            color: None,
        };
        if !empty {
            for_children(r, |_, e, _| {
                if lname(e) == "color" {
                    edge.color = Some(read_color(e));
                }
                Ok(())
            })?;
        }
        match lname(e).as_str() {
            "left" | "start" => b.left = edge,
            "right" | "end" => b.right = edge,
            "top" => b.top = edge,
            "bottom" => b.bottom = edge,
            "diagonal" => b.diagonal = edge,
            "vertical" => b.vertical = Some(edge),
            "horizontal" => b.horizontal = Some(edge),
            _ => {}
        }
        Ok(())
    })?;
    Ok(b)
}

fn write_edge(out: &mut String, tag: &str, e: &BorderEdge) {
    out.push('<');
    out.push_str(tag);
    a_opt(out, "style", e.style.as_ref());
    match &e.color {
        Some(c) => {
            out.push('>');
            write_color(out, "color", c);
            let _ = write!(out, "</{tag}>");
        }
        None => out.push_str("/>"),
    }
}

fn write_border(out: &mut String, b: &Border) {
    out.push_str("<border");
    a_true(out, "diagonalUp", b.diagonal_up);
    a_true(out, "diagonalDown", b.diagonal_down);
    a_optb(out, "outline", b.outline);
    out.push('>');
    write_edge(out, "left", &b.left);
    write_edge(out, "right", &b.right);
    write_edge(out, "top", &b.top);
    write_edge(out, "bottom", &b.bottom);
    write_edge(out, "diagonal", &b.diagonal);
    if let Some(v) = &b.vertical {
        write_edge(out, "vertical", v);
    }
    if let Some(h) = &b.horizontal {
        write_edge(out, "horizontal", h);
    }
    out.push_str("</border>");
}

/// §18.8.1 alignment.
fn read_alignment(e: &BytesStart<'_>) -> CellAlignment {
    let mut at = attrs(e);
    CellAlignment {
        horizontal: take(&mut at, "horizontal"),
        vertical: take(&mut at, "vertical"),
        wrap_text: take_bool(&mut at, "wrapText").unwrap_or(false),
        shrink_to_fit: take_bool(&mut at, "shrinkToFit").unwrap_or(false),
        indent: take_u32(&mut at, "indent"),
        text_rotation: take_u32(&mut at, "textRotation"),
        reading_order: take_u32(&mut at, "readingOrder"),
        justify_last_line: take_bool(&mut at, "justifyLastLine").unwrap_or(false),
        relative_indent: take(&mut at, "relativeIndent").and_then(|v| v.parse().ok()),
    }
}

fn write_alignment(out: &mut String, al: &CellAlignment) {
    out.push_str("<alignment");
    a_opt(out, "horizontal", al.horizontal.as_ref());
    a_opt(out, "vertical", al.vertical.as_ref());
    a_opt(out, "textRotation", al.text_rotation.as_ref());
    a_true(out, "wrapText", al.wrap_text);
    a_opt(out, "indent", al.indent.as_ref());
    a_opt(out, "relativeIndent", al.relative_indent.as_ref());
    a_true(out, "justifyLastLine", al.justify_last_line);
    a_true(out, "shrinkToFit", al.shrink_to_fit);
    a_opt(out, "readingOrder", al.reading_order.as_ref());
    out.push_str("/>");
}

/// §18.8.33 protection.
fn read_protection(e: &BytesStart<'_>) -> CellProtection {
    let mut at = attrs(e);
    CellProtection {
        locked: take_bool(&mut at, "locked"),
        hidden: take_bool(&mut at, "hidden"),
    }
}

fn write_protection(out: &mut String, p: &CellProtection) {
    out.push_str("<protection");
    a_optb(out, "locked", p.locked);
    a_optb(out, "hidden", p.hidden);
    out.push_str("/>");
}

/// §18.8.45 xf.
fn read_xf(r: &mut XmlReader<'_>, e: &BytesStart<'_>, empty: bool) -> Result<CellXf> {
    let mut at = attrs(e);
    let mut xf = CellXf {
        num_fmt_id: take_u32(&mut at, "numFmtId").unwrap_or(0),
        font_id: take_u32(&mut at, "fontId").unwrap_or(0),
        fill_id: take_u32(&mut at, "fillId").unwrap_or(0),
        border_id: take_u32(&mut at, "borderId").unwrap_or(0),
        xf_id: take_u32(&mut at, "xfId"),
        apply_number_format: take_bool(&mut at, "applyNumberFormat"),
        apply_font: take_bool(&mut at, "applyFont"),
        apply_fill: take_bool(&mut at, "applyFill"),
        apply_border: take_bool(&mut at, "applyBorder"),
        apply_alignment: take_bool(&mut at, "applyAlignment"),
        apply_protection: take_bool(&mut at, "applyProtection"),
        quote_prefix: take_bool(&mut at, "quotePrefix").unwrap_or(false),
        pivot_button: take_bool(&mut at, "pivotButton").unwrap_or(false),
        alignment: None,
        protection: None,
        checkbox: false,
        complement: None,
    };
    if !empty {
        for_children(r, |r, e, empty| {
            match lname(e).as_str() {
                "alignment" => xf.alignment = Some(read_alignment(e)),
                "protection" => xf.protection = Some(read_protection(e)),
                // §18.2.10 extLst → [MS-XLSX] §2.2.4.9 ext {C7286773-…} → xfComplement (§2.6.238).
                "extLst" if !empty => for_children(r, |r, ext, empty| {
                    let uri = bo_opc::xml::attr(ext, b"uri");
                    if lname(ext) == "ext"
                        && !empty
                        && uri.as_deref() == Some(crate::cellctl::EXT_XF_COMPLEMENT)
                    {
                        for_children(r, |_, c, _| {
                            if lname(c) == "xfComplement" {
                                xf.complement =
                                    bo_opc::xml::attr(c, b"i").and_then(|v| v.parse().ok());
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?,
                _ => {}
            }
            Ok(())
        })?;
    }
    Ok(xf)
}

fn write_xf(out: &mut String, xf: &CellXf) {
    out.push_str("<xf");
    a(out, "numFmtId", &xf.num_fmt_id.to_string());
    a(out, "fontId", &xf.font_id.to_string());
    a(out, "fillId", &xf.fill_id.to_string());
    a(out, "borderId", &xf.border_id.to_string());
    a_opt(out, "xfId", xf.xf_id.as_ref());
    a_true(out, "quotePrefix", xf.quote_prefix);
    a_true(out, "pivotButton", xf.pivot_button);
    a_optb(out, "applyNumberFormat", xf.apply_number_format);
    a_optb(out, "applyFont", xf.apply_font);
    a_optb(out, "applyFill", xf.apply_fill);
    a_optb(out, "applyBorder", xf.apply_border);
    a_optb(out, "applyAlignment", xf.apply_alignment);
    a_optb(out, "applyProtection", xf.apply_protection);
    if xf.alignment.is_none() && xf.protection.is_none() && xf.complement.is_none() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    if let Some(al) = &xf.alignment {
        write_alignment(out, al);
    }
    if let Some(p) = &xf.protection {
        write_protection(out, p);
    }
    if let Some(i) = xf.complement {
        // [MS-XLSX] §2.2.4.9: xf/extLst/ext {C7286773-…} → xfpb:xfComplement (§2.6.238).
        let _ = write!(
            out,
            "<extLst><ext uri=\"{}\" xmlns:xfpb=\"{}\"><xfpb:xfComplement i=\"{i}\"/></ext></extLst>",
            crate::cellctl::EXT_XF_COMPLEMENT,
            crate::cellctl::NS_FPB
        );
    }
    out.push_str("</xf>");
}

/// §18.8.14 dxf.
fn read_dxf(r: &mut XmlReader<'_>) -> Result<Dxf> {
    let mut d = Dxf::default();
    for_children(r, |r, e, empty| {
        match lname(e).as_str() {
            "font" => d.font = Some(read_font(r, empty)?),
            "numFmt" => {
                let mut at = attrs(e);
                d.num_fmt = Some(NumFmt {
                    id: take_u32(&mut at, "numFmtId").unwrap_or(0),
                    code: take(&mut at, "formatCode").unwrap_or_default(),
                });
            }
            "fill" => d.fill = Some(read_fill(r, empty)?),
            "alignment" => d.alignment = Some(read_alignment(e)),
            "border" => d.border = Some(read_border(r, e, empty)?),
            "protection" => d.protection = Some(read_protection(e)),
            _ => {}
        }
        Ok(())
    })?;
    Ok(d)
}

/// The format of a `dxf` element on its own.
pub(crate) fn dxf_of(xml: &str) -> Option<Dxf> {
    let mut r = XmlReader::new(xml.as_bytes(), "dxf");
    match root(&mut r) {
        Ok((_, false)) => read_dxf(&mut r).ok(),
        _ => None,
    }
}

/// The `dxf` element of `d` with `prefix` before its name (`x14:`), as rules of the 2010
/// extension hold it ([MS-XLSX] x14 `CT_CfRule`).
#[must_use]
pub fn dxf_xml(d: &Dxf, prefix: &str) -> String {
    let mut out = String::new();
    write_dxf(&mut out, d);
    let inner = out.trim_start_matches("<dxf>").trim_end_matches("</dxf>");
    format!("<{prefix}dxf>{inner}</{prefix}dxf>")
}

fn write_dxf(out: &mut String, d: &Dxf) {
    out.push_str("<dxf>");
    if let Some(f) = &d.font {
        write_font(out, f, false);
    }
    if let Some(n) = &d.num_fmt {
        write_num_fmt(out, n);
    }
    if let Some(f) = &d.fill {
        write_fill(out, f);
    }
    if let Some(al) = &d.alignment {
        write_alignment(out, al);
    }
    if let Some(b) = &d.border {
        write_border(out, b);
    }
    if let Some(p) = &d.protection {
        write_protection(out, p);
    }
    out.push_str("</dxf>");
}

fn write_num_fmt(out: &mut String, n: &NumFmt) {
    let _ = write!(
        out,
        "<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>",
        n.id,
        escape(&n.code)
    );
}

/// Serialize the styles part.
pub(crate) fn write_styles(ss: &Stylesheet) -> String {
    let mut out =
        String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet");
    crate::write::root_attrs(&mut out, &ss.root_attrs, false);
    out.push('>');
    emit_ordered(
        &mut out,
        STYLESHEET_SCHEMA,
        &ss.unknown,
        |slot, out| match slot {
            "numFmts" if !ss.num_fmts.is_empty() => {
                let _ = write!(out, "<numFmts count=\"{}\">", ss.num_fmts.len());
                for n in &ss.num_fmts {
                    write_num_fmt(out, n);
                }
                out.push_str("</numFmts>");
            }
            "fonts" => {
                let _ = write!(out, "<fonts count=\"{}\">", ss.fonts.len());
                for f in &ss.fonts {
                    write_font(out, f, false);
                }
                out.push_str("</fonts>");
            }
            "fills" => {
                let _ = write!(out, "<fills count=\"{}\">", ss.fills.len());
                for f in &ss.fills {
                    write_fill(out, f);
                }
                out.push_str("</fills>");
            }
            "borders" => {
                let _ = write!(out, "<borders count=\"{}\">", ss.borders.len());
                for b in &ss.borders {
                    write_border(out, b);
                }
                out.push_str("</borders>");
            }
            "cellStyleXfs" if !ss.cell_style_xfs.is_empty() => {
                let _ = write!(out, "<cellStyleXfs count=\"{}\">", ss.cell_style_xfs.len());
                for x in &ss.cell_style_xfs {
                    write_xf(out, x);
                }
                out.push_str("</cellStyleXfs>");
            }
            "cellXfs" => {
                let _ = write!(out, "<cellXfs count=\"{}\">", ss.cell_xfs.len());
                for x in &ss.cell_xfs {
                    write_xf(out, x);
                }
                out.push_str("</cellXfs>");
            }
            "cellStyles" if !ss.cell_styles.is_empty() => {
                let _ = write!(out, "<cellStyles count=\"{}\">", ss.cell_styles.len());
                for c in &ss.cell_styles {
                    out.push_str("<cellStyle");
                    a(out, "name", &c.name);
                    a(out, "xfId", &c.xf_id.to_string());
                    a_opt(out, "builtinId", c.builtin_id.as_ref());
                    a_opt(out, "iLevel", c.i_level.as_ref());
                    a_true(out, "hidden", c.hidden);
                    a_true(out, "customBuiltin", c.custom_builtin);
                    out.push_str("/>");
                }
                out.push_str("</cellStyles>");
            }
            "dxfs" if !ss.dxfs.is_empty() => {
                let _ = write!(out, "<dxfs count=\"{}\">", ss.dxfs.len());
                for d in &ss.dxfs {
                    write_dxf(out, d);
                }
                out.push_str("</dxfs>");
            }
            _ => {}
        },
    );
    out.push_str("</styleSheet>");
    out
}

// ------------------------------------------------------------------ custom slicer / timeline styles

/// Where the extension `uri` of `xml` is: from the start of its start tag to the end of its end tag.
pub(crate) fn ext_range(xml: &str, uri: &str) -> Option<std::ops::Range<usize>> {
    let at = xml.find(&format!("uri=\"{uri}\""))?;
    let start = xml[..at].rfind('<')?;
    let name = xml[start + 1..].split(char::is_whitespace).next()?;
    let close = format!("</{name}>");
    Some(start..at + xml[at..].find(&close)? + close.len())
}

/// The dxfs of an `extLst`'s own extension `uri` (in order; `x14:dxfs` is referenced by the
/// `dxfId` of `x14:slicerStyleElement`, `x15:dxfs` by that of `x15:timelineStyleElement`).
fn dxfs_of(xml: &str, uri: &str) -> Vec<Dxf> {
    ext_range(xml, uri).map_or_else(Vec::new, |r| ext_dxfs(&xml[r]))
}

/// The dxfs in `xml`, an extension.
fn ext_dxfs(xml: &str) -> Vec<Dxf> {
    fn walk(r: &mut XmlReader<'_>, out: &mut Vec<Dxf>) -> Result<()> {
        for_children(r, |r, e, empty| {
            if empty {
                return Ok(());
            }
            if lname(e) == "dxfs" {
                for_children(r, |r, e, empty| {
                    if lname(e) == "dxf" {
                        out.push(if empty { Dxf::default() } else { read_dxf(r)? });
                    }
                    Ok(())
                })
            } else {
                walk(r, out)
            }
        })
    }
    let mut r = XmlReader::new(xml.as_bytes(), "styles extLst");
    let mut out = Vec::new();
    if matches!(root(&mut r), Ok((_, false))) {
        // A broken extension only loses its custom styles.
        let _ = walk(&mut r, &mut out);
    }
    out
}

/// The custom slicer and timeline styles of a stylesheet: each [MS-XLSX] `x14:slicerStyle` /
/// `x15:timelineStyle` of the `extLst` with its `tableStyle` of the same name (§18.8.40;
/// `wholeTable` and `headerRow` formats from §18.8.15 `dxfs`) and its own elements (formats from
/// the `x14:dxfs` and `x15:dxfs` extensions).
#[must_use]
pub fn frame_styles(ss: &Stylesheet) -> Vec<bo_model::sheet::FrameStyleParts> {
    use crate::chart::{parse_dom, Node};
    let doms: Vec<Node> = ss
        .unknown
        .iter()
        .filter_map(|u| parse_dom(u.xml.as_bytes(), "styles"))
        .collect();
    let find = |name: &str| -> Vec<&Node> {
        let mut out = Vec::new();
        for d in &doms {
            if d.name == name {
                out.push(d);
            }
            d.descendants(name, &mut out);
        }
        out
    };
    let ext = ss
        .unknown
        .iter()
        .find(|u| u.xml.trim_start().starts_with("<extLst"))
        .map_or("", |u| u.xml.as_str());
    let formats = [dxfs_of(ext, EXT_DXFS), dxfs_of(ext, EXT_TIMELINE_DXFS)];
    let dxf_at = |list: &[Dxf], id: Option<&str>| {
        id.and_then(|v| v.parse::<usize>().ok())
            .and_then(|i| list.get(i).cloned())
    };
    // §18.8.40 tableStyle → (wholeTable, headerRow).
    let table = |name: &str| -> (Option<Dxf>, Option<Dxf>) {
        let mut whole = None;
        let mut header = None;
        for t in find("tableStyle") {
            if t.attr("name") != Some(name) {
                continue;
            }
            for el in t.children.iter().filter(|c| c.name == "tableStyleElement") {
                match el.attr("type") {
                    Some("wholeTable") => whole = dxf_at(&ss.dxfs, el.attr("dxfId")),
                    Some("headerRow") => header = dxf_at(&ss.dxfs, el.attr("dxfId")),
                    _ => {}
                }
            }
        }
        (whole, header)
    };
    let mut out = Vec::new();
    for (tag, timeline, selected, unselected) in [
        (
            "slicerStyle",
            false,
            "selectedItemWithData",
            "unselectedItemWithData",
        ),
        (
            "timelineStyle",
            true,
            "selectedTimeBlock",
            "unselectedTimeBlock",
        ),
    ] {
        for s in find(tag) {
            let Some(name) = s.attr("name").filter(|n| !n.is_empty()) else {
                continue;
            };
            let (whole, header) = table(name);
            let mut parts = bo_model::sheet::FrameStyleParts {
                name: name.to_owned(),
                timeline,
                whole,
                header,
                ..Default::default()
            };
            let mut els = Vec::new();
            s.descendants(&format!("{tag}Element"), &mut els);
            for el in els {
                let dxf = dxf_at(&formats[usize::from(timeline)], el.attr("dxfId"));
                match el.attr("type") {
                    Some(t) if t == selected => parts.selected = dxf,
                    Some(t) if t == unselected => parts.unselected = dxf,
                    _ => {}
                }
            }
            out.push(parts);
        }
    }
    out
}

/// [MS-XLSX] extension of the styles part holding `x14:slicerStyles`.
const EXT_SLICER_STYLES: &str = "{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}";
/// [MS-XLSX] extension of the styles part holding `x15:timelineStyles`.
pub(crate) const EXT_TIMELINE_STYLES: &str = "{9260A510-F301-46a8-8635-F512D64BE5F5}";
/// [MS-XLSX] extension of the styles part holding `x15:dxfs` (formats of the timeline style
/// elements).
pub(crate) const EXT_TIMELINE_DXFS: &str = "{A0A4C193-F2C1-4fcb-8827-314CF55A85BB}";
/// [MS-XLSX] extension of the styles part holding `x14:dxfs` (formats of the slicer style
/// elements).
pub(crate) const EXT_DXFS: &str = "{46F421CA-312F-682f-3DD2-61675219B42D}";
const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
pub(crate) const X15_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";

/// Finds the first element named `local` (any prefix) in `xml`: (start of its start tag, end of
/// the start tag, qualified name, self-closing).
fn find_element<'a>(xml: &'a str, local: &str) -> Option<(usize, usize, &'a str, bool)> {
    let mut from = 0;
    while let Some(k) = xml[from..].find('<').map(|k| k + from) {
        let rest = &xml[k + 1..];
        let name_len = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(rest.len());
        let name = &rest[..name_len];
        let lname = name.rsplit(':').next().unwrap_or(name);
        if lname == local && !name.starts_with('/') {
            let end = k + 1 + rest.find('>')?;
            let closed = xml[..end].ends_with('/');
            return Some((k, end + 1, name, closed));
        }
        from = k + 1;
    }
    None
}

/// Appends `child` (built for the element's namespace prefix, `x14:` or empty) as the last child
/// of the first element named `local` in `xml`, opening a self-closing one. `None`: no such
/// element.
fn append_child(xml: &str, local: &str, child: impl FnOnce(&str) -> String) -> Option<String> {
    let (start, end, qname, closed) = find_element(xml, local)?;
    let c = child(&qname[..qname.len() - local.len()]);
    if closed {
        let tag = xml[start..end - 2].trim_end();
        return Some(format!(
            "{}{tag}>{c}</{qname}>{}",
            &xml[..start],
            &xml[end..]
        ));
    }
    let close = format!("</{qname}>");
    let at = end + xml[end..].find(&close)?;
    Some(format!("{}{c}{}", &xml[..at], &xml[at..]))
}

/// Sets the `count` attribute of the first element named `local` in `xml` (added when missing).
fn set_count(xml: &str, local: &str, n: usize) -> String {
    let Some((start, end, _, closed)) = find_element(xml, local) else {
        return xml.to_owned();
    };
    let tag = &xml[start..end];
    let new_tag = if let Some(k) = tag.find(" count=\"") {
        let v = k + 8;
        let close = tag[v..].find('"').map_or(tag.len(), |e| v + e);
        format!("{}{n}{}", &tag[..v], &tag[close..])
    } else {
        let cut = tag.len() - if closed { 2 } else { 1 };
        format!("{} count=\"{n}\"{}", &tag[..cut], &tag[cut..])
    };
    format!("{}{new_tag}{}", &xml[..start], &xml[end..])
}

/// The custom table styles of a stylesheet: each §18.8.40 `tableStyle` of §18.8.41
/// `tableStyles`, for tables and for reports, with its §18.8.85 elements, formats from
/// §18.8.15 `dxfs`.
#[must_use]
pub fn table_styles(ss: &Stylesheet) -> Vec<bo_model::sheet::TableStyleParts> {
    use crate::chart::parse_dom;
    use bo_model::sheet::{TableStyleElementParts, TableStyleParts};
    let mut out = Vec::new();
    for u in &ss.unknown {
        if !u.xml.trim_start().starts_with("<tableStyles") {
            continue;
        }
        let Some(dom) = parse_dom(u.xml.as_bytes(), "styles") else {
            continue;
        };
        let mut found = Vec::new();
        dom.descendants("tableStyle", &mut found);
        for t in found {
            let Some(name) = t.attr("name") else { continue };
            // Neither: a style of slicers or timelines.
            if t.attr("table") == Some("0") && t.attr("pivot") == Some("0") {
                continue;
            }
            let elements = t
                .children
                .iter()
                .filter(|c| c.name == "tableStyleElement")
                .filter_map(|el| {
                    Some(TableStyleElementParts {
                        kind: el.attr("type")?.to_owned(),
                        size: el
                            .attr("size")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1)
                            .max(1),
                        dxf: el
                            .attr("dxfId")
                            .and_then(|v| v.parse::<usize>().ok())
                            .and_then(|i| ss.dxfs.get(i).cloned()),
                    })
                })
                .collect();
            out.push(TableStyleParts {
                name: name.to_owned(),
                pivot: t.attr("pivot") != Some("0"),
                pivot_only: t.attr("table") == Some("0"),
                elements,
            });
        }
    }
    out
}

/// Adds a custom table style (§18.8.40 `tableStyle` with `pivot="0"`, its element formats
/// appended to §18.8.15 `dxfs`) to §18.8.41 `tableStyles`; `default` also makes it the
/// `defaultTableStyle`. [`Stylesheet::table_styles`] is read again.
///
/// # Errors
/// An empty name, a built-in table style name or a name the workbook uses already.
pub fn add_table_style(
    ss: &mut Stylesheet,
    style: &bo_model::sheet::TableStyleParts,
    default: bool,
) -> std::result::Result<(), &'static str> {
    let name = style.name.trim();
    if name.is_empty() {
        return Err("empty style name");
    }
    let builtin = ["TableStyleLight", "TableStyleMedium", "TableStyleDark"]
        .iter()
        .any(|p| {
            name.strip_prefix(p)
                .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
        });
    let taken = builtin
        || ss
            .frame_styles
            .iter()
            .any(|s| s.name.to_lowercase() == name.to_lowercase())
        || ss
            .table_styles
            .iter()
            .any(|s| s.name.to_lowercase() == name.to_lowercase());
    if taken {
        return Err("style name in use");
    }
    let name = escape(name);
    let mut elements = String::new();
    for el in &style.elements {
        let size = if el.size > 1 {
            format!(" size=\"{}\"", el.size)
        } else {
            String::new()
        };
        let dxf = el.dxf.as_ref().map_or_else(String::new, |d| {
            ss.dxfs.push(d.clone());
            format!(" dxfId=\"{}\"", ss.dxfs.len() - 1)
        });
        let _ = write!(
            elements,
            "<tableStyleElement type=\"{}\"{size}{dxf}/>",
            escape(&el.kind)
        );
    }
    let count = style.elements.len();
    let table = |p: &str| {
        format!(
            "<{p}tableStyle name=\"{name}\" pivot=\"0\" count=\"{count}\">{}</{p}tableStyle>",
            elements.replace("<tableStyleElement", &format!("<{p}tableStyleElement"))
        )
    };
    let found = ss
        .unknown
        .iter()
        .position(|u| u.xml.trim_start().starts_with("<tableStyles"));
    let i = if let Some(i) = found {
        if let Some(x) = append_child(&ss.unknown[i].xml, "tableStyles", table) {
            let n = x.matches("tableStyle ").count();
            ss.unknown[i].xml = set_count(&x, "tableStyles", n);
        }
        i
    } else {
        ss.unknown.push(bo_model::sheet::RawXml {
            after: "tableStyles".into(),
            xml: format!(
                "<tableStyles count=\"1\" defaultTableStyle=\"TableStyleMedium2\" defaultPivotStyle=\"PivotStyleLight16\">{}</tableStyles>",
                table("")
            ),
        });
        ss.unknown.len() - 1
    };
    if default {
        ss.unknown[i].xml = set_attr(
            &ss.unknown[i].xml,
            "tableStyles",
            "defaultTableStyle",
            &name,
        );
    }
    ss.table_styles = table_styles(ss);
    ss.default_table_style = default_table_style(ss);
    Ok(())
}

/// Sets attribute `attr` of the first element named `local` in `xml` (added when missing);
/// `value` is already escaped.
fn set_attr(xml: &str, local: &str, attr: &str, value: &str) -> String {
    let Some((start, end, _, closed)) = find_element(xml, local) else {
        return xml.to_owned();
    };
    let tag = &xml[start..end];
    let key = format!(" {attr}=\"");
    let new_tag = if let Some(k) = tag.find(&key) {
        let v = k + key.len();
        let close = tag[v..].find('"').map_or(tag.len(), |e| v + e);
        format!("{}{value}{}", &tag[..v], &tag[close..])
    } else {
        let cut = tag.len() - if closed { 2 } else { 1 };
        format!("{}{key}{value}\"{}", &tag[..cut], &tag[cut..])
    };
    format!("{}{new_tag}{}", &xml[..start], &xml[end..])
}

/// The `defaultTableStyle` of §18.8.41 `tableStyles`, when the stylesheet has one.
#[must_use]
pub fn default_table_style(ss: &Stylesheet) -> Option<String> {
    let u = ss
        .unknown
        .iter()
        .find(|u| u.xml.trim_start().starts_with("<tableStyles"))?;
    let (start, end, _, _) = find_element(&u.xml, "tableStyles")?;
    let tag = &u.xml[start..end];
    let k = tag.find(" defaultTableStyle=\"")? + 20;
    let e = tag[k..].find('"')?;
    Some(bo_opc::xml::unescape(&tag[k..k + e]))
}

/// Is `name` one of the built-in slicer or timeline style names (`SlicerStyleLight1`,
/// `TimeSlicerStyleDark6`, …)?
fn builtin_frame_style(name: &str) -> bool {
    let rest = name
        .strip_prefix("TimeSlicerStyle")
        .or_else(|| name.strip_prefix("SlicerStyle"));
    rest.is_some_and(|r| {
        let digits = r.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && ["Light", "Dark", "Other"].contains(&&r[..r.len() - digits.len()])
    })
}

/// Adds a custom slicer or timeline style to the styles part as [MS-XLSX] lays it out: a
/// §18.8.40 `tableStyle` of that name in §18.8.41 `tableStyles` (`wholeTable` / `headerRow`
/// formats appended to the §18.8.15 `dxfs`), and an `x14:slicerStyle` (or `x15:timelineStyle`)
/// in the `extLst` whose elements' formats are appended to the `x14:dxfs` (`x15:dxfs`)
/// extension. The
/// stylesheet's [`Stylesheet::frame_styles`] are read again.
///
/// # Errors
/// An empty name, the name of a built-in style or of a style the workbook has already.
pub fn add_frame_style(
    ss: &mut Stylesheet,
    style: &bo_model::sheet::FrameStyleParts,
) -> std::result::Result<(), &'static str> {
    let name = style.name.trim();
    if name.is_empty() {
        return Err("empty style name");
    }
    let taken = builtin_frame_style(name)
        || ss
            .frame_styles
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name))
        || ss.unknown.iter().any(|u| {
            u.xml.trim_start().starts_with("<tableStyles")
                && u.xml.contains(&format!("name=\"{}\"", escape(name)))
        });
    if taken {
        return Err("style name in use");
    }
    let name = escape(name);
    // §18.8.40 tableStyle: the frame and its header.
    let mut elements = String::new();
    let mut count = 0;
    for (ty, d) in [("wholeTable", &style.whole), ("headerRow", &style.header)] {
        if let Some(d) = d {
            let _ = write!(
                elements,
                "<tableStyleElement type=\"{ty}\" dxfId=\"{}\"/>",
                ss.dxfs.len()
            );
            ss.dxfs.push(d.clone());
            count += 1;
        }
    }
    let table = |p: &str| {
        format!("<{p}tableStyle name=\"{name}\" pivot=\"0\" table=\"0\" count=\"{count}\">{}</{p}tableStyle>",
            elements.replace("<tableStyleElement", &format!("<{p}tableStyleElement")))
    };
    match ss
        .unknown
        .iter_mut()
        .find(|u| u.xml.trim_start().starts_with("<tableStyles"))
    {
        Some(u) => {
            if let Some(x) = append_child(&u.xml, "tableStyles", table) {
                let n = x.matches("tableStyle ").count();
                u.xml = set_count(&x, "tableStyles", n);
            }
        }
        None => ss.unknown.push(bo_model::sheet::RawXml {
            after: "tableStyles".into(),
            xml: format!("<tableStyles count=\"1\">{}</tableStyles>", table("")),
        }),
    }
    // The element formats go to an extension of their own, which comes before the styles: the
    // desktop spreadsheet "repairs" the file otherwise.
    let ext_list = ss
        .unknown
        .iter()
        .position(|u| u.xml.trim_start().starts_with("<extLst"));
    let mut ext = ext_list.map_or_else(
        || "<extLst></extLst>".to_owned(),
        |i| ss.unknown[i].xml.clone(),
    );
    let (dxfs_uri, x, ns) = if style.timeline {
        (EXT_TIMELINE_DXFS, "x15", X15_NS)
    } else {
        (EXT_DXFS, "x14", X14_NS)
    };
    let base = dxfs_of(&ext, dxfs_uri).len();
    let (sel_ty, unsel_ty) = if style.timeline {
        ("selectedTimeBlock", "unselectedTimeBlock")
    } else {
        ("selectedItemWithData", "unselectedItemWithData")
    };
    let mut dxfs = String::new();
    let mut items = Vec::new();
    for (ty, d) in [(sel_ty, &style.selected), (unsel_ty, &style.unselected)] {
        if let Some(d) = d {
            items.push((ty, base + items.len()));
            write_dxf(&mut dxfs, d);
        }
    }
    if !items.is_empty() {
        let own = ext_range(&ext, dxfs_uri);
        let grown = own.clone().and_then(|r| {
            let one = append_child(&ext[r], "dxfs", |_| dxfs.clone())?;
            Some(set_count(&one, "dxfs", base + items.len()))
        });
        let (at, one) = if let (Some(r), Some(one)) = (own, grown) {
            (r, one)
        } else {
            let Some((_, end, q, false)) = find_element(&ext, "extLst") else {
                return Err("broken extensions");
            };
            let p = q.trim_end_matches("extLst");
            (end..end, format!(
                    "<{p}ext uri=\"{dxfs_uri}\" xmlns:{x}=\"{ns}\"><{x}:dxfs count=\"{}\">{dxfs}</{x}:dxfs></{p}ext>",
                    items.len()
                ))
        };
        ext.replace_range(at, &one);
    }
    // [MS-XLSX] x14:slicerStyle / x15:timelineStyle and its elements.
    let (list, one, uri, ns_decl, default) = if style.timeline {
        (
            "timelineStyles",
            "timelineStyle",
            EXT_TIMELINE_STYLES,
            format!("xmlns:x15=\"{X15_NS}\""),
            "defaultTimelineStyle=\"TimeSlicerStyleLight1\"",
        )
    } else {
        (
            "slicerStyles",
            "slicerStyle",
            EXT_SLICER_STYLES,
            format!("xmlns:x14=\"{X14_NS}\""),
            "defaultSlicerStyle=\"SlicerStyleLight1\"",
        )
    };
    let entry = |p: &str| {
        let mut s = format!("<{p}{one} name=\"{name}\">");
        if !items.is_empty() {
            let _ = write!(s, "<{p}{one}Elements>");
            for (ty, id) in &items {
                let _ = write!(s, "<{p}{one}Element type=\"{ty}\" dxfId=\"{id}\"/>");
            }
            let _ = write!(s, "</{p}{one}Elements>");
        }
        let _ = write!(s, "</{p}{one}>");
        s
    };
    ext = if let Some(x) = append_child(&ext, list, entry) {
        x
    } else {
        let pre = if style.timeline { "x15:" } else { "x14:" };
        let body = entry(pre);
        append_child(&ext, "extLst", |p| {
            format!(
                "<{p}ext uri=\"{uri}\" {ns_decl}><{pre}{list} {default}>{body}</{pre}{list}></{p}ext>"
            )
        })
        .unwrap_or(ext)
    };
    match ext_list {
        Some(i) => ss.unknown[i].xml = ext,
        None => ss.unknown.push(bo_model::sheet::RawXml {
            after: "extLst".into(),
            xml: ext,
        }),
    }
    ss.frame_styles = frame_styles(ss);
    Ok(())
}

#[cfg(test)]
mod frame_style_tests {
    use super::*;
    use bo_model::sheet::{FrameStyleParts, PatternFill, SheetColor};

    fn fill(rgb: &str) -> Dxf {
        Dxf {
            fill: Some(Fill::Pattern(PatternFill {
                pattern: Some("solid".into()),
                bg: Some(SheetColor::rgb(rgb)),
                ..PatternFill::default()
            })),
            ..Dxf::default()
        }
    }

    fn rgb_of(d: Option<&Dxf>) -> Option<String> {
        match d?.fill.as_ref()? {
            Fill::Pattern(p) => p.bg.as_ref()?.rgb.clone(),
            Fill::Gradient(_) => None,
        }
    }

    const PLAIN: &str = concat!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
        r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
        r#"<borders count="1"><border/></borders>"#,
        r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellXfs>"#,
        r#"</styleSheet>"#
    );

    /// A new slicer style and a new timeline style in a styles part that has no table styles and
    /// no extensions: written as [MS-XLSX] lays them out and read back with their formats.
    #[test]
    fn new_table_styles_are_written_and_read_back() {
        use bo_model::sheet::{TableStyleElementParts, TableStyleParts};
        let mut ss = read_styles(PLAIN.as_bytes(), "styles.xml").unwrap();
        let style = TableStyleParts {
            name: "Bảng & xanh".into(),
            pivot: false,
            pivot_only: false,
            elements: vec![
                TableStyleElementParts {
                    kind: "headerRow".into(),
                    size: 1,
                    dxf: Some(fill("1F4E79")),
                },
                TableStyleElementParts {
                    kind: "firstRowStripe".into(),
                    size: 2,
                    dxf: Some(fill("DDEBF7")),
                },
            ],
        };
        add_table_style(&mut ss, &style, true).unwrap();
        assert_eq!(
            add_table_style(&mut ss, &style, false),
            Err("style name in use")
        );
        let builtin = TableStyleParts {
            name: "TableStyleMedium2".into(),
            ..TableStyleParts::default()
        };
        assert!(add_table_style(&mut ss, &builtin, false).is_err());
        let xml = write_styles(&ss);
        assert!(
            xml.contains(r#"<tableStyle name="Bảng &amp; xanh" pivot="0" count="2"><tableStyleElement type="headerRow" dxfId="0"/><tableStyleElement type="firstRowStripe" size="2" dxfId="1"/></tableStyle>"#),
            "{xml}"
        );
        let back = read_styles(xml.as_bytes(), "styles.xml").unwrap();
        assert_eq!(back.table_styles, vec![style]);
        assert_eq!(default_table_style(&back).as_deref(), Some("Bảng & xanh"));
        assert_eq!(back.default_table_style.as_deref(), Some("Bảng & xanh"));
    }

    #[test]
    fn new_frame_styles_are_written_and_read_back() {
        let mut ss = read_styles(PLAIN.as_bytes(), "styles.xml").unwrap();
        let slicer = FrameStyleParts {
            name: "Kiểu của tôi".into(),
            timeline: false,
            whole: Some(fill("F2F2F2")),
            header: Some(fill("1F4E79")),
            selected: Some(fill("C00000")),
            unselected: Some(fill("FFF2CC")),
        };
        add_frame_style(&mut ss, &slicer).unwrap();
        let timeline = FrameStyleParts {
            name: "Dòng thời gian".into(),
            timeline: true,
            selected: Some(fill("548235")),
            ..FrameStyleParts::default()
        };
        add_frame_style(&mut ss, &timeline).unwrap();
        let xml = write_styles(&ss);
        for part in [
            r#"<tableStyles count="2"><tableStyle name="Kiểu của tôi" pivot="0" table="0" count="2"><tableStyleElement type="wholeTable" dxfId="0"/><tableStyleElement type="headerRow" dxfId="1"/></tableStyle><tableStyle name="Dòng thời gian" pivot="0" table="0" count="0"></tableStyle></tableStyles>"#,
            r#"<x14:dxfs count="2">"#,
            r#"<x15:dxfs count="1">"#,
            r#"<x14:slicerStyles defaultSlicerStyle="SlicerStyleLight1"><x14:slicerStyle name="Kiểu của tôi"><x14:slicerStyleElements><x14:slicerStyleElement type="selectedItemWithData" dxfId="0"/><x14:slicerStyleElement type="unselectedItemWithData" dxfId="1"/></x14:slicerStyleElements></x14:slicerStyle></x14:slicerStyles>"#,
            r#"<x15:timelineStyle name="Dòng thời gian"><x15:timelineStyleElements><x15:timelineStyleElement type="selectedTimeBlock" dxfId="0"/></x15:timelineStyleElements></x15:timelineStyle>"#,
        ] {
            assert!(xml.contains(part), "missing {part} in\n{xml}");
        }
        // The formats come before the styles that use them.
        for (dxfs, list) in [
            ("<x14:dxfs", "<x14:slicerStyles"),
            ("<x15:dxfs", "<x15:timelineStyles"),
        ] {
            assert!(xml.find(dxfs).unwrap() < xml.find(list).unwrap());
        }
        // The extension list comes after the table styles (CT_Stylesheet order).
        assert!(xml.find("<tableStyles").unwrap() < xml.find("<extLst").unwrap());
        let back = read_styles(xml.as_bytes(), "styles.xml").unwrap();
        assert_eq!(back.frame_styles.len(), 2);
        let s = &back.frame_styles[0];
        assert_eq!((s.name.as_str(), s.timeline), ("Kiểu của tôi", false));
        assert_eq!(rgb_of(s.whole.as_ref()).as_deref(), Some("FFF2F2F2"));
        assert_eq!(rgb_of(s.header.as_ref()).as_deref(), Some("FF1F4E79"));
        assert_eq!(rgb_of(s.selected.as_ref()).as_deref(), Some("FFC00000"));
        assert_eq!(rgb_of(s.unselected.as_ref()).as_deref(), Some("FFFFF2CC"));
        let t = &back.frame_styles[1];
        assert_eq!((t.name.as_str(), t.timeline), ("Dòng thời gian", true));
        assert_eq!(rgb_of(t.selected.as_ref()).as_deref(), Some("FF548235"));
        assert!(t.whole.is_none() && t.unselected.is_none());
        // Written again unchanged.
        assert_eq!(write_styles(&back), xml);
    }

    /// A new style joins the file's own: table style, extension formats and slicer style list
    /// grow, the indexes follow what is there; names in use and built-in names are refused.
    #[test]
    fn new_slicer_style_joins_the_files_styles() {
        let xml = concat!(
            r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
            r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
            r#"<borders count="1"><border/></borders>"#,
            r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellXfs>"#,
            r#"<dxfs count="1"><dxf><font><b/></font></dxf></dxfs>"#,
            r#"<tableStyles count="1"><tableStyle name="Mine" pivot="0" table="0" count="1">"#,
            r#"<tableStyleElement type="headerRow" dxfId="0"/></tableStyle></tableStyles>"#,
            r#"<extLst><ext uri="{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">"#,
            r#"<x14:slicerStyles defaultSlicerStyle="SlicerStyleLight1"><x14:slicerStyle name="Mine"><x14:slicerStyleElements>"#,
            r#"<x14:slicerStyleElement type="selectedItemWithData" dxfId="0"/>"#,
            r#"</x14:slicerStyleElements></x14:slicerStyle></x14:slicerStyles></ext>"#,
            r#"<ext uri="{46F421CA-312F-682f-3DD2-61675219B42D}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">"#,
            r#"<x14:dxfs count="1"><dxf><fill><patternFill><bgColor rgb="FFC00000"/></patternFill></fill></dxf>"#,
            r#"</x14:dxfs></ext></extLst></styleSheet>"#
        );
        let mut ss = read_styles(xml.as_bytes(), "styles.xml").unwrap();
        let mut new = FrameStyleParts {
            name: "Mine".into(),
            header: Some(fill("002060")),
            selected: Some(fill("00B050")),
            ..FrameStyleParts::default()
        };
        assert_eq!(add_frame_style(&mut ss, &new), Err("style name in use"));
        new.name = "SlicerStyleDark2".into();
        assert_eq!(add_frame_style(&mut ss, &new), Err("style name in use"));
        new.name = "  ".into();
        assert_eq!(add_frame_style(&mut ss, &new), Err("empty style name"));
        new.name = "Thứ hai".into();
        add_frame_style(&mut ss, &new).unwrap();
        let out = write_styles(&ss);
        for part in [
            r#"<dxfs count="2">"#,
            r#"<tableStyles count="2">"#,
            r#"<tableStyle name="Thứ hai" pivot="0" table="0" count="1"><tableStyleElement type="headerRow" dxfId="1"/></tableStyle></tableStyles>"#,
            r#"<x14:dxfs count="2">"#,
            r#"<x14:slicerStyle name="Thứ hai"><x14:slicerStyleElements><x14:slicerStyleElement type="selectedItemWithData" dxfId="1"/></x14:slicerStyleElements></x14:slicerStyle></x14:slicerStyles>"#,
        ] {
            assert!(out.contains(part), "missing {part} in\n{out}");
        }
        let back = read_styles(out.as_bytes(), "styles.xml").unwrap();
        let names: Vec<&str> = back.frame_styles.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Thứ hai"]);
        assert_eq!(
            rgb_of(back.frame_styles[1].selected.as_ref()).as_deref(),
            Some("FF00B050")
        );
        assert_eq!(
            rgb_of(back.frame_styles[0].selected.as_ref()).as_deref(),
            Some("FFC00000")
        );
    }

    /// A custom slicer style as [MS-XLSX] lays it out: the `tableStyle` (whole frame, header) in
    /// the main `dxfs`, the item formats in the `x14:dxfs` extension.
    #[test]
    fn custom_slicer_style_formats_are_found() {
        let xml = concat!(
            r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
            r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
            r#"<borders count="1"><border/></borders>"#,
            r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellXfs>"#,
            r#"<dxfs count="2"><dxf><font><b/><color rgb="FF203864"/></font></dxf>"#,
            r#"<dxf><border><left style="thin"><color rgb="FF70AD47"/></left></border></dxf></dxfs>"#,
            r#"<tableStyles count="1"><tableStyle name="Mine" pivot="0" table="0" count="2">"#,
            r#"<tableStyleElement type="wholeTable" dxfId="1"/><tableStyleElement type="headerRow" dxfId="0"/>"#,
            r#"</tableStyle></tableStyles>"#,
            r#"<extLst><ext uri="{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">"#,
            r#"<x14:slicerStyles defaultSlicerStyle="SlicerStyleLight1"><x14:slicerStyle name="Mine"><x14:slicerStyleElements>"#,
            r#"<x14:slicerStyleElement type="selectedItemWithData" dxfId="0"/>"#,
            r#"<x14:slicerStyleElement type="unselectedItemWithData" dxfId="1"/>"#,
            r#"</x14:slicerStyleElements></x14:slicerStyle></x14:slicerStyles></ext>"#,
            r#"<ext uri="{46F421CA-312F-682f-3DD2-61675219B42D}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">"#,
            r#"<x14:dxfs count="2"><dxf><fill><patternFill><bgColor rgb="FFC00000"/></patternFill></fill></dxf>"#,
            r#"<dxf><font><color rgb="FF7F7F7F"/></font></dxf></x14:dxfs></ext></extLst></styleSheet>"#
        );
        let ss = read_styles(xml.as_bytes(), "styles.xml").unwrap();
        let styles = frame_styles(&ss);
        assert_eq!(styles.len(), 1);
        let s = &styles[0];
        assert_eq!((s.name.as_str(), s.timeline), ("Mine", false));
        let header = s.header.as_ref().and_then(|d| d.font.as_ref()).unwrap();
        assert!(header.bold);
        assert_eq!(
            header.color.as_ref().and_then(|c| c.rgb.as_deref()),
            Some("FF203864")
        );
        let edge = &s
            .whole
            .as_ref()
            .and_then(|d| d.border.as_ref())
            .unwrap()
            .left;
        assert_eq!(
            edge.color.as_ref().and_then(|c| c.rgb.as_deref()),
            Some("FF70AD47")
        );
        let Some(Fill::Pattern(p)) = s.selected.as_ref().and_then(|d| d.fill.as_ref()) else {
            panic!("selected item fill");
        };
        assert_eq!(
            p.bg.as_ref().and_then(|c| c.rgb.as_deref()),
            Some("FFC00000")
        );
        assert!(s
            .unselected
            .as_ref()
            .and_then(|d| d.font.as_ref())
            .is_some());
        // The styles part is written back with the custom style untouched.
        let back = write_styles(&ss);
        assert!(back.contains(r#"<x14:slicerStyle name="Mine">"#));
        assert!(back.contains(r#"<tableStyle name="Mine""#));
    }
}
