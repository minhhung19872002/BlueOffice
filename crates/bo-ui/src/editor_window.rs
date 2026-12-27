//! BlueEditor window: BlueReader's window (title bar, ribbon, document tabs, navigation panel,
//! view, status bar) with the editor's ribbon (Home, Convert, Edit, Organize, Comment, View,
//! Form, Protect, Help), a coloured title bar, a page grid to organise pages and editing tools.
//!
//! Layout, sizes and greys follow the reference desktop PDF editor by black-box comparison
//! (`docs/ui/REPORT-editor.md`); the accent colour, title bar colour and icons are our own.
use crate::dialog::{Dialog, DialogButton, DialogKind};
use crate::editor_ask29::Put29;
use crate::editor_organize::Organize;
use crate::popup::{Choice, MenuItem};
use crate::reader_view::{PdfStore, ReaderView};
use crate::reader_window::{Kind, Look, Panel, Profile, ReaderRequest, ReaderWindow, Tool};
use crate::theme::Theme;
use crate::titlebar::NcHit;
use crate::{Input, Key, Mods, Painter, TextMeasure};
use bo_pdfread::{PdfDocument, SaveOptions};
use bo_render::Rgba;

/// BlueEditor's accent: amber, distinct from BlueReader's crimson and the office apps.
pub const EDITOR_ACCENT: Rgba = Rgba(0xD9, 0x6A, 0x0B, 255);
/// Accent for text on white (WCAG 2.2 AA contrast).
const EDITOR_ACCENT_TEXT: Rgba = Rgba(0xA8, 0x4A, 0x05, 255);
/// Title bar: a deep slate blue of our own (the reference's brand colour is not used).
pub const EDITOR_TITLE: Rgba = Rgba(0x2F, 0x3E, 0x5C, 255);

/// Ribbon tabs after File.
pub(crate) const TABS: [&str; 11] = [
    "pdfReader.tabs.home",
    "pdfEditor.tabs.convert",
    "pdfEditor.tabs.edit",
    "pdfEditor.tabs.organize",
    "pdfReader.tabs.comment",
    "pdfReader.tabs.view",
    "pdfEditor.tabs.form",
    "pdfEditor.tabs.protect",
    // Round 11: the reference's Share tab.
    "pdfEditor11.tabShare",
    // Round 18: the reference's Accessibility tab.
    "pdfEditor18.tab",
    "pdfReader.tabs.help",
];
/// Index of the Organize tab in [`TABS`].
pub(crate) const TAB_ORGANIZE: usize = 3;

/// Ribbon items of tab `tab` (an index into the tabs after File).
pub(crate) fn ribbon_items(tab: usize) -> Vec<(&'static str, Kind)> {
    ribbon(tab)
}

#[allow(clippy::too_many_lines)]
fn ribbon(tab: usize) -> Vec<(&'static str, Kind)> {
    use Kind::{Big, Row, Sep, Small};
    let common = [
        ("tool.hand", Big("hand", "pdfReader.hand", false)),
        // The reference's Select has a menu: text and images, or comments (the editor's own
        // command: the reader's `tool.select` has none).
        ("ed.selectMenu", Big("select", "pdfReader.select", true)),
    ];
    let mut v: Vec<(&'static str, Kind)> = common.to_vec();
    match tab {
        // The reference's Home tab (SnapShot is BlueReader's); From Scanner and Quick
        // Recognition are shown disabled so the groups keep their places.
        0 => v.extend([
            ("home.snapshot", Big("snapshot", "pdfHome.snapshot", false)),
            (
                "ed.clipboard",
                Big("clipboard", "pdfEditor.clipboard", true),
            ),
            ("ed.bookmark", Big("bookmark", "pdfEditor.bookmark", false)),
            ("sep1", Sep),
            ("menu.zoom", Big("zoom", "pdfReader.zoom", true)),
            ("menu.fit", Big("fit", "pdfEditor.pageFitOption", true)),
            ("view.reflow", Big("reflow", "pdfView.reflow", false)),
            ("menu.rotate", Big("rotate", "pdfReader.rotateView", true)),
            ("sep2", Sep),
            (
                "ed.editText",
                Big("edEditText", "pdfEditor.editText", false),
            ),
            (
                "ed.editObjectMenu",
                Big("editObject", "pdfEditor.editObject", true),
            ),
            ("sep3", Sep),
            // The same Typewriter as the Comment tab's: typed in place (`editor_typewriter`).
            (
                "cm.typewriter",
                Big("typewriter", "pdfReader.typewriter", false),
            ),
            (
                "tool.highlight",
                Big("highlight", "pdfReader.highlight", false),
            ),
            ("sep4", Sep),
            (
                "org.rotateMenu",
                Big("edRotatePages", "pdfEditor.rotatePages", true),
            ),
            (
                "org.insertMenu",
                Big("edInsertPage", "pdfEditor.insert", true),
            ),
            ("sep5", Sep),
            ("ed.scanner", Big("scanner", "pdfEditor.fromScanner", true)),
            ("ed.ocr", Big("ocr", "pdfEditor.quickRecognition", false)),
            ("sep6", Sep),
            ("form.fill", Big("fillSign", "pdfEditor.fillSign", false)),
            // The reference closes the last group with a separator too.
            ("sep7", Sep),
        ]),
        // The reference's Convert tab.
        1 => v.extend([
            ("sep1", Sep),
            ("conv.create", Big("createPdf", "pdfEditor.fromFiles", true)),
            (
                "conv.scanner",
                Big("scanner", "pdfEditor.fromScanner", true),
            ),
            (
                "conv.clipboard",
                Big("fromClipboard", "pdfEditor.fromClipboard", false),
            ),
            ("conv.web", Big("fromWeb", "pdfEditor.fromWebPage", false)),
            ("conv.form", Big("formPdf", "pdfEditor.formFromFile", true)),
            (
                "conv.portfolio",
                Big("portfolio", "pdfEditor.portfolio", true),
            ),
            ("conv.combine", Big("combine", "pdfEditor.combine", false)),
            ("conv.blank", Big("blankPage", "pdfEditor.blank", false)),
            (
                "conv.templateMenu",
                Big("template", "pdfEditor.fromTemplate", false),
            ),
            ("sep2", Sep),
            (
                "conv.exportImages",
                Big("exportImages", "pdfEditor.exportImages", false),
            ),
            ("sep3", Sep),
            (
                "conv.officeMenu",
                Big("toOffice", "pdfEditor.toOffice", true),
            ),
            ("conv.imageMenu", Big("toImage", "pdfEditor.toImage", true)),
            ("conv.html", Big("toHtml", "pdfEditor.toHtml", false)),
            ("conv.otherMenu", Big("toOther", "pdfEditor.toOther", true)),
            ("sep4", Sep),
            (
                "conv.ocr",
                Big("recognizeText", "pdfEditor.recognizeText", true),
            ),
            (
                "conv.quickOcr",
                Big("ocr", "pdfEditor.quickRecognition", false),
            ),
            (
                "conv.suspect",
                Big("suspect", "pdfEditor.suspectResults", true),
            ),
            ("sep5", Sep),
            (
                "conv.preflight",
                Big("preflight", "pdfEditor.preflight", false),
            ),
            ("sep6", Sep),
        ]),
        2 => v.extend(crate::editor_format::edit_tab_items()),
        // The reference's Organize tab: row buttons in two columns of three.
        TAB_ORGANIZE => v.extend([
            ("sep1", Sep),
            (
                "org.insertMenu",
                Big("insertPage", "pdfEditor.insert", true),
            ),
            ("org.delete", Big("deletePage", "pdfEditor.delete", false)),
            (
                "org.extract",
                Big("extractPage", "pdfEditor.extract", false),
            ),
            (
                "org.reverse",
                Big("reversePages", "pdfEditor.reverse", false),
            ),
            (
                "org.rearrange",
                Big("rearrange", "pdfEditor.rearrange", false),
            ),
            ("org.move", Row("movePages", "pdfEditor.move", false)),
            (
                "org.duplicate",
                Row("duplicatePages", "pdfEditor.duplicate", false),
            ),
            (
                "org.replace",
                Row("replacePages", "pdfEditor.replace", false),
            ),
            ("org.split", Row("splitPages", "pdfEditor.split", false)),
            ("org.swap", Row("swapPages", "pdfEditor.swap", false)),
            (
                "org.interleave",
                Row("interleave", "pdfEditor.interleave", false),
            ),
            ("sep2", Sep),
            (
                "org.rotateMenu",
                Big("edRotatePages", "pdfEditor.rotatePages", true),
            ),
            ("org.crop", Big("cropPages", "pdfEditor.cropPages", false)),
            (
                "org.resize",
                Big("resizePages", "pdfEditor.resizePages", false),
            ),
            ("sep3", Sep),
            ("org.flatten", Big("flatten", "pdfEditor.flatten", false)),
            ("sep4", Sep),
            (
                "org.watermark",
                Big("watermark", "pdfEditor.watermark", true),
            ),
            (
                "org.background",
                Big("background", "pdfEditor.background", true),
            ),
            (
                "org.headerFooter",
                Big("headerFooter", "pdfEditor.headerFooter", true),
            ),
            ("org.bates", Big("bates", "pdfEditor.bates", true)),
            (
                "org.pageNumbers",
                Big("pageNumbers", "pdfEditor.pageNumbers", false),
            ),
            ("sep5", Sep),
        ]),
        // The reference's Comment tab: text markup as a 3 × 2 grid, row buttons for the
        // drawing tools, stamps and comment data.
        4 => v.extend([
            ("sep1", Sep),
            ("tool.highlight", Small("highlight")),
            ("tool.strikeout", Small("strikeout")),
            ("tool.squiggly", Small("squiggly")),
            ("comment.replace", Small("replaceText")),
            ("tool.underline", Small("underline")),
            ("comment.insert", Small("insertText")),
            ("sep2", Sep),
            ("tool.note", Big("note", "pdfReader.note", false)),
            ("cm.file", Big("fileAttach", "pdfEditor.file", false)),
            ("sep3", Sep),
            (
                "cm.typewriter",
                Big("typewriter", "pdfReader.typewriter", false),
            ),
            ("tool.textbox", Big("textbox", "pdfEditor11.textbox", false)),
            ("cm.callout", Big("callout", "pdfEditor.callout", false)),
            ("sep4", Sep),
            ("cm.drawing", Big("drawing", "pdfEditor.drawing", true)),
            ("cm.pencil", Big("pencil", "pdfEditor.pencil", false)),
            ("comment.eraser", Big("eraser", "pdfComment.eraser", false)),
            ("sep5", Sep),
            (
                "comment.areaHighlight",
                Big("areaHighlight", "pdfComment.areaHighlight", false),
            ),
            (
                "comment.searchHighlight",
                Big("searchHighlight", "pdfComment.searchHighlight", false),
            ),
            ("sep6", Sep),
            ("cm.measure", Big("measure", "pdfDraw.measure", true)),
            (
                "cm.calculator",
                Big("calculator", "pdfEditor.calculator", false),
            ),
            ("sep7", Sep),
            ("cm.stamp", Big("stamp", "pdfEditor.stamp", true)),
            (
                "cm.createMenu",
                Big("createStamp", "pdfEditor.createStamp", true),
            ),
            ("sep8", Sep),
            ("cm.summary", Big("summary", "pdfEditor.summarize", false)),
            (
                "cm.import",
                Big("importComments", "pdfComment.import", false),
            ),
            (
                "cm.exportMenu",
                Big("exportComments", "pdfComment.export", true),
            ),
            (
                "comment.fdfMail",
                Big("mailComment", "pdfComment12.fdfMail", false),
            ),
            // Holds the Comments List, whose panel also has its navigation icon.
            (
                "menu.commentOptions",
                Big("commentOptions", "pdfComment12.manage", true),
            ),
            ("comment.keep", Big("pin", "pdfComment12.keep", false)),
            ("sep10", Sep),
        ]),
        // The reference editor's View tab: Read Mode, Reflow, Reverse View, Night Mode, Text
        // Viewer | Rotate View, Toggle Ruler | page display | AutoScroll | Page Transitions |
        // Read | Compare, Word Count | View Setting.
        5 => v.extend([
            ("sep1", Sep),
            ("view.readMode", Big("readMode", "pdfExtra.readMode", false)),
            ("view.reflow", Big("reflow", "pdfView.reflow", false)),
            ("view.reverse", Big("reverseView", "pdfView.reverse", false)),
            ("view.night", Big("night", "pdfView.night", false)),
            (
                "view.textViewer",
                Big("textViewer", "pdfView.textViewer", false),
            ),
            ("sep2", Sep),
            ("menu.rotate", Big("rotate", "pdfReader.rotateView", true)),
            ("sep2b", Sep),
            ("view.rulers", Big("ruler", "pdfEditor.toggleRuler", false)),
            ("sep3", Sep),
            ("view.single", Small("single")),
            ("view.contFacing", Small("contFacing")),
            ("view.continuous", Small("continuous")),
            ("view.cover", Small("cover")),
            ("view.facing", Small("facing")),
            ("menu.split", Small("split")),
            ("sep4", Sep),
            (
                "view.autoScroll",
                Big("autoScroll", "pdfView.autoScroll", false),
            ),
            ("sep5", Sep),
            (
                "view.transitions",
                Big("transitions", "pdfEditor.pageTransitions", false),
            ),
            ("sep5b", Sep),
            (
                "menu.assistant",
                Big("assistant", "pdfView12.assistant", true),
            ),
            ("sep6", Sep),
            ("menu.read", Big("read", "pdfView.read", true)),
            ("sep7", Sep),
            ("view.compare", Big("compare", "pdfEditor.compare", false)),
            (
                "view.wordCount",
                Big("wordCount", "pdfView.wordCount", false),
            ),
            ("sep8", Sep),
            (
                "menu.viewSetting",
                Big("viewSetting", "pdfView.viewSetting", true),
            ),
            ("sep9", Sep),
        ]),
        6 => v.extend(crate::editor_design::form_tab_items()),
        // The reference's Protect tab (round 10 grouping; Sensitivity labels are not offered).
        7 => v.extend(crate::editor_prot10::protect_tab_items()),
        // Round 9: the contextual Combine Files tab.
        8 => v.extend(crate::editor_share11::share_tab_items()),
        9 => {
            // The reference shows no Hand / Select here.
            v.clear();
            v.extend(crate::editor_check18::access_tab_items());
        }
        n if n == TABS.len() => v = crate::editor_combine9::ribbon_items(),
        _ => {
            v.clear();
            v.extend(crate::editor_r14::help_items14());
        }
    }
    v
}

fn profile() -> Profile {
    Profile {
        app: "BlueEditor",
        tabs: TABS.to_vec(),
        items: ribbon,
        file_menu: vec![
            ("file.open", "pdfReader.open"),
            ("file.create", "pdfEditor.fromFiles"),
            ("file.merge", "pdfEditor.combine"),
            ("file.save", "pdfReader.save"),
            ("file.saveAs", "pdfReader.saveAs"),
            ("file.optimize", "pdfEditor.optimize"),
            ("file.print", "pdfReader.print"),
            ("file.close", "pdfReader.close"),
        ],
        title_band: Some(EDITOR_TITLE),
        app_icon: "appEditor",
        look: LOOK,
    }
}

/// Sizes and greys of the reference desktop PDF editor at 125 % (pixels / 1.25):
/// title bar 45 px, ribbon to the line at 180 px, buttons 92 px high with 36 px icons and
/// 17 px labels, document tabs 44 px, status bar 44 px, white chrome with #E0E0E0 lines,
/// canvas #F0F0F0, pressed #E2E2E2 (`docs/ui/REPORT-editor.md`).
const LOOK: Look = Look {
    title_h: 36.0,
    ribbon_bottom: 144.0,
    doc_tabs_h: 35.2,
    status_h: 36.0,
    tab_h: 25.6,
    tab_gap_first: 24.0,
    tab_gap: 25.6,
    underline_up: 4.8,
    body_h: 73.6,
    // Round 18: 1.25 px lines, 30 px of ink.
    icon: 31.2,
    icon_y: 3.6,
    label: 16.2,
    label_y: 36.0,
    quick_x: 54.8,
    quick_step: 28.0,
    title_center: true,
    search_in_tabs: Some([38.4, 40.0, 90.4, 22.4]),
    doc_tab_w: 150.4,
    chrome: Rgba(255, 255, 255, 255),
    edge: Rgba(224, 224, 224, 255),
    canvas: Rgba(240, 240, 240, 255),
    nav_bg: Rgba(255, 255, 255, 255),
    pressed: Rgba(226, 226, 226, 255),
    hover: Rgba(236, 236, 236, 255),
    strip_bg: Rgba(255, 255, 255, 255),
    wrap_words: true,
    search_hint: "pdfEditor.find",
    strip: Rgba(226, 226, 226, 255),
    strip_lines: true,
    box_edge: Rgba(224, 224, 224, 255),
    status_font: 16.0,
    body_gap: 4.0,
    // Reference: status bar 45 px, boxes 28 px high 4 px below its edge (125 %).
    status_box_h: 22.4,
    status_box_top: Some(3.2),
    icon_stroke: 0.77,
    // Reference at 125 % with 110 % text: labels 9 % narrower than BlueReader's, buttons the
    // label plus 18 px, at least 49 px, side by side; 1 px before a separator, 8 px after
    // (Edit tab: Hand 14–65, Edit Text 131–179, separators at 123 and 470).
    big_pad: 13.1,
    big_min: 40.0,
    big_gap: 0.0,
    sep_space: (0.8, 5.8),
    // "Edit Object▾": the arrow widens the button (reference 180–248 for a 44 px label).
    arrow_w: 6.4,
    // One-line labels: about 12 px between neighbouring labels (Home: Select 111 →
    // SnapShot 123, Clipboard 270 → Bookmark 281).
    big_pad_one: 9.6,
    tab_font: 16.0,
    tab_ink: Rgba(96, 96, 96, 255),
    underline_out: 3.2,
    label_ink: Rgba(34, 34, 34, 255),
    sep: Rgba(224, 224, 224, 255),
    title_font: (16.0, false),
    title_ink: None,
    doc_tab_font: 15.0,
    doc_tab_bold: true,
    start_tab_w: 133.6,
    tab_idle: Rgba(255, 255, 255, 255),
    framed: false,
};

/// Editor tool that takes the document area's pointer input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTool {
    /// Select and edit text runs.
    Text,
    /// Select, move, resize and delete objects (text blocks, images, paths).
    Object,
    /// Click to place a new text block.
    AddText,
    /// Drag a redaction mark.
    Redact,
}

