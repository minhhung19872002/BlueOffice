//! SmartArt without a drawing part: the diagram is laid out from its data model (ECMA-376 Part 1,
//! §21.4.3 dataModel: `dgm:pt` points and `dgm:cxn` parent-of connections) with BlueOffice's own layouts
//! for the layout categories of §21.4.2 (`dgm:cat@type`: list, process, cycle, hierarchy, matrix,
//! pyramid, relationship, picture). Each category has one or more layouts of the BlueOffice library
//! ([`Layout`]); a diagram of another producer is drawn with the first layout of its category. The category comes from the layout part's category list or, without one, the
//! layout id named on the document point (`dgm:prSet@loTypeId`).
//!
//! The layouts are drawn here from simple geometric rules (rows, chains with arrows, rings, trees,
//! grids, stacked levels, overlapping circles); they are not the layout definitions' own algorithms. The
//! result is a list of DrawingML shapes, as the drawing part would hold, so the usual shape renderer
//! draws it.

pub mod looks;
mod more;
mod tree;

use crate::diagram_defs::{self, Drawn};
use crate::diagram_rules;
use bo_model::slide::{ShapeNode, XmlElement, XmlNode};
pub use looks::{ThemePalette, LOOKS};
use std::fmt::Write;

/// One node of the diagram: its text paragraphs and its children (`parOf` connections, in order).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiagramNode {
    /// Text paragraphs of the point (`dgm:t`).
    pub text: Vec<String>,
    /// Child nodes.
    pub children: Vec<DiagramNode>,
    /// Picture of the node: the relationship id (`a:blip@r:embed`, ECMA-376 Part 1, §20.1.8.13) of
    /// the picture fill in the point's `dgm:spPr`; the data model part and the drawing part both
    /// have a relationship of that id to the image part.
    pub picture: Option<String>,
    /// An assistant of its parent (`dgm:pt@type="asst"`, ST_PtType of ECMA-376 Part 1, §21.4 diagrams):
    /// organisation charts place it beside the line down from its parent, above the other children.
    pub assistant: bool,
    /// How the children of a node of an organisation chart hang below it.
    pub branch: Branch,
    /// What is cut off the picture: left, top, right, bottom in 1000ths of a percent of it
    /// (§20.1.8.55 srcRect).
    pub crop: Option<[i32; 4]>,
}

/// How the children of a node of an organisation chart are arranged (§21.4.7 ST_HierBranchStyle).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Branch {
    /// Side by side.
    #[default]
    Standard,
    /// Below each other on both sides of the line down (`hang`).
    Both,
    /// Below each other left of the line (`l`).
    Left,
    /// Below each other right of the line (`r`).
    Right,
}

impl Branch {
    /// Name in commands (`None`: the standard one).
    #[must_use]
    pub fn name(self) -> Option<&'static str> {
        match self {
            Branch::Standard => None,
            Branch::Both => Some("both"),
            Branch::Left => Some("left"),
            Branch::Right => Some("right"),
        }
    }

    /// The branch of a name; another one is the standard.
    #[must_use]
    pub fn parse(name: &str) -> Branch {
        match name {
            "both" => Branch::Both,
            "left" => Branch::Left,
            "right" => Branch::Right,
            _ => Branch::Standard,
        }
    }

    /// `dgm:hierBranch@val`.
    fn value(self) -> &'static str {
        match self {
            Branch::Standard => "std",
            Branch::Both => "hang",
            Branch::Left => "l",
            Branch::Right => "r",
        }
    }

    fn of(value: &str) -> Branch {
        [Branch::Both, Branch::Left, Branch::Right]
            .into_iter()
            .find(|b| b.value() == value)
            .unwrap_or_default()
    }
}

/// Layout category (§21.4.2.3 cat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Blocks in rows.
    List,
    /// Steps in a row joined by arrows.
    Process,
    /// Steps around a ring.
    Cycle,
    /// Organisation chart: a tree, root on top.
    Hierarchy,
    /// 2 × 2 (or n × n) grid.
    Matrix,
    /// Stacked levels, narrow at the top.
    Pyramid,
    /// Overlapping circles.
    Relationship,
    /// Picture frames with captions.
    Picture,
}

/// A layout of the BlueOffice library (designed here; named in `dgm:layoutDef@uniqueId` and
/// `dgm:prSet@loTypeId` as `urn:bluestar.vn/blueoffice/layout/<name>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Blocks in rows.
    List,
    /// One row per item: its title beside its sub-items.
    ListVertical,
    /// Each item a column: its title over its sub-items.
    ListColumns,
    /// Steps in a row joined by arrows.
    Process,
    /// Steps as a row of interlocking chevrons.
    ProcessChevron,
    /// Steps top to bottom joined by arrows.
    ProcessVertical,
    /// Steps rising from the left.
    ProcessSteps,
    /// Marks on an arrow with their texts above and below in turn.
    ProcessTimeline,
    /// Steps around a ring.
    Cycle,
    /// The first item in the middle, the others around it.
    CycleRadial,
    /// Blocks on a ring.
    CycleBlocks,
    /// A tree, root on top.
    Hierarchy,
    /// A tree, root on the left.
    HierarchyHorizontal,
    /// A table: each item a bar over those of its sub-items.
    HierarchyTable,
    /// Grid of quadrants.
    Matrix,
    /// Grid of quadrants around the first item.
    MatrixCentered,
    /// Grid below the first item as its title.
    MatrixTitled,
    /// Stacked levels, narrow at the top.
    Pyramid,
    /// Stacked levels, narrow at the bottom.
    PyramidInverted,
    /// A list over the right half of a pyramid.
    PyramidList,
    /// Overlapping circles.
    Relationship,
    /// Rings around the first item, labels beside them.
    RelationshipTarget,
    /// Parts and, after an arrow, what they make: the last item.
    RelationshipResult,
    /// Picture frames over captions.
    Picture,
    /// One row per item: a round picture frame beside its caption.
    PictureStrip,
    /// Pictures with the caption on a band over their foot.
    PictureCaption,
    /// Round pictures in a row over their captions.
    PictureCircles,
}

impl Layout {
    /// Every layout of the library, grouped by category.
    pub const ALL: [Layout; 27] = [
        Layout::List,
        Layout::ListVertical,
        Layout::ListColumns,
        Layout::Process,
        Layout::ProcessChevron,
        Layout::ProcessVertical,
        Layout::ProcessSteps,
        Layout::ProcessTimeline,
        Layout::Cycle,
        Layout::CycleRadial,
        Layout::CycleBlocks,
        Layout::Hierarchy,
        Layout::HierarchyHorizontal,
        Layout::HierarchyTable,
        Layout::Matrix,
        Layout::MatrixCentered,
        Layout::MatrixTitled,
        Layout::Pyramid,
        Layout::PyramidInverted,
        Layout::PyramidList,
        Layout::Relationship,
        Layout::RelationshipTarget,
        Layout::RelationshipResult,
        Layout::Picture,
        Layout::PictureStrip,
        Layout::PictureCaption,
        Layout::PictureCircles,
    ];

    /// Name used in ids and commands (the first layout of a category has the category's name).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Layout::List => "list",
            Layout::ListVertical => "listVertical",
            Layout::ListColumns => "listColumns",
            Layout::Process => "process",
            Layout::ProcessChevron => "processChevron",
            Layout::ProcessVertical => "processVertical",
            Layout::ProcessSteps => "processSteps",
            Layout::ProcessTimeline => "processTimeline",
            Layout::Cycle => "cycle",
            Layout::CycleRadial => "cycleRadial",
            Layout::CycleBlocks => "cycleBlocks",
            Layout::Hierarchy => "hierarchy",
            Layout::HierarchyHorizontal => "hierarchyHorizontal",
            Layout::HierarchyTable => "hierarchyTable",
            Layout::Matrix => "matrix",
            Layout::MatrixCentered => "matrixCentered",
            Layout::MatrixTitled => "matrixTitled",
            Layout::Pyramid => "pyramid",
            Layout::PyramidInverted => "pyramidInverted",
            Layout::PyramidList => "pyramidList",
            Layout::Relationship => "relationship",
            Layout::RelationshipTarget => "relationshipTarget",
            Layout::RelationshipResult => "relationshipResult",
            Layout::Picture => "picture",
            Layout::PictureStrip => "pictureStrip",
            Layout::PictureCaption => "pictureCaption",
            Layout::PictureCircles => "pictureCircles",
        }
    }

    /// The layout of a name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Layout> {
        Layout::ALL.into_iter().find(|l| l.name() == name)
    }

    /// The category of the layout (§21.4.2.3 cat).
    #[must_use]
    pub fn category(self) -> Category {
        match self {
            Layout::List | Layout::ListVertical | Layout::ListColumns => Category::List,
            Layout::Process
            | Layout::ProcessChevron
            | Layout::ProcessVertical
            | Layout::ProcessSteps
            | Layout::ProcessTimeline => Category::Process,
            Layout::Cycle | Layout::CycleRadial | Layout::CycleBlocks => Category::Cycle,
            Layout::Hierarchy | Layout::HierarchyHorizontal | Layout::HierarchyTable => {
                Category::Hierarchy
            }
            Layout::Matrix | Layout::MatrixCentered | Layout::MatrixTitled => Category::Matrix,
            Layout::Pyramid | Layout::PyramidInverted | Layout::PyramidList => Category::Pyramid,
            Layout::Relationship | Layout::RelationshipTarget | Layout::RelationshipResult => {
                Category::Relationship
            }
            Layout::Picture
            | Layout::PictureStrip
            | Layout::PictureCaption
            | Layout::PictureCircles => Category::Picture,
        }
    }
}

impl From<Category> for Layout {
    /// The first layout of a category.
    fn from(c: Category) -> Layout {
        match c {
            Category::List => Layout::List,
            Category::Process => Layout::Process,
            Category::Cycle => Layout::Cycle,
            Category::Hierarchy => Layout::Hierarchy,
            Category::Matrix => Layout::Matrix,
            Category::Pyramid => Layout::Pyramid,
            Category::Relationship => Layout::Relationship,
            Category::Picture => Layout::Picture,
        }
    }
}

fn kids<'a>(el: &'a XmlElement, local: &'a str) -> impl Iterator<Item = &'a XmlElement> {
    el.elements().filter(move |e| e.local() == local)
}

fn kid<'a>(el: &'a XmlElement, local: &str) -> Option<&'a XmlElement> {
    el.elements().find(|e| e.local() == local)
}

fn text_of(el: &XmlElement) -> String {
    el.children
        .iter()
        .map(|n| match n {
            XmlNode::Text(t) => t.clone(),
            XmlNode::Element(e) => text_of(e),
        })
        .collect()
}

/// Paragraph texts of a `dgm:t` text body (`a:p` / `a:r` / `a:t`).
fn paragraphs(t: &XmlElement) -> Vec<String> {
    kids(t, "p")
        .map(|p| {
            p.elements()
                .filter(|r| matches!(r.local(), "r" | "fld"))
                .filter_map(|r| kid(r, "t"))
                .map(text_of)
                .collect::<String>()
        })
        .filter(|s| !s.trim().is_empty())
        .collect()
}

/// A point of the data model (§21.4.3.8 pt): id, type and text.
struct Pt {
    id: String,
    kind: String,
    text: Vec<String>,
    picture: Option<Picture>,
    branch: Branch,
}

/// A picture: its relationship id and what is cut off it.
type Picture = (String, Option<[i32; 4]>);

/// Relationship id of the picture fill of a point (`dgm:spPr/a:blipFill/a:blip@r:embed`).
fn picture_of(pt: &XmlElement) -> Option<Picture> {
    let fill = kid(pt, "spPr").and_then(|sp| kid(sp, "blipFill"))?;
    let id = kid(fill, "blip")?
        .attr("r:embed")
        .filter(|id| !id.is_empty())?;
    // §20.1.8.55 srcRect
    let crop = kid(fill, "srcRect").map(|r| {
        ["l", "t", "r", "b"].map(|side| r.attr(side).and_then(|v| v.parse().ok()).unwrap_or(0))
    });
    Some((id.to_owned(), crop.filter(crops)))
}

/// Whether a crop takes something away and leaves something.
fn crops(&[l, t, r, b]: &[i32; 4]) -> bool {
    let rest = |a: i32, b: i32| (0..100_000).contains(&(i64::from(a) + i64::from(b)));
    [l, t, r, b].iter().all(|v| *v >= 0) && [l, t, r, b] != [0; 4] && rest(l, r) && rest(t, b)
}

/// Content children of point `id` through `parOf` links (ordered), recursively.
fn build(
    id: &str,
    pts: &[Pt],
    links: &[(String, u32, String)],
    is_content: &dyn Fn(&str) -> bool,
    depth: usize,
) -> Vec<DiagramNode> {
    if depth > 32 {
        return Vec::new();
    }
    links
        .iter()
        .filter(|l| l.0 == id)
        .filter_map(|l| pts.iter().find(|p| p.id == l.2))
        .filter(|p| is_content(&p.kind))
        .map(|p| DiagramNode {
            text: p.text.clone(),
            children: build(&p.id, pts, links, is_content, depth + 1),
            picture: p.picture.as_ref().map(|x| x.0.clone()),
            crop: p.picture.as_ref().and_then(|x| x.1),
            branch: p.branch,
            assistant: p.kind == "asst",
        })
        .collect()
}

