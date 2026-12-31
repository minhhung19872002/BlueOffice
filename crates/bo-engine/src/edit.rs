//! Editing commands over the JSON bridge (ADR-0002, ADR-0008).
//!
//! Hosts send one [`Command`] as JSON and receive an [`EditResult`]: the new
//! selection with its geometry, ribbon state and the pages whose display list
//! changed (so the canvas only repaints those).

use crate::nav::{self, CaretRect, Motion, SelRect};
use crate::review::ReviewState;
use bo_edit::cells::CellStep;
use bo_edit::section::NoteInfo;
use bo_edit::{
    CharFormat, FindOptions, FormatState, Match, PageSetupSpec, ParaFormat, PasteMode, Pos,
    Selection, SetupScope, TableEdit,
};
use bo_layout::{LayoutOptions, RevisionView};
use bo_model::SectionBreak;
use serde::{Deserialize, Serialize};

/// Section break kinds accepted from hosts (§17.18.77 `ST_SectionMark`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BreakKind {
    /// New page.
    NextPage,
    /// Same page.
    Continuous,
    /// Next even-numbered page.
    EvenPage,
    /// Next odd-numbered page.
    OddPage,
}

impl From<BreakKind> for SectionBreak {
    fn from(k: BreakKind) -> Self {
        match k {
            BreakKind::NextPage => SectionBreak::NextPage,
            BreakKind::Continuous => SectionBreak::Continuous,
            BreakKind::EvenPage => SectionBreak::EvenPage,
            BreakKind::OddPage => SectionBreak::OddPage,
        }
    }
}

