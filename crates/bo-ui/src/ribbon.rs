//! Ribbon: tab strip and command groups, self-drawn (ADR-0018). Command ids, labels and icons
//! are those of the React ribbon (`CommandRegistry`, i18n keys, `assets/icons/ui-icons.json`).
use crate::icons::{IconColors, Icons};
use crate::strings::Strings;
use crate::theme::Theme;
use crate::{commands, Font, Painter, TextMeasure, TextStyle};
use bo_edit::FormatState;
use bo_engine::gallery::StyleEntry;
use bo_render::Rgba;

/// `a` × `k` + `b` × (1 − `k`), channel by channel.
fn mix(a: Rgba, b: Rgba, k: f32) -> Rgba {
    let m = |x: u8, y: u8| (f32::from(x) * k + f32::from(y) * (1.0 - k)).round() as u8;
    Rgba(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), m(a.3, b.3))
}
/// One control of a group row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    /// Icon button running command `id`; the tooltip / accessible name is `commands.<id>`.
    Button(&'static str),
    /// Font family box (shows the selection's font).
    FontBox,
    /// Font size box.
    SizeBox,
    /// Large button (icon over its label) running command `id`.
    Large(&'static str),
    /// Small button with its label to the right of the icon.
    Labeled(&'static str),
    /// Style gallery: preview tiles of the quick styles.
    Gallery,
}

/// Icon of a command whose own icon is missing from the shared set.
pub(crate) fn icon_of(id: &str) -> &str {
    match id {
        "layout.breaks" => "insert.sectionBreak",
        "references.toc" => "references.insertToc",
        "review.rejectAll" => "review.reject",
        "review.deleteComment" => "review.resolveComment",
        "review.wordCount" => "review.checkDocument",
        "format.shading" => "format.fillColor",
        "format.paraBorders" => "format.borders",
        "format.sortParagraphs" => "data.sortAsc",
        "slide.layout" => "layout.pageSetup",
        "view.layout" | "view.notes" => "view.normal",
        "view.onePage" => "view.reading",
        "view.pageWidth" | "view.fitSlide" => "view.fitWidth",
        "view.formattingMarks" => "style.normal",
        "view.zoomReset" => "edit.find",
        "mailings.recipients" => "mailings.selectRecipients",
        "mailings.finish" => "mailings.mergeDocument",
        "insert.link" => "insert.link",
        "format.fontSettings"
        | "format.paragraphSettings"
        | "layout.pageSetup"
        | "references.notesLauncher"
        | "fp21.shapeStyles"
        | "fp21.wordArt"
        | "fp21.pictureStyles" => "launcher",
        "insert.shapes" => "insert.rect",
        "insert.dateTime" => "format.date",
        "insert.dropCap" => "format.fontGrow",
        "layout.lineNumbers" => "format.numbering",
        "layout.hyphenation" => "format.wrap",
        other => other,
    }
}

/// Frame of the style gallery box and band of its current tile; outer line of that tile.
const GALLERY_EDGE: Rgba = Rgba(0xd2, 0xd2, 0xd2, 255);
const GALLERY_CURRENT: Rgba = Rgba(0x88, 0x88, 0x88, 255);

/// Frame of the font and size boxes (grey measured on a desktop word processor).
const BOX_EDGE: Rgba = Rgba(0x94, 0x94, 0x94, 255);

/// Fill and frame of ribbon commands that are on.
const TOGGLED_FILL: Rgba = Rgba(0xc6, 0xc6, 0xc6, 255);
const TOGGLED_EDGE: Rgba = Rgba(0x80, 0x80, 0x80, 255);

/// Preview tiles shown in the style gallery.
const TILES: usize = 5;
/// Gallery preview text (Vietnamese letters show diacritics of the style font).
const PREVIEWS: [&str; 3] = ["AaĐđ", "AĐ", "Đ"];

#[derive(Clone)]
pub(crate) struct Group {
    pub(crate) label: &'static str,
    /// Controls spanning the group's full height, before the rows.
    pub(crate) large: Vec<Item>,
    pub(crate) rows: Vec<Vec<Item>>,
}

pub(crate) struct Tab {
    pub(crate) label: &'static str,
    pub(crate) groups: Vec<Group>,
}

/// What a pointer position is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonHit {
    /// The File button.
    File,
    /// Tab `n`.
    Tab(usize),
    /// A command button.
    Command(&'static str),
    /// The font family box.
    FontBox,
    /// The font size box.
    SizeBox,
    /// Style tile `n` of the gallery (index into the style list).
    Style(usize),
    /// The gallery's "more styles" button.
    StylesMore,
    /// Reveal earlier ribbon groups.
    ScrollLeft,
    /// Reveal later ribbon groups.
    ScrollRight,
    /// Reveal earlier ribbon tabs.
    TabScrollLeft,
    /// Reveal later ribbon tabs.
    TabScrollRight,
}

/// A visible, actionable ribbon target for keyboard access.
pub(crate) struct KeyTipTarget {
    pub(crate) hit: RibbonHit,
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) rect: [f32; 4],
}

#[derive(Clone, Copy, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    fn visible_in(&self, clip: Option<Rect>) -> bool {
        clip.is_none_or(|clip| {
            if self.w > clip.w {
                self.x < clip.x + clip.w && self.x + self.w > clip.x
            } else {
                self.x >= clip.x - 0.01 && self.x + self.w <= clip.x + clip.w + 0.01
            }
        })
    }
}

enum Placed {
    File(Rect),
    Tab(usize, Rect),
    Item(Item, Rect),
    /// Gallery tile with its style index.
    Tile(usize, Rect),
    /// The gallery's "more" button.
    More(Rect),
    GroupLabel(&'static str, Rect, f32),
    Divider(Rect),
    Scroll(bool, Rect),
    TabScroll(bool, Rect),
}

/// The ribbon of BlueDoc.
pub struct Ribbon {
    tabs: Vec<Tab>,
    active: usize,
    scale: f32,
    width: f32,
    /// Window y of the ribbon's top edge (below the title bar).
    top: f32,
    scroll: f32,
    scroll_max: f32,
    content_clip: Option<Rect>,
    tab_scroll: f32,
    tab_scroll_max: f32,
    tab_clip: Option<Rect>,
    placed: Vec<Placed>,
    hover: Option<RibbonHit>,
    pressed: Option<RibbonHit>,
    /// Measured label widths of large and labeled buttons.
    label_w: std::cell::RefCell<std::collections::HashMap<&'static str, f32>>,
    /// Measured (width, height) of each of [`GLYPH_BUTTONS`] at the current scale.
    glyph_size: [(f32, f32); GLYPH_BUTTONS.len()],
    previews: Vec<(&'static str, f32)>,
    /// Height of the group label row, from the measured label text (it grows with the
    /// platform's interface text size, as the reference ribbon does).
    label_row: f32,
    /// Extra height of the command band (logical px) for windows whose reference ribbon is
    /// taller than BlueDoc's (BlueSlide); 0 keeps BlueDoc's metrics.
    band_extra: f32,
    /// Fixed width (logical px) of some large buttons (gallery-like tiles), by command id.
    large_w: fn(&str) -> Option<f32>,
    /// Group labels sit this much (logical px) below the middle of their row (per app:
    /// each was measured against its own reference).
    label_drop: f32,
    /// Fixed width (logical px) of some labeled items (BlueSheet's number format box).
    labeled_w: fn(&str) -> Option<f32>,
    /// Large buttons placed after the group's rows instead of before them.
    trailing: fn(&str) -> bool,
    /// Row items placed as a column after the trailing large buttons (BlueSheet's Sort &
    /// Filter: Clear / Reapply / Advanced after Sort and Filter).
    late: fn(&str) -> bool,
    /// Contextual tabs drawn like the others (BlueSheet: no tinted band or accent label).
    plain_contextual: bool,
    /// Large button labels with a space break into two lines (BlueSheet), measured lines
    /// by command id.
    two_line: bool,
    #[allow(clippy::type_complexity)]
    large_lines: std::cell::RefCell<std::collections::HashMap<&'static str, [(String, f32); 2]>>,
    /// Fixed width (logical px) of some labeled row buttons (BlueSlide's timing boxes).
    row_w: fn(&str) -> Option<f32>,
    /// One-word menu labels put their drop-down mark on a second line (BlueSlide).
    mark_line: bool,
    /// Large button labels this much (logical px) lower than BlueDoc's (per app, measured).
    large_drop: f32,
    /// Large buttons are dimmed by the enabled rule too (BlueSlide; BlueDoc's stay lit).
    large_dim: bool,
    /// Font and size box widths (logical px) instead of BlueDoc's.
    box_w: Option<(f32, f32)>,
    /// Large button minimum width and label padding (logical px); BlueDoc's 52 / 14 unless a
    /// window measures its own (BlueSheet).
    large_metrics: (f32, f32),
    /// Whether a command can run now (BlueSheet / BlueSlide pass their own rule).
    enabled: fn(&str, &FormatState) -> bool,
    /// Commands the window dims from its own state, on top of the rule (BlueDoc's Mailings).
    extra_dim: Vec<&'static str>,
    /// Number of permanent tabs; tabs after them are contextual (table, header/footer,
    /// picture tools), shown while the selection needs them.
    fixed_tabs: usize,
    /// Tab active before a contextual tab took over, restored when it goes away.
    before_context: usize,
    /// Scaling order of a tab (by tab label): group labels, each entry one collapse step of
    /// that group, taken in order until the tab fits (the reference's ribbon scaling).
    scaling: fn(&str) -> &'static [&'static str],
    /// The group `label` at collapse stage `n` (1, 2, …); `None`: no further stage.
    shrink: fn(&str, u8) -> Option<Group>,
    /// The collapsed group button that holds a command (menus of that command open under
    /// the group button while the command itself is not shown).
    holder: fn(&str) -> Option<&'static str>,
    /// Collapse steps taken at once for a tab at a width (logical px): the reference
    /// collapses some groups before they overflow (BlueDoc's Review tab, round 16).
    forced: fn(&str, f32) -> usize,
    /// Narrow windows shrink every tab's label (clipped) before the tab strip scrolls, as
    /// the reference (BlueDoc, round 18); the label widths when they are shrunk.
    shrink_tabs: bool,
    shrunk_tabs: Option<Vec<f32>>,
    /// Round 21: the Quick Access Toolbar shown in a strip below the ribbon.
    qat_below: bool,
    /// BlueDoc round 24: Show Tabs Only (Collapse the Ribbon, Ctrl+F1): only the tab strip
    /// is docked; `peek` shows the groups over the document after a tab is clicked.
    collapsed: bool,
    peek: bool,
}

fn home() -> Tab {
    use Item::{Button as B, FontBox, SizeBox};
    Tab {
        label: "ribbon.tabs.home",
        groups: vec![
            Group {
                label: "ribbon.groups.history",
                large: vec![],
                rows: vec![vec![B("edit.undo")], vec![B("edit.redo")]],
            },
            Group {
                label: "ribbon.groups.clipboard",
                large: vec![Item::Large("edit.paste")],
                rows: vec![
                    vec![B("edit.cut"), B("edit.copy")],
                    vec![B("format.painter")],
                ],
            },
            Group {
                label: "ribbon.groups.font",
                large: vec![],
                rows: vec![
                    vec![
                        FontBox,
                        SizeBox,
                        B("format.growStep"),
                        B("format.shrinkStep"),
                        B("format.changeCase"),
                        B("format.clear"),
                    ],
                    vec![
                        B("format.bold"),
                        B("format.italic"),
                        B("format.underline"),
                        B("format.strike"),
                        B("format.subscript"),
                        B("format.superscript"),
                        B("format.textEffects"),
                        B("format.highlight"),
                        B("format.color"),
                    ],
                ],
            },
            Group {
                label: "ribbon.groups.paragraph",
                large: vec![],
                rows: vec![
                    vec![
                        B("format.bullets"),
                        B("format.numbering"),
                        B("format.multilevel"),
                        B("format.outdent"),
                        B("format.indent"),
                        B("format.sortParagraphs"),
                        B("view.formattingMarks"),
                    ],
                    vec![
                        B("format.alignLeft"),
                        B("format.alignCenter"),
                        B("format.alignRight"),
                        B("format.justify"),
                        B("format.lineSpacing"),
                        B("format.shading"),
                        B("format.paraBorders"),
                    ],
                ],
            },
            Group {
                label: "ribbon.groups.styles",
                large: vec![Item::Gallery],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.editing",
                large: vec![],
                rows: vec![
                    vec![Item::Labeled("edit.find")],
                    vec![Item::Labeled("edit.replace")],
                    // Round 23: Select ▾ as the reference's third row.
                    vec![Item::Labeled("edit.select")],
                ],
            },
            // Round 22: the reference's Add-ins group (BlueDoc's own add-ins).
            Group {
                label: "doc22.groupAddins",
                large: vec![Item::Large("home.addins")],
                rows: vec![],
            },
        ],
    }
}

fn insert_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Labeled as S, Large as L};
    // The reference's Insert tab at full width (round 4): Pages, Tables, Illustrations,
    // Links, Comments, Header & Footer, Text, Symbols.
    Tab {
        label: "ribbon.tabs.insert",
        groups: vec![
            Group {
                label: "ribbon.groups.pages",
                large: vec![],
                rows: vec![
                    vec![S("insert.coverPage")],
                    vec![S("insert.blankPage")],
                    vec![S("insert.pageBreak")],
                ],
            },
            Group {
                label: "docR4.groupTables",
                large: vec![L("insert.table")],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.illustrations",
                large: vec![L("insert.picture")],
                rows: vec![
                    vec![S("insert.shapes"), S("insert.smartArt")],
                    vec![S("insert.icons"), S("insert.chart")],
                    vec![S("insert.models3d"), S("insert.screenshot")],
                ],
            },
            // Media › Online Videos (round 17), between Illustrations and Links as the
            // reference.
            Group {
                label: "doc17.groupMedia",
                large: vec![L("insert.onlineVideo")],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.links",
                large: vec![L("insert.link")],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.comments",
                large: vec![L("insert.comment")],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.headerFooter",
                large: vec![],
                rows: vec![
                    vec![S("insert.header")],
                    vec![S("insert.footer")],
                    vec![S("insert.pageNumber")],
                ],
            },
            Group {
                label: "docR4.groupText",
                large: vec![L("insert.textBox")],
                rows: vec![
                    vec![S("insert.quickParts"), S("insert.signatureMenu")],
                    vec![S("insert.wordArt"), S("insert.dateTime")],
                    vec![S("insert.dropCap"), S("insert.object")],
                ],
            },
            Group {
                label: "ribbon.groups.symbols",
                large: vec![L("insert.equation"), L("insert.symbol")],
                rows: vec![],
            },
        ],
    }
}

