import type { DrawTool } from './controller';
import { savedCountNotes } from './wordCountOption';
import { savedGrid, type AlignTo, type DrawGrid } from './objectAlign';
import type { Language } from '@blueoffice/i18n';
import type {
  SpellInfo,
  DocInfo,
  DocObject,
  EditResult,
  FontChoice,
  MergeState,
  OpenedFile,
  OutlineItem,
  PeerCursor,
  ReviewState,
  SecurityInfo,
  SignatureReport,
  StoredDocument,
} from '@blueoffice/platform';
import type { ThemeSetting } from '@blueoffice/ui';
import { createStore } from 'zustand/vanilla';
import type { RecoveryCopy } from './autosaveSlots';
import type { ReaderBlock } from './FocusedReader';
import type { ReferenceDialogId } from './ReferenceDialogs';

export type Status =
  | { kind: 'idle' }
  | {
      kind: 'busy';
      key: 'status.loading' | 'status.exporting' | 'status.saving' | 'status.signing';
    }
  | { kind: 'info'; key: string; params?: Record<string, string> }
  | { kind: 'error'; key: string; message: string };

/** BlueDoc task panes (CORE-UI-006): Styles, Comments, Version history (CORE-VERSION-001), BlueScript (CORE-SCRIPT-001). */
export type DocTaskPane =
  | 'styles'
  | 'comments'
  /** Layout › Arrange › Selection Pane. */
  | 'objects'
  | 'versions'
  | 'script'
  /** Style Inspector and Reveal Formatting (DOC-STYLE-001). */
  | 'styleInspector'
  | 'revealFormatting'
  /** Mailings › Step-by-Step Mail Merge Wizard. */
  | 'mergeWizard'
  /** Help › Show Training. */
  | 'training';

/** `panes` with `id` shown (`on`) or hidden. */
export function togglePane(panes: DocTaskPane[], id: DocTaskPane, on = !panes.includes(id)) {
  const rest = panes.filter((p) => p !== id);
  return on ? [...rest, id] : rest;
}