/// An editing command.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    /// Return the current state without changing anything.
    State,
    /// Replace the selection.
    SetSelection {
        /// New anchor and focus positions.
        selection: Selection,
    },
    /// Mouse click: `count` 1 = caret, 2 = word, 3 = paragraph; `extend` = Shift held.
    Click {
        /// 0-based page index.
        page: usize,
        /// Horizontal position in points from the page's left edge.
        x: f32,
        /// Vertical position in points from the page's top edge.
        y: f32,
        /// Extend the selection from its anchor (Shift held).
        #[serde(default)]
        extend: bool,
        /// Click count: 1 = caret, 2 = word, 3 or more = paragraph.
        #[serde(default = "one")]
        count: u8,
    },
    /// Mouse drag to a point (extends the selection).
    DragTo {
        /// 0-based page index.
        page: usize,
        /// Horizontal position in points from the page's left edge.
        x: f32,
        /// Vertical position in points from the page's top edge.
        y: f32,
    },
    /// Keyboard caret motion (arrows, Home/End, word / paragraph steps, …).
    Move {
        /// How the caret moves.
        motion: Motion,
        /// Extend the selection instead of moving the caret (Shift held).
        #[serde(default)]
        extend: bool,
    },
    /// PageUp / PageDown by one screen: the caret goes to the line at height `y` (points) of
    /// `page`, where the view says the next screen has it, keeping its column.
    MoveScreen {
        /// Page index.
        page: usize,
        /// Height on the page, points.
        y: f32,
        /// PageDown (`false`: PageUp).
        down: bool,
        /// Shift: extend the selection.
        #[serde(default)]
        extend: bool,
    },
    /// Select the whole body.
    SelectAll,
    /// Type text at the selection (replacing it).
    InsertText {
        /// Text to insert.
        text: String,
    },
    /// Backspace: delete the selection or the character before the caret.
    DeleteBackward,
    /// Delete: delete the selection or the character after the caret.
    DeleteForward,
    /// Ctrl+Backspace: delete the selection or back to the previous word boundary.
    DeleteWordBackward,
    /// Ctrl+Delete: delete the selection or up to the start of the next word.
    DeleteWordForward,
    /// Insert / edit a hyperlink at the selection (§17.16.22 hyperlink); an empty `target`
    /// removes the links of the selection.
    SetLink {
        /// URL, `mailto:` address or `#bookmark`.
        target: String,
        /// Text shown for the link (empty: the selected text, else the address).
        #[serde(default)]
        display: String,
    },
    /// Set the link with a screen tip and a target frame, or to a heading (Link dialog).
    SetLinkWith(bo_edit::link::LinkSpec),
    /// Change the case of the selection (Shift+F3 cycles).
    ChangeCase {
        /// How the letters change.
        mode: bo_edit::CaseMode,
    },
    /// Sort the selected paragraphs by their text (Vietnamese dictionary order).
    SortParagraphs {
        /// Z → A instead of A → Z.
        #[serde(default)]
        descending: bool,
    },
    /// Sort the selected paragraphs by their text, first number or first date (Sort Text
    /// dialog, "Type"); paragraphs without a number / date first.
    SortParagraphsBy {
        /// Descending instead of ascending.
        #[serde(default)]
        descending: bool,
        /// `text`, `number` or `date`.
        #[serde(default)]
        by: bo_edit::sort_by::SortType,
        /// Numeric dates are day / month / year (else month / day / year).
        #[serde(default)]
        day_first: bool,
    },
    /// Sort the selected paragraphs with the choices of the Sort Text dialog.
    SortText(bo_edit::sort_text::TextSort),
    /// Shift+F5: the caret goes to the place of the edit before.
    GoToLastEdit,
    /// Ctrl+click: select the sentence at a point (with the spaces after it).
    SelectSentence {
        /// 0-based page index.
        page: usize,
        /// Horizontal position in points from the page's left edge.
        x: f32,
        /// Vertical position in points from the page's top edge.
        y: f32,
    },
    /// F8 again: the selection grows to the word (`step` 2), the sentence, the paragraph and
    /// the document (5).
    GrowSelection {
        /// 2 to 5.
        step: u8,
    },
    /// Alt+X: the character before the caret as its code, or the code as its character.
    ToggleCharCode,
    /// Enter: split the paragraph at the caret.
    SplitParagraph,
    /// Ctrl+Alt+Enter: a style separator at the caret (round 27; the first part's paragraph
    /// mark becomes hidden with §17.3.2.36 specVanish).
    InsertStyleSeparator,
    /// AutoFormat Now (round 27): the AutoFormat rules over the whole document.
    AutoFormatDocument,
    /// Apply character formatting to the selection.
    FormatText {
        /// Properties to set; absent fields are kept.
        format: CharFormat,
    },
    /// Apply paragraph formatting to the selected paragraphs.
    FormatParagraph {
        /// Properties to set; absent fields are kept.
        format: ParaFormat,
    },
    /// Apply a paragraph style to the selected paragraphs.
    ApplyStyle {
        /// Style id (`w:styleId`).
        id: String,
    },
    /// Define a new multilevel list (ECMA-376 Part 1, §17.9.1 abstractNum, §17.9.6 lvl)
    /// whose levels may be linked to paragraph styles (§17.9.23 pStyle).
    DefineList {
        /// Levels 1… (at most 9; missing levels get defaults).
        levels: Vec<bo_edit::ListLevelSpec>,
        /// Number the selected paragraphs with the new list.
        #[serde(default = "yes")]
        apply: bool,
    },
    /// Set numbering value: restart the list at the caret at a value or continue the
    /// list above (§17.9.15 num, §17.9.8 lvlOverride, §17.9.26 startOverride).
    SetListNumbering {
        /// Restart at a value or continue.
        numbering: bo_edit::ListNumbering,
    },
    /// Insert an empty table at the caret.
    InsertTable {
        /// Number of rows.
        rows: usize,
        /// Number of columns.
        cols: usize,
    },
    /// Insert a page break at the caret.
    InsertPageBreak,
    /// Insert a column break at the caret (§17.3.3.1 br type="column"): the rest of the
    /// paragraph goes on in the next column (Ctrl+Shift+Enter).
    InsertColumnBreak,
    /// Insert a cover page made of `html` at the document's start, then a page break, in a
    /// cover-page control (§17.5.2.11 docPartObj "Cover Pages"); replaces the current cover.
    InsertCoverPage {
        /// The cover's content.
        html: String,
    },
    /// Delete the document's cover page (Insert › Cover Page › Remove Current Cover Page).
    RemoveCoverPage,
    /// Insert a section break at the caret (ECMA-376 Part 1, §17.6.17).
    InsertSectionBreak {
        /// Where the new section starts.
        kind: BreakKind,
    },
    /// Undo the last edit.
    Undo,
    /// Redo the last undone edit.
    Redo,
    /// Number of undo steps (in `count`; CORE-SCRIPT-001).
    HistoryLen,
    /// Join the undo steps after the first `since` into one (in `count`: the history
    /// length afterwards; a BlueScript run is one undo step, CORE-SCRIPT-001).
    MergeHistory {
        /// History length before the steps to join.
        since: usize,
    },
    /// Find every match of a query (returned in `matches`).
    Find {
        /// Text to look for.
        query: String,
        /// Match case, whole word and regular-expression options.
        #[serde(default)]
        options: FindOptions,
        /// Find by format: only text with this formatting (an empty query finds every
        /// stretch of text with it).
        #[serde(default)]
        format: Option<Box<bo_edit::find::FindFormat>>,
        /// Also return the highlight rectangles of every match (`highlights`).
        #[serde(default)]
        highlight: bool,
    },
    /// Select a match returned by `find`.
    SelectMatch {
        /// The match to select.
        #[serde(rename = "match")]
        m: Match,
    },
    /// Replace one match.
    Replace {
        /// The match to replace.
        #[serde(rename = "match")]
        m: Match,
        /// Replacement text.
        with: String,
        /// The query that found the match: groups of `with` (`$1`, `\1`) are expanded
        /// against it; without it only special characters (`^p`, `^&` …) are.
        #[serde(default)]
        query: Option<String>,
        /// Options of `query`.
        #[serde(default)]
        options: FindOptions,
        /// Replace with formatting: the format the new text gets (an empty `with` then keeps
        /// the text found).
        #[serde(default)]
        replace_format: Option<Box<bo_edit::find::FindFormat>>,
    },
    /// Replace every match of a query (the number replaced is returned in `count`).
    ReplaceAll {
        /// Text to look for.
        query: String,
        /// Match case, whole word and regular-expression options.
        #[serde(default)]
        options: FindOptions,
        /// Replacement text.
        with: String,
        /// Only replace matches with this formatting (find by format); `None` = any.
        #[serde(default)]
        format: Option<Box<bo_edit::find::FindFormat>>,
        /// Replace with formatting: the format the new text gets (an empty `with` then keeps
        /// the text found).
        #[serde(default)]
        replace_format: Option<Box<bo_edit::find::FindFormat>>,
    },
    /// Copy the selection (returned in `clip`).
    Copy,
    /// Cut the selection (returned in `clip`).
    Cut,
    /// Paste: the internal format wins over HTML, HTML over plain text.
    Paste {
        /// BlueOffice internal clipboard payload (from `clip.internal`).
        #[serde(default)]
        internal: Option<String>,
        /// HTML clipboard content.
        #[serde(default)]
        html: Option<String>,
        /// Plain-text clipboard content.
        #[serde(default)]
        text: Option<String>,
        /// Paste Special: keep source formatting (default), merge, or text only.
        #[serde(default)]
        mode: Option<PasteMode>,
    },
    /// Other forms of a copy, for the system clipboard (→ `clip`): of `internal` its Rich Text
    /// Format; of `rtf` (base64) from another program the content in the internal form, or
    /// `html` of the same copy with the pictures it only names; the `document` of a copy in the
    /// internal form. Nothing changes.
    ClipForms {
        /// BlueOffice internal clipboard payload.
        #[serde(default)]
        internal: Option<String>,
        /// Rich Text Format, base64.
        #[serde(default)]
        rtf: Option<String>,
        /// HTML clipboard content.
        #[serde(default)]
        html: Option<String>,
        /// Compound file with the document a word processor made of its copy, base64.
        #[serde(default)]
        document: Option<String>,
        /// The drawing office programs share, base64.
        #[serde(default)]
        drawing: Option<String>,
    },
    /// Review state only (track changes, revisions, comments).
    Review,
    /// Convert text in legacy Vietnamese fonts (TCVN3 `.Vn*`, VNI-*) to Unicode
    /// and switch those runs to a Unicode font; one undoable step.
    ConvertLegacyText,
    /// Track-changes mode on/off (ECMA-376 Part 1, §17.13.5).
    SetTrackChanges {
        /// `true` records insertions and deletions as revisions.
        on: bool,
    },
    /// Author of new revisions and comments (the signed-in user; empty = "BlueOffice").
    SetAuthor {
        /// Author name.
        name: String,
    },
    /// Markup / final / original display of tracked changes.
    SetRevisionView {
        /// Which version of the text to display.
        view: RevisionView,
    },
    /// Review display mode and markup options (absent fields are kept).
    SetMarkup(Box<crate::markup::MarkupUpdate>),
    /// Accept one revision by id, or those at the selection when `id` is absent.
    AcceptRevision {
        /// Revision id.
        #[serde(default)]
        id: Option<i32>,
    },
    /// Reject one revision by id, or those at the selection when `id` is absent.
    RejectRevision {
        /// Revision id.
        #[serde(default)]
        id: Option<i32>,
    },
    /// Move the paragraphs of the selection above the previous paragraph (`up`) or
    /// below the next one; in track-changes mode a tracked move (§17.13.5.22 moveFrom,
    /// §17.13.5.25 moveTo).
    MoveParagraphs {
        /// Up (`true`) or down.
        up: bool,
    },
    /// Compare with an original document (prompt §7.1): this document's differences from it become
    /// tracked changes (`.docx`, `.odt` or `.doc`).
    CompareWith {
        /// File name of the original.
        name: String,
        /// File bytes, base64-encoded.
        base64: String,
        /// Author of the changes (absent: the person).
        #[serde(default)]
        author: Option<String>,
        /// Differences left alone (absent: none).
        #[serde(default)]
        ignore: Vec<bo_edit::compare::Ignored>,
        /// Marks changed characters instead of whole words.
        #[serde(default)]
        characters: bool,
        /// The other document is the later version, this one the original.
        #[serde(default)]
        revised: bool,
    },
    /// Combine with another reviewer's copy of the same original (prompt §7.1): both
    /// reviewers' changes as tracked changes (`.docx`, `.odt` or `.doc`).
    CombineWith {
        /// File name of the other copy (its stem names the reviewer when it has no revisions).
        name: String,
        /// File bytes, base64-encoded.
        base64: String,
        /// Author of the changes in this document that are not marked (default: the user).
        #[serde(default)]
        author: Option<String>,
        /// Author of those in the other copy (default: the stem of its name).
        #[serde(default, rename = "otherAuthor")]
        other_author: Option<String>,
    },
    /// Lock (`lock: true`) or unlock the fields in the selection (§17.16.18 fldLock).
    LockFields {
        /// Lock or unlock.
        lock: bool,
    },
    /// Replace the fields in the selection by their results (plain text).
    UnlinkFields,
    /// Show field codes instead of field results (`on`), or the results again.
    ShowFieldCodes {
        /// Codes shown.
        on: bool,
    },
    /// Insert an inline content control (§17.5.2.31 sdt) at the caret, or wrap the selected
    /// paragraphs in a repeating section ([MS-DOCX] w15:repeatingSection).
    InsertControl {
        /// `text` | `richText` | `checkbox` | `dropDown` | `comboBox` | `date` | `picture` |
        /// `repeatingSection` (its placeholder is the section's title).
        kind: String,
        /// Placeholder text shown until the control is filled.
        #[serde(default)]
        placeholder: String,
        /// Items of a list control.
        #[serde(default)]
        items: Vec<String>,
    },
    /// Fill the content control around the caret: toggle a checkbox, pick an item, set a date
    /// (ISO 8601) or text.
    SetControlValue {
        /// The value (ignored by a checkbox).
        #[serde(default)]
        value: String,
    },
    /// Add an item after the item of the repeating section around the caret ([MS-DOCX]
    /// w15:repeatingSectionItem; the section's "+").
    AddRepeatingItem,
    /// Delete the item of the repeating section around the caret (not the section's last one).
    DeleteRepeatingItem,
    /// Change the title, tag and locks of the content control around the caret (§17.5.2.1
    /// alias, §17.5.2.42 tag, §17.5.2.23 lock).
    SetControlProps {
        /// The new properties.
        props: bo_edit::controls::ControlProps,
    },
    /// Select the content of the inline content control around the caret.
    SelectControlContent,
    /// Select the next field (`forward`, F11) or the previous one (Shift+F11), wrapping around.
    NextField {
        /// `true` = next, `false` = previous.
        #[serde(default = "yes")]
        forward: bool,
    },
    /// The ASK / FILLIN questions an update of the fields asks (`fieldPrompts`; §17.16.5.4,
    /// §17.16.5.20).
    FieldPrompts {
        /// Only the fields in the selection (F9; else all of them).
        #[serde(default)]
        selection: bool,
    },
    /// Shift+F9: the fields in the selection (the one the caret touches) show their codes, or
    /// their results again (`count`: the number of fields).
    ToggleFieldCodes,
    /// Ctrl+F9 with nothing selected: an empty field `{ }` showing its code, selected, its code
    /// typed in place (`setFieldCode`).
    InsertEmptyField,
    /// The code of the field the selection covers or the caret touches (§17.16.1).
    SetFieldCode {
        /// The new field code.
        instr: String,
    },
    /// Insert a legacy form field (§17.16.17 ffData) at the caret.
    InsertFormField {
        /// `text` | `checkBox` | `dropDown`.
        kind: String,
    },
    /// Change the properties of the form field at the caret (its type stays).
    SetFormField {
        /// The new field data.
        field: Box<bo_model::FormField>,
    },
    /// Fill in the form field at the caret: a text field's result, a check box (`""` toggles,
    /// `"1"` / `"0"`), a drop-down entry (its text or index).
    SetFormFieldValue {
        /// The value.
        #[serde(default)]
        value: String,
    },
    /// Select the next (`back`: previous) form field that can be filled in.
    NextFormField {
        /// Backwards (Shift+Tab).
        #[serde(default)]
        back: bool,
    },
    /// Typing into the text form field at the caret while filling in a protected form (hosts
    /// send `insertText`; the restriction turns it into this).
    FormType {
        /// Typed text.
        text: String,
    },
    /// Deleting in the text form field at the caret while filling in a protected form.
    FormDelete {
        /// Backwards (Backspace).
        #[serde(default)]
        back: bool,
    },
    /// Start an editing restriction (§17.15.1.29 documentProtection), by default filling in
    /// forms, with an optional password and the sections left editable (§17.6.6 formProt).
    ProtectDocument {
        /// `ST_DocProtect` value (default `forms`).
        #[serde(default)]
        edit: String,
        /// Password needed to stop the restriction.
        #[serde(default)]
        password: Option<String>,
        /// Indices of the sections left editable (`None`: unchanged).
        #[serde(default)]
        unprotected_sections: Option<Vec<usize>>,
    },
    /// Stop the editing restriction (the password must match when one was set).
    UnprotectDocument {
        /// The password.
        #[serde(default)]
        password: Option<String>,
    },
    /// Accept every revision of the document.
    AcceptAllRevisions,
    /// Document properties of the File › Info page (CORE-UI-002) in `docProperties`.
    DocProperties,
    /// Set the editable document properties (written when the file is next saved).
    SetDocProperties {
        /// Fields to change (absent: unchanged, empty: removed).
        props: crate::props::PropsEdit,
    },
    /// Check document (CORE-INSPECT-001): inspector, accessibility and
    /// compatibility report in `inspection`.
    Inspect,
    /// Remove what the inspector found in `categories`: model content as one undo
    /// step, package parts when the document is next saved. Returns the new report.
    InspectRemove {
        /// Inspector categories.
        categories: Vec<crate::inspect::Category>,
    },
    /// Keep package-level categories queued by `inspectRemove` (cancel the removal).
    InspectKeep {
        /// Inspector categories.
        categories: Vec<crate::inspect::Category>,
    },
    /// Apply an accessibility quick fix (alternative text, header row); one undo step.
    InspectFix {
        /// The fix.
        fix: crate::inspect::Fix,
    },
    /// Reject every revision of the document.
    RejectAllRevisions,
    /// Select the next (`forward`) or previous revision.
    NextRevision {
        /// `true` = next, `false` = previous.
        #[serde(default = "yes")]
        forward: bool,
    },
    /// Comment on the selection (ECMA-376 Part 1, §17.13.4).
    AddComment {
        /// Comment text.
        text: String,
        /// @mentions in `text` (UTF-16 ranges; CORE-COMMENT-001).
        #[serde(default)]
        mentions: Vec<bo_model::mention::Mention>,
        /// Task assigned to a mentioned person.
        #[serde(default)]
        task: Option<bo_model::mention::CommentTask>,
    },
    /// Reply to comment `id` ([MS-DOCX] threading).
    ReplyComment {
        /// Id of the comment replied to.
        id: i32,
        /// Reply text.
        text: String,
        /// @mentions in `text`.
        #[serde(default)]
        mentions: Vec<bo_model::mention::Mention>,
        /// Task assigned to a mentioned person.
        #[serde(default)]
        task: Option<bo_model::mention::CommentTask>,
    },
    /// New text of a comment or reply.
    EditComment {
        /// Comment id.
        id: i32,
        /// Its text.
        text: String,
        /// @mentions in `text`.
        #[serde(default)]
        mentions: Vec<bo_model::mention::Mention>,
    },
    /// Mark a thread resolved or open again.
    ResolveComment {
        /// Comment id.
        id: i32,
        /// `true` = resolved, `false` = open.
        #[serde(default = "yes")]
        done: bool,
    },
    /// Delete a comment and its replies.
    DeleteComment {
        /// Comment id.
        id: i32,
    },
    /// Mailings › Update Labels: every label of the label sheet (the first table) gets the
    /// first label's content led by a NEXT field (one undo step).
    MergeUpdateLabels,
    /// Delete comments and their replies in one undo step (Review › Delete All Comments
    /// Shown / in Document).
    DeleteComments {
        /// Comment ids.
        ids: Vec<i32>,
    },
    /// Select the text a comment is anchored to.
    SelectComment {
        /// Comment id.
        id: i32,
    },
    /// Select the next (`forward`) or previous comment.
    NextComment {
        /// `true` = next, `false` = previous.
        #[serde(default = "yes")]
        forward: bool,
    },
    /// Update TOC, SEQ, REF and PAGEREF fields (ECMA-376 Part 1, §17.16).
    UpdateFields {
        /// Answers typed for the ASK / FILLIN questions, by prompt key (`fieldPrompts`).
        #[serde(default)]
        answers: std::collections::BTreeMap<String, String>,
        /// Only the fields in the selection (F9; the field the caret touches; all of them when
        /// everything is selected). The updated fields show their results.
        #[serde(default)]
        selection: bool,
        /// Only what a print or a PDF export updates (SEQ, REF, PAGEREF…, not tables of
        /// contents and other block fields), as the reference word processor does.
        #[serde(default)]
        print: bool,
    },
    /// Insert a table of contents at the caret (References › Table of Contents: gallery and
    /// dialog; the usual one without choices).
    InsertToc(bo_edit::toc::TocInsert),
    /// The document's table of contents for the dialogs (`toc` of the result).
    TocState,
    /// Update the table of contents at the caret, else the first one: only its page numbers
    /// (`pages`) or all of it; `noToc` when the document has none.
    UpdateToc {
        /// Only the page numbers.
        #[serde(default)]
        pages: bool,
    },
    /// Mark an entry of the table of contents after the selection (TC field, §17.16.5.66).
    MarkTocEntry {
        /// Text of the entry.
        text: String,
        /// Its level, 1 to 9.
        level: u8,
        /// Letter of the table it goes to (default `C`: the table of contents).
        #[serde(default)]
        table: Option<char>,
    },
    /// Remove the table of contents (References › Table of Contents › Remove; `noToc` when
    /// the document has none).
    RemoveToc,
    /// Insert a table of figures (`TOC \c` / `\a`), an index (`INDEX`) or a table of
    /// authorities (`TOA`) at the caret and fill it (ECMA-376 Part 1, §17.16.5.68,
    /// §17.16.5.29, §17.16.5.67).
    InsertReferenceTable {
        /// Field instruction.
        instr: String,
        /// Leader of the right-aligned page numbers: `dot`, `hyphen`, `underscore`, `none`.
        #[serde(default)]
        leader: Option<String>,
        /// Text columns of the table (> 1: its own continuous section).
        #[serde(default)]
        columns: u16,
        /// Look put on its styles (`bo_edit::toc::FORMATS`); absent: they stay.
        #[serde(default)]
        format: Option<String>,
    },
    /// Mark index entries by a list: a document with a table of texts and their entries.
    AutoMarkIndex {
        /// File name (its ending tells the format).
        name: String,
        /// The file.
        base64: String,
    },
    /// Mark the selection as an index entry (§17.16.5.72 XE); `all`: the first
    /// occurrence of the selected text in every paragraph too.
    MarkIndexEntry {
        /// The entry.
        mark: bo_edit::IndexMark,
        /// Mark every occurrence.
        #[serde(default)]
        all: bool,
    },
    /// Mark the selection as a citation (§17.16.5.62 TA); `all`: later mentions too.
    MarkCitation {
        /// The citation.
        mark: bo_edit::CitationMark,
        /// Mark every occurrence.
        #[serde(default)]
        all: bool,
    },
    /// Convert footnotes ↔ endnotes, all or those referenced in the selection.
    ConvertNotes {
        /// Direction.
        mode: bo_edit::NoteConversion,
        /// Only the notes referenced inside the selection.
        #[serde(default)]
        selection: bool,
    },
    /// Insert a caption (`label n: text`) after the caret's paragraph.
    InsertCaption {
        /// Caption label (`Figure`, `Table`, …).
        label: String,
        /// Caption text after the number.
        #[serde(default)]
        text: String,
    },
    /// Insert a caption with the choices of the Caption dialog: above or below, number format,
    /// without its label; the text follows the number as typed.
    InsertCaptionWith(bo_edit::captions::CaptionSpec),
    /// The kinds of captions in the document with their next number (`captions`).
    CaptionState,
    /// Numbering and placement of the footnotes and endnotes at the caret (`noteSetup`).
    NoteSetup,
    /// List the cross-reference targets (bookmarks and captions).
    CrossReferenceTargets,
    /// Insert a cross-reference: the text, number, page or position of a target.
    InsertCrossReference(bo_edit::CrossRef),
    /// Mail-merge data source (CSV or XLSX bytes, base64).
    MergeData {
        /// File name (its extension picks CSV or XLSX).
        name: String,
        /// File bytes, base64-encoded.
        base64: String,
    },
    /// Insert `MERGEFIELD name` (ECMA-376 Part 1, §17.16.5.35) at the caret.
    MergeInsertField {
        /// Merge field (column) name.
        name: String,
    },
    /// Show record `record` (0-based) in the merge fields, or the field names.
    MergePreview {
        /// 0-based record index; `None` shows the field names.
        #[serde(default)]
        record: Option<usize>,
    },
    /// Replace the open document by the merged one (one section per record).
    MergeToDocument,
    /// What the document is in a mail merge: letters, e-mail, envelopes, labels, a directory;
    /// `None` a normal document, which has no recipients (§17.14.22 mainDocumentType).
    MergeSetKind {
        /// The kind.
        #[serde(default)]
        kind: Option<bo_model::MergeKind>,
    },
    /// The merged document as a file (`mergeOut.file`, base64); the open document stays.
    MergeToFile {
        /// Records of the recipient list, 1-based and inclusive (default all).
        #[serde(default)]
        range: Option<(usize, usize)>,
        /// A PDF instead of a `.docx`.
        #[serde(default)]
        pdf: bool,
    },
    /// Mail-merge data handed over by a host data provider (e.g. a SQL query the
    /// server ran): field names and rows of display text.
    MergeTable {
        /// Data source name.
        name: String,
        /// Field names.
        fields: Vec<String>,
        /// Records.
        rows: Vec<Vec<String>>,
    },
    /// Filter, sort and excluded records of the recipient list.
    MergeSetRecipients {
        /// The list options.
        options: bo_edit::merge::recipients::RecipientOptions,
    },
    /// Records of the data source for the recipient list editor (`mergeOut.records`).
    MergeRecords {
        /// First data row.
        #[serde(default)]
        offset: usize,
        /// Number of rows (default 500).
        #[serde(default)]
        limit: Option<usize>,
    },
    /// Groups of duplicate records (`mergeOut.duplicates`); no fields = every field.
    MergeDuplicates {
        /// Fields compared.
        #[serde(default)]
        fields: Vec<String>,
    },
    /// Insert a merge rule field (IF, SKIPIF, NEXTIF, NEXT, MERGEREC, MERGESEQ, ASK,
    /// FILLIN, SET; ECMA-376 Part 1, §17.16.5) at the caret.
    MergeInsertRule {
        /// The rule.
        rule: bo_edit::merge::rules::MergeRule,
    },
    /// ASK / FILLIN prompts of the document (`mergeOut.prompts`).
    MergePrompts,
    /// Answers to the prompts, used by the preview and the next merges.
    MergeSetAnswers {
        /// Prompt key → one answer, or one per record of the recipient list.
        answers: bo_edit::merge::rules::Answers,
    },
    /// One PDF per merged document, zipped (`mergeOut.zip`, `mergeOut.files`).
    MergeToPdfs {
        /// File name pattern (`«Field»` replaced by the record's value).
        #[serde(default)]
        pattern: String,
    },
    /// One e-mail per merged document (`mergeOut.mails`), sent by the host's
    /// `MailProvider`.
    MergeToEmails {
        /// Field holding the address.
        to: String,
        /// Subject pattern (`«Field»` replaced by the record's value).
        subject: String,
        /// Attachment: `none` (default), `pdf` or `docx`.
        #[serde(default)]
        attach: String,
        /// Attachment file name pattern.
        #[serde(default)]
        attachment_name: String,
    },
    /// Replace the open document by an envelope (delivery address lines with
    /// `«Field»` merge fields).
    MergeEnvelope {
        /// Envelope size.
        size: bo_edit::merge::sheets::EnvelopeSize,
        /// Delivery address lines.
        delivery: String,
        /// Return address lines.
        #[serde(default)]
        return_address: String,
        /// Delivery address position from the page's top-left corner, mm.
        #[serde(default)]
        at: Option<(f64, f64)>,
    },
    /// Replace the open document by a label sheet.
    MergeLabels {
        /// Sheet geometry.
        sheet: bo_edit::merge::sheets::LabelSheet,
        /// Label lines with `«Field»` merge fields.
        text: String,
        /// One record per label, or the same label on the whole page.
        mode: bo_edit::merge::sheets::LabelMode,
    },
    /// Label sheet and envelope presets (`mergeOut.presets`).
    MergePresets,
    /// Password for saving ([MS-OFFCRYPTO] Agile Encryption); empty or absent: none.
    SetSavePassword {
        /// New password; `None` or empty saves unencrypted.
        #[serde(default)]
        password: Option<String>,
    },
    /// The open document in another file format (CORE-FMT-003) → `file` (base64):
    /// `html` (one filtered HTML file), `mht` (single-file web page), `xml`
    /// (Flat OPC) or `epub` (EPUB 3, CORE-FMT-004). The document and its saved
    /// state do not change.
    ExportFile {
        /// `html`, `mht`, `xml`, `epub` or `odt`.
        format: String,
    },
    /// Package variant of the next saves by file extension (`docx`, `dotx`, `docm`,
    /// `dotm`; CORE-FMT-001). A macro-free variant drops the VBA project on save.
    SaveFormat {
        /// File extension without the dot.
        ext: String,
    },
    /// Tab key: next (`back`: previous) table cell, else a tab character.
    Tab {
        /// Shift+Tab: move to the previous cell.
        #[serde(default)]
        back: bool,
    },
    /// Table editing at the selection (ECMA-376 Part 1, §17.4).
    TableEdit {
        /// The table operation (insert / delete rows and columns, merge, …).
        edit: TableEdit,
    },
    /// Move the floating picture at the selection to offsets `x`, `y` (points) from
    /// its position references (ECMA-376 Part 1, §20.4.2.10 positionH, §20.4.2.11
    /// positionV); a tracked move with track changes on (§17.13.5.22 / §17.13.5.25).
    SetPicturePosition {
        /// Horizontal offset from the position reference, in points.
        x: f32,
        /// Vertical offset from the position reference, in points.
        y: f32,
    },
    /// Page size, orientation, margins and columns (§17.6.13, §17.6.11, §17.6.4).
    SetPageSetup {
        /// Page setup values to change.
        setup: PageSetupSpec,
        /// Apply to the caret's section or the whole document.
        #[serde(default)]
        scope: SetupScope,
    },
    /// Remove Header / Remove Footer: what `page` shows there, on every page that has the same.
    RemoveHeaderFooter {
        /// Page that shows it.
        page: usize,
        /// Header, or footer.
        header: bool,
    },
    /// "Different first page" (§17.10.6 titlePg) / "different odd & even" (§17.15.1.35).
    SetHeaderOptions {
        /// Different first page; `None` keeps the current value.
        #[serde(default)]
        title_page: Option<bool>,
        /// Different odd and even pages; `None` keeps the current value.
        #[serde(default)]
        even_and_odd: Option<bool>,
    },
    /// "Link to previous" for the open header/footer (§17.10.5 headerReference inheritance).
    SetHeaderLink {
        /// `true` links to the previous section's header/footer.
        linked: bool,
    },
    /// Marks of misspelt words on `pages` (all when absent), in `spelling`.
    Spelling {
        /// 0-based pages.
        #[serde(default)]
        pages: Option<Vec<usize>>,
    },
    /// The misspelt word at a point with suggestions, in `spell`.
    SpellAt {
        /// 0-based page.
        page: usize,
        /// Point on the page (points).
        x: f32,
        /// Point on the page (points).
        y: f32,
    },
    /// Ignore a word everywhere for this session.
    SpellIgnore {
        /// The word.
        word: String,
    },
    /// Add a word to the user dictionary.
    SpellAddWord {
        /// The word.
        word: String,
    },
    /// Insert an equation typed in the UnicodeMath linear format (or LaTeX with `latex`) at the selection;
    /// with `replace`, the selected equation is replaced (CORE-MATH-007).
    InsertEquation {
        /// The equation text.
        text: String,
        /// LaTeX rather than UnicodeMath.
        #[serde(default)]
        latex: bool,
        /// A display equation on its own line (`m:oMathPara`).
        #[serde(default)]
        display: bool,
        /// Replace the equation the selection covers (or the one just before the caret).
        #[serde(default)]
        replace: bool,
        /// Insert as a numbered equation paragraph with this SEQ label (e.g. `Phương_trình`).
        #[serde(default)]
        numbered: Option<String>,
    },
    /// Insert a phonetic guide (ECMA-376 Part 1, §17.3.3.25 ruby) in place of the selection;
    /// with `replace`, the guide the selection covers (or the one before the caret) is replaced.
    /// Every result reports the selected guide in `ruby`.
    InsertRuby {
        /// Base text, guide text, alignment and sizes.
        ruby: bo_edit::charfx::RubySpec,
        /// Replace the selected guide.
        #[serde(default)]
        replace: bool,
    },
    /// The equation templates ([`crate::equation::TEMPLATES`]): `{ "templates": [{id, linear}] }`.
    EquationTemplates,
    /// One gallery of the Equation tab (`fraction`, `script`, …; CORE-MATH-011): its sections and
    /// structures with pictures, in `structures`.
    MathStructures {
        /// The gallery.
        gallery: String,
    },
    /// Insert the structure `id` of a gallery at the caret of the equation being edited (a new
    /// equation when there is none); the caret goes into its first empty argument.
    MathStructure {
        /// `<gallery>/<section>/<index>`.
        id: String,
    },
    /// A new equation at the caret, showing `prompt` until something is typed; selected text becomes
    /// its content. In an equation: leave it.
    MathNew {
        /// The text of the empty equation.
        prompt: String,
    },
    /// Select the whole equation the caret is in.
    MathSelect,
    /// What is typed next in the equation: ordinary text (`on`) or math.
    MathText {
        /// Ordinary text.
        on: bool,
    },
    /// Linear equations are LaTeX (`on`) rather than UnicodeMath: typed text is built up from it and
    /// `equationFormat` writes it.
    MathLatex {
        /// LaTeX.
        on: bool,
    },
    /// Report the equation settings of the document (`mathOptions` of the result).
    MathOptions,
    /// Change them (Equation Options); `autoBuild`: typed equations are built up at a space.
    SetMathOptions {
        /// The settings of the document.
        settings: Box<bo_model::MathSettings>,
        /// Kept by the program, not the document.
        #[serde(rename = "autoBuild")]
        auto_build: bool,
    },
    /// Report the selected equation (`equation` of the result; every result carries it).
    Equation,
    /// Show the selected equation in the linear form (`linear`) or build it up (professional form).
    EquationFormat {
        /// Linear form.
        linear: bool,
        /// Every equation of the document.
        #[serde(default)]
        all: bool,
    },
    /// The selected equation on a line of its own (`m:oMathPara`, ECMA-376 Part 1, §22.1.2.78) or
    /// in the text (`m:oMath`); the caret stays where it is in it.
    EquationDisplay {
        /// On its own line.
        display: bool,
        /// Where on that line (§22.1.2.51 jc): `left`, `right`, `center`, `centerGroup`.
        #[serde(default)]
        justify: Option<crate::equation::Justify>,
    },
    /// Put the caret into the equation at (or just before) the caret to edit it in place
    /// (CORE-MATH-010): at the start of the zone, or its end with `end`.
    MathEnter {
        /// At the end of the zone.
        #[serde(default)]
        end: bool,
    },
    /// Move the caret inside the equation being edited (also: arrows, Home / End, Tab while it is in one).
    MathMove {
        /// How it moves.
        motion: crate::math_edit::MathMotion,
    },
    /// Type into the current slot of the equation as math text (also: `insertText` while in one).
    MathInsert {
        /// The text.
        text: String,
    },
    /// Backspace (`back`) / Delete inside the equation: a character, else select then delete the
    /// structure (also: `deleteBackward` / `deleteForward` while in one).
    MathDelete {
        /// Backspace.
        #[serde(default)]
        back: bool,
    },
    /// Build up the linear text typed before the caret (what a space does while typing).
    MathAutobuild,
    /// AutoCorrect options (CORE-AUTOCORR-001): `options` replaces them, `reset`
    /// restores the defaults; the result reports the current ones in `autocorrect`.
    AutoCorrect {
        /// New options.
        #[serde(default)]
        options: Option<Box<bo_edit::AutoCorrectOptions>>,
        /// Restore the default options.
        #[serde(default)]
        reset: bool,
    },
    /// Spelling as you type on or off.
    SetSpelling {
        /// On.
        on: bool,
    },
    /// Grammar and style checks as you type on or off (blue underline).
    SetGrammar {
        /// On.
        on: bool,
    },
    /// Ignore a grammar issue (`rule` id on this exact `text`) for this session.
    GrammarIgnore {
        /// Rule id (`bo_spell::grammar::Rule::id`).
        rule: String,
        /// The flagged text.
        text: String,
    },
    /// Check the whole document (every story) for spelling and grammar, in `proof`
    /// (CORE-SPELL-005).
    ProofCheck,
    /// Corrections of the spelling and grammar check (replace words, set their language) in any
    /// story: one undo step.
    ProofEdit {
        /// The corrections.
        edits: Vec<bo_edit::proofing::ProofEdit>,
    },
    /// Proofing options (absent fields are kept); the result reports them in `proofOptions`.
    ProofOptions {
        /// Do not check words in capitals.
        #[serde(default)]
        ignore_caps: Option<bool>,
        /// Do not check words with digits.
        #[serde(default)]
        ignore_digits: Option<bool>,
        /// Detect the language of typed text and tag it (§17.3.2.20 lang).
        #[serde(default)]
        auto_language: Option<bool>,
    },
    /// Open the header (`header`) or footer of a page for editing (§17.10).
    EditHeaderFooter {
        /// 0-based page index.
        page: usize,
        /// `true` = header, `false` = footer.
        header: bool,
    },
    /// Create Link: the text of the box anchored at (`para`, `at`) continues in the empty
    /// box at (`to_para`, `to_at`) ([MS-ODRAWXML] §2.14.2 linkedTxbx).
    LinkTextBoxes {
        /// Body paragraph id of the first box's anchor.
        para: usize,
        /// Its index-text offset.
        at: usize,
        /// Body paragraph id of the empty box's anchor.
        to_para: usize,
        /// Its index-text offset.
        to_at: usize,
    },
    /// Break Link: the text no longer continues after the box at (`para`, `at`).
    BreakTextLink {
        /// Body paragraph id of the box's anchor.
        para: usize,
        /// Its index-text offset.
        at: usize,
    },
    /// Close the header/footer editor.
    CloseHeaderFooter,
    /// Insert an alignment tab (§17.3.3.23 ptab) at the caret.
    InsertAlignTab {
        /// Left, centre or right.
        align: bo_model::TabAlign,
        /// Relative to the indents instead of the margins.
        #[serde(default)]
        indent: bool,
        /// Leader.
        #[serde(default)]
        leader: Option<bo_model::TabLeader>,
    },
    /// Insert a simple field such as `PAGE` or `NUMPAGES` (§17.16.5.44, §17.16.5.42).
    InsertField {
        /// Field instruction (e.g. `PAGE`).
        instr: String,
    },
    /// Ctrl+F9 over a selection: the selected text becomes the code of a new field (§17.16.1)
    /// that shows its result at once (`count` 0: nothing selected).
    InsertFieldFromSelection,
    /// Enclose characters (§17.16.5.17 EQ `\o\ac`): `text` in a frame in place of the start of
    /// the selection that reads it, or of the enclosed character there (`none`: without frame).
    Enclose {
        /// One character, or two narrow ones.
        text: String,
        /// The frame.
        shape: bo_model::enclose::EncloseShape,
        /// Whether the text or the frame gives way.
        style: bo_edit::enclose::EncloseStyle,
    },
    /// What `enclose` would act on → `enclosed`.
    EncloseInfo,
    /// Insert a footnote (or endnote) at the caret (§17.11.14, §17.11.7).
    InsertNote {
        /// Insert an endnote instead of a footnote.
        #[serde(default)]
        endnote: bool,
        /// Initial note text.
        #[serde(default)]
        text: String,
    },
    /// Replace the text of a footnote or endnote.
    SetNoteText {
        /// `true` = endnote, `false` = footnote.
        #[serde(default)]
        endnote: bool,
        /// Note id.
        id: i32,
        /// New note text.
        text: String,
    },
    /// List the footnotes and endnotes.
    Notes,
    /// Edit a footnote/endnote in place on its page (caret at the end of its text).
    EditNote {
        /// `true` = endnote, `false` = footnote.
        #[serde(default)]
        endnote: bool,
        /// Note id.
        id: i32,
    },
    /// Footnote/endnote numbering and placement of the caret's section or the document
    /// (§17.11.11 footnotePr, §17.11.4 endnotePr).
    SetNoteOptions {
        /// `true` = endnote options, `false` = footnote options.
        #[serde(default)]
        endnote: bool,
        /// Numbering format, start, restart and position.
        options: bo_edit::section::NoteOptions,
        /// Apply to the caret's section or the whole document.
        #[serde(default)]
        scope: SetupScope,
    },
    /// Clear character and paragraph formatting of the selection.
    ClearFormatting,
    /// Format Painter: pick the formatting at the selection.
    PickFormat,
    /// Format Painter: apply the picked formatting to the selection.
    ApplyFormat,
    /// Format Painter: forget the picked formatting.
    CancelFormat,
    /// Fonts for the font picker (bundled faces and substituted names).
    FontList,
    /// Insert a shape (`preset`, §20.1.10.56 ST_ShapeType) or a text box anchored at
    /// the caret, `width` × `height` points; a text box opens for typing.
    InsertShape {
        /// Preset geometry name (default `rect`).
        #[serde(default = "rect")]
        preset: String,
        /// Insert a text box (a shape holding `txbxContent`) instead of a plain shape.
        #[serde(default)]
        text_box: bool,
        /// Width in points.
        width: f32,
        /// Height in points.
        height: f32,
    },
    /// Selection pane: select a drawing object of the body. An open text box, header or note
    /// closes first; `setSelection` would move the caret inside it.
    SelectDrawing {
        /// The selection that covers it (`docObjects`).
        selection: Selection,
    },
    /// Selection pane: name the drawing object at (`para`, `at`), hide it or show it again
    /// (§20.4.2.5 docPr `name` / `hidden`). Only a floating object can be hidden.
    SetDrawingLabel {
        /// Body paragraph id of the anchor.
        para: usize,
        /// Index-text offset of the anchor in that paragraph.
        at: usize,
        /// New name; empty gives back the automatic one.
        #[serde(default)]
        name: Option<String>,
        /// Hide or show.
        #[serde(default)]
        hidden: Option<bool>,
    },
    /// Move the drawing object at (`para`, `at`) by (`dx`, `dy`) points and/or resize
    /// it to `width` × `height` points (§20.4.2.3 anchor, §20.4.2.7 extent).
    SetDrawingFrame {
        /// Body paragraph id of the anchor.
        para: usize,
        /// Index-text offset of the anchor in that paragraph.
        at: usize,
        /// Horizontal move in points (0 = none).
        #[serde(default)]
        dx: f32,
        /// Vertical move in points (0 = none).
        #[serde(default)]
        dy: f32,
        /// New width in points; `None` keeps the width.
        #[serde(default)]
        width: Option<f32>,
        /// New height in points; `None` keeps the height.
        #[serde(default)]
        height: Option<f32>,
    },
    /// Open the text box at (`para`, `at`) for typing (caret at the end of its text).
    EditTextBox {
        /// Body paragraph id of the anchor.
        para: usize,
        /// Index-text offset of the anchor in that paragraph.
        at: usize,
    },
    /// Close the text box editor.
    CloseTextBox,
    /// Paragraph and character styles for the style gallery (§17.7.4.14 qFormat first).
    StyleList,
    /// Replace the open document by a new one from a built-in template.
    NewFromTemplate {
        /// Template id.
        id: String,
        /// File name of the new document.
        name: String,
    },
    /// Check the document against Nghị định 30/2020/NĐ-CP (administrative document
    /// format): `adminFormat` of the result lists the deviations.
    CheckAdminFormat,
    /// Correct the fixable deviations from Nghị định 30/2020/NĐ-CP (font, size, style,
    /// alignment, paper, margins, body spacing, page number from page 2) in one undoable
    /// edit; `adminFormat` of the result is the check after the fix.
    FixAdminFormat {
        /// Issue ids to fix (every occurrence of each); `None`: every fixable issue.
        #[serde(default)]
        ids: Option<Vec<String>>,
    },
    /// Design tab state: page colour, page borders, watermark, themes, style sets.
    Design,
    /// Set (`None`: remove) the page colour (§17.2.1 background), `RRGGBB`.
    SetPageColor {
        /// New colour.
        #[serde(default)]
        color: Option<String>,
    },
    /// Page colour with a fill effect (Design › Page Color › Fill Effects: the VML page
    /// background, ECMA-376 Part 4 §19.1.2.5): `color` `RRGGBB` (the first colour), `fill`
    /// the effect (`None`: keep the plain colour), `picture` base64 bytes of a texture /
    /// pattern / picture added as the fill's media part.
    SetPageFill {
        /// Page colour.
        #[serde(default)]
        color: Option<String>,
        /// Fill effect.
        #[serde(default)]
        fill: Option<Box<bo_model::PageFill>>,
        /// Picture bytes (base64).
        #[serde(default)]
        picture: Option<String>,
    },
    /// Set (`None`: remove) the page borders (§17.6.10 pgBorders).
    SetPageBorders {
        /// New borders.
        #[serde(default)]
        borders: Option<bo_edit::design::PageBordersSpec>,
        /// Apply to the caret's section or the whole document.
        #[serde(default)]
        scope: SetupScope,
    },
    /// Set (`None`: remove) the text or picture watermark of every page.
    SetWatermark {
        /// New watermark.
        #[serde(default)]
        watermark: Option<crate::design::WatermarkSpec>,
    },
    /// Apply a BlueOffice document theme (fonts and colours).
    ApplyTheme {
        /// Theme id (`ocean`, `bamboo`, `sunset`, `slate`).
        id: String,
    },
    /// Apply the theme of a theme file (`.thmx`) or of another document, workbook or
    /// presentation (base64 bytes) — colours, fonts and effects (CORE-FMT-001).
    /// Refused with `noTheme` when the file has none.
    ApplyThemeFile {
        /// File bytes, base64.
        file: String,
    },
    /// The document's theme as a `.thmx` file (`design.themeFile`, base64).
    SaveThemeFile,
    /// Apply a document style set: the looks of Title / Heading 1 / Heading 2
    /// (`bo_edit::design::DOC_STYLE_SETS`; Design › Document Formatting gallery).
    ApplyDocumentStyleSet {
        /// Style set id (`standard`, `capital`, `lotus`, `river`, `harbor`, `quiet`, `bold`).
        id: String,
    },
    /// Apply an own document style set: the looks of Title, Heading 1 and Heading 2.
    ApplyHeadLooks {
        /// In that order.
        heads: [bo_edit::design::HeadLook; 3],
    },
    /// Apply theme effects (Design › Effects): BlueOffice's own effect sets written as the
    /// theme's §20.1.4.1.14 fmtScheme effect styles (§20.1.4.1.12 effectStyleLst), keeping
    /// its colours and fonts.
    ApplyThemeEffects {
        /// Effect set id (`flat`, `soft`, `lifted`, `glow`, `inset`, `gloss`, `outline`,
        /// `deep`).
        id: String,
    },
    /// Design › Colors › Customize Colors… / Fonts › Customize Fonts… (round 15): the
    /// theme with these §20.1.6.2 clrScheme slots (dk1 lt1 dk2 lt2 accent1–6 hlink folHlink,
    /// RRGGBB) and / or §20.1.4.1.24 / .25 major / minor Latin fonts, named `name`.
    ApplyThemeParts {
        /// Twelve scheme colours in schema order.
        #[serde(default)]
        colors: Option<Vec<String>>,
        /// Heading font.
        #[serde(default)]
        major: Option<String>,
        /// Body font.
        #[serde(default)]
        minor: Option<String>,
        /// Name of the colour or font scheme.
        #[serde(default)]
        name: Option<String>,
    },
    /// Apply a paragraph-spacing style set.
    ApplyStyleSet {
        /// Id of one of `bo_edit::design::STYLE_SETS`.
        id: String,
    },
    /// Paragraph Spacing › Custom: the spacing of the default paragraph style (§17.3.1.33);
    /// nothing given: what the document defaults say.
    SetDefaultSpacing {
        /// Before a paragraph, twips.
        #[serde(default)]
        before: Option<i32>,
        /// After a paragraph, twips.
        #[serde(default)]
        after: Option<i32>,
        /// Lines in 240ths.
        #[serde(default)]
        line: Option<u32>,
    },
    /// View layout: print pages, web (text reflows to `width` points) or draft.
    SetViewLayout {
        /// Layout.
        #[serde(default)]
        mode: crate::views::ViewMode,
        /// Window width in points (web layout; absent keeps the last one).
        #[serde(default)]
        width: Option<f32>,
        /// Column height in points (Read Mode; absent keeps the last one).
        #[serde(default)]
        height: Option<f32>,
        /// Page (0-based, of the layout before) whose place is wanted in the new layout
        /// (→ `anchorPage`).
        #[serde(default)]
        anchor_page: Option<usize>,
        /// Immersive Reader settings (with `mode: "immersive"`; absent keeps the last).
        #[serde(default)]
        immersive: Option<crate::views::Immersive>,
    },
    /// Table gridlines of the view: borderless cell edges shown dashed, never printed.
    ShowTableGridlines {
        /// Shown.
        on: bool,
    },
    /// Shade the merge fields in the view (Mailings › Highlight Merge Fields).
    HighlightMergeFields {
        /// Shaded.
        on: bool,
    },
    /// The table line within `reach` of a point (result `rects`: one box without width or
    /// height, a query of the eraser).
    TableLineAt {
        /// 0-based page index.
        page: usize,
        /// Points from the page's left edge.
        x: f32,
        /// Points from the page's top edge.
        y: f32,
        /// Farthest distance in points.
        reach: f32,
    },
    /// Where a table lies on a page (result `table_frame`; a query): the one at or near a
    /// point, without a point the caret's.
    TableFrame {
        /// 0-based page index.
        page: usize,
        /// Points from the page's left edge.
        #[serde(default)]
        x: Option<f32>,
        /// Points from the page's top edge.
        #[serde(default)]
        y: Option<f32>,
    },
    /// Laid-out height of the caret's table row in twips (result `count`; a query).
    TableRowHeight,
    /// Show or hide formatting marks (¶ · → ↵) in the view's page display lists.
    ShowFormattingMarks {
        /// Show them all (the ¶ button).
        on: bool,
        /// Kinds shown on their own while not all are (File › Options › Display);
        /// absent: unchanged.
        #[serde(default)]
        kinds: Option<crate::views::MarkKinds>,
    },
    /// Document outline (`outline`): top-level paragraphs with their outline level.
    Outline,
    /// Set the outline level of a paragraph through the heading styles (§17.3.1.20).
    SetOutlineLevel {
        /// Body paragraph id (absent: the caret's paragraph).
        #[serde(default)]
        para: Option<usize>,
        /// 0-based level; absent = body text.
        #[serde(default)]
        level: Option<u8>,
    },
    /// Move a heading with its subordinate content (or a body paragraph) up or down.
    MoveOutline {
        /// Body paragraph id (absent: the caret's paragraph).
        #[serde(default)]
        para: Option<usize>,
        /// Up (`true`) or down.
        up: bool,
    },
    /// Move a heading with its subordinate content before body paragraph `before`
    /// (absent: to the end of the document) — drag and drop in the outline.
    MoveOutlineTo {
        /// Body paragraph id of the heading.
        para: usize,
        /// Body paragraph id of the target block.
        #[serde(default)]
        before: Option<usize>,
    },
    /// Outline view: the text of a top-level paragraph typed in place (only the changed
    /// part is replaced; one undo step).
    SetOutlineText {
        /// Body paragraph id.
        para: usize,
        /// New text of the paragraph (plain text).
        text: String,
    },
    /// Find results with context (`results`, `matches`, `highlights`).
    FindResults {
        /// Text to look for.
        query: String,
        /// Match case, whole word and regular-expression options.
        #[serde(default)]
        options: FindOptions,
    },
    /// Layout tab state: columns, line numbers, hyphenation, text direction, drop cap.
    PageLayout,
    /// Text columns (§17.6.4 cols) of the caret's section, every section or from
    /// the caret's paragraph on.
    SetColumns {
        /// Columns.
        columns: bo_edit::page_layout::ColumnsSpec,
        /// Where they apply.
        #[serde(default)]
        scope: bo_edit::page_layout::LayoutScope,
    },
    /// Line numbering (§17.6.8 lnNumType; `None`: off).
    SetLineNumbering {
        /// Numbering.
        #[serde(default)]
        numbering: Option<bo_model::LineNumbering>,
        /// Caret's section or every section.
        #[serde(default)]
        scope: SetupScope,
    },
    /// Format and first number of the pages of the caret's section (§17.6.12 pgNumType).
    SetPageNumbers {
        /// `decimal`, `lowerRoman` …
        #[serde(default)]
        format: bo_model::PageNumberFormat,
        /// First page number; `None`: on from the section before.
        #[serde(default)]
        start: Option<u32>,
    },
    /// Take the page numbers out of the headers and footers of the caret's section.
    RemovePageNumbers,
    /// Text direction of sections (§17.6.20 textDirection: `tbRl`, `btLr`; `None`:
    /// horizontal).
    SetSectionTextDirection {
        /// `ST_TextDirection` value.
        #[serde(default)]
        dir: Option<String>,
        /// Caret's section or every section.
        #[serde(default)]
        scope: SetupScope,
    },
    /// Manage Styles › Set Defaults: document defaults (§17.7.5.1 docDefaults) from the
    /// set fields of a `FindFormat` (font, size, colour, indents, alignment, spacing).
    SetDocDefaults {
        /// The defaults to set.
        format: Box<bo_edit::find::FindFormat>,
    },
    /// Default tab stop interval in twips (§17.15.1.25 defaultTabStop; Tabs dialog).
    SetDefaultTabStop {
        /// New interval (twips).
        twips: i32,
    },
    /// Hyphenation settings of the document (§17.15.1.10 autoHyphenation, …).
    SetHyphenation {
        /// New settings.
        hyphenation: bo_model::Hyphenation,
    },
    /// Drop cap of the caret's paragraph (§17.3.1.11 framePr; `None`: remove).
    SetDropCap {
        /// New drop cap.
        #[serde(default)]
        drop_cap: Option<bo_edit::page_layout::DropCapSpec>,
    },
    /// Insert a signature line at the caret (ECMA-376 Part 4, §19.2.2.30).
    InsertSignatureLine {
        /// What the dialog asked for.
        #[serde(default)]
        spec: bo_edit::sigline::SignatureLineSpec,
        /// Braced GUID of the line (host-generated); derived when absent.
        #[serde(default)]
        id: Option<String>,
    },
    /// The document's signature lines (answer: `signatureLines`).
    SignatureLines,
    /// Pictures of line `id` as signed and as invalid, for its signature
    /// ([MS-OFFCRYPTO] idValidSigLnImg / idInvalidSigLnImg; answer:
    /// `signatureLineImages`).
    SignatureLineImages {
        /// The line id.
        id: String,
        /// Typed name.
        #[serde(default)]
        text: String,
        /// Signer's picture (PNG / JPEG, base64).
        #[serde(default)]
        image_base64: Option<String>,
        /// Signing date shown on the line (`YYYY-MM-DD`).
        #[serde(default)]
        date: String,
    },
    /// Show the verification result on the signed lines (display only).
    SetSignatureLineStatus {
        /// Result per line id.
        lines: Vec<crate::sigline::LineStatus>,
    },
    /// Block (column) selection with the mouse (Alt+drag): start a block at a point, or move
    /// its moving corner there (`extend`).
    BlockSelect {
        /// 0-based page index.
        page: usize,
        /// Horizontal position in points from the page's left edge.
        x: f32,
        /// Vertical position in points from the page's top edge.
        y: f32,
        /// Move the moving corner of the current block (a drag).
        #[serde(default)]
        extend: bool,
    },
    /// Block selection from the keyboard (Ctrl+Shift+F8, then arrows): move the block's
    /// moving corner, starting a block at the caret first.
    BlockMove {
        /// How the corner moves.
        motion: Motion,
    },
    /// Select more text besides the present selection (Ctrl+drag): starts a further range at a
    /// point; `dragTo` extends it.
    AddRange {
        /// 0-based page index.
        page: usize,
        /// Horizontal position in points from the page's left edge.
        x: f32,
        /// Vertical position in points from the page's top edge.
        y: f32,
    },
    /// Select several ranges of the main text; the last one is where typing goes.
    SelectRanges {
        /// The ranges, in any order.
        ranges: Vec<Selection>,
    },
    /// Select all text of the main text with the formatting of the text at the selection.
    SelectSimilar,
    /// End the block selection (Esc).
    BlockClear,
    /// Drag-and-drop of the selected main text: move it to `to`, or copy it there (Ctrl held).
    MoveText {
        /// Drop position.
        to: Pos,
        /// Copy instead of moving.
        #[serde(default)]
        copy: bool,
    },
}