/// What a dialog of the editor asks.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ask {
    Split,
    Password,
    OpenPassword(std::path::PathBuf),
    /// The permissions password, for the command that needs it.
    Owner(String),
}

/// Window contents of BlueEditor.
pub struct EditorWindow {
    pub(crate) r: ReaderWindow,
    pub(crate) org: Organize,
    pub(crate) tool: Option<EditTool>,
    pub(crate) dialog: Option<(Dialog, Ask)>,
    pub(crate) requests: Vec<ReaderRequest>,
    /// Panel shown before the page grid hid it.
    panel_before: Option<Panel>,
    /// Pointer position (window pixels).
    pub(crate) pointer: (f32, f32),
    /// Edit Text / Edit Object / Add Text state.
    pub(crate) edit: crate::editor_edit::Editing,
    /// Format pane hit boxes; the pane was closed with its close box.
    pub(crate) pane: crate::editor_format::FormatPane,
    /// Look of text markup and notes in the pane (round 16).
    pub(crate) f16: crate::editor_format16::Format16,
    pub(crate) strip15: bool,
    /// Comment tools and the properties of new comments.
    pub(crate) comment: crate::editor_comment::CommentState,
    /// Typewriter text being typed on the page.
    pub(crate) tw: Option<crate::editor_typewriter::TwDraft>,
    /// The Accounting Calculator, while open.
    pub(crate) calc14: Option<crate::editor_calc14::Calc>,
    /// Tab (its key) to close once the host saved it (Yes in the close question).
    pub(crate) close_after_save: Option<usize>,
    /// Whether the document has page bookmarks (`editor_rearrange17`).
    pub(crate) marks17: crate::editor_rearrange17::Marks17,
    /// The selected comments (round 17, `editor_multi17`).
    pub(crate) m17: crate::editor_multi17::Multi17,
    /// The More Colors dialog, while open.
    /// Fill, line style and the toolbar over the selection (`editor_look18`).
    pub(crate) c18: crate::editor_check18::Check18,
    /// Round 20: the outline dialog and the reading-order areas.
    pub(crate) t20: crate::editor_tags20::Tags20,
    pub(crate) report20: crate::editor_report20::Report20,
    pub(crate) refs35: crate::editor_refs35::Refs35Edit,
    pub(crate) clip31: Option<crate::editor_clip31::Clip31>,
    pub(crate) boxes20: crate::editor_tags20::Boxes20,
    pub(crate) area20: crate::editor_area20::Areas20,
    pub(crate) setup20: crate::editor_setup20::Setup20,
    pub(crate) p20: crate::editor_preflight20::Preflight20,
    pub(crate) k18: crate::editor_look18::Look18,
    pub(crate) colors17: Option<crate::editor_colors17::Colors17>,
    /// Round 29: what the views of a portfolio keep.
    pub(crate) folio29: crate::editor_folio29::Folio29,
    /// The save-changes question being shown.
    pub(crate) close_box: Option<crate::editor_close::CloseBox>,
    /// Tab (its key) asked about while several are closed.
    pub(crate) closing25: Option<usize>,
    /// The Page Transitions dialog (`editor_trans7`).
    pub(crate) trans: Option<crate::editor_trans7::TransDlg>,
    /// Round 8 classic dialogs (`editor_dlg8`), the top one last.
    pub(crate) form8: Vec<(crate::editor_form8::Form, crate::editor_dlg8::FormWhat)>,
    /// Round 28: files handled together, the index dialog, the Action Wizard.
    pub(crate) multi28: crate::editor_multi28::Multi28,
    pub(crate) index28: crate::editor_index28::IndexState28,
    pub(crate) embed30: crate::editor_index30::Embed30,
    pub(crate) act28: crate::editor_action28::Actions28,
    pub(crate) ask_put29: crate::editor_ask29::Ask29,
    pub(crate) policies36: crate::editor_policies36::Policies36,
    pub(crate) import37: crate::editor_import37::Import37,
    pub(crate) scan36: crate::editor_scan36::Scan36,
    pub(crate) scans38: crate::editor_scan38::Scans38,
    pub(crate) draw38: crate::editor_draw38::Draw38,
    pub(crate) split38: crate::editor_split38::Split38,
    pub(crate) ocr39: crate::editor_ocr39::Ocr39,
    /// The types of attachments were read (`editor_types36`).
    pub(crate) types_read36: bool,
    /// Password Protection permissions: print, copy, change, comment.
    pub(crate) perm8: (bool, bool, bool, bool),
    /// The Format pane shows a comment tool's properties (asked for with `cmt8.props`).
    pub(crate) comment_pane8: bool,
    /// The Format pane is open (else a collapsed strip, as the reference starts it).
    pub(crate) format_open8: bool,
    /// Saved Settings of the page design dialogs: kind (`hf`, `wm`, `bg`) → named values.
    pub(crate) presets8:
        std::collections::BTreeMap<&'static str, Vec<(String, crate::editor_dlg8b::Vals)>>,
    /// Password Protection choices kept with "Save the settings as a new policy".
    pub(crate) policy8: Option<crate::editor_dlg8b::Vals>,
    /// Picture picked as the watermark (File source).
    pub(crate) wm_image8: Option<Vec<u8>>,
    /// The presets file was read (`editor_dlg8b::presets_file`).
    pub(crate) presets_loaded8: bool,
    /// PDF Optimizer round 10 (`editor_opt10`): font lists, settings waiting for a render.
    pub(crate) opt10: crate::editor_opt10::Opt10,
    /// The Edit Object rotation handle being dragged (`editor_rot8`).
    pub(crate) rot8: Option<crate::editor_rot8::RotDrag>,
    /// Values last applied per page design kind, for Update (`editor_org9`).
    pub(crate) org9_last: std::collections::BTreeMap<&'static str, crate::editor_dlg8b::Vals>,
    /// The open page design dialog came from Update: replace that kind on OK.
    pub(crate) org9_update: Option<&'static str>,
    /// The clipboard has a picture, or text; both until the host says so.
    pub(crate) clipboard40: (bool, bool),
    /// The clipboard picture asked for is for Insert › From Clipboard.
    pub(crate) clip_insert9: bool,
    /// Files of Combine Files (`editor_combine9`).
    pub(crate) combine9: Vec<crate::editor_combine9::CombineItem>,
    /// The Combine Files tab while it is open (round 9).
    pub(crate) comb9: Option<crate::editor_combine9::Comb9>,
    /// Combine Files › Settings options (kept for the session).
    pub(crate) comb9_opts: crate::editor_combine9::CombineOpts,
    /// Converting To PDF choices (round 9).
    pub(crate) conv9_settings: crate::editor_conv9b::ConvSettings,
    /// Form field tool.
    pub(crate) design: crate::editor_design::DesignState,
    /// Field mode selection, tab order and the Properties dialog (round 11).
    pub(crate) f11: crate::editor_fields11::Fields11,
    /// Field clipboard and new-field defaults (round 12).
    pub(crate) f12: crate::editor_fields12::Fields12,
    /// File › Properties page (round 12).
    pub(crate) bsp12: crate::editor_bsprops12::BsProps12,
    /// Menus of round 26 (`editor_menus26`).
    pub(crate) m26: crate::editor_menus26::Menus26,
    /// Stamp palette and custom stamps (round 12).
    pub(crate) st12: crate::editor_stamps12::Stamps12,
    /// Add Shapes grid and the new shapes' style (round 11).
    pub(crate) s11: crate::editor_shapes11::Shapes11,
    /// Caret shown (blink phase).
    pub(crate) caret_on: bool,
    /// Forms, comments, redaction and signing state.
    pub(crate) x: crate::editor_actions::Extras,
    /// Dialog of `editor_actions`.
    pub(crate) dialog2: Option<(Dialog, crate::editor_actions::Ask2)>,
    /// Field whose option menu is open.
    /// Edit tab box tools, spelling, bookmarks, command search (`editor_tools`).
    pub(crate) tools: crate::editor_tools::ToolsState,
    /// The File page.
    pub(crate) bs: crate::editor_backstage::Backstage,
    /// File › Preferences.
    pub(crate) prefs: Prefs,
    /// Pages copied or cut in the page grid (a PDF of them), for Ctrl+V in any open document.
    pub(crate) page_clip: Option<crate::editor_marks27::PageClip>,
    /// Batch Encrypt files and passwords (`editor_five`).
    pub(crate) five: crate::editor_five::FiveState,
    /// The document this state is about (`editor_follow33`).
    pub(crate) follow33: crate::editor_follow33::Follow33,
    /// Files to replace after a Yes (`editor_replace33`).
    pub(crate) replace33: Vec<(std::path::PathBuf, Vec<u8>)>,
}