export interface EditorState {
  doc: DocInfo | null;
  /** A new document never saved: its name is shown without an extension. */
  untitled: boolean;
  page: number;
  zoom: number;
  theme: ThemeSetting;
  language: Language;
  status: Status;
  engineReady: boolean;
  /** Latest editing result (selection, ribbon state, modified flag). */
  edit: EditResult | null;
  /** Latest review state (track changes, revisions, comments). */
  review: ReviewState | null;
  /** Mail-merge data source and preview. */
  merge: MergeState | null;
  panel:
    | 'find'
    | 'replace'
    | 'goTo'
    | 'symbols'
    | 'icons'
    | 'review'
    | 'merge'
    | 'savePassword'
    | 'notes'
    | 'sign'
    | 'signPdf'
    | 'signatures'
    | 'xmlMapping'
    | null;
  /** Verification of the opened file's digital signatures (null: unsigned / not checked). */
  signatures: SignatureReport | null;
  /** The opened file is signed: a change takes its signatures away. */
  signedNotice: boolean;
  /** Docked list of changes and comments (null: hidden). */
  reviewingPane: 'left' | 'bottom' | null;
  /** Drawing objects picked with Ctrl+click in the Selection pane (Arrange › Group). */
  pickedObjects: DocObject[];
  /** Pencil, eraser or link pointer in use. */
  drawTool: Extract<DrawTool, string> | null;
  /** Table Layout › View Gridlines (borderless cells). */
  tableGrid: boolean;
  /** Mailings › Highlight Merge Fields. */
  highlightFields: boolean;
  /** Laid-out height of the caret's table row when its height is automatic (twips). */
  autoRowHeight: number;
  /** The document came from an autosave and was not saved since. */
  recovered: boolean;
  /** Header & Footer › Show Document Text. */
  storyText: boolean;
  /** How many shapes were drawn: each opens Shape Format. */
  drawnShapes: number;
  /** Field codes shown instead of field results (Alt+F9). */
  fieldCodes: boolean;
  /** Edit Points (`outline`) or Edit Wrap Points of the selected object. */
  pointEdit: 'outline' | 'wrap' | null;
  /** Gallery the dialog "Save Selection" offers first. */
  saveGallery: string | null;
  /** Modal dialog. */
  dialog:
    | 'pageSetup'
    | 'link'
    | 'tableStyleModify'
    | 'tableStyleNew'
    | 'onlineVideo'
    | 'pasteSpecial'
    | 'tableProperties'
    | 'insertTable'
    | 'tableSort'
    | 'insertCells'
    | 'deleteCells'
    | 'caption'
    | 'crossReference'
    | 'footnotes'
    | 'tableFormula'
    | 'textToTable'
    | 'tableToText'
    | 'picturePosition'
    | 'drawingSize'
    | 'drawingWrap'
    | 'templates'
    | 'equation'
    | 'equationOptions'
    | 'mathAutoCorrect'
    | 'drawGrid'
    | 'field'
    | 'editField'
    | 'fieldCode'
    | 'control'
    | 'controlProps'
    | 'formField'
    | 'protectForms'
    | 'lockTracking'
    | 'defineList'
    | 'newListStyle'
    | 'setNumbering'
    | 'paragraph'
    | 'tabs'
    | 'zoom'
    | 'altText'
    | 'dateTime'
    | 'paragraphBorders'
    | 'tableBorders'
    | 'alignTab'
    | 'autoCorrect'
    | 'adminFormat'
    | 'pageBorders'
    | 'fillEffects'
    | 'compareDocuments'
    | 'combineDocuments'
    | 'customColors'
    | 'customFonts'
    | 'customSpacing'
    | 'saveStyleSet'
    | 'watermark'
    | 'saveBlock'
    | 'blocksOrganizer'
    | 'checkDocument'
    | 'spellCheck'
    | 'language'
    | 'wordCount'
    | 'columns'
    | 'lineNumbers'
    | 'hyphenation'
    | 'manualHyphen'
    | 'pdfExport'
    | 'textDirection'
    | 'cellDirection'
    | 'pageNumbers'
    | 'dropCap'
    | 'fontEffects'
    | 'phoneticGuide'
    | 'combineChars'
    | 'encloseChars'
    | 'signatureLine'
    | 'signLine'
    | ReferenceDialogId
    | import('./CitationDialogs').CitationDialogId
    | import('./MergeDialogs').MailMergeDialogId
    | null;
  /** Format Painter: off, once (single click) or sticky (double click; Esc stops). */
  painter: 'off' | 'once' | 'sticky';
  /** Font picker entries from the engine. */
  fonts: FontChoice[];
  /** Show the rulers. */
  showRuler: boolean;
  /** AutoRecover copies left behind, waiting to be restored. */
  recovery: RecoveryCopy[];
  /** A protected file waiting for its password ([MS-OFFCRYPTO]). */
  passwordPrompt: { file: OpenedFile; doc: StoredDocument | null; wrong: boolean } | null;
  /** The open file has macros (kept, never run): show the warning bar. */
  macroWarning: boolean;
  /** Runs converted from TCVN3 / VNI to Unicode on open (0 = no notice). */
  legacyNotice: number;
  /** Parts of the opened `.doc` that are not read (keys of `legacy.lost`). */
  lostNotice: string[];
  /** Collaborators editing the same document (live collaboration). */
  peers: PeerCursor[];
  /** Draw collaborators' carets. */
  showPeers: boolean;
  /** Spelling as you type (red wavy underline). */
  spellingOn: boolean;
  /** Grammar and style as you type (blue wavy underline). */
  grammarOn: boolean;
  /** Spelling menu open at a point (right click on a misspelt word). */
  spellMenu: { x: number; y: number; info: SpellInfo } | null;
  /** Final mark, read-only state, label, restricted editing (CORE-SEC-001). */
  security: SecurityInfo | null;
  /** Protection UI: the Protect dialog, or the "view only / edit" prompt on open. */
  protectUi: 'panel' | 'prompt' | null;
  /** Split view (View › Window): the first pane's share of the height; `null` = one pane. */
  split: number | null;
  /** Overtype mode (Insert key): typed text replaces what follows the caret. */
  overtype: boolean;
  /** The selection is being extended from the keyboard (F8). */
  extending: boolean;
  /** The outline view shows headings down to this level; null: all, with the text. */
  outlineLevel: number | null;
  /** Side by side with another window, and whether the two scroll together. */
  sideBySide: boolean;
  syncScroll: boolean;
  /** Proofing marks in the document (`null`: not checked yet). */
  proofErrors: number | null;
  /** BlueDoc view (View › Views): print, web or draft layout, outline view, read mode. */
  viewMode: 'print' | 'web' | 'draft' | 'outline' | 'read';
  /** Focus mode: ribbon and status bar hidden. */
  focusMode: boolean;
  /** Focused reader (CORE-LANG-004): its text and the block to start at (null: closed). */
  focusedReader: { blocks: ReaderBlock[]; start: number } | null;
  /** Navigation pane tab (null: closed). */
  navPane: 'headings' | 'pages' | 'results' | null;
  /** Open task panes besides navigation (CORE-UI-006), in opening order. */
  taskPanes: DocTaskPane[];
  /** Compare › Show Source Documents. */
  sourceDocs: 'original' | 'revised' | 'both' | null;
  /** The Comments pane takes the keyboard for a new comment. */
  writeComment: boolean;
  /** Formatting marks (¶ · →) shown. */
  showMarks: boolean;
  /** View › Gridlines (display only). */
  gridlines: boolean;
  /** Grid and Guides: the drawing grid and what dragged objects stop at. */
  drawGrid: DrawGrid;
  /** Word counts take in text boxes, footnotes and endnotes. */
  countNotes: boolean;
  /** What Arrange › Align aligns to. */
  alignTo: AlignTo;
  /** View › Page Movement › Side to Side. */
  sideToSide: boolean;
  /** Document outline (outline view, navigation pane headings). */
  outline: OutlineItem[] | null;
  /** Bumped whenever page content changes (thumbnails, outline follow it). */
  layoutVersion: number;
}

