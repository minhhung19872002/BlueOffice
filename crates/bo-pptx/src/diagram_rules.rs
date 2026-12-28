//! Rules that lay a diagram out again when its items change in another program (ECMA-376 Part 1,
//! §21.4.2): blocks in rows (`snake`), boxes and arrows in a line (`lin`), circles on a ring
//! (`cycle`) and a tree (`hierRoot`, `hierChild`). The diagram as it is stays one layout node per
//! shape ([`crate::diagram_defs`]); a `choose` on the number of items takes the rules once there is
//! another number of them. The other layouts have our own places for every usual number of items
//! ([`Variant`]) and blocks in rows beyond.

use crate::diagram_defs::NO_SHAPE;
use crate::diagram_layout::{count_nodes, Category, DiagramNode, Layout};
use std::fmt::Write as _;

/// Style labels of the shapes the rules place.
pub(crate) struct Labels {
    pub item: &'static str,
    /// Items below the first level of a tree.
    pub lower: &'static str,
    pub arrow: &'static str,
    pub link: &'static str,
}

/// Those of the diagram's own definitions.
pub(crate) const OWN: Labels = Labels {
    item: "blueItem",
    lower: "blueLower",
    arrow: "blueArrow",
    link: "blueLink",
};

/// Those every other producer's definitions have.
pub(crate) const STANDARD: Labels = Labels {
    item: "node1",
    lower: "node2",
    arrow: "sibTrans2D1",
    link: "parChTrans1D2",
};

/// Whether the layout has rules for any number of items; the others have [`variants`].
pub(crate) fn has(layout: Layout) -> bool {
    matches!(
        layout,
        Layout::List | Layout::Process | Layout::Cycle | Layout::Hierarchy
    ) || is_tree(layout)
}

/// Whether the boxes stand for the items of every level.
fn is_tree(layout: Layout) -> bool {
    layout.category() == Category::Hierarchy
}

/// The constraints and shapes of a diagram with another number of items.
pub(crate) struct Variant {
    /// Items of the first level.
    pub count: usize,
    /// Whether there are items below them; `None`: the places are the same either way.
    pub below: Option<bool>,
    pub places: String,
    pub shapes: String,
}

/// Other sets of items a diagram of `nodes` has its own places for: one to nine items and a few
/// more or less than there are. Items it does not have yet are stand-ins; with `below` every item
/// has one below it.
pub(crate) fn variants(nodes: &[DiagramNode]) -> Vec<(usize, bool, Vec<DiagramNode>)> {
    let stand_in = || DiagramNode {
        text: vec!["Text".to_owned()],
        ..DiagramNode::default()
    };
    let n = nodes.len();
    let mut out = Vec::new();
    for count in (1..=9).chain(n.saturating_sub(3).max(10)..=n + 3) {
        for below in [false, true] {
            let mut list: Vec<_> = nodes.iter().take(count).cloned().collect();
            list.resize_with(count, stand_in);
            for node in &mut list {
                if !below {
                    node.children.clear();
                } else if node.children.is_empty() {
                    node.children.push(stand_in());
                }
            }
            out.push((count, below, list));
        }
    }
    out
}

/// §21.4.2.8 constr of the children `name` relative to the width of `of`.
fn sized(kind: &str, scope: &str, name: &str, of: &str, share: f64) -> String {
    format!(
        r#"<dgm:constr type="{kind}" for="{scope}" forName="{name}" refType="w" refFor="{scope}" refForName="{of}" fact="{share}"/>"#
    )
}

/// A box with the text of the points `axis` finds; its height is `tall` of its width.
fn item(name: &str, label: &str, shape: &str, axis: &str, tall: f64) -> String {
    format!(
        r#"<dgm:layoutNode name="{name}" styleLbl="{label}"><dgm:alg type="tx"><dgm:param type="parTxLTRAlign" val="ctr"/><dgm:param type="shpTxLTRAlignCh" val="ctr"/><dgm:param type="txAnchorVert" val="mid"/><dgm:param type="txAnchorVertCh" val="mid"/><dgm:param type="stBulletLvl" val="2"/></dgm:alg><dgm:shape type="{shape}" r:blip=""><dgm:adjLst/></dgm:shape><dgm:presOf axis="{axis}" ptType="node"/><dgm:constrLst><dgm:constr type="h" refType="w" fact="{tall}"/><dgm:constr type="secFontSz" refType="primFontSz" fact="0.8"/></dgm:constrLst><dgm:ruleLst><dgm:rule type="primFontSz" val="5" fact="NaN" max="NaN"/></dgm:ruleLst></dgm:layoutNode>"#
    )
}

