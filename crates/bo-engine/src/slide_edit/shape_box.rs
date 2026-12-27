//! The Format Shape pane: what it shows of the selection (`shapeFormat`), and the box of a shape
//! set to numbers (`setShapeBox`; §20.1.7.6 xfrm). Paint is set by [`super::shape_paint`].

use super::geom::{find, place_slide, BoxR};
use super::ops::{self, Tx};
use super::shape_paint::{
    read_effects, read_fill, read_line, read_text_box, shown, PaintEffect, PaintFill, PaintLine,
    PaintTextBox,
};
use super::{apply_box, node_clone, refuse, SlideSel, R};
use bo_drawingml::color::{resolve, ColorContext};
use bo_model::slide::{
    Fill, Presentation, Shape, ShapeNode, ShapeProps, ShapeStyle, StyleRef, TextRun, XmlElement,
    XmlNode,
};
use bo_pptx::inherit::{chain, clr_map_of, effective_body, theme_of, Level};
use serde::{Deserialize, Serialize};

/// Box of a shape before its rotation: points from the slide's corner, degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeBox {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
    /// Clockwise rotation.
    pub rot: f64,
}

/// Answer of `shapeFormat`: the first selected shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeFormat {
    /// Shape id.
    pub id: u32,
    /// Its box.
    #[serde(rename = "box")]
    pub b: ShapeBox,
    /// Fill, of the shape itself or of its style.
    pub fill: PaintFill,
    /// Outline, likewise.
    pub line: PaintLine,
    /// Effects, likewise.
    pub effects: Vec<PaintEffect>,
    /// Fill and outline of its text.
    pub text: Option<TextPaint>,
    /// Its text box.
    pub text_box: Option<PaintTextBox>,
    /// §20.1.10.47 ST_PresetCameraType of its 3-D rotation.
    pub rotation3d: Option<String>,
    /// Its 3-D look.
    pub three_d: super::solid::ThreeD,
    /// Effects of its text: those of the first letters.
    pub text_effects: Vec<PaintEffect>,
    /// 3-D look of its text.
    pub text_three_d: super::solid::ThreeD,
    /// Camera of its text, when it is not the front one.
    pub text_rotation3d: Option<String>,
    /// It is a table: `text` is that of its cells.
    pub table: bool,
    /// The shape can be filled (not a picture, a table, …).
    pub fillable: bool,
    /// It can have an outline and effects of its own.
    pub lineable: bool,
    /// Alternative text (`cNvPr@descr`).
    pub descr: String,
    /// It needs none ([MS-ODRAWXML] `adec:decorative`).
    pub decorative: bool,
    /// Its proportions are kept.
    pub lock_aspect: bool,
    /// Mirrored left to right, top to bottom (`a:xfrm@flipH`, `@flipV`).
    pub flip: [bool; 2],
    /// A picture: width and height it has in its file at 96 pixels per inch, without the parts
    /// cropped away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<[f64; 2]>,
}

/// Paint of text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextPaint {
    /// Fill.
    pub fill: PaintFill,
    /// Outline.
    pub line: PaintLine,
}

/// Fill and outline where the text starts, a colour of the shape's style included.
fn text_paint(pres: &Presentation, slide: usize, s: &Shape, cx: &ColorContext<'_>) -> TextPaint {
    let (fill, line) = super::text_fill_line(pres, slide, s);
    // §20.1.4.1.17 fontRef: the style colours text that has no colour of its own.
    let own = s.text.as_ref().and_then(|t| {
        let p = t.paragraphs.first()?;
        p.runs
            .iter()
            .find_map(|r| match r {
                TextRun::Run { props, .. } => Some(props.fill.clone()),
                _ => None,
            })
            .unwrap_or_else(|| p.end_props.as_ref().and_then(|e| e.fill.clone()))
    });
    let styled = s
        .style
        .as_ref()
        .and_then(|st| st.font_ref.color.clone())
        .filter(|_| own.is_none())
        .map(Fill::Solid);
    let line_fill = read_fill(line.as_ref().and_then(|l| l.fill.as_ref()), cx);
    TextPaint {
        fill: read_fill(styled.as_ref().or(fill.as_ref()), cx),
        line: read_line(line.as_ref(), None, line_fill),
    }
}