export const initialState = (language: Language, theme: ThemeSetting): EditorState => ({
  doc: null,
  untitled: false,
  page: 0,
  zoom: 1,
  theme,
  language,
  status: { kind: 'idle' },
  engineReady: false,
  edit: null,
  review: null,
  merge: null,
  panel: null,
  dialog: null,
  saveGallery: null,
  pointEdit: null,
  painter: 'off',
  fonts: [],
  showRuler: true,
  recovery: [],
  passwordPrompt: null,
  macroWarning: false,
  legacyNotice: 0,
  lostNotice: [],
  signatures: null,
  signedNotice: false,
  reviewingPane: null,
  pickedObjects: [],
  drawTool: null,
  tableGrid: false,
  highlightFields: false,
  autoRowHeight: 0,
  recovered: false,
  storyText: true,
  drawnShapes: 0,
  fieldCodes: false,
  peers: [],
  showPeers: true,
  spellingOn: true,
  grammarOn: true,
  spellMenu: null,
  security: null,
  protectUi: null,
  split: null,
  overtype: false,
  extending: false,
  outlineLevel: null,
  sideBySide: false,
  syncScroll: true,
  proofErrors: null,
  viewMode: 'print',
  focusMode: false,
  focusedReader: null,
  navPane: null,
  taskPanes: [],
  sourceDocs: null,
  writeComment: false,
  showMarks: false,
  gridlines: false,
  drawGrid: savedGrid(),
  countNotes: savedCountNotes(),
  alignTo: null,
  sideToSide: false,
  outline: null,
  layoutVersion: 0,
});

export const createEditorStore = (language: Language, theme: ThemeSetting) =>
  createStore<EditorState>()(() => initialState(language, theme));

export type EditorStore = ReturnType<typeof createEditorStore>;