/// The top-level nodes of a data model and the layout id of its document point.
#[must_use]
pub fn parse_data_model(xml: &[u8], part: &str) -> Option<(Vec<DiagramNode>, Option<String>)> {
    let root = bo_drawingml::dom::parse(xml, part).ok()?;
    if root.local() != "dataModel" {
        return None;
    }
    // Pictures in the presentation points (ST_PtType `pres`) of a node: `prSet@presAssocID`.
    let shown: Vec<(String, Picture)> = kid(&root, "ptLst")
        .map(|l| {
            kids(l, "pt")
                .filter(|p| p.attr("type") == Some("pres"))
                .filter_map(|p| {
                    let node = kid(p, "prSet")?.attr("presAssocID")?;
                    Some((node.to_owned(), picture_of(p)?))
                })
                .collect()
        })
        .unwrap_or_default();
    let of_node = |id: &str| shown.iter().find(|s| s.0 == id).map(|s| s.1.clone());
    // …, and the branches of an organisation chart (`presLayoutVars/hierBranch`).
    let hung: Vec<(&str, Branch)> = kid(&root, "ptLst")
        .into_iter()
        .flat_map(|l| kids(l, "pt"))
        .filter_map(|p| {
            let set = kid(p, "prSet")?;
            let how = kid(kid(set, "presLayoutVars")?, "hierBranch")?.attr("val")?;
            let how = Branch::of(how);
            (how != Branch::Standard).then_some((set.attr("presAssocID")?, how))
        })
        .collect();
    let pts: Vec<Pt> = kid(&root, "ptLst")
        .map(|l| {
            kids(l, "pt")
                .map(|p| Pt {
                    id: p.attr("modelId").unwrap_or_default().to_owned(),
                    kind: p.attr("type").unwrap_or("node").to_owned(),
                    text: kid(p, "t").map(paragraphs).unwrap_or_default(),
                    picture: picture_of(p).or_else(|| p.attr("modelId").and_then(of_node)),
                    branch: hung
                        .iter()
                        .find(|h| p.attr("modelId") == Some(h.0))
                        .map_or(Branch::Standard, |h| h.1),
                })
                .collect()
        })
        .unwrap_or_default();
    let lo_type = kid(&root, "ptLst")
        .and_then(|l| kids(l, "pt").find(|p| p.attr("type") == Some("doc")))
        .and_then(|p| kid(p, "prSet"))
        .and_then(|s| s.attr("loTypeId"))
        .map(str::to_owned);
    // parOf connections (§21.4.7.15 ST_CxnType, default parOf): parent → (order, child).
    let mut links: Vec<(String, u32, String)> = kid(&root, "cxnLst")
        .map(|l| {
            kids(l, "cxn")
                .filter(|c| c.attr("type").is_none_or(|t| t == "parOf"))
                .map(|c| {
                    (
                        c.attr("srcId").unwrap_or_default().to_owned(),
                        c.attr("srcOrd").and_then(|o| o.parse().ok()).unwrap_or(0),
                        c.attr("destId").unwrap_or_default().to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    links.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let is_content = |kind: &str| matches!(kind, "node" | "asst");
    let doc = pts.iter().find(|p| p.kind == "doc")?;
    let mut nodes = build(&doc.id, &pts, &links, &is_content, 0);
    // Points not connected to the document point (simple producers): every content point in order.
    if nodes.is_empty() {
        nodes = pts
            .iter()
            .filter(|p| is_content(&p.kind) && !links.iter().any(|l| l.2 == p.id))
            .map(|p| DiagramNode {
                text: p.text.clone(),
                children: build(&p.id, &pts, &links, &is_content, 0),
                picture: p.picture.as_ref().map(|x| x.0.clone()),
                crop: p.picture.as_ref().and_then(|x| x.1),
                branch: p.branch,
                assistant: p.kind == "asst",
            })
            .collect();
    }
    Some((nodes, lo_type))
}

/// The layout category: the layout part's `dgm:catLst/dgm:cat@type` (the first known one), else words of
/// the layout id, else a list.
#[must_use]
pub fn category(lo_type: Option<&str>, layout_xml: Option<&[u8]>) -> Category {
    let from = |t: &str| -> Option<Category> {
        let t = t.to_ascii_lowercase();
        Some(if t.contains("hierarchy") || t.contains("orgchart") {
            Category::Hierarchy
        } else if t.contains("cycle") || t.contains("radial") {
            Category::Cycle
        } else if t.contains("process") || t.contains("chevron") || t.contains("arrow") {
            Category::Process
        } else if t.contains("matrix") {
            Category::Matrix
        } else if t.contains("pyramid") {
            Category::Pyramid
        } else if t.contains("relationship") || t.contains("venn") {
            Category::Relationship
        } else if t.contains("picture") {
            Category::Picture
        } else if t.contains("list") {
            Category::List
        } else {
            return None;
        })
    };
    if let Some(root) = layout_xml.and_then(|x| bo_drawingml::dom::parse(x, "/layout.xml").ok()) {
        if let Some(c) = kid(&root, "catLst")
            .into_iter()
            .flat_map(|l| kids(l, "cat"))
            .filter_map(|c| c.attr("type"))
            .find_map(from)
        {
            return c;
        }
        if let Some(c) = root.attr("uniqueId").and_then(from) {
            return c;
        }
    }
    lo_type.and_then(from).unwrap_or(Category::List)
}

/// The layout a diagram is drawn with: the BlueOffice layout its layout part (`layoutDef@uniqueId`)
/// or document point (`prSet@loTypeId`) names, else the first layout of its [`category`].
#[must_use]
pub fn layout_of(lo_type: Option<&str>, layout_xml: Option<&[u8]>) -> Layout {
    own_layout(lo_type, layout_xml).unwrap_or_else(|| category(lo_type, layout_xml).into())
}

/// The BlueOffice layout a diagram names (its layout part or document point), if it names one:
/// the diagram's drawing part is then what [`drawing_xml`] gives for its nodes.
#[must_use]
pub fn own_layout(lo_type: Option<&str>, layout_xml: Option<&[u8]>) -> Option<Layout> {
    let own = |id: &str| id.strip_prefix(LAYOUT_ID).and_then(Layout::parse);
    let from_part = layout_xml
        .and_then(|x| bo_drawingml::dom::parse(x, "/layout.xml").ok())
        .and_then(|root| root.attr("uniqueId").and_then(own));
    from_part.or_else(|| lo_type.and_then(own))
}

const LAYOUT_ID: &str = "urn:bluestar.vn/blueoffice/layout/";

/// BlueOffice diagram colours (one per top-level node, repeating).
const PALETTE: [&str; 6] = ["1F6FB2", "2E8B57", "C2571A", "7B4BA0", "B8860B", "2A9D8F"];

/// Colours of a diagram (BlueOffice palettes, named in `dgm:prSet@csTypeId` / `colorsDef@uniqueId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Palette {
    /// A different colour per node.
    #[default]
    Colorful,
    /// Every node blue.
    Blue,
    /// Every node green.
    Green,
    /// Every node orange.
    Orange,
    /// Every node purple.
    Purple,
    /// Every node grey.
    Gray,
    /// Colours of the document's theme.
    Theme(ThemePalette),
    /// The colours of the diagram's own colour definition part (`dgm:colorsDef`, written by
    /// another application); BlueOffice's colourful palette when the part is missing.
    File,
}

/// Look of the nodes (named in `dgm:prSet@qsTypeId` / `styleDef@uniqueId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fill {
    /// Filled shapes, white text.
    #[default]
    Solid,
    /// Coloured outline, no fill, coloured text.
    Outline,
    /// Filled, without the white line around.
    Flat,
    /// Light gradient, coloured line, dark text.
    Soft,
    /// Gradient.
    Gradient,
    /// Gradient over a shadow.
    Deep,
    /// Round bevel.
    Bevel,
    /// Edge pressed in.
    Sunken,
    /// Straight bevel in a contour.
    Ridge,
    /// Flat bevel of a dull material.
    Matte,
    /// Deep block seen from the side.
    Block,
    /// Thin slab.
    Slab,
    /// Slanted metal edge.
    Metal,
    /// Hollow edge.
    Well,
    /// Lying plate.
    Tilt,
    /// The look of the diagram's own quick style part (`dgm:styleDef`, written by another
    /// application); filled shapes when the part is missing.
    File,
}

/// Colours and look of a diagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    /// Colours.
    pub palette: Palette,
    /// Fill or outline.
    pub fill: Fill,
    /// Right to left: the layout is mirrored (`dgm:presLayoutVars/dgm:dir@val="rev"`, ST_Direction
    /// of ECMA-376 Part 1, §21.4 diagrams, on the document point's property set).
    pub rtl: bool,
}

impl Palette {
    /// Name used in ids and commands.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Palette::Colorful => "colorful",
            Palette::Blue => "blue",
            Palette::Green => "green",
            Palette::Orange => "orange",
            Palette::Purple => "purple",
            Palette::Gray => "gray",
            Palette::Theme(t) => t.name(),
            Palette::File => "file",
        }
    }

    /// The palette of a name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Palette> {
        Some(match name {
            "colorful" => Palette::Colorful,
            "blue" => Palette::Blue,
            "green" => Palette::Green,
            "orange" => Palette::Orange,
            "purple" => Palette::Purple,
            "gray" => Palette::Gray,
            "file" => Palette::File,
            _ => return ThemePalette::parse(name).map(Palette::Theme),
        })
    }

    /// The colour of a node drawn `default` in the colourful palette.
    fn color(self, default: &'static str) -> &'static str {
        match self {
            Palette::Colorful | Palette::File => default,
            Palette::Blue => "1F6FB2",
            Palette::Green => "2E8B57",
            Palette::Orange => "C2571A",
            Palette::Purple => "7B4BA0",
            Palette::Gray => "5F6B7A",
            Palette::Theme(t) => t.base(default),
        }
    }

    /// Coloured frames on the background colour?
    fn lines(self) -> bool {
        matches!(self, Palette::Theme(t) if t.lines())
    }
}

impl Fill {
    /// Name used in ids and commands.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Fill::Solid => "fill",
            Fill::Outline => "outline",
            Fill::File => "file",
            _ => LOOKS.iter().find(|l| l.0 == self).map_or("fill", |l| l.1),
        }
    }

    /// The look of a name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Fill> {
        Some(match name {
            "fill" => Fill::Solid,
            "outline" => Fill::Outline,
            "file" => Fill::File,
            _ => return LOOKS.iter().find(|l| l.1 == name).map(|l| l.0),
        })
    }
}

const COLORS_ID: &str = "urn:bluestar.vn/blueoffice/colors/";
const STYLE_ID: &str = "urn:bluestar.vn/blueoffice/quickstyle/";

/// How the colours of a list are given to the shapes (`meth` of a colour list, ST_ClrAppMethod of
/// ECMA-376 Part 1, §21.4 DrawingML diagrams).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Method {
    /// One colour after the other, starting again after the last.
    Repeat,
    /// From the first colour to the last and back to the first, blended over the shapes.
    Cycle,
    /// From the first colour to the last, blended over the shapes (the schema's default).
    #[default]
    Span,
}

/// A colour list of a style label (`dgm:fillClrLst`, `dgm:linClrLst`, `dgm:txFillClrLst`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ColorList {
    method: Method,
    /// Colour elements (`a:schemeClr`, `a:srgbClr`, … with their transforms), prefix `a:`.
    colors: Vec<XmlElement>,
}

/// `el` with every element name in the `a:` prefix and no namespace declarations.
fn in_a(el: &XmlElement) -> XmlElement {
    XmlElement {
        name: format!("a:{}", el.local()),
        attrs: el
            .attrs
            .iter()
            .filter(|(k, _)| k != "xmlns" && !k.starts_with("xmlns:"))
            .cloned()
            .collect(),
        children: el
            .children
            .iter()
            .map(|c| match c {
                XmlNode::Element(e) => XmlNode::Element(in_a(e)),
                XmlNode::Text(t) => XmlNode::Text(t.clone()),
            })
            .collect(),
    }
}

fn xml_of(el: &XmlElement) -> String {
    let mut s = String::new();
    bo_drawingml::dom::write_element(el, &mut s);
    s
}

/// The colour `f` of the way from `a` to `b` (0 = `a`, 1 = `b`): the same base colour with
/// different transform values has its values blended, two plain RGB colours their channels;
/// colours that cannot be blended without the theme give the nearer one.
fn blend(a: &XmlElement, b: &XmlElement, f: f64) -> XmlElement {
    let lerp = |x: f64, y: f64| x + (y - x) * f;
    let kids_a: Vec<&XmlElement> = a.elements().collect();
    let kids_b: Vec<&XmlElement> = b.elements().collect();
    let same_shape = a.name == b.name
        && kids_a.len() == kids_b.len()
        && kids_a.iter().zip(&kids_b).all(|(x, y)| x.name == y.name);
    let num = |e: &XmlElement| e.attr("val").and_then(|v| v.parse::<f64>().ok());
    if same_shape && a.attr("val") == b.attr("val") {
        let mut out = a.clone();
        let mut k = 0;
        for c in &mut out.children {
            if let XmlNode::Element(e) = c {
                if let (Some(x), Some(y)) = (num(kids_a[k]), num(kids_b[k])) {
                    for (name, v) in &mut e.attrs {
                        if name == "val" {
                            *v = format!("{}", lerp(x, y).round() as i64);
                        }
                    }
                }
                k += 1;
            }
        }
        return out;
    }
    let rgb = |e: &XmlElement| {
        (e.local() == "srgbClr" && e.elements().next().is_none())
            .then(|| e.attr("val").and_then(|v| u32::from_str_radix(v, 16).ok()))
            .flatten()
    };
    if let (Some(x), Some(y)) = (rgb(a), rgb(b)) {
        let ch = |s: u32| {
            let (p, q) = (f64::from((x >> s) & 255), f64::from((y >> s) & 255));
            (lerp(p, q).round() as u32).min(255) << s
        };
        let mut out = a.clone();
        for (name, v) in &mut out.attrs {
            if name == "val" {
                *v = format!("{:06X}", ch(16) | ch(8) | ch(0));
            }
        }
        return out;
    }
    if f < 0.5 {
        a.clone()
    } else {
        b.clone()
    }
}

impl ColorList {
    fn read(el: Option<&XmlElement>) -> ColorList {
        let Some(el) = el else {
            return ColorList::default();
        };
        ColorList {
            method: match el.attr("meth") {
                Some("repeat") => Method::Repeat,
                Some("cycle") => Method::Cycle,
                _ => Method::Span,
            },
            colors: el.elements().map(in_a).collect(),
        }
    }

    /// The colour (XML of one colour element) of shape `i` of `n`; `None` for an empty list.
    fn pick(&self, i: usize, n: usize) -> Option<String> {
        let k = self.colors.len();
        let first = self.colors.first()?;
        if k == 1 {
            return Some(xml_of(first));
        }
        let t = match self.method {
            Method::Repeat => return Some(xml_of(&self.colors[i % k])),
            Method::Span if n > 1 => i.min(n - 1) as f64 / (n - 1) as f64,
            Method::Cycle if n > 0 => {
                let phase = 2.0 * (i % n) as f64 / n as f64;
                if phase <= 1.0 {
                    phase
                } else {
                    2.0 - phase
                }
            }
            _ => 0.0,
        };
        let pos = t * (k - 1) as f64;
        let lo = (pos.floor() as usize).min(k - 1);
        let hi = (lo + 1).min(k - 1);
        Some(xml_of(&blend(
            &self.colors[lo],
            &self.colors[hi],
            pos - lo as f64,
        )))
    }
}

/// The colours of one style label of a colour definition (`dgm:colorsDef/dgm:styleLbl`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ColorLabel {
    name: String,
    fill: ColorList,
    line: ColorList,
    text_fill: ColorList,
}

/// A diagram's own quick style and colour definitions (ECMA-376 Part 1, §21.4 `dgm:styleDef` and
/// `dgm:colorsDef`, parts written by the application that made the diagram): per style label
/// (`dgm:styleLbl@name`, e.g. `node1`, `sibTrans2D1`) the shape style references (`dgm:style`:
/// line, fill, effect and font reference) and the colour lists for fills, lines and text.
/// BlueOffice's own layouts use the labels `node1` (nodes), `node0` / `node2` … `node4` (levels
/// of a tree), `sibTrans2D1` (arrows) and `parChTrans1D2` (connectors).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Defs {
    /// The quick style part as read.
    pub style_xml: Option<Vec<u8>>,
    /// The colours part as read.
    pub colors_xml: Option<Vec<u8>>,
    style_id: Option<String>,
    colors_id: Option<String>,
    colors: Vec<ColorLabel>,
    /// (label name, `<dsp:style>…</dsp:style>`).
    styles: Vec<(String, String)>,
}

impl Defs {
    /// Reads the quick style and colours parts of a diagram (either may be missing or unusable).
    #[must_use]
    pub fn parse(style_xml: Option<&[u8]>, colors_xml: Option<&[u8]>) -> Defs {
        let mut d = Defs::default();
        if let Some(root) = style_xml
            .and_then(|x| bo_drawingml::dom::parse(x, "/quickStyle.xml").ok())
            .filter(|r| r.local() == "styleDef")
        {
            d.style_xml = style_xml.map(<[u8]>::to_vec);
            d.style_id = root.attr("uniqueId").map(str::to_owned);
            for lbl in kids(&root, "styleLbl") {
                let Some(style) = kid(lbl, "style") else {
                    continue;
                };
                // CT_ShapeStyle (§20.1.4.2.26 style): all four references, in order.
                let refs: Vec<String> = ["lnRef", "fillRef", "effectRef", "fontRef"]
                    .iter()
                    .filter_map(|r| kid(style, r))
                    .map(|e| xml_of(&in_a(e)))
                    .collect();
                if refs.len() == 4 {
                    d.styles.push((
                        lbl.attr("name").unwrap_or_default().to_owned(),
                        format!("<dsp:style>{}</dsp:style>", refs.concat()),
                    ));
                }
            }
        }
        if let Some(root) = colors_xml
            .and_then(|x| bo_drawingml::dom::parse(x, "/colors.xml").ok())
            .filter(|r| r.local() == "colorsDef")
        {
            d.colors_xml = colors_xml.map(<[u8]>::to_vec);
            d.colors_id = root.attr("uniqueId").map(str::to_owned);
            for lbl in kids(&root, "styleLbl") {
                let label = ColorLabel {
                    name: lbl.attr("name").unwrap_or_default().to_owned(),
                    fill: ColorList::read(kid(lbl, "fillClrLst")),
                    line: ColorList::read(kid(lbl, "linClrLst")),
                    text_fill: ColorList::read(kid(lbl, "txFillClrLst")),
                };
                if !(label.fill.colors.is_empty()
                    && label.line.colors.is_empty()
                    && label.text_fill.colors.is_empty())
                {
                    d.colors.push(label);
                }
            }
        }
        d
    }

    /// Does the colours part give colours BlueOffice's layouts can use?
    #[must_use]
    pub fn has_colors(&self) -> bool {
        !self.colors.is_empty()
    }

    /// Does the quick style part give shape styles BlueOffice's layouts can use?
    #[must_use]
    pub fn has_styles(&self) -> bool {
        !self.styles.is_empty()
    }

    /// A label and what stands in for it when the definition does not have it: any node label
    /// falls back to `node1`, a connector label to `parChTrans1D1`.
    fn names(name: &str) -> [&str; 2] {
        let other = if name.starts_with("node") {
            "node1"
        } else if name.starts_with("parChTrans") {
            "parChTrans1D1"
        } else {
            name
        };
        [name, other]
    }

    fn color_label(&self, name: &str) -> Option<&ColorLabel> {
        Self::names(name)
            .iter()
            .find_map(|n| self.colors.iter().find(|c| c.name == *n))
    }

    fn style_label(&self, name: &str) -> Option<&str> {
        Self::names(name)
            .iter()
            .find_map(|n| self.styles.iter().find(|(s, _)| s == n))
            .map(|(_, xml)| xml.as_str())
    }
}

/// The look named on the document point of a data model (defaults for other producers' ids).
#[must_use]
pub fn look_of(data_xml: &[u8], part: &str) -> Look {
    let Ok(root) = bo_drawingml::dom::parse(data_xml, part) else {
        return Look::default();
    };
    let set = kid(&root, "ptLst")
        .and_then(|l| kids(l, "pt").find(|p| p.attr("type") == Some("doc")))
        .and_then(|p| kid(p, "prSet"));
    // An id of another producer names that producer's definition part: its colours / look are
    // used when the part is there (`Palette::File` / `Fill::File`).
    let id = |a: &str, prefix: &str| {
        set.and_then(|s| s.attr(a))
            .filter(|v| !v.is_empty())
            .map(|v| v.strip_prefix(prefix).map(str::to_owned))
    };
    Look {
        palette: match id("csTypeId", COLORS_ID) {
            Some(Some(n)) => Palette::parse(&n).unwrap_or_default(),
            Some(None) => Palette::File,
            None => Palette::default(),
        },
        fill: match id("qsTypeId", STYLE_ID) {
            Some(Some(n)) => Fill::parse(&n).unwrap_or_default(),
            Some(None) => Fill::File,
            None => Fill::default(),
        },
        rtl: rtl_of(&root),
    }
}

/// Is the diagram laid out right to left? `dgm:dir@val="rev"` in the layout variables
/// (`dgm:presLayoutVars`) of the document point, or of the presentation point of the whole diagram
/// (the one whose `prSet@presAssocID` names the document point).
fn rtl_of(root: &XmlElement) -> bool {
    let Some(list) = kid(root, "ptLst") else {
        return false;
    };
    let doc = kids(list, "pt").find(|p| p.attr("type") == Some("doc"));
    let doc_id = doc.and_then(|d| d.attr("modelId")).unwrap_or_default();
    let rev = |p: &XmlElement| {
        kid(p, "prSet")
            .and_then(|s| kid(s, "presLayoutVars"))
            .and_then(|v| kid(v, "dir"))
            .is_some_and(|d| d.attr("val") == Some("rev"))
    };
    doc.is_some_and(rev)
        || kids(list, "pt").any(|p| {
            p.attr("type") == Some("pres")
                && !doc_id.is_empty()
                && kid(p, "prSet").and_then(|s| s.attr("presAssocID")) == Some(doc_id)
                && rev(p)
        })
}