/// What the Format Shape pane shows of the selection.
/// The text is that of the shape, or of the first of the selected cells of a table.
pub fn shape_format(
    pres: &Presentation,
    sel: &SlideSel,
    cells: Option<super::table::TableSel>,
) -> Option<ShapeFormat> {
    let id = *sel.ids.first()?;
    let placed = place_slide(pres, sel.slide);
    let p = find(&placed, id)?;
    let node = shown(pres, sel.slide, &p.path)?;
    let level = Level::Slide(sel.slide);
    let theme = theme_of(pres, level);
    let map = clr_map_of(pres, level);
    let (props, style): (Option<&ShapeProps>, Option<&ShapeStyle>) = match node {
        ShapeNode::Shape(s) => (Some(&s.props), s.style.as_ref()),
        ShapeNode::Picture(x) => (Some(&x.props), x.style.as_ref()),
        ShapeNode::Connector(c) => (Some(&c.props), c.style.as_ref()),
        _ => (None, None),
    };
    let context = |ph_clr| ColorContext {
        theme,
        clr_map: &map,
        ph_clr,
    };
    let plain = context(None);
    // §20.1.4.2.10 fillRef, §20.1.4.2.19 lnRef: the theme's style where the shape sets none.
    let formats = theme.map(|t| &t.formats);
    let from_theme = |idx: u32| (idx as usize).checked_sub(1);
    let styled = |r: Option<&StyleRef>| {
        context(r.and_then(|r| r.color.as_ref()).map(|c| resolve(c, &plain)))
    };
    let fill_ref = style.map(|s| &s.fill_ref);
    let shape = match node {
        ShapeNode::Shape(s) => Some(s),
        _ => None,
    };
    let fill = match (shape, props.and_then(|p| p.fill.as_ref())) {
        (None, _) => PaintFill::None,
        (_, Some(f)) => read_fill(Some(f), &plain),
        _ => {
            let f = fill_ref
                .and_then(|r| from_theme(r.idx))
                .and_then(|i| formats?.fill_styles.get(i));
            read_fill(f, &styled(fill_ref))
        }
    };
    let own_line = props.and_then(|p| p.line.as_ref());
    let ln_ref = style.map(|s| &s.ln_ref);
    let theme_line = ln_ref
        .and_then(|r| from_theme(r.idx))
        .and_then(|i| formats?.line_styles.get(i));
    let line_fill = match own_line.and_then(|l| l.fill.as_ref()) {
        Some(f) => read_fill(Some(f), &plain),
        None => read_fill(theme_line.and_then(|l| l.fill.as_ref()), &styled(ln_ref)),
    };
    let camera = props.and_then(|p| {
        let scene = p.extra.iter().find(|e| e.xml.local() == "scene3d")?;
        let cam = scene.xml.elements().find(|e| e.local() == "camera")?;
        cam.attr("prst").map(str::to_owned)
    });
    let cell = match node {
        ShapeNode::Frame(_) => super::table_cmds::cells_of(pres, sel, cells)
            .and_then(|s| super::table_cmds::first_text(pres, sel.slide, s)),
        _ => None,
    };
    let look = super::text_fx::read(
        shape.and_then(|s| s.text.as_ref()).or(cell.as_ref()),
        &plain,
    );
    let cell_paint = cell.as_ref().map(|tb| {
        let rp = super::text_fx::first_run(tb);
        // Text without a colour of its own has that of the table style; the pane shows black.
        let auto = Fill::Solid(bo_model::slide::Color::srgb(0));
        let own = rp.and_then(|r| r.fill.as_ref()).unwrap_or(&auto);
        let line = rp.and_then(|r| r.line.as_ref());
        TextPaint {
            fill: read_fill(Some(own), &plain),
            line: read_line(
                line,
                None,
                read_fill(line.and_then(|l| l.fill.as_ref()), &plain),
            ),
        }
    });
    Some(ShapeFormat {
        id,
        b: ShapeBox {
            x: p.b.cx - p.b.w / 2.0,
            y: p.b.cy - p.b.h / 2.0,
            w: p.b.w,
            h: p.b.h,
            rot: p.b.rot,
        },
        fill,
        line: read_line(own_line, theme_line, line_fill),
        effects: read_effects(props.and_then(|p| p.effects.as_ref()), style, &plain),
        text: shape
            .filter(|s| s.text.is_some())
            .map(|s| text_paint(pres, sel.slide, s, &plain))
            .or(cell_paint),
        text_box: shape.map(|s| read_text_box(&effective_body(&chain(pres, level, s)))),
        rotation3d: camera.filter(|c| c != "orthographicFront"),
        three_d: super::solid::read(props, &plain),
        text_effects: look.effects,
        text_three_d: look.three_d,
        text_rotation3d: look.camera,
        table: cell.is_some(),
        fillable: shape.is_some(),
        lineable: props.is_some(),
        descr: node
            .nv()
            .and_then(|nv| nv.descr.clone())
            .unwrap_or_default(),
        decorative: node.nv().is_some_and(super::shape_props::is_decorative),
        lock_aspect: ops::node_at(pres, sel.slide, &p.path).is_some_and(aspect_locked),
        flip: super::geom::node_xfrm(pres, sel.slide, node)
            .map(|x| [x.flip_h, x.flip_v].map(Option::unwrap_or_default))
            .unwrap_or_default(),
        original: match node {
            ShapeNode::Picture(x) => super::picture::info_of(pres, sel.slide, x).map(|i| {
                let [l, t, r, b] = i.crop.unwrap_or_default().map(|v| f64::from(v) / 100_000.0);
                [
                    f64::from(i.pixel_width) * 0.75 * (1.0 - l - r),
                    f64::from(i.pixel_height) * 0.75 * (1.0 - t - b),
                ]
            }),
            _ => None,
        },
    })
}