fn design_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Labeled as S, Large as L};
    Tab {
        label: "ribbon.tabs.design",
        groups: vec![
            // Document Formatting: themes, colours, fonts, paragraph spacing, as the
            // reference's Design tab.
            Group {
                label: "ribbon.groups.documentFormatting",
                large: vec![
                    L("design.themes"),
                    L("design.styleSet.standard"),
                    L("design.styleSet.capital"),
                    L("design.styleSet.lotus"),
                    L("design.styleSet.river"),
                    L("design.styleSet.harbor"),
                    L("design.styleSet.quiet"),
                    L("design.styleSet.bold"),
                    L("design.colors"),
                    L("design.fonts"),
                ],
                rows: vec![
                    vec![S("design.paragraphSpacing")],
                    vec![S("design.effects")],
                    vec![S("design.setDefault")],
                ],
            },
            Group {
                label: "ribbon.groups.pageBackground",
                large: vec![
                    L("design.watermark"),
                    L("design.pageColor"),
                    L("design.pageBorders"),
                ],
                rows: vec![],
            },
        ],
    }
}

fn layout_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Labeled as S, Large as L};
    // The reference's Layout tab (round 4): Page Setup, Paragraph (Indent / Spacing boxes),
    // Arrange.
    Tab {
        label: "ribbon.tabs.layout",
        groups: vec![
            Group {
                label: "ribbon.groups.pageSetup",
                large: vec![
                    L("layout.margins"),
                    L("layout.orientation"),
                    L("layout.size"),
                    L("layout.columns"),
                ],
                rows: vec![
                    vec![S("layout.breaks")],
                    vec![S("layout.lineNumbers")],
                    vec![S("layout.hyphenation")],
                ],
            },
            Group {
                label: "docR4.groupParagraph",
                large: vec![],
                rows: vec![
                    vec![S("layout.indentHeading"), S("layout.spacingHeading")],
                    vec![S("layout.indentLeft"), S("layout.spaceBefore")],
                    vec![S("layout.indentRight"), S("layout.spaceAfter")],
                ],
            },
            Group {
                label: "docR4.groupArrange",
                large: vec![
                    L("layout.position"),
                    L("layout.wrapText"),
                    L("layout.bringForward"),
                    L("layout.sendBackward"),
                    L("layout.selectionPane"),
                ],
                rows: vec![
                    vec![S("layout.align")],
                    vec![S("layout.group")],
                    vec![S("layout.rotate")],
                ],
            },
        ],
    }
}

fn references_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Button as B, Labeled as S, Large as L};
    Tab {
        label: "ribbon.tabs.references",
        // The reference's References tab: Table of Contents, Footnotes, Citations &
        // Bibliography, Captions, Index.
        groups: vec![
            Group {
                label: "ribbon.groups.toc",
                large: vec![L("references.toc")],
                rows: vec![
                    vec![S("references.addText")],
                    vec![S("references.updateToc")],
                ],
            },
            Group {
                label: "ribbon.groups.footnotes",
                large: vec![L("insert.footnote")],
                rows: vec![
                    vec![S("insert.endnote")],
                    vec![S("references.nextFootnote")],
                    vec![S("references.showNotes")],
                ],
            },
            Group {
                label: "docR3.groupCitations",
                large: vec![L("references.insertCitation")],
                rows: vec![
                    vec![S("references.manageSources")],
                    vec![S("references.citationStyle")],
                    vec![S("references.insertBibliography")],
                ],
            },
            Group {
                label: "ribbon.groups.captions",
                large: vec![L("references.insertCaption")],
                rows: vec![
                    vec![S("references.tableOfFigures")],
                    vec![S("references.updateFigures")],
                    vec![S("references.crossReference")],
                ],
            },
            Group {
                label: "docR3.groupIndex",
                large: vec![L("references.markEntry")],
                // Icons only, as the reference at this width (round 14).
                rows: vec![
                    vec![B("references.insertIndex")],
                    vec![B("references.updateIndex")],
                ],
            },
            // Round 14: the reference's Table of Authorities group.
            Group {
                label: "doc14.groupAuthorities",
                large: vec![L("references.markCitation")],
                rows: vec![
                    vec![B("references.insertToa")],
                    vec![B("references.updateToa")],
                ],
            },
        ],
    }
}

fn mailings_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Button as B, Labeled as S, Large as L};
    // The reference's Mailings tab: Create, Start Mail Merge, Write & Insert Fields, Preview
    // Results (with record navigation), Finish.
    Tab {
        label: "ribbon.tabs.mailings",
        groups: vec![
            Group {
                label: "docR3.groupCreate",
                large: vec![],
                rows: vec![vec![S("mailings.envelopes")], vec![S("mailings.labels")]],
            },
            Group {
                label: "ribbon.groups.mergeData",
                large: vec![
                    L("mailings.startMerge"),
                    L("mailings.recipients"),
                    L("mailings.editRecipients"),
                ],
                rows: vec![],
            },
            Group {
                label: "docR3.groupWriteFields",
                large: vec![L("mailings.highlightFields")],
                rows: vec![
                    vec![S("mailings.addressBlock"), S("mailings.rules")],
                    vec![S("mailings.greetingLine"), S("mailings.matchFields")],
                    vec![S("mailings.insertField"), S("mailings.updateLabels")],
                ],
            },
            Group {
                label: "ribbon.groups.mergePreview",
                large: vec![L("mailings.preview")],
                rows: vec![
                    vec![
                        B("mailings.firstRecord"),
                        B("mailings.previousRecord"),
                        S("mailings.recordBox"),
                        B("mailings.nextRecord"),
                        B("mailings.lastRecord"),
                    ],
                    vec![S("mailings.findRecipient")],
                    vec![S("mailings.checkErrors")],
                ],
            },
            Group {
                label: "ribbon.groups.mergeFinish",
                large: vec![L("mailings.finish")],
                rows: vec![],
            },
        ],
    }
}

fn view_tab() -> Tab {
    #[allow(unused_imports)]
    use Item::{Labeled as S, Large as L};
    // The reference's View tab (round 4): Views, Immersive, Page Movement, Show, Zoom,
    // Window, Macros.
    Tab {
        label: "ribbon.tabs.view",
        groups: vec![
            Group {
                label: "ribbon.groups.views",
                large: vec![
                    L("view.readMode"),
                    L("view.printLayout"),
                    L("view.webLayout"),
                ],
                rows: vec![vec![S("view.outline")], vec![S("view.draft")]],
            },
            Group {
                label: "docR4.groupImmersive",
                large: vec![L("view.immersiveReader")],
                rows: vec![],
            },
            Group {
                label: "docR4.groupPageMovement",
                large: vec![L("view.vertical"), L("view.sideToSide")],
                rows: vec![],
            },
            Group {
                label: "ribbon.groups.show",
                large: vec![],
                rows: vec![
                    vec![S("view.ruler")],
                    vec![S("view.gridlines")],
                    vec![S("view.navigationPane")],
                ],
            },
            Group {
                label: "ribbon.groups.zoom",
                large: vec![L("view.zoomDialog"), L("view.zoomReset")],
                rows: vec![
                    vec![S("view.onePage")],
                    vec![S("view.multiplePages")],
                    vec![S("view.pageWidth")],
                ],
            },
            // The reference's Window group: New Window / Arrange All / Split with labels, a
            // column of three icons, Switch Windows ▾ after them.
            Group {
                label: "docR4.groupWindow",
                large: vec![L("view.switchWindows")],
                rows: vec![
                    vec![S("view.newWindow"), Item::Button("view.sideBySide")],
                    vec![S("view.arrangeAll"), Item::Button("view.syncScroll")],
                    vec![S("view.split"), Item::Button("view.resetWindow")],
                ],
            },
            Group {
                label: "docR4.groupMacros",
                large: vec![L("view.macros")],
                rows: vec![],
            },
            // The document's properties (round 17; the reference's last group).
            Group {
                label: "doc17.groupProperties",
                large: vec![L("view.properties")],
                rows: vec![],
            },
        ],
    }
}

/// Whether `id` is the drop-down button of a collapsed BlueDoc group.
fn is_group_button(id: &str) -> bool {
    crate::doc_r4_fit::GROUP_MENUS.contains(&id)
        || crate::doc_review16::GROUP_IDS.contains(&id)
        || crate::doc_scale18::is_group(id)
}

/// BlueDoc's full (uncollapsed) group `label` of tab `tab` (round 18: the drop-down of a
/// collapsed group shows it).
pub(crate) fn doc_group(tab: &str, label: &str) -> Option<Group> {
    [
        home(),
        insert_tab(),
        design_tab(),
        layout_tab(),
        references_tab(),
        mailings_tab(),
        crate::doc_review16::review_tab(),
        view_tab(),
    ]
    .into_iter()
    // Round 19: the contextual tabs collapse their groups too.
    .chain(crate::doc_scale19::tabs())
    // Round 21: custom groups of the ribbon customisation.
    .chain(crate::doc_ribbon21::lookup_tabs())
    .filter(|t| t.label == tab)
    .flat_map(|t| t.groups)
    .find(|g| g.label == label)
}

/// BlueDoc's permanent tabs, as [`Ribbon::new`] shows them (round 20: File › Options ›
/// Customize Ribbon hides some of them).
pub(crate) fn doc_tabs() -> Vec<Tab> {
    vec![
        home(),
        insert_tab(),
        design_tab(),
        layout_tab(),
        references_tab(),
        mailings_tab(),
        crate::doc_review16::review_tab(),
        view_tab(),
    ]
}

impl Default for Ribbon {
    fn default() -> Self {
        Self::new()
    }
}

impl Ribbon {
    /// BlueDoc's tabs; the Home tab is active.
    pub fn new() -> Self {
        Self::with_tabs(vec![
            home(),
            insert_tab(),
            design_tab(),
            layout_tab(),
            references_tab(),
            mailings_tab(),
            crate::doc_review16::review_tab(),
            view_tab(),
        ])
    }

    /// A ribbon with the given tabs (BlueSheet, BlueSlide declare their own); the first
    /// is active.
    pub(crate) fn with_tabs(tabs: Vec<Tab>) -> Self {
        Self {
            fixed_tabs: tabs.len(),
            before_context: 0,
            tabs,
            active: 0,
            scale: 1.0,
            width: 0.0,
            top: 0.0,
            scroll: 0.0,
            scroll_max: 0.0,
            content_clip: None,
            tab_scroll: 0.0,
            tab_scroll_max: 0.0,
            tab_clip: None,
            placed: Vec::new(),
            hover: None,
            pressed: None,
            label_w: std::cell::RefCell::new(std::collections::HashMap::new()),
            glyph_size: [(0.0, 0.0); GLYPH_BUTTONS.len()],
            previews: Vec::new(),
            label_row: 0.0,
            band_extra: 0.0,
            large_w: |_| None,
            label_drop: 0.0,
            labeled_w: |_| None,
            trailing: |_| false,
            late: |_| false,
            plain_contextual: false,
            two_line: false,
            large_lines: std::cell::RefCell::new(std::collections::HashMap::new()),
            row_w: |_| None,
            mark_line: false,
            large_drop: 0.0,
            large_dim: false,
            box_w: None,
            large_metrics: (52.0, 14.0),
            enabled: commands::enabled,
            extra_dim: Vec::new(),
            scaling: |_| &[],
            shrink: |_, _| None,
            holder: |_| None,
            forced: |_, _| 0,
            shrink_tabs: false,
            shrunk_tabs: None,
            qat_below: false,
            collapsed: false,
            peek: false,
        }
    }