/// Pixel size of a node picture by its relationship id.
pub type PictureSize<'a> = &'a dyn Fn(&str) -> Option<(u32, u32)>;

/// How a diagram is drawn: its look, the diagram's own style / colour definitions (used for
/// [`Palette::File`] / [`Fill::File`]) and the size of the node pictures (a picture is cropped to
/// cover its frame; stretched when the size is unknown).
#[derive(Clone, Copy, Default)]
pub struct Styling<'a> {
    /// Colours and look.
    pub look: Look,
    /// The diagram's own definitions, if any.
    pub defs: Option<&'a Defs>,
    /// Size of the node pictures.
    pub picture_size: Option<PictureSize<'a>>,
}

impl From<Look> for Styling<'_> {
    fn from(look: Look) -> Self {
        Styling {
            look,
            defs: None,
            picture_size: None,
        }
    }
}

/// What a drawn shape stands for: which style label of the diagram's own definitions applies to
/// it and which node it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The shape of top-level node `i` (its sub-items are lines of its text).
    Node(usize),
    /// A node of a tree: top-level index, level (0 = root), index in reading order.
    Tree(usize, usize, usize),
    /// An arrow after top-level node `i`.
    Arrow(usize),
    /// A connector line or spoke.
    Link,
    /// Text drawn over the shape of top-level node `i` by a separate box.
    Over(usize),
    /// Something else of top-level node `i` (sub-item box, label, picture frame).
    Part(usize),
    /// Decoration.
    Plain,
}

/// The box of a drawn shape and the node (index in reading order) it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeBox {
    /// Index of the node in the outline ([`outline_of`]).
    pub node: usize,
    /// (x, y, w, h) EMU in the frame.
    pub rect: (i64, i64, i64, i64),
    /// The shape shows the node's text.
    pub text: bool,
}

struct Out<'a> {
    xml: String,
    n: usize,
    look: Look,
    /// Text of the next shapes starts at the left instead of being centred (labels beside a shape).
    left: bool,
    defs: Option<&'a Defs>,
    picture_size: Option<PictureSize<'a>>,
    /// Number of top-level nodes.
    count: usize,
    /// Index in reading order of each top-level node.
    starts: Vec<usize>,
    /// Shapes that belong to a node.
    boxes: Vec<NodeBox>,
    /// Every shape, for the definition parts.
    drawn: Vec<Drawn>,
    /// Next index in reading order while a tree is laid out.
    pre: usize,
    /// Width of the frame (a right-to-left diagram is mirrored in it).
    width: i64,
}