fn yes() -> bool {
    true
}

fn rect() -> String {
    "rect".into()
}

fn one() -> u8 {
    1
}

/// Clipboard payload returned by copy/cut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClipOut {
    /// Plain-text form.
    pub text: String,
    /// HTML form.
    pub html: String,
    /// BlueOffice internal form (lossless within the suite).
    pub internal: String,
    /// Picture of the copied main-text content as laid out (PNG, base64), for
    /// pasting as a picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub png: Option<String>,
    /// Rich Text Format (`clipForms`), base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtf: Option<String>,
    /// The drawing office programs share (`clipForms`), base64: of a copy that is only
    /// pictures, charts and diagrams.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<String>,
    /// The copy is one embedded object, and the RTF has it as such (`clipForms`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub object: bool,
}

/// See [`EditResult::left_out`].
pub(crate) fn left_out(s: &bo_edit::Session) -> Option<usize> {
    Some(s.take_left_out()).filter(|n| *n > 0)
}

impl From<bo_edit::Clip> for ClipOut {
    fn from(c: bo_edit::Clip) -> Self {
        Self {
            text: c.text,
            html: c.html,
            internal: c.internal,
            png: None,
            rtf: None,
            drawing: None,
            object: false,
        }
    }
}

/// Result of a command.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    /// Document summary (pages, words, name, …).
    pub info: crate::DocInfo,
    /// Selection after the command.
    pub selection: Selection,
    /// Caret rectangle of the selection focus; `None` when it is not laid out.
    pub caret: Option<CaretRect>,
    /// Highlight rectangles of a range selection.
    pub rects: Vec<SelRect>,
    /// Every selected range in document order, when there are several.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub text_ranges: Vec<Selection>,
    /// Pages whose display list changed (all pages after a page-count change).
    pub dirty: Vec<usize>,
    /// Ribbon formatting state at the selection.
    pub format: Box<FormatState>,
    /// Document changed since it was opened or last saved.
    pub modified: bool,
    /// Matches of `find`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches: Option<Vec<Match>>,
    /// Number of replacements of `replaceAll`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// Where the table asked for lies on its page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_frame: Option<Box<crate::table_frame::TableFrame>>,
    /// The line `tableLineAt` found, as a pen (Border Sampler).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_pen: Option<bo_edit::BorderPen>,
    /// Highlight rectangles of every match (`find` with `highlight`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlights: Option<Vec<SelRect>>,
    /// Clipboard payload of `copy` / `cut`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<ClipOut>,
    /// `paste` brought content copied in another document.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pasted_other: bool,
    /// Objects `paste` left out, because what they show did not come along.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<usize>,
    /// Error message of a command that could not be applied (state is unchanged).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// File bytes of `exportFile`, base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Review pane state; present after document changes and review commands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewState>,
    /// Cross-reference targets (`crossReferenceTargets`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<bo_edit::RefTarget>>,
    /// Mail-merge state (after merge commands and `state`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<crate::merge::MergeState>,
    /// What the document is in a mail merge (absent: a normal document).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_kind: Option<bo_model::MergeKind>,
    /// Mail-merge results (records, prompts, output files and e-mails, presets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_out: Option<Box<crate::merge_cmd::MergeOut>>,
    /// Change to share and selection offsets while collaborating (Engine::collab_start).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collab: Option<crate::collab::CollabOut>,
    /// The equation the selection covers or the caret follows (CORE-MATH-007).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equation: Option<crate::equation::EquationInfo>,
    /// The phonetic guide the selection covers or the caret follows (§17.3.3.25 ruby).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ruby: Option<bo_edit::charfx::RubySpec>,
    /// Answer of `encloseInfo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosed: Option<bo_edit::enclose::EncloseInfo>,
    /// The content control around the caret (§17.5.2 sdt).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlInfo>,
    /// ASK / FILLIN questions of `fieldPrompts`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_prompts: Option<Vec<bo_edit::merge::rules::Prompt>>,
    /// The table of contents (`tocState`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc: Option<Box<bo_edit::toc::TocState>>,
    /// Footnote and endnote options at the caret (`noteSetup`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_setup: Option<Box<bo_edit::NoteSetup>>,
    /// Kinds of captions (`captionState`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captions: Option<Vec<bo_edit::captions::CaptionSeq>>,
    /// Places Go To can move to (`goToPlaces`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub places: Option<Vec<Pos>>,
    /// The field the selection covers or the caret touches (§17.16).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<FieldInfo>,
    /// The legacy form field at the caret (§17.16.17 ffData).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_field: Option<bo_edit::forms::FormFieldInfo>,
    /// Form field results are not shaded (§17.15.1 doNotShadeFormData).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub form_shading_off: bool,
    /// The document's editing restriction (§17.15.1.29 documentProtection).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protection: Option<crate::forms::ProtectionInfo>,
    /// Equation templates (`equationTemplates`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub templates: Option<Vec<EquationTemplate>>,
    /// The gallery of `mathStructures`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structures: Option<Vec<MathSection>>,
    /// The equation settings of the document (`mathOptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub math_options: Option<crate::math_options::MathOptions>,
    /// Misspelt words (`spelling`, ignore / add-word commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spelling: Option<Vec<crate::spell::SpellMark>>,
    /// The word being typed has no mark yet: ask again once the caret left it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub spelling_held: bool,
    /// Misspelt word at a point (`spellAt`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell: Option<crate::spell::SpellInfo>,
    /// The point is in the `header` or `footer` area of its page (`spellAt`, body open).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<&'static str>,
    /// Open header/footer editor (selection and caret are in it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<crate::story::StoryState>,
    /// Footnotes and endnotes (`notes`, note commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<NoteInfo>>,
    /// Font picker entries (`fontList`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fonts: Option<Vec<crate::fonts::FontChoice>>,
    /// Drawing object (shape, text box) under the last click or just changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<crate::textbox::DrawingInfo>,
    /// Style gallery (`styleList`): paragraph and character styles of the document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub styles: Option<Vec<crate::gallery::StyleEntry>>,
    /// Current AutoCorrect options (`autoCorrect` command).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autocorrect: Option<Box<bo_edit::AutoCorrectOptions>>,
    /// The rule AutoCorrect applied after the typed character (one undo step).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrected: Option<bo_edit::autocorrect::Rule>,
    /// Check document report (`inspect` and the inspector commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inspection: Option<Box<crate::inspect::Report>>,
    /// Document properties (`docProperties`, `setDocProperties`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_properties: Option<Box<crate::props::DocProperties>>,
    /// Whole-document spelling and grammar check (`proofCheck`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<Box<crate::proof::ProofReport>>,
    /// Proofing options (`proofOptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_options: Option<crate::proof::ProofOptionsOut>,
    /// The Format Painter holds picked formatting.
    pub painter: bool,
    /// Design tab state (design commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design: Option<Box<crate::design::DesignState>>,
    /// Protection state (security commands; after edits while regions are shown).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<crate::security::SecurityInfo>,
    /// Document outline (`outline` and outline commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Vec<crate::views::OutlineItem>>,
    /// Find results with context (`findResults`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub results: Option<Vec<crate::views::FindResult>>,
    /// Layout tab state (page layout commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_layout: Option<Box<bo_edit::page_layout::PageLayoutState>>,
    /// Administrative format check (`checkAdminFormat`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_format: Option<Box<crate::templates::check::FormatReport>>,
    /// Signature lines of the document (signature line commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_lines: Option<Vec<bo_edit::sigline::SignatureLineInfo>>,
    /// Pictures for signing a line (`SignatureLineImages`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_line_images: Option<crate::sigline::SignatureLineImages>,
    /// Drawing objects of the document (`docObjects`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objects: Option<Vec<crate::doc_objects::DocObject>>,
    /// Hand drawing of the document (Draw tab commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<Box<crate::doc_ink::DocInkOut>>,
    /// The picture at the selection (picture tools commands, CORE-PIC-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Box<crate::picture_tools::PictureInfo>>,
    /// Custom XML parts and their nodes (custom XML commands, §15.2.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_xml: Option<Vec<bo_edit::custom_xml::CustomXmlInfo>>,
    /// Sources, reference style and citation at the caret (citation commands, CORE-CITE-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cite: Option<Box<crate::cite::CiteInfo>>,
    /// Read-aloud text and highlight rectangles (`speechText`, `speechRects`, CORE-LANG-003).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speech: Option<Box<crate::speech::SpeechInfo>>,
    /// Text segments of the body paragraphs (`translationSegments`, CORE-LANG-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<Vec<bo_edit::translate::TextSegment>>,
    /// Page of the new view layout where `setViewLayout`'s `anchorPage` starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_page: Option<usize>,
    /// The list at the caret or of a list style (`listDefinition`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_def: Option<Box<crate::doc_lists::ListDef>>,
    /// Style management answer (style commands, DOC-STYLE-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_mgr: Option<Box<crate::doc_styles::StyleMgrOut>>,
    /// Word count of the document and the selection (`wordCount`, CORE-UI-007).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<crate::word_count::WordCountInfo>,
    /// Building blocks answer (building block commands, DOC-BB-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Box<crate::blocks::BlocksOut>>,
    /// The caret inside an equation (CORE-MATH-010); `caret` / `rects` then show it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub math: Option<crate::math_edit::MathState>,
}

