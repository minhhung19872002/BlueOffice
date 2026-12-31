import {
  DocumentView,
  MAX_ZOOM,
  MIN_ZOOM,
  type DocumentViewOptions,
  type ImeEvent,
  type StoryFrame,
} from '@blueoffice/canvas-host';
import { overtypeInsert } from './overtype';
import { WordCountDialog } from './WordCountDialog';
import { keepCountNotes } from './wordCountOption';
import { useLeave } from './useLeave';
import { useWindowTools, type WindowTools } from './windowTools';
import { loadIgnoredWords, loadUserWords, saveUserWord, spellMenuLines } from './SpellMenu';
import {
  LanguageDialog,
  PROOF_LANGUAGES,
  SpellCheckDialog,
  loadProofOptions,
} from './SpellCheckDialog';
import { AutoCorrectDialog, loadAutoCorrect, openSetupCommand } from './AutoCorrectDialog';
import { MacroViewer, useMacroViewer } from './MacroViewer';
import type { CheckTab } from './CheckDocument';
import { DocCheckDocumentDialog, statusIssues } from './DocCheckDocument';
import { VersionsPane } from './versions/VersionsPane';
import { createI18n, engineErrorText, I18nextProvider, type Language } from '@blueoffice/i18n';
import type {
  Alignment,
  Pos,
  DocObject,
  CharFormat,
  DocSmartArtInfo,
  EditCommand,
  EditResult,
  ControlInfo,
  MergePrompt,
  OpenedFile,
  ParaFormat,
  EquationTemplate,
  PdfExport,
  Platform,
  BlockGalleryGroup,
  RecentFile,
  SelRect,
  SigningDefaults,
  SignRequest,
  SpellInfo,
  DocInfo,
  StoredDocument,
  TableEdit,
  TableFrame,
  VbaProjectInfo,
  ViewLayoutMode,
  MergeKind,
} from '@blueoffice/platform';
import {
  CLIP_MIME,
  ownForm,
  onTextScaleChange,
  textScale,
  BLOCK_STORE_KEY,
  FileSaveError,
  PASSWORD_REQUIRED,
  replaceMessage,
  savedMessage,
  sameType,
  blocksOfGroup,
  SPLIT_DEFAULT,
  SPLIT_MIN,
  THEME_MIME,
  WEB_FORMAT_COMMANDS,
  clampSplit,
  dragSplit,
  inTextBox,
  WRONG_PASSWORD,
  openExtensions,
  openProtection,
  updateNotice,
  webFormats,
  withExtension,
  organizationOdf,
  policyBlocksCommand,
  emlDraftsProvider,
  MODEL3D_FILES,
} from '@blueoffice/platform';
import {
  DialogButtonLabels,
  Dialog,
  Ribbon,
  ribbonLabels,
  RIBBON_CONTEXTS,
  CommandSearch,
  STATUS_ITEMS,
  StatusAccessibility,
  StatusBar,
  useAccessibilityState,
  StatusButtons,
  StatusZoom,
  getThemePref,
  setThemePref,
  useStatusBarPrefs,
  useThemePref,
  TitleBar,
  titleBarWindow,
  QuickAccessBar,
  useCommandSearchShortcut,
  nextDensity,
  nextTheme,
  setDensity,
  getDensity,
  useDensity,
  BlueFluentProvider,
  useResolvedTheme,
  usePictureTools,
  PictureActionsHub,
  useObjectTools,
  ObjectActionsHub,
  TaskPaneHost,
  taskPaneInsets,
  useTaskPaneLayout,
  useRememberOpenTaskPanes,
  activateTaskPane,
  taskPaneDock,
  reopenedTaskPanes,
  type TaskPaneDef,
  type RibbonTab,
  type ThemeSetting,
  DOC_COMMENT_LINES,
  DOC_FIELD_LINES,
  DOC_MENUS,
  DOC_SUBMENUS,
  MiniToolbar,
  Popover,
  Icon,
  hasIcon,
  isContextMenuKey,
  menuPointOf,
  registryMenuLookup,
  menuSearch,
  pasteOptionLines,
  resolveMenu,
  withAccessKeys,
  ribbonMenuLookup,
  type DocMenuContext,
  type MenuLine,
  type RibbonItem,
} from '@blueoffice/ui';
import { pictureTabLabels, registerPictureCommands } from './pictureTools';
import { objectPlatform, objectToolsLabels, registerObjectCommands } from './objectTools';
import { docObjectContexts, docObjectTabs } from './objectContexts';
import {
  AArrowDown,
  AArrowUp,
  CaseSensitive,
  AlignCenter,
  AlignJustify,
  AlignLeft,
  AlignRight,
  Bold,
  ClipboardType,
  LayoutTemplate,
  PaintBucket,
  Paintbrush,
  ChevronLeft,
  ChevronRight,
  ClipboardPaste,
  Copy,
  Eye,
  FileDown,
  FileSpreadsheet,
  FilePlus,
  FileText,
  Film,
  Focus,
  FolderOpen,
  Image,
  Italic,
  Sparkles,
  Link2,
  List,
  ListIndentDecrease,
  ListIndentIncrease,
  ListOrdered,
  Layers,
  Lock,
  Mails,
  MessageSquarePlus,
  Omega,
  PanelLeft,
  Pilcrow,
  ArrowDownAZ,
  GraduationCap,
  Crop,
  Camera,
  Keyboard,
  CircleHelp,
  ChevronsRight,
  ChevronsLeft,
  Printer,
  Redo2,
  RefreshCw,
  RemoveFormatting,
  Replace,
  Save,
  ShieldCheck,
  Signature,
  Scissors,
  Search,
  Share2,
  SquareDashedMousePointer,
  SquareSplitVertical,
  Strikethrough,
  Subscript,
  Superscript,
  Table,
  Underline,
  Undo2,
  X,
  Sigma,
  TextCursorInput,
  History,
  ListChecks,
  FileCode,
  Table2,
  WrapText,
  SquareCheck,
  SquareChevronDown,
  SlidersHorizontal,
  LockKeyhole,
  BookOpen,
  Globe,
  PenLine,
  Bookmark,
  Network,
  ChartArea,
  ChartBar,
  ChartColumn,
  ChartLine,
  ChartPie,
  Pencil,
  Palette,
  MessageSquare,
  SquareTerminal,
  Shapes,
  BookA,
  PencilLine,
} from 'lucide-react';
import { docScriptHost, recordEngine, ScriptPane, ScriptRecorder } from '@blueoffice/script';
import { docSelection, useAddins } from '@blueoffice/addins';
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from 'react';
import { CommandRegistry } from './commands';
import { useScriptBindings } from './scriptBindings';
import { DocController, MATH_UNSUPPORTED, type DrawTool, type EditView } from './controller';
import {
  arrangeGroup,
  borderCommands,
  designTab,
  layoutTab,
  pictureTabGroups,
  PICTURE_ALIGNS,
  PICTURE_WRAPS,
  referencesTab,
  reviewTab,
  searchOnlyTab,
  viewTab,
  type DocRibbonContext,
} from './docRibbonTabs';
import { DocDrawHub, registerDocDrawCommands, useDocDraw } from './draw/docDraw';
import { docDrawTab, inkGroup } from './draw/docDrawTab';
import { noteTarget } from './NextNoteMenu';
import { BookmarkDialog } from './BookmarkDialog';
import {
  AltTextDialog,
  currentObject,
  DocSelectionPane,
  groupable,
  keepPicks,
  objectAt,
  objectsIn,
  keyOf as objectKey,
  togglePick,
} from './DocSelectionPane';
import {
  headerFooterTab,
  mailingsTab,
  shapeTab,
  tableDesignTab,
  tableLayoutTab,
} from './docContextTabs';
import contextStyles from './ContextTabs.module.css';
import { EquationOptionsDialog, loadMathDefaults } from './EquationOptionsDialog';
import { MathAutoCorrectDialog } from './MathAutoCorrectDialog';
import { EquationFrame } from './EquationFrame';
import { canSaveEquation, equationTab } from './EquationTab';
import { EquationMenuPanel, SymbolMenuPanel } from './InsertMenus';
import {
  MoreColors,
  ThemeColorsScope,
  textColorOf,
  useThemeSource,
  withTheme,
} from './DocColorPalette';
import { DEFAULT_LOOK_OPTIONS, useTableLook } from './TableStyles';
import { goToPlace, goToTarget } from './goTo';
import { focusBack } from './focusBack';
import {
  BorderSample,
  DEFAULT_TABLE_PEN,
  PRESET_LINES,
  pointsText,
  type TablePen,
} from './TableBorderPen';
import { TabsDialog } from './TabsDialog';
import { DrawGridDialog } from './DrawGridDialog';
import {
  alignMove,
  alignsTo,
  areaOf,
  around,
  canDistribute,
  distributeMoves,
  keepGrid,
  SNAP_PX,
  snapBox,
} from './objectAlign';
import { ScreenClipDialog } from './ScreenClipDialog';
import { SortTextDialog } from './SortTextDialog';
import { FindRecipientDialog } from './FindRecipientDialog';
import { CopyNotice, useCopyTrouble } from './CopyNotice';
import { AutosaveSlots, oneAtATime, type RecoveryCopy } from './autosaveSlots';
import { autosaveInterval, loadAutosavePref, onAutosavePref } from './autosavePref';
import { quickTableCommands, quickTableSpec } from './QuickTables';
import { TableFrames } from './TableFrameLayer';
import { TableMenu } from './TableMenu';
import { loadDesignDefaults, saveDesignDefaults, type ThemeParts } from './designDefaults';
import { loadPageDefaults, savePageDefaults } from './pageDefaults';
import { TrainingPane } from './TrainingPane';
import { MergeWizardPane } from './MergeWizardPane';
import { docxToHtml } from './docxToHtml';
import { odtToHtml } from './odtToHtml';
import { OnlineVideoDialog, videoPoster } from './OnlineVideoDialog';
import { ShapesMenu } from './ShapesMenu';
import { shapeTool } from './shapeFormat/catalog';
import { EditPointsOverlay } from './shapeFormat/EditPoints';
import { DrawingLayoutDialog } from './shapeFormat/LayoutDialog';
import { useDrawingPreview } from './shapeFormat/livePreview';
import { insertDocTextBox, TextBoxMenu } from './TextBoxMenu';
import { insertDocWordArt, WordArtMenu } from './WordArtMenu';
import { MergeCheckDialog } from './MergeCheckDialog';
import { MatchFieldsDialog, MergeBlockDialog, type MergeBlockKind } from './MergeBlockDialog';
import { ParagraphBordersDialog } from './ParagraphBordersDialog';
import { DateTimeDialog } from './DateTimeDialog';
import { TextEffectsMenu } from './TextEffectsMenu';
import { UnderlineMenu } from './UnderlineMenu';
import { ZoomDialog } from './ZoomDialog';
import { zoomStep } from './zoomStep';
import { ParagraphDialog } from './ParagraphDialog';
import { cellBorder, paragraphBorder, ParagraphBordersMenu } from './ParagraphBorders';
import styles from './Editor.module.css';
import { SymbolPanel } from './SymbolPanel';
import { IconPanel } from './IconPanel';
import { insertDocIcons } from './insertIcons';
import { DocClipboardUi } from './clipboard/DocClipboardUi';
import { pasteChoices, type DocPasteRecord } from './clipboard/docPaste';
import { CaptionDialog } from './CaptionDialog';
import { LinkDialog } from './LinkDialog';
import { TableStyleHost, tableStylesChanged } from './TableSets';
import { PasteSpecialDialog, type PasteClip } from './PasteSpecialDialog';
import { FootnoteDialog } from './FootnoteDialog';
import { CrossReferenceDialog } from './CrossReferenceDialog';
import { MergeFieldPanel } from './ReferencePanels';
import { CommentsPanel, ReviewPanel } from './ReviewPanel';
import { ReviewingPane } from './ReviewingPane';
import {
  balloonLabel,
  LockTrackingDialog,
  registerTrackingCommands,
  reviewErrorKey,
} from './TrackingControls';
import { PasswordDialog, SavePasswordPanel } from './SecurityPanels';
import { SaveAsTypeDialog, copyName, planOpen, saveName } from './FileVariants';
import { AutoTextTip, useAutoTextTip } from './AutoTextTip';
import { blockLabel } from './builtinBlocks';
import {
  BlockGallery,
  BlockGalleryMenu,
  BlockGalleryPanel,
  BlocksOrganizer,
  blockErrorKey,
  canSaveBlock,
  clearBlockPreviews,
  insertBlock,
  MenuActions,
  SAVE_COMMANDS,
  SaveBlockDialog,
} from './BuildingBlocks';
import {
  CustomColorsDialog,
  CustomFontsDialog,
  CustomSpacingDialog,
  SaveStyleSetDialog,
} from './CustomDesignDialogs';
import { ShiftCellsDialog } from './ShiftCellsDialog';
import { fromBase64, toBase64 } from './clipboard/docPaste';
import {
  identityNames,
  isProtectionRefusal,
  refusalKey,
  OpenProtectionDialog,
  ProtectDialog,
  ProtectionBar,
  ProtectionStatus,
} from './ProtectionPanels';
import { SignaturesPanel, SignDialog } from './SignaturePanels';
import {
  bytesToSign,
  imagesCommand,
  InsertSignatureLineDialog,
  isoDay,
  type LineChoice,
  lineSignRequest,
  newLineId,
  SignLineDialog,
  statusCommand,
} from './SignatureLineDialogs';
import {
  bytesToBase64,
  documentState,
  looksSigned,
  parseRemembered,
  remember,
  SIGNING_SETTING_KEY,
  signedFileName,
  type RememberedSigning,
  type SignForm,
} from './signing';
import { useDeferredStore } from './deferredStore';
import { SpellSchedule } from './spellSchedule';
import {
  createEditorStore,
  togglePane,
  type DocTaskPane,
  type EditorState,
  type EditorStore,
} from './store';
import { STYLE_TILE_WIDTH, StylesBox, StylesGallery } from './StylesGallery';
import { StylesPane, type StylesPaneRequest } from './StylesPane';
import { RevealFormattingPane, StyleInspectorPane } from './StyleInspector';
import { taskPaneLabels } from './taskPaneLabels';
import {
  NotesPanel,
  EquationDialog,
  FieldDialog,
  ControlDialog,
  ControlBar,
  AlignTabDialog,
} from './DocDialogs';
import { ControlPropsDialog, FieldCodeDialog, FieldPromptDialog } from './FieldControlDialogs';
import {
  ControlDropDown,
  FieldCodeEditor,
  dropKind,
  isContents,
  type GalleryBlock,
  type ToClient,
} from './ControlInPlace';
import { AdminFormatDialog, TemplateDialog } from './TemplateDialogs';
import { CellDirectionDialog, ConvertDialog, FormulaDialog, SortDialog } from './TableToolDialogs';
import {
  EnvelopeDialog,
  FinishDialog,
  LabelsDialog,
  ProviderDialog,
  RecipientsDialog,
  RuleDialog,
  RULE_KINDS,
  type FinishMode,
  type RuleKind,
} from './MergeDialogs';
import {
  FormFieldBar,
  FormFieldDialog,
  ProtectFormsDialog,
  formErrorKey,
} from './FormFieldDialogs';
import {
  ColorPicker,
  FontFamilyPicker,
  FontSizeBox,
  SpacingMenu,
  nextFontSize,
} from './FontControls';
import { BalloonThread, type BalloonAt } from './BalloonThread';
import { insertFieldBraces } from './fieldBraces';
import { includeError, includeFile } from './includeFile';
import { ListFromCaret } from './ListFromCaret';
import { goToRevision } from './goToRevision';
import { ListLibrary, MultilevelMenu, SetNumberingDialog } from './ListDialogs';
import { WatermarkDialog } from './PageBackgroundDialogs';
import {
  ColumnsDialog,
  DropCapDialog,
  HyphenationDialog,
  ManualHyphenDialog,
  PageNumberDialog,
  LineNumbersDialog,
  TextDirectionDialog,
} from './LayoutDialogs';
import { PdfExportDialog } from './PdfExportDialog';
import { FindReplaceDialog, nextMatch } from './FindReplaceDialog';
import { DESKTOP_KEYS, WORD_KEYS } from './wordKeys';
import { DOC_MENU_KEYS } from './docMenuKeys';
import { FontDialog } from './FontDialog';
import { EncloseDialog } from './EncloseDialog';
import { CombineCharsDialog, PhoneticGuideDialog } from './FontEffectsDialog';
import { PageNumberMenu, PageNumberPanel, type NumberPart } from './PageNumberMenu';
import { PageSetupDialog } from './PageSetupDialog';
import { InsertTableDialog, TablePropertiesDialog } from './TableDialogs';
import {
  baseOf,
  CompareDialog,
  SourceDocumentsPane,
  type CompareFile,
  type CompareRequest,
  type CompareSide,
} from './CompareDialog';
import { FillEffectsDialog } from './FillEffectsDialog';
import { isReferenceDialog, ReferenceDialog } from './ReferenceDialogs';
import { CitationDialog, isCitationDialog, errorKey as citeErrorKey } from './CitationDialogs';
import { pageBoxIn, Rulers, setupOf, type PageBox } from './Ruler';
import { NavigationPane } from './NavigationPane';
import { XmlMappingPane } from './XmlMappingPane';
import { OutlineView } from './OutlineView';
import { MergeRulesDialog } from './MergeRulesDialog';
import { ReadMode } from './ReadMode';
import { FocusedReader } from './FocusedReader';
import { docReaderBlocks, readerStart } from './docFocusedReader';
import { filePlace } from './FilePlace';
import { DocPrintLayout } from './print/DocPrintLayout';
import { PrintPanel } from './print/PrintPanel';
import { useReadAloud, type ReadAloud } from './ReadAloudBar';
import { registerReadAloudCommands } from './readAloudCommands';
import { docReadRequest } from './docReadAloud';
import { useDictation, type Dictation } from './DictationBar';
import { registerDictationCommands } from './dictationCommands';
import { docDictationTarget } from './docDictation';
import { useTranslate, type TranslateAction } from './TranslatePane';
import { useBlueAi } from './AiPane';
import {
  thesaurusMenuEntry,
  useThesaurus,
  useThesaurusMenu,
  type Thesaurus,
} from './ThesaurusPane';
import { docReplaceWord, docWordAtCaret } from './docThesaurus';
import { AiLink, registerAiCommands } from './aiCommands';
import { DOC_AI_COMMANDS, docAiFeatures } from './docAi';
import { TranslateLink, registerTranslateCommands } from './translateCommands';
import {
  docInsertAfter,
  docSelectionText,
  translateDocumentSegments,
  translatedName,
} from './docTranslate';
import { demoted, promoted } from './outlineModel';
import viewStyles from './Views.module.css';
import {
  SmartArtDialog,
  smartArtPicturePicker,
  type SmartArtDraft,
  type SmartArtPreviewLoader,
} from './SmartArtDialog';
import {
  SmartArtLivePreview,
  SmartArtPaneToggle,
  SmartArtSelection,
  SmartArtTextPane,
  registerSmartArtTools,
  smartArtDesignGroups,
  smartArtDesignLabels,
  type SmartArtToolsApi,
  latestOnly,
} from './SmartArtTools';
import { ChartDialog, type ChartDialogMode, type ChartDraft } from './chart/ChartDialog';
import { chartPreviewCommand, sameDraft } from './chart/chartDraft';
import { SaveChartTemplateDialog } from './chart/chartDesign';
import { ChartFormatPane } from './chart/ChartFormatPane';
import { MergeListDialog } from './MergeListDialog';
import { FormatShapePane } from './shapeFormat/FormatShapePane';
import {
  chartCommand,
  chartDraftOf,
  docChartTabs,
  docGalleryLoader,
  registerDocChartCommands,
} from './chart/docCharts';
import { FileBackstage, notePrinted, type BackstagePropertiesAccess } from './FileBackstage';
import { useCustomShortcuts } from './ShortcutsDialog';
import { useRibbonCustomization } from './RibbonCustomizeDialog';
import { commandLabel, shortcutCommands, useContextMenu, type OpenContextMenu } from './commandUi';

/**
 * Contexts whose tab is activated when they appear (CORE-UI-001);
 * the caret moves through table cells while typing: the Table tab only shows.
 */
// Caret contexts (a table cell, an equation, the text of a shape) only show; a shape just drawn
// activates its tab (`occasion`).
const AUTO_CONTEXTS = RIBBON_CONTEXTS.filter(
  (c) => c !== 'table' && c !== 'equation' && c !== 'shape',
);

/** Options controlled by the embedding host (prompt §3.5). */
export interface HostConfig {
  brandName?: string;
  showShare?: boolean;
  showClose?: boolean;
  onShare?: () => void;
  onClose?: () => void;
}

export interface BlueEditorProps {
  platform: Platform;
  app?: 'doc' | 'sheet' | 'slide';
  language?: Language;
  /** View › Language switched the interface language (the shell may remember it). */
  onLanguageChange?: (language: Language) => void;
  /** Whether the rulers start shown (View › Ruler); the web shell starts without, as online. */
  ruler?: boolean;
  theme?: ThemeSetting;
  host?: HostConfig;
  /** URL of the sample document (served by the shell). */
  sampleUrl?: string;
  /** Called after a document is opened (for analytics / recent files). */
  onDocumentOpened?: (name: string, pageCount: number) => void;
  /** Autosave interval in ms (0 disables). */
  autosaveMs?: number;
  /** Start with a new document instead of the welcome page (Start screen › Blank). */
  startBlank?: boolean;
}

const ICON = 20;
const NO_PAGES: DocInfo['pages'] = [];
/** What Quick Parts offers. */
const QUICK_PART_GROUPS: BlockGalleryGroup[] = ['quickParts', 'textBox', 'table'];
const SMALL = 16;
/** Room the docked reviewing pane takes from the pages (CSS px, see ReviewingPane.module.css). */
const REVIEWING_SIZE = { left: 300, bottom: 220 };
/** Text of a file: UTF-8 (a BOM is dropped), else UTF-16 with its BOM. */
/** Shape Outline › Weight entries, points. */
/** Align menu entries (relative to the margins). */

export function textFromBytes(bytes: Uint8Array): string {
  if (bytes[0] === 0xff && bytes[1] === 0xfe)
    return new TextDecoder('utf-16le').decode(bytes.slice(2));
  if (bytes[0] === 0xfe && bytes[1] === 0xff)
    return new TextDecoder('utf-16be').decode(bytes.slice(2));
  return new TextDecoder('utf-8').decode(bytes).replace(/^\uFEFF/, '');
}

/** URL parameter of a window opened for an AutoRecover copy. */
const RECOVER_PARAM = 'recover';

type Registry = CommandRegistry<EditorState>;

/** An open BlueDoc context menu (CORE-UI-003). */
type DocMenu = OpenContextMenu & {
  context: DocMenuContext;
  spell?: SpellInfo;
  /** The closed header or footer under the pointer. */
  area?: { page: number; header: boolean };
};

/** Right click on a page, from the document view. */
interface DocContextEvent {
  page: number;
  x: number;
  y: number;
  clientX: number;
  clientY: number;
  target: EventTarget | null;
}

/** What the selection is in, for its context menu. */
/** Menus with the synonyms of the word at the caret. */
const TEXT_MENUS = new Set<DocMenuContext>(['text', 'list', 'field', 'note', 'table']);
/** Menus of text with a comment: it can be answered from them. */
const COMMENTED_MENUS = new Set<DocMenuContext>([...TEXT_MENUS, 'spelling', 'revision', 'cells']);
/** Orders and groups: for objects beside the text only. */
const FLOATING_ONLY = new Set(['menu.group', 'menu.front', 'menu.back']);

/** Asks what to update in the table of contents, or says that there is none. */
async function askUpdateToc(c: DocController | null, store: EditorStore) {
  const r = await c?.run({ cmd: 'tocState' });
  if (r?.toc?.exists) store.setState({ dialog: 'updateToc' });
  else store.setState({ status: { kind: 'info', key: 'status.noToc' } });
}

/** A text menu with more lines after the clipboard: of the field or the comment at the caret. */
function withLines(menu: readonly string[], lines: readonly string[] | null): readonly string[] {
  if (!lines) return menu;
  const at = menu.indexOf('-') + 1;
  return [...menu.slice(0, at), ...lines, ...menu.slice(at)];
}

const notAfter = (a: Pos, b: Pos) => a.p < b.p || (a.p === b.p && a.o <= b.o);

/** The comment that starts a thread and whose text holds the caret. */
const commentAtCaret = (s: EditorState) => {
  const at = s.edit?.story ? null : s.edit?.selection.focus;
  return s.review?.comments.find(
    (c) =>
      c.parent === null && at && c.start && c.end && notAfter(c.start, at) && notAfter(at, c.end),
  );
};

/** The caret is in text that was changed while changes are tracked. */
const atRevision = (s: EditorState) => {
  const at = s.edit?.selection.focus;
  const story = s.edit?.story?.kind;
  return !!s.review?.revisions.some(
    (r) => at && r.story?.kind === story && notAfter(r.start, at) && notAfter(at, r.end),
  );
};

/** What a line of Insert › Drop Cap puts in: a letter three lines high, or none. */
const dropCapOf = (
  position: 'drop' | 'margin',
): Extract<EditCommand, { cmd: 'setDropCap' }>['dropCap'] => ({
  position,
  font: null,
  lines: 3,
  distance: 0,
});

const isRange = (sel?: EditResult['selection']) =>
  !!sel && (sel.anchor.p !== sel.focus.p || sel.anchor.o !== sel.focus.o);

function docMenuContext(s: EditorState): DocMenuContext {
  const f = s.edit?.format;
  const story = s.edit?.story?.kind;
  if (s.edit?.math || s.edit?.equation) return 'equation';
  if (f?.pictureTools) return 'picture';
  if (
    f?.smartArt ||
    f?.chart ||
    f?.ole ||
    ((f?.shapeTools || f?.groupTools) && !inTextBox(s.edit?.story))
  )
    return 'shape';
  // `picture` is the place of any floating object, so the shapes come first.
  if (f?.picture && isRange(s.edit?.selection)) return 'picture';
  if (f?.table?.part)
    return ({ table: 'wholeTable', rows: 'tableRows', columns: 'tableColumns' } as const)[
      f.table.part
    ];
  if (f?.table?.multiCell) return 'cells';
  if (atRevision(s)) return 'revision';
  if (f?.table) return 'table';
  if (f?.dropCap) return 'dropCap';
  if (story === 'footnote' || story === 'endnote') return 'note';
  if (f?.reference) return 'field';
  return f?.numbering ? 'list' : 'text';
}

/** Commands with a picture of their own in the right-click menu. */
const MENU_PICTURES: Record<string, string> = {
  'format.fontDialog': 'doc.fontDialog',
  'format.paragraphDialog': 'doc.paragraphDialog',
  'table.deleteTable': 'doc.deleteTable',
  'table.textDirectionDialog': 'doc.textDirection',
};

let painterClickAt = 0;
/** Whether this Format Painter click follows the previous one closely (double click). */
function painterDoubleClick(): boolean {
  const now = Date.now();
  const double = now - painterClickAt < 450;
  painterClickAt = now;
  return double;
}

/** Task panes reopened on the next start when left open (CORE-UI-006). */
const REMEMBERED_DOC_PANES = [
  'styles',
  'comments',
  'styleInspector',
  'revealFormatting',
] as const satisfies readonly DocTaskPane[];

/** The editor. Everything platform-specific comes from `platform`. */
/** What every engine result writes (DocController's `onResult`): rendered after the paint. */
const DEFERRED_STATE = [
  'edit',
  'doc',
  'outline',
  'layoutVersion',
  'review',
  'merge',
  'security',
] as const satisfies readonly (keyof EditorState)[];

/** A file name without its extension. */
const plainName = (name: string) => name.replace(/\.[^.]+$/, '');

export function BlueEditor(props: BlueEditorProps) {
  const [i18n] = useState(() => createI18n(props.language));
  const [labels] = useState(() => () => ({
    ok: i18n.t('dlg.ok'),
    cancel: i18n.t('dlg.cancel'),
    close: i18n.t('dlg.close'),
  }));
  return (
    <I18nextProvider i18n={i18n}>
      <DialogButtonLabels value={labels}>
        <ThemeColorsScope>
          <EditorInner {...props} i18nInstance={i18n} />
        </ThemeColorsScope>
      </DialogButtonLabels>
    </I18nextProvider>
  );
}

/** Picture tools commands that only read the picture. */
const PICTURE_QUERIES = new Set(['pictureInfo', 'picturePreviews', 'pictureBackgroundPreview']);

/**
 * The commands of Home kept in the one-row (simplified) ribbon, as the online word processor
 * shows them: undo / redo, paste and the format painter, the font box, size, grow / shrink,
 * bold, italic, underline, highlight and colour, lists, indents, alignment and the style box.
 */
const ONLINE_ROW = new Set([
  'edit.undo',
  'edit.redo',
  'edit.paste',
  'format.painter',
  'format.fontFamily',
  'format.fontSize',
  'format.growStep',
  'format.shrinkStep',
  'format.bold',
  'format.italic',
  'format.underline',
  'format.underlineStyles',
  'format.highlight',
  'format.color',
  'format.bullets',
  'format.bulletLibrary',
  'format.numbering',
  'format.numberingLibrary',
  'format.outdent',
  'format.indent',
  'format.alignLeft',
  'format.alignCenter',
  'format.alignRight',
  'format.justify',
  'styles.gallery',
]);

function withOnlineRow(tabs: RibbonTab[]): RibbonTab[] {
  return tabs.map((tab) => ({
    ...tab,
    groups: tab.groups.map((g) => ({
      ...g,
      // Small buttons beside large ones stack in columns, as in desktop word processors.
      smallColumns: true,
      items:
        tab.id === 'home'
          ? g.items.map((i) => (ONLINE_ROW.has(i.id) ? { ...i, simplified: true } : i))
          : g.items,
    })),
  }));
}

function EditorInner({
  platform: basePlatform,
  app = 'doc',
  language = 'en-US',
  // Follows the system (dark mode, forced colours / more contrast) like BlueSheet and BlueSlide.
  theme = 'auto',
  host,
  sampleUrl,
  onDocumentOpened,
  autosaveMs = 15_000,
  onLanguageChange,
  ruler = true,
  startBlank = false,
  i18nInstance,
}: BlueEditorProps & { i18nInstance: ReturnType<typeof createI18n> }) {
  const t = useMemo(() => i18nInstance.t.bind(i18nInstance), [i18nInstance]);
  // Macro recorder (CORE-SCRIPT-002): it sees every engine command the editor sends.
  const [recorder] = useState(() => new ScriptRecorder('doc'));
  const platform = useMemo(
    () => ({ ...basePlatform, engine: recordEngine(basePlatform.engine, recorder) }),
    [basePlatform, recorder],
  );
  const [, setRecorderTick] = useState(0);
  useEffect(() => recorder.subscribe(() => setRecorderTick((n) => n + 1)), [recorder]);
  const [store] = useState(() => {
    const s = createEditorStore(language, theme);
    if (!ruler) s.setState({ showRuler: false });
    return s;
  });
  // Engine results re-render the editor in a transition (after the page is painted).
  const state = useDeferredStore(store, DEFERRED_STATE);
  // The theme picked in File › Options (remembered) wins over the editor's own setting.
  const themeSetting = useThemePref(state.theme);
  const resolvedTheme = useResolvedTheme(themeSetting);
  const resolvedThemeRef = useRef(resolvedTheme);
  const onLanguageChangeRef = useRef(onLanguageChange);
  useEffect(() => {
    resolvedThemeRef.current = resolvedTheme;
    onLanguageChangeRef.current = onLanguageChange;
  });
  const windowsRef = useRef<WindowTools | null>(null);
  const density = useDensity();
  // Documents keep their size on screen when the system's text size changes.
  const uiTextScale = useSyncExternalStore(onTextScaleChange, textScale);
  const viewHost = useRef<HTMLDivElement>(null);
  // Command UI (CORE-UI-003 / 004): context menu, mini toolbar, shortcut dialog.
  const contextMenuAt = useRef<(e: DocContextEvent) => Promise<void>>(async () => {});
  const menuAtCaret = useRef<() => void>(() => {});
  /** When Shift+F10 opened the menu: the browser's own keyboard context menu event follows. */
  const keyMenuAt = useRef(0);
  const ribbonTabsRef = useRef<RibbonTab[]>([]);
  const [mini, setMini] = useState<{ x: number; y: number } | null>(null);
  const view = useRef<DocumentView | null>(null);
  // Split view (CORE-UI-007): the second pane's page view and which pane has the keyboard.
  const splitHost = useRef<HTMLDivElement>(null);
  const splitView = useRef<DocumentView | null>(null);
  const activePane = useRef<0 | 1>(0);
  const paneOptions = useRef<DocumentViewOptions>({});
  // Read aloud (CORE-LANG-003): the commands reach the hook through a ref.
  const readAloud = useReadAloud(platform.speech, 'paragraph');
  const readAloudRef = useRef<ReadAloud | null>(null);
  useEffect(() => {
    readAloudRef.current = readAloud;
  });
  // Translation (CORE-LANG-001): the commands reach the pane through a link.
  const translate = useTranslate(platform.translation, platform.clipboard);
  const [translateLink] = useState(() => new TranslateLink());
  useEffect(() => {
    translateLink.attach(translate);
  });
  // BlueAI (CORE-AI-001): a task pane; the commands reach it through a link.
  const ai = useBlueAi(platform.ai, platform.clipboard);
  const [aiLink] = useState(() => new AiLink());
  useEffect(() => {
    aiLink.attach(ai);
  });
  // Thesaurus (CORE-THES-001): a task pane and a context-menu submenu; the command reaches the
  // pane through a ref.
  const thesaurus = useThesaurus(platform.thesaurus);
  const thesaurusRef = useRef<Thesaurus | null>(null);
  useEffect(() => {
    thesaurusRef.current = thesaurus;
  });
  const thesMenu = useThesaurusMenu(platform.thesaurus);
  const controller = useRef<DocController | null>(null);
  const spellSchedule = useRef<SpellSchedule | null>(null);
  // Runs the `equation.dialog` command (set once the registry exists): a double click or Enter
  // on a selected equation edits it in the equation dialog.
  const equationDialog = useRef<() => void>(() => {});
  // Stop recording waits for keys typed just before it (queued in the controller).
  useEffect(
    () =>
      recorder.setSettle(() => controller.current?.query({ cmd: 'state' }) ?? Promise.resolve()),
    [recorder],
  );
  const stored = useRef<StoredDocument | null>(null);
  /** Bytes of the opened file (its digital signatures are verified on them). */
  const openedBytes = useRef<Uint8Array | null>(null);
  /** Bytes of the last save since the document was opened. */
  const savedSize = useRef<number | null>(null);
  /** The template the open document was created from (CORE-FMT-001: "Edit template"). */
  const templateFile = useRef<OpenedFile | null>(null);
  /** "Save as" file type dialog, and the type it picked (for `file.saveAsType`). */
  const [saveAsType, setSaveAsType] = useState(false);
  // Type preselected in the Save as dialog: the organization's ODF default for a new document.
  const [saveAsPreferred, setSaveAsPreferred] = useState<string | undefined>();
  // The document was last saved as OpenDocument text: Save keeps that type.
  const savedOdt = useRef(false);
  /** ASK / FILLIN questions asked while the fields update (§17.16.5.4, §17.16.5.20). */
  const [fieldAsk, setFieldAsk] = useState<{
    prompts: MergePrompt[];
    done: (answers: Record<string, string>) => void;
  } | null>(null);
  /** Ctrl+F9: the field whose code is typed in place (its box on the page). */
  const [fieldEdit, setFieldEdit] = useState<{ rect: SelRect; initial: string } | null>(null);
  /** The list / calendar / gallery of the content control at the caret is open (its key). */
  const [dropOpenFor, setDropOpenFor] = useState<string | null>(null);
  const [galleryBlocks, setGalleryBlocks] = useState<GalleryBlock[]>([]);
  /** F9 over the selection (or all fields), asking the ASK / FILLIN questions first. */
  const askAndUpdate = useRef<((selection: boolean) => Promise<unknown>) | null>(null);
  const saveAsExt = useRef<string | null>(null);
  /** PDF export with the choices of the PDF export dialog (CORE-FMT-002). */
  const exportPdfWith = useRef<((choices: PdfExport) => void) | null>(null);
  /** Signature line chosen in "sign a signature line", signed by the next "Ký số". */
  const pendingLine = useRef<LineChoice | null>(null);
  const signLineRef = useRef<((choice: LineChoice) => void) | null>(null);
  const [signSetup, setSignSetup] = useState<{
    defaults: SigningDefaults;
    remembered: RememberedSigning;
  } | null>(null);
  const [tab, setTab] = useState('home');
  // The File screen (CORE-UI-002).
  const [backstage, setBackstage] = useState(false);
  /** Mail merge: rule kind of the rule dialog, finish mode of the finish dialog. */
  const [ruleKind, setRuleKind] = useState<RuleKind>('if');
  const [finishMode, setFinishMode] = useState<FinishMode>('document');
  /** View to return to when read mode ends. */
  const beforeRead = useRef<EditorState['viewMode']>('print');
  /** View layout last sent to the engine (`mode:width`). */
  const sentLayout = useRef('print:0');
  const [searchOpen, setSearchOpen] = useState(false);
  /** Mailings › Address Block / Greeting Line dialog. */
  const [mergeBlock, setMergeBlock] = useState<MergeBlockKind | null>(null);
  /** Mailings › Match Fields dialog. */
  const [matchFieldsOpen, setMatchFieldsOpen] = useState(false);
  /** Mailings › Check for Errors dialog. */
  const [mergeCheckOpen, setMergeCheckOpen] = useState(false);
  const saveDocxForCheck = useCallback(() => basePlatform.engine.saveDocx(), [basePlatform]);
  /** Mailings › Find Recipient dialog. */
  const [findRecipientOpen, setFindRecipientOpen] = useState(false);
  /** Home › Paragraph › Sort dialog. */
  const [sortOpen, setSortOpen] = useState(false);
  /** Find › Go To dialog. */
  const [bookmarkOpen, setBookmarkOpen] = useState(false);
  /** Insert › Screenshot › Screen Clipping: the captured screen being clipped. */
  const [screenClip, setScreenClip] = useState<Uint8Array | null>(null);
  /** Table Design › Borders: the pen border presets draw with. */
  const [tablePenState, setTablePenState] = useState<TablePen>(DEFAULT_TABLE_PEN);
  const tablePen = useRef<TablePen>(DEFAULT_TABLE_PEN);
  /** Design › Document Formatting: the set last applied (for Set as Default). */
  const documentStyleSet = useRef<string | null>(null);
  // Theme colours / fonts picked on their own (Design › Colors / Fonts), for Set as Default.
  const themeParts = useRef<ThemeParts>({});
  const paintedSelection = useRef('');
  /** Table Design: the quick look last applied and its style options (this session). */
  const tableLook = useTableLook();
  // Task pane layout of BlueDoc, remembered per app (CORE-UI-006).
  const [paneLayout, setPaneLayout] = useTaskPaneLayout('doc', platform.preferences);
  const paneLayoutRef = useRef(paneLayout);
  useEffect(() => {
    paneLayoutRef.current = paneLayout;
  }, [paneLayout]);
  /**
   * The command of a pane: a pane that is open but behind another tab of its dock comes to
   * the front (as a shortcut does in the reference app); otherwise the pane opens or closes.
   */
  const togglePaneShown = useCallback(
    (panes: DocTaskPane[], id: DocTaskPane): DocTaskPane[] => {
      const layout = paneLayoutRef.current;
      const dock = taskPaneDock(layout, { id });
      if (panes.includes(id) && dock !== 'float' && layout.active[dock] !== id) {
        setPaneLayout(activateTaskPane(layout, dock, id));
        return panes;
      }
      return togglePane(panes, id);
    },
    [setPaneLayout],
  );
  // The panes left open last time come back (CORE-UI-006); contextual ones (chart format,
  // thesaurus, BlueAI, add-ins, version history of a hosted file) are not remembered.
  const navRemembered = !!state.navPane;
  useRememberOpenTaskPanes(
    paneLayout,
    setPaneLayout,
    [
      ...(navRemembered ? ['navigation'] : []),
      ...state.taskPanes.filter((p) => (REMEMBERED_DOC_PANES as readonly string[]).includes(p)),
    ],
    (ids) => {
      const panes = reopenedTaskPanes(paneLayout, REMEMBERED_DOC_PANES).filter((p) =>
        ids.includes(p),
      );
      store.setState({
        taskPanes: panes,
        ...(ids.includes('navigation') ? { navPane: 'headings' as const } : {}),
      });
    },
  );
  const loadStyles = useCallback(
    async () => (await controller.current?.query({ cmd: 'styleList' }))?.styles ?? null,
    [],
  );
  const queryCommand = useCallback(
    (c: EditCommand) => controller.current?.query(c) ?? Promise.resolve(null),
    [],
  );
  const commentFocused = useCallback(() => store.setState({ writeComment: false }), [store]);
  /** The comment thread opened from its balloon. */
  const [balloon, setBalloon] = useState<BalloonAt | null>(null);
  /** Where the last menu opened: the thread of a comment comes up there. */
  const menuPoint = useRef<{ left: number; top: number } | null>(null);
  const closeBalloon = useCallback((focus: boolean) => {
    setBalloon(null);
    if (focus) view.current?.focus();
  }, []);
  /** New Style / Organizer dialog asked of the Styles pane (DOC-STYLE-001). */
  const [stylesRequest, setStylesRequest] = useState<StylesPaneRequest | null>(null);
  // "Convert macro VBA to BlueScript" (CORE-SCRIPT-003): opens the converter of the script pane.
  const [vbaRequest, setVbaRequest] = useState(0);
  const vbaRequestHandled = useCallback(() => setVbaRequest(0), []);
  // Read-only macro viewer (CORE-VBA-002): a module goes to the script pane as a draft.
  const macroViewer = useMacroViewer(
    useCallback(() => {
      const s = store.getState();
      if (!s.taskPanes.includes('script')) {
        store.setState({ taskPanes: togglePane(s.taskPanes, 'script') });
      }
    }, [store]),
  );
  const showMacros = macroViewer.show;
  const loadMacros = useCallback(
    () => platform.engine.command({ cmd: 'vbaProject' }) as unknown as Promise<VbaProjectInfo>,
    [platform],
  );
  /** The File screen opens on its Print page (Ctrl+P). */
  const [printOpen, setPrintOpen] = useState(false);
  // Alt+Q only: Ctrl+Q removes paragraph formatting, as in word processors.
  useCommandSearchShortcut(() => setSearchOpen(true), { ctrl: false });
  const [recent, setRecent] = useState<RecentFile[]>([]);
  // Documents Compare offers without browsing, read anew for each opening of the dialog.
  const [comparable, setComparable] = useState<RecentFile[]>([]);
  const comparing = state.dialog === 'compareDocuments' || state.dialog === 'combineDocuments';
  useEffect(() => {
    if (!comparing || !platform.files.openPath) return;
    void platform.shell
      .recentFiles()
      .then((all) =>
        setComparable(all.filter((r) => /\.(docx|odt|doc)$/i.test(r.path)).slice(0, 15)),
      );
  }, [comparing, platform]);
  const workspace = useRef<HTMLElement>(null);
  const [pageBox, setPageBox] = useState<PageBox | null>(null);
  /** The caret's table on its page (rulers, handles). */
  const [tableAtCaret, setTableAtCaret] = useState<TableFrame | null>(null);
  /** Clipboard contents read for Paste Special. */
  const [pasteClip, setPasteClip] = useState<PasteClip | null>(null);
  /** Clipboard history panel (Home › Clipboard launcher). */
  const [clipPanel, setClipPanel] = useState(false);
  const [equationTemplates, setEquationTemplates] = useState<EquationTemplate[]>([]);
  /** SmartArt dialog (CORE-SMART-005): insert from the layout library or edit the selected one. */
  const [smartArtDialog, setSmartArtDialog] = useState<{
    mode: 'insert' | 'edit';
    initial: SmartArtDraft;
  } | null>(null);
  /** The SmartArt Design tools of the diagram at the selection (CORE-SMART-004), for commands. */
  const smartApiRef = useRef<SmartArtToolsApi | null>(null);
  /** Chart dialog (CORE-CHART-007): insert a chart or edit the selected one's data. */
  const [chartDialog, setChartDialog] = useState<{
    mode: ChartDialogMode;
    initial: ChartDraft;
  } | null>(null);
  const [chartTemplateOpen, setChartTemplateOpen] = useState(false);
  /** The Format chart pane (CORE-CHART-005). */
  const [chartFormatOpen, setChartFormatOpen] = useState(false);
  const [shapeFormatOpen, setShapeFormatOpen] = useState(false);
  /** What the open context menu can paste. */
  const [pasteOffer, setPasteOffer] = useState<DocPasteRecord | null>(null);
  // A chart just selected: read its type and wrapping for the Chart Design tab's checked state.
  const chartSelected =
    !!state.edit?.format.chart &&
    state.edit.chart === undefined &&
    state.edit.selection.anchor.o !== state.edit.selection.focus.o;
  useEffect(() => {
    if (chartSelected) void controller.current?.run({ cmd: 'chartInfo' });
  }, [chartSelected]);
  const dialogOpen = state.dialog;
  useEffect(() => {
    if (dialogOpen !== 'equation' || equationTemplates.length > 0) return;
    void controller.current
      ?.run({ cmd: 'equationTemplates' })
      .then((r) => r?.templates && setEquationTemplates(r.templates));
  }, [dialogOpen, equationTemplates.length]);
  const boxFrame = useRef(0);
  // Page box of the caret's page in workspace coordinates (rulers follow it).
  const measure = useCallback(() => {
    cancelAnimationFrame(boxFrame.current);
    boxFrame.current = requestAnimationFrame(() => {
      const s = store.getState();
      const page = s.edit?.caret?.page ?? s.edit?.rects[0]?.page ?? s.page;
      const v = (activePane.current === 1 && splitView.current) || view.current;
      const n = v && workspace.current ? pageBoxIn(workspace.current, v, page) : null;
      setPageBox((old) => (JSON.stringify(old) === JSON.stringify(n) ? old : n));
    });
  }, [store]);

  const fail = useCallback(
    (key: string, e: unknown) =>
      store.setState({
        status: {
          kind: 'error',
          key,
          message: engineErrorText(t, e) ?? (e instanceof Error ? e.message : String(e)),
        },
      }),
    [store, t],
  );

  const [slots] = useState(() => new AutosaveSlots(platform.offline));
  /** The copy to open once the changes of the open document are settled (desktop). */
  const [restoring, setRestoring] = useState<RecoveryCopy | null>(null);
  const restoreRef = useRef<(copy: RecoveryCopy) => Promise<void>>(async () => {});
  /** Offer the AutoRecover copies no window works on. */
  const offerCopies = useCallback(async () => {
    try {
      store.setState({ recovery: await slots.leftovers() });
    } catch {
      // The cache cannot be read: nothing to offer.
    }
  }, [slots, store]);
  // A copy opened in another window is no longer offered here.
  const onFocusCopies = useCallback(() => {
    if (store.getState().recovery.length > 0) void offerCopies();
  }, [store, offerCopies]);

  /** The name typed in the file dialog; the engine keeps the one it opened with. */
  const savedName = useRef<{ engine: string; shown: string } | null>(null);
  const engineName = useRef('');
  const shownInfo = useCallback((info: DocInfo): DocInfo => {
    engineName.current = info.name;
    const n = savedName.current;
    return n && n.engine === info.name ? { ...info, name: n.shown } : info;
  }, []);
  const showSavedName = useCallback(
    (name: string) => {
      store.setState({ untitled: false });
      const doc = store.getState().doc;
      if (!doc || doc.name === name) return;
      savedName.current = { engine: engineName.current, shown: name };
      store.setState({ doc: { ...doc, name } });
      platform.window.setTitle(`${name} — ${t('app.doc')}`);
    },
    [platform, store, t],
  );

  /** Counts the documents shown in this window. */
  const [documentSeq, setDocumentSeq] = useState(0);
  /** Show a freshly loaded document and fetch its editing state. */
  const loaded = useCallback(
    async (info: Awaited<ReturnType<Platform['engine']['open']>>) => {
      savedName.current = null;
      engineName.current = info.name;
      setDocumentSeq((n) => n + 1);
      // A document left without saving: its copy stays and is offered.
      if (slots.next()) void offerCopies();
      store.setState({
        doc: info,
        untitled: false,
        page: 0,
        status: { kind: 'idle' },
        edit: null,
        panel: null,
        signatures: null,
        signedNotice: false,
        recovered: false,
        macroWarning: !!info.macros,
        legacyNotice: info.legacyConverted ?? 0,
        lostNotice: info.lost ?? [],
        security: null,
        protectUi: null,
      });
      view.current?.setDocument(info);
      splitView.current?.setDocument(info);
      spellSchedule.current?.reset();
      store.setState({ proofErrors: null });
      // Focus at once: typing may start while the set-up commands below are still running.
      view.current?.focus();
      platform.window.setTitle(`${info.name} — ${t('app.doc')}`);
      // One engine call (CORE-MISC-003): new revisions and comments are attributed to the
      // signed-in user (fallback "BlueOffice"); editable regions (CORE-SEC-001) match the
      // user's name / e-mail; AutoCorrect as you type uses the user's kept options, else
      // the engine defaults; then the editing state and, the first time, the font list.
      const r = await controller.current?.run(
        openSetupCommand(
          platform.auth.user?.name ?? '',
          identityNames(platform.auth.user),
          loadAutoCorrect(),
          store.getState().fonts.length === 0,
        ),
      );
      // A final or read-only file asks how to open it.
      if (r?.security && openProtection(r.security) !== 'none' && !r.security.markedFinal)
        store.setState({ protectUi: 'prompt' });
      if (r?.fonts) store.setState({ fonts: r.fonts });
      onDocumentOpened?.(info.name, info.pageCount);
    },
    [platform, store, t, onDocumentOpened, slots, offerCopies],
  );

  /** Show `file` in this window; the changes of the open document are already settled. True when it is open. */
  const openHere = useCallback(
    async (
      file: OpenedFile,
      doc?: StoredDocument,
      password?: string,
      editTemplate = false,
    ): Promise<boolean> => {
      store.setState({ status: { kind: 'busy', key: 'status.loading' } });
      try {
        const { info, plan } = await slots.during(async () => {
          const opened = await platform.engine.open(file.bytes, file.name, password);
          // CORE-FMT-001: a template (.dotx / .dotm) starts a new, untitled document of the
          // matching type, unless the user asked to edit the template itself.
          const how = planOpen(opened.variant, opened.name, editTemplate);
          return {
            plan: how,
            info: how.saveAs
              ? (await platform.engine.command({ cmd: 'saveFormat', ext: how.saveAs })).info
              : opened,
          };
        });
        templateFile.current = plan.variant?.template ? file : null;
        // A file given by the system (double click, recent files) is saved in its place too.
        stored.current = plan.fromTemplate ? null : (doc ?? platform.storage.adopt?.(file) ?? null);
        savedOdt.current = false;
        openedBytes.current = file.bytes;
        savedSize.current = null;
        // Another document: its blocks (keys `doc:N`) are not the previous one's.
        clearBlockPreviews();
        await loaded(info);
        if (plan.fromTemplate) {
          store.setState({
            status: { kind: 'info', key: 'fileVariants.fromTemplate', params: { name: file.name } },
          });
        }
        // A signed file: show the verification status (ADR-0007), or only that it is signed
        // where signatures cannot be verified.
        const signed = looksSigned(file.bytes) && !plan.fromTemplate;
        store.setState({ signedNotice: signed });
        if (platform.signing && signed) {
          void platform.signing
            .verify(file.bytes)
            .then((report) => {
              store.setState({ signatures: report });
              // Signature lines show whether their signature verifies (CORE-SIGLINE-001).
              const status = statusCommand(report);
              if (status) void controller.current?.run(status);
            })
            .catch(() => {});
        }
        if (file.path)
          await platform.shell.addRecentFile({
            name: file.name,
            path: file.path,
            openedAt: Date.now(),
          });
        return true;
      } catch (e) {
        // Encrypted file ([MS-OFFCRYPTO]): ask for the password and retry.
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes(PASSWORD_REQUIRED) || msg.includes(WRONG_PASSWORD)) {
          store.setState({
            status: { kind: 'idle' },
            passwordPrompt: { file, doc: doc ?? null, wrong: msg.includes(WRONG_PASSWORD) },
          });
          return false;
        }
        fail('errors.open', e);
        return false;
      }
    },
    [platform, store, fail, loaded, slots],
  );

  /** A recovery copy with the text typed since the last autosave. */
  const keepChanges = useCallback(async () => {
    const s = store.getState();
    if (!s.doc) return;
    await controller.current?.idle();
    if (!store.getState().edit?.modified) return;
    await slots.write(s.doc.name, await slots.take(() => platform.engine.saveDocx()));
  }, [platform, store, slots]);

  // Asks about unsaved changes before another document takes the place of this one.
  const mayLeave = useRef<() => Promise<boolean>>(() => Promise.resolve(true));
  const openFile = useCallback(
    async (...args: Parameters<typeof openHere>) =>
      (await mayLeave.current()) && (await openHere(...args)),
    [openHere],
  );

  const newDocument = useCallback(async () => {
    try {
      await platform.engine.init();
      if (!(await mayLeave.current())) return;
      stored.current = null;
      openedBytes.current = null;
      savedSize.current = null;
      templateFile.current = null;
      savedOdt.current = false;
      const info = await slots.during(() => platform.engine.newDocument(t('app.newDocName')));
      await loaded(info);
      store.setState({ untitled: true });
      platform.window.setTitle(`${plainName(info.name)} — ${t('app.doc')}`);
      // Design › Set as Default: the chosen theme and style set, the document still unmodified.
      const defaults = loadDesignDefaults();
      if (defaults) {
        const c = controller.current;
        if (defaults.theme) await c?.run({ cmd: 'applyTheme', id: defaults.theme });
        if (defaults.colors || defaults.major) {
          await c?.run({
            cmd: 'applyThemeParts',
            ...(defaults.colors ? { colors: defaults.colors } : {}),
            ...(defaults.major ? { major: defaults.major, minor: defaults.minor } : {}),
          });
        }
        themeParts.current = {
          ...(defaults.colors ? { colors: defaults.colors } : {}),
          ...(defaults.major ? { major: defaults.major, minor: defaults.minor } : {}),
        };
        if (defaults.styleSet) await c?.run({ cmd: 'applyStyleSet', id: defaults.styleSet });
        if (defaults.documentStyleSet) {
          await c?.run({ cmd: 'applyDocumentStyleSet', id: defaults.documentStyleSet });
        }
        documentStyleSet.current = defaults.documentStyleSet ?? null;
        await platform.engine.markSaved();
        await c?.run({ cmd: 'state' });
      }
      // Page Setup › Set As Default.
      const setup = loadPageDefaults();
      if (setup) {
        await controller.current?.run({ cmd: 'setPageSetup', setup, scope: 'document' });
        await platform.engine.markSaved();
        await controller.current?.run({ cmd: 'state' });
      }
      // Equation Options › Set As Default.
      const math = loadMathDefaults();
      if (math) {
        await controller.current?.run({ cmd: 'setMathOptions', ...math });
        await platform.engine.markSaved();
        await controller.current?.run({ cmd: 'state' });
      }
    } catch (e) {
      fail('errors.open', e);
    }
  }, [platform, store, t, fail, loaded, slots]);

  // Keep the latest openFile without re-creating the view.
  const openFileRef = useRef(openFile);
  useEffect(() => {
    openFileRef.current = openFile;
  }, [openFile]);

  /** Embedded / linked workbooks (CORE-EMBED-001), behind the `object.*` commands. */
  const [objectHub] = useState(() => new ObjectActionsHub());
  /** AutoText entry suggested while its name is typed (DOC-BB-001). */
  const autoText = useAutoTextTip(() => controller.current);
  const autoTextInput = autoText.onInput;
  const acceptAutoText = autoText.accept;
  const dropAutoText = autoText.dismiss;
  // Typing: the Insert key switches overtype mode, in which text replaces what follows.
  const handleInput = useCallback(
    (e: ImeEvent) => {
      const c = controller.current;
      if (!c) return;
      if (autoTextInput(e)) return;
      if (e.type === 'key' && e.key === 'Insert' && !e.ctrl && !e.shift && !e.alt) {
        store.setState({ overtype: !store.getState().overtype });
        return;
      }
      if (e.type === 'insert' && store.getState().overtype) {
        void c.atomic((steps) =>
          overtypeInsert(steps.run, e.text, c.selection ?? store.getState().edit?.selection),
        );
        return;
      }
      c.input(e);
    },
    [store, autoTextInput],
  );
  /** The pane that has the keyboard: page number and zoom in the status bar are its. */
  const activatePane = useCallback(
    (pane: 0 | 1) => {
      if (activePane.current === pane) return;
      activePane.current = pane;
      const v = pane === 1 ? splitView.current : view.current;
      if (v) store.setState({ zoom: v.zoom });
      measure();
    },
    [store, measure],
  );
  const activeView = useCallback(
    () => (activePane.current === 1 && splitView.current) || view.current,
    [],
  );
  /** The panes that show the document (the Draw tab lays its pages over them). */
  const drawViews = useCallback(
    () => [view.current, splitView.current].filter((v): v is DocumentView => !!v),
    [],
  );
  // Engine + view lifecycle.
  useEffect(() => {
    if (app !== 'doc' || !viewHost.current) return;
    // The press that picks an object: its drag and release do nothing else.
    let pickGesture = false;
    const pickObjectAt = async (at: { page: number; x: number; y: number }) => {
      const objects = (await controller.current?.query({ cmd: 'docObjects' }))?.objects ?? [];
      const hit = objectAt(objects, at);
      const current = currentObject(objects, controller.current?.currentObject);
      if (!hit || !current?.floating) return false;
      const picked = togglePick(store.getState().pickedObjects, hit, current);
      store.setState({ pickedObjects: picked.length > 1 ? picked : [] });
      // The selection stays on the first of them.
      const next = picked[0];
      if (next && !picked.some((o) => o.selected))
        await controller.current?.run({ cmd: 'selectDrawing', selection: next.selection });
      return true;
    };
    const viewOptions: DocumentViewOptions = {
      onPageChange: (page) => {
        if (activePane.current === 0) store.setState({ page });
      },
      onZoomChange: (zoom) => {
        if (activePane.current === 0) store.setState({ zoom });
      },
      onInput: handleInput,
      onPointer: (e) => {
        if (e.type === 'down') {
          pickGesture = false;
          dropAutoText();
        }
        if (pickGesture) return;
        // Ctrl / Shift + click on another floating object: both are picked (Arrange › Group).
        if (
          e.type === 'down' &&
          e.count === 1 &&
          (e.ctrl || e.shift) &&
          controller.current?.currentObject
        ) {
          pickGesture = true;
          setMini(null);
          void pickObjectAt(e).then((hit) => {
            if (hit) return;
            controller.current?.pointer(e);
            controller.current?.pointer({ ...e, type: 'up' });
          });
          return;
        }
        controller.current?.pointer(e);
        if (e.type === 'down') setMini(null);
        // Mouse-up after selecting text: the mini toolbar near the pointer.
        if (e.type === 'up' && e.clientX !== undefined && store.getState().painter === 'off') {
          const at = { x: e.clientX, y: e.clientY ?? 0 };
          void controller.current?.query({ cmd: 'state' }).then(() => {
            const edit = store.getState().edit;
            // A selected shape has no text to format.
            if (edit?.drawing && !inTextBox(edit.story)) return;
            const sel = edit?.selection;
            if (sel && (sel.anchor.p !== sel.focus.p || sel.anchor.o !== sel.focus.o)) setMini(at);
          });
        }
        // Double-click an embedded workbook: its editing grid (CORE-EMBED-001).
        if (e.type === 'down' && e.count === 2) void objectHub.activate();
        // Format Painter: the formatting goes to what was clicked or selected.
        const painter = store.getState().painter;
        if (e.type === 'up' && painter !== 'off') {
          void controller.current?.run({ cmd: 'applyFormat' }).then(() => {
            if (painter === 'once') {
              store.setState({ painter: 'off' });
              void controller.current?.run({ cmd: 'cancelFormat' });
            }
          });
        }
      },
      onViewport: () => measure(),
      // A balloon in the markup area: go to its comment or change.
      onMarkupSelect: (m) => {
        if (m.kind === 'comment') {
          void controller.current?.run({ cmd: 'selectComment', id: m.id });
          if (m.at) setBalloon({ id: m.id, ...m.at });
          return;
        }
        const r = store.getState().review?.revisions.find((x) => x.id === m.id);
        if (r) void goToRevision(r, m.page ?? 0, (c) => controller.current?.run(c));
      },
      markupLabel: (kind, id) =>
        balloonLabel(
          (k, o) => i18nInstance.t(k, o),
          kind,
          kind === 'format'
            ? store.getState().review?.revisions.find((x) => x.id === id)
            : undefined,
        ),
      // Right click: the context menu of what is under the pointer (spelling first).
      onContextMenu: (e) => void contextMenuAt.current(e),
      inputLabel: i18nInstance.t('a11y.documentInput'),
      pageLabel: (n) => i18nInstance.t('a11y.page', { n }),
      mirrorLabels: {
        region: (from, to) =>
          from === to
            ? i18nInstance.t('a11y.mirrorPage', { n: from })
            : i18nInstance.t('a11y.mirrorPages', { from, to }),
        picture: (alt) =>
          alt ? i18nInstance.t('a11y.picture', { alt }) : i18nInstance.t('a11y.pictureNoAlt'),
        equation: () => i18nInstance.t('a11y.equation'),
        object: () => i18nInstance.t('a11y.object'),
        deleted: (text) => i18nInstance.t('a11y.deleted', { text }),
        blank: () => i18nInstance.t('a11y.blank'),
      },
    };
    paneOptions.current = viewOptions;
    const v = new DocumentView(viewHost.current, platform.engine, {
      ...viewOptions,
      fitNarrow: true,
      onPointer: (e) => {
        if (e.type === 'down') activatePane(0);
        viewOptions.onPointer?.(e);
      },
    });
    view.current = v;
    // Both panes of a split show every change; the caret scrolls into view in the active one.
    const panes: EditView = {
      refresh: (info, dirty) => {
        v.refresh(info, dirty);
        splitView.current?.refresh(info, dirty);
      },
      setSelection: (caret, rects, scroll = true) => {
        const second = splitView.current;
        const lower = !!second && activePane.current === 1;
        v.setSelection(caret, rects, lower ? false : scroll);
        second?.setSelection(caret, rects, lower ? scroll : false);
      },
      setMathMarks: (m) => {
        v.setMathMarks(m ?? null);
        splitView.current?.setMathMarks(m ?? null);
      },
      scrollToStart: () => activeView()?.scrollToStart(),
      screenStep: (down) => activeView()?.screenStep(down) ?? null,
      scrollToY: (top) => activeView()?.scrollToY(top),
      setObjectHandles: (frame, sizes, turn, guides) => {
        v.setObjectHandles(frame, sizes, turn, guides);
        splitView.current?.setObjectHandles(frame, sizes, turn, guides);
      },
      setAccessibleSelection: (focus, edited) => v.setAccessibleCaret(focus, edited),
    };
    // Spelling marks follow edits (the engine caches unchanged paragraphs).
    const spelling = new SpellSchedule(
      async (pages) => {
        const s = store.getState();
        if (!s.spellingOn && !s.grammarOn) return null;
        const r = await controller.current?.query({ cmd: 'spelling', pages });
        return r?.spelling ? { marks: r.spelling, held: !!r.spellingHeld } : null;
      },
      (marks) => {
        v.setSpelling(marks);
        store.setState({ proofErrors: marks.length });
      },
    );
    spellSchedule.current = spelling;
    controller.current = new DocController(
      platform.engine,
      panes,
      platform.clipboard,
      (r) => {
        measure();
        const at = r.caret?.page ?? 0;
        if (r.spelling) spelling.set(r.spelling);
        else if (r.dirty.length) spelling.edited(at, r.info.pageCount);
        else spelling.moved(at);
        // Find "highlight all": new boxes with a find, stale ones dropped after an edit.
        if (r.highlights) v.setFindHighlights(r.highlights);
        else if (r.dirty.length) v.setFindHighlights([]);
        // Protection state; highlighted editable regions follow the text.
        if (r.security) v.setRegionHighlights(r.security.regionRects ?? []);
        // The frame of the content control around the caret (with its title tab).
        // A contents table has its Update Table there, as in word processors.
        const contents = isContents(r.control);
        v.setControlFrame(
          r.control?.frame ?? [],
          r.control?.title ?? (contents ? i18nInstance.t('docRibbon.groups.toc') : null),
          {
            appearance: r.control?.appearance ?? null,
            color: r.control?.color ?? null,
            action: contents
              ? {
                  label: i18nInstance.t('docRibbon.updateTable'),
                  run: () => void askUpdateToc(controller.current, store),
                }
              : null,
          },
        );
        store.setState({
          edit: r,
          doc: shownInfo(r.info),
          ...(r.outline ? { outline: r.outline } : {}),
          ...(r.dirty.length ? { layoutVersion: store.getState().layoutVersion + 1 } : {}),
          ...(r.review ? { review: r.review } : {}),
          ...(r.merge ? { merge: r.merge } : {}),
          ...(r.security ? { security: r.security } : {}),
        });
        if (store.getState().pickedObjects.length > 0)
          void controller.current?.query({ cmd: 'docObjects' }).then((q) => {
            if (q?.objects)
              store.setState({
                pickedObjects: keepPicks(store.getState().pickedObjects, q.objects),
              });
          });
        // The user's building blocks file changed: keep it through the platform.
        if (r.blocks?.store)
          void platform.offline.put(BLOCK_STORE_KEY, fromBase64(r.blocks.store)).catch(() => {});
        if (r.error === MATH_UNSUPPORTED)
          store.setState({ status: { kind: 'info', key: 'equation.inPlaceUnsupported' } });
        else if (isProtectionRefusal(r.error))
          store.setState({ status: { kind: 'info', key: refusalKey(r.error) } });
        else if (r.error?.startsWith('textLink'))
          store.setState({ status: { kind: 'info', key: `textLink.${r.error}` } });
        else if (blockErrorKey(r.error))
          store.setState({ status: { kind: 'info', key: blockErrorKey(r.error) ?? '' } });
        else if (r.error)
          fail(formErrorKey(r.error) ?? reviewErrorKey(r.error) ?? 'errors.edit', r.error);
      },
      (e) => fail('errors.edit', e),
    );
    controller.current.onEquationDialog = () => equationDialog.current();
    controller.current.onDeleteCells = () => store.setState({ dialog: 'deleteCells' });
    controller.current.picked = () => store.getState().pickedObjects;
    controller.current.snap = (page, box, others) => {
      const s = store.getState();
      const size = s.doc?.pages[page] ?? { width: Infinity, height: Infinity };
      const section = s.edit?.format.section;
      return snapBox(box, SNAP_PX / (view.current?.pxPerPoint ?? 1), {
        page: areaOf('page', size, section),
        margin: areaOf('margin', size, section),
        settings: s.drawGrid,
        gridShown: s.gridlines,
        others,
      });
    };
    // Select Objects: what the frame holds, or the object that was clicked.
    controller.current.onSelectArea = (area, add) =>
      void (async () => {
        const c = controller.current;
        const objects = (await c?.query({ cmd: 'docObjects' }))?.objects ?? [];
        const hit = area.w < 4 && area.h < 4 ? objectAt(objects, area) : undefined;
        const found = hit ? [hit] : objectsIn(objects, area);
        const before = store.getState().pickedObjects;
        const had = before.length > 0 ? before : objects.filter((o) => o.selected && o.floating);
        const keys = new Set(had.map(objectKey));
        const picks = !add
          ? found
          : hit
            ? togglePick(before, hit, had[0])
            : [...had, ...found.filter((o) => !keys.has(objectKey(o)))];
        store.setState({ pickedObjects: [] });
        const first = picks[0];
        if (first) {
          await c?.run({ cmd: 'selectDrawing', selection: first.selection });
          if (picks.length > 1) store.setState({ pickedObjects: picks });
          return;
        }
        // Nothing there: the objects are let go.
        const at = store.getState().edit?.selection.focus;
        if (had.length > 0 && at)
          await c?.run({ cmd: 'setSelection', selection: { anchor: at, focus: at } });
      })();
    controller.current.onObjectDrawn = () =>
      store.setState({ drawnShapes: store.getState().drawnShapes + 1 });
    // Ctrl+click on a hyperlink opens it (links inside the document are left to the caret).
    controller.current.onExtending = (extending) => store.setState({ extending });
    controller.current.onFollowLink = (target) => {
      if (!target.startsWith('#')) void platform.shell.openExternal?.(target).catch(() => {});
    };
    platform.engine.init().then(
      () => {
        store.setState({ engineReady: true });
        // Nothing is open yet, so there is nothing to draw again.
        void platform.engine
          .command({ cmd: 'setUiLanguage', language: store.getState().language })
          .catch(() => undefined);
        // User dictionary kept by this browser / app (a convenience: words re-added each start).
        for (const word of loadUserWords())
          void controller.current?.run({ cmd: 'spellAddWord', word });
        // Words ignored everywhere and the proofing options, kept the same way.
        for (const word of loadIgnoredWords())
          void controller.current?.run({ cmd: 'spellIgnore', word });
        const proof = loadProofOptions();
        if (proof) void controller.current?.run({ cmd: 'proofOptions', ...proof });
        // The user's building blocks (a .dotx kept by the platform) for the galleries and F3.
        void platform.offline
          .get(BLOCK_STORE_KEY)
          .then((bytes) =>
            bytes?.length
              ? platform.engine.command({ cmd: 'loadBlockStore', file: toBase64(bytes) })
              : null,
          )
          // No document is open yet: the engine keeps the store and answers with an error.
          .catch(() => {});
      },
      (e: unknown) => fail('errors.engine', e),
    );
    window.addEventListener('resize', measure);
    const unOpen = platform.shell.onOpenRequest((f) => void openFileRef.current(f));
    // Live collaboration: collaborators' edits and carets.
    const unExternal = platform.engine.onExternalChange?.((r) => controller.current?.external(r));
    const unPeers = platform.engine.onPeers?.((peers) => store.setState({ peers }));
    void platform.shell.recentFiles().then(setRecent);
    // Crash recovery: copies left behind by earlier sessions; a window opened for one of them
    // shows it at once.
    const releaseSlot = slots.hold();
    const wanted = new URLSearchParams(window.location.search).get(RECOVER_PARAM);
    void (async () => {
      await offerCopies();
      const copy = store.getState().recovery.find((c) => c.id === wanted);
      if (!copy) return;
      await platform.engine.init();
      await restoreRef.current(copy);
    })().catch(() => {});
    window.addEventListener('focus', onFocusCopies);
    return () => {
      spelling.stop();
      releaseSlot();
      window.removeEventListener('focus', onFocusCopies);
      window.removeEventListener('resize', measure);
      unOpen();
      unExternal?.();
      unPeers?.();
      v.dispose();
      view.current = null;
      controller.current = null;
    };
  }, [
    app,
    dropAutoText,
    platform,
    store,
    fail,
    measure,
    i18nInstance,
    objectHub,
    handleInput,
    activatePane,
    activeView,
    slots,
    offerCopies,
    onFocusCopies,
    shownInfo,
  ]);

  const startedBlank = useRef(false);
  useEffect(() => {
    if (!startBlank || startedBlank.current) return;
    startedBlank.current = true;
    void newDocument();
  }, [startBlank, newDocument]);

  // The objects picked together are framed on the page.
  const picks = state.pickedObjects;
  useEffect(() => {
    const frames = picks.length > 1 ? picks.flatMap((o) => o.frame ?? []) : [];
    view.current?.setObjectFrames(frames);
    splitView.current?.setObjectFrames(frames);
  }, [picks]);

  // The open header or footer: its area, its name and the faded document text.
  const story = state.edit?.story;
  const storySection = state.edit?.format.section;
  useEffect(() => {
    const kind = story?.kind;
    const s = storySection;
    let frame: StoryFrame | null = null;
    if (story && s && (kind === 'header' || kind === 'footer')) {
      const plain = story.evenAndOdd ? 'odd' : 'default';
      const variant = story.variant === 'default' ? plain : story.variant;
      const name = t(`hf.tag.${kind}.${variant}`);
      frame = {
        page: story.page,
        edge: kind === 'header' ? 'top' : 'bottom',
        // One taller than the margin pushes the text away.
        top: story.areas?.[0] ?? s.marginTop / 20,
        bottom: story.areas?.[1] ?? s.marginBottom / 20,
        label: s.count > 1 ? `${name} ${t('hf.tag.section', { n: story.section + 1 })}` : name,
        showText: state.storyText,
        objects: story.objects,
      };
    }
    view.current?.setStoryFrame(frame);
    splitView.current?.setStoryFrame(frame);
  }, [story, storySection, state.storyText, t]);

  // An automatic row shows the height it has on the page (Table Layout › Height).
  const table = state.edit?.format.table;
  const autoRow = table && !table.rowHeight ? table.row : -1;
  useEffect(() => {
    if (autoRow < 0) return;
    let live = true;
    const wait = setTimeout(() => {
      void controller.current?.query({ cmd: 'tableRowHeight' }).then((r) => {
        if (live && r?.count) store.setState({ autoRowHeight: r.count });
      });
    }, 150);
    return () => {
      live = false;
      clearTimeout(wait);
    };
  }, [autoRow, state.layoutVersion, store]);

  // Split view (CORE-UI-007): a second page view of the same document, below the first,
  // with its own scroll position and zoom. Edits made in either pane show in both.
  const splitOn = state.split !== null && !!state.doc;
  useEffect(() => {
    const host = splitHost.current;
    const main = view.current;
    const info = store.getState().doc;
    if (!splitOn || !host || !main || !info) return;
    const base = { ...paneOptions.current };
    const second = new DocumentView(host, platform.engine, {
      ...base,
      onPageChange: (page) => {
        if (activePane.current === 1) store.setState({ page });
      },
      onZoomChange: (zoom) => {
        if (activePane.current === 1) store.setState({ zoom });
      },
      onPointer: (e) => {
        if (e.type === 'down') activatePane(1);
        base.onPointer?.(e);
      },
    });
    second.scroller.dataset.testid = 'split-scroller';
    second.setDocument(info);
    second.setPageMode(main.pageMode);
    second.setZoom(main.zoom);
    const edit = store.getState().edit;
    if (edit) second.setSelection(edit.caret, edit.rects, false);
    splitView.current = second;
    // The new pane starts at the place the first one shows.
    const frame = requestAnimationFrame(() => {
      second.scroller.scrollTop = main.scroller.scrollTop;
    });
    return () => {
      cancelAnimationFrame(frame);
      splitView.current = null;
      second.dispose();
      activatePane(0);
      store.setState({ zoom: main.zoom });
    };
  }, [splitOn, platform, store, activatePane]);
  // View › Gridlines: from the margins of the caret's section, or from a point of the page.
  const gridSection = state.edit?.format.section;
  const [gridTop, gridRight, gridBottom, gridLeft] = gridSection
    ? [
        gridSection.marginTop,
        gridSection.marginRight,
        gridSection.marginBottom,
        gridSection.marginLeft,
      ].map((v) => v / 20)
    : [72, 72, 72, 72];
  useEffect(() => {
    const g = state.drawGrid;
    for (const v of drawViews())
      v.setGridlines(state.gridlines, {
        dx: g.dx * Math.max(1, g.everyX),
        dy: g.dy * Math.max(1, g.everyY),
        inset: g.fromMargins ? [gridTop!, gridRight!, gridBottom!, gridLeft!] : [g.y, 0, 0, g.x],
      });
  }, [
    drawViews,
    splitOn,
    state.gridlines,
    state.drawGrid,
    gridTop,
    gridRight,
    gridBottom,
    gridLeft,
  ]);
  // The panes changed size without a window resize: lay the pages out again.
  useEffect(() => {
    window.dispatchEvent(new Event('resize'));
  }, [state.split]);
  // Dictation (CORE-LANG-002): at the caret through the controller; interim text drawn by the view.
  const dictationTarget = useCallback(
    () =>
      controller.current
        ? docDictationTarget(
            platform.engine,
            (c) => controller.current?.run(c) ?? Promise.resolve(null),
            () => view.current,
          )
        : null,
    [platform.engine],
  );
  const dictation = useDictation(platform.dictation, dictationTarget);
  const dictationRef = useRef<Dictation | null>(null);
  useEffect(() => {
    dictationRef.current = dictation;
  });

  // Rulers follow the caret's page and the panels' layout.
  useEffect(() => measure(), [measure, state.showRuler, state.doc, state.panel]);

  // View layout (print / web / draft) in the engine and the page view (DOC-VIEW-001).
  const hasDocument = !!state.doc;
  useEffect(() => {
    const v = view.current;
    if (!v || !hasDocument || !state.engineReady) return;
    const mode: ViewLayoutMode =
      state.viewMode === 'web' ? 'web' : state.viewMode === 'draft' ? 'draft' : 'print';
    v.setPageMode(mode);
    splitView.current?.setPageMode(mode);
    // Read mode lays its own columns out.
    if (state.viewMode === 'read') return;
    const send = () => {
      const width = mode === 'web' ? Math.floor(v.contentWidthPt()) : 0;
      const key = `${mode}:${width}`;
      if (key === sentLayout.current) return;
      sentLayout.current = key;
      void controller.current?.run(
        mode === 'web' ? { cmd: 'setViewLayout', mode, width } : { cmd: 'setViewLayout', mode },
      );
    };
    send();
    if (mode !== 'web') return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onResize = () => {
      clearTimeout(timer);
      timer = setTimeout(send, 150);
    };
    window.addEventListener('resize', onResize);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('resize', onResize);
    };
  }, [
    state.viewMode,
    state.zoom,
    uiTextScale,
    state.navPane,
    state.reviewingPane,
    state.focusMode,
    hasDocument,
    state.engineReady,
  ]);

  // The outline follows the document while the outline view or the heading tree shows it.
  const needOutline = state.viewMode === 'outline' || state.navPane === 'headings';
  useEffect(() => {
    if (!needOutline || !hasDocument) return;
    const timer = setTimeout(() => {
      void controller.current
        ?.query({ cmd: 'outline' })
        .then((r) => r?.outline && store.setState({ outline: r.outline }));
    }, 120);
    return () => clearTimeout(timer);
  }, [needOutline, hasDocument, state.layoutVersion, store]);

  /** Draw a page into a canvas (page thumbnails, read mode). */
  const renderThumb = useCallback(
    (i: number, c: HTMLCanvasElement, w: number) =>
      view.current?.renderThumbnail(i, c, w) ?? Promise.resolve(),
    [],
  );

  /** PDF of the printed pages (the web and draft views lay out other pages for the screen). */
  const printLayoutPdf = useCallback(
    async (choices?: PdfExport): Promise<Uint8Array> => {
      // A print or PDF export refreshes SEQ, REF, PAGEREF, DATE … first (not tables of
      // contents), as the reference word processor does.
      await controller.current?.run({ cmd: 'updateFields', print: true });
      // PDF/A, tagged PDF and bookmarks (CORE-FMT-002) go through the export bridge.
      const pdf = () => {
        const e = platform.engine;
        if (!choices) return e.exportPdf();
        if (!e.exportSlides) throw new Error('exportSlides');
        return e.exportSlides(choices);
      };
      const mode = store.getState().viewMode;
      if (mode !== 'web' && mode !== 'draft') return pdf();
      await controller.current?.run({ cmd: 'setViewLayout', mode: 'print' });
      try {
        return await pdf();
      } finally {
        const width = Math.floor(view.current?.contentWidthPt() ?? 0);
        sentLayout.current = `${mode}:${mode === 'web' ? width : 0}`;
        await controller.current?.run(
          mode === 'web' ? { cmd: 'setViewLayout', mode, width } : { cmd: 'setViewLayout', mode },
        );
      }
    },
    [platform, store],
  );

  // Collaborators' carets (live collaboration), drawn by the view.
  useEffect(() => {
    view.current?.setPeers(
      state.showPeers
        ? state.peers.map((p) => {
            const name = p.name || t('collab.anonymous');
            return {
              ...p,
              name,
              label: t('collab.editing', { name }),
              paraLabel: t('collab.inParagraph', { name }),
            };
          })
        : [],
    );
  }, [state.peers, state.showPeers, t]);

  // File › Options › Save overrides the interval (or turns autosave off).
  const [autosavePref, setAutosavePref] = useState(loadAutosavePref);
  useEffect(() => onAutosavePref(() => setAutosavePref(loadAutosavePref())), []);
  const autosaveEvery = autosaveInterval(autosavePref, autosaveMs);
  const { trouble: copyTrouble, kept, failed, none } = useCopyTrouble();
  // Saved, or another document: what was said about its copies does not count any more.
  const unsaved = state.edit?.modified ?? false;
  useEffect(() => {
    if (!unsaved) none();
  }, [unsaved, none]);
  // Autosave of modified documents into the offline cache.
  useEffect(() => {
    if (!autosaveEvery) return;
    const keep = oneAtATime(() => {
      const s = store.getState();
      if (!s.edit?.modified || !s.doc) return;
      if (!slots.steady) return;
      const slot = slots.current;
      const { name } = s.doc;
      return slots
        .take(() => platform.engine.saveDocx())
        .then(async (copy) => {
          // Another document was opened, or this one saved, in the meantime.
          if (!slots.steady || slots.current !== slot || !store.getState().edit?.modified)
            return slots.forget(copy);
          await slots.write(name, copy);
          kept();
          store.setState({
            status: {
              kind: 'info',
              key: 'status.autosaved',
              params: { time: new Date().toLocaleTimeString(s.language) },
            },
          });
        })
        .catch((e: unknown) => {
          if (slots.current === slot && store.getState().edit?.modified) failed(e);
        });
    });
    const timer = setInterval(keep, autosaveEvery);
    return () => clearInterval(timer);
  }, [autosaveEvery, platform, store, slots, kept, failed]);

  // Border Painter draws the lines clicked or dragged along; with the keyboard, each cell moved
  // into gets the pen's outside borders.
  const borderPainter = state.drawTool === 'borderPainter';
  const editSelection = state.edit?.selection;
  const inTable = !!state.edit?.format.table;
  useEffect(() => {
    if (!borderPainter || controller.current?.painting) return;
    const key = JSON.stringify(editSelection ?? null);
    if (!inTable || key === paintedSelection.current) return;
    paintedSelection.current = key;
    void controller.current?.run({
      cmd: 'tableEdit',
      edit: { kind: 'borders', preset: 'paint', pen: tablePen.current },
    });
  }, [borderPainter, editSelection, inTable]);

  /** Find was asked for: the search box of the navigation pane takes the keyboard once. */
  const [searchFocus, setSearchFocus] = useState(false);
  const restoreHere = useCallback(
    async (copy: RecoveryCopy) => {
      const kept = await slots.read(copy.id);
      if (!kept) return offerCopies();
      const { bytes } = kept;
      await openHere({ name: kept.name, bytes });
      if (openedBytes.current !== bytes) return;
      // Now the document of this window: kept as its own copy until it is saved.
      store.setState({ recovered: true });
      await slots.write(kept.name, bytes);
      await slots.remove(copy.id);
      await offerCopies();
    },
    [slots, store, openHere, offerCopies],
  );

  /**
   * Open a copy without losing the open document: in its place only when that is an empty new
   * one, else in a window of its own. A page embedded in a host has no other window: there the
   * changes of the open document are asked about first.
   */
  const restore = useCallback(
    async (copy: RecoveryCopy) => {
      const s = store.getState();
      const unsaved = !!s.edit?.modified || s.recovered;
      const untouched = !unsaved && !stored.current && !openedBytes.current;
      if (!s.doc || untouched) return restoreHere(copy);
      if (platform.kind === 'desktop') {
        const q = new URLSearchParams({ app: 'doc', start: '1', [RECOVER_PARAM]: copy.id });
        return platform.window.openNew(`?${q.toString()}`).catch((e) => fail('errors.open', e));
      }
      if (window.parent === window) {
        const q = new URLSearchParams({ [RECOVER_PARAM]: copy.id });
        return platform.window.openNew(`${window.location.pathname}?${q.toString()}`);
      }
      if (!unsaved) return restoreHere(copy);
      setRestoring(copy);
    },
    [platform, store, restoreHere, fail],
  );
  useEffect(() => {
    restoreRef.current = restore;
  }, [restore]);

  /** A merged document opens like a copy never saved: the main document stays as it is. */
  const openMerged = useRef<(bytes: Uint8Array) => Promise<void>>(() => Promise.resolve());
  useEffect(() => {
    openMerged.current = async (bytes) => {
      const kind = store.getState().edit?.mergeKind ?? 'letters';
      const name = `${t(`mailMerge.resultName.${kind}`)}.docx`;
      await restore(await slots.leave(name, bytes));
    };
  }, [restore, slots, store, t]);

  const registryRef = useRef<Registry | null>(null);
  /** The answer about the changes of the open document before a copy takes its place. */
  const answerRestore = useCallback(
    async (save: boolean) => {
      const copy = restoring;
      setRestoring(null);
      if (!copy) return;
      if (save) {
        await registryRef.current?.execute('file.save', store.getState());
        const s = store.getState();
        // Not saved (cancelled, or it failed): nothing is replaced.
        if (s.edit?.modified || s.recovered) return;
      } else await slots.drop();
      await restoreHere(copy);
    },
    [restoring, slots, store, restoreHere],
  );

  // Closing the window (or the shell showing something else) asks about unsaved changes.
  const leave = useLeave(platform, t, {
    name: state.untitled ? plainName(state.doc?.name ?? '') : (state.doc?.name ?? ''),
    changed: () => {
      const s = store.getState();
      return !!s.doc && (!!s.edit?.modified || s.recovered);
    },
    idle: async () => controller.current?.idle(),
    save: async () => registryRef.current?.execute('file.save', store.getState()),
    discard: () => slots.drop(),
    keep: keepChanges,
  });
  const closeDocument = leave.close;
  useEffect(() => {
    mayLeave.current = leave.mayLeave;
  });

  const discardRecovery = useCallback(
    async (copy: RecoveryCopy) => {
      await slots.remove(copy.id);
      await offerCopies();
    },
    [slots, offerCopies],
  );

  /** Actions of the picture tools tab (CORE-PIC-001), behind the `picture.*` commands. */
  /** The latest `t` for command callbacks (the registry is not rebuilt on a language change). */
  const tLatest = useRef(t);
  useEffect(() => {
    tLatest.current = t;
  }, [t]);
  const [pictureHub] = useState(() => new PictureActionsHub());
  const [drawHub] = useState(() => new DocDrawHub());
  const [shortcutsShown, setShortcutsShown] = useState(false);
  // Insert › Shapes / Text Box: the next press on the page draws the object (crosshair).
  const armDraw = useCallback(
    (cmd: DrawTool) => {
      const c = controller.current;
      const host = viewHost.current;
      if (!c) return;
      drawHub.get()?.putDown();
      host?.setAttribute('data-draw', cmd === 'select' ? 'select' : '');
      c.armDraw(cmd, () => {
        host?.removeAttribute('data-draw');
        const { status } = store.getState();
        if (typeof cmd !== 'string') {
          if ('key' in status && status.key === 'shapeFormatDoc.drawHint')
            store.setState({ status: { kind: 'idle' } });
          return;
        }
        store.setState({
          drawTool: null,
          ...('key' in status && status.key === 'textLink.pick'
            ? { status: { kind: 'idle' } }
            : {}),
        });
      });
      if (typeof cmd === 'string') store.setState({ drawTool: cmd });
      else store.setState({ status: { kind: 'info', key: 'shapeFormatDoc.drawHint' } });
    },
    [store, drawHub],
  );
  const armPainter = useCallback(() => {
    const c = controller.current;
    if (!c) return;
    c.borderPen = () => tablePen.current;
    // The selection at the moment it is turned on is not painted.
    paintedSelection.current = JSON.stringify(store.getState().edit?.selection ?? null);
    armDraw('borderPainter');
    view.current?.focus();
  }, [store, armDraw]);
  // Table Design › Borders: a pen chosen is put to use at once.
  const pickPen = useCallback(
    (pen: TablePen) => {
      tablePen.current = pen;
      setTablePenState(pen);
      armPainter();
    },
    [armPainter],
  );
  /** The last search, and whether Ctrl+PageDown goes on with it (until a Go To). */
  const lastFind = useRef<{ find: Extract<EditCommand, { cmd: 'find' }>; browse: boolean } | null>(
    null,
  );
  const findAgain = useRef(async (step: 1 | -1) => {
    const last = lastFind.current;
    if (!last) return store.setState({ panel: 'find' });
    await controller.current?.atomic(async (s) => {
      const found = (await s.query(last.find))?.matches ?? [];
      const sel = store.getState().edit?.selection;
      const ends = sel && [sel.anchor, sel.focus].sort((a, b) => a.p - b.p || a.o - b.o);
      const at = ends?.[step > 0 ? 1 : 0] ?? null;
      const i = nextMatch(found, -1, at, step > 0 ? 'down' : 'up');
      if (i !== null) await s.run({ cmd: 'selectMatch', match: found[i]! });
    });
    view.current?.focus();
  });
  // Command callbacks only dereference refs when executed (event time), never during render.
  /* eslint-disable react-hooks/refs */
  const registry: Registry = useMemo(() => {
    const r = new CommandRegistry<EditorState>();
    // The organization's policy (BlueAdmin) turns BlueScript / signing commands off.
    r.setBlocked((id) => policyBlocksCommand(platform.policy, id));
    const hasDoc = (s: EditorState) => !!s.doc;
    const desktop = platform.kind === 'desktop';
    r.setMoreKeys(WORD_KEYS, desktop ? [] : DESKTOP_KEYS);
    const run = async (c: EditCommand) => {
      await focusBack(controller.current?.run(c) ?? Promise.resolve(null), () =>
        view.current?.focus(),
      );
    };
    const fmt = (format: CharFormat) => run({ cmd: 'formatText', format });
    const para = (format: ParaFormat) => run({ cmd: 'formatParagraph', format });
    /** A size counted from the one there: the state is read once the keys before are applied. */
    const resize = async (next: (halfPoints: number) => number) => {
      const done = controller.current?.runWith(() => ({
        cmd: 'formatText',
        format: { kind: 'size', halfPoints: next(size(store.getState())) },
      }));
      await focusBack(done ?? Promise.resolve(null), () => view.current?.focus());
    };
    const exportPdf = async (choices?: PdfExport) => {
      store.setState({ status: { kind: 'busy', key: 'status.exporting' } });
      try {
        const pdf = await printLayoutPdf(choices);
        const name = (store.getState().doc?.name ?? 'document').replace(/\.[^.]+$/, '') + '.pdf';
        const saved = await platform.files.saveFile(pdf, name, 'application/pdf');
        store.setState({
          status: saved
            ? { kind: 'info', key: 'status.saved', params: { name } }
            : { kind: 'idle' },
        });
      } catch (e) {
        fail('errors.export', e);
      }
    };
    // `odt`: an OpenDocument text (the organization's default format, BlueAdmin); a file
    // saved so keeps that type on the next saves.
    const save = async (as: boolean, odt = !as && savedOdt.current) => {
      const s = store.getState();
      if (!s.doc) return;
      // The first save of a new document where the organization saves in ODF: the type
      // first, ODF selected, with what the format keeps.
      const odf = organizationOdf(platform.policy, 'doc');
      if (!as && odf && !stored.current && !openedBytes.current) {
        setSaveAsPreferred(odf);
        setSaveAsType(true);
        return;
      }
      store.setState({ status: { kind: 'busy', key: 'status.saving' } });
      try {
        await controller.current?.idle();
        const written = await platform.engine.beginSave();
        let bytes: Uint8Array;
        let name: string;
        if (odt) {
          const res = await controller.current?.run({ cmd: 'exportFile', format: 'odt' });
          if (!res?.file) throw new Error(res?.error ?? 'odt');
          bytes = fromBase64(res.file);
          name = withExtension(s.doc.name, 'odt');
        } else {
          bytes = await platform.engine.saveDocx();
          // Files opened from another format (.doc, .odt, .txt) are saved as a new .docx;
          // documents, templates and macro-enabled files keep their type (CORE-FMT-001).
          name = saveName(s.doc.name, s.doc.variant, 'docx');
        }
        let doc: StoredDocument | null = null;
        if (stored.current && !as && sameType(stored.current.ref.name, name)) {
          try {
            doc = await platform.storage.save(stored.current, bytes);
          } catch (e) {
            if (!(e instanceof FileSaveError)) throw e;
            if (e.reason === 'cancelled') {
              store.setState({ status: { kind: 'idle' } });
              return;
            }
            // Not written: say why, then ask for a place.
            store.setState({ status: { kind: 'info', key: replaceMessage(e.reason) } });
          }
        }
        doc ??= await platform.storage.saveAs(name, bytes);
        if (!doc) {
          store.setState({ status: { kind: 'idle' } });
          return;
        }
        stored.current = doc;
        savedSize.current = bytes.length;
        savedOdt.current = odt;
        showSavedName(doc.ref.name);
        await platform.engine.markSaved(written);
        platform.window.leave?.saved();
        // Typed while the file was written: the recovery copy stays for that.
        const now = await controller.current?.run({ cmd: 'state' });
        if (!now?.modified) await slots.drop();
        store.setState({
          recovered: false,
          status: {
            kind: 'info',
            key: savedMessage(doc, 'status.saved'),
            params: { name: doc.ref.name },
          },
        });
      } catch (e) {
        fail('errors.save', e);
      }
    };
    const f = (s: EditorState) => s.edit?.format;

    r.register({
      id: 'file.new',
      shortcut: 'Ctrl+N',
      // On the desktop every document has its own window.
      run: async (s) => {
        if (platform.kind !== 'desktop' || !s.doc) return newDocument();
        try {
          await platform.window.openNew('?app=doc&start=1&new=1');
        } catch (e) {
          fail('errors.open', e);
        }
      },
    });
    r.register({
      id: 'file.open',
      shortcut: 'Ctrl+O',
      run: async () => {
        try {
          const doc = await platform.storage.open();
          if (!doc) return;
          await openFile({ name: doc.ref.name, path: doc.ref.id, bytes: doc.bytes }, doc);
        } catch (e) {
          fail('errors.open', e);
        }
      },
    });
    if (platform.window.closeDocument) {
      r.register({
        id: 'file.close',
        ...(platform.kind === 'desktop' ? { shortcut: 'Ctrl+W' } : {}),
        isEnabled: hasDoc,
        run: () => closeDocument(),
      });
    }
    r.register({
      id: 'file.openSample',
      isEnabled: () => !!sampleUrl,
      run: async () => {
        try {
          const res = await fetch(sampleUrl!);
          if (!res.ok) throw new Error(`HTTP ${res.status}`);
          await openFile({
            name: sampleUrl!.split('/').pop() ?? 'sample.docx',
            bytes: new Uint8Array(await res.arrayBuffer()),
          });
        } catch (e) {
          fail('errors.open', e);
        }
      },
    });
    r.register({ id: 'file.save', shortcut: 'Ctrl+S', isEnabled: hasDoc, run: () => save(false) });
    r.register({
      id: 'review.savePassword',
      isEnabled: hasDoc,
      isChecked: (s) => !!s.doc?.protected,
      run: () => store.setState({ panel: 'savePassword' }),
    });
    // CORE-SEC-001: final mark, write protection, label, restricted editing.
    r.register({
      id: 'file.protect',
      isEnabled: hasDoc,
      isChecked: (s) => !!s.security && (s.security.readOnly || !!s.security.protection?.enforced),
      run: async () => {
        await controller.current?.run({ cmd: 'security' });
        store.setState({ protectUi: 'panel' });
      },
    });
    r.register({
      id: 'review.nextEditableRegion',
      isEnabled: (s) => !!s.security?.regions?.some((g) => g.mine),
      run: () => void controller.current?.run({ cmd: 'nextEditableRegion', forward: true }),
    });
    r.register({
      id: 'review.showEditableRegions',
      isEnabled: (s) => !!s.security?.regions?.length,
      isChecked: (s) => !!s.security?.showRegions,
      run: (s) =>
        void controller.current?.run({ cmd: 'showEditableRegions', on: !s.security?.showRegions }),
    });
    // Save as: the file type first (documents, templates, macro-enabled; CORE-FMT-001).
    r.register({
      id: 'file.saveAs',
      // F12, as in word processors (Ctrl+Shift+S there opens the styles to apply).
      shortcut: 'F12',
      isEnabled: hasDoc,
      run: () => setSaveAsType(true),
    });
    // Share › Send a copy: the document (or its PDF) to the system share sheet (mail…);
    // where there is none, the file is saved and a new mail opened to attach it to.
    const sendCopy = async (pdf: boolean) => {
      const s = store.getState();
      if (!s.doc) return;
      try {
        await controller.current?.idle();
        const bytes = pdf ? await printLayoutPdf() : await platform.engine.saveDocx();
        const base = saveName(s.doc.name, s.doc.variant, 'docx');
        const name = pdf ? base.replace(/\.[^.]+$/, '') + '.pdf' : base;
        const type = pdf
          ? 'application/pdf'
          : 'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
        const outcome = (await platform.shell.shareFile?.({ name, bytes, type })) ?? 'unsupported';
        if (outcome !== 'unsupported') return;
        const saved = await platform.files.saveFile(bytes, name, type);
        if (!saved) return;
        void platform.shell
          .openExternal?.(`mailto:?subject=${encodeURIComponent(name)}`)
          .catch(() => {});
        store.setState({ status: { kind: 'info', key: 'status.attachSaved', params: { name } } });
      } catch (e) {
        fail('errors.export', e);
      }
    };
    r.register({ id: 'file.sendCopy', isEnabled: hasDoc, run: () => sendCopy(false) });
    r.register({ id: 'file.sendPdf', isEnabled: hasDoc, run: () => sendCopy(true) });
    // Save a Copy: the document's bytes to a new file; the open document keeps its file
    // and its unsaved state.
    r.register({
      id: 'file.saveCopy',
      isEnabled: hasDoc,
      run: async () => {
        const s = store.getState();
        if (!s.doc) return;
        try {
          await controller.current?.idle();
          const bytes = await platform.engine.saveDocx();
          const name = copyName(
            saveName(s.doc.name, s.doc.variant, 'docx'),
            tLatest.current('status.copySuffix'),
          );
          const doc = await platform.storage.saveAs(name, bytes);
          if (doc) {
            store.setState({
              status: { kind: 'info', key: 'status.savedCopy', params: { name: doc.ref.name } },
            });
          }
        } catch (e) {
          fail('errors.save', e);
        }
      },
    });
    r.register({
      id: 'file.saveAsType',
      isEnabled: hasDoc,
      run: async () => {
        const ext = saveAsExt.current;
        saveAsExt.current = null;
        if (!ext) return;
        // OpenDocument text: a copy written by the ODF writer; the package type stays.
        if (ext === 'odt') return save(true, true);
        await controller.current?.run({ cmd: 'saveFormat', ext });
        await save(true);
      },
    });
    // Reopen the template the document was created from, to edit the template itself.
    r.register({
      id: 'file.editTemplate',
      isEnabled: () => !!templateFile.current,
      run: async () => {
        const f = templateFile.current;
        if (f) await openFile(f, undefined, undefined, true);
      },
    });
    r.register({
      id: 'file.exportPdf',
      isEnabled: hasDoc,
      run: () => exportPdf(),
    });
    // Web page, single-file web page and Flat OPC (CORE-FMT-003): a copy in another
    // format; the open document keeps its name and type.
    for (const f of webFormats('doc')) {
      r.register({
        id: WEB_FORMAT_COMMANDS[f.id],
        isEnabled: hasDoc,
        run: async () => {
          try {
            const res = await controller.current?.run({ cmd: 'exportFile', format: f.id });
            if (!res?.file) {
              store.setState({ status: { kind: 'info', key: 'webFormats.failed' } });
              return;
            }
            const name = withExtension(store.getState().doc?.name ?? 'document', f.ext);
            const saved = await platform.files.saveFile(fromBase64(res.file), name, f.mime);
            if (saved)
              store.setState({
                status: { kind: 'info', key: 'webFormats.saved', params: { name: saved } },
              });
          } catch (e) {
            fail('errors.save', e);
          }
        },
      });
    }
    // PDF/A, tagged PDF and bookmarks from headings (CORE-FMT-002).
    exportPdfWith.current = (c: PdfExport) => void exportPdf(c);
    r.register({
      id: 'file.exportPdfOptions',
      isEnabled: (s) => hasDoc(s) && !!platform.engine.exportSlides,
      run: () => store.setState({ dialog: 'pdfExport' }),
    });
    // Digital signatures (ADR-0007): sign a copy of the document or a PDF export.
    const canSign = (s: EditorState) => !!s.doc && !!platform.signing;
    const openSign = async (panel: 'sign' | 'signPdf') => {
      const signing = platform.signing;
      if (!signing) return;
      try {
        const [defaults, remembered] = await Promise.all([
          signing.defaults(),
          platform.shell.getSetting?.(SIGNING_SETTING_KEY) ?? Promise.resolve(null),
        ]);
        setSignSetup({ defaults, remembered: parseRemembered(remembered) });
        store.setState({ panel });
      } catch (e) {
        fail('errors.sign', e);
      }
    };
    r.register({
      id: 'file.sign',
      isEnabled: canSign,
      run: () => {
        pendingLine.current = null;
        return openSign('sign');
      },
    });
    // Signature lines (CORE-SIGLINE-001): choose the line, then the signer.
    r.register({
      id: 'file.signLine',
      isEnabled: canSign,
      run: () => store.setState({ dialog: 'signLine' }),
    });
    const signLine = (choice: LineChoice) => {
      pendingLine.current = choice;
      store.setState({ dialog: null });
      void openSign('sign');
    };
    signLineRef.current = signLine;
    r.register({
      id: 'file.exportSignedPdf',
      isEnabled: canSign,
      run: () => openSign('signPdf'),
    });
    // File › Info › Manage Document › Recover Unsaved Documents: the last autosaved copy
    // (kept until the document is saved) opens as a new, unsaved document.
    r.register({
      id: 'file.recoverUnsaved',
      run: async () => {
        // The copy of the open document as a document of its own, else one left behind.
        const own = await slots.own();
        const copy = own
          ? await slots.leave(
              copyName(own.name, tLatest.current('status.recoveredSuffix')),
              own.bytes,
            )
          : (await slots.leftovers())[0];
        if (copy) await restoreRef.current(copy);
        else store.setState({ status: { kind: 'info', key: 'status.noUnsaved' } });
      },
    });
    r.register({
      id: 'file.verifySignatures',
      isEnabled: (s) => canSign(s) && !!openedBytes.current,
      isChecked: (s) => s.panel === 'signatures',
      run: async () => {
        const bytes = openedBytes.current;
        if (!platform.signing || !bytes) return;
        try {
          const report = await platform.signing.verify(bytes);
          store.setState({ signatures: report, panel: 'signatures' });
          const status = statusCommand(report);
          if (status) await controller.current?.run(status);
        } catch (e) {
          fail('errors.verify', e);
        }
      },
    });
    const printNow = async (s: EditorState) => {
      try {
        await platform.print.printPdf(await printLayoutPdf(), s.doc?.name ?? '');
        notePrinted({
          save: async (props) =>
            (await controller.current?.run({ cmd: 'setDocProperties', props }))?.docProperties ??
            null,
        });
      } catch (e) {
        fail('errors.export', e);
      }
    };
    // The print panel (pages, pages per sheet, copies, markup, preview) when the engine
    // has the print pipeline; otherwise the whole document goes to the platform's print.
    r.register({
      id: 'file.print',
      shortcut: 'Ctrl+P',
      isEnabled: hasDoc,
      run: async (s) => {
        if (platform.engine.printPdf && platform.engine.printPreview) {
          await controller.current?.run({ cmd: 'updateFields', print: true });
          setPrintOpen(true);
          setBackstage(true);
        } else await printNow(s);
      },
    });
    r.register({ id: 'file.printNow', isEnabled: hasDoc, run: printNow });
    // Help › Help: the command search box (Alt+Q).
    r.register({
      id: 'table.borderPainter',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.format.table,
      isChecked: (s) => s.drawTool === 'borderPainter',
      run: (s) => {
        if (s.drawTool === 'borderPainter') controller.current?.cancelDraw();
        else armPainter();
      },
    });
    // Border Styles › Border Sampler: a click on a line of a table takes its pen, and the painter
    // draws on with it.
    r.register({
      id: 'table.borderSampler',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.format.table,
      isChecked: (s) => s.drawTool === 'borderSampler',
      run: () => {
        const c = controller.current;
        if (!c) return;
        c.onBorderSample = ({ style, size, color }) =>
          pickPen({ style, size, color: color ?? null });
        armDraw('borderSampler');
        view.current?.focus();
      },
    });
    r.register({ id: 'help.search', run: () => setSearchOpen(true) });
    r.register({
      id: 'help.training',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('training'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'training') }),
    });
    const updates = platform.updates;
    if (updates) {
      // Desktop auto-update: the result shows in the status line.
      r.register({
        id: 'file.checkUpdates',
        run: async () => {
          store.setState({ status: { kind: 'info', key: 'updates.checking' } });
          const n = updateNotice(await updates.check());
          store.setState({ status: { kind: 'info', key: n.key, params: n.params } });
        },
      });
    }

    // Editing.
    r.register({
      id: 'edit.undo',
      shortcut: 'Ctrl+Z',
      // Pressed while an insertion of several steps runs, it undoes that insertion.
      isEnabled: (s) => !!f(s)?.canUndo || !!controller.current?.inAtomic,
      // Table styles go back too: their previews are read again.
      run: async () => {
        await run({ cmd: 'undo' });
        tableStylesChanged();
      },
    });
    r.register({
      id: 'edit.redo',
      shortcut: 'Ctrl+Y',
      isEnabled: (s) => !!f(s)?.canRedo,
      run: async () => {
        await run({ cmd: 'redo' });
        tableStylesChanged();
      },
    });
    r.register({
      id: 'edit.selectAll',
      shortcut: 'Ctrl+A',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'selectAll' }),
    });
    // All text with the formatting of the text at the selection.
    r.register({
      id: 'edit.selectSimilar',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'selectSimilar' }),
    });
    // Select Objects: the pointer picks drawing objects until Esc.
    r.register({
      id: 'edit.selectObjects',
      isEnabled: hasDoc,
      isChecked: (s) => s.drawTool === 'select',
      run: (s) => {
        if (s.drawTool === 'select') controller.current?.cancelDraw();
        else armDraw('select');
        view.current?.focus();
      },
    });
    // F4: the last formatting / insertion again at the selection (CORE-UI-004).
    r.register({
      id: 'edit.repeat',
      shortcut: 'F4',
      isEnabled: hasDoc,
      run: async () => {
        await controller.current?.repeat();
        view.current?.focus();
      },
    });
    r.register({
      id: 'options.shortcuts',
      run: () => setShortcutsShown(true),
    });
    r.register({
      id: 'edit.copy',
      shortcut: 'Ctrl+C',
      isEnabled: hasDoc,
      run: async () => {
        await controller.current?.copy(false);
        view.current?.focus();
      },
    });
    r.register({
      id: 'edit.cut',
      shortcut: 'Ctrl+X',
      isEnabled: hasDoc,
      run: async () => {
        await controller.current?.copy(true);
        view.current?.focus();
      },
    });
    // Ctrl+V is left to the browser so the `paste` event delivers HTML (ImeInput).
    r.register({
      id: 'edit.paste',
      isEnabled: hasDoc,
      run: async () => {
        await controller.current?.pasteFromClipboard();
        view.current?.focus();
      },
    });
    r.register({
      // The results in the navigation pane, as desktop word processors; with the tools hidden
      // there is no pane.
      id: 'edit.find',
      shortcut: 'Ctrl+F',
      isEnabled: hasDoc,
      run: (s) => {
        if (s.focusMode) return store.setState({ panel: 'find' });
        store.setState({ navPane: 'results' });
        setSearchFocus(true);
      },
    });
    // Match case, whole words, wildcards, special characters.
    r.register({
      id: 'edit.advancedFind',
      isEnabled: hasDoc,
      run: () => store.setState({ panel: 'find' }),
    });
    r.register({
      id: 'edit.replace',
      shortcut: 'Ctrl+H',
      isEnabled: hasDoc,
      run: () => store.setState({ panel: 'replace' }),
    });
    // Find › Go To: a page, section, heading or comment.
    // Back to the places of the last edits, round and round.
    for (const [id, shortcut] of [
      ['edit.lastEdit', 'Shift+F5'],
      ['edit.lastEditBack', 'Ctrl+Alt+Z'],
    ] as const) {
      r.register({ id, shortcut, isEnabled: hasDoc, run: () => run({ cmd: 'goToLastEdit' }) });
    }
    for (const [id, shortcut, text] of [
      ['insert.copyrightSign', undefined, '©'],
      ['insert.registeredSign', 'Ctrl+Alt+R', '®'],
      ['insert.trademarkSign', 'Ctrl+Alt+T', '™'],
      ['insert.euroSign', 'Ctrl+Alt+E', '€'],
      ['insert.ellipsis', 'Ctrl+Alt+.', '…'],
      ['insert.enDash', 'Ctrl+NumMinus', '–'],
      ['insert.emDash', 'Ctrl+Alt+NumMinus', '—'],
      ['insert.invertedExclamation', 'Ctrl+Alt+Shift+1', '¡'],
      ['insert.invertedQuestion', 'Ctrl+Alt+Shift+/', '¿'],
      // §17.3.3.18 noBreakHyphen, §17.3.3.29 softHyphen.
      ['insert.nonBreakingHyphen', 'Alt+Shift+-', '\u2011'],
      ['insert.optionalHyphen', 'Ctrl+Alt+-', '\u00AD'],
      // In a table, where Tab goes to the next cell.
      ['insert.tab', desktop ? 'Ctrl+Tab' : undefined, '\t'],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        run: () => run({ cmd: 'insertText', text }),
      });
    }
    // F8: the caret keys extend the selection; pressed again it grows.
    for (const [id, shortcut, grow] of [
      ['edit.extendSelection', 'F8', true],
      ['edit.shrinkSelection', 'Shift+F8', false],
    ] as const)
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        run: () => controller.current?.extendSelection(grow),
      });
    r.register({
      id: 'edit.toggleCharCode',
      shortcut: 'Alt+X',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'toggleCharCode' }),
    });
    // The last search again, without its window.
    r.register({
      id: 'edit.repeatFind',
      shortcut: 'Shift+F4',
      isEnabled: hasDoc,
      run: () => findAgain.current(1),
    });
    // The next / previous page; after a search, its next / previous result.
    for (const [id, key, step] of [
      ['edit.browseNext', 'Ctrl+PageDown', 1],
      ['edit.browsePrevious', 'Ctrl+PageUp', -1],
    ] as const)
      r.register({
        id,
        shortcut: desktop ? key : undefined,
        isEnabled: hasDoc,
        run: async () => {
          if (lastFind.current?.browse) return findAgain.current(step);
          await controller.current?.atomic((s) =>
            goToPlace(
              s,
              (src) => goToTarget('page', '', step, src),
              () => store.getState(),
              'page',
            ),
          );
        },
      });
    // The first and the last text the window shows.
    for (const extend of [false, true])
      for (const end of [false, true]) {
        const place = end ? 'windowEnd' : 'windowStart';
        r.register({
          id: `edit.${extend ? 'extendTo' : 'goTo'}${end ? 'WindowEnd' : 'WindowStart'}`,
          shortcut: `Ctrl+Alt+${extend ? 'Shift+' : ''}${place === 'windowEnd' ? 'PageDown' : 'PageUp'}`,
          isEnabled: hasDoc,
          run: async () => {
            const at = activeView()?.windowEdge(end);
            if (at) await run({ cmd: 'click', ...at, extend, count: 1 });
          },
        });
      }
    r.register({
      id: 'edit.goTo',
      shortcut: 'Ctrl+G',
      isEnabled: hasDoc,
      run: () => store.setState({ panel: 'goTo' }),
    });

    // Character formatting.
    const toggles: [string, CharFormat['kind'], string, ((s: EditorState) => boolean)?][] = [
      ['format.bold', 'bold', 'Ctrl+B', (s) => !!f(s)?.bold],
      ['format.italic', 'italic', 'Ctrl+I', (s) => !!f(s)?.italic],
      ['format.underline', 'underline', 'Ctrl+U', (s) => !!f(s)?.underline],
      ['format.strike', 'strike', '', (s) => !!f(s)?.strike],
      [
        'format.subscript',
        'subscript',
        desktop ? 'Ctrl+Shift+-' : 'Ctrl+=',
        (s) => !!f(s)?.subscript,
      ],
      ['format.superscript', 'superscript', 'Ctrl+Shift+=', (s) => !!f(s)?.superscript],
      // §17.3.2.5 caps, §17.3.2.33 smallCaps, §17.3.2.40 u "double".
      ['format.allCaps', 'allCaps', 'Ctrl+Shift+A'],
      ['format.smallCaps', 'smallCaps', 'Ctrl+Shift+K'],
      ['format.doubleUnderline', 'doubleUnderline', 'Ctrl+Shift+D'],
    ];
    for (const [id, kind, shortcut, checked] of toggles) {
      r.register({
        id,
        shortcut: shortcut || undefined,
        isEnabled: hasDoc,
        isChecked: checked,
        run: () => fmt({ kind } as CharFormat),
      });
    }
    // §17.3.2.40 u "words", §17.3.2.41 vanish.
    const effects = [
      ['format.wordUnderline', desktop ? 'Ctrl+Shift+W' : undefined, 'underline'],
      ['format.hidden', 'Ctrl+Shift+H', 'hidden'],
    ] as const;
    for (const [id, shortcut, what] of effects) {
      const on = (s: EditorState) =>
        what === 'hidden' ? !!f(s)?.advanced?.hidden : f(s)?.advanced?.underline === 'words';
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        isChecked: on,
        run: (s) =>
          fmt({
            kind: 'advanced',
            patch: what === 'hidden' ? { hidden: !on(s) } : { underline: on(s) ? 'none' : 'words' },
          }),
      });
    }
    r.register({
      id: 'format.symbolFont',
      shortcut: 'Ctrl+Shift+Q',
      isEnabled: hasDoc,
      run: () => fmt({ kind: 'font', name: 'Symbol' }),
    });
    const size = (s: EditorState) => f(s)?.sizeHalfPoints ?? 26;
    r.register({
      id: 'format.grow',
      shortcut: 'Ctrl+]',
      isEnabled: hasDoc,
      run: () => resize((now) => now + 2),
    });
    r.register({
      id: 'format.shrink',
      shortcut: 'Ctrl+[',
      isEnabled: hasDoc,
      run: () => resize((now) => Math.max(2, now - 2)),
    });
    r.register({
      id: 'format.color',
      isEnabled: hasDoc,
      isChecked: (s) => !!f(s)?.color && f(s)?.color !== '000000',
      run: (s) => fmt({ kind: 'color', hex: f(s)?.color === 'C00000' ? null : 'C00000' }),
    });
    r.register({
      id: 'format.highlight',
      isEnabled: hasDoc,
      isChecked: (s) => !!f(s)?.highlight,
      run: (s) => fmt({ kind: 'highlight', hex: f(s)?.highlight ? null : 'FFFF00' }),
    });
    r.register({
      id: 'format.clear',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'clearFormatting' }),
    });
    // Character effects / spacing, phonetic guide (§17.3.3.25 ruby) and two lines in
    // one (§17.3.2.10 combine) — DOC-FMT-001.
    for (const [id, dialog, shortcut] of [
      // Ctrl+D: the font dialog, as in word processors.
      ['format.fontDialog', 'fontEffects', 'Ctrl+D'],
      ['format.phoneticGuide', 'phoneticGuide', undefined],
      ['format.combineChars', 'combineChars', undefined],
      ['format.encloseChars', 'encloseChars', undefined],
    ] as const) {
      r.register({ id, shortcut, isEnabled: hasDoc, run: () => store.setState({ dialog }) });
    }
    // Format Painter: click = once, double click = until Esc (or a third click).
    r.register({
      id: 'format.painter',
      isEnabled: hasDoc,
      isChecked: (s) => s.painter !== 'off',
      run: async (s) => {
        if (s.painter === 'once' && painterDoubleClick()) {
          store.setState({ painter: 'sticky' });
          return;
        }
        if (s.painter !== 'off') {
          store.setState({ painter: 'off' });
          await run({ cmd: 'cancelFormat' });
          return;
        }
        painterDoubleClick();
        await run({ cmd: 'pickFormat' });
        store.setState({ painter: 'once' });
      },
    });
    r.register({
      id: 'format.copyFormat',
      shortcut: 'Ctrl+Alt+C',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'pickFormat' }),
    });
    r.register({
      id: 'format.pasteFormat',
      // (Ctrl+Shift+V is left to the browser: it pastes the text only.)
      shortcut: 'Ctrl+Alt+V',
      isEnabled: (s) => !!s.edit?.painter,
      run: () => run({ cmd: 'applyFormat' }),
    });
    // Esc: stop the Format Painter, else leave the header/footer, else leave focus mode.
    r.register({
      id: 'edit.escape',
      shortcut: 'Escape',
      isEnabled: (s) => s.painter !== 'off' || !!s.edit?.math || !!s.edit?.story || s.focusMode,
      run: async (s) => {
        // In an equation edited in place: leave it, the caret after it.
        if (s.edit?.math) await run({ cmd: 'mathMove', motion: 'exit' });
        else if (s.painter !== 'off') {
          store.setState({ painter: 'off' });
          await run({ cmd: 'cancelFormat' });
        } else if (inTextBox(s.edit?.story)) await run({ cmd: 'closeTextBox' });
        else if (s.edit?.story) await run({ cmd: 'closeHeaderFooter' });
        else store.setState({ focusMode: false });
      },
    });
    r.register({
      id: 'edit.pasteSpecial',
      isEnabled: hasDoc,
      run: async () => {
        const clip = platform.clipboard;
        const all = await Promise.resolve(clip.read?.()).catch(() => undefined);
        const text = all?.text ?? (await clip.readText().catch(() => ''));
        const html = all?.html ?? (await clip.readHtml?.().catch(() => '')) ?? '';
        const own = controller.current?.ownClip(text, html);
        setPasteClip({
          text: text || own?.text || '',
          html: html || own?.html || '',
          internal: own?.internal ?? (all && ownForm(all, CLIP_MIME.doc)) ?? '',
          png: own?.png ?? (all?.image ? toBase64(all.image) : undefined),
        });
        store.setState({ dialog: 'pasteSpecial' });
      },
    });

    // Paragraph formatting.
    const aligns: [string, Alignment, string][] = [
      ['format.alignLeft', 'Left', 'Ctrl+L'],
      ['format.alignCenter', 'Center', 'Ctrl+E'],
      ['format.alignRight', 'Right', 'Ctrl+R'],
      ['format.justify', 'Justify', 'Ctrl+J'],
      ['format.distribute', 'Distribute', 'Ctrl+Shift+J'],
    ];
    for (const [id, align, shortcut] of aligns) {
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        isChecked: (s) => f(s)?.align === align,
        run: () => para({ kind: 'align', align }),
      });
    }
    // Home › Paragraph › Sort: the selected paragraphs in ascending order.
    r.register({
      id: 'format.paragraphDialog',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'paragraph' }),
    });
    r.register({
      id: 'format.sort',
      isEnabled: hasDoc,
      // Sort Text: by text, number or date, ascending or descending.
      run: () => setSortOpen(true),
    });
    r.register({
      id: 'format.bullets',
      isEnabled: hasDoc,
      isChecked: (s) => !!f(s)?.bullets,
      run: () => para({ kind: 'bullets' }),
    });
    r.register({
      id: 'format.numbering',
      isEnabled: hasDoc,
      isChecked: (s) => !!f(s)?.numbering,
      run: () => para({ kind: 'numbering' }),
    });
    // Multilevel lists (ECMA-376 Part 1, §17.9): define, link to headings, set value.
    r.register({
      id: 'format.defineList',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'defineList' }),
    });
    r.register({
      id: 'format.newListStyle',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'newListStyle' }),
    });
    r.register({
      id: 'format.setNumberingValue',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'setNumbering' }),
    });
    r.register({
      id: 'format.restartNumbering',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'setListNumbering', numbering: { kind: 'restart', value: 1 } }),
    });
    r.register({
      id: 'format.continueNumbering',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'setListNumbering', numbering: { kind: 'continue' } }),
    });
    r.register({
      id: 'format.indent',
      isEnabled: hasDoc,
      run: () => para({ kind: 'increaseIndent' }),
    });
    r.register({
      id: 'format.outdent',
      isEnabled: hasDoc,
      run: () => para({ kind: 'decreaseIndent' }),
    });
    for (const [id, style, shortcut] of [
      ['style.normal', 'Normal', 'Ctrl+Shift+N'],
      ['style.title', 'Title', ''],
      ['style.heading1', 'Heading1', 'Ctrl+Alt+1'],
      ['style.heading2', 'Heading2', 'Ctrl+Alt+2'],
      ['style.heading3', 'Heading3', 'Ctrl+Alt+3'],
    ] as const) {
      r.register({
        id,
        shortcut: shortcut || undefined,
        isEnabled: hasDoc,
        isChecked: (s) => (f(s)?.style ?? 'Normal') === style,
        run: () => run({ cmd: 'applyStyle', id: style }),
      });
    }
    // Everyday shortcuts of word processors (docs/parity/office-behaviour-doc.md).
    // Ctrl+Shift+> / < : the next / previous size of the font size list.
    r.register({
      id: 'format.growStep',
      shortcut: 'Ctrl+Shift+>',
      isEnabled: hasDoc,
      run: () => resize((now) => nextFontSize(now / 2, 1) * 2),
    });
    r.register({
      id: 'format.shrinkStep',
      shortcut: 'Ctrl+Shift+<',
      isEnabled: hasDoc,
      run: () => resize((now) => nextFontSize(now / 2, -1) * 2),
    });
    // Line spacing (§17.3.1.33 spacing @w:line, 240ths of a line): single, double, 1.5.
    for (const [id, value, shortcut] of [
      ['format.lineSpacing1', 240, 'Ctrl+1'],
      ['format.lineSpacing2', 480, 'Ctrl+2'],
      ['format.lineSpacing15', 360, 'Ctrl+5'],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        isChecked: (s) => {
          const ls = f(s)?.lineSpacing;
          return ls?.rule === 'auto' && ls.value === value;
        },
        run: () => para({ kind: 'lineSpacing', value }),
      });
    }
    // 12 pt before the paragraph, or none when it already has it.
    r.register({
      id: 'format.spaceBefore12',
      shortcut: desktop ? undefined : 'Ctrl+0',
      isEnabled: hasDoc,
      run: (s) => para({ kind: 'spaceBefore', twips: (f(s)?.spaceBefore ?? 0) === 240 ? 0 : 240 }),
    });
    r.register({
      id: 'format.indentKey',
      shortcut: 'Ctrl+M',
      isEnabled: hasDoc,
      run: () => para({ kind: 'increaseIndent' }),
    });
    r.register({
      id: 'format.outdentKey',
      shortcut: 'Ctrl+Shift+M',
      isEnabled: hasDoc,
      run: () => para({ kind: 'decreaseIndent' }),
    });
    // Ctrl+T / Ctrl+Shift+T: hanging indent by half an inch (the first line stays).
    for (const [id, shortcut, step] of [
      ['format.hanging', 'Ctrl+T', 720],
      ['format.unhang', 'Ctrl+Shift+T', -720],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        run: (s) => {
          const cur = f(s);
          const left = Math.max(0, (cur?.indentLeft ?? 0) + step);
          const first = (cur?.indentLeft ?? 0) + (cur?.firstLine ?? 0) - left;
          return para({ kind: 'indents', left, right: cur?.indentRight ?? 0, firstLine: first });
        },
      });
    }
    r.register({
      id: 'format.bulletsKey',
      shortcut: 'Ctrl+Shift+L',
      isEnabled: hasDoc,
      run: () => para({ kind: 'bullets' }),
    });
    r.register({
      id: 'format.clearChar',
      shortcut: 'Ctrl+Space',
      isEnabled: hasDoc,
      run: () => fmt({ kind: 'clear' }),
    });
    r.register({
      id: 'format.resetPara',
      shortcut: 'Ctrl+Q',
      isEnabled: hasDoc,
      run: () => para({ kind: 'reset' }),
    });
    r.register({
      id: 'format.changeCase',
      shortcut: 'Shift+F3',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'changeCase', mode: 'cycle' }),
    });
    for (const mode of ['sentence', 'lower', 'upper', 'title', 'toggle'] as const) {
      r.register({
        id: `format.case.${mode}`,
        isEnabled: hasDoc,
        run: () => run({ cmd: 'changeCase', mode }),
      });
    }
    r.register({
      id: 'insert.listNumField',
      shortcut: 'Ctrl+Alt+L',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertField', instr: 'LISTNUM' }),
    });
    r.register({
      id: 'insert.nbsp',
      shortcut: 'Ctrl+Shift+Space',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertText', text: ' ' }),
    });
    // Alt+Shift+D / T / P: date, time and page number fields (§17.16.5).
    for (const [id, instr, shortcut] of [
      ['insert.dateField', 'DATE', 'Alt+Shift+D'],
      ['insert.timeField', 'TIME', 'Alt+Shift+T'],
      ['insert.pageField', 'PAGE', 'Alt+Shift+P'],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: hasDoc,
        run: () => run({ cmd: 'insertField', instr }),
      });
    }
    // Insert › Text › Date & Time.
    r.register({
      id: 'insert.dateTime',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'dateTime' }),
    });
    // Ctrl+K: insert or edit a hyperlink (§17.16.22 hyperlink).
    r.register({
      id: 'insert.link',
      shortcut: 'Ctrl+K',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'link' }),
    });
    r.register({
      id: 'insert.openLink',
      isEnabled: (s) => !!f(s)?.link,
      run: (s) => {
        const link = f(s)?.link;
        // A place in the document: its bookmark, or the start (`#_top` has no bookmark).
        if (link === '#_top' || link === '#') {
          const start = { p: 0, o: 0 };
          void run({ cmd: 'setSelection', selection: { anchor: start, focus: start } });
        } else if (link?.startsWith('#')) void run({ cmd: 'bookmarkGoTo', name: link.slice(1) });
        else if (link) void platform.shell.openExternal?.(link).catch(() => {});
      },
    });
    r.register({
      // Insert › Links › Bookmark (§17.13.6.2 bookmarkStart).
      id: 'insert.bookmark',
      isEnabled: hasDoc,
      run: () => setBookmarkOpen(true),
    });
    r.register({
      // Insert › Cover Page › Remove Current Cover Page (the cover-page control, §17.5.2.11).
      id: 'insert.removeCoverPage',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'removeCoverPage' }),
    });
    r.register({
      id: 'insert.removeLink',
      isEnabled: (s) => !!f(s)?.link,
      run: () => run({ cmd: 'setLink', target: '' }),
    });

    // Insert.
    r.register({
      id: 'insert.table',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertTable', rows: 3, cols: 3 }),
    });
    // Table Design › Table Styles: the dialogs of the gallery.
    r.register({
      id: 'table.modifyStyle',
      isEnabled: (s) => !!f(s)?.table?.style,
      run: () => store.setState({ dialog: 'tableStyleModify' }),
    });
    r.register({
      id: 'table.newStyle',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'tableStyleNew' }),
    });
    // Insert › Table › Insert Table…: rows, columns and AutoFit.
    r.register({
      id: 'insert.tableDialog',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'insertTable' }),
    });
    // Insert › Table › Draw Table: a pencil on the page until Esc.
    r.register({
      id: 'table.draw',
      isEnabled: hasDoc,
      isChecked: (s) => s.drawTool === 'table',
      run: (s) => {
        if (s.drawTool === 'table') controller.current?.cancelDraw();
        else armDraw('table');
        view.current?.focus();
      },
    });
    // Table Layout › Eraser: clicks and strokes take table lines away until Esc.
    r.register({
      id: 'table.eraser',
      isEnabled: (s) => !!s.edit?.format.table,
      isChecked: (s) => s.drawTool === 'eraser',
      run: (s) => {
        if (s.drawTool === 'eraser') controller.current?.cancelDraw();
        else armDraw('eraser');
        view.current?.focus();
      },
    });
    r.register({
      id: 'table.gridlines',
      isEnabled: hasDoc,
      isChecked: (s) => s.tableGrid,
      run: async (s) => {
        const on = !s.tableGrid;
        const res = await controller.current?.run({ cmd: 'showTableGridlines', on });
        if (res && !res.error) store.setState({ tableGrid: on });
        view.current?.focus();
      },
    });
    // Borders › Horizontal Line: a rule paragraph, as the HTML `hr` becomes: a paragraph of its
    // own with a bottom border; typing goes on below it.
    r.register({
      id: 'format.horizontalLine',
      isEnabled: hasDoc,
      run: async () => {
        const steps: EditCommand[] = [
          { cmd: 'splitParagraph' },
          { cmd: 'formatParagraph', format: { kind: 'borders', preset: 'bottom' } },
          { cmd: 'splitParagraph' },
          { cmd: 'formatParagraph', format: { kind: 'borders', preset: 'none' } },
        ];
        await controller.current?.atomic(async (s) => {
          const depth = (await s.run({ cmd: 'historyLen' }))?.count ?? null;
          for (const c of steps) await s.run(c);
          if (depth !== null) await s.run({ cmd: 'mergeHistory', since: depth });
        });
        view.current?.focus();
      },
    });
    r.register({
      id: 'format.bordersDialog',
      isEnabled: hasDoc,
      run: (s) =>
        store.setState({ dialog: s.edit?.format.table ? 'tableBorders' : 'paragraphBorders' }),
    });
    r.register({
      id: 'table.bordersDialog',
      isEnabled: (s) => !!s.edit?.format.table,
      run: () => store.setState({ dialog: 'tableBorders' }),
    });
    // Shape Format › Create Link: the next click picks the empty box; Break Link when the
    // text already continues in another one.
    r.register({
      id: 'shape.createLink',
      isEnabled: (s) => !!s.edit?.drawing?.textBox,
      isChecked: (s) => s.drawTool === 'link',
      run: async (s) => {
        const d = s.edit?.drawing;
        if (!d) return;
        if (d.linked)
          await controller.current?.run({ cmd: 'breakTextLink', para: d.para, at: d.at });
        else if (s.drawTool === 'link') controller.current?.cancelDraw();
        else {
          armDraw('link');
          store.setState({ status: { kind: 'info', key: 'textLink.pick' } });
        }
        view.current?.focus();
      },
    });
    r.register({
      id: 'insert.alignTab',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'alignTab' }),
    });
    r.register({
      id: 'insert.image',
      isEnabled: hasDoc,
      run: async () => {
        try {
          const file = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.svg']);
          view.current?.focus();
          if (file) await controller.current?.insertPicture(file.bytes, file.name);
        } catch (e) {
          fail('errors.image', e);
        }
      },
    });
    // Insert › 3D Models: the model drawn by the engine, as a picture.
    r.register({
      id: 'insert.model3d',
      isEnabled: hasDoc,
      run: async () => {
        try {
          const file = await platform.files.openFile(MODEL3D_FILES);
          // First: later it would take the focus from what the user goes to meanwhile.
          view.current?.focus();
          if (file) await controller.current?.insertPicture(file.bytes, file.name);
        } catch (e) {
          fail('errors.image', e);
        }
      },
    });
    // Layout / Picture Format › Arrange › Selection Pane, and Alt Text of the picture.
    r.register({
      id: 'layout.selectionPane',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('objects'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'objects') }),
    });
    r.register({
      id: 'picture.altText',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.format.drawing,
      run: () => store.setState({ dialog: 'altText' }),
    });
    // References › Table of Contents › Remove Table of Contents.
    r.register({
      id: 'references.removeToc',
      isEnabled: hasDoc,
      run: async () => {
        const res = await controller.current?.run({ cmd: 'removeToc' });
        if (res?.error) store.setState({ status: { kind: 'info', key: 'status.noToc' } });
      },
    });
    // Insert › Text Box: a text box at the caret, open for typing.
    r.register({
      id: 'insert.textBox',
      isEnabled: hasDoc,
      run: () => armDraw({ cmd: 'insertShape', textBox: true, width: 144, height: 72 }),
    });
    // Insert › Online Video: a poster frame linked to the video's address.
    r.register({
      id: 'insert.onlineVideo',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'onlineVideo' }),
    });
    // Insert › Object › Text from File: plain text or a web page's content at the caret
    // (HTML goes through the paste filter: no scripts, no external resources).
    r.register({
      id: 'insert.textFromFile',
      isEnabled: hasDoc,
      run: async () => {
        try {
          const file = await platform.files.openFile([
            '.txt',
            '.html',
            '.htm',
            '.md',
            '.csv',
            '.docx',
            '.odt',
          ]);
          if (!file) return;
          const packaged = /\.docx$/i.test(file.name)
            ? docxToHtml
            : /\.odt$/i.test(file.name)
              ? odtToHtml
              : null;
          if (packaged) {
            const body = await packaged(file.bytes);
            if (body === null) throw new Error(file.name);
            await controller.current?.run({ cmd: 'paste', html: body });
            view.current?.focus();
            return;
          }
          const text = textFromBytes(file.bytes);
          const html = /\.html?$/i.test(file.name);
          await controller.current?.run(
            html ? { cmd: 'paste', html: text } : { cmd: 'paste', text },
          );
          view.current?.focus();
        } catch (e) {
          fail('errors.open', e);
        }
      },
    });
    // Insert › Screenshot: a window or screen picked in the system picker, as a picture.
    const capture = platform.shell.captureScreen;
    if (capture) {
      r.register({
        id: 'insert.screenshot',
        isEnabled: hasDoc,
        run: async () => {
          try {
            const png = await capture();
            view.current?.focus();
            if (png) await controller.current?.insertPicture(png, 'Screenshot.png');
          } catch (e) {
            fail('errors.image', e);
          }
        },
      });
      // Screen Clipping: the captured screen, then the part dragged over.
      r.register({
        id: 'insert.screenClipping',
        isEnabled: hasDoc,
        run: async () => {
          try {
            const png = await capture();
            if (png) setScreenClip(png);
          } catch (e) {
            fail('errors.image', e);
          }
        },
      });
    }
    // Design: page borders and watermarks (dialogs), watermark removal.
    r.register({
      id: 'design.pageBorders',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'pageBorders' }),
    });
    r.register({
      id: 'design.fillEffects',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'fillEffects' }),
    });
    for (const [id, dialog] of [
      ['design.customColors', 'customColors'],
      ['design.customFonts', 'customFonts'],
      ['design.customSpacing', 'customSpacing'],
      ['design.saveStyleSet', 'saveStyleSet'],
    ] as const) {
      r.register({ id, isEnabled: hasDoc, run: () => store.setState({ dialog }) });
    }
    r.register({
      id: 'design.customWatermark',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'watermark' }),
    });
    r.register({
      id: 'design.removeWatermark',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'setWatermark' }),
    });
    r.register({
      id: 'design.setDefault',
      isEnabled: hasDoc,
      run: async () => {
        const d = (await controller.current?.run({ cmd: 'design' }))?.design;
        if (!d) return;
        saveDesignDefaults({
          theme: d.theme,
          styleSet: d.styleSet,
          documentStyleSet: documentStyleSet.current,
          ...themeParts.current,
        });
        store.setState({ status: { kind: 'info', key: 'status.designDefault' } });
      },
    });
    // Theme files (CORE-FMT-001): apply the theme of a .thmx (or another file), save ours.
    r.register({
      id: 'design.themeFile',
      isEnabled: hasDoc,
      run: async () => {
        const f = await platform.files.openFile([
          '.thmx',
          ...openExtensions('doc'),
          '.pptx',
          '.xlsx',
        ]);
        if (!f) return;
        const res = await controller.current?.run({
          cmd: 'applyThemeFile',
          file: bytesToBase64(f.bytes),
        });
        store.setState({
          status: res?.error
            ? { kind: 'info', key: 'fileVariants.noTheme' }
            : { kind: 'info', key: 'fileVariants.themeApplied', params: { name: f.name } },
        });
      },
    });
    r.register({
      id: 'design.saveThemeFile',
      isEnabled: hasDoc,
      run: async () => {
        const res = await controller.current?.run({ cmd: 'saveThemeFile' });
        const b64 = res?.design?.themeFile;
        if (!b64) {
          store.setState({ status: { kind: 'info', key: 'fileVariants.noTheme' } });
          return;
        }
        const name = saveName(store.getState().doc?.name ?? 'theme', 'thmx', 'thmx');
        const saved = await platform.files.saveFile(fromBase64(b64), name, THEME_MIME);
        if (saved)
          store.setState({
            status: { kind: 'info', key: 'fileVariants.themeSaved', params: { name } },
          });
      },
    });
    r.register({
      id: 'insert.pageBreak',
      shortcut: 'Ctrl+Enter',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertPageBreak' }),
    });
    r.register({
      id: 'insert.columnBreak',
      shortcut: 'Ctrl+Shift+Enter',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertColumnBreak' }),
    });
    // Insert › Blank Page: a page break on each side of an empty page, the caret on it;
    // one undo step.
    r.register({
      id: 'insert.blankPage',
      isEnabled: hasDoc,
      run: async () => {
        const c = controller.current;
        if (!c) return;
        await c.atomic(async (s) => {
          const depth = (await s.run({ cmd: 'historyLen' }))?.count ?? null;
          try {
            await s.run({ cmd: 'insertPageBreak' });
            await s.run({ cmd: 'insertPageBreak' });
            await s.run({ cmd: 'move', motion: 'left' });
          } finally {
            if (depth !== null) await s.run({ cmd: 'mergeHistory', since: depth });
          }
        });
        view.current?.focus();
      },
    });
    r.register({
      id: 'insert.sectionBreak',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertSectionBreak', kind: 'nextPage' }),
    });
    r.register({
      id: 'insert.symbol',
      isEnabled: hasDoc,
      run: () => store.setState({ panel: 'symbols' }),
    });
    r.register({
      id: 'insert.icon',
      isEnabled: hasDoc,
      run: () => store.setState({ panel: 'icons' }),
    });
    r.register({
      id: 'insert.field',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'field' }),
    });
    r.register({
      id: 'insert.control',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'control' }),
    });
    // Custom XML parts and content control data binding (§15.2.4, §17.5.2.6).
    r.register({
      id: 'insert.xmlMapping',
      isEnabled: hasDoc,
      isChecked: (s) => s.panel === 'xmlMapping',
      run: (s) => store.setState({ panel: s.panel === 'xmlMapping' ? null : 'xmlMapping' }),
    });
    r.register({
      id: 'insert.signatureLine',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'signatureLine' }),
    });
    // Legacy form fields (§17.16.17) and the "filling in forms" restriction (§17.15.1.29).
    const formsLocked = (s: EditorState) =>
      !!s.edit?.protection?.enforced && s.edit.protection.edit === 'forms';
    const canDesign = (s: EditorState) => hasDoc(s) && !formsLocked(s);
    for (const [id, kind] of [
      ['insert.formText', 'text'],
      ['insert.formCheckBox', 'checkBox'],
      ['insert.formDropDown', 'dropDown'],
    ] as const) {
      r.register({ id, isEnabled: canDesign, run: () => run({ cmd: 'insertFormField', kind }) });
    }
    r.register({
      id: 'insert.formProperties',
      isEnabled: (s) => canDesign(s) && !!s.edit?.formField,
      run: () => store.setState({ dialog: 'formField' }),
    });
    r.register({
      id: 'insert.formShading',
      isEnabled: (s) => hasDoc(s) && !s.edit?.protection?.enforced,
      isChecked: (s) => hasDoc(s) && !s.edit?.formShadingOff,
      run: (s) => run({ cmd: 'setFormShading', on: !!s.edit?.formShadingOff }),
    });
    r.register({
      id: 'review.protectForms',
      isEnabled: hasDoc,
      isChecked: formsLocked,
      run: () => store.setState({ dialog: 'protectForms' }),
    });
    // SmartArt (CORE-SMART-005): the BlueSlide layout library, inline at the selection.
    r.register({
      id: 'insert.smartart',
      isEnabled: hasDoc,
      run: () =>
        setSmartArtDialog({
          mode: 'insert',
          initial: {
            layout: 'process',
            items: [1, 2, 3].map((n) => ({
              text: i18nInstance.t('slideEditor.smartart.sampleItem', { n }),
              level: 0,
            })),
            colors: 'colorful',
            style: 'fill',
          },
        }),
    });
    r.register({
      id: 'smartart.edit',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.format.smartArt,
      run: async () => {
        const r = await controller.current?.run({ cmd: 'smartArtInfo' });
        const a = r?.smartArt;
        if (a) {
          setSmartArtDialog({
            mode: 'edit',
            initial: { layout: a.layout, items: a.items, colors: a.colors, style: a.style },
          });
        }
      },
    });
    // SmartArt Design tab (CORE-SMART-004): Add Shape, Promote / Demote, Move, Right to Left,
    // text pane, Reset Graphic, Convert to shapes (a group of ordinary shapes).
    registerSmartArtTools(
      r,
      () => smartApiRef.current,
      (s) => hasDoc(s) && !!s.edit?.format.smartArt,
    );
    // Charts (CORE-CHART-007): BlueSlide's chart types, dialog and design, in the document.
    registerDocChartCommands(r, {
      t: i18nInstance.t.bind(i18nInstance),
      run: async (c) => (await controller.current?.run(c)) ?? null,
      open: (mode, initial) => setChartDialog({ mode, initial }),
      pane: { toggle: () => setChartFormatOpen((v) => !v) },
    });
    r.register({
      id: 'insert.equation',
      shortcut: 'Alt+=',
      isEnabled: hasDoc,
      // An empty place in the text to type in; where equations are not edited in place (headers,
      // notes, text boxes) the equation dialog.
      run: async () => {
        const leaving = !!store.getState().edit?.math;
        const r = await focusBack(
          controller.current?.run({
            cmd: 'mathNew',
            prompt: i18nInstance.t('equation.prompt'),
          }) ?? Promise.resolve(null),
          () => view.current?.focus(),
        );
        if (r && !r.error && !r.math && !leaving) store.setState({ dialog: 'equation' });
      },
    });
    // The equation as a building block of the Equations gallery (§17.18.15 `eq`).
    r.register({
      id: 'equation.save',
      isEnabled: (s) => hasDoc(s) && canSaveEquation(s.edit),
      run: async () => {
        if (store.getState().edit?.math) await controller.current?.run({ cmd: 'mathSelect' });
        store.setState({ dialog: 'saveBlock', saveGallery: 'eq' });
      },
    });
    r.register({
      id: 'equation.options',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'equationOptions' }),
    });
    r.register({
      id: 'equation.dialog',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'equation' }),
    });
    r.register({
      id: 'equation.linear',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.equation && !s.edit.equation.isLinear,
      run: () => run({ cmd: 'equationFormat', linear: true }),
    });
    r.register({
      id: 'equation.professional',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.equation?.isLinear,
      run: () => run({ cmd: 'equationFormat', linear: false }),
    });
    // The same for every equation of the document (CORE-MATH-011).
    for (const [id, linear] of [
      ['equation.linearAll', true],
      ['equation.professionalAll', false],
    ] as const)
      r.register({
        id,
        isEnabled: (s) => hasDoc(s) && !!s.edit?.equation,
        run: () => run({ cmd: 'equationFormat', linear, all: true }),
      });
    // The linear form that is typed and written; ordinary text in the equation.
    for (const [id, on] of [
      ['equation.unicode', false],
      ['equation.latex', true],
    ] as const)
      r.register({
        id,
        isEnabled: (s) => hasDoc(s) && !!s.edit?.equation,
        run: () => run({ cmd: 'mathLatex', on }),
      });
    r.register({
      id: 'equation.text',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.math,
      run: (s) => run({ cmd: 'mathText', on: !s.edit?.math?.text }),
    });
    // Put the caret into the equation to edit it in place (CORE-MATH-010).
    r.register({
      id: 'equation.editInPlace',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.equation && !s.edit.math,
      run: () => run({ cmd: 'mathEnter', end: true }),
    });

    // View.
    r.register({
      id: 'view.zoomIn',
      // A browser has these keys for its own zoom.
      shortcut: desktop ? 'Ctrl+=' : 'Ctrl+Alt+=',
      isEnabled: hasDoc,
      run: (s) => activeView()?.setZoom(zoomStep(s.zoom, 1)),
    });
    r.register({
      id: 'view.zoomOut',
      shortcut: desktop ? 'Ctrl+-' : undefined,
      isEnabled: hasDoc,
      run: (s) => activeView()?.setZoom(zoomStep(s.zoom, -1)),
    });
    r.register({
      id: 'view.zoomReset',
      shortcut: desktop ? 'Ctrl+0' : 'Ctrl+Alt+0',
      isEnabled: hasDoc,
      isChecked: (s) => s.zoom === 1,
      run: () => activeView()?.setZoom(1),
    });
    r.register({ id: 'view.fitWidth', isEnabled: hasDoc, run: () => activeView()?.fitWidth() });
    // View › Page Movement: vertical (the default) or side to side.
    r.register({
      id: 'view.pageMovementVertical',
      isEnabled: hasDoc,
      isChecked: (s) => !s.sideToSide,
      run: () => {
        activeView()?.setSideToSide(false);
        store.setState({ sideToSide: false });
      },
    });
    r.register({
      id: 'view.pageMovementSide',
      isEnabled: hasDoc,
      isChecked: (s) => s.sideToSide,
      run: () => {
        activeView()?.setSideToSide(true);
        store.setState({ sideToSide: true });
      },
    });
    r.register({
      id: 'view.gridlines',
      isEnabled: hasDoc,
      isChecked: (s) => s.gridlines,
      run: (s) => {
        // The grid or the guides, as the menu of the desktop has it.
        const gridlines = !s.gridlines;
        store.setState({
          gridlines,
          drawGrid: gridlines ? { ...s.drawGrid, guides: false } : s.drawGrid,
        });
      },
    });
    r.register({
      id: 'view.alignmentGuides',
      isEnabled: hasDoc,
      isChecked: (s) => s.drawGrid.guides,
      run: (s) => {
        const drawGrid = { ...s.drawGrid, guides: !s.drawGrid.guides };
        keepGrid(drawGrid);
        store.setState({ drawGrid, gridlines: s.gridlines && !drawGrid.guides });
      },
    });
    r.register({
      id: 'view.gridSettings',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'drawGrid' }),
    });
    r.register({
      id: 'view.zoomDialog',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'zoom' }),
    });
    // View › Zoom › One Page / Multiple Pages: whole pages in the window.
    r.register({
      id: 'view.onePage',
      isEnabled: hasDoc,
      run: () => activeView()?.showPagesAcross(1),
    });
    r.register({
      id: 'view.multiplePages',
      isEnabled: hasDoc,
      run: () => activeView()?.showPagesAcross(2),
    });
    // Window (CORE-UI-007): second window, split panes, side by side.
    const paged = (s: EditorState) =>
      hasDoc(s) && s.viewMode !== 'outline' && s.viewMode !== 'read';
    r.register({ id: 'window.new', run: () => windowsRef.current?.newWindow() });
    r.register({ id: 'window.arrangeAll', run: () => windowsRef.current?.arrangeAll() });
    r.register({
      id: 'window.split',
      shortcut: 'Ctrl+Alt+S',
      isEnabled: paged,
      isChecked: (s) => s.split !== null,
      run: (s) => {
        store.setState({ split: s.split === null ? SPLIT_DEFAULT : null });
        view.current?.focus();
      },
    });
    r.register({
      id: 'window.sideBySide',
      isChecked: (s) => s.sideBySide,
      run: () => windowsRef.current?.sideBySide(),
    });
    r.register({
      id: 'window.syncScroll',
      isEnabled: (s) => s.sideBySide,
      isChecked: (s) => s.sideBySide && s.syncScroll,
      run: () => windowsRef.current?.toggleSynchronous(),
    });
    r.register({
      id: 'window.resetPosition',
      isEnabled: (s) => s.sideBySide,
      run: () => windowsRef.current?.resetPosition(),
    });
    r.register({
      id: 'review.wordCount',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'wordCount' }),
    });
    r.register({
      id: 'view.collaborators',
      isChecked: (s) => s.showPeers,
      run: (s) => store.setState({ showPeers: !s.showPeers }),
    });
    r.register({
      id: 'view.toggleTheme',
      isChecked: (s) => ['dark', 'hc'].includes(getThemePref() ?? s.theme),
      // Light → dark → high contrast → light (UI-TOKENS-002).
      // From the theme shown now (`auto` is whatever the system gave).
      run: () => setThemePref(nextTheme(resolvedThemeRef.current)),
    });
    r.register({
      id: 'view.density',
      // Normal → Compact → Touch (UI-TOKENS-003), remembered per user.
      run: () => setDensity(nextDensity(getDensity())),
    });
    r.register({
      id: 'view.toggleLanguage',
      run: async (s) => {
        const next: Language = s.language === 'vi-VN' ? 'en-US' : 'vi-VN';
        await i18nInstance.changeLanguage(next);
        store.setState({ language: next });
        void controller.current?.setUiLanguage(next);
        onLanguageChangeRef.current?.(next);
      },
    });
    // Mailings: mail merge from CSV / XLSX (ECMA-376 Part 1, §17.16.5.35 MERGEFIELD).
    const mg = (s: EditorState) => s.merge;
    const hasData = (s: EditorState) => hasDoc(s) && (mg(s)?.count ?? 0) > 0;
    const toBase64 = (bytes: Uint8Array) => {
      let bin = '';
      for (let i = 0; i < bytes.length; i += 0x8000) {
        bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      return btoa(bin);
    };
    r.register({
      id: 'mailings.selectRecipients',
      isEnabled: hasDoc,
      run: async () => {
        try {
          const file = await platform.files.openFile(['.csv', '.xlsx', '.vcf', '.json']);
          if (!file) return;
          const res = await controller.current?.run({
            cmd: 'mergeData',
            name: file.name,
            base64: toBase64(file.bytes),
          });
          if (res?.merge)
            store.setState({
              panel: 'merge',
              status: {
                kind: 'info',
                key: 'merge.source',
                params: { name: res.merge.name, count: String(res.merge.count) },
              },
            });
        } catch (e) {
          fail('errors.open', e);
        }
      },
    });
    r.register({
      id: 'mailings.highlightFields',
      // On stays reachable, to turn the shading off again.
      isEnabled: (s) => hasData(s) || s.highlightFields,
      isChecked: (s) => s.highlightFields,
      run: async (s) => {
        const on = !s.highlightFields;
        const res = await controller.current?.run({ cmd: 'highlightMergeFields', on });
        if (res && !res.error) store.setState({ highlightFields: on });
        view.current?.focus();
      },
    });
    r.register({
      id: 'mailings.addressBlock',
      isEnabled: hasData,
      run: () => setMergeBlock('address'),
    });
    r.register({
      id: 'mailings.greetingLine',
      isEnabled: hasData,
      run: () => setMergeBlock('greeting'),
    });
    r.register({
      id: 'mailings.wizard',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('mergeWizard'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'mergeWizard') }),
    });
    r.register({
      id: 'mailings.checkErrors',
      isEnabled: hasData,
      run: () => setMergeCheckOpen(true),
    });
    r.register({
      id: 'mailings.matchFields',
      isEnabled: hasData,
      run: () => setMatchFieldsOpen(true),
    });
    r.register({
      id: 'mailings.insertField',
      isEnabled: hasData,
      isChecked: (s) => s.panel === 'merge',
      run: (s) => store.setState({ panel: s.panel === 'merge' ? null : 'merge' }),
    });
    r.register({
      id: 'mailings.preview',
      isEnabled: hasData,
      isChecked: (s) => mg(s)?.preview != null,
      run: (s) => run({ cmd: 'mergePreview', record: mg(s)?.preview != null ? null : 0 }),
    });
    r.register({
      id: 'mailings.nextRecord',
      isEnabled: hasData,
      run: (s) => run({ cmd: 'mergePreview', record: (mg(s)?.preview ?? -1) + 1 }),
    });
    // Mailings › Preview Results › First / Last record.
    r.register({
      id: 'mailings.firstRecord',
      isEnabled: hasData,
      run: () => run({ cmd: 'mergePreview', record: 0 }),
    });
    r.register({
      id: 'mailings.lastRecord',
      isEnabled: hasData,
      run: (s) =>
        run({ cmd: 'mergePreview', record: Math.max(0, (mg(s)?.active ?? mg(s)?.count ?? 1) - 1) }),
    });
    r.register({
      id: 'mailings.findRecipient',
      isEnabled: hasData,
      run: () => setFindRecipientOpen(true),
    });
    // Mailings › Write & Insert Fields › Update Labels: the first label's layout to all labels.
    r.register({
      id: 'mailings.updateLabels',
      isEnabled: hasData,
      run: () => run({ cmd: 'mergeUpdateLabels' }),
    });
    r.register({
      id: 'mailings.previousRecord',
      isEnabled: hasData,
      run: (s) => run({ cmd: 'mergePreview', record: Math.max(0, (mg(s)?.preview ?? 1) - 1) }),
    });
    const mergedFile = async (pdf: boolean): Promise<Uint8Array | null> => {
      const res = await controller.current?.run({ cmd: 'mergeToFile', pdf });
      return res && !res.error && res.mergeOut?.file ? fromBase64(res.mergeOut.file) : null;
    };
    r.register({
      id: 'mailings.mergeDocument',
      isEnabled: hasData,
      run: async () => {
        const bytes = await mergedFile(false);
        if (bytes) await openMerged.current(bytes);
      },
    });
    r.register({
      id: 'mailings.mergePdf',
      isEnabled: hasData,
      run: async () => {
        const bytes = await mergedFile(true);
        const name = plainName(store.getState().doc?.name ?? '');
        if (bytes) await platform.files.saveFile(bytes, `${name}.pdf`, 'application/pdf');
      },
    });
    // Extended mail merge (DOC-MERGE-001): dialogs in MergeDialogs.tsx.
    r.register({
      id: 'mailings.fromServer',
      isEnabled: (s) => hasDoc(s) && !!platform.mergeData,
      run: () => store.setState({ dialog: 'mergeProvider' }),
    });
    // Mailings › Start Mail Merge: what the document is (§17.14.22 mainDocumentType).
    const setKind = async (kind: MergeKind | null) =>
      controller.current?.run({ cmd: 'mergeSetKind', kind });
    for (const kind of ['letters', 'email', 'envelopes', 'labels', 'directory'] as const) {
      r.register({
        id: `mailings.kind.${kind}`,
        isEnabled: hasDoc,
        isChecked: (s) => s.edit?.mergeKind === kind,
        run: async () => {
          if (kind === 'envelopes') store.setState({ dialog: 'mergeEnvelope' });
          else if (kind === 'labels') store.setState({ dialog: 'mergeLabels' });
          else {
            await setKind(kind);
            // A message has no pages.
            if (kind === 'email') await r.execute('view.webLayout', store.getState());
          }
        },
      });
    }
    r.register({
      id: 'mailings.kind.normal',
      isEnabled: hasDoc,
      isChecked: (s) => hasDoc(s) && !s.edit?.mergeKind,
      run: async () => {
        const res = await setKind(null);
        if (res && !res.error) store.setState({ merge: null });
      },
    });
    r.register({
      id: 'mailings.newList',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'mergeNewList' }),
    });
    r.register({
      id: 'mailings.editRecipients',
      isEnabled: hasData,
      run: () => store.setState({ dialog: 'mergeRecipients' }),
    });
    for (const kind of RULE_KINDS) {
      r.register({
        id: `mailings.rule.${kind}`,
        isEnabled: hasData,
        run: () => {
          setRuleKind(kind);
          store.setState({ dialog: 'mergeRule' });
        },
      });
    }
    r.register({
      id: 'mailings.showRules',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'mergeRules' }),
    });
    r.register({
      id: 'mailings.envelopes',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'mergeEnvelope' }),
    });
    r.register({
      id: 'mailings.labels',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'mergeLabels' }),
    });
    const finish = (mode: FinishMode) => () => {
      setFinishMode(mode);
      store.setState({ dialog: 'mergeFinish' });
    };
    r.register({ id: 'mailings.finishDocument', isEnabled: hasData, run: finish('document') });
    // A directory is one document: it is edited, not sent or printed per recipient.
    const perRecord = (s: EditorState) => hasData(s) && s.edit?.mergeKind !== 'directory';
    r.register({ id: 'mailings.finishPrint', isEnabled: perRecord, run: finish('print') });
    r.register({ id: 'mailings.finishPdfs', isEnabled: perRecord, run: finish('pdfs') });
    r.register({
      id: 'mailings.finishEmail',
      isEnabled: perRecord,
      run: finish('email'),
    });
    // References: TOC, captions, cross-references (ECMA-376 Part 1, §17.16).
    // `selection`: F9 updates the fields in the selection only (all of them with Ctrl+A).
    const updateFieldsIn = async (selection: boolean) => {
      // ASK / FILLIN fields ask their questions first (their defaults when cancelled).
      const prompts =
        (await controller.current?.query({ cmd: 'fieldPrompts', selection }))?.fieldPrompts ?? [];
      const answers = prompts.length
        ? await new Promise<Record<string, string>>((done) => setFieldAsk({ prompts, done }))
        : {};
      return controller.current?.run({ cmd: 'updateFields', answers, selection });
    };
    askAndUpdate.current = updateFieldsIn;
    const updateFields = async (selection = false) => {
      const res = await updateFieldsIn(selection);
      if (res && !res.error)
        store.setState({
          status: {
            kind: 'info',
            key: 'references.fieldsUpdated',
            params: { count: String(res.count ?? 0) },
          },
        });
      view.current?.focus();
    };
    r.register({
      id: 'references.insertToc',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertToc' }),
    });
    // Update Table: asks what to update; the document's fields when it has no table of contents.
    r.register({
      id: 'references.updateToc',
      isEnabled: hasDoc,
      run: () => askUpdateToc(controller.current, store),
    });
    // Captions › Update Table, Index › Update Index, Table of Authorities › Update: the
    // document's fields again, while the caret is in such a table (as in word processors).
    for (const [id, kind] of [
      ['references.updateFigures', 'FIGURES'],
      ['references.updateIndex', 'INDEX'],
      ['references.updateToa', 'TOA'],
    ] as const) {
      r.register({
        id,
        isEnabled: (s) => hasDoc(s) && f(s)?.reference === kind,
        run: () => updateFields(),
      });
    }
    r.register({
      id: 'references.updateFields',
      shortcut: 'F9',
      isEnabled: hasDoc,
      run: () => updateFields(true),
    });
    // Shift+F9: the field at the caret (the selected fields) shows its code, or its result.
    r.register({
      id: 'fields.toggleOne',
      shortcut: 'Shift+F9',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'toggleFieldCodes' }),
    });
    r.register({
      id: 'fields.edit',
      isEnabled: (s) => hasDoc(s) && !!s.edit?.field,
      run: () => store.setState({ dialog: 'editField' }),
    });
    r.register({
      id: 'fields.toggleCodes',
      shortcut: 'Alt+F9',
      isEnabled: hasDoc,
      isChecked: (s) => s.fieldCodes,
      run: async () => {
        const on = !store.getState().fieldCodes;
        const res = await controller.current?.run({ cmd: 'showFieldCodes', on });
        if (res && !res.error) store.setState({ fieldCodes: on });
      },
    });
    r.register({
      id: 'fields.lock',
      shortcut: 'Ctrl+F11',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'lockFields', lock: true }),
    });
    r.register({
      id: 'fields.unlock',
      shortcut: 'Ctrl+Shift+F11',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'lockFields', lock: false }),
    });
    r.register({
      id: 'fields.unlink',
      shortcut: 'Ctrl+Shift+F9',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'unlinkFields' }),
    });
    // F11 / Shift+F11: the next / previous field is selected.
    r.register({
      id: 'fields.next',
      shortcut: 'F11',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'nextField', forward: true }),
    });
    r.register({
      id: 'fields.previous',
      shortcut: 'Shift+F11',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'nextField', forward: false }),
    });
    // Ctrl+F9: field braces — the selected text becomes the field code, else the code is typed.
    r.register({
      id: 'fields.insertBraces',
      shortcut: 'Ctrl+F9',
      isEnabled: hasDoc,
      run: async () => {
        const c = controller.current;
        if (!c) return;
        const left = await insertFieldBraces(c);
        if (left.kind === 'type') setFieldEdit({ rect: left.rect, initial: '' });
        else if (left.kind === 'dialog') store.setState({ dialog: 'fieldCode' });
        if (left.kind !== 'type') view.current?.focus();
      },
    });
    // Content controls: properties, a picture for a picture control, Alt+Down opens the list.
    r.register({
      id: 'controls.deleteItem',
      isEnabled: (s) => !!s.edit?.control?.repeating && !s.edit.control.locked,
      run: () => run({ cmd: 'deleteRepeatingItem' }),
    });
    r.register({
      id: 'controls.properties',
      isEnabled: (s) => !!s.edit?.control,
      run: () => store.setState({ dialog: 'controlProps' }),
    });
    r.register({
      id: 'controls.picture',
      isEnabled: (s) => s.edit?.control?.kind === 'picture' && !s.edit.control.locked,
      run: async () => {
        const res = await controller.current?.run({ cmd: 'selectControlContent' });
        if (res && !res.error) await r.execute('insert.image', store.getState());
      },
    });
    r.register({
      id: 'controls.openList',
      shortcut: 'Alt+ArrowDown',
      isEnabled: (s) => !!s.edit?.control && !s.edit.control.locked,
      run: (s) => {
        // The list / calendar / gallery on the control itself.
        if (dropKind(s.edit?.control)) {
          setDropOpenFor(controlKey(s.edit?.control));
          return;
        }
        const el = document.querySelector<HTMLSelectElement | HTMLInputElement>(
          '[data-testid="control-choose"], [data-testid="control-date"]',
        );
        if (!el) return;
        el.focus();
        try {
          el.showPicker();
        } catch {
          // Not allowed here (no user gesture / unsupported): the focused list still opens with
          // Alt+Down / Space.
        }
      },
    });
    r.register({
      id: 'references.insertCaption',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'caption' }),
    });
    r.register({
      id: 'references.crossReference',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'crossReference' }),
    });
    // Tables of figures, indexes, tables of authorities, note conversion (ReferenceDialogs).
    for (const [id, dialog, shortcut] of [
      ['references.noteDialog', 'footnotes'],
      ['references.tableOfFigures', 'tableOfFigures'],
      ['references.markEntry', 'markEntry', 'Alt+Shift+X'],
      ['references.insertIndex', 'insertIndex'],
      ['references.markCitation', 'markCitation', 'Alt+Shift+I'],
      ['references.insertToa', 'insertToa'],
      ['references.convertNotes', 'convertNotes'],
      ['references.customToc', 'toc'],
      ['references.markTocEntry', 'tocEntry', 'Alt+Shift+O'],
      // Citations and bibliography (CitationDialogs, CORE-CITE-001).
      ['references.insertCitation', 'insertCitation'],
      ['references.newSource', 'newSource'],
      ['references.newPlaceholder', 'newPlaceholder'],
      ['references.manageSources', 'manageSources'],
      ['references.insertBibliography', 'insertBibliography'],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: (s) => hasDoc(s) && !s.edit?.story,
        run: () => store.setState({ dialog }),
      });
    }
    // Review: track changes (ECMA-376 Part 1, §17.13.5).
    const rv = (s: EditorState) => s.review;
    r.register({
      id: 'review.convertLegacyText',
      isEnabled: hasDoc,
      run: async () => {
        const r = await controller.current?.run({ cmd: 'convertLegacyText' });
        store.setState({ legacyNotice: r?.info?.legacyConverted ?? 0 });
        view.current?.focus();
      },
    });
    r.register({
      id: 'review.spelling',
      isEnabled: hasDoc,
      isChecked: (s) => s.spellingOn,
      run: async (s) => {
        store.setState({ spellingOn: !s.spellingOn });
        await controller.current?.run({ cmd: 'setSpelling', on: !s.spellingOn });
      },
    });
    // Block (column) selection from the keyboard; Alt+drag selects one with the mouse.
    r.register({
      id: 'edit.blockSelect',
      shortcut: 'Ctrl+Shift+F8',
      isEnabled: hasDoc,
      run: () => controller.current?.startBlockSelection(),
    });
    // AutoFormat Now: the AutoFormat rules over the whole body (one undo step).
    r.register({
      id: 'format.autoFormat',
      shortcut: 'Ctrl+Alt+K',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'autoFormatDocument' }),
    });
    // Style separator: a hidden paragraph mark joining two paragraphs on one line.
    r.register({
      id: 'insert.styleSeparator',
      shortcut: 'Ctrl+Alt+Enter',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertStyleSeparator' }),
    });
    r.register({
      id: 'review.autoCorrect',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'autoCorrect' }),
    });
    // Whole-document spelling and grammar check; proofing language of the selection.
    r.register({
      id: 'review.spellingDialog',
      shortcut: 'F7',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'spellCheck' }),
    });
    r.register({
      id: 'review.language',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'language' }),
    });
    r.register({
      id: 'review.checkDocument',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'checkDocument' }),
    });
    r.register({
      id: 'review.versions',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('versions'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'versions') }),
    });
    r.register({
      id: 'review.checkAdminFormat',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'adminFormat' }),
    });
    // Nghị định 30/2020: correct every fixable deviation (one undoable edit).
    r.register({
      id: 'review.fixAdminFormat',
      isEnabled: hasDoc,
      run: async () => {
        await controller.current?.run({ cmd: 'fixAdminFormat' });
      },
    });
    r.register({
      id: 'review.grammar',
      isEnabled: hasDoc,
      isChecked: (s) => s.grammarOn,
      run: async (s) => {
        store.setState({ grammarOn: !s.grammarOn });
        await controller.current?.run({ cmd: 'setGrammar', on: !s.grammarOn });
      },
    });
    registerDictationCommands(r, {
      enabled: hasDoc,
      current: () => dictationRef.current,
    });
    registerReadAloudCommands(r, {
      enabled: hasDoc,
      begin: async () => {
        const req = await docReadRequest(
          platform.engine,
          () => view.current,
          i18nInstance.language || 'en-US',
        );
        await readAloudRef.current?.start(req);
      },
      current: () => readAloudRef.current,
    });
    // Translation (CORE-LANG-001): the selection in a pane; the whole document into a copy.
    const translateRun = async (c: EditCommand) => (await controller.current?.run(c)) ?? null;
    const documentAction: TranslateAction = {
      id: 'document',
      label: i18nInstance.t('translate.actions.document'),
      run: async ({ from, to, signal, onProgress }) => {
        const provider = platform.translation;
        if (!provider) return;
        const segments = await translateDocumentSegments(translateRun, provider, from, to, {
          signal,
          onProgress,
        });
        if (!segments.length) return i18nInstance.t('translate.done.nothing');
        // The copy: the current state saved, opened as a new untitled document, then rewritten.
        const bytes = await platform.engine.saveDocx();
        const name = translatedName(store.getState().doc?.name ?? 'document.docx', to);
        // Kept open (Cancel, or the copy failed): the original is not rewritten.
        if (!(await openFile({ bytes, name }))) return;
        await controller.current?.run({ cmd: 'translationApply', segments });
        return i18nInstance.t('translate.done.document', { name, count: segments.length });
      },
    };
    registerTranslateCommands(r, {
      enabled: hasDoc,
      actions: { document: 'review.translateDocument' },
      begin: async (_s, action) => {
        const text = await docSelectionText(translateRun);
        translateLink.open({
          source: {
            text,
            replace: async (tr) => {
              await run({ cmd: 'insertText', text: tr });
            },
            insert: async (tr) => {
              await docInsertAfter(translateRun, tr);
              view.current?.focus();
            },
          },
          actions: [{ ...documentAction, label: i18nInstance.t('translate.actions.document') }],
          autoRun: action,
        });
      },
    });
    // Thesaurus (CORE-THES-001): the pane on the word at the caret; a replacement is one
    // undoable `insertText` over the word, in its capitalisation (chosen by the pane).
    r.register({
      id: 'review.thesaurus',
      shortcut: 'Shift+F7',
      isEnabled: hasDoc,
      run: async () => {
        const w = await docWordAtCaret(translateRun);
        thesaurusRef.current?.open({
          target: {
            word: w?.word ?? '',
            replace: async (text, word) => {
              const ok = await docReplaceWord(translateRun, word, text);
              view.current?.focus();
              return ok;
            },
            insert: async (text) => {
              await run({ cmd: 'insertText', text });
            },
          },
        });
      },
    });
    // BlueAI (CORE-AI-001): the pane on a feature; results are applied from its preview only.
    registerAiCommands(r, {
      enabled: hasDoc,
      features: DOC_AI_COMMANDS,
      isOff: () => aiLink.off,
      begin: (_s, feature) =>
        aiLink.open({
          features: docAiFeatures({
            t: (key, options) => i18nInstance.t(key, options ?? {}),
            run: translateRun,
            focus: () => view.current?.focus(),
          }),
          feature,
        }),
    });
    registerTrackingCommands(r, {
      hasDoc,
      run,
      openLockDialog: () => store.setState({ dialog: 'lockTracking' }),
    });
    r.register({
      id: 'review.trackChanges',
      shortcut: 'Ctrl+Shift+E',
      isEnabled: hasDoc,
      isChecked: (s) => !!rv(s)?.trackChanges,
      run: (s) => run({ cmd: 'setTrackChanges', on: !rv(s)?.trackChanges }),
    });
    const hasRevisions = (s: EditorState) => hasDoc(s) && (rv(s)?.revisions.length ?? 0) > 0;
    r.register({
      id: 'review.accept',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'acceptRevision' }),
    });
    r.register({
      id: 'review.reject',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'rejectRevision' }),
    });
    r.register({
      id: 'review.acceptAll',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'acceptAllRevisions' }),
    });
    r.register({
      id: 'review.rejectAll',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'rejectAllRevisions' }),
    });
    // Two documents, or two reviewers' copies (`CompareDialog`).
    r.register({
      id: 'review.compare',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'compareDocuments' }),
    });
    r.register({
      id: 'review.combine',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'combineDocuments' }),
    });
    for (const shown of ['none', 'original', 'revised', 'both'] as const) {
      const value = shown === 'none' ? null : shown;
      r.register({
        id: `review.sources.${shown}`,
        isEnabled: hasDoc,
        isChecked: (s) => s.sourceDocs === value,
        run: () => store.setState({ sourceDocs: value }),
      });
    }
    r.register({
      id: 'review.next',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'nextRevision', forward: true }),
    });
    r.register({
      id: 'review.previous',
      isEnabled: hasRevisions,
      run: () => run({ cmd: 'nextRevision', forward: false }),
    });
    for (const [id, view] of [
      ['review.viewMarkup', 'markup'],
      ['review.viewFinal', 'final'],
      ['review.viewOriginal', 'original'],
    ] as const) {
      r.register({
        id,
        isEnabled: hasDoc,
        isChecked: (s) => (rv(s)?.view ?? 'markup') === view,
        run: () => run({ cmd: 'setRevisionView', view }),
      });
    }
    // Review display modes and markup options (view settings, never the document).
    const mk = (s: EditorState) => rv(s)?.markup;
    for (const [id, mode] of [
      ['review.markup.simple', 'simple'],
      ['review.markup.all', 'all'],
      ['review.markup.none', 'none'],
      ['review.markup.original', 'original'],
    ] as const) {
      r.register({
        id,
        isEnabled: hasDoc,
        isChecked: (s) => (mk(s)?.mode ?? 'all') === mode,
        run: () => run({ cmd: 'setMarkup', mode }),
      });
    }
    for (const [id, key] of [
      ['review.markup.insDel', 'insertionsDeletions'],
      ['review.markup.formatting', 'formatting'],
      ['review.markup.comments', 'comments'],
      ['review.markup.balloons', 'deletionBalloons'],
    ] as const) {
      const on = (s: EditorState) => mk(s)?.[key] ?? key !== 'deletionBalloons';
      r.register({
        id,
        isEnabled: hasDoc,
        isChecked: on,
        run: (s) => run({ cmd: 'setMarkup', [key]: !on(s) }),
      });
    }
    r.register({
      id: 'review.markup.allReviewers',
      isEnabled: hasDoc,
      isChecked: (s) => (mk(s)?.hiddenReviewers.length ?? 0) === 0,
      run: () => run({ cmd: 'setMarkup', hiddenReviewers: [] }),
    });
    r.register({
      id: 'review.reviewingPane',
      isEnabled: hasDoc,
      isChecked: (s) => s.reviewingPane !== null,
      run: (s) => store.setState({ reviewingPane: s.reviewingPane ? null : 'left' }),
    });
    r.register({
      id: 'review.reviewingPaneBottom',
      isEnabled: hasDoc,
      isChecked: (s) => s.reviewingPane === 'bottom',
      run: (s) => store.setState({ reviewingPane: s.reviewingPane === 'bottom' ? null : 'bottom' }),
    });
    r.register({
      id: 'review.pane',
      isEnabled: hasDoc,
      isChecked: (s) => s.panel === 'review',
      run: (s) => store.setState({ panel: s.panel === 'review' ? null : 'review' }),
    });
    // Comments (ECMA-376 Part 1, §17.13.4) with replies.
    const hasComments = (s: EditorState) => hasDoc(s) && (rv(s)?.comments.length ?? 0) > 0;
    // The comment whose range holds the caret (else the first one).
    const current = (s: EditorState) => {
      const list = rv(s)?.comments ?? [];
      const at = s.edit?.selection.focus;
      const le = (a: { p: number; o: number }, b: { p: number; o: number }) =>
        a.p < b.p || (a.p === b.p && a.o <= b.o);
      return (
        list.find(
          (c) => c.parent === null && at && c.start && c.end && le(c.start, at) && le(at, c.end),
        ) ?? list.find((c) => c.parent === null)
      );
    };
    r.register({
      id: 'review.newComment',
      shortcut: 'Ctrl+Alt+M',
      isEnabled: hasDoc,
      run: (s) =>
        store.setState({
          taskPanes: togglePane(s.taskPanes, 'comments', true),
          writeComment: true,
        }),
    });
    r.register({
      id: 'review.comments',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('comments'),
      run: (s) => {
        const taskPanes = togglePane(s.taskPanes, 'comments');
        store.setState({ taskPanes, writeComment: taskPanes.includes('comments') });
      },
    });
    r.register({
      id: 'review.deleteComment',
      isEnabled: hasComments,
      run: async (s) => {
        const c = current(s);
        if (c) await run({ cmd: 'deleteComment', id: c.id });
      },
    });
    for (const edit of [false, true])
      r.register({
        id: edit ? 'review.editComment' : 'review.replyComment',
        isEnabled: (s) => hasComments(s) && (!edit || current(s)?.author === rv(s)?.author),
        run: (s) => {
          const c = current(s);
          if (c) setBalloon({ id: c.id, edit, ...(menuPoint.current ?? { left: 0, top: 0 }) });
        },
      });
    r.register({
      id: 'review.deleteAllComments',
      isEnabled: hasComments,
      run: async (s) => {
        const ids = (rv(s)?.comments ?? []).map((c) => c.id);
        if (ids.length) await run({ cmd: 'deleteComments', ids });
      },
    });
    r.register({
      id: 'review.resolveComment',
      isEnabled: hasComments,
      run: async (s) => {
        const c = current(s);
        if (c) await run({ cmd: 'resolveComment', id: c.id, done: !c.done });
      },
    });
    r.register({
      id: 'review.nextComment',
      isEnabled: hasComments,
      run: () => run({ cmd: 'nextComment', forward: true }),
    });
    r.register({
      id: 'review.previousComment',
      isEnabled: hasComments,
      run: () => run({ cmd: 'nextComment', forward: false }),
    });
    // Page setup (ECMA-376 Part 1, §17.6.13 pgSz, §17.6.11 pgMar, §17.6.4 cols).
    for (const id of ['layout.margins', 'layout.size', 'layout.pageSetup']) {
      r.register({
        id,
        isEnabled: (s) => hasDoc(s) && !!f(s)?.section,
        run: () => store.setState({ dialog: 'pageSetup' }),
      });
    }
    // Columns (§17.6.4), line numbers (§17.6.8), hyphenation (§17.15.1.10), page
    // text direction (§17.6.20) and large initial letters (§17.3.1.11 framePr).
    for (const [id, dialog] of [
      ['layout.columns', 'columns'],
      ['layout.lineNumbers', 'lineNumbers'],
      ['layout.hyphenation', 'hyphenation'],
      ['layout.manualHyphen', 'manualHyphen'],
      ['layout.textDirection', 'textDirection'],
      ['insert.dropCap', 'dropCap'],
    ] as const) {
      r.register({
        id,
        isEnabled: (s) => hasDoc(s) && !!f(s)?.section,
        run: () => store.setState({ dialog }),
      });
    }
    r.register({
      id: 'layout.orientation',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.section,
      isChecked: (s) => {
        const sec = f(s)?.section;
        return !!sec && sec.width > sec.height;
      },
      run: async (s) => {
        const sec = f(s)?.section;
        if (!sec) return;
        // Swap the page size; margins turn with the page.
        await run({
          cmd: 'setPageSetup',
          scope: 'section',
          setup: {
            width: sec.height,
            height: sec.width,
            marginTop: sec.marginLeft,
            marginBottom: sec.marginRight,
            marginLeft: sec.marginBottom,
            marginRight: sec.marginTop,
            header: sec.header,
            footer: sec.footer,
            columns: sec.columns,
            columnSpace: sec.columnSpace,
          },
        });
      },
    });
    r.register({
      id: 'view.ruler',
      isChecked: (s) => s.showRuler,
      run: (s) => store.setState({ showRuler: !s.showRuler }),
    });
    // Views (DOC-VIEW-001): layouts, outline, read mode, focus, navigation pane, marks.
    const viewIds = {
      print: 'view.printLayout',
      web: 'view.webLayout',
      draft: 'view.draft',
      outline: 'view.outline',
      read: 'view.readMode',
    } as const;
    const viewKeys: Partial<Record<keyof typeof viewIds, string>> = {
      print: 'Ctrl+Alt+P',
      draft: 'Ctrl+Alt+N',
      outline: 'Ctrl+Alt+O',
    };
    for (const mode of ['print', 'web', 'draft', 'outline', 'read'] as const) {
      r.register({
        id: viewIds[mode],
        shortcut: viewKeys[mode],
        isEnabled: hasDoc,
        isChecked: (s) => s.viewMode === mode,
        run: (s) => {
          if (mode === 'read' && s.viewMode !== 'read') beforeRead.current = s.viewMode;
          store.setState({ viewMode: mode, ...(mode === 'read' ? { focusMode: false } : {}) });
          if (mode !== 'outline' && mode !== 'read') view.current?.focus();
        },
      });
    }
    // Focused reader (CORE-LANG-004): the document's text, reflowed for reading.
    r.register({
      id: 'view.focusedReader',
      isEnabled: hasDoc,
      isChecked: (s) => s.focusedReader !== null,
      run: async (s) => {
        if (s.focusedReader) {
          store.setState({ focusedReader: null });
          view.current?.focus();
          return;
        }
        readAloudRef.current?.stop();
        // With what was typed just before.
        await controller.current?.idle();
        const blocks = await docReaderBlocks(platform.engine, i18nInstance.language || 'en-US');
        store.setState({
          focusedReader: {
            blocks,
            start: readerStart(blocks, store.getState().edit?.selection.focus.p),
          },
        });
      },
    });
    r.register({
      id: 'view.focus',
      isEnabled: hasDoc,
      isChecked: (s) => s.focusMode,
      run: (s) => {
        store.setState({ focusMode: !s.focusMode });
        view.current?.focus();
      },
    });
    r.register({
      id: 'view.navigationPane',
      isEnabled: hasDoc,
      isChecked: (s) => s.navPane !== null,
      run: (s) => store.setState({ navPane: s.navPane ? null : 'headings' }),
    });
    r.register({
      id: 'view.stylesPane',
      shortcut: 'Ctrl+Alt+Shift+S',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('styles'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'styles') }),
    });
    // Style management (DOC-STYLE-001).
    r.register({
      id: 'view.styleInspector',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('styleInspector'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'styleInspector') }),
    });
    r.register({
      id: 'view.revealFormatting',
      shortcut: 'Shift+F1',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('revealFormatting'),
      run: (s) => store.setState({ taskPanes: togglePaneShown(s.taskPanes, 'revealFormatting') }),
    });
    for (const [id, kind] of [
      ['view.newStyle', 'newStyle'],
      ['view.styleOrganizer', 'organizer'],
    ] as const) {
      r.register({
        id,
        isEnabled: hasDoc,
        run: (s) => {
          store.setState({ taskPanes: togglePane(s.taskPanes, 'styles', true) });
          setStylesRequest((q) => ({ kind, n: (q?.n ?? 0) + 1 }));
        },
      });
    }
    // BlueScript pane (CORE-SCRIPT-001).
    r.register({
      id: 'script.editor',
      isEnabled: hasDoc,
      isChecked: (s) => s.taskPanes.includes('script'),
      run: (s) => store.setState({ taskPanes: togglePane(s.taskPanes, 'script') }),
    });
    // Macro VBA → BlueScript draft (CORE-SCRIPT-003): VBA is only read, never run.
    r.register({
      id: 'script.convertVba',
      isEnabled: hasDoc,
      run: (s) => {
        if (!s.taskPanes.includes('script')) {
          store.setState({ taskPanes: togglePane(s.taskPanes, 'script') });
        }
        setVbaRequest((n) => n + 1);
      },
    });
    // Macro source of the open file, read-only (CORE-VBA-002); VBA is never run.
    r.register({ id: 'script.viewMacros', isEnabled: hasDoc, run: () => showMacros() });
    // Macro recorder (CORE-SCRIPT-002): Stop opens the recorded script in the pane.
    r.register({
      id: 'script.record',
      isEnabled: hasDoc,
      isChecked: () => recorder.recording,
      run: async (s) => {
        if (!recorder.recording) {
          await recorder.start();
          view.current?.focus();
          return;
        }
        await recorder.stop();
        if (!s.taskPanes.includes('script')) {
          store.setState({ taskPanes: togglePane(s.taskPanes, 'script') });
        }
      },
    });
    r.register({
      id: 'view.formattingMarks',
      shortcut: 'Ctrl+Shift+8',
      isEnabled: hasDoc,
      isChecked: (s) => s.showMarks,
      run: async (s) => {
        store.setState({ showMarks: !s.showMarks });
        await run({ cmd: 'showFormattingMarks', on: !s.showMarks });
      },
    });
    // Outline: promote / demote / move a heading with its subordinate text (caret paragraph).
    const outlineNow = async () => {
      const s = store.getState();
      const live = s.viewMode === 'outline' || s.navPane === 'headings';
      return (
        (live ? s.outline : null) ??
        (await controller.current?.query({ cmd: 'outline' }))?.outline ??
        []
      );
    };
    const runOutline = async (c: EditCommand) => {
      await controller.current?.run(c);
      if (store.getState().viewMode !== 'outline') view.current?.focus();
    };
    const levelCommand = (id: string, shortcut: string | undefined, pick: typeof promoted) =>
      r.register({
        id,
        shortcut,
        isEnabled: (s) => hasDoc(s) && !s.edit?.story,
        run: async (s) => {
          const para = s.edit?.selection.focus.p;
          if (para === undefined) return;
          const level = pick(await outlineNow(), para);
          if (level !== undefined) await runOutline({ cmd: 'setOutlineLevel', para, level });
        },
      });
    levelCommand('outline.promote', 'Alt+Shift+ArrowLeft', promoted);
    levelCommand('outline.demote', 'Alt+Shift+ArrowRight', demoted);
    levelCommand('outline.bodyText', undefined, () => null);
    for (const [id, shortcut, up] of [
      ['outline.moveUp', 'Alt+Shift+ArrowUp', true],
      ['outline.moveDown', 'Alt+Shift+ArrowDown', false],
    ] as const) {
      r.register({
        id,
        shortcut,
        isEnabled: (s) => hasDoc(s) && !s.edit?.story,
        run: () => runOutline({ cmd: 'moveOutline', up }),
      });
    }
    // The outline view: headings down to a level, or everything.
    for (const level of [1, 2, 3, 4, 5, 6, 7, 8, 9, null])
      r.register({
        id: level ? `outline.level${level}` : 'outline.levelAll',
        shortcut: `Alt+Shift+${level ?? 'A'}`,
        isEnabled: (s) => s.viewMode === 'outline',
        isChecked: (s) => s.outlineLevel === level,
        run: () => store.setState({ outlineLevel: level }),
      });
    r.register({
      id: 'file.newFromTemplate',
      run: () => store.setState({ dialog: 'templates' }),
    });
    // Headers and footers (§17.10), page numbers (§17.16.5.44 PAGE).
    const caretPage = (s: EditorState) => s.edit?.caret?.page ?? s.page;
    for (const [id, header] of [
      ['insert.header', true],
      ['insert.footer', false],
    ] as const) {
      r.register({
        id,
        isEnabled: hasDoc,
        isChecked: (s) => s.edit?.story?.kind === (header ? 'header' : 'footer'),
        run: (s) => run({ cmd: 'editHeaderFooter', page: caretPage(s), header }),
      });
    }
    // "Link to previous" (§17.10.5) of the header/footer being edited.
    r.register({
      id: 'hf.linkToPrevious',
      isEnabled: (s) => !!s.edit?.story?.canLink,
      isChecked: (s) => !!s.edit?.story?.linked,
      run: (s) => run({ cmd: 'setHeaderLink', linked: !s.edit?.story?.linked }),
    });
    // Leave the header/footer being edited (contextual tab, CORE-UI-001).
    for (const [id, option] of [
      ['hf.differentFirst', 'titlePage'],
      ['hf.differentOddEven', 'evenAndOdd'],
    ] as const) {
      r.register({
        id,
        isEnabled: (s) => !!s.edit?.story,
        isChecked: (s) => !!s.edit?.story?.[option],
        run: (s) => run({ cmd: 'setHeaderOptions', [option]: !s.edit?.story?.[option] }),
      });
    }
    // Off: the text of the document is not shown while its header or footer is edited.
    r.register({
      id: 'hf.showText',
      isEnabled: (s) => !!s.edit?.story,
      isChecked: (s) => s.storyText,
      run: (s) => store.setState({ storyText: !s.storyText }),
    });
    r.register({
      id: 'hf.close',
      isEnabled: (s) => s.edit?.story?.kind === 'header' || s.edit?.story?.kind === 'footer',
      run: () => run({ cmd: 'closeHeaderFooter' }),
    });
    r.register({
      id: 'insert.pageNumber',
      isEnabled: hasDoc,
      run: async (s) => {
        if (!s.edit?.story)
          await run({ cmd: 'editHeaderFooter', page: caretPage(s), header: false });
        await run({ cmd: 'formatParagraph', format: { kind: 'align', align: 'Center' } });
        await run({ cmd: 'insertField', instr: 'PAGE' });
      },
    });
    r.register({
      id: 'insert.pageNumberHere',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'insertField', instr: 'PAGE' }),
    });
    r.register({
      id: 'insert.pageNumberFormat',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'pageNumbers' }),
    });
    r.register({
      id: 'insert.removePageNumbers',
      isEnabled: hasDoc,
      run: () => run({ cmd: 'removePageNumbers' }),
    });
    // Building blocks (§17.12 glossary document): save the selection, Organizer, F3.
    r.register({
      id: 'insert.saveBlock',
      shortcut: 'Alt+F3',
      isEnabled: canSaveBlock,
      run: () => store.setState({ dialog: 'saveBlock', saveGallery: null }),
    });
    // Save Selection to … Gallery: the same dialog with the gallery of the menu picked.
    for (const [id, saveGallery] of Object.entries(SAVE_COMMANDS)) {
      r.register({
        id,
        isEnabled: canSaveBlock,
        run: () => store.setState({ dialog: 'saveBlock', saveGallery }),
      });
    }
    for (const [id, header] of [
      ['insert.removeHeader', true],
      ['insert.removeFooter', false],
    ] as const) {
      r.register({
        id,
        isEnabled: hasDoc,
        run: (s) => run({ cmd: 'removeHeaderFooter', page: caretPage(s), header }),
      });
    }
    r.register({
      id: 'insert.blocksOrganizer',
      isEnabled: hasDoc,
      run: () => store.setState({ dialog: 'blocksOrganizer' }),
    });
    r.register({
      id: 'insert.autoText',
      shortcut: 'F3',
      isEnabled: (s) => hasDoc(s) && !s.edit?.story,
      run: () =>
        acceptAutoText()
          ? undefined
          : run({ cmd: 'expandAutoText', language: i18nInstance.language }),
    });
    // Footnotes and endnotes (§17.11).
    r.register({
      id: 'insert.footnote',
      shortcut: 'Ctrl+Alt+F',
      isEnabled: (s) => hasDoc(s) && !s.edit?.story,
      // The caret goes into the new footnote at the page bottom (edited in place).
      run: () => run({ cmd: 'insertNote', endnote: false, text: '' }),
    });
    r.register({
      id: 'insert.endnote',
      shortcut: 'Ctrl+Alt+D',
      isEnabled: (s) => hasDoc(s) && !s.edit?.story,
      run: () => run({ cmd: 'insertNote', endnote: true, text: '' }),
    });
    r.register({
      id: 'references.notes',
      // Open, it can be closed after the last note is gone.
      isEnabled: (s) => hasDoc(s) && (!!f(s)?.notes || s.panel === 'notes'),
      isChecked: (s) => s.panel === 'notes',
      run: (s) => store.setState({ panel: s.panel === 'notes' ? null : 'notes' }),
    });
    // From the text of a note back to its mark in the document.
    r.register({
      id: 'references.goToNote',
      isEnabled: (s) => ['footnote', 'endnote'].includes(s.edit?.story?.kind ?? ''),
      run: async (s) => {
        const at = s.edit?.story;
        const notes = (await controller.current?.query({ cmd: 'notes' }))?.notes;
        const n = notes?.find((x) => x.id === at?.note && x.endnote === (at?.kind === 'endnote'));
        await run({ cmd: 'closeHeaderFooter' });
        if (typeof n?.para !== 'number') return;
        const pos = { p: n.para, o: n.offset ?? 0 };
        await run({ cmd: 'setSelection', selection: { anchor: pos, focus: pos } });
      },
    });
    // Tables (§17.4).
    const inTable = (s: EditorState) => hasDoc(s) && !!f(s)?.table;
    const tbl = (edit: TableEdit) => run({ cmd: 'tableEdit', edit });
    const tableCmds: [string, TableEdit, ((s: EditorState) => boolean)?][] = [
      ['table.insertRowAbove', { kind: 'insertRow', below: false }],
      ['table.insertRowBelow', { kind: 'insertRow', below: true }],
      ['table.insertColumnLeft', { kind: 'insertColumn', right: false }],
      ['table.insertColumnRight', { kind: 'insertColumn', right: true }],
      ['table.deleteRow', { kind: 'deleteRow' }],
      ['table.deleteColumn', { kind: 'deleteColumn' }],
      // Cells shifted right / left (tracked as §17.13.5.4 cellIns / §17.13.5.3 cellDel).
      ['table.insertCell', { kind: 'insertCell', right: false }],
      ['table.deleteCell', { kind: 'deleteCell' }],
      ['table.deleteCellUp', { kind: 'deleteCellUp' }],
      ['table.insertCellDown', { kind: 'insertCellDown' }],
      ['table.deleteTable', { kind: 'deleteTable' }],
      ['table.mergeCells', { kind: 'mergeCells' }, (s) => inTable(s) && !!f(s)?.table?.multiCell],
      ['table.splitCell', { kind: 'splitCell' }],
      ['table.splitTable', { kind: 'splitTable' }],
      ['table.bordersAll', { kind: 'borders', preset: 'all' }],
      ['table.bordersNone', { kind: 'borders', preset: 'none' }],
      ['table.bordersOutside', { kind: 'borders', preset: 'outside' }],
      ['table.bordersInside', { kind: 'borders', preset: 'inside' }],
    ];
    for (const [id, edit, enabled] of tableCmds) {
      // Border presets draw with the Table Design pen (line style, weight, colour).
      const withPen = (): TableEdit =>
        edit.kind === 'borders' && edit.preset !== 'none'
          ? { ...edit, pen: tablePen.current }
          : edit;
      r.register({ id, isEnabled: enabled ?? inTable, run: () => tbl(withPen()) });
    }
    r.register({
      id: 'table.headerRow',
      isEnabled: inTable,
      isChecked: (s) => !!f(s)?.table?.headerRow,
      run: (s) => tbl({ kind: 'headerRow', on: !f(s)?.table?.headerRow }),
    });
    r.register({
      id: 'table.selectTable',
      shortcut: 'Alt+Num5',
      isEnabled: inTable,
      run: () => tbl({ kind: 'select', part: 'table' }),
    });
    r.register({
      id: 'table.properties',
      isEnabled: inTable,
      run: () => store.setState({ dialog: 'tableProperties' }),
    });
    // Table tools: sizes (§17.4.53 tblLayout, §17.4.81 trHeight), sort, formula
    // (§17.16.3), text direction (§17.4.72), wrapping (§17.4.58), text ↔ table.
    const toolCmds: [string, TableEdit][] = [
      ['table.distributeRows', { kind: 'distributeRows' }],
      ['table.distributeColumns', { kind: 'distributeColumns' }],
      ['table.autoFitContents', { kind: 'autoFit', mode: 'contents' }],
      ['table.autoFitWindow', { kind: 'autoFit', mode: 'window' }],
      ['table.autoFitFixed', { kind: 'autoFit', mode: 'fixed' }],
    ];
    for (const [id, edit] of toolCmds) {
      r.register({ id, isEnabled: inTable, run: () => tbl(edit) });
    }
    const dialogCmds: [string, EditorState['dialog'], (s: EditorState) => boolean][] = [
      ['table.insertCells', 'insertCells', inTable],
      ['table.deleteCells', 'deleteCells', inTable],
      ['table.sort', 'tableSort', inTable],
      ['table.textDirectionDialog', 'cellDirection', inTable],
      ['table.formula', 'tableFormula', inTable],
      ['table.toText', 'tableToText', inTable],
      ['table.fromText', 'textToTable', (s) => hasDoc(s) && !s.edit?.story],
    ];
    for (const [id, dialog, enabled] of dialogCmds) {
      r.register({ id, isEnabled: enabled, run: () => store.setState({ dialog }) });
    }
    r.register({
      id: 'table.textDirection',
      isEnabled: inTable,
      isChecked: (s) => !!f(s)?.table?.direction,
      // Horizontal → top to bottom → bottom to top → horizontal.
      run: (s) => {
        const d = f(s)?.table?.direction ?? null;
        const next = d === null || d === 'lrTb' ? 'tbRl' : d === 'tbRl' ? 'btLr' : null;
        return tbl({ kind: 'textDirection', dir: next });
      },
    });
    r.register({
      id: 'table.wrap',
      isEnabled: inTable,
      isChecked: (s) => !!f(s)?.table?.wrap,
      run: (s) => tbl({ kind: 'wrap', around: !f(s)?.table?.wrap }),
    });
    // Floating picture position (§20.4.2.3 anchor); a tracked move with track changes on.
    r.register({
      id: 'picture.position',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing?.floating,
      run: () => store.setState({ dialog: 'picturePosition' }),
    });
    r.register({
      id: 'picture.sizeDialog',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing,
      run: () => store.setState({ dialog: 'drawingSize' }),
    });
    r.register({
      id: 'picture.wrapOptions',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing,
      run: () => store.setState({ dialog: 'drawingWrap' }),
    });
    r.register({
      id: 'picture.wrapPoints',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing?.floating,
      run: () => store.setState({ pointEdit: 'wrap' }),
    });
    // Right-click › Edit Text: a shape that has no text yet gets an empty body first.
    r.register({
      id: 'shape.editText',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.shapeTools && !!s.edit?.drawing,
      run: async (s) => {
        const d = s.edit?.drawing;
        if (!d) return;
        if (!d.textBox) await run({ cmd: 'shapeAddText' });
        await run({ cmd: 'editTextBox', para: d.para, at: d.at });
      },
    });
    // The menu of a shape or picture: a file of it, the look of new shapes, the pane.
    r.register({
      id: 'shape.savePicture',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing,
      run: async () => {
        const res = await controller.current?.query({ cmd: 'objectPicture' });
        const p = res?.objectPicture;
        if (!p) return;
        const mime = p.ext === 'jpg' ? 'image/jpeg' : `image/${p.ext}`;
        const name = `${i18nInstance.t('slideFormat.picture')}.${p.ext}`;
        await platform.files.saveFile(fromBase64(p.data), name, mime);
      },
    });
    r.register({
      id: 'shape.setDefault',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.shapeTools,
      run: () => run({ cmd: 'setShapeDefault' }),
    });
    r.register({
      id: 'shape.formatPane',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.shapeTools,
      run: () => setShapeFormatOpen(true),
    });
    r.register({
      id: 'shape.editPoints',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.drawing,
      run: () => store.setState({ pointEdit: 'outline' }),
    });
    // Arrange (Layout / Picture tools): wrap, order, align, rotate the selected picture
    // (§20.4.2.3 anchor, §20.4.2.15–20.4.2.20 wrapping, relativeHeight, §20.1.7.6 xfrm).
    // They act on shapes, text boxes and groups too; what is in line with the text has no layer
    // and no alignment, and a group cannot be turned.
    const onObject = (s: EditorState) => hasDoc(s) && !!f(s)?.drawing;
    const onFloating = (s: EditorState) => hasDoc(s) && !!f(s)?.drawing?.floating;
    const canTurn = (s: EditorState) => onObject(s) && !f(s)?.groupTools;
    for (const wrap of PICTURE_WRAPS) {
      r.register({
        id: `picture.wrap.${wrap}`,
        isEnabled: onObject,
        run: () => run({ cmd: 'pictureWrap', wrap }),
      });
    }
    for (const order of ['forward', 'front', 'backward', 'back'] as const) {
      r.register({
        id: `picture.order.${order}`,
        isEnabled: onFloating,
        run: () => run({ cmd: 'pictureOrder', order }),
      });
    }
    /** The page or its margins; `null`: the objects themselves. */
    const areaFor = (s: EditorState, to: 'page' | 'margin' | 'objects', page: number) => {
      const size = s.doc?.pages[page];
      return size && to !== 'objects' ? areaOf(to, size, f(s)?.section) : null;
    };
    const arrange = async (
      objects: readonly DocObject[],
      by: (frame: NonNullable<DocObject['frame']>) => { dx: number; dy: number },
    ) => {
      await controller.current?.moveObjects(
        objects.flatMap((object) => (object.frame ? [{ object, ...by(object.frame) }] : [])),
      );
      view.current?.focus();
    };
    for (const align of PICTURE_ALIGNS) {
      r.register({
        id: `picture.align.${align}`,
        isEnabled: onFloating,
        run: (s) => {
          const picked = s.pickedObjects;
          const to = alignsTo(s.alignTo, picked.length);
          if (picked.length < 2) return run({ cmd: 'pictureAlign', align, page: to === 'page' });
          const all = around(picked.flatMap((o) => o.frame ?? []));
          return arrange(picked, (o) => alignMove(o, align, areaFor(s, to, o.page) ?? all));
        },
      });
    }
    for (const axis of ['horizontal', 'vertical'] as const) {
      r.register({
        id: `picture.distribute.${axis}`,
        isEnabled: (s) =>
          onFloating(s) && canDistribute(s.alignTo, Math.max(1, s.pickedObjects.length)),
        run: async (s) => {
          let objects = s.pickedObjects;
          if (objects.length === 0) {
            const all = (await controller.current?.query({ cmd: 'docObjects' }))?.objects ?? [];
            objects = all.filter((o) => o.selected && o.floating);
          }
          const frames = objects.flatMap((o) => o.frame ?? []);
          const first = frames[0];
          if (!first) return;
          const area = areaFor(s, alignsTo(s.alignTo, objects.length), first.page);
          const moves = distributeMoves(frames, axis, area ?? undefined);
          await arrange(objects, (f) => moves[frames.indexOf(f)]!);
        },
      });
    }
    for (const to of ['page', 'margin', 'objects'] as const) {
      r.register({
        id: `picture.alignTo.${to}`,
        isEnabled: (s) => onFloating(s) && (to !== 'objects' || s.pickedObjects.length > 1),
        isChecked: (s) => alignsTo(s.alignTo, s.pickedObjects.length) === to,
        run: () => store.setState({ alignTo: to }),
      });
    }
    // Group: the objects picked in the Selection pane; Ungroup: the group at the selection.
    const grouping = (cmd: EditCommand) =>
      void (async () => {
        const r = await controller.current?.run(cmd);
        store.setState({ pickedObjects: [] });
        if (r?.error) fail(`pictureTools.error.${r.error}`, r.error);
        view.current?.focus();
      })();
    r.register({
      id: 'arrange.group',
      isEnabled: (s) => hasDoc(s) && groupable(s.pickedObjects),
      run: (s) =>
        grouping({
          cmd: 'groupDrawings',
          at: s.pickedObjects.map((o) => [o.selection.anchor.p, o.selection.anchor.o]),
        }),
    });
    r.register({
      id: 'arrange.ungroup',
      isEnabled: (s) => hasDoc(s) && !!f(s)?.groupTools,
      run: () => grouping({ cmd: 'ungroupDrawing' }),
    });
    r.register({
      id: 'picture.rotate.right',
      isEnabled: canTurn,
      run: () => run({ cmd: 'pictureRotate', degrees: 90 }),
    });
    r.register({
      id: 'picture.rotate.left',
      isEnabled: canTurn,
      run: () => run({ cmd: 'pictureRotate', degrees: -90 }),
    });
    for (const axis of ['horizontal', 'vertical'] as const) {
      r.register({
        id: `picture.flip.${axis}`,
        isEnabled: canTurn,
        run: () => run({ cmd: 'pictureFlip', axis }),
      });
    }
    // Picture tools (CORE-PIC-001): buttons of the "Picture tools" tab.
    registerPictureCommands(
      r,
      (s) => hasDoc(s) && !!f(s)?.pictureTools,
      () => pictureHub.get(),
    );
    // Embedded / linked workbooks (CORE-EMBED-001).
    registerObjectCommands(r, hasDoc, () => objectHub.get());
    registerDocDrawCommands(r, drawHub);
    return r;
  }, [
    acceptAutoText,
    armPainter,
    pickPen,
    showMacros,
    togglePaneShown,
    platform,
    store,
    activeView,
    sampleUrl,
    openFile,
    newDocument,
    closeDocument,
    fail,
    i18nInstance,
    printLayoutPdf,
    pictureHub,
    objectHub,
    drawHub,
    recorder,
    translateLink,
    aiLink,
    armDraw,
    slots,
    showSavedName,
  ]);
  useEffect(() => {
    registryRef.current = registry;
  }, [registry]);
  /* eslint-enable react-hooks/refs */
  useEffect(() => {
    equationDialog.current = () => void registry.execute('equation.dialog', store.getState());
  }, [registry, store]);

  // Keyboard shortcuts (registry); plain typing and caret keys go through the IME textarea.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      const target = e.target as HTMLElement | null;
      // Inputs of dialogs keep their own keys (except global file shortcuts).
      // (Text boxes of panes too, e.g. the script editor's Ctrl+Space; not the document's input.)
      const inForm =
        !!target &&
        (target.tagName === 'INPUT' ||
          target.isContentEditable ||
          (target.tagName === 'TEXTAREA' && target.dataset.testid !== 'ime-input'));
      if (isContextMenuKey(e) && viewHost.current?.contains(target)) {
        e.preventDefault();
        keyMenuAt.current = Date.now();
        menuAtCaret.current();
        return;
      }
      const c = registry.match(e);
      if (!c || (inForm && !c.id.startsWith('file.') && c.id !== 'edit.find')) return;
      e.preventDefault();
      void registry.execute(c.id, store.getState());
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [registry, store]);

  // The user's keyboard shortcuts (CORE-UI-004), applied over the registry's defaults.
  const shortcuts = useCustomShortcuts({
    app: 'doc',
    registry,
    store: platform.shell,
    files: platform.files,
    commands: () =>
      shortcutCommands(ribbonTabsRef.current, registry, (id) => commandLabel(i18nInstance, id)),
    open: shortcutsShown,
    onOpenChange: setShortcutsShown,
  });
  // The user's ribbon and Quick Access Toolbar (CORE-UI-005).
  const ribbonCustom = useRibbonCustomization({
    app: 'doc',
    registry,
    store: platform.shell,
    files: platform.files,
    tabs: () => ribbonTabsRef.current,
    extraCommands: () => shortcutCommands([], registry, (id) => commandLabel(i18nInstance, id)),
    shortcuts,
    enabled: (id) => registry.isEnabled(id, store.getState()),
    run: (id) => void registry.execute(id, store.getState()),
  });

  const runCommand = useCallback(
    (c: EditCommand) => controller.current?.run(c) ?? Promise.resolve(null),
    [],
  );
  /** The search windows: their last search can be repeated without them. */
  const runFind = useCallback(
    (c: EditCommand) => {
      if (c.cmd === 'find' && c.query) {
        const find = { ...c };
        delete find.highlight;
        lastFind.current = { find, browse: true };
      }
      return runCommand(c);
    },
    [runCommand],
  );
  /** Envelopes and labels take the place of the open document, whose changes are asked about. */
  const runMain = useCallback(
    async (cmd: EditCommand) =>
      cmd.cmd === 'mergePresets' || (await mayLeave.current()) ? runCommand(cmd) : null,
    [runCommand],
  );
  const mainDone = useCallback(
    async (res: EditResult) => {
      const kind = store.getState().dialog === 'mergeEnvelope' ? 'envelopes' : 'labels';
      stored.current = null;
      await loaded(res.info);
      await runCommand({ cmd: 'mergeSetKind', kind });
    },
    [loaded, runCommand, store],
  );
  const previewChart = useCallback(
    async (d: ChartDraft) => (await runCommand(chartPreviewCommand(d, t)))?.chartPreview ?? null,
    [runCommand, t],
  );
  /** Several commands as one undo step (OK of a dialog with several pages). */
  const runSteps = useCallback(
    (cmds: EditCommand[]) =>
      controller.current?.atomic(async (s) => {
        const depth = (await s.run({ cmd: 'historyLen' }))?.count ?? null;
        for (const c of cmds) await s.run(c);
        if (depth !== null) await s.run({ cmd: 'mergeHistory', since: depth });
      }) ?? Promise.resolve(),
    [],
  );
  /** Design commands that change what Set as Default keeps, remembered as they run. */
  const runDesign = useCallback(
    (c: EditCommand) => {
      if (c.cmd === 'applyTheme') themeParts.current = {};
      else if (c.cmd === 'applyThemeParts') {
        const { colors, major, minor } = c;
        themeParts.current = {
          ...themeParts.current,
          ...(colors ? { colors } : {}),
          ...(major ? { major, minor } : {}),
        };
      }
      return runCommand(c);
    },
    [runCommand],
  );
  // The dialog of diagrams: layout thumbnails from the engine, node pictures from a file.
  const loadSmartArtPreviews = useCallback<SmartArtPreviewLoader>(
    // A query: its answer is not an edit result to apply to the view.
    async (colors, style, one) =>
      (await controller.current?.query({ cmd: 'smartArtPreviews', colors, style, ...one }))
        ?.previews ?? [],
    [],
  );
  const pickSmartArtPicture = useMemo(() => smartArtPicturePicker(platform.files), [platform]);
  // SmartArt Design tools (CORE-SMART-004): the diagram at the selection, its current shape, the
  // text pane and the live preview of a gallery choice; each action one `setSmartArt`.
  const [docSmart, setDocSmart] = useState<DocSmartArtInfo | null>(null);
  const [smartPane, setSmartPane] = useState(false);
  const [smartNode, setSmartNode] = useState<number | null>(null);
  const [smartPreview, setSmartPreview] = useState<string | null>(null);
  const onSmart = !!state.edit?.format.smartArt;
  // Off the diagram: no current shape, no preview, the pane closes.
  const [smartFor, setSmartFor] = useState(onSmart);
  if (smartFor !== onSmart) {
    setSmartFor(onSmart);
    if (!onSmart) {
      setDocSmart(null);
      setSmartPane(false);
      setSmartNode(null);
      setSmartPreview(null);
    }
  }
  useEffect(() => {
    if (!onSmart) return;
    let live = true;
    void controller.current?.query({ cmd: 'smartArtInfo' }).then((r) => {
      if (live) setDocSmart(r?.smartArt ?? null);
    });
    return () => {
      live = false;
    };
  }, [onSmart, state.edit]);
  /** A box on page `page` (points) on screen (viewport px), or null when it is not shown. */
  const pageBoxOnScreen = useCallback(
    (b: SelRect | null | undefined) => {
      const r = b ? view.current?.pageRect(b.page) : null;
      const pg = b ? store.getState().doc?.pages[b.page] : null;
      if (!b || !r || !pg || pg.width <= 0) return null;
      const k = r.width / pg.width;
      return { left: r.left + b.x * k, top: r.top + b.y * k, width: b.w * k, height: b.h * k };
    },
    [store],
  );
  /** Galleries of Shape Format and Picture Format shown on the page before they are applied. */
  const pagesOnScreen = useCallback(
    () => view.current?.scroller.getBoundingClientRect() ?? null,
    [],
  );
  const drawingPreview = useDrawingPreview({
    query: queryCommand,
    boxOnScreen: pageBoxOnScreen,
    viewport: pagesOnScreen,
    edit: state.edit,
  });
  /** The diagram's frame on screen (viewport px): where the engine laid it out. */
  const smartBox = useCallback(() => pageBoxOnScreen(docSmart?.frame), [pageBoxOnScreen, docSmart]);
  // The current shape's box (page points), marked inside the frame.
  const [smartNodeAt, setSmartNodeAt] = useState<SelRect | null>(null);
  const smartNodeBox = docSmart && smartNode !== null ? smartNodeAt : null;
  useEffect(() => {
    if (!docSmart || smartNode === null) return undefined;
    let live = true;
    void controller.current?.query({ cmd: 'smartArtNodeAt', node: smartNode }).then((r) => {
      if (live) setSmartNodeAt(r?.smartArtNode ?? null);
    });
    return () => {
      live = false;
    };
  }, [docSmart, smartNode]);
  // The frame and the current shape on screen, measured after layout and again when the page
  // scrolls or the window changes size.
  type ScreenBox = { left: number; top: number; width: number; height: number };
  const [smartScreen, setSmartScreen] = useState<{
    frame: ScreenBox | null;
    node: ScreenBox | null;
  } | null>(null);
  useEffect(() => {
    if (!docSmart) return undefined;
    let raf = 0;
    const on = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() =>
        setSmartScreen({
          frame: pageBoxOnScreen(docSmart.frame),
          node: pageBoxOnScreen(smartNodeBox),
        }),
      );
    };
    on();
    window.addEventListener('scroll', on, true);
    window.addEventListener('resize', on);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('scroll', on, true);
      window.removeEventListener('resize', on);
    };
  }, [docSmart, smartNodeBox, pageBoxOnScreen]);
  // A click on a shape inside the diagram selects that shape (the current shape of Add Shape,
  // Promote / Demote and the text pane), as in the office suites.
  useEffect(() => {
    const c = controller.current;
    if (!c) return undefined;
    c.onClicked = (e, r) => {
      if (!r?.format.smartArt) return;
      void c
        .query({ cmd: 'smartArtNodeAt', page: e.page, x: e.x, y: e.y })
        .then((n) => setSmartNode(n?.smartArtNode?.node ?? null));
    };
    return () => {
      c.onClicked = null;
    };
  });
  const latestPreview = useMemo(() => latestOnly(), []);
  const smartApplyDoc = useCallback(
    async (c: EditCommand) => {
      const r = await controller.current?.run(c);
      if (r?.error) fail('errors.smartArt', r.error);
      else if (r && 'smartArt' in r) setDocSmart(r.smartArt ?? null);
    },
    [fail],
  );
  const smartApi = useMemo<SmartArtToolsApi>(
    () => ({
      state: () => docSmart,
      node: () => smartNode,
      setNode: setSmartNode,
      apply: (patch) => smartApplyDoc({ cmd: 'setSmartArt', ...patch }),
      toShapes: async () => {
        await smartApplyDoc({ cmd: 'smartArtToShapes' });
        view.current?.focus();
      },
      paneOpen: () => smartPane,
      togglePane: () => setSmartPane((v) => !v),
      loadPreviews: loadSmartArtPreviews,
      preview: (patch) => {
        const c = controller.current;
        if (!patch || !docSmart || !c) {
          latestPreview(Promise.resolve(null), setSmartPreview);
          return;
        }
        const layout = patch.layout ?? docSmart.layout;
        latestPreview(
          c
            .query({
              cmd: 'smartArtPreviews',
              layout,
              items: docSmart.items,
              colors: patch.colors ?? docSmart.colors,
              style: patch.style ?? docSmart.style,
              rtl: docSmart.rtl,
              width: docSmart.width,
              height: docSmart.height,
            })
            .then((r) => r?.previews?.find((p) => p.layout === layout)?.svg ?? null),
          setSmartPreview,
        );
      },
    }),
    [docSmart, smartNode, smartPane, smartApplyDoc, loadSmartArtPreviews, latestPreview],
  );
  useEffect(() => {
    smartApiRef.current = smartApi;
  }, [smartApi]);
  const scriptHost = useCallback(
    () =>
      store.getState().doc
        ? docScriptHost({ run: runCommand, onEnd: () => view.current?.focus() })
        : null,
    [store, runCommand],
  );
  // Add-ins of the organisation catalogue (CORE-ADDIN-001): ribbon commands, task panes.
  // Their calls go through the BlueScript API (ADR-0012), without moving the focus.
  const addins = useAddins({
    app: 'doc',
    catalog: platform.addins,
    registry,
    host: () => (store.getState().doc ? docScriptHost({ run: runCommand }) : null),
    selection: docSelection,
    selectionKey: JSON.stringify(state.edit?.selection ?? null),
    documentKey: state.layoutVersion,
  });
  // Saved scripts on a shortcut / the Quick Access Toolbar (CORE-SCRIPT-002).
  const scriptBindings = useScriptBindings({
    app: 'doc',
    registry,
    host: scriptHost,
    recorder,
    label: (id) => t(`commands.${id}`),
    onResult: (sc, r) => {
      if (!r.ok) fail('script.boundFailed', new Error(`${sc.name}: ${r.error?.message ?? ''}`));
    },
  });
  const docProperties = useMemo<BackstagePropertiesAccess>(
    () => ({
      load: async () => (await runCommand({ cmd: 'docProperties' }))?.docProperties ?? null,
      save: async (props) =>
        (await runCommand({ cmd: 'setDocProperties', props }))?.docProperties ?? null,
    }),
    [runCommand],
  );
  const backstageCommands = useMemo(
    () => ({
      has: (id: string) => registry.has(id),
      enabled: (id: string) => registry.isEnabled(id, store.getState()),
      run: (id: string) => registry.execute(id, store.getState()),
      checked: (id: string) => registry.isChecked(id, store.getState()),
    }),
    [registry, store],
  );
  const closeBackstage = useCallback(() => setBackstage(false), [setBackstage]);
  const openPageSetup = () => {
    closeBackstage();
    void registry.execute('layout.pageSetup', store.getState());
  };
  const startFromTemplate = async (id: string, name: string) => {
    try {
      await platform.engine.init();
      if (!store.getState().doc) await platform.engine.newDocument(name);
      const r = await controller.current?.run({ cmd: 'newFromTemplate', id, name });
      if (r && !r.error) {
        stored.current = null;
        await loaded(r.info);
      }
    } catch (e) {
      fail('errors.open', e);
    }
  };
  const placeTools = useMemo(() => filePlace(platform, () => null), [platform]);
  const place = {
    ...placeTools,
    size: () => savedSize.current,
    path: () => {
      const ref = stored.current?.ref;
      return ref?.provider === 'local' && /[\\/]/.test(ref.id) ? ref.id : null;
    },
  };
  const printSetup = setupOf(state.edit?.format);
  const item = (
    id: string,
    labelKey: string,
    icon: ReactNode,
    size: 'large' | 'small' = 'large',
  ) => {
    const cmd = registry.get(id);
    const enabled = registry.isEnabled(id, state);
    return {
      id,
      label: t(labelKey),
      icon,
      size,
      enabled,
      checked: cmd?.isChecked ? registry.isChecked(id, state) : undefined,
      shortcut: cmd?.shortcut,
      tooltip: enabled || !id.startsWith('layout.') ? t(labelKey) : t('ribbon.comingLater'),
      onSelect: () => void registry.execute(id, store.getState()),
    };
  };
  const s = (id: string, key: string, icon: ReactNode) => item(id, key, icon, 'small');
  const something =
    !!state.edit &&
    (state.edit.selection.anchor.p !== state.edit.selection.focus.p ||
      state.edit.selection.anchor.o !== state.edit.selection.focus.o ||
      state.edit.rects.length > 0 ||
      !!state.edit.drawing);
  const withSelection = (i: RibbonItem): RibbonItem => ({
    ...i,
    enabled: i.enabled !== false && something,
  });
  /** A small button that shows its name while the group has room. */
  const sl = (id: string, key: string, icon: ReactNode) => ({
    ...s(id, key, icon),
    labelled: true,
  });
  /** A small button with a coloured icon of the set. */
  const tinyIcon = (id: string, key: string, icon: string) => ({
    ...s(id, key, <Icon name={icon} size={20} />),
    iconName: icon,
  });
  /** Lay a group out in two rows: the first `top` items on top, the rest below. */
  const twoRows = <T extends object>(top: number, items: T[]) =>
    items.map((it, i) => ({ ...it, row: (i < top ? 1 : 2) as 1 | 2 }));
  /** In a narrower window the group has three rows: the ids of each, in their order. */
  const narrowRows = <T extends { id: string }>(rows: [string[], string[], string[]], items: T[]) =>
    items.map((it) => {
      const row = rows.findIndex((ids) => ids.includes(it.id));
      if (row < 0) return it;
      return {
        ...it,
        compactRow: (row + 1) as 1 | 2 | 3,
        compactOrder: rows[row]?.indexOf(it.id),
      };
    });
  /** A custom ribbon control (combobox, colour picker). */
  const custom = (id: string, render: ReactNode) => ({ id, label: id, onSelect: () => {}, render });
  /** A checkable registry command shown in a review markup menu. */
  const markupEntry = (id: string, key: string) => ({
    id,
    label: t(key),
    checked: registry.isChecked(id, state),
    enabled: registry.isEnabled(id, state),
    onSelect: () => void registry.execute(id, store.getState()),
  });
  const fs = state.edit?.format;
  // Picture tools tab (CORE-PIC-001) for the picture at the selection.
  const picture = usePictureTools({
    labels: pictureTabLabels(t),
    enabled: !!state.doc && !!fs?.pictureTools,
    selectionKey: JSON.stringify(state.edit?.selection ?? null),
    // Every edit answers with a new result (a resize, its undo).
    revision: state.edit,
    // Reading the picture (info, previews) is not an edit: it keeps the paste options of a
    // picture just pasted.
    run: (c) =>
      (PICTURE_QUERIES.has(c.cmd) ? controller.current?.query(c) : controller.current?.run(c)) ??
      Promise.resolve(null),
    exec: (id) => void registry.execute(id, store.getState()),
    pickFile: () => platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.svg']),
    // SVG pictures convert to shapes (CORE-PIC-001).
    shapes: true,
    onError: (code) => fail(`pictureTools.error.${code}`, code),
    hub: pictureHub,
  });
  // Embedded / linked workbooks (CORE-EMBED-001): insert dialog, editing grid, update links.
  const objects = useObjectTools({
    labels: objectToolsLabels(t),
    run: (c) => controller.current?.run(c) ?? Promise.resolve(null),
    ...objectPlatform(platform),
    onError: (code) =>
      store.setState({
        status: { kind: 'error', key: `objectTools.error.${code}`, message: code },
      }),
    onUpdated: (count) =>
      store.setState({
        status: { kind: 'info', key: 'objectTools.updated', params: { count: String(count) } },
      }),
    hub: objectHub,
  });
  // SmartArt tab (CORE-SMART-005) for the diagram at the selection.
  const smartArtTab: RibbonTab[] = fs?.smartArt
    ? [
        {
          id: 'smartart',
          context: 'smartArt',
          label: t('slideEditor.smartart.tab'),
          groups: [
            // The tools read the controller only when a button is used, not while drawing.
            // eslint-disable-next-line react-hooks/refs
            ...smartArtDesignGroups({
              api: smartApi,
              labels: smartArtDesignLabels(t).design,
              // Labels are translated already.
              mk: (id, label, icon, size) => ({
                ...item(id, id, icon, size),
                label,
                tooltip: label,
              }),
            }),
            {
              id: 'smartartEdit',
              label: t('slideEditor.smartart.group'),
              items: [
                item('smartart.edit', 'slideEditor.smartart.design.edit', <Pencil size={ICON} />),
              ],
            },
          ],
        },
      ]
    : [];
  // Status bar: proofing language of the selection (§17.3.2.20 lang).
  // Text without a language of its own is in the editing language, as the desktop word
  // processor shows it: here the language of the interface.
  const shownLang = fs?.lang || i18nInstance.language;
  const languageLabel = shownLang
    ? (PROOF_LANGUAGES as readonly string[]).includes(shownLang)
      ? t(`spell.lang.${shownLang}`)
      : shownLang
    : t('spell.lang.none');
  /** Engine queries of dialogs (they change neither the document nor the selection). */
  const queryDoc = useCallback(
    (c: EditCommand) => controller.current?.query(c) ?? Promise.resolve(null),
    [],
  );
  // View › Window (CORE-UI-007): the other windows, side by side, New Window.
  const windowTools = useWindowTools({
    platform,
    app: 'doc',
    title: state.doc?.name ?? '',
    scroller: () => view.current?.scroller ?? null,
    getFile: async () => {
      const d = store.getState().doc;
      if (!d) return null;
      return {
        bytes: await platform.engine.saveDocx(),
        name: `${d.name.replace(/\.[^.]+$/, '')}.docx`,
      };
    },
    notify: (text) =>
      store.setState({ status: { kind: 'info', key: 'windows.message', params: { text } } }),
    t,
  });
  useEffect(() => {
    windowsRef.current = windowTools;
  });
  const sideBySide = !!windowTools.paired;
  useEffect(() => {
    store.setState({ sideBySide, syncScroll: windowTools.synchronous });
  }, [store, sideBySide, windowTools.synchronous]);

  // Status bar (CORE-UI-007): the user's items; words of the selection; Caps Lock.
  const statusBar = useStatusBarPrefs(platform.shell, 'doc');
  const [selectionWords, setSelectionWords] = useState<number | null>(null);
  const selection = state.edit?.selection;
  const hasSelection =
    !!selection &&
    (selection.anchor.p !== selection.focus.p || selection.anchor.o !== selection.focus.o);
  // The accessibility checker's state in the status bar; a click opens it.
  const [checkTab, setCheckTab] = useState<CheckTab>();
  const accessibility = useAccessibilityState({
    check: async () =>
      statusIssues((await controller.current?.query({ cmd: 'inspect' }))?.inspection),
    revision: state.layoutVersion,
    document: documentSeq,
    enabled: !!state.doc && statusBar.shown('accessibility'),
  });
  const wordsShown = statusBar.shown('words');
  const { countNotes } = state;
  useEffect(() => {
    if (!hasSelection || !wordsShown) return;
    let live = true;
    const timer = setTimeout(() => {
      void controller.current?.query({ cmd: 'wordCount', notes: countNotes }).then((r) => {
        if (live) setSelectionWords(r?.wordCount?.selection?.words ?? null);
      });
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [hasSelection, wordsShown, selection, state.layoutVersion, countNotes]);
  const [capsLock, setCapsLock] = useState(false);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => setCapsLock(e.getModifierState?.('CapsLock') ?? false);
    window.addEventListener('keydown', onKey);
    window.addEventListener('keyup', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('keyup', onKey);
    };
  }, []);
  const navOpen = !!state.navPane && !!state.doc && !state.focusMode;
  // Status bar texts (also the current values in its "customise" checklist).
  const wordTotal = (state.doc?.wordCount ?? 0) + (countNotes ? (state.doc?.wordsBeside ?? 0) : 0);
  const statusValues: Record<string, string | undefined> = state.doc
    ? {
        page: t('status.page', { current: state.page + 1, total: state.doc.pageCount }),
        words:
          hasSelection && selectionWords !== null
            ? t('statusBar.wordsSelected', { selected: selectionWords, count: wordTotal })
            : t('status.words', { count: wordTotal }),
        proofing:
          state.proofErrors === null
            ? undefined
            : state.proofErrors > 0
              ? t('statusBar.proofingErrors')
              : t('statusBar.proofingClean'),
        language: languageLabel,
        trackChanges: t(
          state.review?.trackChanges ? 'statusBar.trackChangesOn' : 'statusBar.trackChangesOff',
        ),
        capsLock: capsLock ? t('statusBar.on') : t('statusBar.off'),
        overtype: t(state.overtype ? 'statusBar.overtype' : 'statusBar.insert'),
        zoom: t('status.zoom', { value: Math.round(state.zoom * 100) }),
      }
    : {};
  const noDoc = !state.doc;
  const focusDoc = () => view.current?.focus();
  /** Chart Design gallery of the selected chart (CORE-CHART-007), loaded when a menu opens. */
  // The loader only dereferences the controller ref when a menu opens, never during render.
  // eslint-disable-next-line react-hooks/refs
  const chartGallery = docGalleryLoader(runCommand);
  // The table lines, handles and ruler markers of the views with a page (or strip) to edit.
  const framesOn =
    !!state.doc &&
    (state.viewMode === 'print' || state.viewMode === 'web') &&
    !state.drawTool &&
    !state.security?.readOnly;
  const edited = state.edit;
  const caretInTable = !!fs?.table;
  const caretTable = framesOn && caretInTable ? tableAtCaret : null;
  useEffect(() => {
    const page = edited?.caret?.page ?? edited?.rects[0]?.page;
    if (!framesOn || !caretInTable || page === undefined) return undefined;
    let live = true;
    void queryCommand({ cmd: 'tableFrame', page }).then((r) => {
      const next = r?.tableFrame ?? null;
      if (live)
        setTableAtCaret((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
    });
    return () => {
      live = false;
    };
  }, [edited, framesOn, caretInTable, queryCommand]);
  const runInTable = (frame: TableFrame, cmds: EditCommand[]) => {
    const at = { p: frame.para, o: 0 };
    const own = caretTable?.cells[0] && frame === caretTable;
    return runSteps(
      own ? cmds : [{ cmd: 'setSelection', selection: { anchor: at, focus: at } }, ...cmds],
    ).then(focusDoc);
  };
  useThemeSource(
    useCallback(
      () =>
        controller.current?.run({ cmd: 'design' }).then((r) => r?.design) ?? Promise.resolve(null),
      [],
    ),
  );
  const runFocus = (c: EditCommand) =>
    focusBack(controller.current?.run(c) ?? Promise.resolve(null), focusDoc);
  // The blocks a gallery control offers (§17.5.2 docPartGallery / docPartCategory), loaded
  // when its list opens; "Quick Parts" and the other ribbon galleries by their group.
  // The list is open while the caret stays in the control it was opened for.
  const dropOpen = dropOpenFor !== null && dropOpenFor === controlKey(state.edit?.control);
  const setDropOpen = (o: boolean) =>
    setDropOpenFor(o ? controlKey(store.getState().edit?.control) : null);
  const galleryControl = state.edit?.control?.kind === 'buildingBlockGallery';
  const galleryName = state.edit?.control?.gallery ?? '';
  const galleryCategory = state.edit?.control?.category ?? '';
  useEffect(() => {
    if (!dropOpen || !galleryControl) return;
    const language = i18nInstance.language;
    void controller.current?.query({ cmd: 'buildingBlocks', language }).then((r) => {
      const list = r?.blocks?.list ?? [];
      const groups: Record<string, Parameters<typeof blocksOfGroup>[1]> = {
        'quick parts': 'quickParts',
        autotext: 'quickParts',
        headers: 'header',
        footers: 'footer',
        'page numbers': 'pageNumber',
        'cover pages': 'coverPage',
        'text boxes': 'textBox',
        tables: 'table',
      };
      const group = groups[galleryName.toLowerCase()];
      let blocks = group
        ? blocksOfGroup(list, group)
        : list.filter((b) => b.gallery === galleryName);
      const inCategory = blocks.filter((b) => b.category === galleryCategory);
      if (galleryCategory && inCategory.length) blocks = inCategory;
      setGalleryBlocks(
        blocks.map((b) => ({ key: b.key, name: blockLabel(b, (k) => i18nInstance.t(k)) })),
      );
    });
  }, [dropOpen, galleryControl, galleryName, galleryCategory, i18nInstance, i18nInstance.language]);
  const scrollerOf = () => view.current?.scroller;
  /** Client rectangle of a rectangle of a page (points), for overlays on the document. */
  const toClient: ToClient = (r) => {
    const v = view.current;
    const page = v?.pageRect(r.page);
    if (!v || !page) return null;
    const k = v.pxPerPoint;
    return { left: page.left + r.x * k, top: page.top + r.y * k, width: r.w * k, height: r.h * k };
  };
  /** Insert a field; an ASK / FILLIN field asks its question at once (§17.16.5.4, §17.16.5.20). */
  const insertFieldAsking = async (instr: string) => {
    const res = await controller.current?.run({ cmd: 'insertField', instr });
    const kind = instr.trim().split(/\s+/)[0]?.toUpperCase();
    if (res && !res.error && (kind === 'ASK' || kind === 'FILLIN'))
      await askAndUpdate.current?.(true);
    focusDoc();
  };
  /** The code typed in place after Ctrl+F9; F9 updates the field so it shows its result. */
  const commitFieldCode = async (code: string, update: boolean) => {
    setFieldEdit(null);
    const c = controller.current;
    if (!c) return;
    await c.run({ cmd: 'setFieldCode', instr: code });
    if (update) await askAndUpdate.current?.(true);
    // The caret just after the field.
    const sel = store.getState().edit?.selection;
    if (sel) {
      const end =
        sel.anchor.p > sel.focus.p || (sel.anchor.p === sel.focus.p && sel.anchor.o > sel.focus.o)
          ? sel.anchor
          : sel.focus;
      await c.run({ cmd: 'setSelection', selection: { anchor: end, focus: end } });
    }
    focusDoc();
  };
  /** A list item, a date or a building block picked on the control (its drop-down). */
  const pickInControl = async (v: string) => {
    setDropOpen(false);
    const c = controller.current;
    const control = store.getState().edit?.control;
    if (!c || !control) return;
    if (control.kind === 'buildingBlockGallery') {
      await c.run({ cmd: 'selectControlContent' });
      await c.run({ cmd: 'insertBuildingBlock', key: v });
    } else {
      await c.run({ cmd: 'setControlValue', value: v });
    }
    focusDoc();
  };
  /** Page whose header / footer a gallery block replaces: the caret's. */
  const blockPage = state.edit?.caret?.page ?? state.page;
  /** A registry command at the bottom of a building block gallery. */
  const blockAction = (id: string, key: string) => ({
    id,
    label: t(key),
    disabled: !registry.isEnabled(id, state),
    onSelect: () => void registry.execute(id, store.getState()),
  });
  // Chart Design tab (CORE-CHART-007) for the chart at the selection; its callbacks only run
  // engine commands when a control is used, never during render.
  const chartTabs = docChartTabs({
    t,
    item,
    icons: {
      edit: <Pencil size={ICON} />,
      changeType: <ChartColumn size={ICON} />,
      types: {
        column: <ChartColumn size={SMALL} />,
        bar: <ChartBar size={SMALL} />,
        line: <ChartLine size={SMALL} />,
        area: <ChartArea size={SMALL} />,
        pie: <ChartPie size={SMALL} />,
      },
      wrap: <WrapText size={SMALL} />,
    },
    shown: !!fs?.chart,
    load: chartGallery,
    apply: (spec) => void runCommand({ cmd: 'setChart', ...spec }),
    onSaveTemplate: () => setChartTemplateOpen(true),
    elements: {
      info: state.edit?.chart?.elements,
      run: (id) => void registry.execute(id, store.getState()),
      paneOpen: chartFormatOpen,
    },
  });
  const fillShapeWithPicture = () =>
    void (async () => {
      try {
        const file = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif']);
        if (file) await runFocus({ cmd: 'shapePictureFill', data: toBase64(file.bytes) });
      } catch (e) {
        fail('errors.open', e);
      }
    })();
  /** Review › Compare: the result in the open document or in a new one. */
  const compareDocuments = async (r: CompareRequest) => {
    const file = async (s: CompareSide): Promise<CompareFile> =>
      s === 'open'
        ? {
            name: `${(state.doc?.name ?? 'document').replace(/\.[^.]+$/, '')}.docx`,
            bytes: await platform.engine.saveDocx(),
          }
        : s;
    try {
      const base = baseOf(r);
      const other = await file(base === r.original ? r.revised : r.original);
      // Kept open (Cancel): nothing is compared.
      if (r.target === 'new') {
        const { bytes, name } = await file(base);
        const dot = name.lastIndexOf('.');
        const title = t('compareDocs.resultName', { name: name.slice(0, dot) });
        if (!(await openFile({ bytes, name: `${title}${name.slice(dot)}` }))) return;
      } else if (base !== 'open' && !(await openFile(base))) return;
      const source = { name: other.name, base64: bytesToBase64(other.bytes) };
      await runCommand(
        r.mode === 'compare'
          ? {
              cmd: 'compareWith',
              ...source,
              ...(r.author ? { author: r.author } : {}),
              ignore: r.ignore,
              characters: r.characters,
              revised: base === r.original,
            }
          : {
              cmd: 'combineWith',
              ...source,
              ...(base === r.original
                ? { author: r.originalAuthor, otherAuthor: r.author }
                : { author: r.author, otherAuthor: r.originalAuthor }),
            },
      );
      if (r.target === 'new') store.setState({ sourceDocs: 'both' });
    } catch (e) {
      fail('errors.open', e);
    }
  };
  /** Quick Parts ▾ of the Insert and the Header & Footer tabs. */
  const quickPartActions = [
    blockAction('insert.field', 'commands.insert.field'),
    blockAction('insert.autoText', 'commands.insert.autoText'),
    blockAction('insert.saveAutoText', 'commands.insert.saveAutoText'),
    blockAction('insert.saveBlock', 'commands.insert.saveBlock'),
    blockAction('insert.blocksOrganizer', 'commands.insert.blocksOrganizer'),
  ];
  const quickParts = (
    <BlockGalleryMenu
      groups={QUICK_PART_GROUPS}
      label={t('docRibbon.quickParts')}
      icon={<Icon name="doc.quickParts" size={20} />}
      iconOnly
      testId="building-blocks"
      disabled={noDoc}
      run={runFocus}
      query={queryCommand}
      page={blockPage}
      properties
      actions={quickPartActions}
    />
  );
  /** A click or a drag on the page draws the shape. */
  const insertShape = (id: string) => {
    armDraw(shapeTool(id));
    focusDoc();
  };
  /** Header & Footer › Previous / Next: the nearest page showing another header or footer. */
  const stepStory = async (by: 1 | -1) => {
    const from = store.getState().edit?.story;
    if (!from) return;
    const header = from.kind === 'header';
    const count = store.getState().doc?.pageCount ?? 0;
    const found = await controller.current?.atomic(async (s) => {
      for (let page = from.page + by; page >= 0 && page < count; page += by) {
        const at = (await s.run({ cmd: 'editHeaderFooter', page, header }))?.story;
        if (at && (at.section !== from.section || at.variant !== from.variant)) return true;
      }
      await s.run({ cmd: 'editHeaderFooter', page: from.page, header });
      return false;
    });
    if (!found) store.setState({ status: { kind: 'info', key: 'docRibbon.hf.noStep' } });
    view.current?.focus();
  };
  const recordButton = (id: string, icon: ReactNode) => (
    <button
      type="button"
      data-command={id}
      title={t(`commands.${id}`)}
      aria-label={t(`commands.${id}`)}
      disabled={!registry.isEnabled(id, state)}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => void registry.execute(id, store.getState())}
    >
      {icon}
    </button>
  );
  const headerActions = [
    blockAction('insert.header', 'blocks.menu.editHeader'),
    blockAction('insert.removeHeader', 'commands.insert.removeHeader'),
    blockAction('insert.saveHeader', 'commands.insert.saveHeader'),
  ];
  const footerActions = [
    blockAction('insert.footer', 'blocks.menu.editFooter'),
    blockAction('insert.removeFooter', 'commands.insert.removeFooter'),
    blockAction('insert.saveFooter', 'commands.insert.saveFooter'),
  ];
  const pageNumberActions = [
    blockAction('insert.pageNumberFormat', 'commands.insert.pageNumberFormat'),
    blockAction('insert.removePageNumbers', 'commands.insert.removePageNumbers'),
  ];
  const numberAtCaret = (parts: NumberPart[]) => {
    void controller.current
      ?.atomic(async (s) => {
        for (const p of parts)
          await s.run(
            'text' in p
              ? { cmd: 'insertText', text: p.text }
              : { cmd: 'insertField', instr: p.field },
          );
      })
      .then(() => activeView()?.focus());
  };
  const headerGalleries: RibbonItem[] = [
    // The icon of the folded group.
    {
      ...custom(
        'insert.headerGallery',
        <BlockGalleryMenu
          groups={['header']}
          label={t('commands.insert.header')}
          icon={<Icon name="insert.header" size={20} />}
          testId="header-gallery"
          disabled={noDoc}
          run={runFocus}
          query={queryCommand}
          page={blockPage}
          actions={headerActions}
        />,
      ),
      iconName: 'insert.header',
    },
    custom(
      'insert.footerGallery',
      <BlockGalleryMenu
        groups={['footer']}
        label={t('commands.insert.footer')}
        icon={<Icon name="insert.footer" size={20} />}
        testId="footer-gallery"
        disabled={noDoc}
        run={runFocus}
        query={queryCommand}
        page={blockPage}
        actions={footerActions}
      />,
    ),
    custom(
      'insert.pageNumberGallery',
      <PageNumberMenu
        label={t('commands.insert.pageNumber')}
        icon={<Icon name="insert.pageNumber" size={20} />}
        disabled={noDoc}
        run={runFocus}
        query={queryCommand}
        page={blockPage}
        actions={pageNumberActions}
        onCurrent={numberAtCaret}
      />,
    ),
  ];
  // Hand drawing on the pages (Draw tab, CORE-INK-001).
  const draw = useDocDraw({
    t,
    hub: drawHub,
    enabled:
      app === 'doc' &&
      !!state.doc &&
      state.viewMode === 'print' &&
      !state.edit?.story &&
      !state.security?.readOnly,
    document: state.doc ? documentSeq : null,
    pages: state.doc?.pages ?? NO_PAGES,
    page: state.page,
    zoom: state.zoom,
    revision: state.layoutVersion,
    views: drawViews,
    run: runCommand,
    read: queryCommand,
    onTool: () => controller.current?.cancelDraw(),
    focus: () => activeView()?.focus(),
    notify: (key, params) => store.setState({ status: { kind: 'info', key, params } }),
  });
  /** What the Design … View tabs are built from (docRibbonTabs.tsx). */
  const setListLevel = (level: number | null) =>
    void runFocus({ cmd: 'formatParagraph', format: { kind: 'listLevel', level } });
  const listEntries = (ids: string[]) =>
    ids.map((id) => {
      const it = item(id, `commands.${id}`, null);
      return { id, label: it.label, enabled: it.enabled !== false, onSelect: it.onSelect };
    });
  const docRibbon: DocRibbonContext = {
    liveCheck: {
      on: statusBar.shown('accessibility'),
      toggle: () => statusBar.toggle('accessibility'),
    },
    t,
    item,
    markupEntry,
    state,
    run: runCommand,
    runFocus,
    query: queryCommand,
    runCite: async (cmd) => {
      const r = await runFocus(cmd);
      if (r?.error) fail(citeErrorKey(r.error), r.error);
      return r;
    },
    runDesign,
    exec: (id) => void registry.execute(id, store.getState()),
    canGroup: groupable(state.pickedObjects),
    onStyleSet: (id) => {
      // Remembered for Set as Default (the design state does not report it).
      documentStyleSet.current = id;
    },
    onNoteStep: (step) => {
      void (async () => {
        // One unit of the queue: text typed meanwhile goes to the note's mark.
        const found = await controller.current?.atomic(async (s) => {
          const r = await s.query({ cmd: 'notes' });
          const pos = r ? noteTarget(r.notes ?? [], step, r.selection.focus) : null;
          if (pos) await s.run({ cmd: 'setSelection', selection: { anchor: pos, focus: pos } });
          return r ? !!pos : null;
        });
        if (found === false) store.setState({ status: { kind: 'info', key: 'nextNote.none' } });
        view.current?.focus();
      })();
    },
    windows: {
      title: state.doc?.name ?? '',
      peers: windowTools.peers,
      switchTo: windowTools.switchTo,
    },
    density,
  };
  // The callbacks of the context read refs when a command runs, never while rendering.
  /* eslint-disable react-hooks/refs */
  const review = reviewTab(docRibbon);
  // Equation and embedded object tabs (CORE-UI-008); the object tab comes before the picture
  // tab its preview also shows, so selecting an object activates it.
  const objectTabs = docObjectTabs(t, item, docObjectContexts(state.edit), () =>
    equationTab(docRibbon),
  );
  const docTabs = {
    design: designTab(docRibbon),
    layout: layoutTab(docRibbon, arrangeGroup(docRibbon, 'arrange', true)),
    references: referencesTab(docRibbon),
    review: { ...review, groups: [...review.groups, inkGroup(docRibbon)] },
    draw: docDrawTab(docRibbon, draw.state),
    view: viewTab(docRibbon),
    searchOnly: searchOnlyTab(docRibbon),
  };
  const pictureTab: RibbonTab[] = picture.tab
    ? [
        {
          ...picture.tab,
          label: t('docRibbon.pictureFormat'),
          groups: pictureTabGroups(docRibbon, {
            info: picture.info,
            panels: picture.panels,
            artistic: async () =>
              (await queryCommand({ cmd: 'pictureArtisticPreviews', size: 96 }))?.picture
                ?.previews ?? null,
            onResize: (width, height) => void runFocus({ cmd: 'pictureSize', width, height }),
            preview: drawingPreview.show,
          }),
        },
      ]
    : [];
  const tableTabs: RibbonTab[] = fs?.table
    ? [
        tableDesignTab(docRibbon, {
          ...tableLook,
          pen: tablePenState,
          onPen: pickPen,
        }),
        tableLayoutTab(docRibbon),
      ]
    : [];
  // A shape, a text box or a group of them at the selection.
  const shapeTabs: RibbonTab[] =
    (fs?.shapeTools || fs?.groupTools) && !fs.smartArt && !fs.chart
      ? [
          shapeTab(docRibbon, {
            onShape: insertShape,
            preview: drawingPreview.show,
            onPictureFill: fillShapeWithPicture,
            loadWarps: async () =>
              (await queryCommand({ cmd: 'textWarpPreviews' }))?.textWarps ?? [],
            loadPatterns: async () =>
              (await queryCommand({ cmd: 'patternFills' }))?.patternFills ?? null,
            steps: (cmds) => void runFocus({ cmd: 'drawingSteps', steps: cmds }),
          }),
        ]
      : [];
  // Header & Footer (CORE-UI-001) while a header or footer is edited.
  const storyKind = state.edit?.story?.kind;
  /** The galleries under large buttons, as the reference shows them on this tab only. */
  const large = (
    id: string,
    label: string,
    iconName: string,
    menuContent: RibbonItem['menuContent'],
  ): RibbonItem => ({
    id,
    label,
    iconName,
    size: 'large',
    enabled: !noDoc,
    menuOnly: true,
    menuContent,
    onSelect: () => undefined,
  });
  const headerFooterTabs: RibbonTab[] =
    storyKind === 'header' || storyKind === 'footer'
      ? [
          headerFooterTab(docRibbon, {
            galleries: [
              ...(['header', 'footer'] as const).map((group) =>
                large(
                  `insert.${group}Gallery`,
                  t(`commands.insert.${group}`),
                  `insert.${group}`,
                  (close) => (
                    <BlockGalleryPanel
                      groups={[group]}
                      run={runFocus}
                      query={queryCommand}
                      page={blockPage}
                      actions={group === 'header' ? headerActions : footerActions}
                      close={close}
                    />
                  ),
                ),
              ),
              large(
                'insert.pageNumberGallery',
                t('commands.insert.pageNumber'),
                'insert.pageNumber',
                (close) => (
                  <PageNumberPanel
                    run={runFocus}
                    query={queryCommand}
                    page={blockPage}
                    actions={pageNumberActions}
                    onCurrent={numberAtCaret}
                    close={close}
                  />
                ),
              ),
            ],
            quickParts: large(
              'hf.quickParts',
              t('docRibbon.quickParts'),
              'doc.quickParts',
              (close) => (
                <BlockGalleryPanel
                  groups={QUICK_PART_GROUPS}
                  run={runFocus}
                  query={queryCommand}
                  page={blockPage}
                  properties
                  actions={quickPartActions}
                  close={close}
                />
              ),
            ),
            onStep: (by) => void stepStory(by),
          }),
        ]
      : [];
  const mailings = mailingsTab(docRibbon, {
    rules: RULE_KINDS,
    record: (
      <div className={contextStyles.records}>
        {recordButton('mailings.firstRecord', <ChevronsLeft size={SMALL} />)}
        {recordButton('mailings.previousRecord', <ChevronLeft size={SMALL} />)}
        <input
          type="number"
          min={1}
          max={state.merge?.active ?? state.merge?.count ?? 1}
          className={styles.recordBox}
          data-testid="merge-record"
          aria-label={t('commands.mailings.goToRecord')}
          disabled={state.merge?.preview == null}
          value={state.merge?.preview == null ? '' : state.merge.preview + 1}
          onChange={(e) => {
            const n = Number(e.target.value);
            if (Number.isInteger(n) && n >= 1) {
              void runCommand({ cmd: 'mergePreview', record: n - 1 });
            }
          }}
        />
        {recordButton('mailings.nextRecord', <ChevronRight size={SMALL} />)}
        {recordButton('mailings.lastRecord', <ChevronsRight size={SMALL} />)}
      </div>
    ),
  });
  /* eslint-enable react-hooks/refs */
  const contextTabs = [
    ...tableTabs,
    ...objectTabs,
    ...pictureTab,
    ...shapeTabs,
    ...smartArtTab,
    ...chartTabs,
    ...headerFooterTabs,
  ];

  const tabs: RibbonTab[] = withOnlineRow([
    {
      id: 'file',
      label: t('ribbon.tabs.file'),
      groups: [
        {
          id: 'document',
          label: t('ribbon.groups.document'),
          items: [
            item('file.new', 'commands.file.new', <FilePlus size={ICON} />),
            item(
              'file.newFromTemplate',
              'commands.file.newFromTemplate',
              <LayoutTemplate size={ICON} />,
            ),
            item('file.open', 'commands.file.open', <FolderOpen size={ICON} />),
            item('file.save', 'commands.file.save', <Save size={ICON} />),
            item('file.saveAs', 'commands.file.saveAs', <Save size={ICON} />),
            item('file.editTemplate', 'fileVariants.editTemplate', <LayoutTemplate size={ICON} />),
            item('review.savePassword', 'commands.review.savePassword', <Lock size={ICON} />),
            item('file.openSample', 'commands.file.openSample', <FileText size={ICON} />),
          ],
        },
        {
          id: 'output',
          label: t('ribbon.groups.output'),
          items: [
            item('file.exportPdf', 'commands.file.exportPdf', <FileDown size={ICON} />),
            item(
              'file.exportPdfOptions',
              'commands.file.exportPdfOptions',
              <FileDown size={ICON} />,
            ),
            item('file.print', 'commands.file.print', <Printer size={ICON} />),
            ...(registry.has('file.checkUpdates')
              ? [
                  item(
                    'file.checkUpdates',
                    'commands.file.checkUpdates',
                    <RefreshCw size={ICON} />,
                    'small',
                  ),
                ]
              : []),
          ],
        },
        {
          id: 'protect',
          label: t('protect.group'),
          items: [
            item('file.protect', 'protect.cmd.protect', <Lock size={ICON} />),
            item(
              'review.nextEditableRegion',
              'protect.cmd.nextRegion',
              <ShieldCheck size={ICON} />,
              'small',
            ),
            item(
              'review.showEditableRegions',
              'protect.cmd.showRegions',
              <ShieldCheck size={ICON} />,
              'small',
            ),
          ],
        },
        {
          id: 'signature',
          label: t('ribbon.groups.signature'),
          items: [
            item('file.sign', 'commands.file.sign', <Signature size={ICON} />),
            item('file.signLine', 'commands.file.signLine', <PenLine size={ICON} />),
            item('file.exportSignedPdf', 'commands.file.exportSignedPdf', <FileDown size={ICON} />),
            item(
              'file.verifySignatures',
              'commands.file.verifySignatures',
              <ShieldCheck size={ICON} />,
            ),
          ],
        },
      ],
    },
    {
      id: 'home',
      label: t('ribbon.tabs.home'),
      groups: [
        // The online look starts Home with Undo / Redo (and Save); desktop word processors keep
        // them on the title bar's quick access toolbar and start with Clipboard.
        ...(basePlatform.kind === 'desktop'
          ? []
          : [
              {
                id: 'history',
                label: t('ribbon.groups.history'),
                items: [
                  s('edit.undo', 'commands.edit.undo', <Undo2 size={SMALL} />),
                  s('edit.redo', 'commands.edit.redo', <Redo2 size={SMALL} />),
                  s('file.save', 'commands.file.save', <Save size={SMALL} />),
                ],
              },
            ]),
        {
          id: 'clipboard',
          label: t('ribbon.groups.clipboard'),
          launcher: {
            id: 'edit.clipboardPanel',
            label: t('clipHistory.open'),
            onSelect: () => setClipPanel((o) => !o),
          },
          items: [
            // Paste ▾ as a split button with Paste Special… in its menu, so cut, copy and the
            // format painter make one column beside it, as in desktop word processors.
            {
              ...item('edit.paste', 'commands.edit.paste', <ClipboardPaste size={ICON} />),
              compactMenu: true,
              menu: [
                item('edit.paste', 'commands.edit.paste', <ClipboardPaste size={SMALL} />),
                item(
                  'edit.pasteSpecial',
                  'commands.edit.pasteSpecial',
                  <ClipboardType size={SMALL} />,
                ),
              ],
            },
            // Greyed without a selection; the shortcuts stay with the document.
            withSelection(s('edit.cut', 'commands.edit.cut', <Scissors size={SMALL} />)),
            withSelection(s('edit.copy', 'commands.edit.copy', <Copy size={SMALL} />)),
            s('format.painter', 'commands.format.painter', <Paintbrush size={SMALL} />),
          ],
        },
        {
          id: 'font',
          label: t('ribbon.groups.font'),
          launcher: {
            id: 'format.fontDialog',
            label: t('commands.format.fontDialog'),
            onSelect: () => void registry.execute('format.fontDialog', store.getState()),
          },
          // Two rows as in word processors: font, size, grow / shrink, case and clear on top;
          // character formats, effects, highlight and colour below.
          // Phonetic Guide and Combine Characters (East Asian typography) are in Find a
          // command, as desktop word processors show them only with an East Asian language.
          items: narrowRows(
            [
              ['format.fontFamily', 'format.fontSize'],
              [
                'format.bold',
                'format.italic',
                'format.underline',
                'format.underlineStyles',
                'format.strike',
                'format.subscript',
                'format.superscript',
                'format.clear',
              ],
              [
                'format.textEffects',
                'format.highlight',
                'format.color',
                'format.changeCase',
                'format.growStep',
                'format.shrinkStep',
              ],
            ],
            twoRows(6, [
              custom(
                'format.fontFamily',
                <FontFamilyPicker
                  format={fs}
                  fonts={state.fonts}
                  run={runCommand}
                  disabled={noDoc}
                  onDone={focusDoc}
                />,
              ),
              custom(
                'format.fontSize',
                <FontSizeBox format={fs} run={runCommand} disabled={noDoc} onDone={focusDoc} />,
              ),
              s('format.growStep', 'commands.format.growStep', <AArrowUp size={SMALL} />),
              s('format.shrinkStep', 'commands.format.shrinkStep', <AArrowDown size={SMALL} />),
              s('format.changeCase', 'commands.format.changeCase', <CaseSensitive size={SMALL} />),
              s('format.clear', 'commands.format.clear', <RemoveFormatting size={SMALL} />),
              s('format.bold', 'commands.format.bold', <Bold size={SMALL} />),
              s('format.italic', 'commands.format.italic', <Italic size={SMALL} />),
              s('format.underline', 'commands.format.underline', <Underline size={SMALL} />),
              custom(
                'format.underlineStyles',
                <UnderlineMenu
                  disabled={noDoc}
                  underlined={!!state.edit?.format?.underline}
                  onMore={() => void registry.execute('format.fontDialog', store.getState())}
                  color={fs?.advanced?.underlineColor}
                  onPick={(format) => void runFocus({ cmd: 'formatText', format })}
                />,
              ),
              s('format.strike', 'commands.format.strike', <Strikethrough size={SMALL} />),
              s('format.subscript', 'commands.format.subscript', <Subscript size={SMALL} />),
              s('format.superscript', 'commands.format.superscript', <Superscript size={SMALL} />),
              custom(
                'format.textEffects',
                <TextEffectsMenu
                  disabled={noDoc}
                  onPick={(cmds) => void runSteps(cmds).then(focusDoc)}
                />,
              ),
              custom(
                'format.highlight',
                <ColorPicker
                  kind="highlight"
                  label={t('commands.format.highlight')}
                  testId="highlight-color"
                  value={fs?.highlight}
                  disabled={noDoc}
                  onPick={(hex) =>
                    void runFocus({ cmd: 'formatText', format: { kind: 'highlight', hex } })
                  }
                />,
              ),
              custom(
                'format.color',
                <ColorPicker
                  kind="color"
                  label={t('commands.format.color')}
                  testId="text-color"
                  value={fs ? textColorOf(fs) : undefined}
                  disabled={noDoc}
                  onPick={(hex) =>
                    void runFocus({ cmd: 'formatText', format: { kind: 'color', hex } })
                  }
                />,
              ),
            ]),
          ),
        },
        {
          id: 'paragraph',
          label: t('ribbon.groups.paragraph'),
          launcher: {
            id: 'format.paragraphDialog',
            label: t('commands.format.paragraphDialog'),
            onSelect: () => void registry.execute('format.paragraphDialog', store.getState()),
          },
          // Two rows as in word processors: lists and indents on top, alignment below.
          items: narrowRows(
            [
              [
                'format.bullets',
                'format.bulletLibrary',
                'format.numbering',
                'format.numberingLibrary',
                'format.multilevel',
                'format.outdent',
                'format.indent',
              ],
              [
                'format.alignLeft',
                'format.alignCenter',
                'format.alignRight',
                'format.justify',
                'format.spacing',
              ],
              ['format.shading', 'format.borders', 'format.sort', 'view.formattingMarks'],
            ],
            twoRows(9, [
              s('format.bullets', 'commands.format.bullets', <List size={SMALL} />),
              // ▾ beside the list buttons: the bullet / numbering libraries.
              custom(
                'format.bulletLibrary',
                <ListLibrary
                  kind="bullet"
                  disabled={noDoc}
                  level={fs?.listLevel}
                  onLevel={setListLevel}
                  entries={listEntries(['format.defineList'])}
                  onPick={(level) => void runFocus({ cmd: 'defineList', levels: [level] })}
                />,
              ),
              s('format.numbering', 'commands.format.numbering', <ListOrdered size={SMALL} />),
              custom(
                'format.numberingLibrary',
                <ListLibrary
                  kind="numbering"
                  disabled={noDoc}
                  level={fs?.listLevel}
                  onLevel={setListLevel}
                  entries={listEntries(['format.defineList', 'format.setNumberingValue'])}
                  onPick={(level) => void runFocus({ cmd: 'defineList', levels: [level] })}
                />,
              ),
              custom(
                'format.multilevel',
                <MultilevelMenu
                  disabled={noDoc}
                  level={fs?.listLevel}
                  onLevel={setListLevel}
                  onPick={(levels) => void runFocus({ cmd: 'defineList', levels })}
                  entries={listEntries([
                    'format.defineList',
                    'format.newListStyle',
                    'format.setNumberingValue',
                    'format.restartNumbering',
                    'format.continueNumbering',
                  ])}
                />,
              ),
              s('format.outdent', 'commands.format.outdent', <ListIndentDecrease size={SMALL} />),
              s('format.indent', 'commands.format.indent', <ListIndentIncrease size={SMALL} />),
              s('format.sort', 'commands.format.sort', <ArrowDownAZ size={SMALL} />),
              s('view.formattingMarks', 'commands.view.formattingMarks', <Pilcrow size={SMALL} />),
              s('format.alignLeft', 'commands.format.alignLeft', <AlignLeft size={SMALL} />),
              s('format.alignCenter', 'commands.format.alignCenter', <AlignCenter size={SMALL} />),
              s('format.alignRight', 'commands.format.alignRight', <AlignRight size={SMALL} />),
              s('format.justify', 'commands.format.justify', <AlignJustify size={SMALL} />),
              custom(
                'format.spacing',
                <SpacingMenu format={fs} run={runCommand} disabled={noDoc} onDone={focusDoc} />,
              ),
              custom(
                'format.shading',
                <ColorPicker
                  kind="shading"
                  label={t('commands.format.shading')}
                  testId="paragraph-shading"
                  value={fs ? withTheme(fs.shading, fs.shadingTheme) : undefined}
                  disabled={noDoc}
                  onPick={(hex) =>
                    void runFocus({ cmd: 'formatParagraph', format: { kind: 'shading', hex } })
                  }
                />,
              ),
              custom(
                'format.borders',
                <ParagraphBordersMenu
                  disabled={noDoc}
                  cells={!!fs?.table}
                  onPick={(choice) => {
                    if (fs?.table)
                      void runFocus({
                        cmd: 'tableEdit',
                        edit: cellBorder(choice, tablePen.current, fs.table.cellDiagonals),
                      });
                    else {
                      const format = paragraphBorder(choice);
                      if (format) void runFocus({ cmd: 'formatParagraph', format });
                    }
                  }}
                  commands={borderCommands(item)}
                />,
              ),
            ]),
          ),
        },
        {
          id: 'styles',
          label: t('ribbon.groups.styles'),
          // Room left on the tab shows more tiles.
          grow: { step: STYLE_TILE_WIDTH, max: 7 },
          launcher: {
            id: 'view.stylesPane',
            label: t('commands.view.stylesPane'),
            onSelect: () => void registry.execute('view.stylesPane', store.getState()),
          },
          // The quick styles as a gallery of tiles drawn in their own formatting.
          // The one-row ribbon shows them in a style box instead.
          items: [
            {
              ...custom(
                'styles.gallery',
                <StylesGallery
                  load={loadStyles}
                  current={fs?.style ?? null}
                  refreshKey={`${state.doc?.name ?? ''}:${fs?.style ?? ''}`}
                  disabled={noDoc}
                  apply={(id) => void runFocus({ cmd: 'applyStyle', id })}
                  onMore={() => void registry.execute('view.stylesPane', store.getState())}
                />,
              ),
              simplifiedRender: (
                <StylesBox
                  load={loadStyles}
                  current={fs?.style ?? null}
                  refreshKey={`${state.doc?.name ?? ''}:${fs?.style ?? ''}`}
                  disabled={noDoc}
                  apply={(id) => void runFocus({ cmd: 'applyStyle', id })}
                />
              ),
            },
          ],
        },
        // Editing, then Voice: the order of word processors' Home tab.
        {
          id: 'editing',
          label: t('ribbon.groups.editing'),
          smallColumns: true,
          // The first to fold in a narrower window: the styles stay longer.
          collapseFirst: true,
          items: [
            // Find ▾, Replace and Select ▾ with their names, as desktop word processors show them.
            {
              ...sl('edit.find', 'commands.edit.find', <Search size={SMALL} />),
              menu: [
                item('edit.find', 'commands.edit.find', <Search size={SMALL} />),
                item('edit.advancedFind', 'docRibbon.advancedFind', null),
                item('edit.goTo', 'docRibbon.goTo', null),
              ],
            },
            sl('edit.replace', 'commands.edit.replace', <Replace size={SMALL} />),
            {
              ...sl(
                'edit.selectMenu',
                'docRibbon.select',
                <SquareDashedMousePointer size={SMALL} />,
              ),
              iconName: 'edit.selectAll',
              enabled: !noDoc,
              menuOnly: true,
              menu: [
                item(
                  'edit.selectAll',
                  'docRibbon.selectAll',
                  <SquareDashedMousePointer size={SMALL} />,
                ),
                item('edit.selectObjects', 'docRibbon.selectObjects', null),
                item('edit.selectSimilar', 'docRibbon.selectSimilar', null),
                item('layout.selectionPane', 'docRibbon.selectionPane', null),
              ],
            },
          ],
        },
      ],
    },
    {
      id: 'insert',
      label: t('ribbon.tabs.insert'),
      groups: [
        {
          // Insert › Pages, Tables, Illustrations… laid out as word processors do (one ribbon
          // high: a large button, then columns of three small ones).
          id: 'pages',
          collapseBelow: 1010,
          stacked: true,
          // Folds first, with Links: the other groups keep their names longer.
          collapseFirst: true,
          label: t('ribbon.groups.pages'),
          items: [
            // The icon of the folded group.
            {
              ...custom(
                'insert.coverPageGallery',
                <BlockGalleryMenu
                  groups={['coverPage']}
                  label={t('commands.insert.coverPage')}
                  icon={<Icon name="insert.coverPage" size={20} />}
                  testId="cover-page-gallery"
                  disabled={noDoc}
                  run={runFocus}
                  query={queryCommand}
                  page={blockPage}
                  actions={[
                    blockAction('insert.removeCoverPage', 'commands.insert.removeCoverPage'),
                    blockAction('insert.saveCoverPage', 'commands.insert.saveCoverPage'),
                    blockAction('insert.blocksOrganizer', 'commands.insert.blocksOrganizer'),
                  ]}
                />,
              ),
              iconName: 'insert.coverPage',
            },
            sl('insert.blankPage', 'commands.insert.blankPage', <FilePlus size={SMALL} />),
            sl(
              'insert.pageBreak',
              'commands.insert.pageBreak',
              <SquareSplitVertical size={SMALL} />,
            ),
          ],
        },
        {
          id: 'tables',
          label: t('ribbon.groups.tables'),
          items: [
            {
              ...item('insert.table', 'commands.insert.table', <Table size={ICON} />),
              menuOnly: true,
              menuContent: (close) => (
                <TableMenu
                  close={close}
                  entries={[
                    s('insert.tableDialog', 'commands.insert.tableDialog', <Table size={SMALL} />),
                    s('table.draw', 'commands.table.draw', <PencilLine size={SMALL} />),
                    s('table.fromText', 'commands.table.fromText', <Table2 size={SMALL} />),
                    s(
                      'object.newSheet',
                      'commands.object.newSheet',
                      <FileSpreadsheet size={SMALL} />,
                    ),
                  ]}
                  onInsert={(cols, rows) => void runFocus({ cmd: 'insertTable', rows, cols })}
                  onQuick={(kind) =>
                    void (async () => {
                      const spec = quickTableSpec(kind, (k) => t(k), state.language);
                      await controller.current?.atomic(async (s) => {
                        for (const cmd of quickTableCommands(spec, DEFAULT_LOOK_OPTIONS)) {
                          await s.run(cmd);
                        }
                      });
                      focusDoc();
                    })()
                  }
                />
              ),
            },
          ],
        },
        {
          id: 'illustrations',
          keepLarge: true,
          collapseBelow: 900,
          label: t('ribbon.groups.illustrations'),
          items: [
            {
              ...item('insert.image', 'docRibbon.pictures', <Image size={ICON} />),
              menuOnly: true,
              menu: [
                {
                  ...item('insert.image', 'docRibbon.thisDevice', null),
                  menuHeading: t('docRibbon.insertPictureFrom'),
                },
              ],
            },
            {
              ...custom('insert.shapes', <ShapesMenu disabled={noDoc} onPick={insertShape} />),
              size: 'small' as const,
            },
            sl('insert.icon', 'commands.insert.icon', <Shapes size={SMALL} />),
            {
              ...sl('insert.model3d', 'docRibbon.models3d', null),
              menu: [item('insert.model3d', 'docRibbon.thisDevice', null)],
            },
            sl('insert.smartart', 'commands.insert.smartart', <Network size={SMALL} />),
            sl('insert.chart', 'commands.insert.chart', <ChartColumn size={SMALL} />),
            ...(registry.has('insert.screenshot')
              ? [
                  {
                    ...sl(
                      'insert.screenshotMenu',
                      'commands.insert.screenshot',
                      <Camera size={SMALL} />,
                    ),
                    iconName: 'insert.screenshot',
                    enabled: !noDoc,
                    menuOnly: true,
                    menu: [
                      s('insert.screenshot', 'docRibbon.captureWindow', <Camera size={SMALL} />),
                      s(
                        'insert.screenClipping',
                        'commands.insert.screenClipping',
                        <Crop size={SMALL} />,
                      ),
                    ],
                  },
                ]
              : []),
          ],
        },
        {
          id: 'media',
          keepLarge: true,
          label: t('ribbon.groups.media'),
          items: [item('insert.onlineVideo', 'commands.insert.onlineVideo', <Film size={ICON} />)],
        },
        {
          id: 'links',
          collapseFirst: true,
          label: t('ribbon.groups.links'),
          // Word processors list Cross-reference under Link here as well as on References.
          items: [
            item('insert.link', 'commands.insert.link', <Link2 size={ICON} />),
            sl('insert.bookmark', 'commands.insert.bookmark', <Bookmark size={SMALL} />),
            sl(
              'references.crossReference',
              'commands.references.crossReference',
              <Link2 size={SMALL} />,
            ),
          ],
        },
        {
          // Insert › Comments, as word processors offer it beside Review › Comments.
          id: 'insertComments',
          keepLarge: true,
          label: t('ribbon.groups.comments'),
          items: [
            item('review.newComment', 'docRibbon.comment', <MessageSquarePlus size={ICON} />),
          ],
        },
        {
          id: 'headerFooter',
          collapseBelow: 900,
          stacked: true,
          label: t('ribbon.groups.headerFooter'),
          items: headerGalleries,
        },
        {
          // Text box, then building blocks, WordArt, drop cap; signature line, date, object;
          // fields and controls — small buttons in columns as word processors group them.
          id: 'text',
          collapseBelow: 900,
          keepLarge: true,
          label: t('ribbon.groups.text'),
          items: [
            {
              ...item('insert.textBox', 'commands.insert.textBox', null),
              menuOnly: true,
              menuContent: (close) => (
                <TextBoxMenu
                  close={close}
                  blocks={
                    <BlockGallery
                      group="textBox"
                      quiet
                      query={queryCommand}
                      onPick={(b) => {
                        close();
                        insertBlock(b, blockPage, runFocus);
                      }}
                    />
                  }
                  actions={
                    <MenuActions
                      close={close}
                      actions={[blockAction('insert.saveTextBox', 'commands.insert.saveTextBox')]}
                    />
                  }
                  onDraw={() => {
                    void registry.execute('insert.textBox', store.getState());
                    focusDoc();
                  }}
                  onPick={(preset) => {
                    const c = controller.current;
                    if (c) {
                      void c
                        .atomic((s) => insertDocTextBox(s, preset, t('textBoxes.placeholder')))
                        .then(focusDoc);
                    }
                  }}
                />
              ),
            },
            {
              ...custom('insert.buildingBlocks', quickParts),
              size: 'small' as const,
            },
            {
              ...custom(
                'insert.wordArt',
                <WordArtMenu
                  disabled={noDoc}
                  onPick={(style) => {
                    const c = controller.current;
                    if (c) {
                      void c
                        .atomic((s) => insertDocWordArt(s, style, t('wordArt.placeholder')))
                        .then(focusDoc);
                    }
                  }}
                />,
              ),
              size: 'small' as const,
            },
            {
              ...tinyIcon('insert.dropCap', 'commands.insert.dropCap', 'doc.dropCap'),
              id: 'insert.dropCapMenu',
              menuOnly: true,
              menu: [
                {
                  id: 'insert.dropCap.none',
                  label: t('layout.dropCap.none'),
                  iconName: '',
                  enabled: registry.isEnabled('insert.dropCap', state),
                  onSelect: () => void runFocus({ cmd: 'setDropCap', dropCap: null }),
                },
                {
                  id: 'insert.dropCap.drop',
                  label: t('layout.dropCap.drop'),
                  iconName: '',
                  enabled: registry.isEnabled('insert.dropCap', state),
                  onSelect: () => void runFocus({ cmd: 'setDropCap', dropCap: dropCapOf('drop') }),
                },
                {
                  id: 'insert.dropCap.margin',
                  label: t('layout.dropCap.margin'),
                  iconName: '',
                  enabled: registry.isEnabled('insert.dropCap', state),
                  onSelect: () =>
                    void runFocus({ cmd: 'setDropCap', dropCap: dropCapOf('margin') }),
                },
                {
                  ...item('insert.dropCap', 'layout.dropCap.options', null),
                  tooltip: undefined,
                  iconName: '',
                  menuSeparator: true,
                },
              ],
            },
            tinyIcon('insert.signatureLine', 'commands.insert.signatureLine', 'doc.signature'),
            tinyIcon('insert.dateTime', 'commands.insert.dateTime', 'doc.dateTime'),
            {
              // Object ▾: a new object or the text of a file.
              ...tinyIcon('insert.objectMenu', 'docRibbon.object', 'doc.object'),
              enabled: !noDoc,
              menuOnly: true,
              menu: [
                s('object.insert', 'commands.object.insert', <FileSpreadsheet size={SMALL} />),
                s('insert.textFromFile', 'commands.insert.textFromFile', <FileText size={SMALL} />),
              ],
            },
          ],
        },
        {
          // Equation ▾ and Symbol ▾ stacked as word processors show them; the equation tools
          // live on the Equation tab that shows while the caret is in an equation.
          id: 'symbols',
          collapseBelow: 1010,
          stacked: true,
          label: t('ribbon.groups.symbols'),
          items: [
            {
              ...sl('insert.equation', 'commands.insert.equation', <Sigma size={SMALL} />),
              menuContent: (close: () => void) => (
                <EquationMenuPanel
                  load={async () =>
                    (await queryCommand({ cmd: 'equationTemplates' }))?.templates ?? []
                  }
                  onPick={(e) =>
                    void runFocus({
                      cmd: 'insertEquation',
                      text: e.linear,
                      latex: false,
                      display: false,
                      replace: false,
                    })
                  }
                  onNew={() => void registry.execute('insert.equation', store.getState())}
                  query={queryCommand}
                  onBlock={(key) => void runFocus({ cmd: 'insertBuildingBlock', key })}
                  extra={[
                    {
                      id: 'equation.dialog',
                      label: t('commands.equation.dialog'),
                      enabled: true,
                      run: () => void registry.execute('equation.dialog', store.getState()),
                    },
                    {
                      id: 'equation.save',
                      label: t('commands.equation.save'),
                      enabled: canSaveEquation(state.edit),
                      run: () => void registry.execute('equation.save', store.getState()),
                    },
                  ]}
                  close={close}
                />
              ),
            },
            {
              ...sl('insert.symbolMenu', 'commands.insert.symbol', <Omega size={SMALL} />),
              iconName: 'insert.symbol',
              enabled: !noDoc,
              menuOnly: true,
              menuContent: (close: () => void) => (
                <SymbolMenuPanel
                  onInsert={(text) => void runFocus({ cmd: 'insertText', text })}
                  onMore={() => void registry.execute('insert.symbol', store.getState())}
                  close={close}
                />
              ),
            },
          ],
        },
      ],
    },
    docTabs.draw,
    docTabs.design,
    docTabs.layout,
    docTabs.references,
    mailings,
    docTabs.review,
    docTabs.view,
    {
      // Developer: content controls, XML mapping and the classic (legacy) form fields with
      // form protection, as word processors keep them out of Insert.
      id: 'developer',
      label: t('ribbon.tabs.developer'),
      groups: [
        {
          id: 'controls',
          label: t('ribbon.groups.controls'),
          items: [
            item('insert.control', 'commands.insert.control', <ListChecks size={ICON} />),
            item('insert.xmlMapping', 'commands.insert.xmlMapping', <FileCode size={ICON} />),
          ],
        },
        {
          id: 'formFields',
          label: t('ribbon.groups.formFields'),
          items: [
            item('insert.formText', 'commands.insert.formText', <TextCursorInput size={ICON} />),
            s('insert.formCheckBox', 'commands.insert.formCheckBox', <SquareCheck size={SMALL} />),
            s(
              'insert.formDropDown',
              'commands.insert.formDropDown',
              <SquareChevronDown size={SMALL} />,
            ),
            s(
              'insert.formProperties',
              'commands.insert.formProperties',
              <SlidersHorizontal size={SMALL} />,
            ),
            s('insert.formShading', 'commands.insert.formShading', <PaintBucket size={SMALL} />),
            item(
              'review.protectForms',
              'commands.review.protectForms',
              <LockKeyhole size={ICON} />,
            ),
          ],
        },
      ],
    },
    {
      // Help: find a command (the help box of word processors), keyboard shortcuts, updates.
      id: 'help',
      label: t('ribbon.tabs.help'),
      groups: [
        {
          id: 'help',
          label: t('ribbon.tabs.help'),
          items: [
            item('help.search', 'commands.help.search', <CircleHelp size={ICON} />),
            item('options.shortcuts', 'commands.help.shortcuts', <Keyboard size={ICON} />),
            item('help.training', 'commands.help.training', <GraduationCap size={ICON} />),
            ...(platform.updates
              ? [item('file.checkUpdates', 'commands.help.whatsNew', <Sparkles size={ICON} />)]
              : []),
          ],
        },
      ],
    },
  ]);

  const status = state.status;
  const appName = t(`app.${app}`);
  const appTitle = t(`appTitle.${app}`);
  // Window title before a document is opened: the product's display name (ADR-0006).
  useEffect(() => {
    if (!state.doc) platform.window.setTitle(appTitle);
  }, [platform, appTitle, state.doc]);

  /** Signs a copy (.docx) or a PDF export and saves it next to the document. */
  const signNow = async (request: SignRequest, form: SignForm) => {
    const signing = platform.signing;
    if (!signing) return;
    store.setState({ panel: null, status: { kind: 'busy', key: 'status.signing' } });
    try {
      await controller.current?.idle();
      const pdf = form.output === 'pdf';
      const line = pdf ? null : pendingLine.current;
      pendingLine.current = null;
      let bytes: Uint8Array;
      let req = request;
      if (line) {
        // A signature line: its pictures as signed / invalid come from the engine
        // ([MS-OFFCRYPTO] idValidSigLnImg / idInvalidSigLnImg); an unchanged file is
        // signed as opened so its earlier signatures stay valid.
        const r = await controller.current?.run(imagesCommand(line, isoDay(new Date())));
        const images = r?.signatureLineImages;
        if (!images) throw new Error(r?.error ?? 'signature line');
        req = { ...request, signatureLine: lineSignRequest(line, images) };
        bytes = await bytesToSign(!!store.getState().edit?.modified, openedBytes.current, () =>
          platform.engine.saveDocx(),
        );
      } else {
        bytes = pdf ? await printLayoutPdf() : await platform.engine.saveDocx();
      }
      const signed = await signing.sign(bytes, req);
      await platform.shell.setSetting?.(SIGNING_SETTING_KEY, JSON.stringify(remember(form)));
      const name = request.documentName;
      const saved = await platform.files.saveFile(
        signed,
        name,
        pdf
          ? 'application/pdf'
          : 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      );
      store.setState({
        status: saved ? { kind: 'info', key: 'status.signed', params: { name } } : { kind: 'idle' },
      });
    } catch (e) {
      fail('errors.sign', e);
    }
  };

  const closePanel = () => {
    store.setState({ panel: null });
    view.current?.focus();
  };
  const closeDialog = () => {
    store.setState({ dialog: null });
    // After the dialog has unmounted: focusing while its focus trap is still mounted lost the
    // focus to the page body (WCAG 2.4.3 — focus returns to the document).
    requestAnimationFrame(() => view.current?.focus());
  };

  const rulersOn =
    state.showRuler && !!state.doc && !state.focusMode && state.viewMode !== 'outline';
  const closeTaskPane = (id: string) => {
    if (addins.close(id)) return;
    if (id === 'chartFormat') setChartFormatOpen(false);
    else if (id === 'sources') store.setState({ sourceDocs: null });
    else if (id === 'navigation') store.setState({ navPane: null });
    // Closed without a choice: the copy is offered again next time.
    else if (id === 'recovery') store.setState({ recovery: [] });
    else if (id === 'ai') ai.close();
    else if (id === 'thesaurus') thesaurus.close();
    else
      store.setState({
        taskPanes: togglePane(store.getState().taskPanes, id as DocTaskPane, false),
      });
  };
  // Task panes (CORE-UI-006): navigation, styles, comments, version history.
  const paneDefs: TaskPaneDef[] = [];
  if (state.recovery.length > 0) {
    paneDefs.push({
      id: 'recovery',
      title: t('recovery.pane'),
      icon: <History size={14} aria-hidden />,
      defaultDock: 'left',
      closeTestId: 'recovery-close',
      content: (
        <div className={styles.recovery} role="alert" data-testid="recovery">
          {state.recovery.map((copy) => (
            <div key={copy.id} className={styles.recoveryCopy}>
              <p>{t('recovery.title', { name: copy.name })}</p>
              <div className={styles.recoveryActions}>
                <button type="button" onClick={() => void restore(copy)}>
                  {t('recovery.restore')}
                </button>
                <button type="button" onClick={() => void discardRecovery(copy)}>
                  {t('recovery.discard')}
                </button>
              </div>
            </div>
          ))}
        </div>
      ),
    });
  }
  if (navOpen && state.navPane && state.doc) {
    paneDefs.push({
      id: 'navigation',
      title: t('views.nav.title'),
      icon: <PanelLeft size={14} aria-hidden />,
      defaultDock: 'left',
      closeTestId: 'navigation-close',
      content: (
        <NavigationPane
          embedded
          tab={state.navPane}
          onTab={(navPane) => store.setState({ navPane })}
          searchFocus={searchFocus}
          onSearchFocused={() => setSearchFocus(false)}
          outline={state.outline}
          caretPara={state.edit?.selection.focus.p}
          page={state.page}
          pageCount={state.doc.pageCount}
          layoutVersion={state.layoutVersion}
          renderThumbnail={renderThumb}
          goToPage={(i) => view.current?.scrollToPage(i)}
          run={runFind}
          onClearHighlights={() => view.current?.setFindHighlights([])}
          onClose={() => {
            store.setState({ navPane: null });
            view.current?.focus();
          }}
        />
      ),
    });
  }
  for (const id of state.doc ? state.taskPanes : []) {
    if (id === 'styles') {
      paneDefs.push({
        id,
        title: t('taskPane.styles.title'),
        icon: <Palette size={14} aria-hidden />,
        content: (
          <StylesPane
            load={loadStyles}
            current={fs?.style ?? null}
            refreshKey={`${state.doc?.name ?? ''}:${fs?.style ?? ''}`}
            apply={(styleId) => void runFocus({ cmd: 'applyStyle', id: styleId })}
            request={stylesRequest}
            onRequestDone={() => setStylesRequest(null)}
            manage={{
              run: runCommand,
              query: queryCommand,
              openFile: (accept) => platform.files.openFile(accept),
              saveFile: (bytes, name, mime) => platform.files.saveFile(bytes, name, mime),
              openPane: (pane) =>
                store.setState({
                  taskPanes: togglePane(store.getState().taskPanes, pane, true),
                }),
            }}
          />
        ),
      });
    } else if (id === 'styleInspector') {
      paneDefs.push({
        id,
        title: t('docStyles.inspector.title'),
        icon: <Palette size={14} aria-hidden />,
        content: (
          <StyleInspectorPane query={queryCommand} run={runCommand} refreshKey={state.edit} />
        ),
      });
    } else if (id === 'training') {
      paneDefs.push({
        id,
        title: t('training.title'),
        icon: <GraduationCap size={14} aria-hidden />,
        content: <TrainingPane commands={backstageCommands} />,
      });
    } else if (id === 'mergeWizard') {
      paneDefs.push({
        id,
        title: t('mergeWizard.title'),
        icon: <Mails size={14} aria-hidden />,
        content: (
          <MergeWizardPane
            merge={state.merge}
            kind={state.edit?.mergeKind}
            commands={backstageCommands}
          />
        ),
      });
    } else if (id === 'revealFormatting') {
      paneDefs.push({
        id,
        title: t('docStyles.reveal.title'),
        icon: <Eye size={14} aria-hidden />,
        content: <RevealFormattingPane query={queryCommand} refreshKey={state.edit} />,
      });
    } else if (id === 'comments') {
      paneDefs.push({
        id,
        title: t('comments.title'),
        icon: <MessageSquare size={14} aria-hidden />,
        content: (
          <CommentsPanel
            embedded
            people={platform.people}
            review={state.review}
            run={runCommand}
            language={state.language}
            write={state.writeComment}
            onWriting={commentFocused}
            onClose={() => {
              closeTaskPane(id);
              focusDoc();
            }}
          />
        ),
      });
    } else if (id === 'objects') {
      paneDefs.push({
        id,
        title: t('taskPane.selection.title'),
        icon: <Layers size={14} aria-hidden />,
        content: (
          <DocSelectionPane
            query={(c) => controller.current?.query(c) ?? Promise.resolve(null)}
            run={(c) => void runCommand(c)}
            // Every edit answers with a new result (an alternative text changes no page).
            refreshKey={state.edit}
            picked={state.pickedObjects}
            onPick={(pickedObjects) => store.setState({ pickedObjects })}
          />
        ),
      });
    } else if (id === 'script') {
      paneDefs.push({
        id,
        title: t('script.title'),
        icon: <SquareTerminal size={14} aria-hidden />,
        content: (
          <ScriptPane
            app="doc"
            host={() =>
              store.getState().doc
                ? docScriptHost({ run: runCommand, onEnd: () => focusDoc() })
                : null
            }
            recorder={recorder}
            checkShortcut={scriptBindings.checkShortcut}
            vbaRequest={vbaRequest}
            onVbaRequestHandled={vbaRequestHandled}
            vbaDraft={macroViewer.draft}
            onVbaDraftHandled={macroViewer.draftHandled}
            {...(platform.scriptSchedules ? { schedules: platform.scriptSchedules } : {})}
          />
        ),
      });
    } else {
      paneDefs.push({
        id,
        title: t('versions.title'),
        icon: <History size={14} aria-hidden />,
        content: (
          <VersionsPane
            embedded
            versions={platform.versions}
            openFile={() => platform.files.openFile(['.docx', '.odt', '.doc'])}
            // BlueDoc shows the differences as tracked changes (DOC-COMPARE-001).
            compare={async (bytes, name) => {
              await runCommand({ cmd: 'compareWith', name, base64: toBase64(bytes) });
              return null;
            }}
            onClose={() => {
              closeTaskPane(id);
              focusDoc();
            }}
          />
        ),
      });
    }
  }
  if (state.sourceDocs && state.doc) {
    paneDefs.push({
      id: 'sources',
      title: t('compareDocs.sources'),
      icon: <FileText size={14} aria-hidden />,
      defaultDock: 'left',
      closeTestId: 'sources-close',
      content: (
        <SourceDocumentsPane shown={state.sourceDocs} query={queryCommand} version={state.edit} />
      ),
    });
  }
  if (chartFormatOpen && state.doc) {
    paneDefs.push({
      id: 'chartFormat',
      title: t('chartFormat.title'),
      icon: <SlidersHorizontal size={14} aria-hidden />,
      closeTestId: 'chart-format-close',
      content: (
        <ChartFormatPane
          info={state.edit?.format.chart ? state.edit.chart?.elements : undefined}
          apply={(patch) => void runCommand({ cmd: 'setChart', elements: patch })}
        />
      ),
    });
  }
  if (shapeFormatOpen && state.doc) {
    paneDefs.push({
      id: 'shapeFormat',
      title: t('slideFormat.shape'),
      icon: <SlidersHorizontal size={14} aria-hidden />,
      closeTestId: 'format-shape-close',
      content: (
        <FormatShapePane
          edit={state.edit}
          query={queryCommand}
          run={(cmd) => void runCommand(cmd)}
          onPicture={fillShapeWithPicture}
        />
      ),
    });
  }
  if (ai.active && state.doc) {
    paneDefs.push({
      id: 'ai',
      title: t('ai.title'),
      icon: <Sparkles size={14} aria-hidden />,
      closeTestId: 'ai-close',
      content: ai.content,
    });
  }
  if (thesaurus.active && state.doc) {
    paneDefs.push({
      id: 'thesaurus',
      title: t('thesaurus.title'),
      icon: <BookA size={14} aria-hidden />,
      closeTestId: 'thesaurus-close',
      content: thesaurus.content,
    });
  }
  if (state.doc) paneDefs.push(...addins.panes);
  const insets = taskPaneInsets(paneLayout, paneDefs);
  const reviewingDock = state.doc ? state.reviewingPane : null;
  const sideLeft = insets.left + (reviewingDock === 'left' ? REVIEWING_SIZE.left : 0);
  const hostStyle =
    sideLeft || insets.right || reviewingDock === 'bottom'
      ? {
          ...(sideLeft ? { left: sideLeft } : {}),
          ...(insets.right ? { right: insets.right } : {}),
          ...(reviewingDock === 'bottom' ? { bottom: REVIEWING_SIZE.bottom } : {}),
        }
      : undefined;
  // Split view: the panes share the page area between the rulers and a bottom dock.
  const splitInsets = {
    top: rulersOn ? 22 : 0,
    bottom: reviewingDock === 'bottom' ? REVIEWING_SIZE.bottom : 0,
  };
  /** Edge of the split: 0 = top of the bar, 1 = bottom inset of the first pane, 2 = top of the second. */
  const splitEdge = (edge: 0 | 1 | 2): string => {
    const r = state.split ?? SPLIT_DEFAULT;
    const room = `(100% - ${splitInsets.top + splitInsets.bottom}px)`;
    return edge === 1
      ? `calc(${splitInsets.bottom}px + ${room} * ${1 - r} + 3px)`
      : `calc(${splitInsets.top}px + ${room} * ${r} ${edge === 0 ? '-' : '+'} 3px)`;
  };
  // Context menus (CORE-UI-003): commands of what is under the pointer, resolved from the
  // ribbon (so the contextual tab of the object the right click selected is there).
  const allRibbonTabs = [...tabs, ...contextTabs];
  const menuLookup = ribbonMenuLookup(
    allRibbonTabs,
    registryMenuLookup(
      registry,
      () => store.getState(),
      (id) => commandLabel(i18nInstance, id),
      (id) => void registry.execute(id, store.getState()),
    ),
  );
  const docMenuLines = (m: DocMenu): MenuLine[] => {
    const lines: MenuLine[] = [];
    const sp = m.spell;
    if (m.context === 'spelling' && sp) {
      lines.push(
        ...spellMenuLines(sp, (k) => t(k), {
          onPick: (word) =>
            void controller.current
              ?.run({
                cmd: 'setSelection',
                selection: {
                  anchor: { p: sp.para, o: sp.start },
                  focus: { p: sp.para, o: sp.end },
                },
              })
              .then(() => controller.current?.run({ cmd: 'insertText', text: word })),
          onIgnore: () =>
            void controller.current?.run(
              sp.rule
                ? { cmd: 'grammarIgnore', rule: sp.rule, text: sp.word }
                : { cmd: 'spellIgnore', word: sp.word },
            ),
          onAdd: () => {
            saveUserWord(sp.word);
            void controller.current?.run({ cmd: 'spellAddWord', word: sp.word });
          },
        }),
      );
    }
    if (m.context === 'header') {
      const { page = 0, header = true } = m.area ?? {};
      return [
        {
          id: 'hf.edit',
          label: t(header ? 'contextMenu.editHeader' : 'contextMenu.editFooter'),
          onSelect: () => void runFocus({ cmd: 'editHeaderFooter', page, header }),
        },
      ];
    }
    // Open / remove a link only on a link; on one, "Link" edits it.
    const onLink = !!store.getState().edit?.format.link;
    // The object commands are for embedded objects; text for shapes only.
    const format = store.getState().edit?.format;
    const left = (id: string) =>
      (FLOATING_ONLY.has(id) && !format?.drawing?.floating && !format?.groupTools) ||
      (!format?.ole && id.startsWith('object.')) ||
      (!format?.shapeTools &&
        ['shape.editText', 'shape.setDefault', 'shape.formatPane'].includes(id));
    const endnote = store.getState().edit?.story?.kind === 'endnote';
    const done = !!commentAtCaret(store.getState())?.done;
    const noteName = (id: string) =>
      endnote && id === 'references.goToNote'
        ? 'references.goToEndnote'
        : done && id === 'review.resolveComment'
          ? 'review.reopenComment'
          : null;
    /** A command under its name in a menu, where that says more than the one on the ribbon. */
    const named = (id: string) => {
      const e = menuLookup(id);
      const other = (id === 'insert.link' && onLink && 'editLink') || (noteName(id) ?? id);
      const key = `contextMenu.${other.replace(/\./g, '_')}`;
      if (!e) return e;
      const picture = MENU_PICTURES[id] ?? e.iconName ?? id;
      return {
        ...e,
        ...(hasIcon(picture) ? { icon: <Icon name={picture} size={16} /> } : {}),
        ...(i18nInstance.exists(key) ? { label: t(key) } : {}),
      };
    };
    const onField = !!store.getState().edit?.field && TEXT_MENUS.has(m.context);
    const onComment = COMMENTED_MENUS.has(m.context) && !!commentAtCaret(store.getState());
    const own = withLines(
      withLines(DOC_MENUS[m.context], onField && m.context !== 'field' ? DOC_FIELD_LINES : null),
      onComment ? DOC_COMMENT_LINES : null,
    );
    const all = resolveMenu(
      own.filter(
        (id) => !left(id) && (onLink || (id !== 'insert.openLink' && id !== 'insert.removeLink')),
      ),
      (id) => {
        if (id === 'menu.borderStyles')
          return {
            id,
            label: t('docRibbon.table.borderStyles'),
            submenu: [
              ...PRESET_LINES.map(([style, size]) => ({
                id: `table.pen.${style}.${size}`,
                label: [
                  t(`paragraphBordersDialog.styles.${style}`),
                  t('docRibbon.table.points', { n: pointsText(size / 8) }),
                ].join(', '),
                icon: <BorderSample style={style} size={size} width={16} />,
                onSelect: () => pickPen({ style, size, color: null }),
              })),
              { separator: true } as const,
              ...resolveMenu(['table.borderSampler'], named),
            ],
            onSelect: () => undefined,
          };
        const sub = DOC_SUBMENUS[id];
        if (sub) {
          const submenu = resolveMenu(sub, named);
          // Nothing of it can be used here (order of an object in line with the text).
          const enabled = submenu.some((l) => 'id' in l && l.enabled !== false);
          return {
            id,
            label: t(`contextMenu.${id.replace('.', '_')}`),
            enabled,
            submenu,
            onSelect: () => undefined,
          };
        }
        return named(id);
      },
    );
    // Paste as pictures under a heading, each shown on the page while the pointer is on it.
    const offer = pasteOffer;
    const ways = offer ? pasteChoices(offer) : [];
    const resolved = all.flatMap((l): MenuLine[] =>
      offer && ways.length && 'id' in l && l.id === 'edit.paste' && l.enabled !== false
        ? pasteOptionLines(
            t('contextMenu.pasteOptions'),
            l.icon,
            ways.map((mode) => ({
              id: `paste.${mode}`,
              label: t(`pasteOptions.${mode}`),
              icon: <Icon name={`paste.${mode}`} size={24} />,
              onHover: (over: boolean) =>
                drawingPreview.show(
                  over && mode !== 'picture'
                    ? [
                        {
                          cmd: 'paste',
                          internal: offer.internal,
                          html: offer.html,
                          text: offer.text,
                          mode,
                        },
                      ]
                    : null,
                ),
              onSelect: () =>
                void controller.current?.pasteChoice(offer, mode).then(() => focusDoc()),
            })),
          )
        : [l],
    );
    // Synonyms of the word at the caret (CORE-THES-001), for text and table text.
    const synonyms = TEXT_MENUS.has(m.context)
      ? thesaurusMenuEntry(
          thesMenu.state,
          (key, o) => t(key, o ?? {}),
          (text, word) => {
            const c = controller.current;
            if (!c) return;
            void docReplaceWord((x) => c.run(x), word, text).then(() => view.current?.focus());
          },
          () => void registry.execute('review.thesaurus', store.getState()),
        )
      : null;
    if (!synonyms) return [...lines, ...resolved];
    // Synonyms come before translate / the link commands, as in word processors.
    const at = resolved.findIndex(
      (l) => 'id' in l && (l.id === 'review.translate' || l.id === 'insert.link'),
    );
    if (at < 0) return [...lines, ...resolved, { separator: true }, synonyms];
    return [...lines, ...resolved.slice(0, at), synonyms, ...resolved.slice(at)];
  };
  const docMenu = useContextMenu<DocMenu>(
    t('contextMenu.label'),
    (m) => withAccessKeys(docMenuLines(m), DOC_MENU_KEYS),
    focusDoc,
    menuSearch(allRibbonTabs, {
      placeholder: t('docCtx.searchMenus'),
      noResults: t('commandSearch.noResults'),
    }),
  );
  useEffect(() => {
    ribbonTabsRef.current = addins.applyTabs(allRibbonTabs);
  });
  const openMenuNow = docMenu.open;
  /** What the menu offers to paste is read first; a slow clipboard does not hold it up. */
  const openDocMenu = async (m: DocMenu) => {
    menuPoint.current = { left: m.x, top: m.y };
    const late = new Promise<null>((resolve) => setTimeout(() => resolve(null), 150));
    const record = m.context === 'comment' ? null : controller.current?.clipboardRecord();
    setPasteOffer((await Promise.race([record, late]).catch(() => null)) ?? null);
    openMenuNow(m);
  };
  const prepareSynonyms = thesMenu.prepare;
  // The right click (DocumentView callback) and Shift+F10 reach the menu through refs.
  useEffect(() => {
    contextMenuAt.current = async (e) => {
      const c = controller.current;
      if (!c || !store.getState().doc || Date.now() - keyMenuAt.current < 600) return;
      setMini(null);
      const at = { x: e.clientX, y: e.clientY };
      const balloon =
        e.target instanceof Element
          ? e.target.closest<HTMLElement>('[data-testid="markup-balloon"][data-kind="comment"]')
          : null;
      if (balloon) {
        const id = Number(balloon.dataset.id);
        if (Number.isFinite(id)) await c.run({ cmd: 'selectComment', id });
        await openDocMenu({ ...at, context: 'comment' });
        return;
      }
      const r = await c.query({ cmd: 'spellAt', page: e.page, x: e.x, y: e.y });
      if (r?.zone) {
        const area = { page: e.page, header: r.zone === 'header' };
        await openDocMenu({ ...at, context: 'header', area });
        return;
      }
      if (r?.spell) {
        await openDocMenu({ ...at, context: 'spelling', spell: r.spell, testId: 'spell-menu' });
        return;
      }
      // A right click outside the selection moves the caret there first.
      const inside = (store.getState().edit?.rects ?? []).some(
        (b) =>
          b.page === e.page && e.x >= b.x && e.x <= b.x + b.w && e.y >= b.y && e.y <= b.y + b.h,
      );
      if (!inside)
        await c.run({ cmd: 'click', page: e.page, x: e.x, y: e.y, extend: false, count: 1 });
      const context = docMenuContext(store.getState());
      // Only text has synonyms; asking for the word would drop the address of the object.
      if (TEXT_MENUS.has(context)) prepareSynonyms((await docWordAtCaret((x) => c.run(x)))?.word);
      await openDocMenu({ ...at, context });
    };
    menuAtCaret.current = () => {
      if (!store.getState().doc) return;
      const host = viewHost.current;
      const sels = host?.querySelectorAll('.bo-sel, .bo-object-handles');
      const at =
        menuPointOf(host?.querySelector('.bo-caret')) ??
        menuPointOf(sels?.[sels.length - 1]) ??
        menuPointOf(host);
      if (!at) return;
      const c = controller.current;
      void (c ? docWordAtCaret((x) => c.run(x)) : Promise.resolve(null)).then((w) => {
        prepareSynonyms(w?.word);
        void openDocMenu({ ...at, context: docMenuContext(store.getState()) });
      });
    };
  });

  // Mini toolbar (CORE-UI-003): the font group's commands near a selection made with the mouse.
  const miniIds = [
    'format.bold',
    'format.italic',
    'format.underline',
    'format.growStep',
    'format.shrinkStep',
    'format.bullets',
    'format.numbering',
    'format.painter',
  ];
  const homeItems = new Map<string, RibbonItem>(
    tabs.flatMap((tb) => tb.groups.flatMap((g) => g.items.map((i) => [i.id, i] as const))),
  );
  const miniItems: RibbonItem[] = mini
    ? [
        custom(
          'format.fontFamily',
          <FontFamilyPicker
            format={fs}
            fonts={state.fonts}
            run={runCommand}
            disabled={noDoc}
            onDone={focusDoc}
            testId="mini-font-family"
          />,
        ),
        custom(
          'format.fontSize',
          <FontSizeBox
            format={fs}
            run={runCommand}
            disabled={noDoc}
            onDone={focusDoc}
            testId="mini-font-size"
          />,
        ),
        ...miniIds.flatMap((id) => homeItems.get(id) ?? []),
        custom(
          'format.color',
          <ColorPicker
            kind="color"
            label={t('commands.format.color')}
            testId="mini-text-color"
            value={fs ? textColorOf(fs) : undefined}
            disabled={noDoc}
            onPick={(hex) => void runFocus({ cmd: 'formatText', format: { kind: 'color', hex } })}
          />,
        ),
        custom(
          'format.highlight',
          <ColorPicker
            kind="highlight"
            label={t('commands.format.highlight')}
            testId="mini-highlight-color"
            value={fs?.highlight}
            disabled={noDoc}
            onPick={(hex) =>
              void runFocus({ cmd: 'formatText', format: { kind: 'highlight', hex } })
            }
          />,
        ),
        custom(
          'mini.styles',
          <Popover
            label={t('miniToolbar.styles')}
            testId="mini-styles"
            disabled={noDoc}
            trigger={<span>{t('miniToolbar.styles')} ▾</span>}
          >
            {(close) => (
              <div role="menu" aria-label={t('miniToolbar.styles')}>
                {['style.normal', 'style.title', 'style.heading1', 'style.heading2'].flatMap(
                  (id) => {
                    const it = homeItems.get(id);
                    return it
                      ? [
                          <button
                            key={id}
                            type="button"
                            role="menuitem"
                            data-mini-command={id}
                            style={{ display: 'block', width: '100%', textAlign: 'left' }}
                            onClick={() => {
                              close();
                              setMini(null);
                              it.onSelect();
                            }}
                          >
                            {it.label}
                          </button>,
                        ]
                      : [];
                  },
                )}
              </div>
            )}
          </Popover>,
        ),
      ]
    : [];
  const goToPara = (para: number) =>
    void runFocus({
      cmd: 'setSelection',
      selection: { anchor: { p: para, o: 0 }, focus: { p: para, o: 0 } },
    });
  return (
    <BlueFluentProvider
      app={app}
      mode={resolvedTheme}
      className={`bo-root ${styles.root}`}
      data-theme={resolvedTheme}
      data-app={app}
      lang={state.language}
    >
      <TitleBar
        app={app}
        appName={host?.brandName ? `${host.brandName} · ${appName}` : appName}
        docName={state.untitled ? plainName(state.doc?.name ?? '') : (state.doc?.name ?? '')}
        saveState={
          state.doc
            ? state.recovered || state.edit?.modified || leave.asking
              ? 'unsaved'
              : 'saved'
            : null
        }
        saveLabel={t(
          state.recovered
            ? 'titleBar.recovered'
            : state.edit?.modified || leave.asking
              ? 'titleBar.unsaved'
              : 'titleBar.saved',
        )}
        quickAccessLabel={t('titleBar.quickAccess')}
        // Desktop: the title bar is the window caption (ADR-0016).
        window={titleBarWindow(platform.window.chrome, t)}
        search={{
          label: t('commandSearch.placeholder'),
          shortcut: 'Alt+Q',
          onOpen: () => setSearchOpen(true),
        }}
        quickAccess={
          ribbonCustom.below
            ? []
            : ribbonCustom.quickAccess(
                [...tabs, ...contextTabs],
                scriptBindings.quickAccess.map((sc) => ({
                  id: `script.run.${sc.id}`,
                  icon: 'script.run',
                  label: t('script.runBound', { name: sc.name }),
                  shortcut: sc.shortcut,
                  enabled: !!state.doc,
                  onSelect: () => void registry.execute(`script.run.${sc.id}`, store.getState()),
                })),
              )
        }
        actions={
          <>
            {host?.showShare && (
              <button type="button" className={styles.hostButton} onClick={host.onShare}>
                <Share2 size={14} /> {t('host.share')}
              </button>
            )}
            {host?.showClose && (
              <button
                type="button"
                className={styles.hostButton}
                onClick={host.onClose}
                aria-label={t('host.close')}
              >
                <X size={16} />
              </button>
            )}
          </>
        }
      />
      {app === 'doc' ? (
        <>
          <CommandSearch
            tabs={[...tabs, ...contextTabs, docTabs.searchOnly]}
            open={searchOpen}
            onClose={() => {
              setSearchOpen(false);
              view.current?.focus();
            }}
            labels={{
              title: t('commandSearch.title'),
              placeholder: t('commandSearch.placeholder'),
              noResults: t('commandSearch.noResults'),
            }}
          />
          {!(state.focusMode && state.doc) && (
            <Ribbon
              // File commands live on the File screen (CORE-UI-002); search still finds them.
              tabs={addins.applyTabs([...tabs.filter((x) => x.id !== 'file'), ...contextTabs])}
              // A contextual tab whose object is no longer selected falls back in the ribbon.
              value={tab}
              onValueChange={setTab}
              labels={ribbonLabels(t)}
              autoActivate={AUTO_CONTEXTS}
              fileMenu={{
                label: t('ribbon.tabs.file'),
                open: backstage,
                onOpen: () => {
                  setPrintOpen(false);
                  setBackstage(true);
                },
              }}
              {...ribbonCustom.ribbonProps()}
            />
          )}
          {ribbonCustom.below && !(state.focusMode && state.doc) && (
            <QuickAccessBar
              below
              label={ribbonCustom.qatLabel}
              items={ribbonCustom.quickAccess([...tabs, ...contextTabs])}
            />
          )}
          <main
            ref={workspace}
            className={styles.workspace}
            data-view={state.viewMode}
            data-focus={state.focusMode ? 'true' : undefined}
          >
            {rulersOn && (
              <Rulers
                box={pageBox}
                format={fs}
                run={runFocus}
                language={state.language}
                disabled={noDoc}
                table={caretTable}
              />
            )}
            <div
              ref={viewHost}
              className={`${styles.viewHost} ${rulersOn ? styles.withRulers : ''}`}
              style={splitOn ? { ...hostStyle, bottom: splitEdge(1) } : hostStyle}
              data-testid="document-view"
              // A right click right after Shift+F10 is one of its own.
              onPointerDownCapture={() => (keyMenuAt.current = 0)}
              data-marks={state.showMarks ? 'true' : undefined}
            />
            {draw.layer}
            {splitOn && (
              <>
                <div
                  role="separator"
                  aria-orientation="horizontal"
                  aria-label={t('windows.splitBar')}
                  aria-valuemin={Math.round(SPLIT_MIN * 100)}
                  aria-valuemax={Math.round((1 - SPLIT_MIN) * 100)}
                  aria-valuenow={Math.round((state.split ?? SPLIT_DEFAULT) * 100)}
                  tabIndex={0}
                  data-testid="split-bar"
                  className={viewStyles.splitBar}
                  style={{
                    left: hostStyle?.left ?? 0,
                    right: hostStyle?.right ?? 0,
                    top: splitEdge(0),
                  }}
                  onDoubleClick={() => store.setState({ split: null })}
                  onKeyDown={(e) => {
                    const step = e.key === 'ArrowUp' ? -0.05 : e.key === 'ArrowDown' ? 0.05 : 0;
                    if (!step) return;
                    e.preventDefault();
                    e.stopPropagation();
                    store.setState({ split: clampSplit((state.split ?? SPLIT_DEFAULT) + step) });
                  }}
                  onPointerDown={(e) => {
                    e.preventDefault();
                    e.currentTarget.setPointerCapture(e.pointerId);
                  }}
                  onPointerMove={(e) => {
                    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
                    const box = workspace.current?.getBoundingClientRect();
                    if (!box) return;
                    const top = box.top + splitInsets.top;
                    const total = box.height - splitInsets.top - splitInsets.bottom;
                    store.setState({ split: dragSplit(total, e.clientY - top) });
                  }}
                />
                <div
                  ref={splitHost}
                  className={`${styles.viewHost} ${rulersOn ? styles.withRulers : ''}`}
                  style={{ ...hostStyle, top: splitEdge(2) }}
                  data-testid="document-view-split"
                />
              </>
            )}
            {/* Over both panes. */}
            {framesOn && draw.state.tool === 'select' && (
              <TableFrames
                workspace={workspace}
                views={drawViews}
                pageBox={pageBox}
                caret={caretTable}
                revision={state.layoutVersion}
                onPage={state.viewMode === 'print'}
                query={queryCommand}
                run={runInTable}
              />
            )}
            {framesOn && state.edit?.math && pageBox && draw.state.tool === 'select' && (
              <EquationFrame
                box={pageBox}
                math={state.edit.math}
                equation={state.edit.equation}
                run={runCommand}
                onSave={() => void registry.execute('equation.save', store.getState())}
                onDone={focusDoc}
              />
            )}
            <TaskPaneHost
              layout={paneLayout}
              onLayout={setPaneLayout}
              panes={paneDefs}
              onClose={closeTaskPane}
              labels={taskPaneLabels(t)}
              focusApp={focusDoc}
            />
            {state.viewMode === 'outline' && state.doc && (
              <div
                className={viewStyles.outlineHost}
                style={{ left: insets.left, right: insets.right }}
              >
                <OutlineView
                  level={state.outlineLevel}
                  onLevel={(outlineLevel) => store.setState({ outlineLevel })}
                  items={state.outline}
                  caretPara={state.edit?.selection.focus.p}
                  run={runCommand}
                  onCommand={(id) => void registry.execute(id, store.getState())}
                  onClose={(para) => {
                    store.setState({ viewMode: 'print' });
                    if (para !== undefined) goToPara(para);
                    else view.current?.focus();
                  }}
                />
              </div>
            )}
            {state.viewMode === 'read' && state.doc && (
              <ReadMode
                name={state.doc.name}
                pages={state.doc.pages}
                start={state.page}
                renderPage={renderThumb}
                layout={async (column, page) => {
                  sentLayout.current = 'read';
                  const r = await controller.current?.run({
                    cmd: 'setViewLayout',
                    ...(column ? { mode: 'read', ...column } : { mode: 'print' }),
                    anchorPage: page,
                  });
                  return r?.anchorPage ?? page;
                }}
                onExit={(page) => {
                  const back = beforeRead.current;
                  store.setState({ viewMode: back === 'read' ? 'print' : back });
                  requestAnimationFrame(() => view.current?.scrollToPage(page));
                  view.current?.focus();
                }}
              />
            )}
            {state.focusedReader && state.doc && (
              <FocusedReader
                name={state.doc.name}
                blocks={state.focusedReader.blocks}
                start={state.focusedReader.start}
                speech={platform.speech}
                settings={platform.shell}
                highContrast={resolvedTheme === 'hc'}
                onExit={() => {
                  store.setState({ focusedReader: null });
                  view.current?.focus();
                }}
              />
            )}
            {state.focusMode && state.doc && (
              <button
                type="button"
                className={viewStyles.focusExit}
                data-testid="focus-exit"
                onClick={() => {
                  store.setState({ focusMode: false });
                  view.current?.focus();
                }}
              >
                {t('views.focus.exit')}
              </button>
            )}
            {state.reviewingPane && state.doc && (
              <ReviewingPane
                review={state.review}
                run={runCommand}
                language={state.language}
                dock={state.reviewingPane}
                style={
                  state.reviewingPane === 'left'
                    ? { left: insets.left }
                    : { left: insets.left, right: insets.right }
                }
                onDock={(reviewingPane) => store.setState({ reviewingPane })}
                onClose={() => store.setState({ reviewingPane: null })}
              />
            )}
            {state.edit?.control && !isContents(state.edit.control) && (
              <ControlBar
                control={state.edit.control}
                run={runCommand}
                onProperties={() => store.setState({ dialog: 'controlProps' })}
                onPicture={() => void registry.execute('controls.picture', store.getState())}
              />
            )}
            {state.edit?.formField && (
              <FormFieldBar
                info={state.edit.formField}
                protection={state.edit.protection ?? null}
                run={runCommand}
              />
            )}
            {state.panel === 'xmlMapping' && state.doc && (
              <XmlMappingPane
                run={runCommand}
                edit={state.edit}
                control={state.edit?.control ?? null}
                pickFile={async () => (await platform.files.openFile(['.xml']))?.bytes ?? null}
                onClose={closePanel}
              />
            )}
            {state.panel === 'notes' && (
              <NotesPanel
                run={runCommand}
                onClose={closePanel}
                section={state.edit?.format.section}
              />
            )}
            {state.dialog === 'pageSetup' && (
              <PageSetupDialog
                format={fs}
                run={runCommand}
                query={queryCommand}
                language={state.language}
                onSetDefault={(setup) => {
                  savePageDefaults(setup);
                  store.setState({ status: { kind: 'info', key: 'status.pageDefault' } });
                }}
                onLineNumbers={() => store.setState({ dialog: 'lineNumbers' })}
                onBorders={() => store.setState({ dialog: 'pageBorders' })}
                onClose={closeDialog}
              />
            )}
            {picture.dialogs}
            {objects.dialogs}
            {drawingPreview.overlay}
            {state.pointEdit && (
              <EditPointsOverlay
                key={state.pointEdit}
                of={state.pointEdit}
                query={queryCommand}
                run={runCommand}
                boxOnScreen={pageBoxOnScreen}
                viewport={pagesOnScreen}
                edit={state.edit}
                onHistory={(cmd) => void runCommand({ cmd })}
                onError={(code) => fail('drawingPoints.failed', code)}
                onExit={() => {
                  store.setState({ pointEdit: null });
                  focusDoc();
                }}
              />
            )}
            {(state.dialog === 'picturePosition' ||
              state.dialog === 'drawingWrap' ||
              state.dialog === 'drawingSize') && (
              <DrawingLayoutDialog
                tab={
                  state.dialog === 'drawingSize'
                    ? 'size'
                    : state.dialog === 'drawingWrap'
                      ? 'wrap'
                      : 'position'
                }
                run={runCommand}
                query={queryCommand}
                onError={(code) => fail('drawingLayout.failed', code)}
                language={state.language}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'tableProperties' && (
              <TablePropertiesDialog
                format={fs}
                run={runCommand}
                steps={runSteps}
                language={state.language}
                onBorders={() => store.setState({ dialog: 'tableBorders' })}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'insertTable' && (
              <InsertTableDialog
                run={runCommand}
                steps={runSteps}
                language={state.language}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'tableSort' && (
              <SortDialog table={fs?.table} run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'cellDirection' && (
              <CellDirectionDialog table={fs?.table} run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'tableFormula' && (
              <FormulaDialog table={fs?.table} run={runCommand} onClose={closeDialog} />
            )}
            {(state.dialog === 'textToTable' || state.dialog === 'tableToText') && (
              <ConvertDialog
                toTable={state.dialog === 'textToTable'}
                run={runCommand}
                onClose={closeDialog}
              />
            )}
            {chartDialog && (
              <ChartDialog
                open
                mode={chartDialog.mode}
                initial={chartDialog.initial}
                onClose={() => {
                  setChartDialog(null);
                  focusDoc();
                }}
                onApply={(d) => {
                  const mode = chartDialog.mode;
                  setChartDialog(null);
                  if (mode === 'edit' && sameDraft(d, chartDialog.initial)) {
                    focusDoc();
                    return;
                  }
                  void runCommand(chartCommand(mode, d, t)).then((r) => {
                    if (r?.error) fail('errors.chart', r.error);
                    // The data of a new chart is edited once it is there.
                    if (mode === 'insert' && r?.chart && !r.error)
                      setChartDialog({ mode: 'edit', initial: chartDraftOf(r.chart) });
                    else focusDoc();
                  });
                }}
                preview={previewChart}
              />
            )}
            {chartTemplateOpen && (
              <SaveChartTemplateDialog
                load={chartGallery}
                onClose={() => setChartTemplateOpen(false)}
                onSaved={(name) =>
                  store.setState({
                    status: { kind: 'info', key: 'chartDesign.templateSaved', params: { name } },
                  })
                }
              />
            )}
            {smartArtDialog && (
              <SmartArtDialog
                mode={smartArtDialog.mode}
                initial={smartArtDialog.initial}
                loadPreviews={loadSmartArtPreviews}
                pickPicture={pickSmartArtPicture}
                onClose={() => {
                  setSmartArtDialog(null);
                  focusDoc();
                }}
                onApply={(d) => {
                  const mode = smartArtDialog.mode;
                  setSmartArtDialog(null);
                  void runCommand(
                    mode === 'insert'
                      ? { cmd: 'insertSmartArt', ...d }
                      : { cmd: 'setSmartArt', ...d },
                  ).then((r) => {
                    if (r?.error) fail('errors.smartArt', r.error);
                    focusDoc();
                  });
                }}
              />
            )}
            {smartPane && docSmart && (
              <SmartArtTextPane
                items={docSmart.items}
                node={smartNode}
                onNode={setSmartNode}
                onCommit={(items) => smartApplyDoc({ cmd: 'setSmartArt', items })}
                onClose={() => {
                  setSmartPane(false);
                  focusDoc();
                }}
                anchor={smartBox}
                labels={smartArtDesignLabels(t).pane}
              />
            )}
            {docSmart &&
              smartScreen?.frame &&
              (() => {
                // The selected diagram: its frame with the text pane arrow on the left edge, the
                // current shape marked, the live preview of a gallery choice over it.
                const b = smartScreen.frame;
                return (
                  <>
                    <SmartArtSelection
                      position="fixed"
                      frame={b}
                      node={smartPreview || !smartNodeBox ? null : smartScreen.node}
                      nodeIndex={smartNode}
                    />
                    {smartPreview && (
                      <SmartArtLivePreview svg={smartPreview} style={{ position: 'fixed', ...b }} />
                    )}
                    <SmartArtPaneToggle
                      open={smartPane}
                      label={t('slideEditor.smartart.pane.toggle')}
                      style={{ position: 'fixed', left: b.left, top: b.top + b.height / 2 }}
                      onToggle={() => setSmartPane((v) => !v)}
                    />
                  </>
                );
              })()}
            {state.dialog === 'equation' && (
              <EquationDialog
                initial={state.edit?.equation ?? null}
                templates={equationTemplates}
                onClose={closeDialog}
                onInsert={(text, latex, display, numbered) => {
                  const replace = !!store.getState().edit?.equation;
                  closeDialog();
                  void runFocus({
                    cmd: 'insertEquation',
                    text,
                    latex,
                    display,
                    replace,
                    numbered: numbered && !replace ? t('equation.numberLabel') : undefined,
                  });
                }}
              />
            )}
            {state.dialog === 'drawGrid' && (
              <DrawGridDialog
                settings={state.drawGrid}
                shown={state.gridlines}
                language={state.language}
                onApply={(drawGrid, gridlines) => {
                  keepGrid(drawGrid);
                  store.setState({ drawGrid, gridlines });
                }}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'equationOptions' && (
              <EquationOptionsDialog
                run={runCommand}
                query={queryCommand}
                language={state.language}
                onMathAutoCorrect={() => store.setState({ dialog: 'mathAutoCorrect' })}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'mathAutoCorrect' && (
              <MathAutoCorrectDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'autoCorrect' && (
              <AutoCorrectDialog
                run={runCommand}
                onClose={closeDialog}
                onAutoFormat={() => {
                  closeDialog();
                  void registry.execute('format.autoFormat', store.getState());
                }}
                onMath={() => store.setState({ dialog: 'mathAutoCorrect' })}
              />
            )}
            {macroViewer.open && (
              <MacroViewer
                load={loadMacros}
                onConvert={macroViewer.convert}
                onClose={macroViewer.close}
              />
            )}
            {leave.dialog}
            {restoring && (
              <Dialog
                open
                onOpenChange={() => setRestoring(null)}
                title={t('recovery.saveTitle')}
                testId="recovery-ask"
                footer={
                  <>
                    <button
                      type="button"
                      className={styles.dialogPrimary}
                      onClick={() => void answerRestore(true)}
                    >
                      {t('recovery.save')}
                    </button>
                    <button
                      type="button"
                      className={styles.dialogButton}
                      onClick={() => void answerRestore(false)}
                    >
                      {t('recovery.dontSave')}
                    </button>
                    <button
                      type="button"
                      className={styles.dialogButton}
                      onClick={() => setRestoring(null)}
                    >
                      {t('security.cancel')}
                    </button>
                  </>
                }
              >
                <p>
                  {t('recovery.savePrompt', { name: state.doc?.name ?? '', copy: restoring.name })}
                </p>
              </Dialog>
            )}
            {state.dialog === 'checkDocument' && (
              <DocCheckDocumentDialog
                run={runCommand}
                initialTab={checkTab}
                onClose={() => {
                  setCheckTab(undefined);
                  closeDialog();
                }}
              />
            )}
            {state.dialog === 'formField' && state.edit?.formField && (
              <FormFieldDialog
                info={state.edit.formField}
                onClose={closeDialog}
                onApply={(cmd) => {
                  closeDialog();
                  void runFocus(cmd);
                }}
              />
            )}
            {state.dialog === 'lockTracking' && (
              <LockTrackingDialog
                review={state.review}
                onClose={closeDialog}
                onApply={(cmd) => {
                  void runCommand(cmd).then((r) => {
                    if (r && !r.error) {
                      closeDialog();
                      focusDoc();
                    }
                  });
                }}
              />
            )}
            {state.dialog === 'protectForms' && (
              <ProtectFormsDialog
                protection={state.edit?.protection ?? null}
                sections={state.edit?.format.section?.count ?? 1}
                onClose={closeDialog}
                onApply={(cmd) => {
                  void runCommand(cmd).then((r) => {
                    if (r && !r.error) {
                      closeDialog();
                      focusDoc();
                    }
                  });
                }}
              />
            )}
            {state.dialog === 'spellCheck' && (
              <SpellCheckDialog
                run={runCommand}
                onClose={closeDialog}
                onShow={(i) => {
                  // Select a word of the main text so it shows behind the dialog.
                  if (i.story.kind === 'body')
                    void controller.current?.run({
                      cmd: 'setSelection',
                      selection: {
                        anchor: { p: i.para, o: i.start },
                        focus: { p: i.para, o: i.end },
                      },
                    });
                }}
              />
            )}
            {state.dialog === 'wordCount' && (
              <WordCountDialog
                query={queryDoc}
                notes={state.countNotes}
                onNotes={(on) => {
                  keepCountNotes(on);
                  store.setState({ countNotes: on });
                }}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'language' && (
              <LanguageDialog
                run={runCommand}
                lang={fs?.lang ?? null}
                noProof={fs?.noProof ?? false}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'adminFormat' && (
              <AdminFormatDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'fieldCode' && (
              <FieldCodeDialog
                initial=""
                onClose={closeDialog}
                onInsert={(instr) => {
                  closeDialog();
                  void insertFieldAsking(instr);
                }}
              />
            )}
            {autoText.tip && !state.edit?.story && (
              <AutoTextTip
                tip={autoText.tip}
                caret={state.edit?.caret ?? null}
                toClient={toClient}
                onAccept={() => {
                  acceptAutoText();
                  focusDoc();
                }}
              />
            )}
            {fieldEdit && (
              <FieldCodeEditor
                key={`${fieldEdit.rect.page}:${fieldEdit.rect.x}:${fieldEdit.rect.y}`}
                rect={fieldEdit.rect}
                initial={fieldEdit.initial}
                toClient={toClient}
                scroller={scrollerOf}
                onCommit={(code, update) => void commitFieldCode(code, update)}
              />
            )}
            {state.edit?.control && dropKind(state.edit.control) && !fieldEdit && (
              <ControlDropDown
                control={state.edit.control}
                toClient={toClient}
                scroller={scrollerOf}
                open={dropOpen}
                onOpenChange={(o) => {
                  setDropOpen(o);
                  if (!o) focusDoc();
                }}
                onPick={(v) => void pickInControl(v)}
                blocks={galleryBlocks}
                lang={
                  state.edit.control.lid ?? (i18nInstance.language === 'vi-VN' ? 'vi-VN' : 'en-US')
                }
              />
            )}
            {fieldAsk && (
              <FieldPromptDialog
                prompts={fieldAsk.prompts}
                onDone={(answers) => {
                  setFieldAsk(null);
                  fieldAsk.done(answers);
                }}
              />
            )}
            {state.dialog === 'controlProps' && state.edit?.control && (
              <ControlPropsDialog
                control={state.edit.control}
                onClose={closeDialog}
                onApply={(props) => {
                  closeDialog();
                  void runFocus({ cmd: 'setControlProps', props });
                }}
              />
            )}
            {state.dialog === 'control' && (
              <ControlDialog
                onClose={closeDialog}
                onInsert={(cmd) => {
                  closeDialog();
                  void runFocus(cmd);
                }}
              />
            )}
            {state.dialog === 'editField' && state.edit?.field && (
              <FieldDialog
                code={state.edit.field.code}
                onClose={closeDialog}
                onInsert={(instr) => {
                  closeDialog();
                  void commitFieldCode(instr, true).then(focusDoc);
                }}
                onInclude={closeDialog}
              />
            )}
            {state.dialog === 'field' && (
              <FieldDialog
                onClose={closeDialog}
                onInsert={(instr) => {
                  closeDialog();
                  void insertFieldAsking(instr);
                }}
                onInclude={(kind, bookmark) => {
                  closeDialog();
                  void includeFile(platform.files, runCommand, kind, bookmark)
                    .then((r) => {
                      if (r?.error) fail(includeError(r.error), r.error);
                      view.current?.focus();
                    })
                    .catch((e) => fail('errors.open', e));
                }}
              />
            )}
            {state.dialog === 'onlineVideo' && (
              <OnlineVideoDialog
                onClose={closeDialog}
                onInsert={(url, title) => {
                  closeDialog();
                  void (async () => {
                    try {
                      const c = controller.current;
                      const poster = await videoPoster(url, title);
                      await c?.insertImage(poster, 'video.png');
                      // Under the poster, a line linking to the video (Ctrl+click opens it).
                      await c?.run({ cmd: 'splitParagraph' });
                      await c?.run({
                        cmd: 'setLink',
                        target: url,
                        display: `▶ ${title.trim() || url}`,
                      });
                      view.current?.focus();
                    } catch (e) {
                      fail('errors.image', e);
                    }
                  })();
                }}
              />
            )}
            {(state.dialog === 'tableStyleModify' || state.dialog === 'tableStyleNew') && (
              <TableStyleHost
                which={state.dialog === 'tableStyleNew' ? 'new' : 'modify'}
                from={state.edit?.format.table?.style}
                query={queryCommand}
                run={runCommand}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'link' && (
              <LinkDialog
                current={state.edit?.format.link}
                extra={state.edit?.format.linkExtra}
                ofObject={!!state.edit?.format.drawing}
                query={queryCommand}
                run={(cmd) => void runFocus(cmd)}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'pasteSpecial' && pasteClip && (
              <PasteSpecialDialog
                clip={pasteClip}
                onClose={closeDialog}
                onPaste={(form) => {
                  void controller.current?.pasteSpecial(pasteClip, form);
                  focusDoc();
                }}
              />
            )}
            {state.dialog === 'newListStyle' && (
              <ListFromCaret query={queryCommand} run={runCommand} newStyle onClose={closeDialog} />
            )}
            {state.dialog === 'defineList' && (
              <ListFromCaret query={queryCommand} run={runCommand} onClose={closeDialog} />
            )}
            {balloon && (
              <BalloonThread
                key={balloon.id}
                at={balloon}
                review={state.review}
                run={runCommand}
                language={state.language}
                people={platform.people}
                onClose={closeBalloon}
              />
            )}
            {screenClip && (
              <ScreenClipDialog
                png={screenClip}
                onInsert={(png) => {
                  setScreenClip(null);
                  void controller.current
                    ?.insertPicture(png, 'Screen clipping.png')
                    .then(() => focusDoc());
                }}
                onClose={() => {
                  setScreenClip(null);
                  focusDoc();
                }}
              />
            )}
            {bookmarkOpen && (
              <BookmarkDialog
                list={async () =>
                  (await controller.current?.query({ cmd: 'bookmarkList' }))?.bookmarks ?? []
                }
                add={async (name) => {
                  const r = await controller.current?.run({ cmd: 'bookmarkAdd', name });
                  return r?.error ?? null;
                }}
                remove={async (name) => {
                  await controller.current?.run({ cmd: 'bookmarkDelete', name });
                }}
                goTo={async (name) => {
                  await controller.current?.run({ cmd: 'bookmarkGoTo', name });
                }}
                onClose={() => {
                  setBookmarkOpen(false);
                  focusDoc();
                }}
              />
            )}
            {sortOpen && (
              <SortTextDialog
                onSort={(cmd) => void runCommand(cmd)}
                onClose={() => {
                  setSortOpen(false);
                  focusDoc();
                }}
              />
            )}
            {findRecipientOpen && (
              <FindRecipientDialog
                merge={state.merge}
                run={runCommand}
                onClose={() => {
                  setFindRecipientOpen(false);
                  focusDoc();
                }}
              />
            )}
            {mergeCheckOpen && (
              <MergeCheckDialog
                merge={state.merge}
                saveDocx={saveDocxForCheck}
                onMatchFields={() => {
                  setMergeCheckOpen(false);
                  setMatchFieldsOpen(true);
                }}
                onClose={() => {
                  setMergeCheckOpen(false);
                  focusDoc();
                }}
              />
            )}
            {matchFieldsOpen && (
              <MatchFieldsDialog
                merge={state.merge}
                onClose={() => {
                  setMatchFieldsOpen(false);
                  focusDoc();
                }}
              />
            )}
            {mergeBlock && (
              <MergeBlockDialog
                kind={mergeBlock}
                merge={state.merge}
                run={runCommand}
                onClose={() => {
                  setMergeBlock(null);
                  focusDoc();
                }}
              />
            )}
            {state.dialog === 'tableBorders' && (
              <ParagraphBordersDialog
                table
                run={runCommand}
                steps={runSteps}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'alignTab' && (
              <AlignTabDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'paragraphBorders' && (
              <ParagraphBordersDialog
                run={runCommand}
                steps={runSteps}
                query={queryCommand}
                shading={state.edit?.format?.shading ?? null}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'dateTime' && (
              <DateTimeDialog language={state.language} run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'altText' && (
              <AltTextDialog
                query={(c) => controller.current?.query(c) ?? Promise.resolve(null)}
                run={runCommand}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'zoom' && (
              <ZoomDialog
                zoom={state.zoom}
                onClose={closeDialog}
                onApply={(c) => {
                  const v = activeView();
                  if (!v) return;
                  if (c.kind === 'pageWidth') v.fitWidth();
                  else if (c.kind === 'textWidth') {
                    const s = state.edit?.format.section;
                    if (s)
                      v.fitText(s.marginLeft / 20, (s.width - s.marginLeft - s.marginRight) / 20);
                  } else if (c.kind === 'pages') v.showPagesAcross(c.across, c.down, true);
                  else v.setZoom(c.zoom);
                }}
              />
            )}
            {state.dialog === 'paragraph' && (
              <ParagraphDialog
                format={state.edit?.format ?? null}
                language={state.language}
                run={runCommand}
                query={queryCommand}
                onTabs={() => store.setState({ dialog: 'tabs' })}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'tabs' && (
              <TabsDialog
                tabs={state.edit?.format?.tabs ?? []}
                language={state.language}
                run={runCommand}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'setNumbering' && (
              <SetNumberingDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'columns' && (
              <ColumnsDialog run={runCommand} language={state.language} onClose={closeDialog} />
            )}
            {state.dialog === 'lineNumbers' && (
              <LineNumbersDialog run={runCommand} language={state.language} onClose={closeDialog} />
            )}
            {state.dialog === 'pdfExport' && (
              <PdfExportDialog
                app="doc"
                onClose={closeDialog}
                onExport={(c) => exportPdfWith.current?.(c)}
              />
            )}
            {state.dialog === 'manualHyphen' && (
              <ManualHyphenDialog run={runCommand} query={queryCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'hyphenation' && (
              <HyphenationDialog
                run={runCommand}
                language={state.language}
                onManual={() => store.setState({ dialog: 'manualHyphen' })}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'pageNumbers' && (
              <PageNumberDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'textDirection' && (
              <TextDirectionDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'dropCap' && (
              <DropCapDialog run={runCommand} language={state.language} onClose={closeDialog} />
            )}
            {state.dialog === 'fontEffects' && (
              <FontDialog
                run={runCommand}
                steps={runSteps}
                fonts={state.fonts}
                onClose={closeDialog}
                onSetDefault={(font, size) => {
                  // Font › Set As Default (this document): §17.7.5.1 docDefaults rPrDefault.
                  closeDialog();
                  const format: Record<string, string | number> = {};
                  if (font) format.font = font;
                  if (size) format.size = size;
                  if (Object.keys(format).length === 0) return;
                  void runFocus({ cmd: 'setDocDefaults', format }).then(() =>
                    store.setState({ status: { kind: 'info', key: 'status.fontDefault' } }),
                  );
                }}
              />
            )}
            {state.dialog === 'phoneticGuide' && (
              <PhoneticGuideDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'combineChars' && (
              <CombineCharsDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'encloseChars' && (
              <EncloseDialog run={runCommand} onClose={closeDialog} />
            )}
            {isReferenceDialog(state.dialog) && (
              <ReferenceDialog
                which={state.dialog}
                run={runCommand}
                language={state.language}
                onClose={closeDialog}
                onOpen={(dialog) => store.setState({ dialog })}
                pickFile={async () => {
                  const f = await platform.files.openFile([
                    '.docx',
                    '.docm',
                    '.dotx',
                    '.doc',
                    '.odt',
                  ]);
                  return f ? { name: f.name, base64: bytesToBase64(f.bytes) } : null;
                }}
              />
            )}
            {(state.dialog === 'compareDocuments' || state.dialog === 'combineDocuments') && (
              <CompareDialog
                mode={state.dialog === 'compareDocuments' ? 'compare' : 'combine'}
                openName={state.doc?.name ?? ''}
                author={platform.auth.user?.name ?? ''}
                pickFile={() => platform.files.openFile(['.docx', '.odt', '.doc'])}
                recent={comparable.map((r) => ({
                  name: r.name,
                  read: () =>
                    (platform.files.openPath?.(r.path) ?? Promise.resolve(null)).catch((e) => {
                      fail('errors.open', e);
                      return null;
                    }),
                }))}
                onApply={(r) => void compareDocuments(r)}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'caption' && (
              <CaptionDialog
                run={runCommand}
                onTable={!!state.edit?.format.table}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'crossReference' && (
              <CrossReferenceDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'footnotes' && (
              <FootnoteDialog
                run={runCommand}
                sections={state.edit?.format.section?.count ?? 1}
                canInsert={!state.edit?.story}
                onClose={closeDialog}
              />
            )}
            {isCitationDialog(state.dialog) && (
              <CitationDialog
                which={state.dialog}
                run={runCommand}
                settings={platform.shell}
                files={platform.files}
                language={state.language}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'pageBorders' && (
              <ParagraphBordersDialog
                initialTab="page"
                run={runCommand}
                steps={runSteps}
                query={queryCommand}
                shading={state.edit?.format?.shading ?? null}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'fillEffects' && (
              <FillEffectsDialog
                run={runCommand}
                query={queryCommand}
                onClose={closeDialog}
                pickPicture={async () => {
                  const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif']);
                  return f ? { name: f.name, base64: bytesToBase64(f.bytes) } : null;
                }}
              />
            )}
            {state.dialog === 'customColors' && (
              <CustomColorsDialog run={runDesign} onClose={closeDialog} />
            )}
            {state.dialog === 'customFonts' && (
              <CustomFontsDialog
                run={runDesign}
                fonts={state.fonts.map((f) => f.name)}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'saveStyleSet' && (
              <SaveStyleSetDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'customSpacing' && (
              <CustomSpacingDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'signatureLine' && (
              <InsertSignatureLineDialog
                onClose={closeDialog}
                onInsert={(spec) => {
                  closeDialog();
                  void runFocus({ cmd: 'insertSignatureLine', spec, id: newLineId() });
                }}
              />
            )}
            {state.dialog === 'signLine' && (
              <SignLineDialog
                run={runCommand}
                pickPicture={async () => {
                  const f = await platform.files.openFile(['.png', '.jpg', '.jpeg']);
                  return f ? { name: f.name, bytes: f.bytes } : null;
                }}
                onClose={closeDialog}
                onContinue={(choice) => signLineRef.current?.(choice)}
              />
            )}
            {state.dialog === 'saveBlock' && (
              <SaveBlockDialog
                run={runCommand}
                query={queryCommand}
                gallery={state.saveGallery ?? undefined}
                onClose={closeDialog}
              />
            )}
            {(state.dialog === 'insertCells' || state.dialog === 'deleteCells') && (
              <ShiftCellsDialog
                insert={state.dialog === 'insertCells'}
                run={runFocus}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'blocksOrganizer' && (
              <BlocksOrganizer
                run={runCommand}
                query={queryCommand}
                page={blockPage}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'watermark' && (
              <WatermarkDialog
                run={runCommand}
                onClose={closeDialog}
                pickPicture={async () => {
                  const f = await platform.files.openFile(['.png', '.jpg', '.jpeg']);
                  return f ? { base64: bytesToBase64(f.bytes), name: f.name } : null;
                }}
              />
            )}
            {state.dialog === 'templates' && (
              <TemplateDialog
                onClose={closeDialog}
                onCreate={(id, name) => {
                  closeDialog();
                  void startFromTemplate(id, name);
                }}
              />
            )}
            {state.dialog === 'mergeRecipients' && (
              <RecipientsDialog
                merge={state.merge}
                run={runCommand}
                onEdit={() => store.setState({ dialog: 'mergeEditList' })}
                onClose={closeDialog}
              />
            )}
            {(state.dialog === 'mergeNewList' || state.dialog === 'mergeEditList') && (
              <MergeListDialog
                merge={state.dialog === 'mergeEditList' ? state.merge : null}
                run={runCommand}
                save={(bytes, name) => platform.files.saveFile(bytes, name, 'text/csv')}
                onLoaded={(res) => res.merge && store.setState({ merge: res.merge })}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'mergeRules' && (
              <MergeRulesDialog run={runCommand} onClose={closeDialog} />
            )}
            {state.dialog === 'mergeRule' && (
              <RuleDialog
                kind={ruleKind}
                fields={state.merge?.fields ?? []}
                run={runCommand}
                onClose={closeDialog}
              />
            )}
            {state.dialog === 'mergeProvider' && platform.mergeData && (
              <ProviderDialog
                provider={platform.mergeData}
                run={runCommand}
                onLoaded={(res) => {
                  if (res.merge) store.setState({ merge: res.merge, panel: 'merge' });
                }}
                onClose={closeDialog}
              />
            )}
            {(state.dialog === 'mergeEnvelope' || state.dialog === 'mergeLabels') &&
              (() => {
                const Comp = state.dialog === 'mergeEnvelope' ? EnvelopeDialog : LabelsDialog;
                return (
                  <Comp
                    fields={state.merge?.fields ?? []}
                    run={runMain}
                    onDone={mainDone}
                    onClose={closeDialog}
                  />
                );
              })()}
            {state.dialog === 'mergeFinish' && (
              <FinishDialog
                mode={finishMode}
                merge={state.merge}
                run={runCommand}
                host={{
                  onMerged: (bytes) => openMerged.current(bytes),
                  onPrint: (pdf) => platform.print.printPdf(pdf, state.doc?.name ?? ''),
                  saveZip: (bytes, name) => platform.files.saveFile(bytes, name, 'application/zip'),
                  // Without a mail service the messages are saved as .eml drafts.
                  mail:
                    platform.mail ??
                    emlDraftsProvider(
                      (bytes, name) => platform.files.saveFile(bytes, name, 'application/zip'),
                      `${state.merge?.name.replace(/\.[^.]+$/, '') ?? 'mail-merge'}-emails.zip`,
                    ),
                  mailDrafts: !platform.mail,
                }}
                onClose={closeDialog}
              />
            )}
            {(state.panel === 'find' || state.panel === 'replace' || state.panel === 'goTo') && (
              <FindReplaceDialog
                run={runFind}
                tab={state.panel}
                onTab={(panel) => store.setState({ panel })}
                onClose={closePanel}
                onClearHighlights={() => view.current?.setFindHighlights([])}
                caret={() => store.getState().edit?.selection.focus ?? null}
                fonts={state.fonts.map((f) => f.name)}
                loadStyles={loadStyles}
                goTo={{
                  go: async (kind, target) => {
                    if (lastFind.current) lastFind.current.browse = false;
                    return (
                      (await controller.current?.atomic((s) =>
                        goToPlace(s, target, () => store.getState(), kind),
                      )) ?? false
                    );
                  },
                }}
              />
            )}
            {state.panel === 'review' && (
              <ReviewPanel
                review={state.review}
                run={runCommand}
                language={state.language}
                onClose={closePanel}
              />
            )}
            {state.panel === 'savePassword' && (
              <SavePasswordPanel
                onSet={(password) => void runCommand({ cmd: 'setSavePassword', password })}
                onClose={closePanel}
              />
            )}
            {(state.panel === 'sign' || state.panel === 'signPdf') &&
              platform.signing &&
              signSetup && (
                <SignDialog
                  kinds={platform.signing.kinds}
                  defaults={signSetup.defaults}
                  remembered={signSetup.remembered}
                  output={state.panel === 'signPdf' ? 'pdf' : 'docx'}
                  documentName={signedFileName(
                    state.doc?.name ?? 'document',
                    state.panel === 'signPdf' ? 'pdf' : 'docx',
                  )}
                  pickFile={async () => {
                    const f = await platform.files.openFile(['.p12', '.pfx', '.pem']);
                    return f ? { name: f.name, bytes: f.bytes } : null;
                  }}
                  listTokenCertificates={platform.signing.listTokenCertificates?.bind(
                    platform.signing,
                  )}
                  onSign={(request, form) => void signNow(request, form)}
                  onClose={closePanel}
                />
              )}
            {state.panel === 'signatures' && (
              <SignaturesPanel report={state.signatures} onClose={closePanel} />
            )}
            <CopyNotice trouble={copyTrouble} language={state.language} t={t} />
            {state.signatures && state.panel !== 'signatures' && (
              <div
                className={styles.macroBar}
                role="status"
                data-testid="signature-bar"
                data-state={documentState(state.signatures)}
              >
                <span>
                  {t(`sign.bar.${documentState(state.signatures)}`)}
                  {/trusted$/.test(documentState(state.signatures)) &&
                    ` ${t('sign.changeRemoves')}`}
                </span>
                <button type="button" onClick={() => store.setState({ panel: 'signatures' })}>
                  {t('sign.details')}
                </button>
              </div>
            )}
            {state.signedNotice && !state.signatures && (
              <div className={styles.macroBar} role="status" data-testid="signed-notice">
                <span>{t('sign.signedFile')}</span>
                <button type="button" onClick={() => store.setState({ signedNotice: false })}>
                  {t('security.dismiss')}
                </button>
              </div>
            )}
            {state.passwordPrompt && (
              <PasswordDialog
                name={state.passwordPrompt.file.name}
                wrong={state.passwordPrompt.wrong}
                onSubmit={(pw) => {
                  const p = store.getState().passwordPrompt;
                  store.setState({ passwordPrompt: null });
                  // Asked before the password was.
                  if (p) void openHere(p.file, p.doc ?? undefined, pw);
                }}
                onCancel={() => store.setState({ passwordPrompt: null })}
              />
            )}
            {docMenu.element}
            {mini && miniItems.length > 0 && !docMenu.menu && (
              <MiniToolbar
                x={mini.x}
                y={mini.y}
                items={miniItems}
                label={t('miniToolbar.label')}
                onClose={() => setMini(null)}
              />
            )}
            {shortcuts.element}
            {ribbonCustom.element}
            {addins.element}
            {state.lostNotice.length > 0 && (
              <div
                className={styles.macroBar}
                style={{ top: (state.macroWarning ? 34 : 0) + (state.legacyNotice > 0 ? 34 : 0) }}
                role="status"
                data-testid="lost-notice"
              >
                <span>
                  {t('legacy.lost.docNotice', {
                    parts: state.lostNotice.map((k) => t(`legacy.lost.${k}`)).join(', '),
                  })}
                </span>
                <button type="button" onClick={() => store.setState({ lostNotice: [] })}>
                  {t('security.dismiss')}
                </button>
              </div>
            )}
            {state.legacyNotice > 0 && (
              <div
                className={styles.macroBar}
                style={{ top: state.macroWarning ? 34 : 0 }}
                role="status"
                data-testid="legacy-notice"
              >
                <span>{t('legacy.converted', { count: state.legacyNotice })}</span>
                <button
                  type="button"
                  onClick={() => {
                    store.setState({ legacyNotice: 0 });
                    void registry.execute('edit.undo', store.getState());
                  }}
                >
                  {t('legacy.undo')}
                </button>
                <button type="button" onClick={() => store.setState({ legacyNotice: 0 })}>
                  {t('security.dismiss')}
                </button>
              </div>
            )}
            {state.security?.readOnly && (
              <ProtectionBar
                info={state.security}
                onEdit={() => {
                  const s = state.security;
                  if (s?.markedFinal) void runCommand({ cmd: 'markFinal', on: false });
                  else if (s?.writePassword) store.setState({ protectUi: 'prompt' });
                  else void runCommand({ cmd: 'setReadOnly', on: false });
                }}
              />
            )}
            {state.protectUi === 'prompt' && state.security && (
              <OpenProtectionDialog
                info={state.security}
                name={state.doc?.name ?? ''}
                run={runCommand}
                onDone={() => store.setState({ protectUi: null })}
              />
            )}
            {state.protectUi === 'panel' && state.security && (
              <ProtectDialog
                app="doc"
                info={state.security}
                run={runCommand}
                onClose={() => {
                  store.setState({ protectUi: null });
                  view.current?.focus();
                }}
              />
            )}
            <SaveAsTypeDialog
              open={saveAsType}
              app="doc"
              current={state.doc?.variant}
              macros={state.doc?.macros}
              odf={organizationOdf(platform.policy, 'doc')}
              preferred={saveAsPreferred}
              onCancel={() => {
                setSaveAsType(false);
                setSaveAsPreferred(undefined);
              }}
              onConfirm={(ext) => {
                setSaveAsType(false);
                setSaveAsPreferred(undefined);
                saveAsExt.current = ext;
                void registry.execute('file.saveAsType', store.getState());
              }}
            />
            {state.macroWarning && (
              <div className={styles.macroBar} role="status" data-testid="macro-warning">
                <span>{t('security.macroWarning')}</span>
                {state.doc?.vbaSignatureDropped && (
                  <span data-testid="macro-signature-dropped">
                    {t('security.macroSignatureDropped')}
                  </span>
                )}
                <button type="button" onClick={showMacros} data-testid="macro-warning-view">
                  {t('security.viewMacros')}
                </button>
                <button
                  type="button"
                  onClick={() => store.setState({ macroWarning: false })}
                  data-testid="macro-warning-dismiss"
                >
                  {t('security.dismiss')}
                </button>
              </div>
            )}
            {state.panel === 'merge' && (
              <MergeFieldPanel merge={state.merge} run={runCommand} onClose={closePanel} />
            )}
            <DocClipboardUi
              controller={controller}
              ready={state.engineReady}
              view={view}
              store={store}
              panel={clipPanel}
              onOpenPanel={() => setClipPanel(true)}
              onClosePanel={() => setClipPanel(false)}
            />
            {state.panel === 'symbols' && (
              <SymbolPanel
                fonts={state.fonts.map((f) => f.name)}
                font={state.edit?.format?.font ?? undefined}
                onInsert={(sym) => {
                  void controller.current?.run({ cmd: 'insertText', text: sym });
                }}
                onClose={closePanel}
              />
            )}
            {state.panel === 'icons' && (
              <IconPanel
                onInsert={async (icons) => {
                  const c = controller.current;
                  if (!c) return;
                  try {
                    // One operation for a save: the placeholder is swapped before saving.
                    await c.atomic((s) => insertDocIcons(s, icons));
                  } catch (e) {
                    fail('errors.image', e);
                  }
                }}
                onClose={closePanel}
              />
            )}
            {!state.doc && (
              <div className={styles.start} style={{ left: insets.left, right: insets.right }}>
                <div className={styles.card}>
                  <h1>{t('start.title')}</h1>
                  <p>{t('start.subtitle')}</p>
                  <div className={styles.actions}>
                    <button
                      type="button"
                      className={styles.primary}
                      data-testid="new-document"
                      onClick={() => void registry.execute('file.new', state)}
                    >
                      <FilePlus size={18} /> {t('start.blank')}
                    </button>
                    <button
                      type="button"
                      className={styles.secondary}
                      data-testid="new-from-template"
                      onClick={() => void registry.execute('file.newFromTemplate', state)}
                    >
                      <LayoutTemplate size={18} /> {t('start.template')}
                    </button>
                    <button
                      type="button"
                      className={styles.secondary}
                      onClick={() => void registry.execute('file.open', state)}
                    >
                      <FolderOpen size={18} /> {t('start.open')}
                    </button>
                    {sampleUrl && (
                      <button
                        type="button"
                        className={styles.secondary}
                        data-testid="open-sample"
                        onClick={() => void registry.execute('file.openSample', state)}
                      >
                        <FileText size={18} /> {t('start.sample')}
                      </button>
                    )}
                  </div>
                  <div className={styles.recent}>
                    {t('start.recent')}
                    <ul>
                      {recent.length === 0 ? (
                        <li>{t('start.noRecent')}</li>
                      ) : (
                        recent.slice(0, 5).map((r) => <li key={r.path}>{r.name}</li>)
                      )}
                    </ul>
                  </div>
                </div>
              </div>
            )}
            {status.kind === 'error' && (
              <div
                className={styles.error}
                role="alert"
                onClick={() => store.setState({ status: { kind: 'idle' } })}
              >
                {t(status.key, { message: status.message })}
              </div>
            )}
          </main>
        </>
      ) : (
        <main className={styles.workspace}>
          <div className={styles.start}>
            <div className={styles.card}>
              <h1>{appName}</h1>
              <p>{t(`placeholder.${app}`)}</p>
            </div>
          </div>
        </main>
      )}
      {!(state.focusMode && state.doc) && (
        <StatusBar
          customize={
            state.doc
              ? {
                  label: t('statusBar.customize'),
                  items: STATUS_ITEMS.doc.map((d) => ({
                    id: d.id,
                    label: t(`statusBar.items.${d.id}`),
                    checked: statusBar.shown(d.id),
                    ...(statusValues[d.id] !== undefined ? { value: statusValues[d.id] } : {}),
                  })),
                  onToggle: statusBar.toggle,
                  resetLabel: t('statusBar.reset'),
                  onReset: statusBar.reset,
                }
              : undefined
          }
          left={
            <>
              {(!state.doc || statusBar.shown('page')) && (
                <span data-testid="status-page">
                  {state.doc
                    ? t('status.page', { current: state.page + 1, total: state.doc.pageCount })
                    : t('status.ready')}
                </span>
              )}
              {state.doc && statusBar.shown('words') && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-words"
                  title={t('wordCount.title')}
                  onClick={() => void registry.execute('review.wordCount', state)}
                >
                  {statusValues.words}
                </button>
              )}
              {state.doc && statusBar.shown('proofing') && state.proofErrors !== null && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-proofing"
                  data-errors={state.proofErrors}
                  title={statusValues.proofing}
                  onClick={() => void registry.execute('review.spellingDialog', state)}
                >
                  {statusValues.proofing}
                </button>
              )}
              {state.doc && statusBar.shown('language') && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-language"
                  aria-label={t('spell.statusLanguage', { lang: languageLabel })}
                  title={t('spell.statusLanguage', { lang: languageLabel })}
                  onClick={() => void registry.execute('review.language', state)}
                >
                  {languageLabel}
                </button>
              )}
              {state.doc && statusBar.shown('trackChanges') && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-track-changes"
                  aria-pressed={!!state.review?.trackChanges}
                  onClick={() => void registry.execute('review.trackChanges', state)}
                >
                  {statusValues.trackChanges}
                </button>
              )}
              <StatusAccessibility
                state={accessibility}
                labels={{
                  good: t('statusBar.accessibilityGood'),
                  investigate: t('statusBar.accessibilityInvestigate'),
                }}
                onOpen={() => {
                  setCheckTab('accessibility');
                  store.setState({ dialog: 'checkDocument' });
                }}
              />
              {state.doc && state.extending && (
                <span data-testid="status-extending">{t('statusBar.extending')}</span>
              )}
              {state.doc && statusBar.shown('capsLock') && capsLock && (
                <span data-testid="status-caps-lock">{t('statusBar.capsLock')}</span>
              )}
              {state.doc && statusBar.shown('overtype') && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-overtype"
                  aria-pressed={state.overtype}
                  onClick={() => store.setState({ overtype: !state.overtype })}
                >
                  {statusValues.overtype}
                </button>
              )}
              {state.edit?.modified && (
                <span data-testid="status-modified">{t('status.modified')}</span>
              )}
              {state.doc?.protected && (
                <span data-testid="status-protected">{t('security.protected')}</span>
              )}
              {state.doc && <ProtectionStatus info={state.security} />}
              {windowTools.shared && (
                <span data-testid="status-shared-window">{t('windows.sharedWindow')}</span>
              )}
              {windowTools.paired && (
                <span data-testid="status-side-by-side">
                  {t('windows.sideBySideWith', {
                    name: windowTools.paired.title || t('windows.untitled'),
                  })}
                </span>
              )}
              {status.kind === 'busy' && <span>{t(status.key)}</span>}
              {status.kind === 'info' && (
                <span data-testid="status-info">{t(status.key, status.params)}</span>
              )}
            </>
          }
          right={
            <>
              <span data-testid="status-engine" hidden={!statusBar.shown('engine')}>
                {t('status.engine', {
                  backend: platform.engine.backend === 'wasm' ? 'WASM' : 'native',
                })}
              </span>
              {state.doc && statusBar.shown('viewButtons') && (
                <StatusButtons
                  label={t('commands.view.focus')}
                  testId="status-focus"
                  buttons={[
                    {
                      id: 'focus',
                      label: t('commands.view.focus'),
                      icon: <Focus size={14} />,
                      onClick: () => void registry.execute('view.focus', state),
                    },
                  ]}
                />
              )}
              {state.doc && statusBar.shown('viewButtons') && (
                <StatusButtons
                  label={t('statusBar.views')}
                  testId="status-views"
                  exclusive
                  buttons={(
                    [
                      ['read', 'view.readMode', <BookOpen key="i" size={14} />],
                      ['print', 'view.printLayout', <FileText key="i" size={14} />],
                      ['web', 'view.webLayout', <Globe key="i" size={14} />],
                    ] as const
                  ).map(([mode, id, icon]) => ({
                    id: mode,
                    label: t(`commands.${id}`),
                    icon,
                    pressed: state.viewMode === mode,
                    onClick: () => void registry.execute(id, state),
                  }))}
                />
              )}
              {(statusBar.shown('zoomSlider') || statusBar.shown('zoom')) && (
                <StatusZoom
                  zoom={state.zoom}
                  min={MIN_ZOOM}
                  max={MAX_ZOOM}
                  slider={statusBar.shown('zoomSlider')}
                  percent={statusBar.shown('zoom')}
                  onZoom={(z: number) => activeView()?.setZoom(z)}
                  onStep={(d: 1 | -1) =>
                    void registry.execute(d > 0 ? 'view.zoomIn' : 'view.zoomOut', state)
                  }
                  onPercent={() => void registry.execute('view.zoomDialog', state)}
                  labels={{
                    slider: t('statusBar.zoomSlider'),
                    zoomIn: t('commands.view.zoomIn'),
                    zoomOut: t('commands.view.zoomOut'),
                    percent: t('statusBar.zoomPercent', { value: Math.round(state.zoom * 100) }),
                  }}
                />
              )}
            </>
          }
        />
      )}
      {windowTools.element}
      {readAloud.bar}
      {dictation.bar}
      {translate.pane}
      <FileBackstage
        app="doc"
        open={backstage}
        onClose={closeBackstage}
        commands={backstageCommands}
        hasDocument={!!state.doc}
        fileName={state.doc?.name}
        variant={state.doc?.variant}
        macros={state.doc?.macros}
        properties={docProperties}
        facts={[
          { id: 'pages', value: state.doc?.pageCount ?? 0 },
          { id: 'words', value: state.doc?.wordCount ?? 0 },
        ]}
        check={{
          inspect: async () => (await runCommand({ cmd: 'inspect' }))?.inspection ?? null,
          open: (tab) => {
            setCheckTab(tab);
            store.setState({ dialog: 'checkDocument' });
          },
        }}
        copies={{ list: () => slots.leftovers(), open: (copy) => void restore(copy) }}
        shell={platform.shell}
        openPath={
          platform.files.openPath
            ? (path) =>
                void platform.files.openPath?.(path).then(
                  (f) => openFileRef.current(f),
                  (e: unknown) => fail('errors.open', e),
                )
            : undefined
        }
        odf={organizationOdf(platform.policy, 'doc')}
        onSaveAs={(ext) => {
          saveAsExt.current = ext;
          void registry.execute('file.saveAsType', store.getState());
        }}
        onShare={host?.showShare ? host.onShare : undefined}
        onCloseDocument={host?.showClose ? host.onClose : undefined}
        place={place}
        onTemplate={(id) => void startFromTemplate(id, t(`templates.${id}.file`))}
        initialPage={printOpen ? 'print' : undefined}
        printPage={
          platform.engine.printPdf &&
          platform.engine.printPreview && (
            <PrintPanel
              app="doc"
              host={{
                printPdf: platform.engine.printPdf.bind(platform.engine),
                printPreview: platform.engine.printPreview.bind(platform.engine),
                getGlyphOutlines: platform.engine.getGlyphOutlines.bind(platform.engine),
                getMedia: platform.engine.getMedia.bind(platform.engine),
              }}
              initial={{ current: state.edit?.caret?.page ?? state.page }}
              allowSelection={hasSelection && !state.edit?.story}
              revision={state.layoutVersion}
              layout={
                printSetup && (
                  <DocPrintLayout
                    setup={printSetup}
                    run={runCommand}
                    onTurn={() => void registry.execute('layout.orientation', store.getState())}
                    onMore={openPageSetup}
                  />
                )
              }
              setup={{ label: t('commands.layout.pageSetup'), onOpen: openPageSetup }}
              service={platform.print}
              onPrinted={() => notePrinted(docProperties)}
              title={state.doc?.name ?? ''}
              onClose={closeBackstage}
              fail={(e) => fail('errors.export', e)}
            />
          )
        }
      />
      <MoreColors />
    </BlueFluentProvider>
  );
}

/** Identity of the content control at the caret (its open list closes when the caret leaves). */
function controlKey(c: ControlInfo | null | undefined): string {
  return c ? `${c.kind}:${c.frame[0]?.page ?? ''}:${c.frame[0]?.y ?? ''}` : '';
}
