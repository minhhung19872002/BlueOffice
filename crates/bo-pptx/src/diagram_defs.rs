//! Definition parts of a diagram drawn here (ECMA-376 Part 1, §21.4): layout, quick style and
//! colours. Spreadsheet programs draw a diagram from these parts alone and pass over the drawing
//! part, so they say where every shape is, which text it has and how it looks: a `composite`
//! layout with one layout node per shape, placed by its share of the frame.

use crate::diagram_layout::looks::{style_of, Depth};
use crate::diagram_layout::{bullets, srgb, DiagramNode};
use crate::diagram_rules::Labels;
use std::fmt::Write as _;

/// §21.4.2.27 shape of a layout node without one.
pub(crate) const NO_SHAPE: &str = r#"<dgm:shape r:blip=""><dgm:adjLst/></dgm:shape>"#;

/// A shape as it is drawn.
#[derive(Clone, Default)]
pub(crate) struct Drawn {
    /// (x, y, w, h) EMU in the frame.
    pub rect: (i64, i64, i64, i64),
    /// Preset geometry.
    pub prst: String,
    /// Rotation in 60000ths of a degree.
    pub rot: i64,
    /// Mirrored left to right.
    pub flip: bool,
    /// Fill colour (XML of a colour element); `None`: no fill.
    pub fill: Option<String>,
    /// Outline colour; `None`: no outline.
    pub line: Option<String>,
    /// Outline width in EMU.
    pub line_w: i64,
    /// Text colour; `None`: that of the style.
    pub ink: Option<String>,
    /// Style label in the definitions of other producers.
    pub label: Option<&'static str>,
    /// Index in reading order of the node the shape belongs to.
    pub node: Option<usize>,
    /// A node of a tree: it shows its own text only.
    pub tree: bool,
    /// Text lines.
    pub text: Vec<String>,
    /// Size of the first line in points.
    pub size: i64,
    /// Text at the left instead of centred.
    pub left: bool,
    /// The picture fill (`a:blipFill`) of a picture frame.
    pub picture: Option<String>,
    /// Effects and solid of the look.
    pub depth: Depth,
}

/// The shapes as the definitions have them. A thin bar at an angle becomes a line: a layout sizes a
/// turned shape by the box around it, which says too little about a thin one.
pub(crate) fn defined(drawn: Vec<Drawn>) -> Vec<Drawn> {
    drawn
        .into_iter()
        .map(|mut d| {
            let (x, y, w, h) = d.rect;
            if d.prst == "rect" && d.rot != 0 && h * 8 < w && d.text.is_empty() {
                let turn = (d.rot as f64 / 60_000.0).to_radians();
                let (dx, dy) = (w as f64 * turn.cos(), w as f64 * turn.sin());
                let (cx, cy) = (dx.abs().round() as i64, dy.abs().round() as i64);
                d.rect = (x + (w - cx) / 2, y + (h - cy) / 2, cx, cy);
                // §21.4.7.57 ST_ShapeType: a line down, or up to the right.
                let up = cx > 0 && cy > 0 && (dx < 0.0) != (dy < 0.0);
                d.prst = if up { "lineInv" } else { "line" }.to_owned();
                d.rot = 0;
                d.line = d.fill.take().or(d.line);
                d.line_w = h;
                d.label = Some("parChTrans1D2");
            }
            d
        })
        .collect()
}

/// The style label of every shape. With `standard` those other producers' definitions have.
pub(crate) fn labels(drawn: &[Drawn], standard: bool) -> Vec<String> {
    if standard {
        let of = |d: &Drawn| d.label.unwrap_or("sibTrans2D1").to_owned();
        return drawn.iter().map(of).collect();
    }
    // Shapes that look the same share one.
    let look = |d: &Drawn| {
        (
            d.fill.clone(),
            d.line.clone(),
            d.line_w,
            d.ink.clone(),
            d.depth,
        )
    };
    let mut seen = Vec::new();
    drawn
        .iter()
        .map(|d| {
            let l = look(d);
            let i = seen.iter().position(|s| *s == l).unwrap_or_else(|| {
                seen.push(l);
                seen.len() - 1
            });
            format!("blue{}", i + 1)
        })
        .collect()
}