/// Preferences (File › Preferences): comment author, zoom and page display of opened
/// documents (empty: as the document asks), units of measurement.
#[derive(Debug, Clone)]
pub(crate) struct Prefs {
    pub author: String,
    pub zoom: String,
    pub layout: String,
    pub units: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            author: std::env::var("USERNAME").unwrap_or_else(|_| "BlueEditor".into()),
            zoom: String::new(),
            layout: String::new(),
            units: "mm".into(),
        }
    }
}

fn editor_theme() -> Theme {
    let mut t = Theme::light("reader");
    t.accent = EDITOR_ACCENT;
    t.accent_strong = EDITOR_ACCENT_TEXT;
    t.accent_text = EDITOR_ACCENT_TEXT;
    t
}

impl EditorWindow {
    /// An empty window (start page) in `locale`.
    pub fn new(locale: &str) -> Self {
        let mut r = ReaderWindow::with_profile(locale, profile());
        r.set_theme(editor_theme());
        r.file_backstage = true;
        // Closing a changed document asks first (`editor_close`).
        r.close_guard = true;
        Self {
            r,
            org: Organize::default(),
            tool: None,
            dialog: None,
            requests: Vec::new(),
            panel_before: None,
            pointer: (0.0, 0.0),
            edit: crate::editor_edit::Editing::default(),
            pane: crate::editor_format::FormatPane::default(),
            f16: crate::editor_format16::Format16::default(),
            strip15: false,
            comment: crate::editor_comment::CommentState::default(),
            tw: None,
            calc14: None,
            close_after_save: None,
            trans: None,
            form8: Vec::new(),
            multi28: crate::editor_multi28::Multi28::default(),
            index28: crate::editor_index28::IndexState28::default(),
            embed30: crate::editor_index30::Embed30::default(),
            act28: crate::editor_action28::Actions28::default(),
            ask_put29: crate::editor_ask29::Ask29::default(),
            policies36: crate::editor_policies36::Policies36::default(),
            import37: crate::editor_import37::Import37::default(),
            scan36: crate::editor_scan36::Scan36::default(),
            scans38: crate::editor_scan38::Scans38::default(),
            draw38: crate::editor_draw38::Draw38::default(),
            split38: crate::editor_split38::Split38::default(),
            ocr39: crate::editor_ocr39::Ocr39::default(),
            types_read36: false,
            perm8: (true, true, true, true),
            comment_pane8: false,
            format_open8: false,
            presets8: std::collections::BTreeMap::new(),
            policy8: None,
            wm_image8: None,
            presets_loaded8: false,
            opt10: crate::editor_opt10::Opt10::default(),
            rot8: None,
            org9_last: std::collections::BTreeMap::new(),
            org9_update: None,
            clip_insert9: false,
            clipboard40: (true, true),
            combine9: Vec::new(),
            comb9: None,
            comb9_opts: crate::editor_combine9::CombineOpts::default(),
            conv9_settings: crate::editor_conv9b::ConvSettings::default(),
            close_box: None,
            closing25: None,
            marks17: crate::editor_rearrange17::Marks17::default(),
            m17: crate::editor_multi17::Multi17::default(),
            c18: crate::editor_check18::Check18::default(),
            t20: crate::editor_tags20::Tags20::default(),
            report20: crate::editor_report20::Report20::default(),
            refs35: crate::editor_refs35::Refs35Edit::default(),
            clip31: None,
            boxes20: crate::editor_tags20::Boxes20::default(),
            area20: crate::editor_area20::Areas20::default(),
            setup20: crate::editor_setup20::Setup20::default(),
            p20: crate::editor_preflight20::Preflight20::default(),
            k18: crate::editor_look18::Look18::default(),
            colors17: None,
            design: crate::editor_design::DesignState::default(),
            f11: crate::editor_fields11::Fields11::default(),
            f12: crate::editor_fields12::Fields12::default(),
            bsp12: crate::editor_bsprops12::BsProps12::default(),
            m26: crate::editor_menus26::Menus26::default(),
            st12: crate::editor_stamps12::Stamps12::default(),
            s11: crate::editor_shapes11::Shapes11::default(),
            caret_on: true,
            x: crate::editor_actions::Extras::default(),
            dialog2: None,
            tools: crate::editor_tools::ToolsState::default(),
            bs: crate::editor_backstage::Backstage::default(),
            prefs: Prefs::default(),
            page_clip: None,
            five: crate::editor_five::FiveState::default(),
            folio29: crate::editor_folio29::Folio29::default(),
            follow33: crate::editor_follow33::Follow33::default(),
            replace33: Vec::new(),
        }
    }

    /// Open `doc` named `name` in a new tab.
    pub fn open(&mut self, doc: PdfDocument, name: &str, path: Option<std::path::PathBuf>) {
        self.load_types36();
        // The portfolio of the tab left waits with the others.
        self.keep_folio29();
        self.r.open(doc, name, path);
        self.follow33();
        self.portfolio_opened();
        self.apply_view_prefs();
        self.r.apply_access20();
        // The file's own first page and zoom come before the settings (reference, round 31).
        self.r.open_action13();
        self.org = Organize::default();
        self.sync();
    }

    /// Open a document made here, in no file yet ([`ReaderWindow::open_new`]).
    pub fn open_new(&mut self, mut doc: PdfDocument, name: &str) {
        doc.mark_unsaved();
        self.open(doc, name, None);
    }

    /// Recent files shown on the start page.
    pub fn set_recent(&mut self, recent: Vec<std::path::PathBuf>) {
        self.r.set_recent(recent);
    }

    /// Recent files.
    pub fn recent(&self) -> &[std::path::PathBuf] {
        self.r.recent()
    }

    /// Requests since the last call.
    pub fn take_requests(&mut self) -> Vec<ReaderRequest> {
        if self.requests.iter().any(ReaderRequest::reads_document) {
            self.tw_commit();
            self.r.commit_typed20();
        }
        let requests = std::mem::take(&mut self.requests);
        self.r.ask_name36(requests)
    }

    /// Pointer shape (see [`ReaderWindow::cursor`]).
    pub fn cursor(&self) -> u8 {
        if self.k18.picking {
            return 7; // a cross everywhere in the window
        }
        if self.organize_on() && inside(self.org.frame, self.pointer.0, self.pointer.1) {
            return 3;
        }
        match self.tool {
            Some(EditTool::Text | EditTool::AddText) if self.over_doc() => 4,
            Some(EditTool::Object | EditTool::Redact) if self.over_doc() => 0,
            _ => self.r.cursor(),
        }
    }

    fn over_doc(&self) -> bool {
        self.r.showing_doc() && inside(self.r.doc_area(), self.pointer.0, self.pointer.1)
    }