impl crate::Engine {
    /// [`crate::Engine::command_json`] without the watch on restricted editing.
    pub(crate) fn command_json_free(&mut self, json: &str) -> crate::Result<String> {
        let mut v: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| crate::EngineError::BadCommand(e.to_string()))?;
        let now = v
            .as_object_mut()
            .and_then(|o| o.remove("now"))
            .and_then(|n| n.as_f64());
        // Pictures and shapes of the header or footer that is open.
        if let Some(r) = self.story_object_json(&v, now)? {
            return Ok(r);
        }
        // Macro source, read-only (CORE-VBA-002).
        if crate::vba_view::is_command(&v) {
            self.session
                .as_ref()
                .ok_or(crate::EngineError::NoDocument)?;
            return Ok(crate::vba_view::answer(self.vba.as_deref()));
        }
        if let Some(tag) = crate::ui_language::asked(&v) {
            let r = self.doc_ui_language(tag)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Document-open set-up in one call (CORE-MISC-003).
        if let Some(oc) = crate::open_setup::OpenSetup::parse(&v) {
            let r = self.doc_open_setup(oc, now.map(|ms| ms as i64))?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(sc) = crate::security::SecurityCommand::parse(&v) {
            let r = self.doc_security(sc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Round 22: style shortcut keys saved in the document
        // (`{"cmd":"setStyleKey","key":code,"style":"Heading 1"|null}`).
        if v.get("cmd").and_then(serde_json::Value::as_str) == Some("setStyleKey") {
            let key = v
                .get("key")
                .and_then(serde_json::Value::as_u64)
                .and_then(|k| u16::try_from(k).ok())
                .ok_or_else(|| crate::EngineError::BadCommand("key".into()))?;
            let style = v.get("style").and_then(serde_json::Value::as_str);
            let read_only = self.sec.read_only;
            let s = self
                .session
                .as_mut()
                .ok_or(crate::EngineError::NoDocument)?;
            let error = if read_only {
                Some(crate::security::READ_ONLY.to_owned())
            } else {
                s.set_style_key(key, style).err().map(|e| e.to_string())
            };
            let r = self.edit_result(Vec::new(), (None, None, None), error)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Go To: lines, tables, fields, equations.
        if v.get("cmd").and_then(serde_json::Value::as_str) == Some("goToPlaces") {
            let kind = serde_json::from_value(v["kind"].clone())
                .map_err(|e| crate::EngineError::BadCommand(e.to_string()))?;
            let r = self.go_to_places_result(kind)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // The drawing objects of the Selection pane.
        if v.get("cmd").and_then(serde_json::Value::as_str) == Some("docObjects") {
            let r = self.doc_objects_result()?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(r) = self.doc_drawing_steps_command(&v, now)? {
            return Ok(r);
        }
        if let Some(r) = self.doc_group_command(&v)? {
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Draw tab: ink (CORE-INK-001 in BlueDoc).
        if let Some(r) = self.doc_ink_command(&v)? {
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // The Layout dialog of a drawing object and the live preview of the galleries.
        if let Some(r) = self.doc_drawing_layout_command(&v, now.map(|ms| ms as i64))? {
            return Ok(r);
        }
        if let Some(r) = self.doc_patterns_query(&v) {
            return Ok(r);
        }
        if let Some(r) = self.source_document_query(&v) {
            return Ok(r);
        }
        if let Some(r) = self.doc_points_command(&v)? {
            return Ok(r);
        }
        if let Some(r) = self.doc_preview_command(&v) {
            return Ok(r);
        }
        if let Some(r) = self.manual_hyphen_command(&v) {
            return Ok(r);
        }
        // Round 19: Picture Styles (border, effects, artistic effects, quick styles).
        if let Some(pc) = crate::doc_picstyle::PicStyleCommand::parse(&v) {
            let r = self.doc_picture_style(&pc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Round 20: Shape Format fills, transparency, Shape Effects, WordArt Styles.
        if let Some(sc) = crate::doc_shapestyle::ShapeStyleCommand::parse(&v) {
            let r = self.doc_shape_style(&sc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(pc) = crate::picture_tools::PictureCommand::parse(&v) {
            let r = self.doc_picture_command(pc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // SmartArt (CORE-SMART-005); BlueSlide's go through the slide command bridge.
        if let Some(sc) = crate::doc_smartart::DocSmartArtCommand::parse(&v) {
            return Ok(self.doc_smartart_command(sc)?.to_string());
        }
        // Charts (CORE-CHART-007); BlueSlide's go through the slide command bridge.
        if self.pres.is_none() {
            if let Some(cc) = crate::doc_chart::DocChartCommand::parse(&v) {
                return Ok(self.doc_chart_command(cc)?.to_string());
            }
        }
        if let Some(on) = crate::form_shading::parse(&v) {
            let r = self.doc_form_shading(on)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(xc) = crate::custom_xml::CustomXmlCommand::parse(&v) {
            let r = self.doc_custom_xml_command(xc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Citations and bibliography (CORE-CITE-001).
        if let Some(cc) = crate::cite::CiteCommand::parse(&v) {
            let r = self.doc_cite_command(cc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Embedded and linked workbooks (CORE-EMBED-001).
        if let Some(oc) = crate::ole::OleCommand::parse(&v) {
            let r = self.doc_ole_command(oc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(ic) = crate::include_file::IncludeCommand::parse(&v) {
            let r = self.include_file_command(&ic)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(rc) = crate::merge_rules_view::RuleListCommand::parse(&v) {
            let r = self.merge_rule_list_command(rc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(lc) = crate::doc_lists::ListCommand::parse(&v) {
            let r = self.doc_list_command(lc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(sc) = crate::doc_styles::StyleCommand::parse(&v) {
            let r = self.doc_style_command(sc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Insert › Links › Bookmark (§17.13.6.2 bookmarkStart): add / delete / go to, and the
        // list of the main text's bookmarks (`bookmarkList` → `{"bookmarks":[…]}`).
        if v.get("cmd").and_then(serde_json::Value::as_str) == Some("bookmarkList") {
            let list = self.doc_bookmarks();
            return Ok(serde_json::json!({ "bookmarks": list }).to_string());
        }
        if let Some(bc) = crate::doc_bookmarks17::BookmarkCommand::parse(&v) {
            let r = self.doc_bookmark_command(bc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // The AutoText suggestion alone, asked at every pause in typing: no list, no layout.
        if v.get("cmd").and_then(serde_json::Value::as_str) == Some("buildingBlocks")
            && v.get("tip").and_then(serde_json::Value::as_bool) == Some(true)
        {
            return Ok(serde_json::json!({ "autoTextTip": self.autotext_tip() }).to_string());
        }
        if let Some(bc) = crate::blocks::BlockCommand::parse(&v) {
            let r = self.doc_block_command(bc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(tc) = crate::translate::TranslateCommand::parse(&v) {
            let r = self.doc_translate_command(tc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(wc) = crate::word_count::WordCountCommand::parse(&v) {
            let r = self.doc_word_count(&wc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(sc) = crate::speech::SpeechCommand::parse(&v) {
            let r = self.doc_speech_command(sc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        let cmd: Command =
            serde_json::from_value(v).map_err(|e| crate::EngineError::BadCommand(e.to_string()))?;
        let r = self.command_at(cmd, now.map(|ms| ms as i64))?;
        Ok(serde_json::to_string(&r).unwrap_or_default())
    }

    /// Set the clock (Unix milliseconds) used to date new revisions and comments.
    ///
    /// The clock stays fixed for later commands that carry no host time of their own.
    pub fn set_clock_ms(&mut self, ms: i64) {
        self.clock_fixed = Some(ms);
        self.apply_clock_ms(ms);
    }

    /// Host's local time minus UTC in minutes, for DATE and TIME fields (§17.16.5.16,
    /// §17.16.5.68 show the local date and time; revision dates stay UTC).
    pub fn set_utc_offset_minutes(&mut self, minutes: i32) {
        self.utc_offset_min = Some(minutes);
        crate::slide_edit::page_master::set_utc_offset_minutes(minutes);
        if let Some(ms) = self.clock_fixed.or_else(crate::review::system_ms) {
            self.apply_clock_ms(ms);
        }
    }

    /// Clock of a host whose `std` has none (browser WASM): Unix milliseconds and local time
    /// minus UTC in minutes, for the date fields of new handout / notes masters. The
    /// document's own clock stays as [`Engine::set_clock_ms`] left it.
    pub fn set_host_clock(ms: i64, utc_offset_minutes: i32) {
        crate::slide_edit::page_master::set_host_clock_ms(ms);
        crate::slide_edit::page_master::set_utc_offset_minutes(utc_offset_minutes);
    }

    pub(crate) fn apply_clock_ms(&mut self, ms: i64) {
        let local = self
            .utc_offset_min
            .map(|m| crate::review::iso_date(ms + i64::from(m) * 60_000));
        if let Some(s) = self.session.as_mut() {
            s.set_clock(Some(crate::review::iso_date(ms)));
            s.set_local_clock(local);
        }
    }

    /// The shapes of a drawing another program copied as a copy of another document.
    fn clip_of_drawing(&self, drawing: &[u8]) -> Option<String> {
        let canvas = bo_drawingml::clipboard::read_canvas(drawing)?;
        let page = &self.session.as_ref()?.doc().sections.first()?.page;
        let width = page.width.0 - page.margin_left.0 - page.margin_right.0;
        let doc = bo_docx::document_of_canvas(&canvas, i64::from(width.max(1440)) * 635)?;
        // What a page of the same copy would end with: a table has no paragraph after it.
        let table = doc.sections.last().is_some_and(
            |s| matches!(s.blocks.last(), Some(bo_model::Block::Paragraph(p)) if p.runs.is_empty()),
        );
        let end = if table {
            "<table><tr><td>x</td></tr></table>"
        } else {
            "<p>x</p>"
        };
        bo_edit::Session::clip_of_file(doc, end)
    }

    /// See [`Command::ClipForms`].
    pub(crate) fn clip_forms(
        &mut self,
        internal: Option<&str>,
        rtf: Option<&str>,
        html: Option<&str>,
        document: Option<&str>,
        drawing: Option<&str>,
    ) -> crate::Result<EditResult> {
        use base64::Engine as _;
        let base64 = base64::engine::general_purpose::STANDARD;
        let mut r = self.query_result()?;
        let mut out = ClipOut::from(bo_edit::Clip::default());
        out.rtf = internal
            .and_then(|i| {
                let draw =
                    &mut |doc: &bo_model::Document, o: &[bo_model::Image]| self.drawn(doc, o);
                bo_edit::rtf::from_clip(i, draw, &crate::clip_object::embedded)
            })
            .map(|b| {
                out.object = internal.is_some_and(bo_edit::rtf::is_object)
                    && b.windows(15).any(|w| w == b"{\\object\\objemb");
                base64.encode(b)
            });
        out.drawing = internal
            .and_then(|i| bo_edit::drawn::drawing_of_clip(i, &mut |doc, o| self.drawn(doc, o)))
            .map(|b| base64.encode(b));
        if let Some(d) = document.and_then(|t| base64.decode(t).ok()) {
            let clip = crate::clip_document::read(&d)
                .and_then(|d| bo_edit::Session::clip_of_file(d, html.unwrap_or("")));
            out.internal = clip.unwrap_or_default();
        }
        if let Some(d) = drawing.and_then(|t| base64.decode(t).ok()) {
            out.internal = self.clip_of_drawing(&d).unwrap_or_default();
        }
        if let Some(rtf) = rtf.and_then(|t| base64.decode(t).ok()) {
            if let Some(h) = html.filter(|h| !h.is_empty()) {
                out.html = bo_edit::rtf::fill_pictures(h, &rtf).unwrap_or_default();
            } else {
                let clip = self.session.as_ref().and_then(|s| s.clip_of_rtf(&rtf));
                out.internal = clip.unwrap_or_default();
            }
        }
        r.clip = Some(out);
        Ok(r)
    }

    /// Run a command at host time `now` (Unix ms; the system clock when absent).
    pub(crate) fn command_at(
        &mut self,
        cmd: Command,
        now: Option<i64>,
    ) -> crate::Result<EditResult> {
        if let Command::ClipForms {
            internal,
            rtf,
            html,
            document,
            drawing,
        } = &cmd
        {
            return self.clip_forms(
                internal.as_deref(),
                rtf.as_deref(),
                html.as_deref(),
                document.as_deref(),
                drawing.as_deref(),
            );
        }
        let click = match &cmd {
            Command::Click { page, x, y, .. } => Some((*page, *x, *y)),
            _ => None,
        };
        // Copy / cut: a picture of the selection before it changes (paste as picture).
        let picture = matches!(cmd, Command::Copy | Command::Cut)
            .then(|| self.selection_picture())
            .flatten();
        if matches!(cmd, Command::Copy | Command::Cut) {
            self.draw_selection();
        }
        // Editing inside an equation (CORE-MATH-010); its tracked changes are dated by the host
        // clock like other edits.
        if self.math.is_some() {
            if let Some(ms) = now.or(self.clock_fixed).or_else(crate::review::system_ms) {
                self.apply_clock_ms(ms);
            }
        }
        if let Some(r) = self.math_command(&cmd)? {
            return Ok(r);
        }
        if let Some(s) = self.session.as_mut() {
            s.set_typing_runs(self.typing_runs);
        }
        let labels = self.undo_labels_before();
        let learn = self.ac_learn_before(&cmd);
        let (kind, typed) = Self::undo_label_of(&cmd);
        let types = Self::types_a_word(&cmd);
        let mut r = self.block_wrap(cmd, now)?;
        self.follow_typed_word(types);
        self.undo_labels_after(labels, &kind, typed, &r);
        self.ac_learn_after(learn, &r);
        if self.math.is_some() {
            self.math_decorate(&mut r);
        }
        if let Some(c) = r.clip.as_mut() {
            c.png = picture;
        }
        // A click on a shape reports it so the host can show its frame and handles.
        let main = self.hf.is_none();
        if let Some((page, x, y)) = click.filter(|_| main && r.drawing.is_none()) {
            r.drawing = self.drawing_hit(page, x, y);
        }
        // So does whatever leaves a shape selected (Esc in its text, undo, a new format).
        if main && r.drawing.is_none() {
            r.drawing = self.selected_drawing();
        }
        Ok(r)
    }

    pub(crate) fn command_inner(
        &mut self,
        cmd: Command,
        now: Option<i64>,
    ) -> crate::Result<EditResult> {
        // Export to another format: nothing changes (also while filling in forms).
        if let Command::ExportFile { format } = &cmd {
            use base64::Engine as _;
            let out = self.export_as_at(format, now.or(self.clock_fixed));
            let mut r = self.query_result()?;
            match out {
                Ok(bytes) => {
                    r.file = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
                }
                Err(e) => r.error = Some(e.to_string()),
            }
            return Ok(r);
        }
        // Filling in forms (§17.15.1.29): only form fields, content controls and unprotected
        // sections change.
        let cmd = match self.session.as_ref() {
            Some(s) if self.hf.is_none() && self.note.is_none() => {
                match crate::forms::gate(cmd, s) {
                    Ok(c) => c,
                    Err(e) => {
                        let mut r = self.query_result()?;
                        r.error = Some(e.to_owned());
                        return Ok(r);
                    }
                }
            }
            _ => cmd,
        };
        if let Command::AutoCorrect { options, reset } = cmd {
            if reset {
                self.autocorrect = Some(bo_edit::AutoCorrectOptions::default());
            } else if let Some(o) = options {
                self.autocorrect = Some(*o);
            }
            // Until a host configures it, AutoCorrect is off (CLI, conversions, tests).
            let current = self
                .autocorrect
                .clone()
                .unwrap_or(bo_edit::AutoCorrectOptions {
                    enabled: false,
                    ..bo_edit::AutoCorrectOptions::default()
                });
            let mut r = self.query_result()?;
            r.autocorrect = Some(Box::new(current));
            return Ok(r);
        }
        // Read-only files and restricted editing: headers, notes and drawings
        // cannot be opened for editing (CORE-SEC-001).
        if self.stories_closed()
            && matches!(
                cmd,
                Command::EditHeaderFooter { .. }
                    | Command::RemoveHeaderFooter { .. }
                    | Command::EditNote { .. }
                    | Command::EditTextBox { .. }
                    | Command::InsertShape { .. }
                    | Command::SetDrawingFrame { .. }
                    | Command::SetDrawingLabel { .. }
                    | Command::SetHeaderLink { .. }
            )
        {
            let mut r = self.query_result()?;
            r.error = Some(if self.editing_restricted() {
                self.sec.refusal().into()
            } else {
                crate::forms::PROTECTED.into()
            });
            return Ok(r);
        }
        if let Some(mut r) = self.special_command(&cmd)? {
            // Header/footer and note editors mirror into the document: share it live.
            if r.collab.is_none() {
                r.collab = self.collab_after_edit();
            }
            return Ok(r);
        }
        let highlight = matches!(
            cmd,
            Command::Find {
                highlight: true,
                ..
            }
        );
        let mut extra = (None, None, None);
        let mut error = None;
        let mut changed = false; // set when the document version moves
        let mut relayout = false; // display options changed
        let review = matches!(
            cmd,
            Command::State
                | Command::Review
                | Command::SetTrackChanges { .. }
                | Command::ProtectDocument { .. }
                | Command::UnprotectDocument { .. }
                | Command::SetAuthor { .. }
                | Command::SetRevisionView { .. }
                | Command::SetMarkup(_)
                | Command::NextRevision { .. }
                | Command::SelectComment { .. }
                | Command::NextComment { .. }
                | Command::CompareWith { .. }
                | Command::CombineWith { .. }
        );
        if let Command::SetRevisionView { view } = cmd {
            relayout = self.set_markup(crate::markup::MarkupUpdate {
                mode: Some(crate::markup::MarkupOptions::mode_of(view)),
                ..Default::default()
            });
        }
        if let Command::SetMarkup(u) = &cmd {
            relayout = self.set_markup((**u).clone());
        }
        if let Command::ShowFieldCodes { on } = cmd {
            relayout |= self.field_codes != on;
            self.field_codes = on;
        }
        if let Command::SetAuthor { name } = &cmd {
            let n = name.trim();
            self.author = (!n.is_empty()).then(|| n.to_owned());
        }
        let note_cmd = matches!(
            cmd,
            Command::InsertNote { .. }
                | Command::SetNoteText { .. }
                | Command::SetNoteOptions { .. }
        );
        let merge_cmd = matches!(
            cmd,
            Command::State
                | Command::MergeData { .. }
                | Command::MergePreview { .. }
                | Command::MergeToDocument
                | Command::MergeInsertField { .. }
        );
        match &cmd {
            Command::SetSavePassword { password } => {
                self.set_save_password(password.as_deref());
            }
            Command::SaveFormat { ext } => {
                if self.set_save_format(ext).is_err() {
                    let mut r = self.query_result()?;
                    r.error = Some("saveFormat".into());
                    return Ok(r);
                }
            }
            Command::MergeData { name, base64 } => {
                match crate::merge::base64_decode(base64)
                    .ok_or_else(|| crate::EngineError::BadCommand("base64".into()))
                    .and_then(|b| crate::merge::read_data(&b, name))
                {
                    Ok(d) => {
                        self.set_merge_source(d);
                        relayout |= self.merge_preview.is_some();
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            }
            Command::MergePreview { record } => {
                let n = self.merge_order.len();
                let r = record.filter(|_| n > 0).map(|r| r.min(n - 1));
                relayout |= r != self.merge_preview;
                self.merge_preview = r;
            }
            Command::NewFromTemplate { id, name } => match crate::templates::build(id) {
                Some(doc) => {
                    self.load(doc, name)?;
                    changed = true;
                }
                None => error = Some(format!("unknown template {id}")),
            },
            Command::MergeToDocument => match (&self.merge, self.session.as_ref()) {
                (Some(m), Some(s)) if !self.merge_order.is_empty() => {
                    let run = bo_edit::merge::rules::MergeRun {
                        data: m,
                        order: &self.merge_order,
                        answers: &self.merge_answers,
                    };
                    let merged = bo_edit::merge::combine(
                        s.doc(),
                        bo_edit::merge::rules::merge_each(s.doc(), run),
                    );
                    let stem = self
                        .name
                        .rsplit_once('.')
                        .map_or(self.name.clone(), |(b, _)| b.to_owned());
                    self.load(merged, &format!("{stem}-merged.docx"))?;
                    changed = true;
                }
                _ => error = Some("mail merge: no data source".into()),
            },
            _ => {}
        }
        if let Some(ms) = now.or(self.clock_fixed).or_else(crate::review::system_ms) {
            self.apply_clock_ms(ms);
        }
        let keep_goal = matches!(
            cmd,
            Command::Move {
                motion: Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown,
                ..
            } | Command::MoveScreen { .. }
        );
        let mut targets = None;
        let mut field_prompts = None;
        let mut new_note = None;
        let mut corrected = None;
        {
            let marks = self.mark_filter();
            let layout = self.layout.document();
            let s = self
                .session
                .as_mut()
                .ok_or(crate::EngineError::NoDocument)?;
            let (fonts, cache, opts) = (
                &mut self.fonts,
                &mut self.cache,
                LayoutOptions {
                    view: self.view,
                    field_codes: self.field_codes,
                    marks,
                },
            );
            // Table tools measure the table first (row heights, content widths).
            let mut cmd = cmd;
            if let Command::TableEdit { edit } = &mut cmd {
                measure_for_table_tool(edit, s, fonts, cache);
            }
            // Lays a document out for field updates (page numbers per body paragraph).
            let math_latex = self.math_latex;
            let mut pages_of = |doc: &bo_model::Document| -> Vec<u32> {
                let n = bo_model::index::body_paragraphs(doc).len();
                bo_layout::layout_document_with(doc, fonts, cache, opts)
                    .map(|l| page_numbers(&l, n))
                    .unwrap_or_default()
            };
            let autocorrect = self.autocorrect.as_ref();
            let auto_language = self.spell.auto_language;
            let speller = &self.spell.speller;
            // CORE-SEC-001: edits of a read-only file, or outside the editable
            // regions of a protected one, are applied then taken back.
            // Restricted editing of the Restrict Editing pane (§17.15.1.29 `readOnly` /
            // `comments`, enforced) works the same way.
            let restricted = s
                .doc()
                .protection
                .as_ref()
                .filter(|p| p.enforced && (p.edit == "readOnly" || p.edit == "comments"))
                .map(|p| p.edit == "comments");
            let comments_ok = restricted == Some(true);
            let guard = self.sec.read_only || self.sec.regions_enforced() || restricted.is_some();
            // A style that updates itself would change protected paragraphs as well.
            let auto_style = !guard && !s.forms_locked();
            let history = s.history_len();
            let step = match cmd {
                Command::Undo => -1,
                Command::Redo => 1,
                _ => 0,
            };
            if guard {
                s.end_typing();
                if !self.sec.read_only && self.sec.skeleton.is_none_or(|(v, _)| v != s.version()) {
                    self.sec.skeleton = Some((
                        s.version(),
                        crate::perm::skeleton_for(s.doc(), &self.identity, comments_ok),
                    ));
                }
            }
            let before_version = s.version();
            let sel = s.selection();
            let cmd_kind = if matches!(cmd, Command::AcceptRevision { .. }) {
                CmdKind::Accept
            } else {
                CmdKind::Other
            };
            // Leaving a text form field while filling in a form applies its format and may
            // recalculate fields (§17.16.6 calcOnExit); a click on a check box toggles it.
            let locked = s.forms_locked();
            let moves = locked
                && matches!(
                    cmd,
                    Command::Click { .. }
                        | Command::Move { .. }
                        | Command::MoveScreen { .. }
                        | Command::SetSelection { .. }
                        | Command::NextFormField { .. }
                        | Command::DragTo { .. }
                );
            let click = locked
                && matches!(
                    cmd,
                    Command::Click {
                        count: 1,
                        extend: false,
                        ..
                    }
                );
            let tab = matches!(cmd, Command::NextFormField { .. });
            let exit_from = if moves {
                s.form_at(s.selection().focus).filter(|f| f.field.is_text())
            } else {
                None
            };
            let mut form_error: Option<&'static str> = None;
            let res: bo_edit::Result<()> = (|| {
                match cmd {
                    // Handled outside the session (view options, merge state).
                    Command::State
                    | Command::BlockSelect { .. }
                    | Command::AddRange { .. }
                    | Command::SelectRanges { .. }
                    | Command::SelectSimilar
                    | Command::BlockMove { .. }
                    | Command::BlockClear
                    | Command::MoveText { .. }
                    | Command::ExportFile { .. }
                    | Command::AutoCorrect { .. }
                    | Command::ClipForms { .. }
                    | Command::Review
                    | Command::SetRevisionView { .. }
                    | Command::SetMarkup(_)
                    | Command::ShowFieldCodes { .. }
                    | Command::MergeData { .. }
                    | Command::MergePreview { .. }
                    | Command::MergeToDocument
                    | Command::MergeSetKind { .. }
                    | Command::MergeToFile { .. }
                    | Command::MergeTable { .. }
                    | Command::MergeSetRecipients { .. }
                    | Command::MergeRecords { .. }
                    | Command::MergeDuplicates { .. }
                    | Command::MergePrompts
                    | Command::MergeSetAnswers { .. }
                    | Command::MergeToPdfs { .. }
                    | Command::MergeToEmails { .. }
                    | Command::MergeEnvelope { .. }
                    | Command::MergeLabels { .. }
                    | Command::MergePresets
                    | Command::NewFromTemplate { .. }
                    | Command::CheckAdminFormat
                    | Command::FixAdminFormat { .. }
                    | Command::SetSavePassword { .. }
                    | Command::SaveFormat { .. }
                    | Command::EquationTemplates
                    | Command::MathStructures { .. }
                    | Command::MathStructure { .. }
                    | Command::MathNew { .. }
                    | Command::MathSelect
                    | Command::MathText { .. }
                    | Command::MathLatex { .. }
                    | Command::MathOptions
                    | Command::SetMathOptions { .. }
                    // Outside an equation (handled by `math_command` inside one).
                    | Command::MathEnter { .. }
                    | Command::MathMove { .. }
                    | Command::MathInsert { .. }
                    | Command::MathDelete { .. }
                    | Command::MathAutobuild
                    // Handled by `special_command`.
                    | Command::Spelling { .. }
                    | Command::SpellAt { .. }
                    | Command::SpellIgnore { .. }
                    | Command::SpellAddWord { .. }
                    | Command::SetSpelling { .. }
                    | Command::Equation
                    | Command::SetGrammar { .. }
                    | Command::GrammarIgnore { .. }
                    | Command::ProofCheck
                    | Command::ProofOptions { .. }
                    | Command::EditHeaderFooter { .. }
                    | Command::RemoveHeaderFooter { .. }
                    | Command::CloseHeaderFooter
                    | Command::SetHeaderLink { .. }
                    | Command::EditNote { .. }
                    | Command::Notes
                    | Command::FontList
                    | Command::InsertShape { .. }
                    | Command::SetDrawingFrame { .. }
                    | Command::SelectDrawing { .. }
                    | Command::SetDrawingLabel { .. }
                    | Command::EditTextBox { .. }
                    | Command::CloseTextBox
                    | Command::StyleList
                    | Command::Design
                    | Command::TocState
                    | Command::CaptionState
                    | Command::NoteSetup
                    | Command::SetPageColor { .. }
                    | Command::SetPageFill { .. }
                    | Command::SetPageBorders { .. }
                    | Command::SetWatermark { .. }
                    | Command::ApplyTheme { .. }
                    | Command::ApplyThemeFile { .. }
                    | Command::ApplyThemeEffects { .. }
                    | Command::ApplyThemeParts { .. }
                    | Command::SaveThemeFile
                    | Command::ApplyStyleSet { .. }
                    | Command::SetDefaultSpacing { .. }
                    | Command::ApplyDocumentStyleSet { .. }
                    | Command::ApplyHeadLooks { .. }
                    | Command::InsertSignatureLine { .. }
                    | Command::SignatureLines
                    | Command::SignatureLineImages { .. }
                    | Command::SetSignatureLineStatus { .. }
                    | Command::Inspect
                    | Command::DocProperties
                    | Command::SetDocProperties { .. }
                    | Command::InspectRemove { .. }
                    | Command::InspectKeep { .. }
                    | Command::InspectFix { .. }
                    | Command::SetViewLayout { .. }
                    | Command::ShowFormattingMarks { .. }
                    | Command::ShowTableGridlines { .. }
                    | Command::HighlightMergeFields { .. }
                    | Command::TableRowHeight
                    | Command::TableLineAt { .. }
                    | Command::TableFrame { .. }
                    | Command::LinkTextBoxes { .. }
                    | Command::BreakTextLink { .. }
                    | Command::EncloseInfo
                    | Command::Outline
                    | Command::SetOutlineLevel { .. }
                    | Command::MoveOutline { .. }
                    | Command::MoveOutlineTo { .. }
                    | Command::SetOutlineText { .. }
                    | Command::FindResults { .. }
                    | Command::PageLayout
                    | Command::SetColumns { .. }
                    | Command::SetLineNumbering { .. }
                    | Command::SetPageNumbers { .. }
                    | Command::RemovePageNumbers
                    | Command::SetSectionTextDirection { .. }
                    | Command::SetHyphenation { .. }
                    | Command::SetDefaultTabStop { .. }
                    | Command::SetDocDefaults { .. }
                    | Command::SetDropCap { .. } => {}
                    Command::Tab { back } => {
                        if s.next_cell(back)?.is_none() {
                            // AutoFormat As You Type: "Set left- and first-indent with tabs
                            // and backspaces".
                            let indent = autocorrect.is_none_or(|o| o.tab_indent);
                            s.tab_key_with(back, indent)?;
                        }
                    }
                    Command::TableEdit { edit } => {
                        s.edit_table(&edit)?;
                    }
                    Command::SetPicturePosition { x, y } => {
                        s.set_picture_position(x, y)?;
                    }
                    Command::SetPageSetup { setup, scope } => s.set_page_setup(setup, scope)?,
                    Command::SetHeaderOptions {
                        title_page,
                        even_and_odd,
                    } => {
                        let si = s.section_state().index;
                        s.set_header_options(si, title_page, even_and_odd)?;
                    }
                    Command::InsertEquation {
                        text,
                        latex,
                        display,
                        replace,
                        numbered: Some(label),
                    } if !replace => {
                        s.insert_numbered_equation(&crate::equation::build(&text, latex, false), &label)?;
                        let _ = display;
                    }
                    Command::InsertEquation {
                        text,
                        latex,
                        display,
                        replace,
                        ..
                    } => {
                        if replace {
                            if let Some((sel, _)) = s.selected_equation() {
                                s.set_selection(sel);
                            }
                        }
                        let at =
                            s.insert_equation(&crate::equation::build(&text, latex, display))?;
                        // The caret goes after the new equation (typing / Enter continue the text;
                        // the equation commands still find it just before the caret).
                        s.set_selection(Selection::caret(at.focus));
                    }
                    Command::InsertRuby { ruby, replace } => {
                        if replace {
                            if let Some((sel, _)) = s.selected_ruby() {
                                s.set_selection(sel);
                            }
                        }
                        s.insert_ruby(&ruby)?;
                    }
                    Command::EquationDisplay { display, justify } => {
                        if let Some((sel, xml)) = s.selected_equation() {
                            if let Some(new) = crate::equation::redisplay(&xml, display, justify) {
                                s.reformat_equations(&[(sel.ordered().0, new)])?;
                            }
                        }
                    }
                    Command::EquationFormat { linear, all: true } => {
                        let new: Vec<(Pos, String)> = s
                            .equations()
                            .into_iter()
                            .filter_map(|(at, xml)| {
                                Some((at, crate::equation::reformat(&xml, linear, math_latex)?))
                            })
                            .collect();
                        s.reformat_equations(&new)?;
                    }
                    Command::EquationFormat { linear, all: false } => {
                        if let Some((sel, xml)) = s.selected_equation() {
                            if let Some(new) = crate::equation::reformat(&xml, linear, math_latex) {
                                s.set_selection(sel);
                                let at = s.insert_equation(&new)?;
                                // As after inserting one: the caret just after the equation.
                                s.set_selection(Selection::caret(at.focus));
                            }
                        }
                    }
                    Command::InsertAlignTab {
                        align,
                        indent,
                        leader,
                    } => {
                        s.insert_align_tab(align_tab(align, indent, leader))?;
                    }
                    Command::InsertField { instr } => {
                        let cached = if instr.trim().eq_ignore_ascii_case("NUMPAGES") {
                            layout.pages.len().to_string()
                        } else {
                            "1".to_owned()
                        };
                        s.insert_field(&instr, &cached)?;
                        // The new field (the caret just after it) shows its result at once
                        // (§17.16.5); the others stay as they are.
                        s.update_selected_fields(&mut pages_of, std::collections::BTreeMap::new())?;
                    }
                    Command::InsertFieldFromSelection => {
                        let instr = s.selected_text().trim().to_owned();
                        if instr.is_empty() {
                            extra.1 = Some(0);
                        } else {
                            s.insert_field(&instr, "")?;
                            s.update_fields(&mut pages_of)?;
                            extra.1 = Some(1);
                        }
                    }
                    Command::InsertNote { endnote, text } => {
                        new_note = Some((endnote, s.insert_note(endnote, &text)?));
                    }
                    Command::SetNoteText { endnote, id, text } => {
                        s.set_note_text(endnote, id, &text)?;
                    }
                    Command::SetNoteOptions {
                        endnote,
                        options,
                        scope,
                    } => s.set_note_options(endnote, &options, scope)?,
                    Command::ClearFormatting => {
                        s.clear_formatting()?;
                    }
                    Command::PickFormat => {
                        s.pick_format();
                    }
                    Command::ApplyFormat => {
                        s.apply_picked_format()?;
                    }
                    Command::CancelFormat => s.clear_picked_format(),
                    Command::SetSelection { selection } => s.set_selection(selection),
                    Command::Click {
                        page,
                        x,
                        y,
                        extend,
                        count,
                    } => {
                        if let Some(p) = nav::hit_test(layout, page, x, y) {
                            let new = match count {
                                2 => s.word_select_at(p),
                                3.. => s.paragraph_at(p),
                                _ if extend => Selection {
                                    anchor: sel.anchor,
                                    focus: p,
                                },
                                _ => Selection::caret(p),
                            };
                            s.set_selection(new);
                            // A click on a picture selects it (CORE-PIC-001).
                            // A click on a shape's border, or inside a shape without text,
                            // selects the shape (round 22).
                            let picked = (count == 1 && !extend)
                                .then(|| {
                                    nav::shape_at(layout, s, page, x, y)
                                        .or_else(|| nav::picture_at(layout, s, page, x, y))
                                })
                                .flatten();
                            if let Some(pic) = picked {
                                s.set_selection(pic);
                            }
                            if count == 1 && !extend && picked.is_none() {
                                // A click in a placeholder selects all of it (§17.5.2.39); one on
                                // a check box's mark toggles it ([MS-DOCX] w14:checkbox).
                                s.select_control_placeholder();
                                if nav::click_on_checkbox(layout, s, page, x, y) {
                                    s.set_control_value("", true)?;
                                }
                            }
                            // A drag that follows extends by characters, words or paragraphs.
                            self.drag_origin = Some(if let Some(pic) = picked {
                                // Dragging from a picture keeps it whole (word steps).
                                (pic, 2)
                            } else if extend && count < 2 {
                                (Selection::caret(sel.anchor), 1)
                            } else {
                                (new, count.clamp(1, 3))
                            });
                        }
                    }
                    Command::SelectSentence { page, x, y } => {
                        if let Some(p) = nav::hit_test(layout, page, x, y) {
                            let new = s.sentence_at(p);
                            s.set_selection(new);
                            self.drag_origin = None;
                        }
                    }
                    Command::GrowSelection { step } => {
                        let new = s.grown_selection(step);
                        s.set_selection(new);
                    }
                    Command::ToggleCharCode => {
                        s.toggle_char_code()?;
                    }
                    Command::DragTo { page, x, y } => {
                        if let Some(p) = nav::hit_test(layout, page, x, y) {
                            let new = match self.drag_origin {
                                Some((origin, unit)) => nav::drag_selection(s, origin, unit, p),
                                None => Selection {
                                    anchor: sel.anchor,
                                    focus: p,
                                },
                            };
                            s.set_selection(new);
                        }
                    }
                    Command::Move { motion, extend } => {
                        let from = sel.focus;
                        let to = match motion {
                            Motion::Left if !extend && !sel.is_collapsed() => {
                                s.block_edge(sel, false).unwrap_or(sel.ordered().0)
                            }
                            Motion::Right if !extend && !sel.is_collapsed() => {
                                s.block_edge(sel, true).unwrap_or(sel.ordered().1)
                            }
                            Motion::Left => s.char_step(from, false),
                            Motion::Right => s.char_step(from, true),
                            Motion::WordLeft => s.word_boundary(from, false),
                            Motion::WordRight => s.word_boundary(from, true),
                            Motion::ParaUp => s.paragraph_boundary(from, false),
                            Motion::ParaDown => s.paragraph_boundary(from, true),
                            Motion::DocStart => Pos::new(0, 0),
                            Motion::DocEnd => {
                                let last = s.paragraph_count().saturating_sub(1);
                                Pos::new(last, s.para_text(last).map_or(0, |t| t.len()))
                            }
                            _ if motion.table_end().is_some() => motion
                                .table_end()
                                .and_then(|e| s.table_end(from, e))
                                .unwrap_or(from),
                            _ => match nav::vertical(layout, from, motion, self.goal_x) {
                                Some((p, x)) => {
                                    if keep_goal {
                                        self.goal_x = Some(x);
                                    }
                                    p
                                }
                                None if motion == Motion::Up => Pos::new(from.para, 0),
                                None if motion == Motion::Down => Pos::new(
                                    from.para,
                                    s.para_text(from.para).map_or(0, |t| t.len()),
                                ),
                                None => from,
                            },
                        };
                        s.set_selection(if extend {
                            let step = match motion {
                                Motion::Left | Motion::WordLeft => Some(CellStep::Left),
                                Motion::Right | Motion::WordRight => Some(CellStep::Right),
                                Motion::Up => Some(CellStep::Up),
                                Motion::Down => Some(CellStep::Down),
                                _ => None,
                            };
                            Selection {
                                anchor: sel.anchor,
                                focus: step.map_or(to, |step| s.extended_to(sel, step, to)),
                            }
                        } else {
                            Selection::caret(to)
                        });
                    }
                    Command::MoveScreen {
                        page,
                        y,
                        down,
                        extend,
                    } => {
                        if let Some((to, x)) =
                            nav::screen_move(layout, sel.focus, (page, y), down, self.goal_x)
                        {
                            self.goal_x = Some(x);
                            s.set_selection(Selection {
                                anchor: if extend { sel.anchor } else { to },
                                focus: to,
                            });
                        }
                    }
                    Command::SelectAll => {
                        s.select_all();
                    }
                    // Space on a selected check box toggles it ([MS-DOCX] w14:checkbox).
                    Command::InsertText { text } if text == " " && s.checkbox_selected() => {
                        s.set_control_value("", true)?;
                    }
                    Command::InsertText { text } => {
                        s.insert_text(&text)?;
                        // AutoCorrect after one typed character (its own undo step).
                        let mut cs = text.chars();
                        if let (Some(c), None, Some(o)) = (cs.next(), cs.next(), autocorrect) {
                            corrected = s.autocorrect(o, c)?;
                            // The spelling checker's only suggestion for the word just ended
                            // (AutoCorrect › "Automatically use suggestions from the spelling
                            // checker").
                            if corrected.is_none() && o.enabled && o.spelling_suggestions {
                                let at = s.selection().focus;
                                let head = s
                                    .para_text(at.para)
                                    .and_then(|t| t.get(..at.offset).map(str::to_owned))
                                    .unwrap_or_default();
                                // Not inside what may be an address, a path or an abbreviation:
                                // the reference leaves "www.example.com" alone (round 11 key
                                // table; "www" was corrected to "wow" at the dot).
                                let token = head
                                    .rsplit(char::is_whitespace)
                                    .next()
                                    .unwrap_or("")
                                    .trim_end_matches(c);
                                let addressy = matches!(c, ':' | '/' | '@' | '\\')
                                    || token.contains(['.', ':', '/', '@', '\\'])
                                    || token.eq_ignore_ascii_case("www");
                                let fix = bo_edit::AutoCorrectOptions::word_before(&head, c)
                                    .filter(|_| !addressy)
                                    .filter(|w| !speller.check(w) && !o.is_other_exception(w))
                                    .and_then(|w| {
                                        // Close candidates only: the loose similarity search of a long unknown word costs
                                        // 30 ms on every word ended (round 10, first-space keystroke).
                                        let sug = speller.suggest_close(w);
                                        (sug.len() == 1).then(|| (w.to_owned(), sug[0].clone()))
                                    });
                                if let Some((from, to)) = fix {
                                    let one = bo_edit::AutoCorrectOptions::only_replacement(&from, &to);
                                    corrected = s
                                        .autocorrect(&one, c)?
                                        .map(|_| bo_edit::autocorrect::Rule::Spelling);
                                }
                            }
                        }
                        // Language detection after a word (its own undo step, off by default).
                        if auto_language && text.chars().count() == 1 {
                            s.tag_language(&|t| {
                                bo_spell::lang::detect(t).map(str::to_owned)
                            })?;
                        }
                    }
                    Command::ProofEdit { edits } => {
                        s.proof_edit(&edits)?;
                    }
                    Command::DeleteBackward => {
                        s.delete_backward()?;
                    }
                    Command::DeleteForward => {
                        s.delete_forward()?;
                    }
                    Command::DeleteWordBackward => {
                        // With a selection the reference keeps it and deletes the word before
                        // it (round 8 / 11 key table `cback_sel`: "Hôm [nay]" → "[nay]").
                        if !s.selection().is_collapsed() {
                            let (a, _) = s.selection().ordered();
                            s.set_selection(Selection::caret(a));
                        }
                        s.delete_word(false)?;
                    }
                    Command::DeleteWordForward => {
                        s.delete_word(true)?;
                    }
                    Command::SetLink { target, display } => {
                        s.set_link(&target, &display)?;
                    }
                    Command::SetLinkWith(spec) => {
                        s.set_link_with(&spec)?;
                    }
                    Command::ChangeCase { mode } => {
                        s.change_case(mode)?;
                    }
                    Command::SortParagraphs { descending } => {
                        s.sort_paragraphs(descending)?;
                    }
                    Command::SortParagraphsBy {
                        descending,
                        by,
                        day_first,
                    } => {
                        s.sort_paragraphs_by(descending, by, day_first)?;
                    }
                    Command::SortText(sort) => {
                        s.sort_text(&sort)?;
                    }
                    Command::GoToLastEdit => {
                        s.go_to_last_edit();
                    }
                    Command::SplitParagraph => {
                        let n = s.paragraph_count();
                        s.split_paragraph()?;
                        // Only a real break (Enter in an empty list item ends the list).
                        if let Some(o) = autocorrect.filter(|_| s.paragraph_count() > n) {
                            corrected = s.autocorrect_break(o)?;
                        }
                    }
                    Command::InsertStyleSeparator => {
                        s.insert_style_separator()?;
                    }
                    Command::AutoFormatDocument => {
                        let o = autocorrect.cloned().unwrap_or_default();
                        s.autoformat_document(&o)?;
                    }
                    Command::FormatText { format } => {
                        s.format_text(&format)?;
                        if auto_style {
                            s.update_automatic_style(history, false)?;
                        }
                    }
                    Command::FormatParagraph { format } => {
                        s.format_paragraphs(&format)?;
                        if auto_style {
                            s.update_automatic_style(history, true)?;
                        }
                    }
                    Command::ApplyStyle { id } => {
                        s.apply_style(&id)?;
                    }
                    Command::DefineList { levels, apply } => {
                        s.define_list(&levels, apply)?;
                    }
                    Command::SetListNumbering { numbering } => {
                        s.set_list_numbering(numbering)?;
                    }
                    Command::InsertTable { rows, cols } => {
                        s.insert_table(rows, cols)?;
                    }
                    Command::InsertPageBreak => {
                        s.insert_page_break()?;
                    }
                    Command::Enclose { text, shape, style } => {
                        s.enclose(&text, shape, style)?;
                    }
                    Command::InsertColumnBreak => {
                        s.insert_column_break()?;
                    }
                    Command::InsertCoverPage { html } => {
                        s.insert_cover_page(&html)?;
                    }
                    Command::RemoveCoverPage => {
                        extra.1 = Some(usize::from(s.remove_cover_page()?));
                    }
                    Command::InsertSectionBreak { kind } => {
                        s.insert_section_break(kind.into())?;
                    }
                    Command::Undo => {
                        s.undo();
                    }
                    Command::Redo => {
                        s.redo();
                    }
                    Command::HistoryLen => {
                        extra.1 = Some(s.history_len());
                    }
                    Command::MergeHistory { since } => {
                        extra.1 = Some(s.merge_history_since(since));
                    }
                    Command::Find {
                        query,
                        options,
                        format,
                        ..
                    } => {
                        extra.0 = Some(match &format {
                            Some(f) => s.find_formatted(&query, &options, f)?,
                            None => s.find(&query, &options)?,
                        });
                    }
                    Command::SelectMatch { m } => s.set_selection(Selection {
                        anchor: Pos::new(m.para, m.start),
                        focus: Pos::new(m.last_para(), m.end),
                    }),
                    Command::Replace {
                        m,
                        with,
                        query,
                        options,
                        replace_format,
                    } => {
                        let q = query.as_deref().map(|q| (q, &options));
                        match replace_format.as_ref().filter(|r| !r.is_empty()) {
                            Some(r) => {
                                s.replace_match_formatted(m, q, &with, r)?;
                            }
                            None => {
                                s.replace_match(m, q, &with)?;
                            }
                        }
                    }
                    Command::ReplaceAll {
                        query,
                        options,
                        with,
                        format,
                        replace_format,
                    } => {
                        extra.1 = Some(match (&format, &replace_format) {
                            (f, Some(r)) if !r.is_empty() => {
                                s.replace_all_reformat(&query, &options, f.as_deref(), &with, r)?
                            }
                            (Some(f), _) => s.replace_all_formatted(&query, &options, f, &with)?,
                            (None, _) => s.replace_all(&query, &options, &with)?,
                        });
                    }
                    Command::Copy => {
                        extra.2 = Some(s.copy().into());
                    }
                    Command::Cut => {
                        extra.2 = Some(s.cut()?.into());
                    }
                    Command::Paste {
                        internal,
                        html,
                        text,
                        mode: Some(mode),
                    } => {
                        s.paste_with(mode, internal.as_deref(), html.as_deref(), text.as_deref())?;
                    }
                    Command::Paste {
                        internal,
                        html,
                        text,
                        mode: None,
                    } => {
                        if let Some(j) = internal.filter(|j| !j.is_empty()) {
                            s.paste_internal(&j)?;
                        } else if let Some(h) = html.filter(|h| !h.is_empty()) {
                            s.paste_html(&h)?;
                        } else if let Some(t) = text {
                            s.paste_text(&t)?;
                        }
                    }
                    // Locked tracking (§17.15.1.29 w:edit="trackedChanges").
                    Command::SetTrackChanges { on: false }
                    | Command::AcceptRevision { .. }
                    | Command::RejectRevision { .. }
                    | Command::AcceptAllRevisions
                    | Command::RejectAllRevisions
                        if s.tracking_locked() =>
                    {
                        form_error = Some(bo_edit::TRACKING_LOCKED);
                    }
                    Command::SetTrackChanges { on } => s.set_track_changes(on),
                    Command::MoveParagraphs { up } => {
                        s.move_paragraphs(up)?;
                    }
                    Command::ConvertLegacyText => {
                        self.legacy_converted = s.convert_legacy_text()?;
                    }
                    Command::SetAuthor { name } => s.set_author(&name),
                    Command::AcceptRevision { id } | Command::RejectRevision { id } => {
                        let accept = matches!(cmd_kind, CmdKind::Accept);
                        let ids = id.map_or_else(|| s.revisions_at_selection(), |i| vec![i]);
                        if !ids.is_empty() {
                            extra.1 = Some(s.resolve_revisions(Some(&ids), accept)?);
                        }
                    }
                    Command::CompareWith {
                        name,
                        base64,
                        author,
                        ignore,
                        characters,
                        revised,
                    } => {
                        // A file that cannot be read is refused like an unsupported edit.
                        let original = crate::merge::base64_decode(&base64)
                            .ok_or_else(|| "base64".to_owned())
                            .and_then(|b| {
                                crate::word_document(&b, &name).map_err(|e| e.to_string())
                            })
                            .map_err(bo_edit::EditError::Unsupported)?;
                        let own = s.author().to_owned();
                        if let Some(a) = author.filter(|a| !a.trim().is_empty()) {
                            s.set_author(&a);
                        }
                        let made = s.compare_with(
                            &original,
                            revised,
                            &bo_edit::compare::CompareOptions { ignore, characters },
                        );
                        s.set_author(&own);
                        extra.1 = Some(made?);
                    }
                    Command::CombineWith {
                        name,
                        base64,
                        author,
                        other_author,
                    } => {
                        let other = crate::merge::base64_decode(&base64)
                            .ok_or_else(|| "base64".to_owned())
                            .and_then(|b| {
                                crate::word_document(&b, &name).map_err(|e| e.to_string())
                            })
                            .map_err(bo_edit::EditError::Unsupported)?;
                        let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
                        let label = |a: Option<String>| a.filter(|a| !a.trim().is_empty());
                        let theirs = label(other_author).unwrap_or_else(|| stem.to_owned());
                        let own = s.author().to_owned();
                        if let Some(a) = label(author) {
                            s.set_author(&a);
                        }
                        let made = s.combine_with(&other, &theirs);
                        s.set_author(&own);
                        extra.1 = Some(made?);
                    }
                    Command::LockFields { lock } => {
                        extra.1 = Some(s.set_fields_locked(Some(lock))?);
                    }
                    Command::UnlinkFields => {
                        extra.1 = Some(s.set_fields_locked(None)?);
                    }
                    Command::InsertControl {
                        kind,
                        placeholder,
                        items,
                    } => {
                        if kind == "picture" {
                            // The placeholder is a picture (BlueOffice's own icon), as a picture
                            // control shows until one is chosen (§17.5.2.26).
                            s.insert_picture_control(
                                crate::controls_icon::placeholder_png(),
                                crate::controls_icon::SIZE_EMU,
                            )?;
                        } else {
                            s.insert_control(&kind, &placeholder, &items)?;
                        }
                    }
                    Command::DeleteRepeatingItem => {
                        extra.1 = Some(usize::from(s.delete_repeating_item()?));
                    }
                    Command::SetControlValue { value } => {
                        extra.1 = Some(usize::from(s.set_control_value(&value, true)?));
                    }
                    Command::AddRepeatingItem => {
                        extra.1 = Some(usize::from(s.add_repeating_item()?));
                    }
                    Command::SetControlProps { props } => {
                        extra.1 = Some(usize::from(s.set_control_props(&props)?));
                    }
                    Command::SelectControlContent => {
                        extra.1 = Some(usize::from(s.select_control_content()));
                    }
                    Command::AcceptAllRevisions => {
                        extra.1 = Some(s.resolve_revisions(None, true)?);
                    }
                    Command::RejectAllRevisions => {
                        extra.1 = Some(s.resolve_revisions(None, false)?);
                    }
                    Command::NextRevision { forward } => {
                        extra.1 = Some(usize::from(s.select_revision(forward).is_some()));
                    }
                    Command::AddComment {
                        text,
                        mentions,
                        task,
                    } => {
                        extra.1 = Some(s.add_comment_with(&text, &mentions, task)?.max(0) as usize);
                    }
                    Command::ReplyComment {
                        id,
                        text,
                        mentions,
                        task,
                    } => {
                        extra.1 =
                            Some(s.reply_comment_with(id, &text, &mentions, task)?.max(0) as usize);
                    }
                    Command::EditComment { id, text, mentions } => {
                        s.edit_comment(id, &text, &mentions)?;
                    }
                    Command::ResolveComment { id, done } => s.resolve_comment(id, done)?,
                    Command::DeleteComment { id } => s.delete_comment(id)?,
                    Command::DeleteComments { ids } => s.delete_comments(&ids)?,
                    Command::MergeUpdateLabels => {
                        s.update_labels()?;
                    }
                    Command::SelectComment { id } => {
                        extra.1 = Some(usize::from(s.select_comment(id)));
                    }
                    Command::NextComment { forward } => {
                        extra.1 = s.next_comment(forward).map(|i| i.max(0) as usize);
                    }
                    Command::UpdateFields {
                        print: true,
                        ..
                    } => {
                        extra.1 = Some(s.update_print_fields(&mut pages_of)?);
                    }
                    Command::UpdateFields {
                        answers, selection, ..
                    } => {
                        extra.1 = Some(if selection {
                            s.update_selected_fields(&mut pages_of, answers)?
                        } else {
                            s.update_fields_answered(&mut pages_of, answers)?
                        });
                    }
                    Command::ToggleFieldCodes => extra.1 = Some(s.toggle_field_codes()?),
                    Command::InsertEmptyField => {
                        s.insert_empty_field()?;
                    }
                    Command::SetFieldCode { instr } => {
                        extra.1 = Some(usize::from(s.set_field_code(&instr)?));
                    }
                    Command::NextField { forward } => {
                        extra.1 = Some(usize::from(s.next_field(forward).is_some()));
                    }
                    Command::FieldPrompts { selection } => {
                        field_prompts = Some(if selection {
                            s.selected_field_prompts()
                        } else {
                            s.field_prompts()
                        });
                    }
                    Command::InsertToc(toc) => {
                        extra.1 = Some(s.insert_toc_with(&toc, &mut pages_of)?);
                    }
                    Command::UpdateToc { pages } => {
                        let n = s.update_toc(pages, &mut pages_of)?;
                        extra.1 =
                            Some(n.ok_or_else(|| {
                                bo_edit::EditError::Unsupported("noToc".into())
                            })?);
                    }
                    Command::MarkTocEntry { text, level, table } => {
                        extra.1 = Some(s.mark_toc_entry(&text, level, table.unwrap_or('C'))?);
                    }
                    Command::RemoveToc => {
                        if !s.remove_toc()? {
                            return Err(bo_edit::EditError::Unsupported("noToc".into()));
                        }
                    }
                    Command::InsertReferenceTable {
                        instr,
                        leader,
                        columns,
                        format,
                    } => {
                        let leader = leader.as_deref().map(|l| match l {
                            "none" => bo_model::TabLeader::None,
                            "hyphen" => bo_model::TabLeader::Hyphen,
                            "underscore" => bo_model::TabLeader::Underscore,
                            _ => bo_model::TabLeader::Dot,
                        });
                        extra.1 = Some(s.insert_reference_table(
                            &instr,
                            leader,
                            columns,
                            format.as_deref(),
                            &mut pages_of,
                        )?);
                    }
                    Command::AutoMarkIndex { name, base64 } => {
                        let list = crate::merge::base64_decode(&base64)
                            .and_then(|b| crate::word_document(&b, &name).ok())
                            .ok_or_else(|| {
                                bo_edit::EditError::Unsupported("noMarkList".into())
                            })?;
                        extra.1 = Some(s.auto_mark_index(&list)?);
                    }
                    Command::MarkIndexEntry { mark, all } => {
                        extra.1 = Some(s.mark_index_entry(&mark, all)?);
                    }
                    Command::MarkCitation { mark, all } => {
                        extra.1 = Some(s.mark_citation(&mark, all)?);
                    }
                    Command::ConvertNotes { mode, selection } => {
                        extra.1 = Some(s.convert_notes(mode, selection)?);
                    }
                    Command::InsertCaption { label, text } => {
                        s.insert_caption(&label, &text)?;
                    }
                    Command::InsertCaptionWith(spec) => {
                        s.insert_caption_with(&spec)?;
                    }
                    Command::CrossReferenceTargets => targets = Some(s.ref_targets()),
                    Command::InsertCrossReference(spec) => {
                        s.insert_cross_reference(&spec, &mut pages_of)?;
                    }
                    Command::MergeInsertField { name } => {
                        let n = name.trim();
                        let quoted = if n.contains(' ') {
                            format!("\"{n}\"")
                        } else {
                            n.to_owned()
                        };
                        s.insert_field(
                            &format!("MERGEFIELD {quoted} \\* MERGEFORMAT"),
                            &bo_edit::merge::placeholder(n),
                        )?;
                    }
                    Command::MergeInsertRule { rule } => {
                        let (parts, shown) = rule.parts().ok_or_else(|| {
                            bo_edit::EditError::Unsupported("merge rule".into())
                        })?;
                        s.insert_merge_rule(&parts, &shown)?;
                    }
                    Command::InsertFormField { kind } => {
                        s.insert_form_field(&kind)?;
                    }
                    Command::SetFormField { field } => {
                        extra.1 = Some(usize::from(s.set_form_field(&field)?));
                    }
                    Command::SetFormFieldValue { value } => {
                        extra.1 = Some(usize::from(s.set_form_value(&value)?));
                    }
                    Command::NextFormField { back } => {
                        extra.1 = Some(usize::from(s.next_form_field(back).is_some()));
                    }
                    Command::FormType { text } => {
                        s.form_type(&text)?;
                    }
                    Command::FormDelete { back } => {
                        s.form_delete(back)?;
                    }
                    Command::ProtectDocument {
                        edit,
                        password,
                        unprotected_sections,
                    } => {
                        crate::forms::protect(
                            s,
                            &edit,
                            password.as_deref(),
                            unprotected_sections.as_deref(),
                        )
                        .map_err(bo_edit::EditError::Unsupported)?;
                    }
                    Command::UnprotectDocument { password } => {
                        if let Err(e) = crate::forms::unprotect(s, password.as_deref()) {
                            form_error = Some(e);
                        }
                    }
                }
                if let Some(f) = &exit_from {
                    let now = s.form_at(s.selection().focus);
                    // Tab leaves the field even when it comes back to it (the only one).
                    if tab || now.as_ref().map(|n| (n.para, n.start)) != Some((f.para, f.start)) {
                        match s.form_exit(f) {
                            Ok(true) => {
                                s.update_fields(&mut pages_of)?;
                            }
                            Ok(false) => {}
                            Err(_) => {
                                // Not valid for its type: back into the field.
                                let number = matches!(
                                    &f.field.kind,
                                    bo_model::FormFieldKind::Text(t)
                                        if t.input_type == bo_model::form::TextInputType::Number
                                );
                                form_error = Some(if number {
                                    crate::forms::BAD_NUMBER
                                } else {
                                    crate::forms::BAD_DATE
                                });
                                s.set_selection(Selection {
                                    anchor: Pos::new(f.para, f.from),
                                    focus: Pos::new(f.para, f.to),
                                });
                            }
                        }
                    }
                }
                if click && s.selection().is_collapsed() {
                    if let Some(f) = s.form_at(s.selection().focus) {
                        if matches!(f.field.kind, bo_model::FormFieldKind::CheckBox(_)) {
                            s.set_form_value("")?;
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = res {
                error = Some(e.to_string());
            }
            if let Some(e) = form_error {
                error = Some(e.to_owned());
            }
            if guard && s.version() != before_version {
                let refused = self.sec.read_only || {
                    let h = crate::perm::skeleton_for(s.doc(), &self.identity, comments_ok);
                    let same = self.sec.skeleton.is_some_and(|(_, old)| old == h);
                    if same {
                        self.sec.skeleton = Some((s.version(), h));
                    }
                    !same
                };
                if refused {
                    let old = self.sec.skeleton.map(|(_, h)| h);
                    match step {
                        -1 => {
                            s.redo();
                        }
                        1 => {
                            s.undo();
                        }
                        _ => while s.history_len() > history && s.discard_last() {},
                    }
                    self.sec.skeleton = old.map(|h| (s.version(), h));
                    error = Some(self.sec.refusal().into());
                }
            }
            changed |= s.version() != before_version;
        }
        if !keep_goal {
            self.goal_x = None;
        }
        let dirty = if changed || relayout {
            self.relayout()?
        } else {
            Vec::new()
        };
        if let Some((endnote, id)) = new_note {
            // The caret goes into the new note on the page.
            if let Some(mut r) = self.open_new_note(endnote, id, dirty.clone())? {
                r.notes = self.session.as_ref().map(bo_edit::Session::notes);
                r.collab = self.collab_after_edit();
                return Ok(r);
            }
        }
        let mut r = self.edit_result(dirty, extra, error)?;
        if highlight {
            r.highlights = Some(self.match_rects(r.matches.as_deref().unwrap_or_default()));
        }
        r.targets = targets;
        r.field_prompts = field_prompts;
        r.corrected = corrected;
        if note_cmd {
            r.notes = self.session.as_ref().map(bo_edit::Session::notes);
        }
        r.collab = self.collab_after_edit();
        if merge_cmd {
            r.merge = self.merge_state();
        }
        if changed || relayout || review {
            if let Some(s) = self.session.as_ref() {
                r.review = Some(crate::review::review_state(s, &self.markup));
            }
        }
        // Highlighted editable regions move with the text.
        if (changed || relayout) && self.sec.show_regions {
            r.security = Some(self.security_info());
        }
        Ok(r)
    }

    /// Restricted editing set in the document (§17.15.1.29 documentProtection
    /// `readOnly` / `comments`, enforced): `Some(true)` when comments may be added.
    pub(crate) fn doc_restricted(&self) -> Option<bool> {
        self.session
            .as_ref()?
            .doc()
            .protection
            .as_ref()
            .filter(|p| p.enforced && (p.edit == "readOnly" || p.edit == "comments"))
            .map(|p| p.edit == "comments")
            // Started in this session (Protect › Restrict editing).
            .or_else(|| self.sec.comments_only().then_some(true))
    }

    /// Insert a picture (PNG, JPEG; GIF, BMP, TIFF converted to PNG) at the selection;
    /// sized at 96 dpi, capped to the text width.
    pub fn insert_image(&mut self, bytes: Vec<u8>, name: &str) -> crate::Result<EditResult> {
        // CORE-SEC-001: read-only files; restricted editing allows pictures only
        // inside a region the user may edit.
        if self.sec.read_only || self.sec.regions_enforced() || self.doc_restricted().is_some() {
            let inside = !self.sec.read_only
                && self.session.as_ref().is_some_and(|s| {
                    let (a, b) = s.selection().ordered();
                    crate::perm::regions(s.doc(), &self.identity)
                        .iter()
                        .any(|r| r.mine && r.start <= a && b <= r.end)
                });
            if !inside {
                let mut r = self.query_result()?;
                r.error = Some(self.sec.refusal().into());
                return Ok(r);
            }
        }
        if self.hf.is_some() {
            return self.insert_story_image(bytes, name);
        }
        // Beside a selected object, never in its place.
        if let Some(s) = self.session.as_mut() {
            if let Some(sel) = s.selected_object() {
                s.set_selection(Selection::caret(sel.ordered().1));
            }
        }
        // CORE-PIC-001: an SVG picture keeps its SVG next to a PNG fallback
        // ([MS-ODRAWXML] asvg:svgBlip), sized from the SVG.
        if crate::picture_tools::is_svg(&bytes) {
            let (png, mut wpt, mut hpt) = crate::doc_picture::svg_fallback(&bytes)
                .ok_or_else(|| crate::EngineError::Unsupported(name.to_owned()))?;
            let s = self
                .session
                .as_mut()
                .ok_or(crate::EngineError::NoDocument)?;
            let max_w = s.doc().sections.first().map_or(453.0, |sec| {
                (sec.page.width.0 - sec.page.margin_left.0 - sec.page.margin_right.0) as f32 / 20.0
            });
            if wpt > max_w {
                hpt *= max_w / wpt;
                wpt = max_w;
            }
            let res =
                s.insert_svg_image(png, bytes, (wpt * 12_700.0) as i64, (hpt * 12_700.0) as i64);
            let error = res.err().map(|e| e.to_string());
            let dirty = self.relayout()?;
            let mut r = self.edit_result(dirty, (None, None, None), error)?;
            r.collab = self.collab_after_edit();
            return Ok(r);
        }
        // Insert › 3D Models: the model as BlueOffice's renderer draws it.
        if bo_model3d::is_model_name(name) {
            let s = self
                .session
                .as_mut()
                .ok_or(crate::EngineError::NoDocument)?;
            let max_w = s.doc().sections.first().map_or(453.0, |sec| {
                f64::from(sec.page.width.0 - sec.page.margin_left.0 - sec.page.margin_right.0)
                    / 20.0
            });
            let (png, w, h) = crate::doc_objects::model_picture(&bytes, name, max_w)
                .ok_or_else(|| crate::EngineError::Unsupported(name.to_owned()))?;
            let res = s.insert_image(png, "png", (w * 12_700.0) as i64, (h * 12_700.0) as i64);
            let error = res.err().map(|e| e.to_string());
            let dirty = self.relayout()?;
            let mut r = self.edit_result(dirty, (None, None, None), error)?;
            r.collab = self.collab_after_edit();
            return Ok(r);
        }
        // GIF, BMP and TIFF pictures are stored as PNG.
        let bytes = if image_size(&bytes).is_none() {
            bo_raster::transcode_to_png(&bytes).unwrap_or(bytes)
        } else {
            bytes
        };
        let (w, h) =
            image_size(&bytes).ok_or_else(|| crate::EngineError::Unsupported(name.to_owned()))?;
        let ext = match bo_render::image::sniff(&bytes) {
            bo_render::image::Format::Jpeg => "jpeg",
            _ => "png",
        };
        let s = self
            .session
            .as_mut()
            .ok_or(crate::EngineError::NoDocument)?;
        let max_w = s.doc().sections.first().map_or(453.0, |sec| {
            (sec.page.width.0 - sec.page.margin_left.0 - sec.page.margin_right.0) as f32 / 20.0
        });
        // 96 dpi: 1 px = 0.75 pt = 9525 EMU.
        let mut wpt = w as f32 * 0.75;
        let mut hpt = h as f32 * 0.75;
        if wpt > max_w {
            hpt *= max_w / wpt;
            wpt = max_w;
        }
        let res = s.insert_image(bytes, ext, (wpt * 12_700.0) as i64, (hpt * 12_700.0) as i64);
        let error = res.err().map(|e| e.to_string());
        let dirty = self.relayout()?;
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Rectangles of the main-text range `a..b` (comment anchors in the native view).
    pub fn range_rects(&self, a: Pos, b: Pos) -> Vec<SelRect> {
        nav::selection_rects(
            self.layout.document(),
            Selection {
                anchor: a,
                focus: b,
            },
        )
    }

    /// Rectangles of the text of range `a`–`b` without paragraph spacing (comment anchors).
    pub fn range_text_rects(&self, a: Pos, b: Pos) -> Vec<SelRect> {
        nav::text_rects(
            self.layout.document(),
            Selection {
                anchor: a,
                focus: b,
            },
        )
    }

    /// Highlight rectangles of find matches in the laid-out main text.
    pub fn match_rects(&self, matches: &[Match]) -> Vec<SelRect> {
        let layout = self.layout.document();
        matches
            .iter()
            .flat_map(|m| {
                nav::selection_rects(
                    layout,
                    Selection {
                        anchor: Pos::new(m.para, m.start),
                        focus: Pos::new(m.last_para(), m.end),
                    },
                )
            })
            .collect()
    }

    pub(crate) fn edit_result(
        &self,
        dirty: Vec<usize>,
        extra: (Option<Vec<Match>>, Option<usize>, Option<ClipOut>),
        error: Option<String>,
    ) -> crate::Result<EditResult> {
        let layout = self.layout.document();
        let s = self
            .session
            .as_ref()
            .ok_or(crate::EngineError::NoDocument)?;
        let sel = s.selection();
        Ok(EditResult {
            table_frame: None,
            border_pen: None,
            info: self.info()?,
            selection: sel,
            caret: nav::caret_rect(layout, sel.focus),
            rects: nav::shown_rects(layout, s, sel),
            text_ranges: Vec::new(),
            dirty,
            format: Box::new(s.format_state()),
            modified: self.is_modified(),
            matches: extra.0,
            count: extra.1,
            highlights: None,
            clip: extra.2,
            pasted_other: (self.session.as_ref()).is_some_and(bo_edit::Session::take_pasted_other),
            left_out: self.session.as_ref().and_then(left_out),
            error,
            review: None,
            targets: None,
            merge: None,
            merge_kind: s.doc().design.merge_kind,
            merge_out: None,
            spelling: None,
            spelling_held: false,
            spell: None,
            zone: None,
            equation: s
                .selected_equation()
                .and_then(|(_, xml)| crate::equation::info(&xml, self.math_latex)),
            structures: None,
            math_options: None,
            ruby: s.selected_ruby().map(|(_, r)| r),
            enclosed: None,
            control: s
                .control_at_caret()
                .or_else(|| s.block_control_at_caret())
                // An empty equation has its own frame.
                .filter(|c| !(c.temporary && c.kind == bo_model::ControlKind::Other))
                .map(|c| {
                    let mut i = ControlInfo::of(&c);
                    i.bound = s.control_binding_status();
                    i.repeating = s.in_repeating_item();
                    // The frame drawn around the control (with its title tab on top).
                    i.frame = s
                        .control_extent()
                        .map(|x| nav::selection_rects(layout, x))
                        .unwrap_or_default();
                    i
                }),
            field_prompts: None,
            toc: None,
            note_setup: None,
            captions: None,
            places: None,
            field: s.field_at().map(|(code, codes)| FieldInfo { code, codes }),
            form_field: s.form_field_info(),
            form_shading_off: s.doc().design.do_not_shade_form_data,
            protection: crate::forms::info(s),
            templates: None,
            collab: None,
            story: None,
            notes: None,
            fonts: None,
            drawing: None,
            styles: None,
            autocorrect: None,
            corrected: None,
            inspection: None,
            doc_properties: None,
            proof: None,
            proof_options: None,
            painter: s.picked_format().is_some(),
            file: None,
            design: None,
            security: None,
            outline: None,
            results: None,
            page_layout: None,
            admin_format: None,
            signature_lines: None,
            signature_line_images: None,
            objects: None,
            ink: None,
            picture: None,
            custom_xml: None,
            cite: None,
            speech: None,
            translation: None,
            anchor_page: None,
            list_def: None,
            style_mgr: None,
            word_count: None,
            blocks: None,
            math: None,
        })
    }
}

impl crate::Engine {
    /// Laid-out height in twips of the row holding the caret (§17.4.81: an automatic row
    /// is as tall as its content) without its borders, for the Cell Size box (measured on the
    /// reference); `None` outside a table.
    pub fn caret_row_height(&mut self) -> Option<i32> {
        let s = self.session.as_ref()?;
        let row = s.format_state().table?.row;
        let (t, avail) = s.caret_table()?;
        let m =
            bo_layout::measure_table(s.doc(), &mut self.fonts, &mut self.cache, t, avail.to_pt())
                .ok()?;
        let h = m.row_heights.get(row)? - m.row_borders.get(row)?;
        Some((h * 20.0).round() as i32)
    }
}

pub(crate) fn align_tab(
    align: bo_model::TabAlign,
    indent: bool,
    leader: Option<bo_model::TabLeader>,
) -> bo_model::index::AlignTab {
    bo_model::index::AlignTab {
        align,
        margin: !indent,
        leader: leader.unwrap_or(bo_model::TabLeader::None),
    }
}

/// Fill in the layout measurements a table tool needs (ECMA-376 Part 1, §17.4): row
/// heights for distributing rows, content widths for AutoFit to the contents. A
/// measurement that fails leaves the command as it is (the tool then falls back to
/// the table's own sizes).
fn measure_for_table_tool(
    edit: &mut TableEdit,
    s: &bo_edit::Session,
    fonts: &mut bo_text::FontManager,
    cache: &mut bo_layout::LayoutCache,
) {
    let wants = match edit {
        TableEdit::DistributeRows { heights } => heights.is_empty(),
        TableEdit::ColumnLine { widths, .. } | TableEdit::Resize { widths, .. } => {
            widths.is_empty()
        }
        TableEdit::AutoFit {
            mode: bo_edit::table_tools::AutoFit::Contents,
            widths,
        } => widths.is_empty(),
        TableEdit::RowLine { .. } => true,
        _ => false,
    };
    if !wants {
        return;
    }
    let Some((t, avail)) = s.caret_table() else {
        return;
    };
    let Ok(m) = bo_layout::measure_table(s.doc(), fonts, cache, t, avail.to_pt()) else {
        return;
    };
    let twips = |pt: f32| (pt * 20.0).round() as i32;
    // A set height leaves the row's borders out (§17.4.81 trHeight).
    let inner = || {
        let rows = m.row_heights.iter().zip(&m.row_borders);
        rows.map(|(h, b)| twips(h - b)).collect::<Vec<i32>>()
    };
    match edit {
        TableEdit::RowLine { row, height } => {
            *height -= m.row_borders.get(*row).map_or(0, |b| twips(*b));
        }
        TableEdit::DistributeRows { heights } => {
            *heights = inner();
        }
        TableEdit::ColumnLine { widths, .. } => {
            *widths = m.grid.iter().map(|w| twips(*w)).collect();
        }
        TableEdit::Resize {
            height,
            widths,
            heights,
            ..
        } => {
            *widths = m.grid.iter().map(|w| twips(*w)).collect();
            *heights = inner();
            if let Some(h) = height {
                *h = (*h - twips(m.row_borders.iter().sum())).max(1);
            }
        }
        TableEdit::AutoFit { widths, .. } => {
            // Columns as wide as their widest line; when the table would not fit,
            // all columns shrink in proportion to fill the available width.
            let total: f32 = m.max_widths.iter().sum();
            let room = avail.to_pt() - t.props.indent.map_or(0.0, |i| i.to_pt().max(0.0));
            let k = if total > room && total > 0.0 {
                room / total
            } else {
                1.0
            };
            *widths = m.max_widths.iter().map(|w| twips(w * k).max(1)).collect();
        }
        _ => {}
    }
}

/// Displayed page number of every body paragraph (0 when not laid out).
pub fn page_numbers(layout: &bo_layout::LayoutDocument, paragraphs: usize) -> Vec<u32> {
    let mut v = vec![0u32; paragraphs];
    for p in &layout.pages {
        for l in &p.lines {
            if let bo_layout::LineSource::Body(id) = l.source {
                if let Some(slot) = v.get_mut(id as usize) {
                    if *slot == 0 {
                        *slot = p.number;
                    }
                }
            }
        }
    }
    v
}

/// Distinguishes commands sharing a match arm.
enum CmdKind {
    Accept,
    Other,
}

/// Pixel size of a PNG (IHDR) or JPEG (SOFn) picture.
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    match bo_render::image::sniff(bytes) {
        bo_render::image::Format::Png => {
            // ISO/IEC 15948 §11.2.2 IHDR: width and height follow the chunk header.
            let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
            let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        }
        bo_render::image::Format::Jpeg => {
            bo_render::image::jpeg_info(bytes).map(|(w, h, _)| (w, h))
        }
        bo_render::image::Format::Other => None,
    }
}

/// An equation template: its id (named by the UI) and UnicodeMath text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EquationTemplate {
    /// Template id.
    pub id: String,
    /// UnicodeMath linear form.
    pub linear: String,
    /// Built up, as the document shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<EquationPicture>,
}

/// A titled part of a gallery of the Equation tab (`mathStructures`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MathSection {
    /// Key of its title.
    pub id: String,
    /// Its structures.
    pub items: Vec<MathStructureItem>,
}

/// A structure of a gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MathStructureItem {
    /// Id for `mathStructure`.
    pub id: String,
    /// Key of its name.
    pub name: String,
    /// The characters the name is about (an operator, a function, brackets).
    pub what: String,
    /// As the document shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<EquationPicture>,
}

/// An equation drawn for a menu: glyph outlines as SVG paths around a baseline at y = 0.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EquationPicture {
    /// Advance width (points).
    pub w: f32,
    /// Height above the baseline.
    pub asc: f32,
    /// Depth below the baseline.
    pub desc: f32,
    /// Glyphs: x, y, scale and the outline in font units (y down).
    pub glyphs: Vec<(f32, f32, f32, String)>,
    /// Rules: x1, y1, x2, y2, width.
    pub rules: Vec<(f32, f32, f32, f32, f32)>,
    /// Empty arguments: left, top, width, height.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub empty: Vec<[f32; 4]>,
}

/// The field the selection covers or the caret touches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldInfo {
    /// Its code (§17.16.1).
    pub code: String,
    /// It shows its code instead of its result.
    pub codes: bool,
}

/// A content control as the host sees it (§17.5.2 sdt).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlInfo {
    /// `text` | `richText` | `picture` | `comboBox` | `dropDown` | `date` | `checkbox` |
    /// `repeatingSection` | `group` | `other`.
    pub kind: &'static str,
    /// Title (§17.5.2.1 alias).
    pub title: Option<String>,
    /// Tag (§17.5.2.42).
    pub tag: Option<String>,
    /// Items of a list control (display texts).
    pub items: Vec<String>,
    /// A checkbox is checked.
    pub checked: Option<bool>,
    /// A date control's date (ISO 8601) and display format.
    pub date: Option<String>,
    /// Display format of a date control.
    pub format: Option<String>,
    /// The content shows the placeholder.
    pub placeholder: bool,
    /// The content cannot be edited (§17.5.2.23 lock).
    pub locked: bool,
    /// Bound node (§17.5.2.6 dataBinding `w:xpath`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
    /// The bound node exists (`false`: unbound, the control keeps its content).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bound: Option<bool>,
    /// The control cannot be deleted (§17.5.2.23 lock `sdtLocked` / `sdtContentLocked`).
    pub delete_locked: bool,
    /// A block-level control (around paragraphs).
    pub block: bool,
    /// The caret is in an item of a repeating section (an item can be added after it).
    pub repeating: bool,
    /// Rectangles of the control's extent (its frame).
    pub frame: Vec<SelRect>,
    /// Values of the items of a list control (same order as `items`).
    pub values: Vec<String>,
    /// [MS-DOCX] w15:appearance (`boundingBox` / `tags` / `hidden`; `None`: bounding box).
    pub appearance: Option<String>,
    /// [MS-DOCX] w15:color (`RRGGBB`).
    pub color: Option<String>,
    /// §17.5.2 temporary: removed once its contents are edited.
    pub temporary: bool,
    /// Language of a date control's display (§17.5.2 lid).
    pub lid: Option<String>,
    /// Gallery of a building block gallery control (§17.5.2 docPartList) or of a table of
    /// contents.
    pub gallery: Option<String>,
    /// Category of a building block gallery control.
    pub category: Option<String>,
}

impl ControlInfo {
    fn of(c: &bo_model::ContentControl) -> ControlInfo {
        use bo_model::ControlKind as K;
        let (kind, items, checked, date, format) = match &c.kind {
            K::Text { .. } => ("text", vec![], None, None, None),
            K::RichText => ("richText", vec![], None, None, None),
            K::Picture => ("picture", vec![], None, None, None),
            K::ComboBox(i) => (
                "comboBox",
                i.iter().map(|x| x.0.clone()).collect(),
                None,
                None,
                None,
            ),
            K::DropDown(i) => (
                "dropDown",
                i.iter().map(|x| x.0.clone()).collect(),
                None,
                None,
                None,
            ),
            K::Date {
                format, full_date, ..
            } => (
                "date",
                vec![],
                None,
                full_date.clone(),
                Some(format.clone()),
            ),
            K::Checkbox { checked, .. } => ("checkbox", vec![], Some(*checked), None, None),
            K::RepeatingSection => ("repeatingSection", vec![], None, None, None),
            K::RepeatingSectionItem => ("repeatingSectionItem", vec![], None, None, None),
            K::Group => ("group", vec![], None, None, None),
            K::Gallery { .. } => ("buildingBlockGallery", vec![], None, None, None),
            K::Other => ("other", vec![], None, None, None),
        };
        let values = match &c.kind {
            K::ComboBox(i) | K::DropDown(i) => i.iter().map(|x| x.1.clone()).collect(),
            _ => Vec::new(),
        };
        let (gallery, category) = match &c.kind {
            K::Gallery { gallery, category } => (Some(gallery.clone()), category.clone()),
            // §17.5.2.11 docPartObj: a table of contents has Update Table on its frame.
            _ if bo_edit::toc::is_toc_control(c) => {
                (Some(bo_edit::toc::TOC_GALLERY.to_owned()), None)
            }
            _ => (None, None),
        };
        ControlInfo {
            kind,
            title: c.alias.clone(),
            tag: c.tag.clone(),
            items,
            checked,
            date,
            format,
            placeholder: c.placeholder,
            locked: matches!(
                c.lock.as_deref(),
                Some("contentLocked" | "sdtContentLocked")
            ),
            binding: c.data_binding.as_ref().map(|b| b.xpath.clone()),
            bound: None,
            delete_locked: matches!(c.lock.as_deref(), Some("sdtLocked" | "sdtContentLocked")),
            block: c.block,
            repeating: false,
            frame: Vec::new(),
            values,
            appearance: c.appearance.clone(),
            color: c.color.clone(),
            temporary: c.temporary,
            lid: match &c.kind {
                K::Date { lid, .. } => lid.clone(),
                _ => None,
            },
            gallery,
            category,
        }
    }
}