/// Where a node is in the tree: for every level its place (from 1) among its siblings and the
/// element type it is counted in (§21.4.7.24 ST_ElementType).
fn path(nodes: &[DiagramNode], at: usize) -> Option<Vec<(usize, &'static str)>> {
    fn walk(
        nodes: &[DiagramNode],
        at: usize,
        next: &mut usize,
        path: &mut Vec<(usize, &'static str)>,
    ) -> bool {
        let mixed = nodes.iter().any(|n| n.assistant);
        let (mut assistants, mut others) = (0, 0);
        for n in nodes {
            let (count, kind) = match (mixed, n.assistant) {
                (false, _) => (&mut others, "node"),
                (true, false) => (&mut others, "nonAsst"),
                (true, true) => (&mut assistants, "asst"),
            };
            *count += 1;
            path.push((*count, kind));
            let me = *next;
            *next += 1;
            if me == at || walk(&n.children, at, next, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut out = Vec::new();
    walk(nodes, at, &mut 0, &mut out).then_some(out)
}

fn node_at<'a>(
    nodes: &'a [DiagramNode],
    path: &[(usize, &'static str)],
) -> Option<&'a DiagramNode> {
    let ((place, kind), rest) = path.split_first()?;
    let n = nodes
        .iter()
        .filter(|n| *kind == "node" || n.assistant == (*kind == "asst"))
        .nth(place - 1)?;
    if rest.is_empty() {
        Some(n)
    } else {
        node_at(&n.children, rest)
    }
}

/// The points whose text a shape has: `axis`, `ptType`, `st` and `cnt` of `dgm:presOf`
/// (§21.4.2.21), and whether they are sub-items only.
fn pres_of(nodes: &[DiagramNode], d: &Drawn) -> Option<(String, bool)> {
    if d.text.is_empty() {
        return None;
    }
    let mut p = path(nodes, d.node?)?;
    let n = node_at(nodes, &p)?;
    let below = !n.children.is_empty() && d.text == bullets(n);
    let alone = d.tree || (!n.children.is_empty() && d.text == n.text);
    let mut axis: Vec<&str> = vec!["ch"; p.len()];
    let mut cnt = vec!["1"; p.len()];
    if !alone {
        axis.push(if below { "des" } else { "desOrSelf" });
        cnt.push("0");
        p.push((1, "node"));
    }
    let list = |f: &dyn Fn(&(usize, &'static str)) -> String| {
        p.iter().map(f).collect::<Vec<_>>().join(" ")
    };
    Some((
        format!(
            r#" axis="{}" ptType="{}" st="{}" cnt="{}""#,
            axis.join(" "),
            list(&|(_, kind)| (*kind).to_owned()),
            list(&|(i, _)| i.to_string()),
            cnt.join(" ")
        ),
        below,
    ))
}

/// The box around a shape turned by `rot`: what a layout sizes (measured on the reference app).
fn around((x, y, w, h): (i64, i64, i64, i64), rot: i64) -> (i64, i64, i64, i64) {
    if rot % 10_800_000 == 0 {
        return (x, y, w, h);
    }
    let turn = (rot as f64 / 60_000.0).to_radians();
    let (c, s) = (turn.cos().abs(), turn.sin().abs());
    let cx = (w as f64 * c + h as f64 * s).round() as i64;
    let cy = (w as f64 * s + h as f64 * c).round() as i64;
    (x + (w - cx) / 2, y + (h - cy) / 2, cx, cy)
}

/// The constraints and the layout nodes (§21.4.2.19 layoutNode) of the shapes `drawn` in a
/// `w` × `h` frame.
pub(crate) fn placed(
    nodes: &[DiagramNode],
    drawn: &[Drawn],
    labels: &[String],
    (w, h): (i64, i64),
) -> (String, String) {
    let share = |v: i64, of: i64| v as f64 / of.max(1) as f64;
    let (mut places, mut shapes) = (String::new(), String::new());
    for (i, (d, label)) in drawn.iter().zip(labels).enumerate() {
        let name = format!("s{}", i + 1);
        // §21.4.2.27 shape has no mirroring: these are the same upside down, so half a turn does it.
        let rot = (d.rot + if d.flip { 10_800_000 } else { 0 }).rem_euclid(21_600_000);
        let (x, y, cx, cy) = around(d.rect, rot);
        // §21.4.2.8 constr: the place and size as shares of the frame.
        for (kind, of, v) in [
            ("l", "w", share(x, w)),
            ("t", "h", share(y, h)),
            ("w", "w", share(cx, w)),
            ("h", "h", share(cy, h)),
        ] {
            let _ = write!(
                places,
                r#"<dgm:constr type="{kind}" for="ch" forName="{name}" refType="{of}" fact="{v:.6}"/>"#
            );
        }
        let text = pres_of(nodes, d);
        let (alg, of, rules) = if let Some((of, below)) = &text {
            // Sub-items are drawn at 80 % of the size of the first line.
            let first = if *below {
                d.size as f64 * 0.8
            } else {
                d.size as f64
            };
            let _ = write!(
                places,
                r#"<dgm:constr type="primFontSz" for="ch" forName="{name}" val="{first}"/>"#
            );
            let algn = if d.left { "l" } else { "ctr" };
            // Upright text in a turned shape; the lines of sub-items alone have bullets, too.
            let first = if *below { "1" } else { "2" };
            (
                format!(
                    r#"<dgm:alg type="tx"><dgm:param type="parTxLTRAlign" val="{algn}"/><dgm:param type="shpTxLTRAlignCh" val="{algn}"/><dgm:param type="txAnchorVert" val="mid"/><dgm:param type="txAnchorVertCh" val="mid"/><dgm:param type="autoTxRot" val="upr"/><dgm:param type="stBulletLvl" val="{first}"/></dgm:alg>"#
                ),
                of.as_str(),
                // §21.4.2.24 rule: longer text gets smaller, down to 5 pt.
                r#"<dgm:ruleLst><dgm:rule type="primFontSz" val="5" fact="NaN" max="NaN"/></dgm:ruleLst>"#,
            )
        } else {
            (r#"<dgm:alg type="sp"/>"#.to_owned(), "", "<dgm:ruleLst/>")
        };
        // Sub-items get smaller together with the first line.
        let sizes = if text.is_some() {
            r#"<dgm:constrLst><dgm:constr type="secFontSz" refType="primFontSz" fact="0.8"/></dgm:constrLst>"#
        } else {
            "<dgm:constrLst/>"
        };
        let rot = if rot == 0 {
            String::new()
        } else {
            format!(r#" rot="{}""#, rot as f64 / 60_000.0)
        };
        let picture = if d.picture.is_some() {
            r#" blipPhldr="1""#
        } else {
            ""
        };
        let _ = write!(
            shapes,
            r#"<dgm:layoutNode name="{name}" styleLbl="{label}">{alg}<dgm:shape{rot} type="{}" r:blip=""{picture}><dgm:adjLst/></dgm:shape><dgm:presOf{of}/>{sizes}{rules}</dgm:layoutNode>"#,
            d.prst
        );
    }
    (places, shapes)
}

/// The root of the layout definition with these constraints and layout nodes.
pub(crate) fn root_node(places: &str, shapes: &str) -> String {
    format!(
        r#"<dgm:layoutNode name="diagram"><dgm:varLst/><dgm:alg type="composite"/>{NO_SHAPE}<dgm:presOf/>{places}<dgm:ruleLst/>{shapes}</dgm:layoutNode>"#
    )
}

/// Shapes with the looks the rules need under `names`, for the labels the drawing has none of:
/// items in the colours `tones` in turn (`outline`: as coloured frames), grey arrows and lines.
pub(crate) fn ruled(
    drawn: &[Drawn],
    labels: &[String],
    names: &Labels,
    tones: &[String],
    outline: bool,
) -> (Vec<Drawn>, Vec<String>) {
    let white = || Some(srgb("FFFFFF"));
    let node = drawn.iter().find(|d| d.node.is_some());
    let line_w = node.map_or(12_700, |d| d.line_w);
    let depth = node.map(|d| d.depth).unwrap_or_default();
    let mut out = (Vec::new(), Vec::new());
    let mut add = |name: &str, d: Drawn| {
        if !labels.iter().any(|l| l == name) {
            out.0.push(d);
            out.1.push(name.to_owned());
        }
    };
    // The boxes below a tree's root have the root's colour; with several roots a label can only
    // follow the first.
    for (name, tones) in [
        (names.item, tones),
        (names.lower, &tones[..tones.len().min(1)]),
    ] {
        for tone in tones {
            let tone = || Some(tone.clone());
            let (fill, line, ink) = if outline {
                (white(), tone(), tone())
            } else {
                (tone(), white(), white())
            };
            add(
                name,
                Drawn {
                    fill,
                    line,
                    line_w,
                    ink,
                    depth,
                    ..Drawn::default()
                },
            );
        }
    }
    let grey = |fill: Option<String>, line: Option<String>| Drawn {
        fill,
        line,
        line_w: 12_700,
        ..Drawn::default()
    };
    add(names.arrow, grey(Some(srgb("A6A6A6")), white()));
    add(names.link, grey(None, Some(srgb("7F7F7F"))));
    out
}

/// The shapes of every label, in the order of the labels.
fn by_label<'a>(drawn: &'a [Drawn], labels: &'a [String]) -> Vec<(&'a str, Vec<&'a Drawn>)> {
    let mut out: Vec<(&str, Vec<&Drawn>)> = Vec::new();
    for (d, l) in drawn.iter().zip(labels) {
        match out.iter_mut().find(|(name, _)| name == l) {
            Some((_, list)) => list.push(d),
            None => out.push((l, vec![d])),
        }
    }
    out
}

/// The labels of the quick style part (§21.4.5.10 styleLbl): flat fills, lines by their width.
pub(crate) fn style_labels(drawn: &[Drawn], labels: &[String]) -> String {
    let mut out = String::new();
    for (name, list) in by_label(drawn, labels) {
        // The line styles of a theme are thin, medium and thick (§20.1.4.1.21 lnStyleLst).
        let line = match list.first().map_or(0, |d| d.line_w) {
            w if w > 19_050 => 3,
            w if w > 9_525 => 2,
            _ => 1,
        };
        let (fill, effect, scene) = style_of(list.first().copied());
        let none = r#"<a:scrgbClr r="0" g="0" b="0"/>"#;
        let _ = write!(
            out,
            r#"<dgm:styleLbl name="{name}">{scene}<dgm:txPr/><dgm:style><a:lnRef idx="{line}">{none}</a:lnRef><a:fillRef idx="{fill}">{none}</a:fillRef><a:effectRef idx="{effect}">{none}</a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></dgm:style></dgm:styleLbl>"#
        );
    }
    out
}

/// The labels of the colours part (§21.4.4.12 styleLbl): the colours of their shapes in turn.
pub(crate) fn color_labels(drawn: &[Drawn], labels: &[String]) -> String {
    // No fill and no line are colours nobody sees.
    let clear = r#"<a:srgbClr val="FFFFFF"><a:alpha val="0"/></a:srgbClr>"#;
    let mut out = String::new();
    for (name, list) in by_label(drawn, labels) {
        let colors = |tag: &str, of: &dyn Fn(&Drawn) -> String| {
            let mut all: Vec<String> = list.iter().map(|d| of(d)).collect();
            if all.iter().all(|c| *c == all[0]) {
                all.truncate(1);
            }
            format!(r#"<dgm:{tag} meth="repeat">{}</dgm:{tag}>"#, all.concat())
        };
        let or_clear = |c: &Option<String>| c.clone().unwrap_or_else(|| clear.to_owned());
        let _ = write!(
            out,
            r#"<dgm:styleLbl name="{name}">{}{}<dgm:effectClrLst/><dgm:txLinClrLst/>{}<dgm:txEffectClrLst/></dgm:styleLbl>"#,
            colors("fillClrLst", &|d| or_clear(&d.fill)),
            colors("linClrLst", &|d| or_clear(&d.line)),
            colors("txFillClrLst", &|d| d
                .ink
                .clone()
                .unwrap_or_else(|| srgb("FFFFFF")))
        );
    }
    out
}

/// The presentation points (ST_PtType `pres`) of the picture frames and their connections: a
/// layout has room for a picture, the picture itself is in the shape properties of such a point.
pub(crate) fn picture_points(drawn: &[Drawn], doc: &str, layout_id: &str) -> (String, String) {
    let id = |n: usize| format!("{{B1E50FF3-0000-4000-8000-{n:012X}}}");
    let (mut pts, mut cxns) = (String::new(), String::new());
    let frames: Vec<_> = (drawn.iter().enumerate())
        .filter_map(|(i, d)| Some((i, d.picture.as_ref()?)))
        .collect();
    if frames.is_empty() {
        return (pts, cxns);
    }
    let _ = write!(
        pts,
        r#"<dgm:pt modelId="{}" type="pres"><dgm:prSet presAssocID="{doc}" presName="diagram" presStyleCnt="0"/><dgm:spPr/></dgm:pt>"#,
        id(0)
    );
    let _ = write!(
        cxns,
        r#"<dgm:cxn modelId="{}" type="presOf" srcId="{doc}" destId="{}" srcOrd="0" destOrd="0" presId="{layout_id}"/>"#,
        id(1),
        id(0)
    );
    let count = frames.len();
    for (k, (i, fill)) in frames.into_iter().enumerate() {
        let (me, link) = (id(2 * k + 2), id(2 * k + 3));
        let _ = write!(
            pts,
            r#"<dgm:pt modelId="{me}" type="pres"><dgm:prSet presAssocID="{doc}" presName="s{}" presStyleIdx="{k}" presStyleCnt="{count}"/><dgm:spPr>{fill}</dgm:spPr></dgm:pt>"#,
            i + 1
        );
        let _ = write!(
            cxns,
            r#"<dgm:cxn modelId="{link}" type="presParOf" srcId="{}" destId="{me}" srcOrd="{i}" destOrd="0" presId="{layout_id}"/>"#,
            id(0)
        );
    }
    (pts, cxns)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::diagram_layout::{
        self as dl, build_parts, DiagramNode, Fill, Layout, Look, Palette,
    };
    use bo_model::slide::{XmlElement, XmlNode};

    fn node(text: &str, children: Vec<DiagramNode>) -> DiagramNode {
        DiagramNode {
            text: vec![text.into()],
            children,
            ..DiagramNode::default()
        }
    }

    fn sample() -> Vec<DiagramNode> {
        let mut nodes = vec![
            node(
                "One",
                vec![
                    node("Aide", vec![]),
                    node("A", vec![node("A1", vec![])]),
                    node("B", vec![]),
                ],
            ),
            node("Two", vec![]),
            node("Three", vec![node("C", vec![])]),
        ];
        nodes[0].children[0].assistant = true;
        nodes[1].picture = Some("rId1".into());
        nodes
    }

    fn all<'a>(e: &'a XmlElement, name: &str, out: &mut Vec<&'a XmlElement>) {
        if e.name == name {
            out.push(e);
        }
        for c in &e.children {
            if let XmlNode::Element(c) = c {
                all(c, name, out);
            }
        }
    }

    fn find<'a>(e: &'a XmlElement, name: &str) -> Vec<&'a XmlElement> {
        let mut out = Vec::new();
        all(e, name, &mut out);
        out
    }

    fn text(e: &XmlElement) -> Vec<String> {
        let line = |p: &&XmlElement| {
            find(p, "a:t")
                .iter()
                .flat_map(|t| &t.children)
                .filter_map(|c| match c {
                    XmlNode::Text(t) => Some(t.as_str()),
                    XmlNode::Element(_) => None,
                })
                .collect::<String>()
        };
        find(e, "a:p").iter().map(line).collect()
    }

    /// All items below `n` in reading order.
    fn below<'a>(n: &'a DiagramNode, out: &mut Vec<&'a DiagramNode>) {
        for c in &n.children {
            out.push(c);
            below(c, out);
        }
    }

    /// The nodes `presOf` names, as a program reads it: one step of the lists after the other.
    fn walk<'a>(nodes: &'a [DiagramNode], pres_of: &XmlElement) -> Vec<&'a DiagramNode> {
        let list = |a: &str| -> Vec<String> {
            let v = pres_of.attr(a).unwrap_or_default();
            v.split_whitespace().map(str::to_owned).collect()
        };
        let (axis, kind, st, cnt) = (list("axis"), list("ptType"), list("st"), list("cnt"));
        assert_eq!([kind.len(), st.len(), cnt.len()], [axis.len(); 3]);
        let mut at: Vec<&DiagramNode> = Vec::new();
        for (i, a) in axis.iter().enumerate() {
            let mut next: Vec<&DiagramNode> = match a.as_str() {
                "ch" if i == 0 => nodes.iter().collect(),
                "ch" => at.iter().flat_map(|n| &n.children).collect(),
                _ => {
                    let mut out = Vec::new();
                    for n in &at {
                        if a == "desOrSelf" {
                            out.push(*n);
                        }
                        below(n, &mut out);
                    }
                    out
                }
            };
            next.retain(|n| match kind[i].as_str() {
                "asst" => n.assistant,
                "nonAsst" => !n.assistant,
                _ => true,
            });
            let (st, cnt): (usize, usize) = (st[i].parse().unwrap(), cnt[i].parse().unwrap());
            let cnt = if cnt == 0 { usize::MAX } else { cnt };
            at = next.into_iter().skip(st - 1).take(cnt).collect();
        }
        at
    }

    /// The content that counts while the diagram has `ch` items, `des` with all below them
    /// (§21.4.2.7 choose): `choose` elements replaced by the branch a program takes.
    fn taken(e: &XmlElement, ch: usize, des: usize) -> XmlElement {
        let mut out = e.clone();
        out.children.clear();
        for (k, v) in &mut out.attrs {
            // The names of the places for another number of items begin with it: `a4s1`.
            if ["name", "forName", "refForName"].contains(&k.as_str()) {
                let own = v.trim_start_matches(['a', 'b']);
                let own = own.trim_start_matches(|c: char| c.is_ascii_digit());
                if own.starts_with('s') && own.len() < v.len() {
                    *v = own.to_owned();
                }
            }
        }
        for c in &e.children {
            match c {
                XmlNode::Element(c) if c.name == "dgm:choose" => {
                    let branch = c.children.iter().find_map(|b| match b {
                        XmlNode::Element(b) if b.name == "dgm:else" => Some(b),
                        XmlNode::Element(b) => {
                            let n = match b.attr("axis").unwrap() {
                                "ch" => ch,
                                "des" => des,
                                "ch ch" => des - ch,
                                a => panic!("{a}"),
                            };
                            let v: usize = b.attr("val").unwrap().parse().unwrap();
                            let met = match b.attr("op").unwrap() {
                                "equ" => n == v,
                                "gte" => n >= v,
                                o => panic!("{o}"),
                            };
                            met.then_some(b)
                        }
                        XmlNode::Text(_) => None,
                    });
                    out.children
                        .extend(taken(branch.unwrap(), ch, des).children);
                }
                XmlNode::Element(c) => out.children.push(XmlNode::Element(taken(c, ch, des))),
                XmlNode::Text(_) => out.children.push(c.clone()),
            }
        }
        out
    }

    /// §21.4.2.19: no name of a layout node is there twice.
    fn names_are_unique(def: &XmlElement) {
        let nodes = find(def, "dgm:layoutNode");
        let mut names: Vec<_> = nodes.iter().filter_map(|n| n.attr("name")).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    /// With any number of items every name is there once, and what the constraints name is there:
    /// nodes and style labels.
    fn rules_are_sound(def: &XmlElement, colors: &XmlElement, style: &XmlElement, layout: Layout) {
        let names = |tag: &str, a: &str, of: &XmlElement| -> Vec<String> {
            let all = find(of, tag).into_iter();
            all.filter_map(|e| e.attr(a).map(str::to_owned)).collect()
        };
        for (ch, des) in (1..=12).flat_map(|n| [(n, n), (n, 2 * n), (n, 8)]) {
            if des < ch {
                continue;
            }
            let def = taken(def, ch, des);
            let nodes = names("dgm:layoutNode", "name", &def);
            let once: std::collections::BTreeSet<_> = nodes.iter().collect();
            assert_eq!(once.len(), nodes.len(), "{layout:?}");
            for a in ["forName", "refForName"] {
                for n in names("dgm:constr", a, &def) {
                    assert!(nodes.contains(&n), "{layout:?} {ch} {n}");
                }
            }
            for l in names("dgm:layoutNode", "styleLbl", &def) {
                for of in [colors, style] {
                    assert!(names("dgm:styleLbl", "name", of).contains(&l), "{l}");
                }
            }
        }
    }

    // §21.4.2.7 choose: an item more or less in another program has its own place, the one this
    // module gives it; far more items than usual stand in rows.
    #[test]
    fn every_number_of_items_has_its_places() {
        let size = (6_000_000, 3_000_000);
        for layout in dl::Layout::ALL {
            let def = |n: usize| {
                let nodes: Vec<_> = (0..n)
                    .map(|i| node(["One", "Two", "Three"].get(i).unwrap_or(&"Text"), vec![]))
                    .collect();
                let p = build_parts(&nodes, layout, Look::default(), size, "rId5");
                bo_drawingml::dom::parse(&p.layout, "/p.xml").unwrap()
            };
            let three = def(3);
            names_are_unique(&three);
            let ruled = |e: &XmlElement| {
                let nodes = find(e, "dgm:layoutNode");
                let is_rules =
                    |n: &&XmlElement| n.attr("name").is_some_and(|n| n.starts_with("rules"));
                nodes.iter().any(is_rules)
            };
            for n in [1, 2, 4, 5, 9] {
                let more = taken(&three, n, n);
                assert_eq!(
                    ruled(&more),
                    crate::diagram_rules::has(layout),
                    "{layout:?}"
                );
                if !ruled(&more) {
                    let texts = |e: &XmlElement| -> Vec<(String, String)> {
                        let all = find(e, "dgm:layoutNode");
                        let of = |b: &&XmlElement| {
                            let p = find(b, "dgm:presOf")[0];
                            let a = |k: &str| p.attr(k).unwrap_or_default().to_owned();
                            (a("axis"), a("st"))
                        };
                        all[1..].iter().map(of).collect()
                    };
                    assert_eq!(texts(&more), texts(&taken(&def(n), n, n)), "{layout:?} {n}");
                    assert_eq!(
                        find(&more, "dgm:constr"),
                        find(&taken(&def(n), n, n), "dgm:constr"),
                        "{layout:?} {n}"
                    );
                }
            }
            assert!(ruled(&taken(&three, 10, 10)), "{layout:?}");
            // An item below one of them shows, too.
            let below = taken(&three, 3, 4);
            if !ruled(&below) {
                let shown = find(&below, "dgm:presOf");
                let last =
                    |p: &&XmlElement| p.attr("axis")?.split(' ').next_back().map(str::to_owned);
                assert!(
                    shown.iter().filter_map(last).any(|a| a.starts_with("des")),
                    "{layout:?}"
                );
            }
        }
    }

    // ECMA-376 Part 1, §21.4.2 layoutDef, §21.4.4 colorsDef, §21.4.5 styleDef: the definitions
    // alone give the shapes of the drawing part: place, geometry, colours and text.
    #[test]
    fn the_definitions_say_what_the_drawing_shows() {
        let (w, h) = (6_000_000_i64, 3_000_000_i64);
        let nodes = sample();
        for layout in dl::Layout::ALL {
            for (fill, rtl) in [(Fill::Solid, false), (Fill::Outline, true)] {
                let look = Look {
                    palette: Palette::Colorful,
                    fill,
                    rtl,
                };
                let p = build_parts(&nodes, layout, look, (w, h), "rId5");
                let part = |b: &[u8]| bo_drawingml::dom::parse(b, "/p.xml").unwrap();
                let (def, drawing) = (part(&p.layout), part(&p.drawing));
                let (colors, style) = (part(&p.colors), part(&p.style));
                let shapes = find(&drawing, "dsp:sp");
                rules_are_sound(&def, &colors, &style, layout);
                // The shapes as they are, without those for another number of items.
                let def = taken(&def, 3, 8);
                let mut boxes = find(&def, "dgm:layoutNode");
                boxes.retain(|b| {
                    let n = b.attr("name").and_then(|n| n.strip_prefix('s'));
                    n.is_some_and(|n| n.parse::<u32>().is_ok())
                });
                assert_eq!(shapes.len(), boxes.len(), "{layout:?}");
                let constr = find(&def, "dgm:constr");
                for (s, b) in shapes.iter().zip(&boxes) {
                    let name = b.attr("name").unwrap();
                    let share = |k: &str| -> f64 {
                        let c = constr
                            .iter()
                            .find(|c| c.attr("forName") == Some(name) && c.attr("type") == Some(k));
                        c.unwrap().attr("fact").unwrap().parse().unwrap()
                    };
                    let (off, ext) = (find(s, "a:off")[0], find(s, "a:ext")[0]);
                    let n =
                        |e: &XmlElement, a: &str| -> f64 { e.attr(a).unwrap().parse().unwrap() };
                    let (mut x, mut y) = (n(off, "x"), n(off, "y"));
                    let (mut cx, mut cy) = (n(ext, "cx"), n(ext, "cy"));
                    let turn = find(s, "a:xfrm")[0].attr("rot").unwrap_or("0");
                    let turn = turn.parse::<f64>().unwrap() / 60_000.0;
                    let (c, si) = (turn.to_radians().cos().abs(), turn.to_radians().sin().abs());
                    let bar = turn != 0.0 && cy * 8.0 < cx;
                    // A turned bar is a line from end to end, another shape has the box around it.
                    let thick = if bar { 0.0 } else { cy };
                    let (bw, bh) = (cx * c + thick * si, cx * si + thick * c);
                    (x, y) = (x + (cx - bw) / 2.0, y + (cy - bh) / 2.0);
                    (cx, cy) = (bw, bh);
                    for (k, of, v) in [("l", w, x), ("t", h, y), ("w", w, cx), ("h", h, cy)] {
                        assert!(
                            (share(k) * of as f64 - v).abs() < 7.0,
                            "{layout:?} {name} {k}"
                        );
                    }
                    let shape = find(b, "dgm:shape")[0];
                    if bar {
                        assert!(shape.attr("type").unwrap().starts_with("line"));
                        continue;
                    }
                    assert_eq!(shape.attr("type"), find(s, "a:prstGeom")[0].attr("prst"));
                    let picture = !find(s, "a:blip").is_empty();
                    assert_eq!(shape.attr("blipPhldr").is_some(), picture);
                    // The colours of the shape are those of its label.
                    let label = b.attr("styleLbl");
                    let of = |root: &XmlElement| -> Option<XmlElement> {
                        let l = find(root, "dgm:styleLbl");
                        l.into_iter().find(|l| l.attr("name") == label).cloned()
                    };
                    assert!(of(&style).is_some(), "{layout:?} {label:?}");
                    let c = of(&colors).unwrap();
                    let drawn = |e: &XmlElement, tag: &str| {
                        let fill = e.children.iter().find_map(|c| match c {
                            XmlNode::Element(f) if f.name == tag => Some(f),
                            _ => None,
                        });
                        fill.and_then(|f| {
                            Some(find(f, "a:srgbClr").first()?.attr("val")?.to_owned())
                        })
                    };
                    let listed = |list: &str| {
                        let e = find(find(&c, list)[0], "a:srgbClr")[0].clone();
                        (find(&e, "a:alpha").first().and_then(|a| a.attr("val")) != Some("0"))
                            .then(|| e.attr("val").unwrap().to_owned())
                    };
                    let props = find(s, "dsp:spPr")[0];
                    if !picture {
                        assert_eq!(listed("dgm:fillClrLst"), drawn(props, "a:solidFill"));
                    }
                    assert_eq!(
                        listed("dgm:linClrLst"),
                        drawn(find(s, "a:ln")[0], "a:solidFill")
                    );
                    // The same words, sub-items with a bullet of the program.
                    let want = text(s);
                    let pres = find(b, "dgm:presOf")[0];
                    assert_eq!(
                        want.is_empty(),
                        pres.attr("axis").is_none(),
                        "{layout:?} {name}"
                    );
                    if want.is_empty() {
                        continue;
                    }
                    let got: Vec<String> = walk(&nodes, pres)
                        .iter()
                        .map(|n| n.text[0].clone())
                        .collect();
                    for t in &want {
                        assert!(
                            got.iter().any(|g| g == t.trim_start_matches("• ")),
                            "{layout:?} {name}: {t} in {got:?}"
                        );
                    }
                    assert_eq!(
                        got[0],
                        want[0].trim_start_matches("• "),
                        "{layout:?} {name}"
                    );
                }
                // The picture is in a presentation point of its frame.
                let data = part(&p.data);
                let points = find(&data, "dgm:pt");
                let doc = points[0].attr("modelId");
                let framed: Vec<_> = (points.iter())
                    .filter(|p| !find(p, "a:blip").is_empty())
                    .filter(|p| find(p, "dgm:prSet")[0].attr("presAssocID") == doc)
                    .collect();
                let wants = layout.category() == dl::Category::Picture;
                assert_eq!(framed.len(), usize::from(wants), "{layout:?}");
                // Read again: the same nodes, layout and look.
                let (again, lo) = dl::parse_data_model(&p.data, "/d.xml").unwrap();
                assert_eq!(again, nodes);
                assert_eq!(dl::own_layout(lo.as_deref(), Some(&p.layout)), Some(layout));
                assert_eq!(dl::look_of(&p.data, "/d.xml"), look);
            }
        }
    }

    // §21.4.3.5 pt: a picture is in the properties of the node or of a presentation point of it.
    #[test]
    fn pictures_are_found_in_both_places() {
        let blip = r#"<dgm:spPr><a:blipFill><a:blip r:embed="rId7"/></a:blipFill></dgm:spPr>"#;
        let model = |node: &str, pres: &str| {
            format!(
                r#"<dgm:dataModel xmlns:dgm="{}" xmlns:a="urn:a" xmlns:r="urn:r"><dgm:ptLst><dgm:pt modelId="0" type="doc"/><dgm:pt modelId="1">{node}</dgm:pt><dgm:pt modelId="2" type="pres"><dgm:prSet presAssocID="1" presName="x"/>{pres}</dgm:pt></dgm:ptLst><dgm:cxnLst><dgm:cxn modelId="3" srcId="0" destId="1" srcOrd="0" destOrd="0"/></dgm:cxnLst></dgm:dataModel>"#,
                dl::DGM
            )
        };
        for xml in [model(blip, ""), model("", blip)] {
            let (nodes, _) = dl::parse_data_model(xml.as_bytes(), "/d.xml").unwrap();
            assert_eq!(nodes.len(), 1);
            assert_eq!(nodes[0].picture.as_deref(), Some("rId7"));
        }
    }
}