    /// Whether one of the window's dialogs is open.
    pub(crate) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
            || self.dialog2.is_some()
            || self.trans.is_some()
            || !self.form8.is_empty()
            || self.colors17.is_some()
    }

    /// Window title.
    pub fn title(&self) -> String {
        self.r.title()
    }

    /// The active document view.
    pub fn view(&self) -> Option<&ReaderView> {
        self.r.view()
    }

    /// The active document view.
    pub fn view_mut(&mut self) -> Option<&mut ReaderView> {
        self.r.view_mut()
    }

    /// File path of the active document.
    pub fn path(&self) -> Option<&std::path::Path> {
        self.r.path()
    }

    /// The active document was saved as `path`.
    pub fn set_path(&mut self, path: std::path::PathBuf) {
        self.r.set_path(path);
    }

    /// A status message.
    pub fn set_status(&mut self, s: &str) {
        self.r.set_status(s);
    }

    /// Window manager hit test.
    pub fn nc_hit(&self, x: f32, y: f32) -> NcHit {
        if self.dialog.is_some() || self.dialog2.is_some() {
            return NcHit::Client;
        }
        self.r.nc_hit(x, y)
    }

    /// The page grid is shown.
    pub fn organize_on(&self) -> bool {
        // Round 9: with the Crop Pages tool the page itself shows, to draw the crop box on.
        self.r.showing_doc()
            && self.r.ribbon_tab() == TAB_ORGANIZE
            && self.tools.tool != Some(crate::editor_tools::BoxTool::Crop)
    }

    /// The editing tool in use.
    pub fn edit_tool(&self) -> Option<EditTool> {
        self.tool
    }

    /// Selected pages of the page grid.
    pub fn selected_pages(&self) -> Vec<usize> {
        self.org.selected.iter().copied().collect()
    }

    /// Show ribbon tab `i` (an index into the tabs after File; 3 = Organize).
    pub fn show_tab(&mut self, i: usize, m: &dyn TextMeasure) {
        self.r.set_ribbon_tab(i, m);
        self.sync();
    }

    /// Cell of page `i` in the page grid (window pixels), after a layout.
    #[cfg(test)]
    pub(crate) fn grid_cell(&mut self, i: usize) -> Option<[f32; 4]> {
        let v = self.r.view()?;
        let sizes: Vec<(f32, f32)> = (0..v.page_count()).map(|k| v.page_size(k)).collect();
        self.org.layout(&sizes);
        self.org.cell(i)
    }

    /// Run a ribbon or menu command.
    pub fn run(&mut self, cmd: &str, m: &dyn TextMeasure) {
        if cmd.starts_with("tool.") {
            self.comment.tool = None;
            self.design.tool = None;
            self.tools.tool = None;
        }
        self.follow33();
        let fill_before = self.r.fill_busy33();
        self.r.run_command(cmd, m);
        self.follow33();
        self.reflow_check();
        self.drain(m);
        if self.tool_on33() && fill_before {
            self.r.drop_fill33();
        }
        self.sync();
        self.r.sync_nav20(m);
    }

    pub(crate) fn t(&self, key: &str) -> String {
        self.r.strings().get(key).to_owned()
    }

    /// File name of the active document without its extension.
    pub(crate) fn doc_stem(&self) -> String {
        self.doc_name()
    }

    pub(crate) fn push(&mut self, r: ReaderRequest) {
        self.requests.push(r);
    }

    /// Pointer position (window pixels).
    pub(crate) fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    pub(crate) fn window_size(&self) -> (f32, f32) {
        self.r.window_size()
    }

    pub(crate) fn ui_scale(&self) -> f32 {
        self.r.ui_scale()
    }

    pub(crate) fn doc_area(&self) -> [f32; 4] {
        self.r.doc_area()
    }

    pub(crate) fn showing_doc(&self) -> bool {
        self.r.showing_doc()
    }

    pub(crate) fn accent(&self) -> Rgba {
        self.r.theme().accent
    }

    /// Choose the editing tool (`None`: the reader's hand / select tools).
    pub(crate) fn set_tool(&mut self, t: Option<EditTool>) {
        self.edit.reset(self.r.view_mut());
        self.tool = t;
    }

    /// A tool of the editor's own is chosen.
    fn tool_on33(&self) -> bool {
        self.tool.is_some()
            || self.comment.tool.is_some()
            || self.design.tool.is_some()
            || self.tools.tool.is_some()
    }

    /// Put the editor's own tools down.
    pub(crate) fn put_down33(&mut self) {
        self.set_tool(None);
        self.comment.tool = None;
        self.design.tool = None;
        self.tools.tool = None;
    }

    /// Run `f` on the active document as an edit.
    pub(crate) fn doc_edit<T>(
        &mut self,
        f: impl FnOnce(&mut PdfDocument) -> Result<T, String>,
    ) -> Result<T, String> {
        let v = self.r.view_mut().ok_or("no document")?;
        f(v.doc_mut())
    }

    /// Run `f` on the active document (no edit).
    pub(crate) fn with_doc<T>(
        &mut self,
        f: impl FnOnce(&mut PdfDocument) -> Result<T, String>,
    ) -> Result<T, String> {
        self.doc_edit(f)
    }

    /// Ribbon states after a change made on the page or in a dialog.
    pub(crate) fn refresh20(&mut self) {
        self.sync();
    }

    /// The document changed: redraw it.
    pub(crate) fn after_doc_edit(&mut self) {
        self.follow33();
        self.after_edit();
    }

    /// Open a menu of `items` under window rectangle `r`.
    pub(crate) fn menu_items(&mut self, items: Vec<MenuItem>, r: [f32; 4]) {
        self.r.menu_at(items, r, "field");
    }

    pub(crate) fn doc_name(&self) -> String {
        self.r.path().and_then(|p| p.file_stem()).map_or_else(
            || "document".to_owned(),
            |s| s.to_string_lossy().into_owned(),
        )
    }

    /// The Print dialog; text being typed goes into the document first, so that it prints.
    pub fn open_print31(
        &mut self,
        printers: Vec<String>,
        default: Option<&str>,
        m: &dyn TextMeasure,
    ) {
        self.tw_commit();
        self.edit.reset(self.r.view_mut());
        self.r.open_print(printers, default, m);
    }

    pub(crate) fn handle_input(&mut self, input: Input, m: &dyn TextMeasure) -> bool {
        self.dialog_front33(&input);
        if matches!(input, Input::Tick) {
            let busy = self.busy32() || self.ocr39.busy() || !self.typing38().is_empty();
            self.r.reviews38.hold = busy;
        }
        self.edit.object_lines = self.tool == Some(EditTool::Object);
        if let Input::Move { x, y } | Input::Drag { x, y } = input {
            self.pointer = (x, y);
        }
        if matches!(input, Input::Tick) && (self.tick18() | self.tick28() | self.tick39()) {
            self.sync();
            return true;
        }
        if self.dialog.is_some() || self.dialog2.is_some() {
            return self.dialog_input(&input, m);
        }
        // The Print dialog too (round 31).
        if self.r.print_open() {
            let redraw = self.r.handle(input, m) | self.drain(m);
            self.sync();
            return redraw;
        }
        // Signing and its dialogs belong to the reader window (round 25).
        let over = crate::reader_window::pointer34(&input) && self.covered34(&input);
        if self.form8.is_empty()
            && !self.bs.open
            && (!over || self.r.dialog_open25())
            && self.r.wants25(&input)
        {
            let redraw = self.r.handle(input, m) | self.drain(m);
            self.sync();
            self.r.sync_signatures25();
            return self.r.sync_nav20(m) | redraw;
        }
        // The Fill & Sign tools and their dialogs too (round 33).
        if self.form8.is_empty()
            && !self.bs.open
            && (!over || self.r.dialog_over34())
            && self.r.wants_fill33(&input)
        {
            let redraw = self.r.handle(input, m) | self.drain(m);
            self.sync();
            return redraw;
        }
        // A press, or an open dialog of the editor, hides the ribbon tooltip (the reference
        // never shows one over its dialogs).
        if !self.form8.is_empty() || matches!(input, Input::Press { .. }) {
            self.r.hide_tip9();
        }
        if self.field_keys12(&input, m) {
            return true;
        }
        if self.close_box_input(&input)
            || self.calc14_input(&input)
            || self.trans_input(&input)
            || self.form8_input(&input)
            || self.colors17_input(&input)
            || (!over && self.rot8_input(&input))
            || self.input18(&input)
            || self.pop_input16(&input)
            || self.tint31_input(&input)
            || (!over && self.refs35_input(&input, m))
        {
            self.close_next25();
            self.r.sync_nav20(m);
            return true;
        }
        // The document tab groups: the one under the pointer gets the focus first.
        if !self.bs.open && !over {
            let moves = self.r.moves25(&input).is_some();
            if moves {
                self.tw_commit();
                self.edit.reset(self.r.view_mut());
            }
            if let Some(redraw) = self.r.route_groups25(&input, m) {
                return redraw;
            }
            if moves {
                self.sync();
            }
        }
        if !over && self.tw_input(&input, m) {
            return true;
        }
        // Keys the user chose; those of the text being typed stay its own.
        let typing = self.edit.typing.is_some() && matches!(input, Input::Key(Key::Letter(_), _));
        if self.form8.is_empty() && !self.bs.open && !typing {
            if let Some(cmd) = self.r.key_command28(&input) {
                if let crate::reader_window::OwnKey28::Run(id) = cmd {
                    self.r.press_key28(id, m);
                    self.drain(m);
                    self.sync();
                }
                return true;
            }
        }
        if let Input::Blink = input {
            if self.edit.typing.is_some() {
                self.caret_on = !self.caret_on;
                return true;
            }
        }
        if !over && self.portfolio_input(&input) {
            self.sync();
            return true;
        }
        if !over && self.combine9_input(&input, m) {
            self.sync();
            return true;
        }
        let mut redraw = false;
        let mut used = false;
        let reader_tool = self.r.current_tool();
        let reader_extra = self.r.extra_tool_on();
        let fill_before = self.r.fill_busy33();
        if self.backstage_input(&input) {
            return true;
        }
        let note = if over {
            None
        } else {
            self.notes27_input(&input, m)
        };
        if let Some(redraw) = note {
            let redraw = redraw | self.drain(m);
            self.sync();
            return redraw;
        }
        if self.shapes11_input(&input) {
            self.sync();
            return true;
        }
        if self.stamps12_input(&input) {
            self.sync();
            return true;
        }
        // The command search box keeps the keyboard while its results list is open.
        if self.tools.search_on && matches!(input, Input::Text(_) | Input::Key(..)) {
            used = self.search_input(&input);
        }
        // A ribbon group shown below its button covers the page's tools (round 21).
        if !used && !self.r.modal_open() && !self.r.fold_open21() {
            used = self.search_input(&input) || self.thumbs31_input(&input);
            if !used {
                let idle = self.idle17() && !self.f11.show && self.edit.typing.is_none();
                used = self.r.field_input27(&input, idle, m).is_some();
            }
            if !used {
                if let Input::Key(k, mods) = input {
                    used = self.key(k, mods, m);
                }
            }
            if !used && self.organize_on() {
                used = self.org_input(&input, m);
            }
            if !used {
                used = self.run29_input(&input) || self.format_input(&input);
            }
            if !used && self.comment.tool.is_some() && self.r.showing_doc() && !self.organize_on() {
                used = self.comment_input(&input);
            }
            if !used && self.design.tool.is_some() && self.r.showing_doc() && !self.organize_on() {
                used = self.fields12_input(&input)
                    || self.fields11_input(&input, m)
                    || self.design_input(&input);
            }
            if !used && self.f11.show && self.r.showing_doc() && !self.organize_on() {
                used = self.fields12_input(&input) || self.fields11_input(&input, m);
            }
            if !used && self.r.showing_doc() && !self.organize_on() {
                used = self.area20_input(&input);
            }
            if !used && self.tools.tool.is_some() && self.r.showing_doc() && !self.organize_on() {
                used = self.tools_input(&input);
            }
            if !used && self.tool.is_some() && self.r.showing_doc() && !self.organize_on() {
                used = if self.tool == Some(EditTool::Redact) {
                    self.redact_input(&input)
                } else {
                    self.edit_input(&input, m)
                };
            }
            if !used {
                used = self.multi17_input(&input, m);
            }
            if !used && self.tool.is_none() && self.r.showing_doc() && !self.organize_on() {
                if let Input::Press { x, y, count, .. } = input {
                    if inside(self.r.doc_area(), x, y) {
                        used = self.press_field_or_comment(x, y, count, m);
                    }
                }
            }
        }
        if used {
            redraw = true;
        } else {
            // The page's right-click menus (round 26) are for the hand and the select tools.
            self.r.busy26 = !self.idle17();
            if let (Input::Context { x, y }, false) = (&input, self.r.busy26 || over) {
                self.m17.sel = self.r.comment_at(*x, *y).into_iter().collect();
            }
            redraw |= self.r.handle(input, m);
            // A reader tool chosen on the ribbon (highlight, note, select…) turns the
            // editor's tools off.
            let now = self.r.current_tool();
            if (now != reader_tool && now != Tool::Hand)
                || (!reader_extra && self.r.extra_tool_on())
            {
                self.set_tool(None);
                self.comment.tool = None;
                self.design.tool = None;
                self.tools.tool = None;
            }
        }
        redraw |= self.drain(m);
        if self.r.fill_busy33() && self.tool_on33() {
            // The one chosen last stays.
            if fill_before {
                self.r.drop_fill33();
            } else {
                self.put_down33();
            }
        }
        self.close_next25();
        redraw |= self.reflow_check();
        self.sync();
        self.r.sync_signatures25();
        self.sync_report20();
        redraw |= self.r.sync_nav20(m);
        if redraw && self.edit.typing.is_some() {
            if let Some(s) = self.format_status() {
                self.r.set_status(&s);
            }
        }
        redraw
    }

    fn key(&mut self, k: Key, mods: Mods, m: &dyn TextMeasure) -> bool {
        // Clipboard while typing: copy and cut the selected text, paste plain text from
        // the host.
        if self.edit.typing.is_some() && mods.ctrl && matches!(k, Key::Letter('c' | 'x' | 'v')) {
            let sel = self
                .edit
                .typing
                .as_ref()
                .and_then(crate::editor_edit::Typing::selected_text);
            match k {
                Key::Letter('v') => self
                    .requests
                    .push(ReaderRequest::Command("host.pasteText".into())),
                _ => {
                    if let Some(s) = sel {
                        self.requests.push(ReaderRequest::Copy(s));
                        if k == Key::Letter('x') {
                            if let Some(v) = self.r.view_mut() {
                                self.edit.cut(v);
                            }
                        }
                    }
                }
            }
            self.caret_on = true;
            return true;
        }
        if self.edit.typing.is_some() && !(mods.ctrl && matches!(k, Key::Letter('s'))) {
            let used = match self.r.view_mut() {
                Some(v) => self.edit.key(v, k, mods),
                None => false,
            };
            if used {
                self.caret_on = true;
                return true;
            }
        }
        if self.object_key(k, mods) {
            return true;
        }
        if k == Key::Delete && !self.edit.selected.is_empty() && self.tool.is_some() {
            self.command("ed.delete", m);
            return true;
        }
        if k == Key::Delete && self.tool.is_none() && self.delete_comment() {
            return true;
        }
        match (k, mods.ctrl, mods.shift) {
            (Key::Letter('z'), true, false) => {
                self.undo(true);
                true
            }
            (Key::Letter('y'), true, false) | (Key::Letter('z'), true, true) => {
                self.undo(false);
                true
            }
            (Key::Escape, _, _) if self.tool.is_some() => {
                self.tool = None;
                true
            }
            _ => false,
        }
    }

    /// Undo (`back`) or redo the last edit of the active document.
    pub fn undo(&mut self, back: bool) {
        // The buttons too take the typing back letter by letter while a paragraph is open.
        if self.edit.typing_steps(back) {
            let mods = crate::Mods {
                ctrl: true,
                ..crate::Mods::default()
            };
            let key = Key::Letter(if back { 'z' } else { 'y' });
            if self
                .r
                .view_mut()
                .is_some_and(|v| self.edit.key(v, key, mods))
            {
                return;
            }
        }
        self.edit.reset(self.r.view_mut());
        let Some(v) = self.r.view_mut() else { return };
        let done = if back {
            v.doc_mut().undo()
        } else {
            v.doc_mut().redo()
        };
        if done {
            self.after_edit();
            self.recheck_report20();
        }
    }

    pub(crate) fn after_edit(&mut self) {
        self.r.document_edited37();
        let n = self.r.view().map_or(0, ReaderView::page_count);
        self.org.clamp(n);
        self.portfolio_refresh28();
    }

    /// Commands from the reader window that it does not know.
    pub(crate) fn drain(&mut self, m: &dyn TextMeasure) -> bool {
        self.follow33();
        let mut redraw = false;
        for req in self.r.take_requests() {
            match req {
                // The host's own (Paste of the page menu asks it for the clipboard).
                ReaderRequest::Command(cmd) if cmd.starts_with("host.") => {
                    self.requests.push(ReaderRequest::Command(cmd));
                }
                ReaderRequest::Command(cmd) => {
                    self.command(&cmd, m);
                    redraw = true;
                }
                other => self.requests.push(other),
            }
        }
        redraw
    }

    /// The page of the thumbnail menu, the selected pages of the grid, or the current page.
    pub(crate) fn target_pages(&self) -> Vec<usize> {
        if let Some(p) = self.m26.page.filter(|&p| p < self.page_total()) {
            let several = self.r.thumbs_chosen31();
            return if several.contains(&p) {
                several
            } else {
                vec![p]
            };
        }
        if self.organize_on() && !self.org.selected.is_empty() {
            return self.selected_pages();
        }
        // Several pages chosen in the Pages panel (round 31).
        let several = self.r.thumbs_chosen31();
        if !several.is_empty() {
            return several;
        }
        self.r
            .view()
            .map(|v| vec![v.current_page()])
            .unwrap_or_default()
    }

    pub(crate) fn insert_at(&self) -> usize {
        self.target_pages().last().map_or(0, |p| p + 1)
    }

    pub(crate) fn edit_result(&mut self, r: Result<(), String>) {
        match r {
            Ok(()) => self.after_edit(),
            Err(e) => self.r.set_status(&e),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn command(&mut self, cmd: &str, m: &dyn TextMeasure) {
        if cmd == "file.backstage" {
            if self.bs.open {
                self.close_backstage();
            } else {
                self.open_backstage();
            }
            return;
        }
        if self.r.denied35(cmd) {
            self.r.set_status(&self.t("pdfRights35.denied"));
            return;
        }
        if self.ask_owner35(cmd) {
            return;
        }
        let cmd = self.thumb_command26(cmd);
        self.area20_leave(cmd);
        if self.menus26_command(cmd)
            || self.marks27_command(cmd)
            || self.command14(cmd, m)
            || self.stamps12_command(cmd)
            || self.measure12_command(cmd)
            || self.prot10_command(cmd)
            || self.share11_command(cmd)
            || self.edit10_command(cmd)
            || self.scan36_command(cmd)
            || self.ocr39_command(cmd)
            || self.layers36_command(cmd)
            || self.org9_command(cmd)
            || self.combine9_command(cmd)
            || self.folio29_command(cmd)
            || self.file29_command(cmd)
            || self.conv9_command(cmd)
            || self.dlg8_command(cmd)
            || self.run29_command(cmd)
            || self.action(cmd, m)
            || self.search_command(cmd)
            || self.tools_command(cmd)
            || self.check18_command(cmd)
            || self.command16(cmd)
            || self.format_command(cmd)
            || self.sign_command(cmd)
            || self.comment_command(cmd)
            || self.edit_tab_command(cmd)
            || self.design_command(cmd)
            || self.fields12_command(cmd)
            || self.fields11_command(cmd)
            || self.more_command(cmd)
            || self.more2_command(cmd)
            || self.split_command(cmd)
            || self.image_command(cmd)
            || self.clip31_command(cmd)
            || self.arrange_command(cmd)
            || self.arrange17_command(cmd)
            || self.five_command(cmd)
            || self.close_tab_command(cmd)
        {
            return;
        }
        match cmd {
            "edit.undo" => self.undo(true),
            "ed.delete" => {
                if let Some(v) = self.r.view_mut() {
                    self.edit.finish_typing(Some(&mut *v));
                    self.edit.delete(v);
                }
                self.take_edit_status();
            }
            "ed.addImage" => self.requests.push(ReaderRequest::PickFile {
                purpose: "addImage".into(),
                filters: image_filters(),
            }),
            "ed.replaceImage" => self.requests.push(ReaderRequest::PickFile {
                purpose: "replaceImage".into(),
                filters: image_filters(),
            }),
            "edit.redo" => self.undo(false),
            "ed.editText" => {
                self.toggle_tool(EditTool::Text);
                // The reference shows the Edit tab while Edit Text is on.
                if self.tool == Some(EditTool::Text) && self.r.ribbon_tab() != 2 {
                    self.r.set_ribbon_tab(2, m);
                }
            }
            "ed.editObject" => self.toggle_tool(EditTool::Object),
            "ed.addText" => self.toggle_tool(EditTool::AddText),
            "prot.redact" => self.toggle_tool(EditTool::Redact),
            "tool.hand" | "tool.select" => {
                self.edit.reset(self.r.view_mut());
                self.tool = None;
                self.comment.tool = None;
                self.design.tool = None;
                self.tools.tool = None;
                self.m17.annot_tool = false;
            }
            "ed.selTextImage" => {
                self.r.set_tool(Tool::Select);
                self.m17.annot_tool = false;
            }
            // Comments are picked with a click or a frame (round 17).
            "ed.selAnnot" => {
                self.r.set_tool(Tool::Select);
                self.m17.annot_tool = true;
            }
            "org.insertMenu" => {
                let items = [
                    ("org.insertBlank", "pdfEditor.blankPage"),
                    ("org.insertFile", "pdfEditor.fromFile"),
                ];
                self.menu(&items, "org.insertMenu");
            }
            "org.rotateMenu" => {
                let items = [
                    ("org.rotateRight", "pdfEditor.rotateRight"),
                    ("org.rotateLeft", "pdfEditor.rotateLeft"),
                    ("org.rotate180", "pdfEditor.rotate180"),
                ];
                self.menu(&items, "org.rotateMenu");
            }
            "org.insertBlank" => {
                let at = self.insert_at();
                let Some(v) = self.r.view_mut() else { return };
                let (w, h) = v
                    .doc()
                    .page_info(at.saturating_sub(1))
                    .map_or((595.0, 842.0), |p| (p.width, p.height));
                let r = v.doc_mut().insert_blank_page(at, w, h);
                self.edit_result(r);
                self.org.select_range(at, at);
            }
            "org.insertFile" => self.requests.push(ReaderRequest::PickFile {
                purpose: "insert".into(),
                filters: pdf_filters(),
            }),
            "org.combine" | "conv.combine" | "file.merge" => {
                self.requests.push(ReaderRequest::PickFile {
                    purpose: "merge".into(),
                    filters: pdf_filters(),
                });
            }
            "org.delete" | "org.deleteNow" => {
                let pages = self.target_pages();
                let Some(v) = self.r.view_mut() else { return };
                let r = v.doc_mut().delete_pages(&pages);
                self.edit_result(r);
                let first = pages.first().copied().unwrap_or(0);
                self.org.select_range(first, first);
            }
            "org.rotateLeft" | "org.rotateRight" | "org.rotate180" => {
                let turns = match cmd {
                    "org.rotateLeft" => -1,
                    "org.rotateRight" => 1,
                    _ => 2,
                };
                let pages = self.target_pages();
                let Some(v) = self.r.view_mut() else { return };
                let r = v.doc_mut().rotate_pages(&pages, turns);
                self.edit_result(r);
            }
            "org.reverse" => {
                let pages = if self.org.selected.len() > 1 {
                    self.selected_pages()
                } else {
                    Vec::new()
                };
                let Some(v) = self.r.view_mut() else { return };
                let r = v.doc_mut().reverse_pages(&pages);
                self.edit_result(r);
            }
            "org.rearrange" => self.open_rearrange17(),
            "org.extract" => {
                let pages = self.target_pages();
                let name = format!("{}-{}.pdf", self.doc_name(), page_list_label(&pages));
                let Some(v) = self.r.view() else { return };
                match v.doc().extract_pages(&pages, v.doc().file_style()) {
                    Ok(bytes) => self.requests.push(ReaderRequest::SaveBytes { name, bytes }),
                    Err(e) => self.r.set_status(&e),
                }
            }
            "org.split" => self.ask(
                Ask::Split,
                "pdfEditor.split",
                vec![(self.t("pdfEditor.pagesPerFile"), "1".into())],
                m,
            ),
            "prot.password" => {
                // Passwords, what is allowed without the permissions password, AES-256.
                let mut d = Dialog::new(
                    DialogKind::Comment,
                    self.t("pdfEditor.secure"),
                    vec![
                        (self.t("pdfEditor.openPassword"), String::new()),
                        (self.t("pdfEditor.permissionsPassword"), String::new()),
                    ],
                    vec![
                        (self.t("pdfReader.ok"), DialogButton::Ok),
                        (self.t("pdfReader.cancel"), DialogButton::Cancel),
                    ],
                    Vec::new(),
                )
                .with_checks(vec![
                    (self.t("pdfEditor.allowPrint"), true),
                    (self.t("pdfEditor.allowCopy"), true),
                    (self.t("pdfEditor.allowModify"), false),
                    (self.t("pdfEditor.allowComments"), true),
                    (self.t("pdfEditor.allowAssemble"), false),
                    (self.t("pdfEditor.aes256"), true),
                ]);
                d.layout(m, self.r.window_size(), self.r.ui_scale());
                self.dialog = Some((d, Ask::Password));
            }
            "prot.removeSecurity" => {
                let Some(v) = self.r.view_mut() else { return };
                let r = v.doc_mut().set_password("", "");
                self.edit_result(r);
                self.r.set_status(&self.t("pdfEditor.securityRemoved"));
            }
            "file.saveOptimized" => {
                let name = format!("{}-optimized.pdf", self.doc_name());
                let Some(v) = self.r.view_mut() else { return };
                let opts = SaveOptions {
                    object_streams: true,
                    ..SaveOptions::default()
                };
                match v.doc().snapshot_full(opts) {
                    Ok(bytes) => self.requests.push(ReaderRequest::SaveBytes { name, bytes }),
                    Err(e) => self.r.set_status(&e),
                }
            }
            _ => {}
        }
    }

    pub(crate) fn toggle_tool(&mut self, t: EditTool) {
        self.edit.reset(self.r.view_mut());
        self.comment.tool = None;
        self.design.tool = None;
        self.tools.tool = None;
        self.tool = if self.tool == Some(t) { None } else { Some(t) };
        if self.tool.is_some() {
            self.r.set_tool(Tool::Hand);
        }
        self.x.marking = None;
    }

    pub(crate) fn menu(&mut self, items: &[(&str, &str)], id: &'static str) {
        let Some(r) = self.r.control_rect(id) else {
            return;
        };
        let items = items
            .iter()
            .map(|(cmd, key)| MenuItem {
                label: self.t(key),
                choice: Choice::Command((*cmd).to_owned()),
                checked: false,
                dim: false,
            })
            .collect();
        self.r.menu_at(items, r, id);
    }

    fn ask(&mut self, what: Ask, title: &str, fields: Vec<(String, String)>, m: &dyn TextMeasure) {
        let mut d = Dialog::new(
            DialogKind::Comment,
            self.t(title),
            fields,
            vec![
                (self.t("pdfReader.ok"), DialogButton::Ok),
                (self.t("pdfReader.cancel"), DialogButton::Cancel),
            ],
            Vec::new(),
        );
        d.layout(m, self.r.window_size(), self.r.ui_scale());
        self.dialog = Some((d, what));
    }

    fn dialog_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        if self.dialog.is_none() {
            return self.dialog2_input(input, m);
        }
        let Some((d, _)) = self.dialog.as_mut() else {
            return false;
        };
        let done = match input {
            Input::Text(s) => {
                d.text(s);
                None
            }
            Input::Key(k, mods) => d.key(*k, *mods),
            Input::Press { x, y, .. } => d.press(*x, *y),
            Input::Move { x, y } => {
                d.hover(*x, *y);
                None
            }
            Input::Resize { .. } | Input::Scale(_) => {
                self.r.handle(input.clone(), m);
                None
            }
            _ => None,
        };
        let size = self.r.window_size();
        let scale = self.r.ui_scale();
        if let Some((d, _)) = self.dialog.as_mut() {
            d.layout(m, size, scale);
        }
        if let Some(b) = done {
            if let Some((d, what)) = self.dialog.take() {
                if b == DialogButton::Ok {
                    let values = d.values();
                    self.answer(&what, &values);
                    values.into_iter().for_each(crate::pdf_ids25::wipe);
                }
            }
        }
        true
    }

    fn dialog2_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        let size = self.r.window_size();
        let scale = self.r.ui_scale();
        let Some((d, _)) = self.dialog2.as_mut() else {
            return false;
        };
        let done = match input {
            Input::Text(s) => {
                d.text(s);
                None
            }
            Input::Key(k, mods) => d.key(*k, *mods),
            Input::Press { x, y, .. } => d.press(*x, *y),
            Input::Move { x, y } => {
                d.hover(*x, *y);
                None
            }
            _ => None,
        };
        let Some((d, _)) = self.dialog2.as_mut() else {
            return true;
        };
        d.layout(m, size, scale);
        if let Some(b) = done {
            if let Some((d, what)) = self.dialog2.take() {
                if let crate::editor_actions::Ask2::Tools(t) = what {
                    self.tools_answer(t, b, &d.values());
                } else if let crate::editor_actions::Ask2::Five(t) = what {
                    self.five_answer(t, b, &d.values());
                } else if b == DialogButton::Ok {
                    self.answer2(what, &d.values());
                }
            }
        }
        true
    }

    fn answer(&mut self, what: &Ask, values: &[String]) {
        match what {
            Ask::Split => {
                let every: usize = values
                    .first()
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(1);
                let stem = self.doc_name();
                let Some(v) = self.r.view() else { return };
                match v.doc().split(every, v.doc().file_style()) {
                    Ok(parts) => {
                        let files = parts
                            .into_iter()
                            .enumerate()
                            .map(|(i, b)| (format!("{stem}-part{}.pdf", i + 1), b))
                            .collect();
                        self.requests.push(ReaderRequest::SaveMany(files));
                    }
                    Err(e) => self.r.set_status(&e),
                }
            }
            Ask::OpenPassword(path) => {
                self.requests.push(ReaderRequest::OpenWithPassword {
                    path: path.clone(),
                    password: values.first().cloned().unwrap_or_default(),
                });
            }
            Ask::Owner(cmd) => {
                let given = values.first().map_or("", String::as_str);
                let open = (self.r.view_mut()).is_some_and(|v| v.doc_mut().unlock_rights(given));
                if open {
                    self.command(cmd, &Estimate);
                } else {
                    let (title, line) = (self.t("pdfRights35.title"), self.t("pdfRights35.wrong"));
                    self.secret_dialog(title, line, Ask::Owner(cmd.clone()));
                }
            }
            Ask::Password => {
                let user = values.first().cloned().unwrap_or_default();
                let mut owner = values.get(1).cloned().unwrap_or_default();
                if owner.is_empty() {
                    owner.clone_from(&user);
                }
                if owner.is_empty() {
                    return;
                }
                let on = |i: usize| values.get(i).is_none_or(|v| v == "1");
                let allow = bo_pdfread::Permissions {
                    print: on(2),
                    copy: on(3),
                    modify: on(4),
                    annotate: on(5),
                    assemble: on(6),
                };
                let aes256 = on(7);
                let Some(v) = self.r.view_mut() else { return };
                let r = v.doc_mut().set_protection(&user, &owner, allow, aes256);
                self.edit_result(r);
                self.r.set_status(&self.t("pdfEditor.securityAdded"));
            }
        }
    }

    /// Changing the protection takes the permissions password: ask for it first.
    fn ask_owner35(&mut self, cmd: &str) -> bool {
        let needs = matches!(
            cmd,
            "prot.password" | "prot.removeSecurity" | "prot.certProtect" | "prot.policyApply"
        ) && self.view().is_some_and(|v| v.doc().owner_needed());
        if needs && self.view().is_some_and(|v| v.doc().for_certificates()) {
            // No password opens what the certificate does not.
            let s = self.t("pdfCert36.fixed");
            self.set_status(&s);
            return true;
        }
        if needs {
            let title = self.t("pdfRights35.title");
            let label = self.t("pdfRights35.owner");
            self.secret_dialog(title, label, Ask::Owner(cmd.to_owned()));
        }
        needs
    }

    /// A file needs a password to open: ask for it.
    pub fn password_needed(&mut self, path: &std::path::Path) {
        if self.r.certified36(path) {
            return;
        }
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let title = format!("{name}: {}", self.t("pdfEditor.passwordProtected"));
        let label = self.t("pdfEditor.enterPassword");
        self.secret_dialog(title, label, Ask::OpenPassword(path.to_path_buf()));
    }

    /// Ask for one password.
    fn secret_dialog(&mut self, title: String, label: String, what: Ask) {
        let mut d = Dialog::new(
            DialogKind::Comment,
            title,
            vec![(label, String::new())],
            vec![
                (self.t("pdfReader.ok"), DialogButton::Ok),
                (self.t("pdfReader.cancel"), DialogButton::Cancel),
            ],
            Vec::new(),
        )
        .with_secret(&[0]);
        d.layout(
            &crate::editor_window::Estimate,
            self.r.window_size(),
            self.r.ui_scale(),
        );
        self.dialog = Some((d, what));
    }

    /// Pages rendered as PNG for `purpose` (`images`: one file per page).
    pub fn pages_rendered(&mut self, purpose: &str, pngs: Vec<Vec<u8>>) {
        if self.conv9_rendered(purpose, &pngs)
            || self.conv9b_rendered(purpose, &pngs)
            || self.opt10_rendered(purpose, &pngs)
        {
            return;
        }
        let stem = self.doc_name();
        if purpose == "jpeg" {
            self.jpeg_rendered(&pngs);
            return;
        }
        if purpose == "images" {
            let files = pngs
                .into_iter()
                .enumerate()
                .map(|(i, b)| (format!("{stem}-{}.png", i + 1), b))
                .collect();
            self.requests.push(ReaderRequest::SaveMany(files));
        }
    }

    /// Text caret in window pixels while editing text.
    pub fn caret(&self) -> Option<[f32; 4]> {
        self.r.view().and_then(|v| self.edit.caret(v))
    }

    /// A file the host picked for `purpose` (`insert`, `merge`, `addImage`, `replaceImage`).
    pub fn file_picked(&mut self, purpose: &str, path: &std::path::Path, bytes: &[u8]) {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if self.folio29_picked(purpose, path)
            || self.folio29_bytes(purpose, bytes)
            || self.picked28(purpose, path)
            || self.index28_picked(purpose, path)
            || self.run29_picked(purpose, path)
            || self.split38_picked(purpose, path)
            || self.act29_picked(purpose, path)
            || self.r.file_picked9(purpose, path)
        {
            return;
        }
        if self.r.file_picked25(purpose, path, bytes) {
            self.r.sync_signatures25();
            return;
        }
        if self.r.file_picked10(purpose, bytes)
            || self.r.file_picked24(purpose, path, bytes)
            || self.r.file_picked11(purpose, bytes)
            || self.file_picked26(purpose, &name, bytes)
            || self.file_picked27(purpose, &name, bytes)
        {
            return;
        }
        if self.field_picture31(purpose, bytes) {
            return;
        }
        if purpose == "addImage" || purpose == "replaceImage" {
            self.picture_picked(purpose, bytes);
            return;
        }
        if self.scan36_picked(purpose, bytes)
            || self.import37_picked(purpose, &name, bytes)
            || self.org9_file_picked(purpose, bytes)
            || self.combine9_file_picked(purpose, &name, bytes)
            || self.pages9_file_picked(purpose, &name, bytes)
        {
            return;
        }
        if purpose == "batchPrintAdd" {
            self.batch_print_picked(path, bytes);
            return;
        }
        if purpose == "pasteText" {
            let text = String::from_utf8_lossy(bytes).into_owned();
            if let Some(v) = self.r.view_mut() {
                self.edit.paste_text(v, &text);
            }
            return;
        }
        if self.dlg8_file_picked(purpose, &name, bytes)
            || self.five_file_picked(purpose, &name, bytes)
            || self.more_file_picked(purpose, bytes)
            || self.more2_file_picked(purpose, &name, bytes)
        {
            return;
        }
        if self.tools_file_picked(purpose, &name, bytes) {
            return;
        }
        if purpose == "attach" {
            self.attach_picked(&name, bytes);
            return;
        }
        if purpose == "form18" {
            self.form_picked18(path, bytes);
            return;
        }
        if purpose == "create" {
            self.create_picked(path, bytes);
            return;
        }
        if bo_pdfread::PdfDocument::needs_password(bytes) {
            self.r.set_status(&format!(
                "{name}: {}",
                self.t("pdfEditor.passwordProtected")
            ));
            return;
        }
        let what = match purpose {
            "insert" => Put29::Insert {
                at: Some(self.insert_at()),
                name,
            },
            "merge" => Put29::Append { name },
            _ => return,
        };
        if self.r.view().is_some() {
            self.put29(what, bytes.to_vec());
        }
    }

    /// Place or swap in a picture.
    fn picture_picked(&mut self, purpose: &str, bytes: &[u8]) {
        let Some(v) = self.r.view_mut() else { return };
        let r = if purpose == "replaceImage" {
            match self.edit.selected_image(v) {
                Some((page, id)) => v
                    .doc_mut()
                    .replace_image(page, id, bo_pdfread::NewImage(bytes))
                    .map(|()| page),
                None => Err("select an image first".into()),
            }
        } else {
            let page = v.current_page();
            let (pw, ph) = v
                .doc()
                .page_info(page)
                .map_or((595.0, 842.0), |p| (p.width, p.height));
            let (iw, ih) = bo_pdfread::image_size(bytes).unwrap_or((4, 3));
            // Natural size at 96 dpi, at most half the page.
            let mut w = iw as f32 * 0.75;
            let mut h = ih as f32 * 0.75;
            let k = (pw * 0.5 / w).min(ph * 0.5 / h).min(1.0);
            w *= k;
            h *= k;
            let rect = [
                (pw - w) / 2.0,
                (ph - h) / 2.0,
                f32::midpoint(pw, w),
                f32::midpoint(ph, h),
            ];
            v.doc_mut()
                .add_image(page, rect, bo_pdfread::NewImage(bytes))
                .map(|()| page)
        };
        match r {
            Ok(page) => {
                if let Some(v) = self.r.view_mut() {
                    v.invalidate_page(page);
                }
                self.edit.reset(None);
                if self.tool.is_none() {
                    self.tool = Some(EditTool::Object);
                }
            }
            Err(e) => self.r.set_status(&e),
        }
    }

    fn take_edit_status(&mut self) {
        if let Some(s) = self.edit.status.take() {
            self.r.set_status(&s);
        }
    }

    /// Pointer and text input for the editing tools over the document area.
    fn edit_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        let Some(tool) = self.tool else { return false };
        if matches!(tool, EditTool::Redact) {
            return false;
        }
        let area = self.r.doc_area();
        let used = match *input {
            Input::Text(ref s) => match self.r.view_mut() {
                Some(v) => {
                    self.caret_on = true;
                    self.edit.type_text(v, s)
                }
                None => false,
            },
            Input::Press { x, y, count, shift } if inside(area, x, y) => {
                let image = self.r.view_mut().and_then(|v| {
                    let (p, px, py) = v.window_to_doc(x, y)?;
                    let _ = (p, px, py);
                    Some(())
                });
                if let Some(v) = self.r.view_mut() {
                    self.edit.press(v, x, y, count, shift, tool);
                }
                if count >= 2 && image.is_some() && tool == EditTool::Object {
                    if let Some(v) = self.r.view_mut() {
                        if self.edit.selected_image(v).is_some() {
                            self.command("ed.replaceImage", m);
                        }
                    }
                }
                self.caret_on = true;
                true
            }
            Input::Drag { x, y } => match self.r.view() {
                Some(v) => self.edit.drag(v, x, y),
                None => false,
            },
            Input::Release { .. } => match self.r.view_mut() {
                Some(v) => self.edit.release(v),
                None => false,
            },
            Input::Context { x, y } if inside(area, x, y) && tool == EditTool::Object => {
                self.object_menu(x, y);
                true
            }
            Input::Move { x, y } if inside(area, x, y) => {
                if let Some(v) = self.r.view_mut() {
                    self.edit.hover(v, x, y, tool);
                }
                // The reader window still tracks the pointer (status bar, controls).
                return false;
            }
            _ => false,
        };
        self.take_edit_status();
        used
    }

    /// Keep the reader window's pressed / enabled states and the page grid in step.
    pub(crate) fn sync(&mut self) {
        if std::mem::take(&mut self.r.reviews38.took) {
            // What was chosen on the page goes by numbers that are no longer so.
            self.after_doc_edit();
        }
        self.follow33();
        self.sync_refs35();
        let organize = self.organize_on();
        if organize != self.r.doc_hidden {
            self.r.doc_hidden = organize;
            if organize {
                self.panel_before = self.r.panel();
                self.r.set_panel(None);
                if let Some(v) = self.r.view() {
                    let cur = v.current_page();
                    if self.org.selected.is_empty() {
                        self.org.select_range(cur, cur);
                    }
                }
            } else {
                let p = self.panel_before.take();
                self.r.set_panel(p);
            }
        }
        let (can_undo, can_redo) = self
            .r
            .view()
            .map_or((false, false), |v| (v.doc().can_undo(), v.doc().can_redo()));
        let doc = self.r.showing_doc();
        self.r.enabled_override.insert(
            "edit.undo",
            doc && (can_undo || self.edit.typing_steps(true)),
        );
        self.r.enabled_override.insert(
            "edit.redo",
            doc && (can_redo || self.edit.typing_steps(false)),
        );
        self.r.on.clear();
        if let Some(t) = self.tool {
            self.r.on.insert(match t {
                EditTool::Text => "ed.editText",
                EditTool::Object => "ed.editObjectMenu",
                EditTool::AddText => "ed.addText",
                EditTool::Redact => "prot.redact",
            });
        }
        if let Some(t) = self.comment.tool {
            self.r.on.insert(crate::editor_comment::tool_command(t));
        }
        if self.tool.is_none()
            && self.comment.tool.is_none()
            && self.r.current_tool() == Tool::Select
        {
            self.r.on.insert("ed.selectMenu");
        }
        for id in ["ed.scanner", "conv.scanner"] {
            self.r.enabled_override.insert(id, true);
        }
        if self.comb9.is_some() {
            for (id, _) in crate::editor_combine9::ribbon_items() {
                if let Some(on) = self.combine9_enabled(id) {
                    self.r.enabled_override.insert(id, on);
                }
            }
        }
        self.sync_folio29();
        self.r.check_fill33();
        self.r.enabled_override.insert("prot.timestamp", doc);
        let (areas, fields) = (self.areas20(), doc && self.fields_untagged20());
        for (id, on) in [
            // What makes or opens a document needs none (round 38, as in the reference).
            ("conv.create", true),
            ("conv.clipboard", self.clipboard40.0 || self.clipboard40.1),
            ("conv.portfolio", true),
            ("conv.combine", true),
            ("conv.blank", true),
            ("conv.templateMenu", true),
            ("prot.batchEncrypt", true),
            ("conv.ocr", true),
            ("ed.ocr", doc),
            ("conv.quickOcr", doc),
            ("conv.suspect", doc),
            ("share.tracker", true),
            ("share.sharedReview", doc),
            ("share.manageShared", doc),
            ("conv.web", true),
            ("conv.form", true),
            ("conv.preflight", doc),
            ("acc.check", doc),
            ("acc.report", doc),
            ("acc.order", doc),
            ("acc.alt", doc),
            ("acc.autotag", doc),
            ("acc.autotagField", fields),
            ("acc.setup", true),
            ("acc.option", doc),
            ("acc.area", doc),
            ("acc.areaChange", doc && areas > 1),
            ("acc.areaApply", doc && areas > 1),
        ] {
            self.r.enabled_override.insert(id, on);
        }
        if let Some(id) = self.area20_command_on() {
            self.r.on.insert(id);
        }
        let marks = doc && self.rearrange17_on();
        self.r.enabled_override.insert("org.rearrange", marks);
        let pages = doc && self.page_clip.is_some();
        self.r.enabled_override.insert("pages27.paste", pages);
        for id in crate::editor_format::EDIT_TAB_LATER
            .iter()
            .chain(&crate::editor_design::FORM_TAB_LATER)
            .chain(&crate::editor_share11::SHARE_LATER)
        {
            self.r.enabled_override.insert(id, false);
        }
        if let Some(k) = self.design.tool {
            use bo_pdfread::NewFieldKind as F;
            self.r.on.insert(match k {
                F::Text => "fd.text",
                F::Check => "fd.check",
                F::Radio => "fd.radio",
                F::Combo => "fd.combo",
                F::List => "fd.list",
                F::Button => "fd.button",
                F::Signature => "fd.signature",
                F::Image => "fd.image",
                F::Barcode => "fd.barcode",
            });
        }
        if let Some(t) = self.tools.tool {
            use crate::editor_tools::BoxTool as B;
            self.r.on.insert(match t {
                B::Link => "ed.link",
                B::CrossRef => "ed.crossRef",
                B::Article => "ed.articleBox",
                B::ImageAnnot => "ed.imageAnnot",
                B::Media => "ed.media",
                B::Model3d => "ed.add3d",
                B::Shape(_) => "ed.addShapes",
                B::Whiteout => "prot.whiteout",
                B::Join => "ed.linkJoin",
                B::Crop => "org.crop",
                B::Clip => "obj31.clip",
            });
        }
        if self.tools.reflow {
            self.r.on.insert("ed.reflow");
        }
        if self.r.assisting18() {
            self.r.on.insert("menu.assistant");
        }
        self.r.tool_hidden = self.r.assisting18()
            || self.tool.is_some()
            || self.comment.tool.is_some()
            || self.design.tool.is_some()
            || self.tools.tool.is_some();
        let area = self.r.doc_area();
        let (w, _) = self.r.window_size();
        self.org.frame = [area[0], area[1], (w - 1.0 - area[0]).max(1.0), area[3]];
        self.org.scale = self.r.ui_scale();
        self.sync14();
        self.select_added31();
        self.sync17();
        self.sync16();
        self.sync_format();
    }

    fn org_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        let Some(v) = self.r.view() else { return false };
        let n = v.page_count();
        let sizes: Vec<(f32, f32)> = (0..n).map(|i| v.page_size(i)).collect();
        self.org.layout(&sizes);
        match *input {
            Input::Press { x, y, .. } if self.org.slider_press(x, y) => true,
            Input::Drag { x, .. } if self.org.sliding => {
                self.org.slide_to(x);
                true
            }
            Input::Release { .. } if self.org.sliding => {
                self.org.sliding = false;
                true
            }
            Input::Zoom(n) if inside(self.org.frame, self.pointer.0, self.pointer.1) => {
                let z = self.org.zoom() * 1.1_f32.powf(n);
                self.org.set_zoom(z);
                true
            }
            Input::Press { x, y, count, shift } if inside(self.org.frame, x, y) => {
                if let Some(i) = self.org.press(x, y, shift, self.edit.mods.ctrl) {
                    if count >= 2 {
                        // Open the page in the document view.
                        self.open_page(i, m);
                    }
                }
                true
            }
            Input::Drag { x, y } if self.org.dragging() => {
                self.org.drag_to(x, y);
                true
            }
            Input::Release { x, y }
                if self.org.dragging() && self.org.drag_moved() && {
                    let t = self.r.doc_tab_at(x, y);
                    t.is_some() && t != Some(self.r.active_tab())
                } =>
            {
                // Dropped on another document's tab: copy the pages to its end.
                self.org.cancel_drag();
                if let Some(t) = self.r.doc_tab_at(x, y) {
                    self.copy_pages_to_tab(t);
                }
                true
            }
            Input::Release { x, y } if self.org.dragging() => {
                if let Some((pages, to)) = self.org.release(x, y) {
                    let Some(v) = self.r.view_mut() else {
                        return true;
                    };
                    let r = v.doc_mut().move_pages(&pages, to);
                    self.edit_result(r);
                    let before = pages.iter().filter(|&&p| p < to).count();
                    let start = to - before;
                    self.org.select_range(start, start + pages.len() - 1);
                }
                true
            }
            // Round 11: also before any pointer move (the pages behind the grid are hidden).
            Input::Wheel(dy)
                if inside(self.org.frame, self.pointer.0, self.pointer.1)
                    || self.pointer == (0.0, 0.0) =>
            {
                self.org.scroll_by(dy);
                true
            }
            Input::Key(k, mods) => self.org_key(k, mods, n, m),
            _ => false,
        }
    }

    fn open_page(&mut self, i: usize, m: &dyn TextMeasure) {
        self.r.set_ribbon_tab(0, m);
        self.sync();
        if let Some(v) = self.r.view_mut() {
            v.go_to(i, None);
        }
    }

    fn org_key(&mut self, k: Key, mods: Mods, n: usize, m: &dyn TextMeasure) -> bool {
        match (k, mods.ctrl) {
            (Key::Delete, _) => self.command("org.deleteNow", m),
            (Key::Letter('a'), true) => self.org.select_range(0, n.saturating_sub(1)),
            (Key::Letter('c'), true) => self.copy_pages(false),
            (Key::Letter('x'), true) => self.copy_pages(true),
            (Key::Letter('v'), true) => self.paste_pages(),
            (Key::Left | Key::Up | Key::Right | Key::Down | Key::Home | Key::End, false) => {
                self.org.step(k, mods.shift, n);
            }
            (Key::Enter, _) => {
                if let Some(&i) = self.org.selected.iter().next() {
                    self.open_page(i, m);
                }
            }
            // Round 11: Page Up / Down scroll the grid a screen (the pages behind are hidden).
            (Key::PageDown, false) => self.org.scroll_by(self.org.frame[3] * 0.9),
            (Key::PageUp, false) => self.org.scroll_by(-self.org.frame[3] * 0.9),
            _ => return false,
        }
        true
    }

    /// Bring page images up to date; true when more work remains.
    pub fn prepare(&mut self, store: &mut dyn PdfStore) -> bool {
        self.follow33();
        let closed = self.close_pending();
        // Round 15: Highlight Fields is drawn with the page, under the fields.
        let tint = (!self.x.plain_fields).then(|| self.r.tint20());
        self.r.sync_plain31();
        if let Some(v) = self.r.view_mut() {
            v.set_field_tint(tint);
            if self.tool.is_some() {
                v.doc().warm_edit();
            }
        }
        if self.organize_on() {
            if let Some(v) = self.r.view_mut() {
                let n = v.page_count();
                let sizes: Vec<(f32, f32)> = (0..n).map(|i| v.page_size(i)).collect();
                self.org.layout(&sizes);
                for (i, s) in self.org.visible_thumbs(&sizes) {
                    v.want_thumb(i, s);
                }
            }
        }
        // Round 8: the Watermark / Background preview shows the page itself.
        if let Some((i, s)) = self.preview_want8() {
            if let Some(v) = self.r.view_mut() {
                v.want_preview(i, s);
            }
        }
        // Round 9: selected text of the paragraph being typed goes into the page image.
        self.sync_text_mark9();
        let folio = self.prepare_folio29(store) | self.prepare_import37(store);
        let folio = folio | self.prepare_draw38(store) | self.prepare_suspect39(store);
        self.r.prepare(store) || closed || folio
    }

    /// Paint the window.
    pub fn paint(&mut self, p: &mut dyn Painter) {
        self.follow33();
        self.edit.object_lines = self.tool == Some(EditTool::Object);
        self.r.paint(p);
        self.paint_portfolio(p);
        if self.organize_on() {
            if let (Some(v), Some(base)) = (self.r.view(), self.r.key_base()) {
                let labels: Vec<String> = (0..v.page_count())
                    .map(|i| {
                        v.doc()
                            .page_info(i)
                            .map_or_else(|| (i + 1).to_string(), |p| p.label.clone())
                    })
                    .collect();
                self.org.paint(p, v, base, &labels, self.r.theme());
            }
            // Round 8: a ribbon menu stays over the page grid (it was cut at the tabs).
            self.r.paint_open_menu(p);
        }
        if self.comb9.is_some() {
            self.paint_combine9(p);
            self.r.paint_open_menu(p);
        }
        if let Some(tool) = self.tool {
            if self.r.showing_doc() && !self.organize_on() {
                let accent = self.r.theme().accent;
                let caret_on = self.caret_on;
                if let Some(v) = self.r.view_mut() {
                    self.edit.paint(p, v, accent, tool, caret_on);
                }
                self.paint_rot8(p);
            }
        }
        self.paint_extras(p);
        self.paint_multi17(p);
        self.paint_tint31(p);
        self.paint_comment(p);
        self.paint_tw(p);
        self.paint_design(p);
        self.paint_fields11(p);
        self.paint_fields12(p);
        // Round 11: a menu stays over the field boxes and the Edit Text frames.
        if self.design.tool.is_some() || self.tool.is_some() || self.f11.show {
            self.r.paint_open_menu(p);
        }
        self.paint_tools(p, &Estimate);
        self.paint_areas20(p);
        self.paint_tags20(p);
        self.paint_figure20(p);
        self.paint_report20(p);
        self.paint_refs35(p);
        self.paint_marks39(p);
        self.paint_clip31(p);
        self.paint_format(p);
        // The pane is drawn over the reader window: an open menu shows over it.
        let pane = self.r.right_pane_rect();
        if pane[2] > 0.0 {
            p.push_clip(pane[0], pane[1], pane[2], pane[3]);
            self.r.paint_top21(p);
            p.pop_clip();
        }
        self.paint_pop16(p);
        self.paint_menu18(p);
        self.paint_backstage(p);
        self.paint_shapes11(p);
        self.paint_stamps12(p);
        self.paint_calc14(p);
        // Round 7: every BlueEditor dialog has the reference editor's caption and buttons.
        let (size, scale) = (self.r.window_size(), self.r.ui_scale());
        for d in [
            self.dialog.as_mut().map(|d| &mut d.0),
            self.dialog2.as_mut().map(|d| &mut d.0),
        ]
        .into_iter()
        .flatten()
        {
            if !d.has_caption() {
                d.set_caption();
                d.layout(&Estimate, size, scale);
            }
        }
        if let Some((d, _)) = &self.dialog {
            d.paint(p, self.r.theme(), self.r.window_size(), true);
        }
        if let Some((d, _)) = &self.dialog2 {
            d.paint(p, self.r.theme(), self.r.window_size(), true);
        }
        self.paint_trans(p);
        self.paint_form8(p);
        self.paint_colors17(p);
        self.paint_close_box(p);
        self.r.paint_dialog11(p);
        self.r.paint_box25(p);
        self.r.paint_dialogs25(p);
        self.r.paint_print31(p);
    }
}

pub(crate) fn image_filters() -> Vec<(String, String)> {
    vec![("Images (*.png; *.jpg)".into(), "*.png;*.jpg;*.jpeg".into())]
}

fn pdf_filters() -> Vec<(String, String)> {
    vec![("PDF (*.pdf)".into(), "*.pdf".into())]
}

/// "p3" or "p2-5" style label of a page list (1-based).
fn page_list_label(pages: &[usize]) -> String {
    match (pages.iter().min(), pages.iter().max()) {
        (Some(a), Some(b)) if a == b => format!("p{}", a + 1),
        (Some(a), Some(b)) => format!("p{}-{}", a + 1, b + 1),
        _ => "pages".into(),
    }
}

/// Text widths estimated from the character count (dialog layout before the host measures).
pub(crate) struct Estimate;

impl TextMeasure for Estimate {
    fn measure(&self, text: &str, style: crate::TextStyle) -> (f32, f32) {
        (
            text.chars().count() as f32 * style.size * 0.55,
            style.size * 1.33,
        )
    }
}

pub(crate) fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

#[cfg(test)]
#[path = "editor_fill33_tests.rs"]
mod fill33_tests;