/// Elements that hold an object's locks (§20.1.2.2.34 spLocks and its siblings) and their parent.
fn lock_names(n: &ShapeNode) -> Option<(&'static str, &'static str)> {
    Some(match n {
        ShapeNode::Shape(_) => ("p:cNvSpPr", "a:spLocks"),
        ShapeNode::Picture(_) => ("p:cNvPicPr", "a:picLocks"),
        ShapeNode::Connector(_) => ("p:cNvCxnSpPr", "a:cxnSpLocks"),
        ShapeNode::Group(_) => ("p:cNvGrpSpPr", "a:grpSpLocks"),
        ShapeNode::Frame(_) => ("p:cNvGraphicFramePr", "a:graphicFrameLocks"),
        ShapeNode::Other(_) => return None,
    })
}

/// Its proportions are kept (`noChangeAspect`); those of a picture that does not say too.
pub fn aspect_locked(n: &ShapeNode) -> bool {
    lock_names(n)
        .zip(n.nv())
        .and_then(|((_, name), nv)| {
            nv.drawing_props
                .as_ref()?
                .child(name)?
                .attr("noChangeAspect")
        })
        .map_or(matches!(n, ShapeNode::Picture(_)), |v| {
            v == "1" || v == "true"
        })
}

/// `setLockAspect`.
pub(super) fn cmd_lock_aspect(tx: &mut Tx<'_>, sel: &SlideSel, on: bool) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let mut any = false;
    for id in &sel.ids {
        let Some(p) = find(&placed, *id) else {
            continue;
        };
        let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
        let Some((parent, name)) = lock_names(&n) else {
            continue;
        };
        let Some(nv) = super::shape_props::nv_mut(&mut n) else {
            continue;
        };
        let dp = nv
            .drawing_props
            .get_or_insert_with(|| XmlElement::new(parent));
        let is_locks = |k: &XmlNode| matches!(k, XmlNode::Element(e) if e.name == name);
        if !dp.children.iter().any(is_locks) {
            // The locks are the first child of every one of these elements.
            dp.children
                .insert(0, XmlNode::Element(XmlElement::new(name)));
        }
        for k in &mut dp.children {
            if let XmlNode::Element(e) = k {
                if e.name == name {
                    e.attrs.retain(|(k, _)| k != "noChangeAspect");
                    // A picture without the attribute is taken as locked: say so either way.
                    e.attrs
                        .push(("noChangeAspect".into(), if on { "1" } else { "0" }.into()));
                }
            }
        }
        tx.replace_node(sel.slide, &p.path, n)?;
        any = true;
    }
    if any {
        Ok(())
    } else {
        refuse("noSelection")
    }
}

/// `setShapeBox`.
pub(super) fn cmd_set_box(tx: &mut Tx<'_>, sel: &SlideSel, b: ShapeBox) -> R<()> {
    let [id] = sel.ids.as_slice() else {
        return refuse("noSelection");
    };
    let ok = |v: f64| v.is_finite() && v.abs() <= 10_000.0;
    if ![b.x, b.y, b.w, b.h, b.rot].into_iter().all(ok) || b.w < 0.0 || b.h < 0.0 {
        return refuse("badBox");
    }
    let placed = place_slide(tx.pres, sel.slide);
    let Some(p) = find(&placed, *id) else {
        return refuse("noShape");
    };
    let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
    let to = BoxR {
        cx: b.x + b.w / 2.0,
        cy: b.y + b.h / 2.0,
        w: b.w,
        h: b.h,
        rot: b.rot.rem_euclid(360.0),
    };
    apply_box(tx.pres, sel.slide, &mut n, p, &to);
    tx.replace_node(sel.slide, &p.path, n)?;
    Ok(())
}