fn gap(name: &str) -> String {
    format!(
        r#"<dgm:layoutNode name="{name}"><dgm:alg type="sp"/>{NO_SHAPE}<dgm:presOf/><dgm:constrLst/><dgm:ruleLst/></dgm:layoutNode>"#
    )
}

/// `each` for every item, `between` for the gap to the next one.
fn in_turn(each: &str, between: &str) -> String {
    format!(
        r#"<dgm:forEach axis="ch" ptType="node">{each}<dgm:forEach axis="followSib" ptType="sibTrans" cnt="1">{between}</dgm:forEach></dgm:forEach>"#
    )
}

/// Algorithm, constraints and content of the layout node named with `x` at the end.
fn rules(layout: Layout, l: &Labels, rtl: bool, x: &str) -> (String, String, String) {
    let node = &format!("item{x}");
    let whole = |kind: &str, scope: &str| {
        format!(
            r#"<dgm:constr type="{kind}" for="{scope}" forName="{node}" refType="w"/><dgm:constr type="primFontSz" for="{scope}" forName="{node}" op="equ" val="20"/>"#
        )
    };
    let mut places = String::new();
    match layout {
        Layout::Process => {
            places.push_str(&whole("w", "ch"));
            for (name, share) in [("before", 0.05), ("arrow", 0.3), ("after", 0.05)] {
                places.push_str(&sized("w", "ch", &format!("{name}{x}"), node, share));
            }
            let (from, shape) = if rtl {
                ("fromR", "leftArrow")
            } else {
                ("fromL", "rightArrow")
            };
            let arrow = format!(
                r#"<dgm:layoutNode name="arrow{x}" styleLbl="{}"><dgm:alg type="sp"/><dgm:shape type="{shape}" r:blip=""><dgm:adjLst/></dgm:shape><dgm:presOf/><dgm:constrLst><dgm:constr type="h" refType="w"/></dgm:constrLst><dgm:ruleLst/></dgm:layoutNode>"#,
                l.arrow
            );
            let between = gap(&format!("before{x}")) + &arrow + &gap(&format!("after{x}"));
            (
                format!(r#"<dgm:alg type="lin"><dgm:param type="linDir" val="{from}"/></dgm:alg>"#),
                places,
                in_turn(
                    &item(node, l.item, "roundRect", "desOrSelf", 0.75),
                    &between,
                ),
            )
        }
        Layout::Cycle => {
            places.push_str(&whole("w", "ch"));
            let arrow = &format!("arrow{x}");
            places.push_str(&sized("w", "ch", arrow, node, 0.35));
            places.push_str(&sized("h", "ch", arrow, node, 0.34));
            let _ = write!(
                places,
                r#"<dgm:constr type="diam" refType="w"/><dgm:constr type="sibSp" refType="w" refFor="ch" refForName="{arrow}" fact="2"/>"#
            );
            let between = format!(
                r#"<dgm:layoutNode name="{arrow}" styleLbl="{}"><dgm:alg type="conn"><dgm:param type="begPts" val="auto"/><dgm:param type="endPts" val="auto"/></dgm:alg><dgm:shape type="conn" r:blip=""><dgm:adjLst/></dgm:shape><dgm:presOf axis="self"/><dgm:constrLst/><dgm:ruleLst/></dgm:layoutNode>"#,
                l.arrow
            );
            let span = if rtl { -360 } else { 360 };
            (
                format!(
                    r#"<dgm:alg type="cycle"><dgm:param type="stAng" val="0"/><dgm:param type="spanAng" val="{span}"/></dgm:alg>"#
                ),
                places,
                in_turn(&item(node, l.item, "ellipse", "desOrSelf", 1.0), &between),
            )
        }
        Layout::Hierarchy | Layout::HierarchyHorizontal | Layout::HierarchyTable => {
            places.push_str(&whole("w", "des"));
            let lower = &format!("lower{x}");
            places.push_str(&sized("w", "des", lower, node, 1.0));
            let _ = write!(
                places,
                r#"<dgm:constr type="primFontSz" for="des" forName="{lower}" refType="primFontSz" refFor="des" refForName="{node}"/><dgm:constr type="sibSp" refType="w" refFor="des" refForName="{node}" fact="0.28"/>"#
            );
            for name in ["below", "belowLower"] {
                places.push_str(&sized("sibSp", "des", &format!("{name}{x}"), node, 0.28));
            }
            for name in ["branch", "branchLower"] {
                places.push_str(&sized("sp", "des", &format!("{name}{x}"), node, 0.6));
            }
            // A tree that grows sideways has its children below each other.
            let sideways = layout == Layout::HierarchyHorizontal;
            let (from, align, start, end) = match (sideways, rtl) {
                (false, false) => ("fromL", "", "bCtr", "tCtr"),
                (false, true) => ("fromR", "", "bCtr", "tCtr"),
                (true, false) => ("fromT", "lCtrCh", "midR", "midL"),
                (true, true) => ("fromT", "rCtrCh", "midL", "midR"),
            };
            // §21.4.7.33 ST_HierarchyAlignment: the parent beside the middle of its children.
            let root = if align.is_empty() {
                r#"<dgm:alg type="hierRoot"/>"#.to_owned()
            } else {
                format!(
                    r#"<dgm:alg type="hierRoot"><dgm:param type="hierAlign" val="{align}"/></dgm:alg>"#
                )
            };
            let across = format!(
                r#"<dgm:alg type="hierChild"><dgm:param type="linDir" val="{from}"/></dgm:alg>"#
            );
            let line = format!(
                r#"<dgm:layoutNode name="link{x}" styleLbl="{}"><dgm:alg type="conn"><dgm:param type="dim" val="1D"/><dgm:param type="connRout" val="bend"/><dgm:param type="begPts" val="{start}"/><dgm:param type="endPts" val="{end}"/><dgm:param type="endSty" val="noArr"/><dgm:param type="bendPt" val="end"/></dgm:alg><dgm:shape type="conn" r:blip=""><dgm:adjLst/></dgm:shape><dgm:presOf axis="self"/><dgm:constrLst><dgm:constr type="begPad"/><dgm:constr type="endPad"/></dgm:constrLst><dgm:ruleLst/></dgm:layoutNode>"#,
                l.link
            );
            let branch = |part: &str, name: &str, label: &str, below: &str| {
                format!(
                    r#"<dgm:layoutNode name="branch{part}{x}">{root}{NO_SHAPE}<dgm:presOf/><dgm:constrLst/><dgm:ruleLst/>{}<dgm:layoutNode name="below{part}{x}">{across}{NO_SHAPE}<dgm:presOf/><dgm:constrLst/><dgm:ruleLst/>{below}</dgm:layoutNode></dgm:layoutNode>"#,
                    item(name, label, "roundRect", "self", 0.9)
                )
            };
            // §21.4.2.12 forEach@ref: every level below the first again like the second.
            let again = format!(r#"<dgm:forEach ref="again{x}"/>"#);
            let below = format!(
                r#"<dgm:forEach name="again{x}" axis="ch"><dgm:forEach axis="self" ptType="parTrans" cnt="1">{line}</dgm:forEach><dgm:forEach axis="self" ptType="node">{}</dgm:forEach></dgm:forEach>"#,
                branch("Lower", lower, l.lower, &again)
            );
            let body = format!(
                r#"<dgm:forEach axis="ch" ptType="node">{}</dgm:forEach>"#,
                branch("", node, l.item, &below)
            );
            (across, places, body)
        }
        _ => {
            places.push_str(&whole("w", "ch"));
            places.push_str(&sized("w", "ch", &format!("gap{x}"), node, 0.1111));
            let _ = write!(
                places,
                r#"<dgm:constr type="sp" refType="w" refFor="ch" refForName="{node}" fact="0.1111"/>"#
            );
            let from = if rtl { "tR" } else { "tL" };
            (
                format!(
                    r#"<dgm:alg type="snake"><dgm:param type="grDir" val="{from}"/><dgm:param type="flowDir" val="row"/><dgm:param type="contDir" val="sameDir"/><dgm:param type="off" val="off"/></dgm:alg>"#
                ),
                places,
                in_turn(
                    &item(node, l.item, "roundRect", "desOrSelf", 0.861),
                    &gap(&format!("gap{x}")),
                ),
            )
        }
    }
}

/// §21.4.2.7 choose, §21.4.2.15 if: `then` while `count` (a list of axes and the number of items on
/// them) is met.
fn when(name: &str, (axes, op, n): (&str, &str, usize), then: &str) -> String {
    let kinds = axes.replace("des", "node").replace("ch", "node");
    format!(
        r#"<dgm:if name="{name}" axis="{axes}" ptType="{kinds}" func="cnt" op="{op}" val="{n}">{then}</dgm:if>"#
    )
}

fn choose(name: &str, cases: &str, other: &str) -> String {
    format!(
        r#"<dgm:choose name="{name}">{cases}<dgm:else name="{name}Other">{other}</dgm:else></dgm:choose>"#
    )
}

/// The rules in one node that fills the diagram: a program takes no other algorithm for the
/// diagram itself. Its place and the node.
fn ruled_node(layout: Layout, labels: &Labels, rtl: bool, x: &str) -> (String, String) {
    let (alg, constr, body) = rules(layout, labels, rtl, x);
    let mut full = String::new();
    for (kind, of) in [
        ("l", ""),
        ("t", ""),
        ("w", r#" refType="w""#),
        ("h", r#" refType="h""#),
    ] {
        let _ = write!(
            full,
            r#"<dgm:constr type="{kind}" for="ch" forName="rules{x}"{of}/>"#
        );
    }
    (
        list_of(&full),
        format!(
            r#"<dgm:layoutNode name="rules{x}"><dgm:varLst/>{alg}{NO_SHAPE}<dgm:presOf/><dgm:constrLst>{constr}</dgm:constrLst><dgm:ruleLst/>{body}</dgm:layoutNode>"#
        ),
    )
}

fn list_of(constraints: &str) -> String {
    format!("<dgm:constrLst>{constraints}</dgm:constrLst>")
}

/// The constraints and shapes of a layout, taken while the diagram has the items `nodes`, and
/// those for any others.
pub(crate) fn or_rules(
    layout: Layout,
    nodes: &[DiagramNode],
    labels: &Labels,
    rtl: bool,
    variants: &[Variant],
    (places, shapes): (String, String),
) -> (String, String) {
    let same = (list_of(&places), shapes);
    let (n, all) = (nodes.len(), count_nodes(nodes));
    if has(layout) {
        let pick = |what: &str, x: &str, count, then: &str, other: &str| {
            let name = format!("{what}{x}");
            choose(&name, &when(&format!("{what}Same{x}"), count, then), other)
        };
        let (mut p, mut s) = same;
        // The boxes of a tree stand for the items of every level.
        for (x, axis, count) in [("Too", "des", all), ("", "ch", n)] {
            if x == "Too" && !is_tree(layout) {
                continue;
            }
            let (full, node) = ruled_node(layout, labels, rtl, x);
            p = pick("places", x, (axis, "equ", count), &p, &full);
            s = pick("shapes", x, (axis, "equ", count), &s, &node);
        }
        return (p, s);
    }
    let rest = ruled_node(layout, labels, rtl, "");
    let own: Vec<(&Variant, String)> = variants.iter().map(|v| (v, list_of(&v.places))).collect();
    let part = |what: &str| {
        let places = what == "places";
        let (same, rest) = if places {
            (&same.0, &rest.0)
        } else {
            (&same.1, &rest.1)
        };
        // What is drawn with `count` items, with and without items below them.
        let of = |count: usize| {
            let pick = |below: bool| {
                let v = own
                    .iter()
                    .find(|(v, _)| v.count == count && v.below.is_none_or(|b| b == below));
                v.map_or("", |(v, p)| {
                    if places {
                        p.as_str()
                    } else {
                        v.shapes.as_str()
                    }
                })
            };
            if !own
                .iter()
                .any(|(v, _)| v.count == count && v.below.is_some())
            {
                return pick(false).to_owned();
            }
            let name = format!("{what}Below{count}");
            let any = when(&format!("{name}Any"), ("ch ch", "gte", 1), pick(true));
            choose(&name, &any, pick(false))
        };
        let mut cases = String::new();
        let mut counts: Vec<usize> = own.iter().map(|(v, _)| v.count).collect();
        counts.dedup();
        for count in counts {
            let then = if count != n {
                of(count)
            } else if own.iter().any(|(v, _)| v.below.is_some()) {
                // Items below have shapes of their own: their number counts, too.
                let as_drawn = when(&format!("{what}SameAll"), ("des", "equ", all), same);
                choose(&format!("{what}All"), &as_drawn, &of(count))
            } else {
                same.clone()
            };
            let name = if count == n {
                format!("{what}Same")
            } else {
                format!("{what}{count}")
            };
            cases += &when(&name, ("ch", "equ", count), &then);
        }
        choose(what, &cases, rest)
    };
    (part("places"), part("shapes"))
}