    /// Collapse groups step by step (`scaling` order, `shrink` stages) until a tab fits,
    /// instead of scrolling it.
    pub(crate) fn with_scaling(
        mut self,
        scaling: fn(&str) -> &'static [&'static str],
        shrink: fn(&str, u8) -> Option<Group>,
        holder: fn(&str) -> Option<&'static str>,
    ) -> Self {
        self.scaling = scaling;
        self.shrink = shrink;
        self.holder = holder;
        self
    }

    /// Shrink tab labels before the tab strip scrolls (see [`Ribbon::shrink_tabs`]).
    pub(crate) fn with_tab_shrinking(mut self) -> Self {
        self.shrink_tabs = true;
        self
    }

    /// Collapse steps a tab takes at once at a width (see [`Ribbon::forced`]).
    pub(crate) fn with_forced_steps(mut self, rule: fn(&str, f32) -> usize) -> Self {
        self.forced = rule;
        self
    }

    /// Large buttons at least `min` logical px wide, `pad` wider than their label.
    pub(crate) fn with_large_metrics(mut self, min: f32, pad: f32) -> Self {
        self.large_metrics = (min, pad);
        self
    }

    /// Width of a large button whose label is `lw` device px wide.
    fn large_button_w(&self, lw: f32) -> f32 {
        self.px(self.large_metrics.0)
            .max(lw + self.px(self.large_metrics.1))
    }

    /// Give some labeled items a fixed width (logical px).
    pub(crate) fn with_labeled_widths(mut self, rule: fn(&str) -> Option<f32>) -> Self {
        self.labeled_w = rule;
        self
    }

    /// Change the fixed widths of labeled items.
    pub(crate) fn set_labeled_widths(&mut self, rule: fn(&str) -> Option<f32>) {
        self.labeled_w = rule;
    }

    /// Place the large buttons `rule` picks after the group's rows.
    pub(crate) fn with_trailing(mut self, rule: fn(&str) -> bool) -> Self {
        self.trailing = rule;
        self
    }

    /// Draw contextual tabs like the permanent ones.
    pub(crate) fn with_plain_contextual(mut self) -> Self {
        self.plain_contextual = true;
        self
    }

    /// Place the row items `rule` picks in a column after the trailing large buttons.
    pub(crate) fn with_late_rows(mut self, rule: fn(&str) -> bool) -> Self {
        self.late = rule;
        self
    }

    /// Break large button labels into two lines where the reference ribbon does.
    pub(crate) fn with_two_line_labels(mut self) -> Self {
        self.two_line = true;
        self
    }

    /// Replace the tabs (a narrower or wider arrangement of the same commands); the active
    /// tab stays.
    /// Dim these commands too (window state the enabled rule cannot see); `true` when the
    /// set changed.
    pub(crate) fn set_extra_dim(&mut self, ids: Vec<&'static str>) -> bool {
        if self.extra_dim == ids {
            return false;
        }
        self.extra_dim = ids;
        true
    }

    /// Whether the window dims command `id`.
    pub(crate) fn extra_dimmed(&self, id: &str) -> bool {
        self.extra_dim.contains(&id)
    }

    pub(crate) fn set_tabs(&mut self, tabs: Vec<Tab>) {
        self.active = self.active.min(tabs.len().saturating_sub(1));
        self.tabs = tabs;
    }

    /// Whether the active tab's groups need scrolling at the current width.
    pub(crate) fn overflows(&self) -> bool {
        self.scroll_max > 0.0
    }

    /// Width of large button `id`'s label: one line, or the wider of two lines when labels
    /// break (the split that makes the wider line narrowest; the drop-down mark ends the
    /// second line).
    fn measure_large_label(
        &self,
        text: &dyn TextMeasure,
        strings: &Strings,
        id: &'static str,
    ) -> f32 {
        let one = self.measure_label(text, strings, id);
        let label = strings.get(&format!("commands.{id}")).to_owned();
        if self.mark_line && !label.contains(' ') && crate::catalog::is_menu(id) {
            let style = TextStyle {
                size: self.px(12.0),
                bold: false,
            };
            let mark = "\u{25BE}".to_owned();
            let (wa, wb) = (text.measure(&label, style).0, text.measure(&mark, style).0);
            let w = wa.max(wb);
            self.large_lines
                .borrow_mut()
                .insert(id, [(label, wa), (mark, wb)]);
            self.label_w.borrow_mut().insert(id, w);
            return w;
        }
        if !self.two_line || !label.contains(' ') {
            self.large_lines.borrow_mut().remove(id);
            return one;
        }
        let style = TextStyle {
            size: self.px(12.0),
            bold: false,
        };
        let mark = if crate::catalog::is_menu(id) {
            " \u{25BE}"
        } else {
            ""
        };
        let mut best: Option<[(String, f32); 2]> = None;
        for (i, _) in label.match_indices(' ') {
            let (a, b) = (label[..i].to_owned(), format!("{}{mark}", &label[i + 1..]));
            let (wa, wb) = (text.measure(&a, style).0, text.measure(&b, style).0);
            if best
                .as_ref()
                .is_none_or(|[x, y]| wa.max(wb) <= x.1.max(y.1))
            {
                best = Some([(a, wa), (b, wb)]);
            }
        }
        match best {
            Some(lines) => {
                let w = lines[0].1.max(lines[1].1);
                self.large_lines.borrow_mut().insert(id, lines);
                self.label_w.borrow_mut().insert(id, w);
                w
            }
            None => one,
        }
    }

    /// The two label lines of large button `id` (tests).
    #[cfg(test)]
    pub(crate) fn large_lines_of(&self, id: &str) -> Option<[(String, f32); 2]> {
        self.large_lines.borrow().get(id).cloned()
    }

    /// Put the drop-down mark of one-word menu labels on its own line, under the label.
    pub(crate) fn with_mark_on_own_line(mut self) -> Self {
        self.mark_line = true;
        self
    }

    /// Move large button labels down by `drop` logical px (BlueSlide, measured).
    pub(crate) fn with_large_label_drop(mut self, drop: f32) -> Self {
        self.large_drop = drop;
        self
    }

    /// Dim large buttons as well when the enabled rule says so.
    pub(crate) fn with_large_dim(mut self) -> Self {
        self.large_dim = true;
        self
    }

    /// Font and size box widths in logical px.
    pub(crate) fn with_box_widths(mut self, font: f32, size: f32) -> Self {
        self.box_w = Some((font, size));
        self
    }

    /// Use `rule` to decide which commands are enabled (dimmed otherwise).
    pub(crate) fn with_enabled(mut self, rule: fn(&str, &FormatState) -> bool) -> Self {
        self.enabled = rule;
        self
    }

    /// Make the command band `logical` px taller than BlueDoc's (per window).
    pub(crate) fn with_band_extra(mut self, logical: f32) -> Self {
        self.band_extra = logical.max(0.0);
        self
    }

    /// Give some large buttons a fixed width (logical px), as gallery tiles.
    /// Move the group labels down by `drop` logical px (BlueDoc: measured at 125 % the
    /// reference's label ink ends 2 px above the ribbon body's bottom edge).
    #[must_use]
    pub(crate) fn with_label_drop(mut self, drop: f32) -> Self {
        self.label_drop = drop;
        self
    }

    pub(crate) fn with_large_widths(mut self, rule: fn(&str) -> Option<f32>) -> Self {
        self.large_w = rule;
        self
    }

    /// Give some labeled row buttons a fixed width (logical px), for controls a window draws
    /// over them (spin and drop-down boxes).
    pub(crate) fn with_row_widths(mut self, rule: fn(&str) -> Option<f32>) -> Self {
        self.row_w = rule;
        self
    }

    fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    /// Replace the contextual tabs (shown after the permanent ones, as on a desktop word
    /// processor) by `tabs`; `activate` selects the first of them. When the active tab
    /// was contextual and is gone, the tab used before it comes back.
    pub(crate) fn set_contextual(&mut self, tabs: Vec<Tab>, activate: bool) {
        let was_contextual = self.active >= self.fixed_tabs;
        if !was_contextual {
            self.before_context = self.active;
        }
        let old: Vec<&'static str> = self.tabs[self.fixed_tabs..]
            .iter()
            .map(|t| t.label)
            .collect();
        let active_label = self.tabs.get(self.active).map(|t| t.label);
        self.tabs.truncate(self.fixed_tabs);
        let new: Vec<&'static str> = tabs.iter().map(|t| t.label).collect();
        self.tabs.extend(tabs);
        if activate && self.tabs.len() > self.fixed_tabs {
            self.active = self.fixed_tabs;
        } else if was_contextual {
            // Keep the same contextual tab when it is still there.
            self.active = active_label
                .and_then(|l| new.iter().position(|n| *n == l))
                .map_or(self.before_context, |i| self.fixed_tabs + i);
        }
        if old != new || activate {
            self.scroll = 0.0;
            self.placed.clear();
        }
    }

    /// Replace the permanent tabs (round 20, Customize Ribbon); the contextual tabs stay
    /// after them and the active tab stays when it is still shown.
    pub(crate) fn set_fixed_tabs(&mut self, tabs: Vec<Tab>) {
        let active = self.tabs.get(self.active).map(|t| t.label);
        let contextual: Vec<Tab> = self
            .tabs
            .drain(self.fixed_tabs.min(self.tabs.len())..)
            .collect();
        self.fixed_tabs = tabs.len();
        self.tabs = tabs;
        self.tabs.extend(contextual);
        self.active = active
            .and_then(|l| self.tabs.iter().position(|t| t.label == l))
            .unwrap_or(0);
        self.before_context = self.before_context.min(self.fixed_tabs.saturating_sub(1));
        self.scroll = 0.0;
        self.placed.clear();
    }

    /// Labels (i18n keys) of the permanent tabs shown.
    pub(crate) fn fixed_labels(&self) -> Vec<&'static str> {
        self.tabs[..self.fixed_tabs.min(self.tabs.len())]
            .iter()
            .map(|t| t.label)
            .collect()
    }

    /// Make the tab labelled `label` (i18n key) active; `false` when there is none.
    pub(crate) fn select_tab(&mut self, label: &str) -> bool {
        match self.tabs.iter().position(|t| t.label == label) {
            Some(i) => {
                self.active = i;
                self.scroll = 0.0;
                self.placed.clear();
                true
            }
            None => false,
        }
    }

    /// Number of permanent tabs (contextual tabs follow them).
    #[cfg(test)]
    pub(crate) fn fixed_tab_count(&self) -> usize {
        self.fixed_tabs
    }

    /// Index of the tab labelled `label` (i18n key).
    #[cfg(test)]
    pub(crate) fn tab_index(&self, label: &str) -> Option<usize> {
        self.tabs.iter().position(|t| t.label == label)
    }

    /// Labels (i18n keys) of the contextual tabs shown now.
    #[cfg(test)]
    pub(crate) fn contextual_labels(&self) -> Vec<&'static str> {
        self.tabs[self.fixed_tabs..]
            .iter()
            .map(|t| t.label)
            .collect()
    }

    /// Label (i18n key) of the active tab.
    pub(crate) fn active_label(&self) -> &'static str {
        self.tabs.get(self.active).map_or("", |t| t.label)
    }

    /// Height of the tab strip.
    fn strip_h(&self) -> f32 {
        self.px(36.0)
    }

    /// Height of the band holding the group commands (three small-button rows high, as
    /// on the reference ribbon; two-row groups are centred in it).
    fn band_h(&self) -> f32 {
        self.px(80.0 + self.band_extra)
    }

    /// Height of the group label row.
    fn label_h(&self) -> f32 {
        self.px(18.0).max(self.label_row)
    }

    /// Height of the whole ribbon in device pixels (round 21: with the Quick Access
    /// Toolbar's strip when it is shown below).
    pub fn height(&self) -> f32 {
        if self.collapsed && !self.peek {
            // Show Tabs Only: the tab strip and the line under it.
            return self.strip_h() + self.px(4.0) + self.qat_strip_h();
        }
        self.base_h() + self.qat_strip_h()
    }

    /// Round 24: Show Tabs Only (the ribbon collapsed to its tabs).
    pub(crate) fn collapsed(&self) -> bool {
        self.collapsed
    }

    /// Round 24: collapse the ribbon to its tabs (or show it all again).
    pub(crate) fn set_collapsed(&mut self, on: bool) {
        self.collapsed = on;
        self.peek = false;
    }

    /// Round 24: the collapsed ribbon's groups shown over the document (after a tab click).
    pub(crate) fn peek(&self) -> bool {
        self.peek
    }

    /// Round 24: show (or hide) the collapsed ribbon's groups over the document.
    pub(crate) fn set_peek(&mut self, on: bool) {
        self.peek = on && self.collapsed;
    }

    /// Height the ribbon takes from the document (the tab strip only while collapsed, even
    /// when it peeks over the document).
    pub(crate) fn dock_height(&self) -> f32 {
        if self.collapsed {
            self.strip_h() + self.px(4.0) + self.qat_strip_h()
        } else {
            self.base_h() + self.qat_strip_h()
        }
    }

    /// Index of the active tab.
    pub(crate) fn active(&self) -> usize {
        self.active
    }

    /// Height of the whole ribbon as when it is shown in full (for the peeking overlay).
    pub(crate) fn full_height(&self) -> f32 {
        self.base_h() + self.qat_strip_h()
    }

    /// Height of the tabs and groups.
    fn base_h(&self) -> f32 {
        self.strip_h() + self.px(4.0) + self.band_h() + self.label_h() + self.px(4.0)
    }

    /// Height of the Quick Access Toolbar's strip below the ribbon (0 when it is above).
    pub(crate) fn qat_strip_h(&self) -> f32 {
        if self.qat_below {
            self.px(34.0)
        } else {
            0.0
        }
    }

    /// Round 21: show the Quick Access Toolbar below the ribbon.
    pub(crate) fn set_qat_below(&mut self, on: bool) {
        self.qat_below = on;
    }

    /// Whether the Quick Access Toolbar is below the ribbon.
    pub(crate) fn qat_below(&self) -> bool {
        self.qat_below
    }

    /// Round 21 (Customize Ribbon): new scaling rules (see [`Ribbon::with_scaling`]).
    pub(crate) fn set_scaling(
        &mut self,
        scaling: fn(&str) -> &'static [&'static str],
        shrink: fn(&str, u8) -> Option<Group>,
        holder: fn(&str) -> Option<&'static str>,
    ) {
        self.scaling = scaling;
        self.shrink = shrink;
        self.holder = holder;
        self.placed.clear();
    }

    /// Lay the ribbon out for a window `width` device pixels wide at display `scale`.
    pub fn layout(
        &mut self,
        text: &dyn TextMeasure,
        strings: &Strings,
        width: f32,
        scale: f32,
        top: f32,
    ) {
        let size_changed = self.width != width || self.scale != scale;
        self.scale = scale;
        self.width = width;
        self.top = top;
        self.placed.clear();
        for (i, (_, glyph)) in GLYPH_BUTTONS.iter().enumerate() {
            self.glyph_size[i] = text.measure_font(glyph.text, &glyph.font(self.px(glyph.size)));
        }
        let tab_style = TextStyle {
            size: self.px(13.0),
            bold: false,
        };
        // Tab strip: File button, then the tabs.
        let strip = self.strip_h();
        let pad = self.px(14.0);
        let mut x = self.px(6.0);
        let (fw, _) = text.measure(strings.get("ribbon.tabs.file"), tab_style);
        let file = Rect {
            x,
            y: self.px(4.0),
            w: fw + 2.0 * pad,
            h: strip - self.px(8.0),
        };
        x += file.w + self.px(4.0);
        self.placed.push(Placed::File(file));
        let tabs_start = x;
        let mut tabs = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            let (w, _) = text.measure(strings.get(t.label), tab_style);
            let r = Rect {
                x,
                y: 0.0,
                w: w + 2.0 * pad,
                h: strip,
            };
            x += r.w;
            tabs.push(Placed::Tab(i, r));
        }
        self.tab_clip = None;
        self.tab_scroll_max = 0.0;
        self.shrunk_tabs = None;
        if x > width && self.shrink_tabs {
            // Every label is cut to the same longest width that lets the tabs fit (no
            // narrower than about three letters), with a smaller margin, as the reference.
            let small = self.px(5.0);
            let texts: Vec<f32> = tabs
                .iter()
                .map(|p| match p {
                    Placed::Tab(_, r) => r.w - 2.0 * pad,
                    _ => 0.0,
                })
                .collect();
            let available = (width - tabs_start).max(0.0);
            let fits =
                |cap: f32| texts.iter().map(|t| t.min(cap) + 2.0 * small).sum::<f32>() <= available;
            let min_cap = self.px(22.0);
            if fits(min_cap) {
                let (mut lo, mut hi) = (min_cap, texts.iter().copied().fold(0.0, f32::max));
                for _ in 0..24 {
                    let mid = f32::midpoint(lo, hi);
                    if fits(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let cap = lo.floor();
                let mut tx = tabs_start;
                for p in &mut tabs {
                    if let Placed::Tab(i, r) = p {
                        r.x = tx;
                        r.w = texts[*i].min(cap) + 2.0 * small;
                        tx += r.w;
                    }
                }
                x = tx;
                self.shrunk_tabs = Some(texts);
            }
        }
        if x > width {
            let available = (width - tabs_start).max(0.0);
            let arrow = self.px(28.0).min(available / 3.0);
            let viewport = (available - 2.0 * arrow).max(0.0);
            self.tab_scroll_max = ((x - tabs_start) - viewport).max(0.0);
            self.tab_scroll = self.tab_scroll.clamp(0.0, self.tab_scroll_max);
            if size_changed {
                if let Some(Placed::Tab(_, active)) = tabs.get(self.active) {
                    let left = active.x - tabs_start;
                    let right = left + active.w;
                    if left < self.tab_scroll {
                        self.tab_scroll = left;
                    } else if right > self.tab_scroll + viewport {
                        self.tab_scroll = right - viewport;
                    }
                    self.tab_scroll = self.tab_scroll.clamp(0.0, self.tab_scroll_max);
                }
            }
            self.tab_clip = Some(Rect {
                x: tabs_start + arrow,
                y: top,
                w: viewport,
                h: strip,
            });
            for p in &mut tabs {
                if let Placed::Tab(_, r) = p {
                    r.x += arrow - self.tab_scroll;
                }
            }
            tabs.push(Placed::TabScroll(
                false,
                Rect {
                    x: tabs_start,
                    y: 0.0,
                    w: arrow,
                    h: strip,
                },
            ));
            tabs.push(Placed::TabScroll(
                true,
                Rect {
                    x: width - arrow,
                    y: 0.0,
                    w: arrow,
                    h: strip,
                },
            ));
        } else {
            self.tab_scroll = 0.0;
        }
        self.placed.extend(tabs);
        // Groups of the active tab.
        let label_style = TextStyle {
            size: self.px(12.0),
            bold: false,
        };
        self.label_row = (text.measure("Ag", label_style).1 + self.px(4.0)).ceil();
        let content_top = strip + self.px(4.0);
        let (btn, gap, row_gap) = (self.px(28.0), self.px(2.0), self.px(8.0));
        let label_h = self.label_h();
        let bottom = self.base_h() - self.px(4.0);
        let content_h = self.band_h();
        // Two rows of small buttons, centred in the band.
        let rows_top = content_top + ((content_h - (2.0 * btn + row_gap)) / 2.0).floor();
        // The gallery is the first group to compact as the window narrows. Its
        // menu remains available even when no preview tile fits.
        let mut tile_count = TILES;
        // Round 23: BlueDoc narrows its three last tiles before it drops to two.
        let mut narrow = false;
        // Collapse steps taken (scaling order of the active tab).
        let order = (self.scaling)(self.tabs[self.active].label);
        let mut steps = (self.forced)(self.tabs[self.active].label, width / scale).min(order.len());
        let (mut placed, content_width) = loop {
            let mut gx = self.px(8.0);
            let mut placed = Vec::new();
            let groups: Vec<std::borrow::Cow<'_, Group>> = self.tabs[self.active]
                .groups
                .iter()
                .map(|g| {
                    let stage = order[..steps].iter().filter(|l| **l == g.label).count();
                    // A gallery with no whole tile left becomes its group's drop-down button
                    // when the tab defines one, never a sliver (round 18, as the reference).
                    // (BlueDoc's ribbon: the one that shrinks its tabs too.)
                    if self.shrink_tabs && tile_count == 0 && g.large.contains(&Item::Gallery) {
                        if let Some(b) = (self.shrink)(g.label, u8::MAX) {
                            return std::borrow::Cow::Owned(b);
                        }
                    }
                    match u8::try_from(stage).ok().filter(|n| *n > 0) {
                        Some(n) => (self.shrink)(g.label, n)
                            .map_or(std::borrow::Cow::Borrowed(g), std::borrow::Cow::Owned),
                        None => std::borrow::Cow::Borrowed(g),
                    }
                })
                .collect();
            for g in groups.iter().map(std::convert::AsRef::as_ref) {
                let mut group_w: f32 = 0.0;
                let mut lx = gx + self.px(4.0);
                let trailing = |item: &Item| matches!(item, Item::Large(id) if (self.trailing)(id));
                let late = |item: &Item| matches!(item, Item::Labeled(id) | Item::Button(id) if (self.late)(id));
                for item in g.large.iter().filter(|i| !trailing(i)) {
                    if *item == Item::Gallery {
                        {
                            let (tw, more) =
                                (self.px(if narrow { 64.0 } else { 78.0 }), self.px(20.0));
                            for i in 0..tile_count {
                                let r = Rect {
                                    x: lx + i as f32 * (tw + gap),
                                    y: content_top,
                                    w: tw,
                                    h: content_h,
                                };
                                placed.push(Placed::Tile(i, r));
                            }
                            lx += tile_count as f32 * (tw + gap);
                            placed.push(Placed::More(Rect {
                                x: lx,
                                y: content_top,
                                w: more,
                                h: content_h,
                            }));
                            lx += more + gap;
                        }
                    } else {
                        {
                            let id = match item {
                                Item::Large(id) => *id,
                                _ => "",
                            };
                            let lw = self.measure_large_label(text, strings, id);
                            let w = match (self.large_w)(id) {
                                Some(fixed) => self.px(fixed),
                                None => self.large_button_w(lw),
                            };
                            placed.push(Placed::Item(
                                *item,
                                Rect {
                                    x: lx,
                                    y: content_top,
                                    w,
                                    h: content_h,
                                },
                            ));
                            lx += w + gap;
                        }
                    }
                }
                group_w = group_w.max(lx - gap - gx + self.px(4.0));
                // Three rows fill the band (shorter buttons, as on the reference ribbon); a row
                // holding only late items (a right-hand column) does not count.
                let three = g
                    .rows
                    .iter()
                    .filter(|r| r.is_empty() || r.iter().any(|i| !late(i)))
                    .count()
                    >= 3;
                let row_h = if three {
                    ((content_h - 2.0 * gap) / 3.0).floor()
                } else {
                    btn
                };
                for (r, row) in g.rows.iter().enumerate() {
                    let y = if three {
                        content_top + r as f32 * (row_h + gap)
                    } else {
                        rows_top + r as f32 * (btn + row_gap)
                    };
                    let mut x = lx;
                    for item in row.iter().filter(|i| !late(i)) {
                        let w = match item {
                            Item::FontBox => self.px(self.box_w.map_or(150.0, |b| b.0)),
                            Item::SizeBox => self.px(self.box_w.map_or(52.0, |b| b.1)),
                            Item::Button(id) if crate::catalog::is_menu(id) => self.px(36.0),
                            Item::Labeled(id) => match (self.labeled_w)(id)
                                .or_else(|| (self.row_w)(id))
                            {
                                Some(fixed) => self.px(fixed),
                                None => btn + self.measure_label(text, strings, id) + self.px(8.0),
                            },
                            _ => btn,
                        };
                        placed.push(Placed::Item(*item, Rect { x, y, w, h: row_h }));
                        x += w + gap;
                    }
                    group_w = group_w.max(x - gap - gx + self.px(4.0));
                }
                // Large buttons after the rows (BlueSheet's Sort & Filter, Find & Select).
                let mut tx = if g.rows.is_empty() {
                    lx
                } else {
                    gx + group_w - self.px(4.0) + gap
                };
                for item in g.large.iter().filter(|i| trailing(i)) {
                    let Item::Large(id) = *item else { continue };
                    let lw = self.measure_large_label(text, strings, id);
                    let w = match (self.large_w)(id) {
                        Some(fixed) => self.px(fixed),
                        None => self.large_button_w(lw),
                    };
                    placed.push(Placed::Item(
                        *item,
                        Rect {
                            x: tx,
                            y: content_top,
                            w,
                            h: content_h,
                        },
                    ));
                    tx += w + gap;
                    group_w = group_w.max(tx - gap - gx + self.px(4.0));
                }
                // Late row items: one column after the trailing large buttons (three rows
                // of it fill the band even beside two ordinary rows, BlueSlide's Paragraph).
                let three = g.rows.len() >= 3;
                let row_h = if three {
                    ((content_h - 2.0 * gap) / 3.0).floor()
                } else {
                    row_h
                };
                for (r, row) in g.rows.iter().enumerate() {
                    let y = if three {
                        content_top + r as f32 * (row_h + gap)
                    } else {
                        rows_top + r as f32 * (btn + row_gap)
                    };
                    let mut x = tx;
                    for item in row.iter().filter(|i| late(i)) {
                        let w = match item {
                            Item::Labeled(id) => {
                                btn + self.measure_label(text, strings, id) + self.px(8.0)
                            }
                            _ => btn,
                        };
                        placed.push(Placed::Item(*item, Rect { x, y, w, h: row_h }));
                        x += w + gap;
                        group_w = group_w.max(x - gap - gx + self.px(4.0));
                    }
                }
                // A group collapsed to its drop-down button shows no group name under it (the
                // button carries the name), as the reference (round 18).
                let collapsed = g.rows.is_empty()
                    && matches!(g.large.as_slice(), [Item::Large(id)] if is_group_button(id));
                let label = if collapsed { "" } else { strings.get(g.label) };
                let (lw, _) = text.measure(
                    label,
                    TextStyle {
                        size: self.px(12.0),
                        bold: false,
                    },
                );
                group_w = group_w.max(lw + self.px(16.0));
                // Settings button in the label row's right corner (Font, Paragraph), as on a
                // desktop word processor's ribbon.
                let launcher = match g.label {
                    _ if collapsed => None,
                    "ribbon.groups.font" => Some("format.fontSettings"),
                    "ribbon.groups.paragraph" => Some("format.paragraphSettings"),
                    "ribbon.groups.pageSetup" => Some("layout.pageSetup"),
                    // BlueSlide View > Show: Grid and Guides.
                    "slideNative.showGroup" => Some("view.gridSettings"),
                    "ribbon.groups.footnotes" => Some("references.notesLauncher"),
                    // BlueDoc Review › Markup: Change Tracking Options (round 16).
                    "doc16.groupMarkup" => Some("review.trackingOptions"),
                    // BlueDoc round 21: the Format Shape / Format Picture pane.
                    "docR7.g.shapeStyles" => Some("fp21.shapeStyles"),
                    "docR7.g.wordArt" => Some("fp21.wordArt"),
                    "docR7.g.pictureStyles" => Some("fp21.pictureStyles"),
                    _ => None,
                };
                if let Some(id) = launcher {
                    let s = self.px(16.0);
                    group_w = group_w.max(lw + 2.0 * s + self.px(16.0));
                    placed.push(Placed::Item(
                        Item::Button(id),
                        Rect {
                            x: gx + group_w - s - self.px(2.0),
                            y: bottom - label_h + ((label_h - s) / 2.0).floor(),
                            w: s,
                            h: s,
                        },
                    ));
                }
                if !collapsed {
                    placed.push(Placed::GroupLabel(
                        g.label,
                        Rect {
                            x: gx,
                            y: bottom - label_h,
                            w: group_w,
                            h: label_h,
                        },
                        lw,
                    ));
                }
                gx += group_w;
                placed.push(Placed::Divider(Rect {
                    x: gx,
                    y: content_top,
                    w: 1.0,
                    h: bottom - content_top - self.px(2.0),
                }));
                gx += self.px(6.0);
            }
            let gallery = tile_count > 0
                && self.tabs[self.active]
                    .groups
                    .iter()
                    .any(|g| g.large.contains(&Item::Gallery));
            if gx <= width || (!gallery && steps >= order.len()) {
                break (placed, gx);
            }
            // BlueDoc (round 23, measured on the reference's Home at 1500 px): the style
            // gallery keeps three tiles while a group before it in the scaling order
            // (Editing) can still collapse.
            let other_first = self.shrink_tabs
                && tile_count <= 3
                && order.get(steps).is_some_and(|l| {
                    !self.tabs[self.active]
                        .groups
                        .iter()
                        .any(|g| g.label == *l && g.large.contains(&Item::Gallery))
                });
            if gallery && !other_first && self.shrink_tabs && tile_count == 3 && !narrow {
                narrow = true;
            } else if gallery && !other_first {
                tile_count -= 1;
            } else if steps < order.len() {
                steps += 1;
            } else {
                tile_count -= 1;
            }
        };
        self.content_clip = None;
        self.scroll_max = 0.0;
        if content_width > width {
            let arrow = self.px(28.0).min(width.max(0.0) / 3.0);
            let viewport = (width - 2.0 * arrow).max(0.0);
            self.scroll_max = (content_width - viewport).max(0.0);
            self.scroll = self.scroll.clamp(0.0, self.scroll_max);
            self.content_clip = Some(Rect {
                x: arrow,
                y: self.top + strip,
                w: viewport,
                h: self.base_h() - strip,
            });
            for p in &mut placed {
                let (Placed::Item(_, r)
                | Placed::Tile(_, r)
                | Placed::More(r)
                | Placed::GroupLabel(_, r, _)
                | Placed::Divider(r)) = p
                else {
                    unreachable!("group layout only contains group elements")
                };
                r.x += arrow - self.scroll;
            }
            let h = self.base_h() - strip;
            placed.push(Placed::Scroll(
                false,
                Rect {
                    x: 0.0,
                    y: strip,
                    w: arrow,
                    h,
                },
            ));
            placed.push(Placed::Scroll(
                true,
                Rect {
                    x: width - arrow,
                    y: strip,
                    w: arrow,
                    h,
                },
            ));
        } else {
            self.scroll = 0.0;
        }
        self.placed.extend(placed);
        for p in &mut self.placed {
            let r = match p {
                Placed::File(r)
                | Placed::Tab(_, r)
                | Placed::Item(_, r)
                | Placed::Tile(_, r)
                | Placed::More(r)
                | Placed::GroupLabel(_, r, _)
                | Placed::Divider(r)
                | Placed::Scroll(_, r)
                | Placed::TabScroll(_, r) => r,
            };
            r.y += self.top;
        }
    }

    /// Window y just below the ribbon.
    pub fn bottom(&self) -> f32 {
        self.top + self.height()
    }

    /// The active tab's groups below the tab strip (x, y, w, h), up to the last divider: a
    /// group drawn in a drop-down (BlueDoc round 16).
    pub(crate) fn groups_box(&self) -> [f32; 4] {
        let right = self
            .placed
            .iter()
            .filter_map(|p| match p {
                Placed::Divider(r) => Some(r.x),
                _ => None,
            })
            .fold(0.0_f32, f32::max);
        let y = self.top + self.strip_h();
        [0.0, y, right, self.base_h() - self.strip_h()]
    }

    /// Window y of the ribbon's top edge.
    pub fn top(&self) -> f32 {
        self.top
    }

    fn measure_label(&self, text: &dyn TextMeasure, strings: &Strings, id: &'static str) -> f32 {
        let style = TextStyle {
            size: self.px(12.0),
            bold: false,
        };
        let mut label = strings.get(&format!("commands.{id}")).to_owned();
        if crate::catalog::is_menu(id) {
            label.push_str(" \u{25BE}");
        }
        let w = text.measure(&label, style).0;
        self.label_w.borrow_mut().insert(id, w);
        w
    }

    /// Choose a sample that fits each visible style's actual font without clipping.
    pub fn measure_previews(&mut self, text: &dyn TextMeasure, styles: &[StyleEntry]) {
        let available = self.px(78.0) - self.px(8.0);
        self.previews = styles
            .iter()
            .take(TILES)
            .map(|style| {
                let pv = &style.preview;
                let mut font = Font {
                    family: &pv.font,
                    size: (pv.size * self.scale * 96.0 / 72.0).clamp(self.px(11.0), self.px(20.0)),
                    weight: if pv.bold { 700 } else { 400 },
                    italic: pv.italic,
                    underline: pv.underline,
                };
                if let Some(sample) = PREVIEWS
                    .iter()
                    .copied()
                    .find(|sample| text.measure_font(sample, &font).0 <= available)
                {
                    return (sample, font.size);
                }
                while font.size > 1.0 && text.measure_font(PREVIEWS[2], &font).0 > available {
                    font.size = (font.size - 1.0).max(1.0);
                }
                (PREVIEWS[2], font.size)
            })
            .collect();
    }

    /// What is under a window position.
    pub fn hit(&self, x: f32, y: f32) -> Option<RibbonHit> {
        // Round 24: a collapsed ribbon shows its groups only while peeking.
        let hidden = self.collapsed && !self.peek && y >= self.top + self.strip_h();
        let content_visible = !hidden && self.content_clip.is_none_or(|clip| clip.contains(x, y));
        let tab_visible = self.tab_clip.is_none_or(|clip| clip.contains(x, y));
        self.placed.iter().find_map(|p| match p {
            Placed::File(r) if r.contains(x, y) => Some(RibbonHit::File),
            Placed::Tab(i, r) if tab_visible && r.visible_in(self.tab_clip) && r.contains(x, y) => {
                Some(RibbonHit::Tab(*i))
            }
            Placed::TabScroll(false, r) if self.tab_scroll > 0.0 && r.contains(x, y) => {
                Some(RibbonHit::TabScrollLeft)
            }
            Placed::TabScroll(true, r)
                if self.tab_scroll < self.tab_scroll_max && r.contains(x, y) =>
            {
                Some(RibbonHit::TabScrollRight)
            }
            Placed::Item(Item::Button(id) | Item::Large(id) | Item::Labeled(id), r)
                if content_visible && r.visible_in(self.content_clip) && r.contains(x, y) =>
            {
                Some(RibbonHit::Command(id))
            }
            Placed::Tile(i, r)
                if content_visible && r.visible_in(self.content_clip) && r.contains(x, y) =>
            {
                Some(RibbonHit::Style(*i))
            }
            Placed::More(r)
                if content_visible && r.visible_in(self.content_clip) && r.contains(x, y) =>
            {
                Some(RibbonHit::StylesMore)
            }
            Placed::Item(Item::FontBox, r)
                if content_visible && r.visible_in(self.content_clip) && r.contains(x, y) =>
            {
                Some(RibbonHit::FontBox)
            }
            Placed::Item(Item::SizeBox, r)
                if content_visible && r.visible_in(self.content_clip) && r.contains(x, y) =>
            {
                Some(RibbonHit::SizeBox)
            }
            Placed::Scroll(false, r) if self.scroll > 0.0 && r.contains(x, y) => {
                Some(RibbonHit::ScrollLeft)
            }
            Placed::Scroll(true, r) if self.scroll < self.scroll_max && r.contains(x, y) => {
                Some(RibbonHit::ScrollRight)
            }
            _ => None,
        })
    }

    /// Visible enabled tabs or commands, using the same geometry and enablement as painting.
    pub(crate) fn keytip_targets(
        &self,
        tabs: bool,
        strings: &Strings,
        format: &FormatState,
        styles: &[StyleEntry],
    ) -> Vec<KeyTipTarget> {
        let mut result: Vec<KeyTipTarget> = Vec::new();
        for placed in &self.placed {
            let (hit, rect, id, label, enabled) = match placed {
                Placed::File(r) if tabs => (
                    RibbonHit::File,
                    *r,
                    "file".into(),
                    strings.get("ribbon.tabs.file").into(),
                    true,
                ),
                Placed::Tab(i, r) if tabs => {
                    let key = self.tabs.get(*i).map_or("", |tab| tab.label);
                    (
                        RibbonHit::Tab(*i),
                        *r,
                        key.into(),
                        strings.get(key).into(),
                        true,
                    )
                }
                Placed::Item(
                    item @ (Item::Button(id) | Item::Large(id) | Item::Labeled(id)),
                    r,
                ) if !tabs => {
                    let key = format!("commands.{id}");
                    let label = strings.get(&key);
                    let label = if label == key {
                        id.rsplit('.').next().unwrap_or(id)
                    } else {
                        label
                    };
                    let enabled = (matches!(item, Item::Large(_)) && !self.large_dim
                        || (self.enabled)(id, format))
                        && !self.extra_dim.contains(id);
                    (
                        RibbonHit::Command(id),
                        *r,
                        (*id).into(),
                        label.into(),
                        enabled,
                    )
                }
                Placed::Item(Item::FontBox, r) if !tabs => (
                    RibbonHit::FontBox,
                    *r,
                    "fontBox".into(),
                    "Font".into(),
                    true,
                ),
                Placed::Item(Item::SizeBox, r) if !tabs => (
                    RibbonHit::SizeBox,
                    *r,
                    "sizeBox".into(),
                    "Size".into(),
                    true,
                ),
                Placed::Tile(i, r) if !tabs => (
                    RibbonHit::Style(*i),
                    *r,
                    format!("style:{i}"),
                    styles
                        .get(*i)
                        .map_or_else(|| "Style".into(), |s| s.name.clone()),
                    true,
                ),
                Placed::More(r) if !tabs => (
                    RibbonHit::StylesMore,
                    *r,
                    "stylesMore".into(),
                    "More styles".into(),
                    true,
                ),
                Placed::Scroll(right, r) if !tabs => (
                    if *right {
                        RibbonHit::ScrollRight
                    } else {
                        RibbonHit::ScrollLeft
                    },
                    *r,
                    format!("scroll:{right}"),
                    "Scroll".into(),
                    true,
                ),
                Placed::TabScroll(right, r) if tabs => (
                    if *right {
                        RibbonHit::TabScrollRight
                    } else {
                        RibbonHit::TabScrollLeft
                    },
                    *r,
                    format!("tabScroll:{right}"),
                    "Scroll".into(),
                    true,
                ),
                _ => continue,
            };
            let center = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            if enabled
                && self.hit(center.0, center.1) == Some(hit)
                && !result.iter().any(|t| t.hit == hit)
            {
                result.push(KeyTipTarget {
                    hit,
                    id,
                    label,
                    rect: [rect.x, rect.y, rect.w, rect.h],
                });
            }
        }
        result
    }

    /// Rectangle (x, y, w, h) of a control.
    pub fn rect_of(&self, hit: RibbonHit) -> Option<[f32; 4]> {
        self.placed_rect(hit).or_else(|| match hit {
            RibbonHit::Command(id) => {
                (self.holder)(id).and_then(|g| self.placed_rect(RibbonHit::Command(g)))
            }
            _ => None,
        })
    }

    /// Whether the tab strip scrolls (its tabs do not all fit even with shrunk labels).
    #[cfg(test)]
    pub(crate) fn tabs_scroll(&self) -> bool {
        self.tab_scroll_max > 0.0
    }

    /// Where `hit` is drawn now, without falling back to the collapsed group holding it
    /// (for things the window draws over the ribbon: boxes, check marks; round 18).
    pub(crate) fn shown_rect(&self, hit: RibbonHit) -> Option<[f32; 4]> {
        self.placed_rect(hit)
    }

    fn placed_rect(&self, hit: RibbonHit) -> Option<[f32; 4]> {
        self.placed.iter().find_map(|p| {
            let (h, r) = match p {
                Placed::File(r) => (RibbonHit::File, r),
                Placed::Tab(i, r) => (RibbonHit::Tab(*i), r),
                Placed::Item(Item::Button(id) | Item::Large(id) | Item::Labeled(id), r) => {
                    (RibbonHit::Command(id), r)
                }
                Placed::Tile(i, r) => (RibbonHit::Style(*i), r),
                Placed::More(r) => (RibbonHit::StylesMore, r),
                Placed::Item(Item::FontBox, r) => (RibbonHit::FontBox, r),
                Placed::Item(Item::SizeBox, r) => (RibbonHit::SizeBox, r),
                Placed::Scroll(false, r) => (RibbonHit::ScrollLeft, r),
                Placed::Scroll(true, r) => (RibbonHit::ScrollRight, r),
                Placed::TabScroll(false, r) => (RibbonHit::TabScrollLeft, r),
                Placed::TabScroll(true, r) => (RibbonHit::TabScrollRight, r),
                _ => return None,
            };
            (h == hit).then_some([r.x, r.y, r.w, r.h])
        })
    }

    /// The control under the pointer.
    pub fn hovered(&self) -> Option<RibbonHit> {
        self.hover
    }

    /// Forget hover and press (pointer left the ribbon or a menu took over).
    pub fn clear_pointer(&mut self) -> bool {
        let changed = self.hover.is_some() || self.pressed.is_some();
        (self.hover, self.pressed) = (None, None);
        changed
    }

    /// Pointer moved: `true` when the hovered control changed.
    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        let h = self.hit(x, y);
        std::mem::replace(&mut self.hover, h) != h
    }

    /// Button pressed at a position: `true` when something changed.
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        self.pressed = self.hit(x, y);
        self.pressed.is_some()
    }

    // Reveal the closest hidden control completely instead of stepping past a wide one.
    fn content_scroll_step(&self, right: bool) -> f32 {
        let Some(clip) = self.content_clip else {
            return 0.0;
        };
        let mut closest = f32::INFINITY;
        for item in &self.placed {
            let (Placed::Item(_, rect) | Placed::Tile(_, rect) | Placed::More(rect)) = item else {
                continue;
            };
            let left = clip.x;
            let end = clip.x + clip.w;
            let delta = if right {
                if rect.w > clip.w {
                    if rect.x >= end {
                        rect.x - left
                    } else {
                        0.0
                    }
                } else {
                    rect.x + rect.w - end
                }
            } else if rect.w > clip.w {
                if rect.x + rect.w <= left {
                    end - (rect.x + rect.w)
                } else {
                    0.0
                }
            } else {
                left - rect.x
            };
            if delta > 0.01 {
                closest = closest.min(delta);
            }
        }
        if closest.is_finite() {
            closest
        } else if right {
            self.scroll_max - self.scroll
        } else {
            self.scroll
        }
    }

    /// Button released: the control activated (pressed and released over the same one).
    /// Selecting a tab is handled here; `true` in the second value when a redraw is needed.
    pub fn release(&mut self, x: f32, y: f32) -> (Option<RibbonHit>, bool) {
        let was = self.pressed.take();
        let now = self.hit(x, y);
        let fired = was.filter(|w| Some(*w) == now);
        match fired {
            Some(RibbonHit::Tab(i)) => {
                self.active = i;
                self.scroll = 0.0;
                self.placed.clear();
            }
            Some(RibbonHit::ScrollLeft | RibbonHit::ScrollRight) => {
                let step = self.content_scroll_step(fired == Some(RibbonHit::ScrollRight));
                let direction = if fired == Some(RibbonHit::ScrollRight) {
                    1.0
                } else {
                    -1.0
                };
                self.scroll = (self.scroll + direction * step).clamp(0.0, self.scroll_max);
                self.placed.clear();
            }
            Some(RibbonHit::TabScrollLeft | RibbonHit::TabScrollRight) => {
                let step = self.tab_clip.map_or(0.0, |r| r.w * 0.5).max(self.px(28.0));
                let direction = if fired == Some(RibbonHit::TabScrollRight) {
                    1.0
                } else {
                    -1.0
                };
                self.tab_scroll =
                    (self.tab_scroll + direction * step).clamp(0.0, self.tab_scroll_max);
                self.placed.clear();
            }
            _ => {}
        }
        (fired, was.is_some())
    }

    /// Index of the active tab.
    pub(crate) fn active_tab(&self) -> usize {
        self.active
    }

    /// Make tab `i` active (a contextual tab shown for a new selection); lay out again.
    pub(crate) fn set_active_tab(&mut self, i: usize) {
        if i < self.tabs.len() && i != self.active {
            self.active = i;
            self.scroll = 0.0;
            self.placed.clear();
        }
    }

    /// Whether the layout must be redone (tab change).
    pub fn needs_layout(&self) -> bool {
        self.placed.is_empty()
    }

    /// Width the ribbon was laid out for.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Paint the ribbon at the top of the window.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        p: &mut dyn Painter,
        t: &Theme,
        icons: &Icons,
        strings: &Strings,
        format: &FormatState,
        styles: &[StyleEntry],
        on_ids: &[&str],
    ) {
        let strip = self.strip_h();
        p.fill_rect(0.0, self.top, self.width, strip, t.surface);
        p.fill_rect(
            0.0,
            self.top + strip,
            self.width,
            self.height() - strip,
            t.ribbon,
        );
        // Line under the ribbon.
        p.fill_rect(0.0, self.bottom() - 1.0, self.width, 1.0, t.border);
        let tab_style = TextStyle {
            size: self.px(13.0),
            bold: false,
        };
        let center_text = |p: &mut dyn Painter, s: &str, r: &Rect, style: TextStyle, c: Rgba| {
            // Vertical centring uses the line box of the style (~1.33 em for Segoe UI).
            let line = style.size * 1.33;
            p.text(s, r.x + self.px(14.0), r.y + (r.h - line) / 2.0, style, c);
        };
        let tint = |hit: RibbonHit| {
            if self.pressed == Some(hit) {
                Some(t.active)
            } else if self.hover == Some(hit) {
                Some(t.hover)
            } else {
                None
            }
        };
        let radius_rect = |p: &mut dyn Painter, r: &Rect, c: Rgba| {
            p.fill_rect(r.x, r.y, r.w, r.h, c);
        };
        // A command that is on (bold, centred, ruler shown…): grey fill with a darker
        // one-pixel frame, as measured on a desktop word processor's ribbon (198 / 128).
        let toggled_rect = |p: &mut dyn Painter, r: &Rect| {
            let (x, y, w, h) = (r.x.round(), r.y.round(), r.w.round(), r.h.round());
            p.fill_rect(x, y, w, h, TOGGLED_EDGE);
            p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, TOGGLED_FILL);
        };
        let mut current_clip: Option<Rect> = None;
        for placed in &self.placed {
            // Keep partly clipped controls out of view and hit testing; oversized controls
            // remain clipped so they are still usable in an exceptionally narrow window.
            let clipped_control = match placed {
                Placed::Tab(_, r) => !r.visible_in(self.tab_clip),
                Placed::Item(_, r) | Placed::Tile(_, r) | Placed::More(r) => {
                    !r.visible_in(self.content_clip)
                }
                _ => false,
            };
            if clipped_control {
                continue;
            }
            let is_group = matches!(
                placed,
                Placed::Item(..)
                    | Placed::Tile(..)
                    | Placed::More(..)
                    | Placed::GroupLabel(..)
                    | Placed::Divider(..)
            );
            // Round 24: Show Tabs Only draws no groups unless the ribbon is peeking.
            if self.collapsed && !self.peek && (is_group || matches!(placed, Placed::Scroll(..))) {
                continue;
            }
            let needed_clip = if is_group {
                self.content_clip
            } else if matches!(placed, Placed::Tab(..)) {
                self.tab_clip
            } else {
                None
            };
            if needed_clip != current_clip {
                if current_clip.is_some() {
                    p.pop_clip();
                }
                if let Some(r) = needed_clip {
                    p.push_clip(r.x, r.y, r.w, r.h);
                }
                current_clip = needed_clip;
            }
            match placed {
                Placed::File(r) => {
                    radius_rect(p, r, t.accent_strong);
                    center_text(
                        p,
                        strings.get("ribbon.tabs.file"),
                        r,
                        tab_style,
                        t.accent_on,
                    );
                }
                Placed::Tab(i, r) => {
                    let contextual = *i >= self.fixed_tabs && !self.plain_contextual;
                    if contextual {
                        // Contextual tabs sit on a tinted band (the reference darkens its
                        // tab strip by about a fifth behind them) with accent labels.
                        radius_rect(p, r, mix(t.accent, t.surface, 0.12));
                    }
                    if let Some(c) = tint(RibbonHit::Tab(*i)) {
                        radius_rect(p, r, c);
                    }
                    // Round 24: a collapsed ribbon shows no selected tab until it peeks.
                    let active = *i == self.active && (!self.collapsed || self.peek);
                    let style = TextStyle {
                        bold: active,
                        ..tab_style
                    };
                    let color = if active || contextual {
                        t.accent_text
                    } else {
                        t.text
                    };
                    if let Some(w) = self.shrunk_tabs.as_ref().and_then(|t| t.get(*i)) {
                        // A shrunk tab: the label from its start, cut at the tab's edge.
                        let small = self.px(5.0);
                        let at = Rect {
                            x: r.x + small,
                            w: *w,
                            ..*r
                        };
                        p.push_clip(r.x, r.y, r.w, r.h);
                        center_text(p, strings.get(self.tabs[*i].label), &at, style, color);
                        p.pop_clip();
                    } else {
                        center_text(p, strings.get(self.tabs[*i].label), r, style, color);
                    }
                    if active {
                        let h = self.px(3.0);
                        p.fill_rect(
                            r.x + self.px(10.0),
                            self.top + strip - h,
                            r.w - self.px(20.0),
                            h,
                            t.accent,
                        );
                    }
                }
                Placed::Item(Item::Button(id), r) => {
                    let on = commands::toggled(id, format) || on_ids.contains(id);
                    let enabled = (self.enabled)(id, format) && !self.extra_dim.contains(id);
                    let hit = RibbonHit::Command(id);
                    if let Some(c) = tint(hit).filter(|_| enabled) {
                        radius_rect(p, r, c);
                    } else if on {
                        toggled_rect(p, r);
                    }
                    let ink = if enabled { t.text } else { t.border };
                    let size = self.px(20.0);
                    let is_menu = crate::catalog::is_menu(id);
                    if let Some(g) = GLYPH_BUTTONS.iter().position(|(g, _)| g == id) {
                        // Character formatting buttons show the letter itself, set in the
                        // style it applies, as desktop word processors do.
                        let glyph = &GLYPH_BUTTONS[g].1;
                        let font = glyph.font(self.px(glyph.size));
                        let (w, line) = self.glyph_size[g];
                        let room = if is_menu { r.w - self.px(10.0) } else { r.w };
                        let (gx, gy) = (
                            (r.x + (room - w) / 2.0).round(),
                            (r.y + (r.h - line) / 2.0).round(),
                        );
                        // With an index or a mark the letter and its decoration are centred
                        // together.
                        let small = Font {
                            size: self.px(9.0),
                            weight: 600,
                            ..font
                        };
                        let shift = if matches!(
                            glyph.decor,
                            Decor::None | Decor::Strike | Decor::Bar(_) | Decor::Effects
                        ) {
                            0.0
                        } else {
                            -self.px(3.0)
                        };
                        let gx = gx + shift;
                        if glyph.decor == Decor::Effects && enabled {
                            // Outline: the letter in blue one pixel around, white inside.
                            let d = self.scale.round().max(1.0);
                            for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
                                p.text_font(
                                    glyph.text,
                                    gx + dx,
                                    gy + dy,
                                    &font,
                                    crate::icons::ICON_BLUE,
                                );
                            }
                            p.text_font(glyph.text, gx, gy, &font, Rgba(255, 255, 255, 255));
                        } else {
                            p.text_font(glyph.text, gx, gy, &font, ink);
                        }
                        let mark = if enabled {
                            crate::icons::ICON_BLUE
                        } else {
                            ink
                        };
                        // Segoe UI: ascent ≈ 1.08 em, x-height ≈ 0.5 em, cap ≈ 0.7 em.
                        if is_menu {
                            let (cx, cy, k) =
                                (r.x + r.w - self.px(6.0), r.y + r.h / 2.0, self.px(2.0));
                            p.path(
                                &[
                                    bo_render::PathSeg::M(cx - k, cy - k / 2.0),
                                    bo_render::PathSeg::L(cx, cy + k / 2.0),
                                    bo_render::PathSeg::L(cx + k, cy - k / 2.0),
                                ],
                                None,
                                Some((ink, self.scale.max(1.0))),
                            );
                        }
                        match glyph.decor {
                            Decor::None | Decor::Effects => {}
                            Decor::Bar(color) => {
                                let bar = self.px(4.0);
                                let y = (r.y + r.h - bar - self.px(3.0)).round();
                                let bw = self.px(16.0);
                                let c = if enabled { color } else { ink };
                                p.fill_rect((r.x + (r.w - bw) / 2.0).round(), y, bw, bar, c);
                            }
                            Decor::Strike => {
                                let y = (gy + line * 0.56).round();
                                p.fill_rect(gx - 1.0, y, w + 2.0, self.scale.round().max(1.0), ink);
                            }
                            Decor::Sub | Decor::Sup => {
                                let digit_y = if glyph.decor == Decor::Sup {
                                    gy + 0.28 * font.size - 0.38 * small.size
                                } else {
                                    gy + 1.23 * font.size - 1.08 * small.size
                                };
                                p.text_font("2", gx + w, digit_y.round(), &small, mark);
                            }
                            Decor::Grow | Decor::Shrink => {
                                let k = self.px(3.0);
                                let (cx, top) =
                                    ((gx + w + k).round(), (gy + 0.38 * font.size).round());
                                let tri = if glyph.decor == Decor::Grow {
                                    [
                                        bo_render::PathSeg::M(cx - k, top + k),
                                        bo_render::PathSeg::L(cx + k, top + k),
                                        bo_render::PathSeg::L(cx, top),
                                    ]
                                } else {
                                    [
                                        bo_render::PathSeg::M(cx - k, top),
                                        bo_render::PathSeg::L(cx + k, top),
                                        bo_render::PathSeg::L(cx, top + k),
                                    ]
                                };
                                let mut segs = tri.to_vec();
                                segs.push(bo_render::PathSeg::Z);
                                p.path(&segs, Some(mark), None);
                            }
                        }
                        continue;
                    }
                    if *id == "format.highlight" {
                        let small = self.px(16.0);
                        icons.draw(
                            p,
                            icon_of(id),
                            (r.x + (r.w - small) / 2.0).round(),
                            (r.y + self.px(4.0)).round(),
                            small,
                            IconColors {
                                ink,
                                accent: t.accent,
                                on: t.accent_on,
                                tinted: enabled,
                            },
                        );
                        let (bar, bw) = (self.px(4.0), self.px(16.0));
                        p.fill_rect(
                            (r.x + (r.w - bw) / 2.0).round(),
                            (r.y + r.h - bar - self.px(3.0)).round(),
                            bw,
                            bar,
                            if enabled {
                                Rgba(0xff, 0xff, 0, 255)
                            } else {
                                ink
                            },
                        );
                        continue;
                    }
                    icons.draw(
                        p,
                        icon_of(id),
                        if is_menu {
                            r.x + self.px(3.0)
                        } else {
                            r.x + (r.w - size) / 2.0
                        },
                        r.y + (r.h - size) / 2.0,
                        size,
                        IconColors {
                            ink,
                            accent: t.accent,
                            on: t.accent_on,
                            tinted: enabled,
                        },
                    );
                    if is_menu {
                        let (cx, cy, k) = (r.x + r.w - self.px(6.0), r.y + r.h / 2.0, self.px(2.0));
                        p.path(
                            &[
                                bo_render::PathSeg::M(cx - k, cy - k / 2.0),
                                bo_render::PathSeg::L(cx, cy + k / 2.0),
                                bo_render::PathSeg::L(cx + k, cy - k / 2.0),
                            ],
                            None,
                            Some((ink, self.scale.max(1.0))),
                        );
                    }
                }
                Placed::Item(Item::Large(id), r) => {
                    let hit = RibbonHit::Command(id);
                    let enabled = (!self.large_dim || (self.enabled)(id, format))
                        && !self.extra_dim.contains(id);
                    let ink = if enabled { t.text } else { t.border };
                    if let Some(c) = tint(hit).filter(|_| enabled) {
                        radius_rect(p, r, c);
                    } else if on_ids.contains(id) {
                        toggled_rect(p, r);
                    }
                    let mut size = self.px(32.0);
                    let mut icon_y = r.y + self.px(4.0);
                    // A collapsed group's button shows the group's icon in a framed white
                    // box (measured on the reference at 125 %: 49 × 47 px, #808080 edge, the
                    // icon about 24 px; round 17).
                    if crate::doc_r4_fit::GROUP_MENUS.contains(id)
                        || crate::doc_review16::GROUP_IDS.contains(id)
                        || crate::doc_scale18::is_group(id)
                    {
                        let (bw, bh) = (self.px(39.2).round(), self.px(37.6).round());
                        let bx = (r.x + (r.w - bw) / 2.0).round();
                        let by = (r.y + self.px(1.6)).round();
                        p.fill_rect(bx, by, bw, bh, Rgba(0x80, 0x80, 0x80, 255));
                        p.fill_rect(
                            bx + 1.0,
                            by + 1.0,
                            bw - 2.0,
                            bh - 2.0,
                            Rgba(255, 255, 255, 255),
                        );
                        size = self.px(24.0).round();
                        icon_y = (by + (bh - size) / 2.0).round();
                    }
                    icons.draw(
                        p,
                        icon_of(id),
                        r.x + (r.w - size) / 2.0,
                        icon_y,
                        size,
                        IconColors {
                            ink,
                            accent: t.accent,
                            on: t.accent_on,
                            tinted: enabled,
                        },
                    );
                    let mut label = strings.get(&format!("commands.{id}")).to_owned();
                    if crate::catalog::is_menu(id) {
                        label.push_str(" \u{25BE}");
                    }
                    let style = TextStyle {
                        size: self.px(12.0),
                        bold: false,
                    };
                    let w = self.label_w.borrow().get(id).copied().unwrap_or(0.0);
                    if let Some(lines) = self.large_lines.borrow().get(id) {
                        // Two lines 19.2 pt apart, each centred (measured on the reference).
                        for (i, (line, lw)) in lines.iter().enumerate() {
                            let lx = (r.x + (r.w - lw) / 2.0).round();
                            let ly =
                                r.y + self.px(40.0 + self.large_drop) + i as f32 * self.px(19.2);
                            // BlueSlide: the drop-down mark is a thin chevron (reference).
                            if let Some(text) =
                                line.strip_suffix('\u{25BE}').filter(|_| self.mark_line)
                            {
                                p.text(text, lx, ly, style, ink);
                                let cw = self.px(7.2);
                                let cx = (lx + lw - cw / 2.0).round();
                                let cy = (ly + style.size * 0.72).round();
                                let hh = self.px(2.6);
                                p.path(
                                    &[
                                        bo_render::PathSeg::M(cx - cw / 2.0 + 0.5, cy - hh / 2.0),
                                        bo_render::PathSeg::L(cx, cy + hh / 2.0),
                                        bo_render::PathSeg::L(cx + cw / 2.0 - 0.5, cy - hh / 2.0),
                                    ],
                                    None,
                                    Some((ink, self.px(1.0))),
                                );
                            } else {
                                p.text(line, lx, ly, style, ink);
                            }
                        }
                    } else {
                        p.text(
                            &label,
                            (r.x + (r.w - w) / 2.0).round(),
                            r.y + self.px(40.0 + self.large_drop),
                            style,
                            ink,
                        );
                    }
                }
                Placed::Tile(i, r) => {
                    let Some(st) = styles.get(*i) else { continue };
                    let current = format.style.as_deref() == Some(st.id.as_str())
                        || (format.style.is_none() && st.id == "Normal");
                    // Tiles share one white box with a light grey frame (the gap to the next
                    // tile is part of it); the style at the selection gets a dark outer
                    // line and a grey inner band, as on a desktop word processor's gallery.
                    let gap = self.px(2.0);
                    let (x, y, w, h) = (r.x.round(), r.y.round(), r.w.round(), r.h.round());
                    p.fill_rect(x, y, w + gap, h, t.surface);
                    p.fill_rect(x, y, w + gap, 1.0, GALLERY_EDGE);
                    p.fill_rect(x, y + h - 1.0, w + gap, 1.0, GALLERY_EDGE);
                    if *i == 0 {
                        p.fill_rect(x, y, 1.0, h, GALLERY_EDGE);
                    }
                    let band = self.px(3.0);
                    if current {
                        p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, GALLERY_CURRENT);
                        p.fill_rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, GALLERY_EDGE);
                        p.fill_rect(
                            x + 2.0 + band,
                            y + 2.0 + band,
                            w - 4.0 - 2.0 * band,
                            h - 4.0 - 2.0 * band,
                            t.surface,
                        );
                    } else if let Some(c) = tint(RibbonHit::Style(*i)) {
                        p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, c);
                    }
                    let pv = &st.preview;
                    // Preview size follows the style, kept inside the tile.
                    let default_size =
                        (pv.size * self.scale * 96.0 / 72.0).clamp(self.px(11.0), self.px(20.0));
                    let (sample, size) = self
                        .previews
                        .get(*i)
                        .copied()
                        .unwrap_or((PREVIEWS[2], default_size));
                    let font = Font {
                        family: &pv.font,
                        size,
                        weight: if pv.bold { 700 } else { 400 },
                        italic: pv.italic,
                        underline: pv.underline,
                    };
                    let ink =
                        crate::theme::parse_color(&format!("#{}", pv.color)).unwrap_or(t.text);
                    p.push_clip(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0);
                    // Style name on the bottom line (label-sized, as on the reference
                    // gallery), the sample centred in the space above it.
                    let name_y = (r.y + r.h - self.label_h() - self.px(2.0)).round();
                    let sample_h = size * 1.25;
                    let sample_y = (r.y + (name_y - r.y - sample_h) / 2.0).round();
                    p.text_font(sample, r.x + self.px(6.0), sample_y, &font, ink);
                    let name = TextStyle {
                        size: self.px(12.0),
                        bold: false,
                    };
                    let shown = commands::style_name_key(&st.name)
                        .map_or(st.name.as_str(), |k| strings.get(k));
                    p.text(shown, r.x + self.px(6.0), name_y, name, t.text_muted);
                    p.pop_clip();
                }
                Placed::More(r) => {
                    // Part of the gallery box, behind a divider.
                    let (x, y, w, h) = (r.x.round(), r.y.round(), r.w.round(), r.h.round());
                    p.fill_rect(x, y, w, h, GALLERY_EDGE);
                    let fill = tint(RibbonHit::StylesMore).unwrap_or(t.ribbon);
                    p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, fill);
                    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                    let k = self.px(4.0);
                    p.path(
                        &[
                            bo_render::PathSeg::M(cx - k, cy - k / 2.0),
                            bo_render::PathSeg::L(cx, cy + k / 2.0),
                            bo_render::PathSeg::L(cx + k, cy - k / 2.0),
                        ],
                        None,
                        Some((t.text, self.scale.max(1.0))),
                    );
                }
                // A fixed-width labeled item is a placeholder the window draws over.
                Placed::Item(Item::Labeled(id), _) if (self.labeled_w)(id).is_some() => {}
                Placed::Item(Item::Labeled(id), r) => {
                    let hit = RibbonHit::Command(id);
                    let enabled = (self.enabled)(id, format) && !self.extra_dim.contains(id);
                    if let Some(c) = tint(hit).filter(|_| enabled) {
                        radius_rect(p, r, c);
                    } else if on_ids.contains(id) || commands::toggled(id, format) {
                        toggled_rect(p, r);
                    }
                    let ink = if enabled { t.text } else { t.border };
                    let size = self.px(18.0);
                    icons.draw(
                        p,
                        icon_of(id),
                        r.x + self.px(5.0),
                        r.y + (r.h - size) / 2.0,
                        size,
                        IconColors {
                            ink,
                            accent: t.accent,
                            on: t.accent_on,
                            tinted: enabled,
                        },
                    );
                    let mut label = strings.get(&format!("commands.{id}")).to_owned();
                    if crate::catalog::is_menu(id) {
                        label.push_str(" \u{25BE}");
                    }
                    let style = TextStyle {
                        size: self.px(12.0),
                        bold: false,
                    };
                    // Measured line height (it includes the platform text size).
                    let line = (self.label_row - self.px(4.0)).max(style.size * 1.33);
                    p.text(
                        &label,
                        r.x + self.px(28.0),
                        (r.y + (r.h - line) / 2.0).round(),
                        style,
                        ink,
                    );
                }
                Placed::Item(Item::Gallery, _) => {}
                Placed::Item(field, r) => {
                    let inner = Rect {
                        x: r.x,
                        y: r.y + self.px(1.0),
                        w: r.w,
                        h: r.h - self.px(2.0),
                    };
                    p.fill_rect(inner.x, inner.y, inner.w, inner.h, BOX_EDGE);
                    p.fill_rect(
                        inner.x + 1.0,
                        inner.y + 1.0,
                        inner.w - 2.0,
                        inner.h - 2.0,
                        t.surface,
                    );
                    let value = match field {
                        Item::FontBox => format.font.clone().unwrap_or_default(),
                        _ => format
                            .size_half_points
                            .map(|h| {
                                if h % 2 == 0 {
                                    (h / 2).to_string()
                                } else {
                                    format!("{},5", h / 2)
                                }
                            })
                            .unwrap_or_default(),
                    };
                    let style = TextStyle {
                        size: self.px(13.0),
                        bold: false,
                    };
                    let line = style.size * 1.33;
                    let arrow = self.px(16.0);
                    p.push_clip(inner.x, inner.y, inner.w - arrow, inner.h);
                    p.text(
                        &value,
                        inner.x + self.px(8.0),
                        (inner.y + (inner.h - line) / 2.0).round(),
                        style,
                        t.text,
                    );
                    p.pop_clip();
                    // Drop-down arrow: a small solid triangle at the right edge.
                    let (cx, cy, k) = (
                        (inner.x + inner.w - arrow / 2.0).round(),
                        (inner.y + inner.h / 2.0).round(),
                        self.px(3.0),
                    );
                    p.path(
                        &[
                            bo_render::PathSeg::M(cx - k, cy - k / 2.0),
                            bo_render::PathSeg::L(cx + k, cy - k / 2.0),
                            bo_render::PathSeg::L(cx, cy + k / 2.0),
                            bo_render::PathSeg::Z,
                        ],
                        Some(t.text_muted),
                        None,
                    );
                }
                Placed::GroupLabel(key, r, w) => {
                    let style = TextStyle {
                        size: self.px(12.0),
                        bold: false,
                    };
                    let label = strings.get(key);
                    let line = style.size * 1.33;
                    p.text(
                        label,
                        (r.x + ((r.w - w) / 2.0).max(0.0)).round(),
                        r.y + (r.h - line) / 2.0 + self.px(self.label_drop),
                        style,
                        // Near the body text: muted labels read faded next to desktop ribbons.
                        mix(t.text, t.text_muted, 0.8),
                    );
                }
                // Group dividers in mid grey (128, measured on a desktop word processor).
                Placed::Divider(r) => p.fill_rect(r.x, r.y, r.w, r.h, TOGGLED_EDGE),
                Placed::Scroll(right, r) | Placed::TabScroll(right, r) => {
                    let tabs = matches!(placed, Placed::TabScroll(..));
                    let hit = match (tabs, right) {
                        (true, true) => RibbonHit::TabScrollRight,
                        (true, false) => RibbonHit::TabScrollLeft,
                        (false, true) => RibbonHit::ScrollRight,
                        (false, false) => RibbonHit::ScrollLeft,
                    };
                    if let Some(c) = tint(hit) {
                        radius_rect(p, r, c);
                    }
                    let (offset, limit) = if tabs {
                        (self.tab_scroll, self.tab_scroll_max)
                    } else {
                        (self.scroll, self.scroll_max)
                    };
                    let enabled = if *right { offset < limit } else { offset > 0.0 };
                    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                    let k = self.px(4.0);
                    let d = if *right { 1.0 } else { -1.0 };
                    p.path(
                        &[
                            bo_render::PathSeg::M(cx - d * k / 2.0, cy - k),
                            bo_render::PathSeg::L(cx + d * k / 2.0, cy),
                            bo_render::PathSeg::L(cx - d * k / 2.0, cy + k),
                        ],
                        None,
                        Some((if enabled { t.text } else { t.border }, self.scale.max(1.0))),
                    );
                }
            }
        }
        if current_clip.is_some() {
            p.pop_clip();
        }
    }
}