/// A shape: (x, y, w, h) EMU, preset geometry, fill (`None`: no fill), alpha (100000 = opaque), text,
/// text colour, rotation (60000ths of a degree).
#[derive(Clone, Copy)]
struct Spec<'a> {
    rect: (i64, i64, i64, i64),
    prst: &'a str,
    fill: Option<&'a str>,
    alpha: u32,
    text: &'a [String],
    color: &'a str,
    rot: i64,
    /// Coloured outline (2 pt) instead of the thin white one.
    outline: Option<&'a str>,
    /// What the shape stands for.
    role: Role,
    /// Picture fill: relationship id of the image (`a:blip@r:embed`) and its own crop.
    blip: Option<(&'a str, Option<[i32; 4]>)>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `<a:srgbClr val="…"/>`; a name of the theme (`accent1`, `lt1`, …): `<a:schemeClr val="…"/>`.
pub(crate) fn srgb(hex: &str) -> String {
    if hex.starts_with("accent") || hex.starts_with("dk") || hex.starts_with("lt") {
        return format!(r#"<a:schemeClr val="{hex}"/>"#);
    }
    format!(r#"<a:srgbClr val="{hex}"/>"#)
}

/// A colour (XML of one colour element) made `alpha` / 100000 opaque when it is not opaque.
fn with_alpha(color: &str, alpha: u32) -> String {
    match color.strip_suffix("/>") {
        _ if alpha >= 100_000 || color.contains("<a:alpha ") => color.to_owned(),
        // `<a:x val="…"/>` → `<a:x val="…"><a:alpha val="…"/></a:x>`.
        Some(open) => {
            let name = open
                .trim_start_matches('<')
                .split([' ', '>'])
                .next()
                .unwrap_or("a:srgbClr");
            format!(r#"{open}><a:alpha val="{alpha}"/></{name}>"#)
        }
        None => match color.rfind("</") {
            Some(at) => format!(
                r#"{}<a:alpha val="{alpha}"/>{}"#,
                &color[..at],
                &color[at..]
            ),
            None => color.to_owned(),
        },
    }
}

impl Out<'_> {
    /// The style label of the diagram's own definitions for a shape (`node`: it is drawn in a node
    /// colour), with the index and count its colours are spread over.
    fn label(&self, role: Role, node: bool) -> Option<(&'static str, usize, usize)> {
        match role {
            Role::Node(i) | Role::Over(i) | Role::Part(i)
                if node || matches!(role, Role::Over(_)) =>
            {
                Some(("node1", i, self.count))
            }
            Role::Tree(top, level, _) => {
                let name = ["node0", "node2", "node3", "node4"][level.min(3)];
                // Colours of the theme go by the level: there is one node on top.
                Some(match self.look.palette {
                    Palette::Theme(_) => (name, level.min(3), 4),
                    _ => (name, top, self.count),
                })
            }
            Role::Arrow(i) => Some(("sibTrans2D1", i, self.count.saturating_sub(1))),
            Role::Link => Some(("parChTrans1D2", 0, 1)),
            _ => None,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn shape(&mut self, s: &Spec<'_>) {
        // Right to left: the shape mirrored in the frame (rotation reversed, arrows turned round).
        let mirrored;
        let (s, flip) = if self.look.rtl {
            let (x, y, w, h) = s.rect;
            mirrored = Spec {
                rect: (self.width - x - w, y, w, h),
                rot: (21_600_000 - s.rot.rem_euclid(21_600_000)) % 21_600_000,
                ..*s
            };
            (
                &mirrored,
                matches!(s.prst, "rightArrow" | "chevron" | "homePlate"),
            )
        } else {
            (s, false)
        };
        // Node colours follow the palette; the outline look draws them as coloured frames.
        let node = s
            .fill
            .and_then(|c| PALETTE.iter().copied().find(|p| *p == c));
        let looked;
        let s = match node {
            Some(c) => {
                let c = self.look.palette.color(c);
                looked = match self.look.fill {
                    Fill::Outline => Spec {
                        fill: Some("FFFFFF"),
                        alpha: 100_000,
                        color: c,
                        outline: Some(c),
                        ..*s
                    },
                    _ => Spec {
                        fill: Some(c),
                        ..*s
                    },
                };
                &looked
            }
            None => s,
        };
        self.n += 1;
        let (x, y, w, h) = s.rect;
        // The node the shape belongs to (for hit-testing).
        let owner = match s.role {
            Role::Node(i) | Role::Over(i) | Role::Part(i) => self.starts.get(i).copied(),
            Role::Tree(_, _, pre) => Some(pre),
            Role::Arrow(_) | Role::Link | Role::Plain => None,
        };
        if let Some(node) = owner {
            self.boxes.push(NodeBox {
                node,
                rect: s.rect,
                text: !s.text.is_empty(),
            });
        }
        let mut rot = if s.rot == 0 {
            String::new()
        } else {
            format!(r#" rot="{}""#, s.rot)
        };
        if flip {
            // §20.1.7.6 xfrm@flipH: the arrow points the other way.
            rot.push_str(r#" flipH="1""#);
        }
        // Colours: BlueOffice's own, …
        let mut fill_color = s.fill.map(srgb);
        let mut line_color = match (s.prst, s.outline) {
            ("line", _) => Some(srgb("7F7F7F")),
            (_, Some(c)) => Some(srgb(c)),
            // A text box over other shapes: no frame.
            _ if s.fill.is_none() => None,
            // A thin bar: a frame would cover it.
            _ if w.min(h) < 4 * 12_700 => None,
            _ => Some(srgb("FFFFFF")),
        };
        let mut line_w = match (s.prst, s.outline) {
            ("line", _) => Some(19_050),
            (_, Some(_)) => Some(25_400),
            _ => Some(12_700),
        };
        let mut text_color = Some(srgb(s.color));
        let mut style = String::new();
        // … or those of the diagram's own definitions (`dgm:colorsDef` / `dgm:styleDef`).
        let label = self.label(s.role, node.is_some());
        if let Some((name, i, n)) = label {
            let own;
            let colors = match (self.look.palette, self.defs) {
                (Palette::Theme(t), _) => {
                    own = t.label(name);
                    Some(&own)
                }
                (Palette::File, Some(defs)) => defs.color_label(name),
                _ => None,
            };
            let style_el = (self.defs)
                .filter(|_| self.look.fill == Fill::File)
                .and_then(|defs| defs.style_label(name));
            if let Some(st) = style_el {
                style = st.to_owned();
                // The line width comes from the style's line reference.
                if s.prst != "line" && s.outline.is_none() {
                    line_w = None;
                }
            }
            if let Some(c) = colors {
                let outline_look = self.look.fill == Fill::Outline;
                let over = matches!(s.role, Role::Over(_));
                // The colour of the node: that of its frame where only this is coloured.
                let strong = if self.look.palette.lines() && (outline_look || s.blip.is_some()) {
                    &c.line
                } else {
                    &c.fill
                };
                let fill = strong.pick(i, n);
                if let Some(f) = &fill {
                    if s.prst == "line" {
                        // A connector is a line: its colour is the line colour below.
                    } else if outline_look || over || s.blip.is_some() {
                        if !over {
                            line_color = Some(f.clone());
                        }
                        if outline_look {
                            text_color = Some(f.clone());
                        }
                    } else if s.fill.is_some() {
                        fill_color = Some(f.clone());
                    }
                }
                if !outline_look && !over && s.blip.is_none() {
                    if let Some(l) = c.line.pick(i, n) {
                        line_color = Some(l);
                    }
                }
                if !outline_look {
                    match c.text_fill.pick(i, n) {
                        Some(t) => text_color = Some(t),
                        // The style's font reference colours the text.
                        None if style_el.is_some() => text_color = None,
                        None => {}
                    }
                }
            }
        }
        // The look: nodes and arrows of a diagram drawn here.
        let dressed = (node.is_some() || matches!(s.role, Role::Arrow(_)))
            && s.blip.is_none()
            && s.prst != "line";
        let depth = if dressed {
            self.look.fill.depth()
        } else {
            looks::Depth::default()
        };
        if dressed {
            match self.look.fill {
                Fill::Flat if !self.look.palette.lines() => line_color = None,
                Fill::Soft if !self.look.palette.lines() => line_color.clone_from(&fill_color),
                _ => {}
            }
        }
        if self.look.fill == Fill::Soft && (dressed || matches!(s.role, Role::Over(_))) {
            text_color = Some(srgb("dk1"));
        }
        let fill = match (s.blip, &fill_color) {
            (Some((rid, own)), _) => {
                // §20.1.8.55 srcRect: what is left of the picture, cropped to cover its frame.
                let size = self
                    .picture_size
                    .and_then(|f| f(rid))
                    .filter(|(pw, ph)| *pw > 0 && *ph > 0 && w > 0 && h > 0);
                let crop = src_rect(&covering(own, size, (w, h)));
                format!(
                    r#"<a:blipFill><a:blip r:embed="{}"/>{crop}<a:stretch><a:fillRect/></a:stretch></a:blipFill>"#,
                    xml_text(rid)
                )
            }
            (None, Some(c)) if dressed => looks::paint(self.look.fill, &with_alpha(c, s.alpha)),
            (None, Some(c)) => format!("<a:solidFill>{}</a:solidFill>", with_alpha(c, s.alpha)),
            (None, None) => "<a:noFill/>".to_owned(),
        };
        let line = match (&line_color, line_w) {
            (Some(c), Some(lw)) => {
                format!(r#"<a:ln w="{lw}"><a:solidFill>{c}</a:solidFill></a:ln>"#)
            }
            (Some(c), None) => format!("<a:ln><a:solidFill>{c}</a:solidFill></a:ln>"),
            (None, _) => "<a:ln><a:noFill/></a:ln>".to_owned(),
        };
        self.drawn.push(Drawn {
            rect: s.rect,
            prst: s.prst.to_owned(),
            rot: s.rot,
            flip,
            fill: fill_color.as_deref().map(|c| with_alpha(c, s.alpha)),
            line: line_color.clone(),
            line_w: line_w.unwrap_or(12_700),
            ink: text_color.clone(),
            label: label.map(|(name, ..)| name),
            node: owner,
            tree: matches!(s.role, Role::Tree(..)),
            text: s.text.to_vec(),
            size: text_size(h, s.text.len()),
            left: self.left,
            picture: s.blip.map(|_| fill.clone()),
            depth,
        });
        let _ = write!(
            self.xml,
            r#"<dsp:sp modelId="{{B1E50FF2-0000-4000-8000-{n:012X}}}"><dsp:nvSpPr><dsp:cNvPr id="{n}" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm{rot}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{prst}"><a:avLst/></a:prstGeom>{fill}{line}{}{}{}</dsp:spPr>{style}"#,
            depth.effects,
            depth.scene,
            depth.solid,
            n = self.n,
            prst = s.prst
        );
        if !s.text.is_empty() {
            let pt = text_size(h, s.text.len());
            let _ = write!(self.xml, "<dsp:txBody>{BODY}<a:lstStyle/>");
            let algn = if self.left { "l" } else { "ctr" };
            let ink = text_color
                .map(|c| format!("<a:solidFill>{c}</a:solidFill>"))
                .unwrap_or_default();
            for (i, t) in s.text.iter().enumerate() {
                let size = if i == 0 { pt * 100 } else { pt * 80 };
                let _ = write!(
                    self.xml,
                    r#"<a:p><a:pPr algn="{algn}"/><a:r><a:rPr lang="vi-VN" sz="{size}">{ink}</a:rPr><a:t>{}</a:t></a:r></a:p>"#,
                    esc(t)
                );
            }
            self.xml.push_str("</dsp:txBody>");
        }
        self.xml.push_str("</dsp:sp>");
    }

    /// The colour of top-level node `i` in the diagram's palette.
    fn tone(&self, i: usize) -> &'static str {
        self.look.palette.color(PALETTE[i % PALETTE.len()])
    }

    /// The colour of text drawn over node `i` by a separate text box.
    fn ink(&self, i: usize) -> &'static str {
        match self.look.fill {
            Fill::Outline => self.tone(i),
            Fill::Soft => "dk1",
            _ if self.look.palette.lines() => "dk1",
            _ => "FFFFFF",
        }
    }

    /// Node `i` of the diagram: a shape in its palette colour with white text.
    fn node(&mut self, rect: (i64, i64, i64, i64), prst: &str, i: usize, text: &[String]) {
        self.shape(&Spec {
            rect,
            prst,
            fill: Some(PALETTE[i % PALETTE.len()]),
            alpha: 100_000,
            text,
            color: "FFFFFF",
            rot: 0,
            outline: None,
            role: Role::Node(i),
            blip: None,
        });
    }

    /// A shape that is not a node (`fill`: `None` = a text box).
    fn plain(
        &mut self,
        rect: (i64, i64, i64, i64),
        prst: &str,
        fill: Option<&str>,
        text: &[String],
        (color, role): (&str, Role),
    ) {
        self.shape(&Spec {
            rect,
            prst,
            fill,
            alpha: 100_000,
            text,
            color,
            rot: 0,
            outline: None,
            role,
            blip: None,
        });
    }

    /// The picture frame of node `i`, framed in the node's colour: the node's picture, else a light box with a small landscape mark (BlueOffice's own
    /// placeholder drawing).
    fn frame(
        &mut self,
        (x, y, w, h): (i64, i64, i64, i64),
        prst: &str,
        i: usize,
        node: &DiagramNode,
    ) {
        let picture = node.picture.as_deref();
        let tone = self.tone(i);
        self.shape(&Spec {
            rect: (x, y, w, h),
            prst,
            fill: Some("E7ECF2"),
            alpha: 100_000,
            text: &[],
            color: "000000",
            rot: 0,
            outline: Some(tone),
            role: Role::Part(i),
            blip: picture.map(|rid| (rid, node.crop)),
        });
        if picture.is_some() {
            return;
        }
        let m = w.min(h);
        self.plain(
            (x + w / 2 - m / 4, y + h / 2 - m / 10, m / 2, m * 3 / 10),
            "triangle",
            Some("B4BFCC"),
            &[],
            ("000000", Role::Plain),
        );
        self.plain(
            (x + w / 2 + m / 10, y + h / 2 - m / 4, m / 8, m / 8),
            "ellipse",
            Some("B4BFCC"),
            &[],
            ("000000", Role::Plain),
        );
    }

    /// A straight bar from one point to another (any direction), `t` thick.
    fn bar(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), t: f64) {
        let len = (x2 - x1).hypot(y2 - y1);
        let (mx, my) = (f64::midpoint(x1, x2), f64::midpoint(y1, y2));
        let deg = (y2 - y1).atan2(x2 - x1).to_degrees().rem_euclid(360.0);
        self.shape(&Spec {
            rect: (
                (mx - len / 2.0) as i64,
                (my - t / 2.0) as i64,
                len as i64,
                t as i64,
            ),
            prst: "rect",
            fill: Some("A6A6A6"),
            alpha: 100_000,
            text: &[],
            color: "000000",
            rot: (deg * 60_000.0) as i64,
            outline: None,
            role: Role::Plain,
            blip: None,
        });
    }

    fn line(&mut self, x1: i64, y1: i64, x2: i64, y2: i64) {
        let (x, w) = (x1.min(x2), (x2 - x1).abs());
        let (y, h) = (y1.min(y2), (y2 - y1).abs());
        self.shape(&Spec {
            rect: (x, y, w, h),
            prst: "line",
            fill: None,
            alpha: 100_000,
            text: &[],
            color: "000000",
            rot: 0,
            outline: None,
            role: Role::Link,
            blip: None,
        });
    }
}

/// The crop (left, top, right, bottom in 1000ths of a percent) with which what `own` leaves of a
/// picture of `size` pixels covers a `w` × `h` frame.
fn covering(own: Option<[i32; 4]>, size: Option<(u32, u32)>, (w, h): (i64, i64)) -> [i64; 4] {
    let own = own.filter(crops).unwrap_or_default();
    let [l, t, r, b] = own.map(|v| f64::from(v) / 100_000.0);
    let (left_w, left_h) = (1.0 - l - r, 1.0 - t - b);
    let (mut x, mut y) = (0.0, 0.0);
    if let Some((pw, ph)) = size {
        let frame = w as f64 / h as f64;
        let image = f64::from(pw) * left_w / (f64::from(ph) * left_h);
        if image > frame {
            x = (1.0 - frame / image) / 2.0 * left_w;
        } else {
            y = (1.0 - image / frame) / 2.0 * left_h;
        }
    }
    [l + x, t + y, r + x, b + y].map(|v| (v * 100_000.0).round() as i64)
}

/// `a:srcRect` of a crop; nothing when nothing is cut off.
fn src_rect(crop: &[i64; 4]) -> String {
    let mut out = String::new();
    for (side, v) in ["l", "t", "r", "b"].into_iter().zip(crop) {
        if *v != 0 {
            let _ = write!(out, r#" {side}="{v}""#);
        }
    }
    if out.is_empty() {
        out
    } else {
        format!("<a:srcRect{out}/>")
    }
}

/// Body properties of the text of every shape laid out here: its sizes are not fitted yet
/// ([`crate::diagram::fit_drawing`]).
pub(crate) const BODY: &str = r#"<a:bodyPr anchor="ctr" wrap="square" lIns="45720" rIns="45720" tIns="45720" bIns="45720"><a:normAutofit/></a:bodyPr>"#;

/// Text size (pt) from the height of the box, 8–20 pt: a quarter of it for one line, and room for
/// the smaller lines of sub-items below. Longer text gets smaller when the drawing is fitted
/// ([`crate::diagram::fit_drawing`]).
fn text_size(h: i64, lines: usize) -> i64 {
    let more = lines.saturating_sub(1) as i64;
    ((h / 12_700) * 5 / (20 + 6 * more)).clamp(8, 20)
}

/// The text of a node with its children's texts as further paragraphs (list and process layouts).
fn with_children(n: &DiagramNode) -> Vec<String> {
    let mut t = n.text.clone();
    for c in &n.children {
        t.extend(c.text.iter().map(|s| format!("• {s}")));
    }
    t
}

/// Shapes (EMU, relative to a `w` × `h` frame) laying out `nodes` in `cat`.
#[must_use]
pub fn layout_shapes(
    nodes: &[DiagramNode],
    layout: Layout,
    look: Look,
    w: i64,
    h: i64,
) -> Vec<ShapeNode> {
    let xml = drawing_xml(nodes, layout, look, w, h);
    crate::diagram::drawing_shapes(xml.as_bytes(), "/diagram-layout.xml").unwrap_or_default()
}

/// Number of nodes of a tree.
pub(crate) fn count_nodes(nodes: &[DiagramNode]) -> usize {
    nodes.iter().map(|n| 1 + count_nodes(&n.children)).sum()
}

/// The diagram drawing part ([MS-ODRAWXML] `dsp:drawing`) laying out `nodes` with `layout` in a
/// `w` × `h` EMU frame.
#[must_use]
pub fn drawing_xml(nodes: &[DiagramNode], layout: Layout, look: Look, w: i64, h: i64) -> String {
    drawing_xml_with(nodes, layout, &look.into(), w, h)
}

/// [`drawing_xml`] with the diagram's own definitions and picture sizes.
#[must_use]
pub fn drawing_xml_with(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'_>,
    w: i64,
    h: i64,
) -> String {
    let out = lay(nodes, layout, styling, w, h);
    // The relationship namespace is declared only when a picture needs it (other diagrams are
    // written as before).
    let r = if out.xml.contains(" r:embed=") {
        format!(r#" xmlns:r="{R}""#)
    } else {
        String::new()
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<dsp:drawing xmlns:dgm="{DGM}" xmlns:dsp="{DSP}" xmlns:a="{A}"{r}><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>{}</dsp:spTree></dsp:drawing>"#,
        out.xml
    )
}

/// The shapes of `layout` that belong to a node, in drawing order (the last one is on top): which
/// node a point of the frame is on.
#[must_use]
pub fn node_boxes(nodes: &[DiagramNode], layout: Layout, w: i64, h: i64) -> Vec<NodeBox> {
    node_boxes_with(nodes, layout, Look::default(), w, h)
}

/// [`node_boxes`] of a diagram drawn with `look` (a right-to-left diagram is mirrored).
#[must_use]
pub fn node_boxes_with(
    nodes: &[DiagramNode],
    layout: Layout,
    look: Look,
    w: i64,
    h: i64,
) -> Vec<NodeBox> {
    lay(nodes, layout, &look.into(), w, h).boxes
}

#[allow(clippy::too_many_lines)]
fn lay<'a>(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'a>,
    w: i64,
    h: i64,
) -> Out<'a> {
    let mut starts = Vec::with_capacity(nodes.len());
    let mut at = 0;
    for n in nodes {
        starts.push(at);
        at += 1 + count_nodes(&n.children);
    }
    let mut out = Out {
        xml: String::new(),
        n: 0,
        look: styling.look,
        left: false,
        defs: styling.defs,
        picture_size: styling.picture_size,
        count: nodes.len(),
        starts,
        boxes: Vec::new(),
        drawn: Vec::new(),
        pre: 0,
        width: w,
    };
    let n = nodes.len() as i64;
    if n > 0 && w > 0 && h > 0 {
        match layout {
            Layout::ListVertical => list_vertical(&mut out, nodes, w, h),
            Layout::ProcessChevron => process_chevron(&mut out, nodes, w, h),
            Layout::ProcessVertical => process_vertical(&mut out, nodes, w, h),
            Layout::CycleRadial => cycle_radial(&mut out, nodes, w, h),
            Layout::MatrixCentered => matrix_centered(&mut out, nodes, w, h),
            Layout::PyramidInverted => pyramid_inverted(&mut out, nodes, w, h),
            Layout::RelationshipTarget => relationship_target(&mut out, nodes, w, h),
            Layout::Picture => picture_cards(&mut out, nodes, w, h),
            Layout::PictureStrip => picture_strip(&mut out, nodes, w, h),
            Layout::ListColumns => more::list_columns(&mut out, nodes, w, h),
            Layout::ProcessSteps => more::process_steps(&mut out, nodes, w, h),
            Layout::ProcessTimeline => more::process_timeline(&mut out, nodes, w, h),
            Layout::CycleBlocks => more::cycle_blocks(&mut out, nodes, w, h),
            Layout::HierarchyTable => tree::table(&mut out, nodes, w, h),
            Layout::MatrixTitled => more::matrix_titled(&mut out, nodes, w, h),
            Layout::PyramidList => more::pyramid_list(&mut out, nodes, w, h),
            Layout::RelationshipResult => more::relationship_result(&mut out, nodes, w, h),
            Layout::PictureCaption => more::picture_caption(&mut out, nodes, w, h),
            Layout::PictureCircles => more::picture_circles(&mut out, nodes, w, h),
            Layout::List => {
                // Rows of blocks, as square as the frame allows.
                let cols = ((n as f64 * w as f64 / h as f64).sqrt().round() as i64).clamp(1, n);
                let rows = (n + cols - 1) / cols;
                let (cw, ch) = (w / cols, h / rows);
                for (i, node) in nodes.iter().enumerate() {
                    let (r, c) = (i as i64 / cols, i as i64 % cols);
                    out.shape(&Spec {
                        rect: (c * cw + cw / 20, r * ch + ch / 20, cw * 9 / 10, ch * 9 / 10),
                        prst: "roundRect",
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 100_000,
                        text: &with_children(node),
                        color: "FFFFFF",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                }
            }
            Layout::Process => {
                // Boxes 1, arrows 0.4 wide, in one row; the row is centred vertically.
                let unit = (w as f64 / (n as f64 + 0.4 * (n - 1) as f64)) as i64;
                let bh = h.min(unit * 3 / 4).max(1);
                let y = (h - bh) / 2;
                for (i, node) in nodes.iter().enumerate() {
                    let x = (i as f64 * 1.4 * unit as f64) as i64;
                    out.shape(&Spec {
                        rect: (x, y, unit, bh),
                        prst: "roundRect",
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 100_000,
                        text: &with_children(node),
                        color: "FFFFFF",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                    if (i as i64) + 1 < n {
                        let aw = unit * 3 / 10;
                        let ah = bh.min(unit) * 2 / 5;
                        out.shape(&Spec {
                            rect: (x + unit + unit / 20, y + (bh - ah) / 2, aw, ah),
                            prst: "rightArrow",
                            fill: Some("A6A6A6"),
                            alpha: 100_000,
                            text: &[],
                            color: "000000",
                            rot: 0,
                            outline: None,
                            role: Role::Arrow(i),
                            blip: None,
                        });
                    }
                }
            }
            Layout::Cycle => {
                // Circles evenly on a ring (first at the top, clockwise), arrows between them.
                let side = w.min(h) as f64;
                let d = (side * 0.3).min(std::f64::consts::PI * side * 0.35 / n as f64 * 1.2);
                let r = side / 2.0 - d / 2.0;
                let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
                let at = |k: f64| {
                    let a =
                        -std::f64::consts::FRAC_PI_2 + 2.0 * std::f64::consts::PI * k / n as f64;
                    (cx + r * a.cos(), cy + r * a.sin(), a)
                };
                for (i, node) in nodes.iter().enumerate() {
                    let (x, y, _) = at(i as f64);
                    out.shape(&Spec {
                        rect: (
                            (x - d / 2.0) as i64,
                            (y - d / 2.0) as i64,
                            d as i64,
                            d as i64,
                        ),
                        prst: "ellipse",
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 100_000,
                        text: &with_children(node),
                        color: "FFFFFF",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                }
                if n > 1 {
                    for i in 0..n {
                        let (x, y, a) = at(i as f64 + 0.5);
                        let (aw, ah) = (d * 0.35, d * 0.2);
                        // Pointing along the ring (tangent, clockwise).
                        let deg = (a + std::f64::consts::FRAC_PI_2).to_degrees();
                        out.shape(&Spec {
                            rect: (
                                (x - aw / 2.0) as i64,
                                (y - ah / 2.0) as i64,
                                aw as i64,
                                ah as i64,
                            ),
                            prst: "rightArrow",
                            fill: Some("A6A6A6"),
                            alpha: 100_000,
                            text: &[],
                            color: "000000",
                            rot: (deg.rem_euclid(360.0) * 60_000.0) as i64,
                            outline: None,
                            role: Role::Arrow(i as usize),
                            blip: None,
                        });
                    }
                }
            }
            Layout::Hierarchy | Layout::HierarchyHorizontal => {
                tree::chart(&mut out, nodes, layout, w, h);
            }
            Layout::Matrix => {
                // Square grid of quadrants.
                let side = ((n as f64).sqrt().ceil() as i64).max(2);
                let (cw, ch) = (w / side, h / side);
                for (i, node) in nodes.iter().enumerate() {
                    let (r, c) = (i as i64 / side, i as i64 % side);
                    out.shape(&Spec {
                        rect: (
                            c * cw + cw / 40,
                            r * ch + ch / 40,
                            cw * 19 / 20,
                            ch * 19 / 20,
                        ),
                        prst: "roundRect",
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 100_000,
                        text: &with_children(node),
                        color: "FFFFFF",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                }
            }
            Layout::Pyramid => {
                // Levels top to bottom, each wider; the top one a triangle.
                let lh = h / n;
                for (i, node) in nodes.iter().enumerate() {
                    let k = i as i64;
                    let (top_w, bot_w) = (w * k / n, w * (k + 1) / n);
                    let prst = if k == 0 { "triangle" } else { "trapezoid" };
                    let bw = bot_w.max(top_w);
                    out.shape(&Spec {
                        rect: ((w - bw) / 2, k * lh, bw, lh),
                        prst,
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 100_000,
                        text: &with_children(node),
                        color: "FFFFFF",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                }
            }
            Layout::Relationship => {
                // Overlapping translucent circles in a row.
                let d = (w as f64 / (1.0 + 0.7 * (n - 1) as f64)).min(h as f64) as i64;
                let step = d * 7 / 10;
                let x0 = (w - (d + step * (n - 1))) / 2;
                for (i, node) in nodes.iter().enumerate() {
                    out.shape(&Spec {
                        rect: (x0 + i as i64 * step, (h - d) / 2, d, d),
                        prst: "ellipse",
                        fill: Some(PALETTE[i % PALETTE.len()]),
                        alpha: 50_000,
                        text: &with_children(node),
                        color: "1F1F1F",
                        rot: 0,
                        outline: None,
                        role: Role::Node(i),
                        blip: None,
                    });
                }
            }
        }
    }
    out
}

/// The texts of a node's children as bullet lines.
pub(crate) fn bullets(n: &DiagramNode) -> Vec<String> {
    n.children
        .iter()
        .flat_map(|c| c.text.iter().map(|s| format!("• {s}")))
        .collect()
}

/// One row per item: the title on the left, its sub-items in a light box beside it (a title without
/// sub-items takes the whole row).
fn list_vertical(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let rh = h / nodes.len() as i64;
    for (i, node) in nodes.iter().enumerate() {
        let (y, bh) = (i as i64 * rh + rh / 20, rh * 9 / 10);
        if node.children.is_empty() {
            out.node((0, y, w, bh), "roundRect", i, &node.text);
            continue;
        }
        let tw = w * 3 / 10;
        out.node((0, y, tw, bh), "roundRect", i, &node.text);
        let gap = w / 50;
        out.plain(
            (tw + gap, y, w - tw - gap, bh),
            "rect",
            Some("F2F2F2"),
            &bullets(node),
            ("1F1F1F", Role::Part(i)),
        );
    }
}

/// A row of chevrons, each reaching 15 % of its width into the next; the first has a flat back.
fn process_chevron(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let cw = (w as f64 / (1.0 + 0.85 * (n - 1) as f64)) as i64;
    let bh = h.min(cw * 3 / 5).max(1);
    for (i, node) in nodes.iter().enumerate() {
        let prst = if i == 0 { "homePlate" } else { "chevron" };
        out.node(
            (i as i64 * cw * 85 / 100, (h - bh) / 2, cw, bh),
            prst,
            i,
            &with_children(node),
        );
    }
}

/// Steps top to bottom (boxes 1, arrows 0.4 high).
fn process_vertical(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let unit = (h as f64 / (n as f64 + 0.4 * (n - 1) as f64)) as i64;
    let bw = w * 8 / 10;
    for (i, node) in nodes.iter().enumerate() {
        let y = (i as f64 * 1.4 * unit as f64) as i64;
        out.node((w / 10, y, bw, unit), "roundRect", i, &with_children(node));
        if (i as i64) + 1 < n {
            let (aw, ah) = (unit.min(bw) * 2 / 5, unit * 3 / 10);
            out.plain(
                ((w - aw) / 2, y + unit + unit / 20, aw, ah),
                "downArrow",
                Some("A6A6A6"),
                &[],
                ("000000", Role::Arrow(i)),
            );
        }
    }
}

/// The first item in the middle, the others evenly on a ring around it (first at the top,
/// clockwise), each joined to the middle by a spoke.
fn cycle_radial(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let Some((first, rest)) = nodes.split_first() else {
        return;
    };
    let m = rest.len();
    let side = w.min(h) as f64;
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let d = (side * 0.28).min(PI * side * 0.36 / m.max(1) as f64 * 1.1);
    let r = side / 2.0 - d / 2.0;
    let at = |k: usize| {
        let a = -FRAC_PI_2 + 2.0 * PI * k as f64 / m as f64;
        (cx + r * a.cos(), cy + r * a.sin())
    };
    for k in 0..m {
        out.bar((cx, cy), at(k), d * 0.06);
    }
    for (k, node) in rest.iter().enumerate() {
        let (x, y) = at(k);
        out.node(
            (
                (x - d / 2.0) as i64,
                (y - d / 2.0) as i64,
                d as i64,
                d as i64,
            ),
            "ellipse",
            k + 1,
            &with_children(node),
        );
    }
    // The ring circles are at most 0.28 of the side, so 0.34 in the middle never touches them.
    let c = if m == 0 { side * 0.6 } else { side * 0.34 };
    out.node(
        (
            (cx - c / 2.0) as i64,
            (cy - c / 2.0) as i64,
            c as i64,
            c as i64,
        ),
        "ellipse",
        0,
        &with_children(first),
    );
}

/// The first item in a dark ellipse over the middle of a grid of the other items.
fn matrix_centered(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let Some((first, rest)) = nodes.split_first() else {
        return;
    };
    // Two columns, whatever the number: the middle one of three would lie under the ellipse.
    let rows = (rest.len().div_ceil(2) as i64).max(2);
    let (cw, ch) = (w / 2, h / rows);
    for (k, node) in rest.iter().enumerate() {
        let (r, c) = (k as i64 / 2, k as i64 % 2);
        out.node(
            (
                c * cw + cw / 40,
                r * ch + ch / 40,
                cw * 19 / 20,
                ch * 19 / 20,
            ),
            "roundRect",
            k + 1,
            &with_children(node),
        );
    }
    let (bw, bh) = if rest.is_empty() {
        (w * 8 / 10, h * 8 / 10)
    } else if rest.len() > 4 {
        (w / 4, h / 4)
    } else {
        (w / 3, h / 3)
    };
    out.plain(
        ((w - bw) / 2, (h - bh) / 2, bw, bh),
        "ellipse",
        Some("3F4752"),
        &with_children(first),
        ("FFFFFF", Role::Node(0)),
    );
}

/// Levels top to bottom, each narrower; the last a triangle pointing down. The shapes are the
/// pyramid's turned half a turn, so each text is a separate upright box over its level.
fn pyramid_inverted(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let lh = h / n;
    for (i, node) in nodes.iter().enumerate() {
        let k = i as i64;
        let bw = w * (n - k) / n;
        let rect = ((w - bw) / 2, k * lh, bw, lh);
        out.shape(&Spec {
            rect,
            prst: if k == n - 1 { "triangle" } else { "trapezoid" },
            fill: Some(PALETTE[i % PALETTE.len()]),
            alpha: 100_000,
            text: &[],
            color: "FFFFFF",
            rot: 180 * 60_000,
            outline: None,
            role: Role::Node(i),
            blip: None,
        });
        let ink = out.ink(i);
        out.plain(
            rect,
            "rect",
            None,
            &with_children(node),
            (ink, Role::Over(i)),
        );
    }
}

/// Rings around the first item (one ring per further item, the last the largest) on the left; each
/// label on the right, joined by a leader to the top of its ring.
fn relationship_target(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len();
    let d = (w * 55 / 100).min(h) as f64;
    let (cx, cy) = (d / 2.0, h as f64 / 2.0);
    for k in (0..n).rev() {
        let dk = d * (k + 1) as f64 / n as f64;
        out.node(
            (
                (cx - dk / 2.0) as i64,
                (cy - dk / 2.0) as i64,
                dk as i64,
                dk as i64,
            ),
            "ellipse",
            k,
            &[],
        );
    }
    // Ring `k` shows as a band `d / 2n` wide; its label sits level with the band's top middle.
    let band = d / (2 * n) as f64;
    let lx = d + w as f64 / 25.0;
    out.left = true;
    for (k, node) in nodes.iter().enumerate() {
        let y = cy - band * (k as f64 + 0.5);
        out.bar((cx, y), (lx, y), (band * 0.06).max(9_525.0));
        out.plain(
            (
                lx as i64,
                (y - band / 2.0) as i64,
                w - lx as i64,
                band as i64,
            ),
            "rect",
            None,
            &with_children(node),
            ("1F1F1F", Role::Part(k)),
        );
    }
    out.left = false;
}

/// A grid of cards: a picture frame over the caption.
fn picture_cards(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let cols = ((n as f64 * w as f64 / h as f64).sqrt().round() as i64).clamp(1, n);
    let rows = (n + cols - 1) / cols;
    let (cw, ch) = (w / cols, h / rows);
    for (i, node) in nodes.iter().enumerate() {
        let (x, y) = (
            i as i64 % cols * cw + cw / 20,
            i as i64 / cols * ch + ch / 20,
        );
        let (bw, bh) = (cw * 9 / 10, ch * 9 / 10);
        out.frame((x, y, bw, bh * 65 / 100), "rect", i, node);
        out.node(
            (x, y + bh * 70 / 100, bw, bh * 30 / 100),
            "roundRect",
            i,
            &with_children(node),
        );
    }
}

/// One row per item: a round picture frame on the left, the caption beside it.
fn picture_strip(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let rh = h / nodes.len() as i64;
    for (i, node) in nodes.iter().enumerate() {
        let (y, bh) = (i as i64 * rh + rh / 20, rh * 9 / 10);
        let d = bh.min(w / 3);
        out.frame((0, y + (bh - d) / 2, d, d), "ellipse", i, node);
        let gap = w / 40;
        out.node(
            (d + gap, y, w - d - gap, bh),
            "roundRect",
            i,
            &with_children(node),
        );
    }
}

pub(crate) const DGM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const DSP: &str = "http://schemas.microsoft.com/office/drawing/2008/diagram";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

impl Category {
    /// The category name of §21.4.2.3 `cat@type`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Category::List => "list",
            Category::Process => "process",
            Category::Cycle => "cycle",
            Category::Hierarchy => "hierarchy",
            Category::Matrix => "matrix",
            Category::Pyramid => "pyramid",
            Category::Relationship => "relationship",
            Category::Picture => "picture",
        }
    }

    /// The category of a name (`list`, `process`, …).
    #[must_use]
    pub fn parse(name: &str) -> Option<Category> {
        Some(match name {
            "list" => Category::List,
            "process" => Category::Process,
            "cycle" => Category::Cycle,
            "hierarchy" => Category::Hierarchy,
            "matrix" => Category::Matrix,
            "pyramid" => Category::Pyramid,
            "relationship" => Category::Relationship,
            "picture" => Category::Picture,
            _ => return None,
        })
    }
}

/// Nodes of an outline: (text, level) lines, level 0 = top level; a line deeper than the one before
/// it becomes that line's child (levels are clamped to one more than the previous line).
#[must_use]
pub fn nodes_from_outline(lines: &[(String, usize)]) -> Vec<DiagramNode> {
    fn take(lines: &[(String, usize)], i: &mut usize, level: usize) -> Vec<DiagramNode> {
        let mut out = Vec::new();
        while *i < lines.len() && lines[*i].1 >= level {
            let text = lines[*i].0.clone();
            *i += 1;
            let children = if *i < lines.len() && lines[*i].1 > level {
                take(lines, i, level + 1)
            } else {
                Vec::new()
            };
            out.push(DiagramNode {
                // An empty line is a node without text (an empty shape).
                text: if text.is_empty() {
                    Vec::new()
                } else {
                    vec![text]
                },
                children,
                picture: None,
                assistant: false,
                ..DiagramNode::default()
            });
        }
        out
    }
    let mut clamped = Vec::with_capacity(lines.len());
    let mut prev = 0usize;
    for (k, (t, l)) in lines.iter().enumerate() {
        let l = if k == 0 { 0 } else { (*l).min(prev + 1) };
        clamped.push((t.clone(), l));
        prev = l;
    }
    let mut i = 0;
    take(&clamped, &mut i, 0)
}

/// The outline of nodes (inverse of [`nodes_from_outline`]): one line per node, paragraphs joined.
#[must_use]
pub fn outline_of(nodes: &[DiagramNode]) -> Vec<(String, usize)> {
    fn walk(n: &[DiagramNode], level: usize, out: &mut Vec<(String, usize)>) {
        for d in n {
            out.push((d.text.join(" "), level));
            walk(&d.children, level + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, 0, &mut out);
    out
}

/// The picture (relationship id) of every node, in outline order ([`outline_of`]).
#[must_use]
pub fn outline_pictures(nodes: &[DiagramNode]) -> Vec<Option<String>> {
    fn walk(n: &[DiagramNode], out: &mut Vec<Option<String>>) {
        for d in n {
            out.push(d.picture.clone());
            walk(&d.children, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// Give the nodes their pictures, in outline order (missing entries: no picture).
pub fn set_outline_pictures(nodes: &mut [DiagramNode], pictures: &[Option<String>]) {
    fn walk(n: &mut [DiagramNode], pictures: &[Option<String>], at: &mut usize) {
        for d in n {
            d.picture = pictures.get(*at).cloned().flatten();
            *at += 1;
            walk(&mut d.children, pictures, at);
        }
    }
    walk(nodes, pictures, &mut 0);
}

/// Which nodes are assistants, in outline order ([`outline_of`]).
#[must_use]
pub fn outline_assistants(nodes: &[DiagramNode]) -> Vec<bool> {
    fn walk(n: &[DiagramNode], out: &mut Vec<bool>) {
        for d in n {
            out.push(d.assistant);
            walk(&d.children, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// Mark the assistants, in outline order; a top-level node is never an assistant (it has no
/// parent).
pub fn set_outline_assistants(nodes: &mut [DiagramNode], assistants: &[bool]) {
    fn walk(n: &mut [DiagramNode], flags: &[bool], at: &mut usize, top: bool) {
        for d in n {
            d.assistant = !top && flags.get(*at).copied().unwrap_or(false);
            *at += 1;
            walk(&mut d.children, flags, at, false);
        }
    }
    walk(nodes, assistants, &mut 0, true);
}

/// How the children of every node hang and what is cut off its picture, in outline order.
#[must_use]
pub fn outline_extras(nodes: &[DiagramNode]) -> Vec<(Branch, Option<[i32; 4]>)> {
    fn walk(n: &[DiagramNode], out: &mut Vec<(Branch, Option<[i32; 4]>)>) {
        for d in n {
            out.push((d.branch, d.crop));
            walk(&d.children, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// Give the nodes what [`outline_extras`] reads; a node without a picture has no crop.
pub fn set_outline_extras(nodes: &mut [DiagramNode], extras: &[(Branch, Option<[i32; 4]>)]) {
    fn walk(n: &mut [DiagramNode], extras: &[(Branch, Option<[i32; 4]>)], at: &mut usize) {
        for d in n {
            let (branch, crop) = extras.get(*at).copied().unwrap_or_default();
            d.branch = branch;
            d.crop = crop.filter(|c| d.picture.is_some() && crops(c));
            *at += 1;
            walk(&mut d.children, extras, at);
        }
    }
    walk(nodes, extras, &mut 0);
}

/// The parts of a new SmartArt (ECMA-376 Part 1, §21.4): data model, layout definition, quick style,
/// colours and the drawing part.
pub struct DiagramParts {
    /// `dgm:dataModel` (its `dsp:dataModelExt@relId` names `drawing_rel` of the host part).
    pub data: Vec<u8>,
    /// `dgm:layoutDef` naming the BlueOffice layout and its category.
    pub layout: Vec<u8>,
    /// `dgm:styleDef`.
    pub style: Vec<u8>,
    /// `dgm:colorsDef`.
    pub colors: Vec<u8>,
    /// `dsp:drawing` laid out for the frame.
    pub drawing: Vec<u8>,
}

/// Layout id of a BlueOffice layout (`dgm:layoutDef@uniqueId`, `dgm:prSet@loTypeId`).
#[must_use]
pub fn layout_id(layout: Layout) -> String {
    format!("{LAYOUT_ID}{}", layout.name())
}

pub(crate) fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The data model of `nodes` (§21.4.3): the document point, one point per node and `parOf`
/// connections in order, plus the extension naming the drawing part relationship `drawing_rel` (none
/// when it is empty).
#[must_use]
pub fn data_model_xml(
    nodes: &[DiagramNode],
    layout: Layout,
    look: Look,
    drawing_rel: &str,
) -> String {
    data_model_xml_with(nodes, layout, &look.into(), drawing_rel)
}

/// Quick style and colours ids of the document point (`prSet@qsTypeId` / `@csTypeId`) and whether
/// the diagram's own quick style / colours parts are kept.
fn def_ids(styling: &Styling<'_>) -> ((String, bool), (String, bool)) {
    let look = styling.look;
    let own = |file: bool, xml: Option<&Vec<u8>>, id: Option<&String>, ours: String| {
        if file && xml.is_some() {
            (id.cloned().unwrap_or_default(), true)
        } else {
            (ours, false)
        }
    };
    let d = styling.defs;
    let fill = if look.fill == Fill::File {
        Fill::Solid
    } else {
        look.fill
    };
    let palette = if look.palette == Palette::File {
        Palette::Colorful
    } else {
        look.palette
    };
    (
        own(
            look.fill == Fill::File,
            d.and_then(|d| d.style_xml.as_ref()),
            d.and_then(|d| d.style_id.as_ref()),
            format!("{STYLE_ID}{}", fill.name()),
        ),
        own(
            look.palette == Palette::File,
            d.and_then(|d| d.colors_xml.as_ref()),
            d.and_then(|d| d.colors_id.as_ref()),
            format!("{COLORS_ID}{}", palette.name()),
        ),
    )
}

/// [`data_model_xml`] with the diagram's own definitions kept ([`Palette::File`] / [`Fill::File`]).
#[must_use]
pub fn data_model_xml_with(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'_>,
    drawing_rel: &str,
) -> String {
    data_model(nodes, layout, styling, drawing_rel, &[])
}

/// [`data_model_xml_with`] with the presentation points of the pictures of `drawn`.
fn data_model(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'_>,
    drawing_rel: &str,
    drawn: &[Drawn],
) -> String {
    fn id(n: usize) -> String {
        format!("{{B1E50FF1-0000-4000-8000-{n:012X}}}")
    }
    fn walk(
        nodes: &[DiagramNode],
        parent: &str,
        next: &mut usize,
        pts: &mut String,
        pres: &mut String,
        cxns: &mut String,
    ) {
        for (ord, n) in nodes.iter().enumerate() {
            *next += 1;
            let me = id(*next);
            let paras: String = if n.text.is_empty() {
                r#"<a:p><a:endParaRPr lang="vi-VN"/></a:p>"#.to_owned()
            } else {
                n.text.iter().fold(String::new(), |mut acc, t| {
                    let _ = write!(
                        acc,
                        r#"<a:p><a:r><a:rPr lang="vi-VN"/><a:t>{}</a:t></a:r></a:p>"#,
                        xml_text(t)
                    );
                    acc
                })
            };
            // §20.1.8.14 blipFill: the node's picture, in a presentation point of the node. In the
            // node's own properties it would fill every shape that shows the node.
            if let Some(rid) = &n.picture {
                let _ = write!(
                    pres,
                    r#"<dgm:pt modelId="{{B1E50FF4-0000-4000-8000-{next:012X}}}" type="pres"><dgm:prSet presAssocID="{me}" presName="picture" presStyleCnt="0"/><dgm:spPr><a:blipFill><a:blip r:embed="{}"/>{}<a:stretch><a:fillRect/></a:stretch></a:blipFill></dgm:spPr></dgm:pt>"#,
                    xml_text(rid),
                    src_rect(&n.crop.unwrap_or_default().map(i64::from))
                );
            }
            // §21.4.7 hierBranch, a layout variable of the node's presentation point.
            if n.branch != Branch::Standard {
                let _ = write!(
                    pres,
                    r#"<dgm:pt modelId="{{B1E50FF5-0000-4000-8000-{next:012X}}}" type="pres"><dgm:prSet presAssocID="{me}" presName="hierRoot" presStyleCnt="0"><dgm:presLayoutVars><dgm:hierBranch val="{}"/></dgm:presLayoutVars></dgm:prSet><dgm:spPr/></dgm:pt>"#,
                    n.branch.value()
                );
            }
            // ST_PtType `asst`: an assistant of its parent.
            let kind = if n.assistant { r#" type="asst""# } else { "" };
            let _ = write!(
                pts,
                r#"<dgm:pt modelId="{me}"{kind}><dgm:prSet phldrT="[Text]"/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/>{paras}</dgm:t></dgm:pt>"#
            );
            *next += 1;
            let _ = write!(
                cxns,
                r#"<dgm:cxn modelId="{}" srcId="{parent}" destId="{me}" srcOrd="{ord}" destOrd="0"/>"#,
                id(*next)
            );
            walk(&n.children, &me, next, pts, pres, cxns);
        }
    }
    let doc = id(0);
    let ((qs, _), (cs, _)) = def_ids(styling);
    // Right to left: the layout variable `dgm:dir` reversed (CT_LayoutVariablePropertySet).
    let vars = if styling.look.rtl {
        r#"><dgm:presLayoutVars><dgm:dir val="rev"/></dgm:presLayoutVars></dgm:prSet>"#
    } else {
        "/>"
    };
    let mut pts = format!(
        r#"<dgm:pt modelId="{doc}" type="doc"><dgm:prSet loTypeId="{}" loCatId="{}" qsTypeId="{}" csTypeId="{}"{vars}<dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="vi-VN"/></a:p></dgm:t></dgm:pt>"#,
        layout_id(layout),
        layout.category().name(),
        xml_text(&qs),
        xml_text(&cs)
    );
    let mut cxns = String::new();
    let mut next = 0;
    let mut pictures = String::new();
    walk(nodes, &doc, &mut next, &mut pts, &mut pictures, &mut cxns);
    pts.push_str(&pictures);
    let (pres, of) = diagram_defs::picture_points(drawn, &doc, &layout_id(layout));
    pts.push_str(&pres);
    cxns.push_str(&of);
    // Without a drawing part (empty `drawing_rel`) the data model names none.
    let ext = if drawing_rel.is_empty() {
        String::new()
    } else {
        format!(
            r#"<dgm:extLst><a:ext uri="http://schemas.microsoft.com/office/drawing/2008/diagram"><dsp:dataModelExt xmlns:dsp="{DSP}" relId="{drawing_rel}" minVer="http://schemas.openxmlformats.org/drawingml/2006/diagram"/></a:ext></dgm:extLst>"#
        )
    };
    // The relationship namespace is declared only when a picture needs it.
    let r = if pts.contains(" r:embed=") {
        format!(r#" xmlns:r="{R}""#)
    } else {
        String::new()
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<dgm:dataModel xmlns:dgm="{DGM}" xmlns:a="{A}"{r}><dgm:ptLst>{pts}</dgm:ptLst><dgm:cxnLst>{cxns}</dgm:cxnLst><dgm:bg/><dgm:whole/>{ext}</dgm:dataModel>"#
    )
}

/// The layout definition part of a BlueOffice layout (§21.4.2.15 layoutDef): its id, its category
/// and `body`, the layout as it is drawn ([`diagram_defs::root_node`]).
fn layout_def_xml(layout: Layout, body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<dgm:layoutDef xmlns:dgm="{DGM}" xmlns:a="{A}" xmlns:r="{R}" uniqueId="{}"><dgm:title val="BlueOffice {}"/><dgm:catLst><dgm:cat type="{}" pri="1000"/></dgm:catLst>{body}</dgm:layoutDef>"#,
        layout_id(layout),
        layout.name(),
        layout.category().name()
    )
}

/// All parts of a new SmartArt for a `w` × `h` EMU frame.
#[must_use]
pub fn build_parts(
    nodes: &[DiagramNode],
    layout: Layout,
    look: Look,
    size: (i64, i64),
    drawing_rel: &str,
) -> DiagramParts {
    build_parts_with(nodes, layout, &look.into(), size, drawing_rel)
}

/// [`build_parts`] with the diagram's own definitions and picture sizes: a look of
/// [`Palette::File`] / [`Fill::File`] keeps the definition part as read and draws with it.
#[must_use]
pub fn build_parts_with(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'_>,
    (w, h): (i64, i64),
    drawing_rel: &str,
) -> DiagramParts {
    let ((qs, keep_style), (cs, keep_colors)) = def_ids(styling);
    let drawn = diagram_defs::defined(lay(nodes, layout, styling, w, h).drawn);
    // The names of the style labels: those of the definitions of another producer that are kept,
    // else one for each look.
    let standard = keep_style || keep_colors;
    let labels = diagram_defs::labels(&drawn, standard);
    let ruled = if standard {
        &diagram_rules::STANDARD
    } else {
        &diagram_rules::OWN
    };
    // Looks of the shapes there are once the items change.
    let look = styling.look;
    let tones = PALETTE.map(|c| srgb(look.palette.color(c)));
    let frames = look.fill == Fill::Outline || look.palette.lines();
    let (mut more, mut more_labels) = diagram_defs::ruled(&drawn, &labels, ruled, &tones, frames);
    let variants = other_counts(nodes, layout, styling, (w, h), standard, &drawn, |d, l| {
        if !labels.contains(&l) && !more_labels.contains(&l) {
            more.push(d);
            more_labels.push(l);
        }
    });
    let kept = |keep: bool, xml: Option<&Vec<u8>>| keep.then(|| xml.cloned()).flatten();
    let d = styling.defs;
    DiagramParts {
        data: data_model(nodes, layout, styling, drawing_rel, &drawn).into_bytes(),
        layout: layout_def_xml(layout, &{
            let same = diagram_defs::placed(nodes, &drawn, &labels, (w, h));
            let (places, shapes) =
                diagram_rules::or_rules(layout, nodes, ruled, look.rtl, &variants, same);
            diagram_defs::root_node(&places, &shapes)
        })
        .into_bytes(),
        style: kept(keep_style, d.and_then(|d| d.style_xml.as_ref())).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<dgm:styleDef xmlns:dgm="{DGM}" xmlns:a="{A}" uniqueId="{}">{}{}</dgm:styleDef>"#,
                xml_text(&qs),
                diagram_defs::style_labels(&drawn, &labels),
                diagram_defs::style_labels(&more, &more_labels)
            )
            .into_bytes()
        }),
        colors: kept(keep_colors, d.and_then(|d| d.colors_xml.as_ref())).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<dgm:colorsDef xmlns:dgm="{DGM}" xmlns:a="{A}" uniqueId="{}">{}{}</dgm:colorsDef>"#,
                xml_text(&cs),
                diagram_defs::color_labels(&drawn, &labels),
                diagram_defs::color_labels(&more, &more_labels)
            )
            .into_bytes()
        }),
        drawing: drawing_xml_with(nodes, layout, styling, w, h).into_bytes(),
    }
}

/// The diagram as this module draws it with other numbers of items, for a layout without rules
/// ([`diagram_rules`]). `add` takes the shapes with their style labels.
fn other_counts(
    nodes: &[DiagramNode],
    layout: Layout,
    styling: &Styling<'_>,
    (w, h): (i64, i64),
    standard: bool,
    drawn: &[diagram_defs::Drawn],
    mut add: impl FnMut(diagram_defs::Drawn, String),
) -> Vec<diagram_rules::Variant> {
    if diagram_rules::has(layout) {
        return Vec::new();
    }
    let sets = diagram_rules::variants(nodes);
    // All together: shapes that look the same share a label, those of the diagram first.
    let mut all: Vec<diagram_defs::Drawn> = drawn.to_vec();
    let mut ends = Vec::with_capacity(sets.len());
    for (_, _, items) in &sets {
        all.extend(diagram_defs::defined(
            lay(items, layout, styling, w, h).drawn,
        ));
        ends.push(all.len());
    }
    let labels = diagram_defs::labels(&all, standard);
    // The sets come in pairs: without items below and with them.
    let parted = |k: usize| {
        let start = if k == 0 { drawn.len() } else { ends[k - 1] };
        start..ends[k]
    };
    let mut out = Vec::with_capacity(sets.len());
    for (k, (count, below, items)) in sets.iter().enumerate() {
        let twin = if *below { k - 1 } else { k + 1 };
        // Other places with items below only when those have shapes of their own.
        let own = parted(k).len() != parted(twin).len();
        if *below && !own {
            continue;
        }
        let range = parted(k);
        let (places, shapes) =
            diagram_defs::placed(items, &all[range.clone()], &labels[range], (w, h));
        // §21.4.2.19 layoutNode@name is unique in the whole definition.
        let set = if *below { 'b' } else { 'a' };
        let named = |xml: &str| xml.replace("ame=\"s", &format!("ame=\"{set}{count}s"));
        let (places, shapes) = (named(&places), named(&shapes));
        out.push(diagram_rules::Variant {
            count: *count,
            below: own.then_some(*below),
            places,
            shapes,
        });
    }
    for (d, l) in all.into_iter().zip(labels).skip(drawn.len()) {
        add(d, l);
    }
    out
}

/// Shapes of a diagram laid out from its data model part (`layout_xml`: the layout part, if any).
#[must_use]
pub fn synth(
    data_xml: &[u8],
    data_part: &str,
    layout_xml: Option<&[u8]>,
    w: i64,
    h: i64,
) -> Option<Vec<ShapeNode>> {
    synth_with(data_xml, data_part, layout_xml, None, None, w, h)
}

/// [`synth`] with the diagram's own definitions (`defs`, used when the data model names another
/// producer's quick style / colours) and its pictures resolved (`resolve`: the image part of a
/// relationship id of the data model part).
#[must_use]
pub fn synth_with(
    data_xml: &[u8],
    data_part: &str,
    layout_xml: Option<&[u8]>,
    defs: Option<&Defs>,
    resolve: Option<crate::diagram::Resolve<'_>>,
    w: i64,
    h: i64,
) -> Option<Vec<ShapeNode>> {
    let (nodes, lo) = parse_data_model(data_xml, data_part)?;
    if nodes.is_empty() {
        return None;
    }
    let styling = Styling {
        look: look_of(data_xml, data_part),
        defs,
        picture_size: None,
    };
    let xml = drawing_xml_with(&nodes, layout_of(lo.as_deref(), layout_xml), &styling, w, h);
    let shapes =
        crate::diagram::drawing_shapes_with(xml.as_bytes(), "/diagram-layout.xml", resolve)
            .unwrap_or_default();
    (!shapes.is_empty()).then_some(shapes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use bo_model::slide::Geometry;

    /// A data model (ECMA-376 Part 1, §21.4.3) with a document point (layout id `lo`) and nodes given as
    /// (text, parent index or `None` for top level).
    pub(crate) fn data_model(lo: &str, nodes: &[(&str, Option<usize>)]) -> String {
        let mut pts = format!(
            r#"<dgm:pt modelId="{{D}}" type="doc"><dgm:prSet loTypeId="{lo}"/><dgm:spPr/><dgm:t><a:bodyPr/><a:p/></dgm:t></dgm:pt>"#
        );
        let mut cxns = String::new();
        let mut ord = std::collections::HashMap::new();
        for (i, (t, parent)) in nodes.iter().enumerate() {
            let _ = write!(
                pts,
                r#"<dgm:pt modelId="{{N{i}}}"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="vi-VN"/><a:t>{t}</a:t></a:r></a:p></dgm:t></dgm:pt>"#
            );
            // Transitions and presentation points are not content.
            let _ = write!(
                pts,
                r#"<dgm:pt modelId="{{P{i}}}" type="pres"><dgm:prSet/></dgm:pt>"#
            );
            let src = parent.map_or("D".to_owned(), |p| format!("N{p}"));
            let o = ord.entry(src.clone()).or_insert(0u32);
            let _ = write!(
                cxns,
                r#"<dgm:cxn modelId="{{C{i}}}" srcId="{{{src}}}" destId="{{N{i}}}" srcOrd="{o}" destOrd="0"/><dgm:cxn modelId="{{Q{i}}}" type="presOf" srcId="{{N{i}}}" destId="{{P{i}}}" srcOrd="0" destOrd="0"/>"#
            );
            *o += 1;
        }
        format!(
            r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst>{pts}</dgm:ptLst><dgm:cxnLst>{cxns}</dgm:cxnLst><dgm:bg/><dgm:whole/></dgm:dataModel>"#
        )
    }

    /// (preset, x, y, w, h, text) of every shape.
    fn boxes(shapes: &[ShapeNode]) -> Vec<(String, i64, i64, i64, i64, String)> {
        shapes
            .iter()
            .filter_map(|s| match s {
                ShapeNode::Shape(s) => {
                    let x = s.props.xfrm.as_ref()?;
                    let (off, ext) = (x.off?, x.ext?);
                    let prst = match &s.props.geometry {
                        Some(Geometry::Preset { name, .. }) => name.clone(),
                        _ => String::new(),
                    };
                    let text = s
                        .text
                        .as_ref()
                        .map(bo_model::slide::TextBody::text)
                        .unwrap_or_default();
                    Some((prst, off.0, off.1, ext.0, ext.1, text.trim().to_owned()))
                }
                _ => None,
            })
            .collect()
    }

    const W: i64 = 6_000_000;
    const H: i64 = 3_000_000;

    // source: ECMA-376 Part 1 §21.4.3 data model; layout rules of this module.
    #[test]
    fn reads_the_tree_in_order() {
        let x = data_model(
            "urn:x/layout/orgChart1",
            &[
                ("Giám đốc", None),
                ("Phó A", Some(0)),
                ("Phó B", Some(0)),
                ("Tổ 1", Some(1)),
            ],
        );
        let (nodes, lo) = parse_data_model(x.as_bytes(), "/d.xml").unwrap();
        assert_eq!(lo.as_deref(), Some("urn:x/layout/orgChart1"));
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].text, ["Giám đốc"]);
        let kids: Vec<_> = nodes[0]
            .children
            .iter()
            .map(|c| c.text[0].as_str())
            .collect();
        assert_eq!(kids, ["Phó A", "Phó B"]);
        assert_eq!(nodes[0].children[0].children[0].text, ["Tổ 1"]);
        // A data model with only the document point (the drawing part holds everything) has no nodes.
        let empty = data_model("urn:x/layout/default", &[]);
        assert_eq!(
            parse_data_model(empty.as_bytes(), "/d.xml").unwrap().0,
            Vec::new()
        );
        assert!(parse_data_model(b"<p:sld/>", "/d.xml").is_none());
    }

    #[test]
    fn categories_from_layout_part_or_id() {
        let layout = br#"<dgm:layoutDef xmlns:dgm="d" uniqueId="urn:x/custom"><dgm:catLst><dgm:cat type="cycle" pri="1000"/></dgm:catLst></dgm:layoutDef>"#;
        assert_eq!(
            category(Some("urn:x/layout/process1"), Some(layout)),
            Category::Cycle
        );
        assert_eq!(
            category(Some("urn:x/layout/process1"), None),
            Category::Process
        );
        assert_eq!(
            category(Some("urn:x/layout/hierarchy2"), None),
            Category::Hierarchy
        );
        assert_eq!(
            category(Some("urn:x/layout/basicPyramid1"), None),
            Category::Pyramid
        );
        assert_eq!(
            category(Some("urn:x/layout/venn1"), None),
            Category::Relationship
        );
        assert_eq!(
            category(Some("urn:x/layout/matrix1"), None),
            Category::Matrix
        );
        assert_eq!(category(Some("urn:x/layout/default"), None), Category::List);
        assert_eq!(category(None, None), Category::List);
    }

    #[test]
    fn process_is_a_row_of_steps_with_arrows() {
        let x = data_model(
            "urn:x/layout/process1",
            &[("Bước 1", None), ("Bước 2", None), ("Bước 3", None)],
        );
        let b = boxes(&synth(x.as_bytes(), "/d.xml", None, W, H).unwrap());
        let steps: Vec<_> = b.iter().filter(|s| s.0 == "roundRect").collect();
        let arrows: Vec<_> = b.iter().filter(|s| s.0 == "rightArrow").collect();
        assert_eq!(steps.len(), 3);
        assert_eq!(arrows.len(), 2);
        assert_eq!(
            steps.iter().map(|s| s.5.as_str()).collect::<Vec<_>>(),
            ["Bước 1", "Bước 2", "Bước 3"]
        );
        // Left to right, same row, inside the frame; each arrow between its two steps.
        assert!(steps
            .windows(2)
            .all(|p| p[0].1 + p[0].3 < p[1].1 && p[0].2 == p[1].2));
        assert!(steps
            .iter()
            .all(|s| s.1 >= 0 && s.1 + s.3 <= W && s.2 >= 0 && s.2 + s.4 <= H));
        for (i, a) in arrows.iter().enumerate() {
            assert!(a.1 > steps[i].1 + steps[i].3 - 1 && a.1 + a.3 < steps[i + 1].1);
        }
    }

    #[test]
    fn cycle_puts_nodes_on_a_ring() {
        let x = data_model(
            "urn:x/layout/cycle2",
            &[("A", None), ("B", None), ("C", None), ("D", None)],
        );
        let b = boxes(&synth(x.as_bytes(), "/d.xml", None, W, H).unwrap());
        let nodes: Vec<_> = b.iter().filter(|s| s.0 == "ellipse").collect();
        assert_eq!(nodes.len(), 4);
        assert_eq!(b.iter().filter(|s| s.0 == "rightArrow").count(), 4);
        let centre = |s: &(String, i64, i64, i64, i64, String)| (s.1 + s.3 / 2, s.2 + s.4 / 2);
        let dist: Vec<f64> = nodes
            .iter()
            .map(|s| {
                let (x, y) = centre(s);
                (((x - W / 2) as f64).powi(2) + ((y - H / 2) as f64).powi(2)).sqrt()
            })
            .collect();
        // Same distance from the centre; the first at the top.
        assert!(dist.iter().all(|d| (d - dist[0]).abs() < 2.0), "{dist:?}");
        assert!(centre(nodes[0]).1 < centre(nodes[2]).1);
        assert!((centre(nodes[0]).0 - W / 2).abs() < 2);
    }

    #[test]
    fn hierarchy_centres_parents_over_children() {
        let x = data_model(
            "urn:x/layout/orgChart1",
            &[
                ("CEO", None),
                ("A", Some(0)),
                ("B", Some(0)),
                ("A1", Some(1)),
                ("A2", Some(1)),
            ],
        );
        let b = boxes(&synth(x.as_bytes(), "/d.xml", None, W, H).unwrap());
        let at = |t: &str| b.iter().find(|s| s.5 == t).unwrap().clone();
        let cx = |s: &(String, i64, i64, i64, i64, String)| s.1 + s.3 / 2;
        let (ceo, a, bb, a1, a2) = (at("CEO"), at("A"), at("B"), at("A1"), at("A2"));
        // Levels go down; a parent sits over the middle of its children.
        assert!(ceo.2 < a.2 && a.2 == bb.2 && a.2 < a1.2 && a1.2 == a2.2);
        assert!((cx(&a) - i64::midpoint(cx(&a1), cx(&a2))).abs() <= 1);
        assert!((cx(&ceo) - i64::midpoint(cx(&a), cx(&bb))).abs() <= W / 6);
        // Connectors: lines exist between the levels.
        assert!(b.iter().filter(|s| s.0 == "line").count() >= 6);
    }

    #[test]
    fn matrix_pyramid_relationship_and_list() {
        let four = [("Q1", None), ("Q2", None), ("Q3", None), ("Q4", None)];
        let m = boxes(
            &synth(
                data_model("urn:x/layout/matrix3", &four).as_bytes(),
                "/d.xml",
                None,
                W,
                H,
            )
            .unwrap(),
        );
        assert_eq!(m.len(), 4);
        // 2 × 2: two distinct x and two distinct y positions.
        let mut xs: Vec<i64> = m.iter().map(|s| s.1).collect();
        xs.dedup();
        xs.sort_unstable();
        xs.dedup();
        assert_eq!(xs.len(), 2);
        let p = boxes(
            &synth(
                data_model("urn:x/layout/pyramid1", &four[..3]).as_bytes(),
                "/d.xml",
                None,
                W,
                H,
            )
            .unwrap(),
        );
        assert_eq!(p[0].0, "triangle");
        assert!(p[0].3 < p[1].3 && p[1].3 < p[2].3 && p[0].2 < p[1].2);
        let v = boxes(
            &synth(
                data_model("urn:x/layout/venn1", &four[..3]).as_bytes(),
                "/d.xml",
                None,
                W,
                H,
            )
            .unwrap(),
        );
        assert!(v.iter().all(|s| s.0 == "ellipse"));
        // Overlapping: each circle starts before the previous one ends.
        assert!(v.windows(2).all(|q| q[1].1 < q[0].1 + q[0].3));
        let l = boxes(
            &synth(
                data_model("urn:x/layout/default", &[("Mục", None), ("Ý con", Some(0))]).as_bytes(),
                "/d.xml",
                None,
                W,
                H,
            )
            .unwrap(),
        );
        assert_eq!(l.len(), 1);
        assert!(
            l[0].5.contains("Mục") && l[0].5.contains("• Ý con"),
            "{:?}",
            l[0].5
        );
    }

    #[test]
    fn outline_round_trip_and_parts() {
        let lines: Vec<(String, usize)> = [
            ("A", 0),
            ("A1", 1),
            ("A2", 1),
            ("A2a", 2),
            ("B", 0),
            ("C", 3),
        ]
        .iter()
        .map(|(t, l)| ((*t).to_owned(), *l))
        .collect();
        let nodes = nodes_from_outline(&lines);
        // Top level: A and B (C becomes B's child).
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].children.len(), 2);
        assert_eq!(nodes[0].children[1].children[0].text, ["A2a"]);
        // "C" at level 3 after a level-0 line is clamped to level 1 (child of B).
        assert_eq!(nodes[1].children[0].text, ["C"]);
        let back = outline_of(&nodes);
        assert_eq!(back[5], ("C".to_owned(), 1));
        // Written parts read back as the same tree and category.
        let look = Look {
            palette: Palette::Green,
            fill: Fill::Outline,
            rtl: false,
        };
        let p = build_parts(&nodes, Layout::Cycle, look, (4_000_000, 3_000_000), "rId9");
        assert_eq!(look_of(&p.data, "/d.xml"), look);
        // Outline look: coloured 2 pt frames on white, coloured text.
        let d = String::from_utf8(p.drawing.clone()).unwrap();
        assert!(
            d.contains(r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="2E8B57"/>"#),
            "{d}"
        );
        let (read, lo) = parse_data_model(&p.data, "/d.xml").unwrap();
        assert_eq!(read, nodes);
        assert_eq!(category(lo.as_deref(), Some(&p.layout)), Category::Cycle);
        assert_eq!(
            crate::diagram::drawing_rel_id(&p.data, "/d.xml").as_deref(),
            Some("rId9")
        );
        let shapes = crate::diagram::drawing_shapes(&p.drawing, "/x.xml").unwrap();
        assert_ne!(shapes.len(), 0);
        // ST_ModelId is an integer or a GUID ([MS-ODRAWXML] dsp:sp@modelId).
        let d = String::from_utf8(p.drawing.clone()).unwrap();
        assert!(
            d.contains(r#"modelId="{B1E50FF2-0000-4000-8000-000000000001}""#),
            "{d}"
        );
        for c in [
            "list",
            "process",
            "cycle",
            "hierarchy",
            "matrix",
            "pyramid",
            "relationship",
            "picture",
        ] {
            assert_eq!(Category::parse(c).unwrap().name(), c);
            // The first layout of a category has the category's name.
            assert_eq!(Layout::from(Category::parse(c).unwrap()).name(), c);
        }
    }

    fn tree(spec: &[(&str, usize)]) -> Vec<DiagramNode> {
        let lines: Vec<(String, usize)> = spec.iter().map(|(t, l)| ((*t).to_owned(), *l)).collect();
        nodes_from_outline(&lines)
    }

    fn laid(layout: Layout, spec: &[(&str, usize)]) -> Vec<(String, i64, i64, i64, i64, String)> {
        boxes(&layout_shapes(&tree(spec), layout, Look::default(), W, H))
    }

    // source: this module's layout rules (BlueOffice's own library); §21.4.2.3 cat for the names.
    #[test]
    fn every_layout_of_the_library_shows_every_item_inside_the_frame() {
        let spec = [
            ("Một", 0),
            ("Một a", 1),
            ("Hai", 0),
            ("Ba", 0),
            ("Ba a", 1),
            ("Bốn", 0),
            ("Năm", 0),
        ];
        let mut names = std::collections::HashSet::new();
        for layout in Layout::ALL {
            assert!(names.insert(layout.name()), "{layout:?}");
            assert_eq!(Layout::parse(layout.name()), Some(layout));
            for n in 1..=spec.len() {
                let b = laid(layout, &spec[..n]);
                assert_ne!(b.len(), 0, "{layout:?} {n}");
                for (t, _) in &spec[..n] {
                    assert!(b.iter().any(|s| s.5.contains(t)), "{layout:?} {n}: {t}");
                }
                for s in &b {
                    assert!(
                        s.1 >= 0 && s.2 >= 0 && s.1 + s.3 <= W && s.2 + s.4 <= H,
                        "{layout:?} {n}: {s:?}"
                    );
                }
            }
            // Written and read back: the same layout, its category in the layout part.
            let p = build_parts(&tree(&spec), layout, Look::default(), (W, H), "rId5");
            let (read, lo) = parse_data_model(&p.data, "/d.xml").unwrap();
            assert_eq!(read, tree(&spec));
            assert_eq!(layout_of(lo.as_deref(), Some(&p.layout)), layout);
            assert_eq!(layout_of(lo.as_deref(), None), layout);
            assert_eq!(category(None, Some(&p.layout)), layout.category());
        }
        // Another producer's layout: the first layout of its category.
        assert_eq!(
            layout_of(Some("urn:x/layout/chevron2"), None),
            Layout::Process
        );
        let pic = br#"<dgm:layoutDef xmlns:dgm="d" uniqueId="urn:x/custom"><dgm:catLst><dgm:cat type="picture" pri="1000"/></dgm:catLst></dgm:layoutDef>"#;
        assert_eq!(layout_of(Some("urn:x/custom"), Some(pic)), Layout::Picture);
    }

    #[test]
    fn list_and_process_variants() {
        // Vertical list: one row per item, sub-items in a box right of the title.
        let b = laid(
            Layout::ListVertical,
            &[("A", 0), ("a1", 1), ("a2", 1), ("B", 0)],
        );
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].5.as_str(), b[2].5.as_str()), ("A", "B"));
        assert!(b[1].5.contains("• a1") && b[1].5.contains("• a2"));
        assert!(b[1].1 > b[0].1 + b[0].3 - 1 && b[1].2 == b[0].2);
        assert!(b[2].2 >= b[0].2 + b[0].4 && b[2].3 == W);
        // Chevrons: a flat-backed first step, each next one starting inside the one before.
        let c = laid(Layout::ProcessChevron, &[("1", 0), ("2", 0), ("3", 0)]);
        assert_eq!(
            c.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
            ["homePlate", "chevron", "chevron"]
        );
        assert!(c
            .windows(2)
            .all(|p| p[1].1 > p[0].1 && p[1].1 < p[0].1 + p[0].3));
        assert!(W - (c[2].1 + c[2].3) < 10);
        // Vertical process: steps downwards with a down arrow between two steps.
        let v = laid(Layout::ProcessVertical, &[("1", 0), ("2", 0), ("3", 0)]);
        let steps: Vec<_> = v.iter().filter(|s| s.0 == "roundRect").collect();
        let arrows: Vec<_> = v.iter().filter(|s| s.0 == "downArrow").collect();
        assert_eq!((steps.len(), arrows.len()), (3, 2));
        for (i, a) in arrows.iter().enumerate() {
            assert!(a.2 >= steps[i].2 + steps[i].4 && a.2 + a.4 <= steps[i + 1].2);
        }
    }

    #[test]
    fn radial_cycle_and_centred_matrix_put_the_first_item_in_the_middle() {
        let centre = |s: &(String, i64, i64, i64, i64, String)| (s.1 + s.3 / 2, s.2 + s.4 / 2);
        let b = laid(
            Layout::CycleRadial,
            &[("Tâm", 0), ("A", 0), ("B", 0), ("C", 0), ("D", 0)],
        );
        let at = |t: &str| b.iter().find(|s| s.5 == t).unwrap();
        let (mx, my) = centre(at("Tâm"));
        assert!((mx - W / 2).abs() <= 1 && (my - H / 2).abs() <= 1);
        // The others at one distance from the middle, the first of them straight above it.
        let dist: Vec<f64> = ["A", "B", "C", "D"]
            .iter()
            .map(|t| {
                let (x, y) = centre(at(t));
                (((x - W / 2) as f64).powi(2) + ((y - H / 2) as f64).powi(2)).sqrt()
            })
            .collect();
        assert!(dist.iter().all(|d| (d - dist[0]).abs() < 2.0), "{dist:?}");
        assert!((centre(at("A")).0 - W / 2).abs() <= 1 && centre(at("A")).1 < my);
        // No circle of the ring reaches the middle one: radii sum below the distance.
        assert!(dist[0] > (at("Tâm").3 / 2 + at("A").3 / 2) as f64);
        // One spoke per outer item.
        assert_eq!(b.iter().filter(|s| s.0 == "rect").count(), 4);
        let m = laid(
            Layout::MatrixCentered,
            &[("Tâm", 0), ("Q1", 0), ("Q2", 0), ("Q3", 0), ("Q4", 0)],
        );
        // Drawn last (on top), in the middle; the four others in a 2 × 2 grid.
        assert_eq!(m.last().unwrap().5, "Tâm");
        assert_eq!(centre(m.last().unwrap()), (W / 2, H / 2));
        let mut xs: Vec<i64> = m[..4].iter().map(|s| s.1).collect();
        xs.sort_unstable();
        xs.dedup();
        assert_eq!(xs.len(), 2);
    }

    #[test]
    fn horizontal_hierarchy_is_the_tree_turned() {
        let spec = [("CEO", 0), ("A", 1), ("A1", 2), ("A2", 2), ("B", 1)];
        let down = laid(Layout::Hierarchy, &spec);
        let across = laid(Layout::HierarchyHorizontal, &spec);
        assert_eq!(down.len(), across.len());
        let at = |t: &str| across.iter().find(|s| s.5 == t).unwrap().clone();
        let cy = |s: &(String, i64, i64, i64, i64, String)| s.2 + s.4 / 2;
        let (ceo, a, b, a1, a2) = (at("CEO"), at("A"), at("B"), at("A1"), at("A2"));
        // Levels go right; a parent is level with the middle of its children.
        assert!(ceo.1 < a.1 && a.1 == b.1 && a.1 < a1.1 && a1.1 == a2.1);
        assert!((cy(&a) - i64::midpoint(cy(&a1), cy(&a2))).abs() <= 1);
        assert!(cy(&a1) < cy(&a2) && cy(&a) < cy(&b));
    }

    #[test]
    fn inverted_pyramid_target_and_pictures() {
        let three = [("Rộng", 0), ("Vừa", 0), ("Hẹp", 0)];
        let p = laid(Layout::PyramidInverted, &three);
        // A turned shape and an upright text box per level, narrowing downwards to a triangle.
        let levels: Vec<_> = p.iter().filter(|s| s.0 != "rect").collect();
        assert_eq!(
            levels.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
            ["trapezoid", "trapezoid", "triangle"]
        );
        assert!(levels
            .windows(2)
            .all(|q| q[0].3 > q[1].3 && q[0].2 < q[1].2));
        assert_eq!(levels[0].3, W);
        let texts: Vec<_> = p.iter().filter(|s| s.0 == "rect").collect();
        assert_eq!(
            texts.iter().map(|s| s.5.as_str()).collect::<Vec<_>>(),
            ["Rộng", "Vừa", "Hẹp"]
        );
        for (t, l) in texts.iter().zip(&levels) {
            assert_eq!((t.1, t.2, t.3, t.4), (l.1, l.2, l.3, l.4));
        }
        let xml = drawing_xml(
            &tree(&three),
            Layout::PyramidInverted,
            Look::default(),
            W,
            H,
        );
        assert_eq!(xml.matches(r#"<a:xfrm rot="10800000">"#).count(), 3);
        assert_eq!(xml.matches("<a:ln><a:noFill/></a:ln>").count(), 3);
        // Target: concentric rings, the largest drawn first; one label per ring to the right.
        let t = laid(Layout::RelationshipTarget, &three);
        let rings: Vec<_> = t.iter().filter(|s| s.0 == "ellipse").collect();
        assert_eq!(rings.len(), 3);
        assert!(rings.windows(2).all(|q| q[0].3 > q[1].3));
        let c = |s: &(String, i64, i64, i64, i64, String)| (s.1 + s.3 / 2, s.2 + s.4 / 2);
        assert!(rings
            .iter()
            .all(|s| (c(s).0 - c(rings[0]).0).abs() <= 1 && (c(s).1 - c(rings[0]).1).abs() <= 1));
        let labels: Vec<_> = t.iter().filter(|s| !s.5.is_empty()).collect();
        assert_eq!(labels.len(), 3);
        assert!(labels.iter().all(|l| l.1 >= rings[0].1 + rings[0].3));
        // The label of the first item (the innermost ring) is the lowest.
        assert!(labels[0].2 > labels[1].2 && labels[1].2 > labels[2].2);
        // Pictures: a frame above each caption; the strip has the frame left of the caption.
        let two = [("Ảnh 1", 0), ("Ảnh 2", 0)];
        let cards = laid(Layout::Picture, &two);
        let frames: Vec<_> = cards.iter().filter(|s| s.0 == "rect").collect();
        let caps: Vec<_> = cards.iter().filter(|s| s.0 == "roundRect").collect();
        assert_eq!((frames.len(), caps.len()), (2, 2));
        for (f, cap) in frames.iter().zip(&caps) {
            assert!(f.1 == cap.1 && f.3 == cap.3 && f.2 + f.4 <= cap.2);
        }
        let strip = laid(Layout::PictureStrip, &two);
        let frames: Vec<_> = strip
            .iter()
            .filter(|s| s.0 == "ellipse" && s.3 > W / 20)
            .collect();
        let caps: Vec<_> = strip.iter().filter(|s| s.0 == "roundRect").collect();
        assert_eq!((frames.len(), caps.len()), (2, 2));
        for (f, cap) in frames.iter().zip(&caps) {
            assert!(f.1 + f.3 <= cap.1 && f.2 >= cap.2 && f.2 + f.4 <= cap.2 + cap.4);
        }
        // The frame follows the palette: its outline is the node's colour.
        let green = Look {
            palette: Palette::Green,
            fill: Fill::Solid,
            rtl: false,
        };
        let xml = drawing_xml(&tree(&two), Layout::Picture, green, W, H);
        assert_eq!(
            xml.matches(r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="2E8B57"/>"#)
                .count(),
            2
        );
    }

    // source: ECMA-376 Part 1, §20.1.8.14 blipFill / §20.1.8.13 blip in a point's `dgm:spPr` and in the
    // drawing part's shape; §20.1.8.55 srcRect (crop computed here: cover the frame).
    #[test]
    fn node_pictures_are_written_read_and_drawn() {
        let mut nodes = tree(&[("Ảnh 1", 0), ("Ảnh 2", 0), ("Ảnh 3", 0)]);
        set_outline_pictures(
            &mut nodes,
            &[Some("rIdImg1".into()), None, Some("rIdImg2".into())],
        );
        assert_eq!(
            outline_pictures(&nodes),
            vec![Some("rIdImg1".to_owned()), None, Some("rIdImg2".to_owned())]
        );
        // A 400 × 100 picture in a square frame: 3/8 cut from the left and the right.
        let size = |rid: &str| (rid == "rIdImg1").then_some((400u32, 100u32));
        let styling = Styling {
            look: Look::default(),
            defs: None,
            picture_size: Some(&size),
        };
        let p = build_parts_with(&nodes, Layout::PictureStrip, &styling, (W, H), "rId5");
        let data = String::from_utf8(p.data.clone()).unwrap();
        assert!(data.contains(
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#
        ));
        assert_eq!(
            data.matches(r#"<dgm:spPr><a:blipFill><a:blip r:embed="rIdImg"#)
                .count(),
            4,
            "each in the presentation points of its node and of its frame"
        );
        let (read, _) = parse_data_model(&p.data, "/d.xml").unwrap();
        assert_eq!(read, nodes);
        let drawing = String::from_utf8(p.drawing.clone()).unwrap();
        assert!(
            drawing.contains(r#"<a:blipFill><a:blip r:embed="rIdImg1"/><a:srcRect l="37500" r="37500"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#),
            "{drawing}"
        );
        // Unknown size: stretched.
        assert!(drawing.contains(r#"<a:blip r:embed="rIdImg2"/><a:stretch>"#));
        // The frame with a picture has no placeholder mark; the one without keeps both marks.
        assert_eq!(drawing.matches(r#"prst="triangle""#).count(), 1);
        // Read as shapes: the picture fill names the image part the relationship resolves to.
        let resolve = |rid: &str| Some(format!("/ppt/media/{rid}.png"));
        let shapes =
            crate::diagram::drawing_shapes_with(&p.drawing, "/x.xml", Some(&resolve)).unwrap();
        let fills: Vec<String> = shapes
            .iter()
            .filter_map(|s| match s {
                ShapeNode::Shape(s) => match &s.props.fill {
                    Some(bo_model::slide::Fill::Picture(b)) => b.embed.clone(),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(fills, ["/ppt/media/rIdImg1.png", "/ppt/media/rIdImg2.png"]);
        // Diagrams without pictures are written as before (no relationship namespace).
        let plain = build_parts(
            &tree(&[("A", 0)]),
            Layout::Picture,
            Look::default(),
            (W, H),
            "rId5",
        );
        assert!(!String::from_utf8(plain.data).unwrap().contains("xmlns:r="));
        assert!(!String::from_utf8(plain.drawing)
            .unwrap()
            .contains("xmlns:r="));
        // The relationships part both diagram parts share.
        let rels = crate::diagram::image_rels_xml(
            "/ppt/diagrams/data1.xml",
            &[("rIdImg1".into(), "/ppt/media/image3.png".into())],
        );
        assert!(String::from_utf8(rels.clone())
            .unwrap()
            .contains(r#"Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image3.png""#));
        assert_eq!(
            crate::diagram::image_rels(&rels, "/ppt/diagrams/data1.xml"),
            vec![("rIdImg1".to_owned(), "/ppt/media/image3.png".to_owned())]
        );
    }

    const COLORS: &str = r#"<dgm:colorsDef xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" uniqueId="urn:example/colors/test1"><dgm:styleLbl name="node1"><dgm:fillClrLst meth="repeat"><a:schemeClr val="accent2"/><a:schemeClr val="accent3"/></dgm:fillClrLst><dgm:linClrLst meth="repeat"><a:schemeClr val="lt1"/></dgm:linClrLst><dgm:txFillClrLst><a:srgbClr val="112233"/></dgm:txFillClrLst></dgm:styleLbl><dgm:styleLbl name="sibTrans2D1"><dgm:fillClrLst meth="span"><a:srgbClr val="000000"/><a:srgbClr val="FF8040"/></dgm:fillClrLst></dgm:styleLbl><dgm:styleLbl name="node2"><dgm:fillClrLst meth="cycle"><a:schemeClr val="accent1"><a:alpha val="90000"/></a:schemeClr><a:schemeClr val="accent1"><a:alpha val="50000"/></a:schemeClr></dgm:fillClrLst></dgm:styleLbl></dgm:colorsDef>"#;
    const STYLES: &str = r#"<dgm:styleDef xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" uniqueId="urn:example/quickstyle/test1"><dgm:styleLbl name="node1"><dgm:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></dgm:scene3d><dgm:sp3d/><dgm:txPr/><dgm:style><a:lnRef idx="2"><a:scrgbClr r="0" g="0" b="0"/></a:lnRef><a:fillRef idx="1"><a:scrgbClr r="0" g="0" b="0"/></a:fillRef><a:effectRef idx="0"><a:scrgbClr r="0" g="0" b="0"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></dgm:style></dgm:styleLbl><dgm:styleLbl name="broken"><dgm:style><a:lnRef idx="1"/></dgm:style></dgm:styleLbl></dgm:styleDef>"#;

    // source: ECMA-376 Part 1, §21.4 colorsDef / styleDef (styleLbl, fillClrLst / linClrLst /
    // txFillClrLst with `meth`, dgm:style with the four references of §20.1.4.2 shape styles). The
    // expected colours are the list entries themselves (repeat) or their linear blend computed by
    // hand below (span, cycle).
    #[test]
    fn the_files_own_colours_and_styles_are_used() {
        let defs = Defs::parse(Some(STYLES.as_bytes()), Some(COLORS.as_bytes()));
        assert!(defs.has_colors() && defs.has_styles());
        let look = Look {
            palette: Palette::File,
            fill: Fill::File,
            rtl: false,
        };
        let styling = Styling {
            look,
            defs: Some(&defs),
            picture_size: None,
        };
        let nodes = tree(&[("A", 0), ("B", 0), ("C", 0)]);
        let d = drawing_xml_with(&nodes, Layout::Process, &styling, W, H);
        // repeat: accent2, accent3, accent2 — no BlueOffice palette colour left on the nodes.
        assert_eq!(d.matches(r#"<a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:ln><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln>"#).count(), 2);
        assert_eq!(
            d.matches(r#"<a:solidFill><a:schemeClr val="accent3"/></a:solidFill><a:ln>"#)
                .count(),
            1
        );
        assert!(!d.contains("1F6FB2") && !d.contains("2E8B57"));
        // The style references of the label follow each node's shape properties; text in the list colour.
        assert_eq!(d.matches(r#"</dsp:spPr><dsp:style><a:lnRef idx="2"><a:scrgbClr r="0" g="0" b="0"/></a:lnRef><a:fillRef idx="1">"#).count(), 3);
        assert_eq!(
            d.matches(r#"<a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:rPr>"#)
                .count(),
            3
        );
        // span over the two arrows: the first colour, then the last.
        assert!(d.contains(r#"prst="rightArrow"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="000000"/></a:solidFill>"#), "{d}");
        assert!(d.contains(r#"prst="rightArrow"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF8040"/></a:solidFill>"#));
        // Written parts: the definitions as read, their ids on the document point; read back as "file".
        let p = build_parts_with(&nodes, Layout::Process, &styling, (W, H), "rId5");
        assert_eq!(p.colors, COLORS.as_bytes());
        assert_eq!(p.style, STYLES.as_bytes());
        let data = String::from_utf8(p.data.clone()).unwrap();
        assert!(data.contains(
            r#"qsTypeId="urn:example/quickstyle/test1" csTypeId="urn:example/colors/test1""#
        ));
        assert_eq!(look_of(&p.data, "/d.xml"), look);
        // A BlueOffice palette chosen afterwards replaces the colours part, the style stays the file's.
        let blue = Styling {
            look: Look {
                palette: Palette::Blue,
                fill: Fill::File,
                rtl: false,
            },
            ..styling
        };
        let p = build_parts_with(&nodes, Layout::Process, &blue, (W, H), "rId5");
        assert!(String::from_utf8(p.colors.clone())
            .unwrap()
            .contains("urn:bluestar.vn/blueoffice/colors/blue"));
        assert_eq!(p.style, STYLES.as_bytes());
        assert!(String::from_utf8(p.drawing)
            .unwrap()
            .contains(r#"<a:srgbClr val="1F6FB2"/>"#));
        // Missing parts: the default palette, BlueOffice's ids.
        let none = Defs::parse(None, Some(b"<nope/>"));
        assert!(!none.has_colors() && !none.has_styles());
        let fallback = Styling {
            look,
            defs: Some(&none),
            picture_size: None,
        };
        let p = build_parts_with(&nodes, Layout::Process, &fallback, (W, H), "rId5");
        assert_eq!(
            p.drawing,
            build_parts(&nodes, Layout::Process, Look::default(), (W, H), "rId5").drawing
        );
        assert_eq!(look_of(&p.data, "/d.xml"), Look::default());
    }

    #[test]
    fn colour_lists_span_cycle_and_repeat() {
        let defs = Defs::parse(None, Some(COLORS.as_bytes()));
        let arrows = &defs.color_label("sibTrans2D1").unwrap().fill;
        // span, 5 shapes, black → FF8040: shape 1 is a quarter of the way (0x40, 0x20, 0x10).
        assert_eq!(arrows.pick(0, 5).unwrap(), r#"<a:srgbClr val="000000"/>"#);
        assert_eq!(arrows.pick(1, 5).unwrap(), r#"<a:srgbClr val="402010"/>"#);
        assert_eq!(arrows.pick(4, 5).unwrap(), r#"<a:srgbClr val="FF8040"/>"#);
        // One shape: the first colour.
        assert_eq!(arrows.pick(0, 1).unwrap(), r#"<a:srgbClr val="000000"/>"#);
        // cycle, 4 shapes, alpha 90 % → 50 % → back: 90, 70, 50, 70 %.
        let level = &defs.color_label("node2").unwrap().fill;
        let alpha = |i| {
            let x = level.pick(i, 4).unwrap();
            assert!(
                x.starts_with(r#"<a:schemeClr val="accent1"><a:alpha val=""#),
                "{x}"
            );
            x[41..46].to_owned()
        };
        assert_eq!(
            [alpha(0), alpha(1), alpha(2), alpha(3)],
            ["90000", "70000", "50000", "70000"]
        );
        // repeat.
        let node = &defs.color_label("node1").unwrap().fill;
        assert_eq!(node.pick(2, 9).unwrap(), r#"<a:schemeClr val="accent2"/>"#);
        assert_eq!(node.pick(3, 9).unwrap(), r#"<a:schemeClr val="accent3"/>"#);
        // Labels the definition lacks: node labels fall back to node1, others to nothing.
        assert_eq!(defs.color_label("node0").unwrap().name, "node1");
        assert!(defs.color_label("parChTrans1D2").is_none());
        // Scheme colours that differ cannot be blended without the theme: the nearer one.
        let (a, b) = (XmlElement::new("a:schemeClr"), XmlElement::new("a:srgbClr"));
        assert_eq!(blend(&a, &b, 0.4).name, "a:schemeClr");
        assert_eq!(blend(&a, &b, 0.6).name, "a:srgbClr");
    }

    #[test]
    fn node_boxes_name_the_node_of_each_shape() {
        // Process: one box per top-level node (sub-items are lines of its text); arrows belong to none.
        let nodes = tree(&[("A", 0), ("a1", 1), ("B", 0), ("C", 0)]);
        let b = node_boxes(&nodes, Layout::Process, W, H);
        assert_eq!(b.iter().map(|x| x.node).collect::<Vec<_>>(), [0, 2, 3]);
        assert!(b.iter().all(|x| x.text));
        // Tree: every node its own box, in reading order.
        let t = node_boxes(&nodes, Layout::Hierarchy, W, H);
        assert_eq!(t.iter().map(|x| x.node).collect::<Vec<_>>(), [0, 1, 2, 3]);
        // Picture cards: the frame and the caption of a node.
        let p = node_boxes(&nodes[1..], Layout::Picture, W, H);
        assert_eq!(
            p.iter().map(|x| (x.node, x.text)).collect::<Vec<_>>(),
            [(0, false), (0, true), (1, false), (1, true)]
        );
    }

    // source: ECMA-376 Part 1, §21.4 diagrams — ST_PtType `asst` (an assistant point) and the
    // organisation chart convention for assistants (black-box: Office places an assistant beside
    // the line down from its parent, below the parent and above the parent's other children).
    #[test]
    fn assistants_round_trip_and_sit_beside_the_line_from_their_parent() {
        let mut nodes = tree(&[
            ("Giám đốc", 0),
            ("Thư ký", 1),
            ("Kế toán", 1),
            ("Kỹ thuật", 1),
        ]);
        set_outline_assistants(&mut nodes, &[true, true, false, false]);
        // A top-level node is never an assistant.
        assert!(!nodes[0].assistant);
        assert_eq!(outline_assistants(&nodes), [false, true, false, false]);
        let xml = data_model_xml(&nodes, Layout::Hierarchy, Look::default(), "");
        assert_eq!(xml.matches(r#"type="asst""#).count(), 1);
        let (back, _) = parse_data_model(xml.as_bytes(), "/d.xml").unwrap();
        assert_eq!(back, nodes);
        // Laid out: the assistant's row lies between the parent and the other children, its box
        // left of the parent's centre line; the two other children share the row below.
        let b = node_boxes(&nodes, Layout::Hierarchy, W, H);
        let at = |n: usize| b.iter().find(|x| x.node == n).unwrap().rect;
        let (root, asst, a, k) = (at(0), at(1), at(2), at(3));
        let centre = root.0 + root.2 / 2;
        assert!(asst.1 > root.1 + root.3, "below the parent");
        assert!(
            a.1 > asst.1 + asst.3 && a.1 == k.1,
            "other children a row lower"
        );
        assert!(asst.0 + asst.2 < centre, "left of the line");
        // Every box inside the frame, none overlapping.
        for (i, x) in b.iter().enumerate() {
            assert!(x.rect.0 >= 0 && x.rect.0 + x.rect.2 <= W && x.rect.1 + x.rect.3 <= H);
            for y in &b[i + 1..] {
                let apart = x.rect.0 + x.rect.2 <= y.rect.0
                    || y.rect.0 + y.rect.2 <= x.rect.0
                    || x.rect.1 + x.rect.3 <= y.rect.1
                    || y.rect.1 + y.rect.3 <= x.rect.1;
                assert!(apart, "{x:?} {y:?}");
            }
        }
        // A second assistant goes right of the line, on the same row.
        set_outline_assistants(&mut nodes, &[false, true, true, false]);
        let b = node_boxes(&nodes, Layout::Hierarchy, W, H);
        let at = |n: usize| b.iter().find(|x| x.node == n).unwrap().rect;
        assert_eq!(at(1).1, at(2).1);
        assert!(at(2).0 > at(0).0 + at(0).2 / 2);
        // Without assistants the tree is drawn as before (no extra row).
        let plain = tree(&[("Giám đốc", 0), ("Thư ký", 1), ("Kế toán", 1)]);
        let rows: std::collections::BTreeSet<i64> = node_boxes(&plain, Layout::Hierarchy, W, H)
            .iter()
            .map(|x| x.rect.1)
            .collect();
        assert_eq!(rows.len(), 2);
    }

    // source: ECMA-376 Part 1, §21.4 diagrams — layout variable `dgm:dir` (ST_Direction `norm` /
    // `rev`) in `dgm:presLayoutVars`; black-box: "Right to Left" mirrors the graphic, the text stays
    // readable and arrows point the other way.
    #[test]
    fn right_to_left_mirrors_the_layout_and_round_trips() {
        let nodes = tree(&[("Một", 0), ("Hai", 0), ("Ba", 0)]);
        let rtl = Look {
            rtl: true,
            ..Look::default()
        };
        let xml = data_model_xml(&nodes, Layout::Process, rtl, "");
        assert!(xml.contains(r#"<dgm:presLayoutVars><dgm:dir val="rev"/></dgm:presLayoutVars>"#));
        assert!(look_of(xml.as_bytes(), "/d.xml").rtl);
        let plain = data_model_xml(&nodes, Layout::Process, Look::default(), "");
        assert!(!look_of(plain.as_bytes(), "/d.xml").rtl);
        // The direction of another producer's diagram: on the presentation point of the whole
        // diagram (`presAssocID` = the document point).
        let other = concat!(
            r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram">"#,
            r#"<dgm:ptLst><dgm:pt modelId="1" type="doc"><dgm:prSet/></dgm:pt>"#,
            r#"<dgm:pt modelId="2" type="pres"><dgm:prSet presAssocID="1" presName="diagram">"#,
            r#"<dgm:presLayoutVars><dgm:dir val="rev"/></dgm:presLayoutVars></dgm:prSet></dgm:pt>"#,
            r#"</dgm:ptLst></dgm:dataModel>"#
        );
        assert!(look_of(other.as_bytes(), "/d.xml").rtl);
        // Mirrored: the first step on the right, arrows flipped, text not mirrored.
        let ltr = boxes(&layout_shapes(
            &nodes,
            Layout::Process,
            Look::default(),
            W,
            H,
        ));
        let rev = boxes(&layout_shapes(&nodes, Layout::Process, rtl, W, H));
        assert_eq!(ltr.len(), rev.len());
        for (a, b) in ltr.iter().zip(&rev) {
            assert_eq!(b.1, W - a.1 - a.3, "{a:?}");
            assert_eq!((a.2, a.3, a.4, &a.5), (b.2, b.3, b.4, &b.5));
        }
        let first = rev.iter().find(|x| x.5 == "Một").unwrap();
        let last = rev.iter().find(|x| x.5 == "Ba").unwrap();
        assert!(first.1 > last.1);
        let drawing = drawing_xml(&nodes, Layout::Process, rtl, W, H);
        assert_eq!(drawing.matches(r#"flipH="1""#).count(), 2, "two arrows");
        // Hit-testing follows the mirrored drawing.
        let hit = node_boxes_with(&nodes, Layout::Process, rtl, W, H);
        assert_eq!(hit[0].rect.0, first.1);
    }

    // §21.4.7 hierBranch: the children below each other beside the line down from their parent.
    #[test]
    fn the_branches_of_an_organisation_chart() {
        let spec = [("A", 0), ("b", 1), ("c", 1), ("d", 1), ("e", 1)];
        let of = |branch: Branch| {
            let mut nodes = tree(&spec);
            nodes[0].branch = branch;
            let b = boxes(&layout_shapes(
                &nodes,
                Layout::Hierarchy,
                Look::default(),
                W,
                H,
            ));
            for s in &b {
                assert!(
                    s.1 >= 0 && s.2 >= 0 && s.1 + s.3 <= W && s.2 + s.4 <= H,
                    "{s:?}"
                );
            }
            let p = build_parts(&nodes, Layout::Hierarchy, Look::default(), (W, H), "rId5");
            assert_eq!(parse_data_model(&p.data, "/d.xml").unwrap().0, nodes);
            let mid = |t: &str| {
                let s = b.iter().find(|s| s.5 == t).unwrap();
                (s.1 + s.3 / 2, s.2)
            };
            ["A", "b", "c", "d", "e"].map(mid)
        };
        let [a, b, c, d, e] = of(Branch::Standard);
        assert!(b.1 == e.1 && b.0 < a.0 && a.0 < e.0 && c.1 == d.1);
        let [a, b, c, d, e] = of(Branch::Left);
        assert!([b, c, d, e]
            .windows(2)
            .all(|p| p[0].0 == p[1].0 && p[0].1 < p[1].1));
        assert!(b.0 < a.0);
        let [a, b, _, _, e] = of(Branch::Right);
        assert!(b.0 > a.0 && e.1 > b.1);
        let [a, b, c, d, e] = of(Branch::Both);
        assert!(b.1 == c.1 && d.1 == e.1 && d.1 > b.1);
        assert!(b.0 < a.0 && a.0 < c.0 && b.0 == d.0 && c.0 == e.0);
    }

    // §20.1.8.55 srcRect
    #[test]
    fn a_picture_keeps_its_crop() {
        let own = Some([20_000, 0, 30_000, 0]);
        // Half of a 200 × 100 picture is square: nothing more is cut off for a square.
        assert_eq!(
            covering(own, Some((200, 100)), (10, 10)),
            [20_000, 0, 30_000, 0]
        );
        assert_eq!(
            covering(own, Some((200, 100)), (5, 10)),
            [32_500, 0, 42_500, 0]
        );
        assert_eq!(
            covering(None, Some((200, 100)), (10, 10)),
            [25_000, 0, 25_000, 0]
        );
        assert_eq!(covering(own, None, (10, 10)), [20_000, 0, 30_000, 0]);
        let mut nodes = tree(&[("A", 0), ("B", 0)]);
        nodes[0].picture = Some("rId1".into());
        nodes[0].crop = own;
        for layout in [
            Layout::PictureCaption,
            Layout::PictureCircles,
            Layout::Process,
        ] {
            let p = build_parts(&nodes, layout, Look::default(), (W, H), "rId5");
            assert_eq!(parse_data_model(&p.data, "/d.xml").unwrap().0, nodes);
        }
    }
}