/// A ribbon button drawn as a letter in the formatting it applies.
struct GlyphButton {
    text: &'static str,
    family: &'static str,
    /// Size in interface pixels at 100 %.
    size: f32,
    weight: u16,
    italic: bool,
    underline: bool,
    decor: Decor,
}

/// What is drawn with a [`GlyphButton`]'s letter.
#[derive(Clone, Copy, PartialEq)]
enum Decor {
    None,
    /// A line through the middle.
    Strike,
    /// A small index digit below / above.
    Sub,
    Sup,
    /// A small accent triangle pointing up / down at the top right.
    Grow,
    Shrink,
    /// A colour bar under the letter (the colour the button applies).
    Bar(Rgba),
    /// The letter outlined in blue (text effects).
    Effects,
}

impl GlyphButton {
    fn font(&self, size: f32) -> Font<'static> {
        Font {
            family: self.family,
            size,
            weight: self.weight,
            italic: self.italic,
            underline: self.underline,
        }
    }
}

const GLYPH_BUTTONS: [(&str, GlyphButton); 11] = [
    (
        "format.growStep",
        GlyphButton {
            text: "A",
            family: "Segoe UI",
            size: 18.0,
            weight: 400,
            italic: false,
            underline: false,
            decor: Decor::Grow,
        },
    ),
    (
        "format.shrinkStep",
        GlyphButton {
            text: "A",
            family: "Segoe UI",
            size: 15.0,
            weight: 400,
            italic: false,
            underline: false,
            decor: Decor::Shrink,
        },
    ),
    (
        "format.bold",
        GlyphButton {
            text: "B",
            family: "Segoe UI",
            size: 18.0,
            weight: 700,
            italic: false,
            underline: false,
            decor: Decor::None,
        },
    ),
    (
        "format.italic",
        GlyphButton {
            text: "I",
            family: "Georgia",
            size: 18.0,
            weight: 400,
            italic: true,
            underline: false,
            decor: Decor::None,
        },
    ),
    (
        "format.underline",
        GlyphButton {
            text: "U",
            family: "Segoe UI",
            size: 18.0,
            weight: 400,
            italic: false,
            underline: true,
            decor: Decor::None,
        },
    ),
    (
        "format.strike",
        GlyphButton {
            text: "abc",
            family: "Segoe UI",
            size: 13.0,
            weight: 400,
            italic: false,
            underline: false,
            decor: Decor::Strike,
        },
    ),
    (
        "format.subscript",
        GlyphButton {
            text: "x",
            family: "Segoe UI",
            size: 17.0,
            weight: 600,
            italic: false,
            underline: false,
            decor: Decor::Sub,
        },
    ),
    (
        "format.superscript",
        GlyphButton {
            text: "x",
            family: "Segoe UI",
            size: 17.0,
            weight: 600,
            italic: false,
            underline: false,
            decor: Decor::Sup,
        },
    ),
    (
        "format.color",
        GlyphButton {
            text: "A",
            family: "Segoe UI",
            size: 17.0,
            weight: 400,
            italic: false,
            underline: false,
            decor: Decor::Bar(Rgba(0xff, 0, 0, 255)),
        },
    ),
    (
        "view.formattingMarks",
        GlyphButton {
            text: "\u{b6}",
            family: "Segoe UI",
            size: 17.0,
            weight: 400,
            italic: false,
            underline: false,
            decor: Decor::None,
        },
    ),
    (
        "format.textEffects",
        GlyphButton {
            text: "A",
            family: "Segoe UI",
            size: 18.0,
            weight: 700,
            italic: false,
            underline: false,
            decor: Decor::Effects,
        },
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed;
    impl TextMeasure for Fixed {
        fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
            (
                text.chars().count() as f32 * style.size * 0.55,
                style.size * 1.33,
            )
        }
    }

    #[test]
    fn every_menu_button_anchors_its_menu() {
        // A menu opens under its button only when the id resolves to a static id;
        // otherwise it would open in the window's top-left corner.
        let ribbon = Ribbon::new();
        for tab in &ribbon.tabs {
            for g in &tab.groups {
                for item in g.large.iter().chain(g.rows.iter().flatten()) {
                    if let Item::Button(id) | Item::Large(id) | Item::Labeled(id) = item {
                        if crate::catalog::is_menu(id) {
                            assert_eq!(crate::commands::static_id(id), *id, "{id}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn gallery_previews_fit_wide_fonts_without_losing_vietnamese() {
        struct Wide;
        impl TextMeasure for Wide {
            fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
                Fixed.measure(text, style)
            }
            fn measure_font(&self, text: &str, font: &Font<'_>) -> (f32, f32) {
                let width = match font.family {
                    "wide" => 25.0,
                    "extra-wide" => 40.0,
                    "oversize" => font.size * 5.0,
                    _ => 5.0,
                };
                (text.chars().count() as f32 * width, font.size)
            }
        }
        let make = |family: &str| StyleEntry {
            id: family.into(),
            name: family.into(),
            kind: "paragraph",
            quick: true,
            preview: bo_engine::gallery::StylePreview {
                font: family.into(),
                size: 16.0,
                bold: false,
                italic: false,
                underline: false,
                color: "000000".into(),
            },
            ui_priority: None,
            recommended: true,
            in_use: true,
            linked: None,
            based_on: None,
            is_default: false,
        };
        let styles = [
            make("regular"),
            make("wide"),
            make("extra-wide"),
            make("oversize"),
        ];
        let mut ribbon = Ribbon::new();
        ribbon.layout(&Wide, &Strings::load("en-US"), 1400.0, 1.0, 0.0);
        ribbon.measure_previews(&Wide, &styles);
        assert_eq!(ribbon.previews[0].0, "AaĐđ");
        assert_eq!(ribbon.previews[1].0, "AĐ");
        assert_eq!(ribbon.previews[2].0, "Đ");
        assert_eq!(ribbon.previews[3], ("Đ", 14.0));
    }

    #[test]
    fn ribbon_controls_follow_the_ribbon_top_at_each_scale() {
        let strings = Strings::load("vi-VN");
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut ribbon = Ribbon::new();
            ribbon.layout(&Fixed, &strings, 3000.0, scale, 0.0);
            let controls = [
                RibbonHit::File,
                RibbonHit::Tab(0),
                RibbonHit::FontBox,
                RibbonHit::Command("edit.paste"),
                RibbonHit::StylesMore,
            ];
            let before: Vec<_> = controls
                .iter()
                .map(|&h| ribbon.rect_of(h).unwrap())
                .collect();
            let offset = 57.0 * scale;
            ribbon.layout(&Fixed, &strings, 3000.0, scale, offset);
            for (hit, original) in controls.iter().zip(before) {
                let rect = ribbon.rect_of(*hit).unwrap();
                assert_eq!(rect[1], original[1] + offset);
                assert_eq!(
                    ribbon.hit(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0),
                    Some(*hit)
                );
                assert!(rect[1] >= ribbon.top() && rect[1] + rect[3] <= ribbon.bottom());
            }
        }
    }

    #[test]
    fn gallery_compacts_before_hiding_later_commands() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut ribbon = Ribbon::new();
                ribbon.layout(&Fixed, &strings, 4000.0, scale, 40.0);
                let full_end = ribbon.rect_of(RibbonHit::Command("edit.replace")).unwrap();
                let width = full_end[0] + full_end[2] + 8.0 * scale
                    - 2.0 * (ribbon.px(78.0) + ribbon.px(2.0));
                ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                let compact_end = ribbon.rect_of(RibbonHit::Command("edit.replace")).unwrap();
                assert!(
                    compact_end[0] + compact_end[2] <= width,
                    "{locale} at {scale}"
                );
                assert!(ribbon.rect_of(RibbonHit::Style(TILES - 1)).is_none());
                let more = ribbon.rect_of(RibbonHit::StylesMore).unwrap();
                assert!(more[0] + more[2] <= width);
                assert_eq!(
                    ribbon.hit(more[0] + more[2] / 2.0, more[1] + more[3] / 2.0),
                    Some(RibbonHit::StylesMore)
                );
            }
        }
    }

    #[test]
    fn narrow_ribbon_scrolls_to_last_command_and_back() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut ribbon = Ribbon::new();
                let width = 480.0 * scale;
                ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                assert!(ribbon.scroll_max > 0.0);
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::ScrollRight).unwrap();
                while ribbon.scroll < ribbon.scroll_max {
                    assert!(ribbon.press(x + w / 2.0, y + h / 2.0));
                    assert_eq!(
                        ribbon.release(x + w / 2.0, y + h / 2.0).0,
                        Some(RibbonHit::ScrollRight)
                    );
                    ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                }
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::Command("edit.replace")).unwrap();
                assert_eq!(
                    ribbon.hit(x + w / 2.0, y + h / 2.0),
                    Some(RibbonHit::Command("edit.replace"))
                );
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::ScrollLeft).unwrap();
                while ribbon.scroll > 0.0 {
                    assert!(ribbon.press(x + w / 2.0, y + h / 2.0));
                    ribbon.release(x + w / 2.0, y + h / 2.0);
                    ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                }
                assert_eq!(ribbon.hit(x + w / 2.0, y + h / 2.0), None);
                ribbon.layout(&Fixed, &strings, 4000.0, scale, 40.0);
                assert!(ribbon.content_clip.is_none());
                assert_eq!(ribbon.scroll, 0.0);
            }
        }
    }

    #[test]
    fn narrow_tabs_keep_their_last_command_reachable() {
        let strings = Strings::load("vi-VN");
        let mut ribbon = Ribbon::new();
        for tab in 0..ribbon.tabs.len() {
            let id = ribbon.tabs[tab]
                .groups
                .iter()
                .rev()
                .flat_map(|g| g.rows.iter().rev().flatten().chain(g.large.iter().rev()))
                .find_map(|item| match item {
                    Item::Button(id) | Item::Large(id) | Item::Labeled(id) => Some(*id),
                    _ => None,
                })
                .unwrap();
            ribbon.active = tab;
            ribbon.scroll = 0.0;
            ribbon.layout(&Fixed, &strings, 480.0, 1.0, 40.0);
            for _ in 0..60 {
                if ribbon.scroll >= ribbon.scroll_max {
                    break;
                }
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::ScrollRight).unwrap();
                ribbon.press(x + w / 2.0, y + h / 2.0);
                ribbon.release(x + w / 2.0, y + h / 2.0);
                ribbon.layout(&Fixed, &strings, 480.0, 1.0, 40.0);
            }
            assert_eq!(ribbon.scroll, ribbon.scroll_max, "tab {tab}");
            let [x, y, w, h] = ribbon.rect_of(RibbonHit::Command(id)).unwrap();
            assert_eq!(
                ribbon.hit(x + w / 2.0, y + h / 2.0),
                Some(RibbonHit::Command(id)),
                "tab {tab}: {id}"
            );
        }
    }

    #[test]
    fn scrolling_reveals_every_ribbon_command_in_full() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for logical_width in [320.0, 480.0] {
                    let mut ribbon = Ribbon::new();
                    for tab in 0..ribbon.tabs.len() {
                        let ids: Vec<_> = ribbon.tabs[tab]
                            .groups
                            .iter()
                            .flat_map(|group| group.large.iter().chain(group.rows.iter().flatten()))
                            .filter_map(|item| match item {
                                Item::Button(id) | Item::Large(id) | Item::Labeled(id) => Some(*id),
                                _ => None,
                            })
                            .collect();
                        ribbon.active = tab;
                        ribbon.scroll = 0.0;
                        ribbon.layout(&Fixed, &strings, logical_width * scale, scale, 40.0);
                        let mut seen = std::collections::HashSet::new();
                        for _ in 0..60 {
                            for id in &ids {
                                if let Some([x, y, w, h]) = ribbon.rect_of(RibbonHit::Command(id)) {
                                    if ribbon.hit(x + w / 2.0, y + h / 2.0)
                                        == Some(RibbonHit::Command(id))
                                    {
                                        seen.insert(*id);
                                    }
                                }
                            }
                            if ribbon.scroll >= ribbon.scroll_max {
                                break;
                            }
                            let [x, y, w, h] = ribbon.rect_of(RibbonHit::ScrollRight).unwrap();
                            ribbon.press(x + w / 2.0, y + h / 2.0);
                            ribbon.release(x + w / 2.0, y + h / 2.0);
                            ribbon.layout(&Fixed, &strings, logical_width * scale, scale, 40.0);
                        }
                        for id in ids {
                            assert!(
                                seen.contains(id),
                                "{locale}, width {logical_width}, tab {tab}, scale {scale}: {id}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn narrow_tab_strip_reaches_and_selects_last_tab() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut ribbon = Ribbon::new();
                let width = 480.0 * scale;
                ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                assert!(ribbon.tab_scroll_max > 0.0);
                let file = ribbon.rect_of(RibbonHit::File).unwrap();
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::TabScrollRight).unwrap();
                for _ in 0..20 {
                    if ribbon.tab_scroll >= ribbon.tab_scroll_max {
                        break;
                    }
                    assert!(ribbon.press(x + w / 2.0, y + h / 2.0));
                    ribbon.release(x + w / 2.0, y + h / 2.0);
                    ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                }
                assert_eq!(ribbon.tab_scroll, ribbon.tab_scroll_max);
                assert_eq!(ribbon.rect_of(RibbonHit::File), Some(file));
                let last = ribbon.tabs.len() - 1;
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::Tab(last)).unwrap();
                assert_eq!(
                    ribbon.hit(x + w / 2.0, y + h / 2.0),
                    Some(RibbonHit::Tab(last))
                );
                ribbon.press(x + w / 2.0, y + h / 2.0);
                ribbon.release(x + w / 2.0, y + h / 2.0);
                ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                assert_eq!(ribbon.active, last);
                assert!(ribbon.tab_scroll > 0.0);
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::TabScrollLeft).unwrap();
                for _ in 0..20 {
                    if ribbon.tab_scroll == 0.0 {
                        break;
                    }
                    ribbon.press(x + w / 2.0, y + h / 2.0);
                    ribbon.release(x + w / 2.0, y + h / 2.0);
                    ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                }
                assert_eq!(ribbon.tab_scroll, 0.0);
                ribbon.layout(&Fixed, &strings, 4000.0, scale, 40.0);
                assert!(ribbon.tab_clip.is_none());
                ribbon.layout(&Fixed, &strings, width, scale, 40.0);
                let [x, y, w, h] = ribbon.rect_of(RibbonHit::Tab(last)).unwrap();
                assert_eq!(
                    ribbon.hit(x + w / 2.0, y + h / 2.0),
                    Some(RibbonHit::Tab(last))
                );
            }
        }
    }

    #[test]
    fn scrolling_reveals_every_tab_in_full() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for logical_width in [320.0, 480.0] {
                    let mut ribbon = Ribbon::new();
                    ribbon.layout(&Fixed, &strings, logical_width * scale, scale, 40.0);
                    let mut seen = std::collections::HashSet::new();
                    for _ in 0..30 {
                        for tab in 0..ribbon.tabs.len() {
                            if let Some([x, y, w, h]) = ribbon.rect_of(RibbonHit::Tab(tab)) {
                                if ribbon.hit(x + w / 2.0, y + h / 2.0) == Some(RibbonHit::Tab(tab))
                                {
                                    seen.insert(tab);
                                }
                            }
                        }
                        if ribbon.tab_scroll >= ribbon.tab_scroll_max {
                            break;
                        }
                        let [x, y, w, h] = ribbon.rect_of(RibbonHit::TabScrollRight).unwrap();
                        ribbon.press(x + w / 2.0, y + h / 2.0);
                        ribbon.release(x + w / 2.0, y + h / 2.0);
                        ribbon.layout(&Fixed, &strings, logical_width * scale, scale, 40.0);
                    }
                    assert_eq!(
                        seen.len(),
                        ribbon.tabs.len(),
                        "{locale}, width {logical_width}, scale {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_ribbon_button_does_something() {
        let ribbon = Ribbon::new();
        let mut icons = Icons::load();
        crate::doc_tools::install_icons(&mut icons);
        crate::doc_r3_menus::install_icons(&mut icons);
        crate::doc_r4_menus::install_icons(&mut icons);
        crate::doc_r4_fit::install_icons(&mut icons);
        crate::doc_tabs7::install_icons(&mut icons);
        crate::doc_review16::install_icons(&mut icons);
        let format = FormatState {
            section: bo_edit::SectionState {
                width: 11906,
                height: 16838,
                margin_left: 1440,
                margin_right: 1440,
                columns: 1,
                ..bo_edit::SectionState::default()
            },
            can_undo: true,
            can_redo: true,
            ..FormatState::default()
        };
        let mut strings = Strings::load("en-US");
        crate::doc_tools::install_strings(&mut strings);
        crate::doc_r3_menus::install_strings(&mut strings);
        crate::doc_r4_menus::install_strings(&mut strings);
        crate::doc_r4_fit::install_strings(&mut strings);
        crate::doc_tabs7::install_strings(&mut strings);
        crate::doc_review16::install_strings(&mut strings);
        crate::shell::r14::install(&mut icons, &mut strings);
        crate::shell::r17::install(&mut icons, &mut strings);
        crate::shell::r22::install(&mut icons, &mut strings);
        crate::shell::r23::install(&mut icons, &mut strings);
        for tab in &ribbon.tabs {
            assert!(!tab.groups.is_empty(), "{} is empty", tab.label);
            for g in &tab.groups {
                assert_ne!(strings.get(g.label), g.label, "missing label {}", g.label);
                for item in g.large.iter().chain(g.rows.iter().flatten()) {
                    if let Item::Button(id) | Item::Large(id) | Item::Labeled(id) = item {
                        assert!(
                            commands::enabled(id, &format)
                                || crate::doc_design::UNAVAILABLE.contains(id)
                                || crate::doc_r4_menus::UNAVAILABLE.contains(id)
                                || crate::doc_r4_fit::UNAVAILABLE.contains(id)
                                || crate::doc_r4_fit::ARRANGE.contains(id)
                                // Handled by DocWindow::r7_action (covered in doc_r7_tests).
                                || *id == "review.checkAccessibility",
                            "{id} has no action"
                        );
                        let glyph = GLYPH_BUTTONS.iter().any(|(g, _)| g == id);
                        assert!(glyph || icons.has(icon_of(id)), "{id} has no icon");
                        let key = format!("commands.{id}");
                        assert_ne!(strings.get(&key), key, "missing label {key}");
                    }
                }
            }
        }
    }

    #[test]
    fn controls_do_not_overlap_group_labels_in_any_tab() {
        for locale in ["vi-VN", "en-US"] {
            let strings = Strings::load(locale);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut ribbon = Ribbon::new();
                for tab in 0..ribbon.tabs.len() {
                    ribbon.active = tab;
                    ribbon.layout(&Fixed, &strings, 4000.0, scale, 50.0);
                    let label_top = ribbon
                        .placed
                        .iter()
                        .find_map(|p| match p {
                            Placed::GroupLabel(_, rect, _) => Some(rect.y),
                            _ => None,
                        })
                        .unwrap();
                    for placed in &ribbon.placed {
                        // Group settings buttons sit in the label row on purpose.
                        if let Placed::Item(
                            Item::Button(
                                "format.fontSettings"
                                | "format.paragraphSettings"
                                | "layout.pageSetup"
                                | "references.notesLauncher"
                                | "review.trackingOptions",
                            ),
                            _,
                        ) = placed
                        {
                            continue;
                        }
                        let (Placed::Item(_, rect) | Placed::Tile(_, rect) | Placed::More(rect)) =
                            placed
                        else {
                            continue;
                        };
                        assert!(
                            rect.y + rect.h <= label_top,
                            "{locale}, tab {tab}, scale {scale}"
                        );
                    }
                }
            }
        }
    }
}
