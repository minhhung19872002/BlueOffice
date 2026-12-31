import { GlyphStore, ImageStore, pxPerPt } from '@blueoffice/canvas-host';
import {
  CommandRegistry,
  FileProtectionUi,
  ProtectionStatus,
  useFileProtection,
  MacroBanner,
  MacroViewer,
  useMacroViewer,
  PasswordDialog,
  PdfExportDialog,
  SaveAsTypeDialog,
  FileBackstage,
  useWindowTools,
  SavePasswordPanel,
  ScreenClipDialog,
  SmartArtDialog,
  smartArtPicturePicker,
  type SmartArtPreviewLoader,
  SmartArtLivePreview,
  SmartArtPaneToggle,
  SmartArtSelection,
  SmartArtTextPane,
  registerSmartArtTools,
  smartArtDesignLabels,
  type SmartArtToolsApi,
  latestOnly,
  SymbolPanel,
  IconPanel,
  insertSlideIcons,
  notePrinted,
  PrintPanel,
  filePlace,
  clipboardHistory,
  pictureTabLabels,
  planOpen,
  registerPictureCommands,
  ReadAloudLink,
  registerReadAloudCommands,
  DictationLink,
  registerDictationCommands,
  useDictation,
  registerTranslateCommands,
  TranslateLink,
  AiLink,
  registerAiCommands,
  useBlueAi,
  translatedName,
  useLeave,
  useRecovery,
  useTranslate,
  thesaurusMenuEntry,
  useThesaurus,
  useThesaurusMenu,
  ThesaurusLink,
  type TranslateAction,
  saveName,
  taskPaneLabels,
  objectPlatform,
  objectToolsLabels,
  registerObjectCommands,
  useReadAloud,
  useScriptBindings,
  type BackstagePropertiesAccess,
  type CheckTab,
  type ClipItem,
  type SmartArtDraft,
  commandLabel,
  shortcutCommands,
  useContextMenu,
  useCustomShortcuts,
  useRibbonCustomization,
  type OpenContextMenu,
  chartElementName,
  ChartFormatPane,
  registerChartElementCommands,
  SelectDataDialog,
} from '@blueoffice/editor';
import { slideReadRequest } from './readAloud';
import { slideDictationTarget } from './dictation';
import {
  applyDeckTexts,
  editedSelection,
  readDeckTexts,
  spliceEdited,
  translateDeckTexts,
  translateSelectedShapes,
  writeShapeTexts,
} from './translate';
import { lostText } from './lostNotice';
import { TypedText, useTypedPart } from './typedText';
import { SLIDE_AI_COMMANDS, slideAiFeatures } from './slideAi';
import { slideReplaceWord, slideWordAtCaret, wordInText } from './thesaurus';
import {
  createI18n,
  engineErrorText,
  I18nextProvider,
  useTranslation,
  type Language,
} from '@blueoffice/i18n';
import type {
  ChartElementsInfo,
  ChartElementsPatch,
  ClipboardContent,
  SlideIssue,
  DocInfo,
  Platform,
  SlideChartKind,
  SlideCommand,
  SlideHfSpec,
  SlideEditResult,
  SlidePeer,
  SlidePreview,
  SlideShapeFormat,
  SlideShapeInfo,
  SlideSmartArtNode,
  SlideShowInfo,
  SlideTableFormat,
  SlideTextEdit,
  SlideTransitionKind,
} from '@blueoffice/platform';
import {
  onTextScaleChange,
  textScale,
  DEFAULT_SHOW_SETUP,
  PASSWORD_REQUIRED,
  SaveFile,
  replaceMessage,
  savedMessage,
  type SavedFile,
  THEME_MIME,
  MODEL3D_FILES,
  WRONG_PASSWORD,
  mentionFields,
  looksSigned,
  mimeFor,
  notifyMentions,
  openExtensions,
  WEB_FORMAT_COMMANDS,
  webFormats,
  webOpenExtensions,
  type MediaCaptureSession,
  type SlideRecordingInput,
  type SlideActionInfo,
  type SlideActionSpec,
  type SlideActionTrigger,
  type SlideShowLink,
  type SlideShowSetup,
  type VbaProjectInfo,
  type RemoteAction,
  organizationOdf,
  policyBlocksCommand,
  updateNotice,
  withExtension,
  type ScreenRecorder,
} from '@blueoffice/platform';
import {
  hasIcon,
  Icon,
  DialogButtonLabels,
  CommentThreads,
  type MentionSubmit,
  Ribbon,
  ribbonLabels,
  RIBBON_CONTEXTS,
  CommandSearch,
  StatusBar,
  StatusButtons,
  StatusZoom,
  STATUS_ITEMS,
  useStatusBarPrefs,
  useThemePref,
  TitleBar,
  titleBarWindow,
  QuickAccessBar,
  useCommandSearchShortcut,
  usePictureTools,
  BlueFluentProvider,
  useResolvedTheme,
  toBase64 as pictureBase64,
  PictureActionsHub,
  useObjectTools,
  ObjectActionsHub,
  TaskPaneHost,
  useTaskPaneLayout,
  useRememberOpenTaskPanes,
  type RibbonTab,
  type TaskPaneDef,
  type ThemeSetting,
  MiniToolbar,
  MoreColorsHost,
  isContextMenuKey,
  menuPointOf,
  registryMenuLookup,
  menuSearch,
  resolveMenu,
  withAccessKeys,
  ribbonMenuLookup,
  type RibbonItem,
  type SlideMenuContext,
  toBase64,
} from '@blueoffice/ui';
import {
  BookOpen,
  History,
  Layers,
  FileStack,
  LayoutGrid,
  StickyNote,
  PanelRight,
  Presentation,
  Rows3,
  Shapes,
  SlidersHorizontal,
  Sparkles,
  MessageSquareText,
  SquareTerminal,
  Maximize2,
  MessageSquare,
  BookA,
} from 'lucide-react';
import { recordEngine, ScriptPane, ScriptRecorder, slideScriptHost } from '@blueoffice/script';
import { slideSelection, useAddins } from '@blueoffice/addins';
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
  useSyncExternalStore,
} from 'react';
import { NO_LINKS, withFollowed, withHit } from './showLinks';
import { linkOf, openLink, slideMenuSpec } from './linkMenu';
import { ActionButtonsDialog, ActionDialog, LinkDialog, ShowLinkPrompt } from './actionDialogs';
import { actionPolicy, isAllowedUrl, type ActionPolicy } from './actions';
import { AnimationPane, TRANSITIONS } from './AnimationPane';
import { SelectionPane } from './SelectionPane';
import { AudienceLink } from './audience';
import { SlideAutoCorrectDialog, slideAutoCorrect } from './autoCorrect';
import {
  CaptionDialog,
  CaptionOverlay,
  DEFAULT_CAPTIONS,
  useLiveCaptions,
  type CaptionSettings,
} from './captions';
import {
  OnlineDialog,
  RemoteDialog,
  slideThumbnail,
  useRemotePresenting,
} from './remotePresenting';
import { AudienceView } from './AudienceView';
import { BROWSE_BAR_WIDTH, BrowseScrollbar } from './browseShow';
import {
  ChartDialog,
  chartPreviewCommand,
  kindFields,
  newChartDraft,
  type ChartDialogMode,
  type ChartDraft,
} from './ChartDialog';
import { chartSwitch } from './chartSource';
import {
  equationMenu,
  registerEquationCommands,
  selectedEquations,
  SlideEquationDialog,
  slideEquationTab,
} from './equations';
import { focusMath } from './mathEditor';
import { ChartWindows, type ChartWindow } from './chartWindow';
import { SaveChartTemplateDialog, layoutTexts, slideGalleryLoader } from './chartStyles';
import { slideCheckBridge, SlideCheckDocumentDialog } from './inspect';
import { SlideController } from './controller';
import { NotesPane } from './NotesPane';
import { useInputLanguage } from './inputLanguage';
import { useSlideCovers } from './covers';
import { SlideSpellDialog, SlideSpellLayer, useSlideSpelling } from './spelling';
import { SlideVersionsPane } from './compareVersions';
import { useAlbumTools } from './album/useAlbumTools';
import {
  CASE_MODES,
  FONT_SIZES,
  convertCase,
  fromEditorText,
  hexOf,
  isTypingKey,
  nextCase,
  nudgeCommand,
  steppedSize,
  wordRange,
  toEditorText,
} from './editing';
import { actsOnSelection, pressAgain, typeKey } from './keysAhead';
import { FindReplaceDialog, findNext } from './findReplace';
import { KeyMemory } from './keyMemory';
import { SmartArtNodeEditor } from './SmartArtNodeEditor';
import {
  SlideClipboardUi,
  selectionCorner,
  slidePasteChoices,
  type SlidePasteChoice,
} from './pasteOptions';
import {
  FontDialog,
  HeaderFooterDialog,
  PasteSpecialDialog,
  SlideRuler,
  SUBSCRIPT,
  SUPERSCRIPT,
  TableSizePicker,
  fontChoiceOf,
  rulerUnit,
  type FontChoice,
  type PasteSpecialChoice,
} from './officeFeel';
import { ExportDialog, slidePng, type ExportPngOptions } from './ExportDialog';
import { ExportVideoDialog } from './exportVideo';
import { exportShow, type ShowExportRequest } from './video/export';
import { ExportDocsDialog, exportPlan, type ExportDocsState } from './exportDocs';
import { MediaButtons } from './MediaLayer';
import { MediaActionsHub, registerMediaCommands, useMediaTools } from './mediaPlayback';
import { withMediaTabs } from './mediaFormat';
import { DrawActionsHub, drawTab, registerDrawCommands, useDrawTools } from './draw/drawTab';
import { slideObjectContexts, slideObjectTabs } from './objectContexts';
import type { ShowPos } from './player';
import { fit, formatElapsed, showAction, step, type ShowAction } from './show';
import { CustomShowsDialog } from './customShows';
import { InkLayer, isInkTool, type PresenterTool } from './ink';
import {
  InactivityTimer,
  NO_ZOOM,
  RehearsalClock,
  kioskAllows,
  newRun,
  playOrder,
  runGoto,
  runHidden,
  runLink,
  runPosOf,
  runStep,
  startAt,
  toggleCover,
  type RunPos,
  type ShowRun,
  type ZoomTransform,
} from './presenting';
import { SetupShowDialog } from './setupShow';
import {
  ANIMATION_CLASSES,
  CHAR_SPACINGS,
  SLIDE_ICONS,
  TEXT_ANCHORS,
  TEXT_COLUMNS,
  TEXT_DIRECTIONS,
  animationsTab,
  currentAnimation,
  designTab,
  homeTab,
  insertTab,
  reviewTab,
  searchOnlyTab,
  stacked,
  shapesGallery,
  transitionsTab,
  viewTab,
  type RibbonContext,
} from './ribbonTabs';
import ribbonStyles from './ribbonTabs.module.css';
import { runShowMediaKey, showKey } from './showKeys';
import { ShowKeysPanel, ShowMenu, type ShowMenuHost } from './showMenu';
import { slideShowTab } from './showTab';
import {
  EndShowDialog,
  RehearsalBar,
  ShowSurface,
  SlideGrid,
  type EndShowState,
} from './showTools';
import { ShowCache, ShowStage } from './ShowStage';
import { ShowRecorder, recordingInput } from './recording';
import {
  CameraPreview,
  DEFAULT_RECORD_OPTIONS,
  RecordSetupDialog,
  RecordingBar,
  type RecordOptions,
} from './recordTools';
import { SlideCanvas } from './SlideCanvas';
import { SlideStageMirror, ThumbDescription, thumbLabel, useSlideOutline } from './SlideA11y';
import { SlideScroller, useSlideWheel } from './SlideScroller';
import { DesignIdeasPane, PageThumb } from './designIdeas';
import { SlideLanguageDialog } from './languageDialog';
import { RecordAudioDialog } from './recordAudio';
import { FitDialog, presetSize, shrinks, SlideSizeDialog } from './slideSize';
import { fillTarget, type InsertKind } from './fillTarget';
import { FormatShapePane, type FormatPart } from './format/FormatShapePane';
import type { PaletteLoader } from './format/ShapeColorMenu';
import { BackgroundPane } from './format/BackgroundPane';
import { ParagraphDialog, ReplaceFontsDialog } from './formatDialogs';
import { registerStyleTools, shapeStyleGroups, type GalleryLoader } from './styleTools';
import { SlideTraining, helpTab, recordTab } from './recordHelpTabs';
import { ScreenRecordingBar } from './screenRecording';
import { COLOR_MODES, type ColorMode } from './colorMode';
import {
  MonitorField,
  audienceTarget,
  loadMonitor,
  saveMonitor,
  wantsMonitor,
  type MonitorChoice,
} from './monitor';
import { zipStore } from './zip';
import styles from './SlideEditor.module.css';
import { onlyEquation, SlideOverlay, type TextEditing } from './SlideOverlay';
import { CropOverlay } from './cropOverlay';
import { customDesign, keepTheme, onCustomDesign } from './customDesign';
import { ThemeSetDialogs, type ThemeSetEdit } from './themeDialogs';
import { TransparentColorPicker } from './transparentColor';
import { autoPreview, setAutoPreview, StagePreview, type PreviewRequest } from './stagePreview';
import { EditPointsOverlay } from './editPoints';
import { registerPictureMenus } from './pictureMenus';
import { MotionPathOverlay } from './motionPath';
import type { PromptInsert } from './prompts';
import { usePromptFonts } from './promptFonts';
import { registerShapeTools, shapeFormatTab } from './shapeFormat';
import { AltTextDialog } from './altText';
import { chartTabs, pictureTab, smartArtTabs, transposed } from './objectTabs';
import { shapeFormatGroups } from './shapeTab';
import { BULLETS, BulletsDialog, NUMBERS } from './bullets';
import { ChartFontDialog } from './chartFont';
import { CommentMarkers, registerCommentTools, useCommentTools } from './commentTools';
import {
  listLines,
  registerMenuCommands,
  SLIDE_MENU_KEYS,
  withPasteOptions,
  withSubmenus,
  type SlidePasteOffer,
} from './slideMenus';
import { shapeBarItems } from './slideQuickBar';
import { DrawLayer, registerShapeLibrary, rememberShape, type LineTool } from './shapeLibrary';
import { ViewDialogs, registerViewTools, useViewTools, windowItems } from './viewTools';
import { TableLines } from './tableLines';
import {
  TableDialogs,
  onTable,
  registerTableTools,
  tableDesignTab,
  tableLayoutTab,
  useTableTools,
} from './tableTabs';
import { Model3dLayer } from './model3d/Model3dLayer';
import {
  ZoomInsertDialog,
  insertCommand as zoomInsertCommand,
  registerZoomCommands,
  zoomInsertItems,
  zoomTab,
  type ZoomDialogKind,
  type ZoomState,
} from './zoom';
import {
  Model3dAltTextDialog,
  model3dTab,
  registerModel3dCommands,
  type Model3dState,
} from './model3d/model3dTab';
import { effectItems, registerShapeEffects, warpPreviewLoader } from './shapeEffects';
import {
  RenameDialog,
  masterState,
  masterThumbLabel,
  registerDesignChoices,
  registerMasterCommands,
  type MasterState,
} from './masterView';
import { MasterLayoutDialog, masterTab } from './masterTab';
import masterStyles from './masterView.module.css';
import { tabsOfMaster, useMasterTabInFront } from './masterFront';
import { NotesPageView } from './notesPage';
import { OutlineView } from './outlineView';
import { PeerBadges, peersBySlide } from './peerBadges';
import {
  HandoutSlots,
  pageMasterState,
  pageMasterTab,
  registerPageMasterCommands,
  type PageMasterState,
} from './pageMasterView';
import {
  SectionHeader,
  SectionRenameDialog,
  foldToggled,
  paneEntries,
  registerSectionCommands,
  sectionState,
  type SectionState,
} from './sections';

/**
 * Contexts whose tab is activated when they appear (CORE-UI-001);
 * shapes and tables are typed in with the Home tab: their tabs only show.
 */
// The Ink tab shows while inking from the Draw tab, which stays active.
const AUTO_CONTEXTS = RIBBON_CONTEXTS.filter((c) => c !== 'shape' && c !== 'table' && c !== 'ink');

export interface BlueSlideEditorProps {
  platform: Platform;
  language?: Language;
  /** Open as the audience screen of a presenter window (channel id). */
  audience?: string;
  /** Start with a new presentation instead of the empty window (Start screen › Blank). */
  startBlank?: boolean;
  /** Light, dark or follow the OS (the embedding host sets it, prompt §6A.2). */
  theme?: ThemeSetting;
  /** File › Options › Language switched the interface language (the shell may remember it). */
  onLanguageChange?: (language: Language) => void;
}

export type SlideView =
  'normal' | 'sorter' | 'reading' | 'show' | 'presenter' | 'outline' | 'notesPage';

/** State passed to registry commands. */
/** An open BlueSlide context menu (CORE-UI-003). */
type SlideMenu = OpenContextMenu & {
  context: SlideMenuContext;
  /** The link of the selection when the menu opened. */
  action?: SlideActionInfo | null;
  /** What can be pasted, asked when the menu opened. */
  offer?: SlidePasteOffer | null;
};

/** Commands of the slide mini toolbar (text being edited), from the Home tab. */
const SLIDE_MINI = [
  'format.bold',
  'format.italic',
  'format.underline',
  'format.grow',
  'format.shrink',
  'format.color',
  'format.highlight',
  'format.bullets',
  'format.numbering',
  'format.alignLeft',
  'format.alignCenter',
  'format.alignRight',
];

/** What a slide selection is, for its context menu. */
export function slideMenuContext(r: {
  selection: { kind: string }[];
  table?: unknown;
  textEdit?: unknown;
}): SlideMenuContext {
  if (r.textEdit) return r.table ? 'table' : 'text';
  if (r.table) return 'table';
  const s = r.selection;
  if (s.length === 0) return 'canvas';
  if (s.every((x) => x.kind === 'picture')) return 'picture';
  if (s.length === 1 && s[0]?.kind === 'chart') return 'chart';
  if (s.length === 1 && s[0]?.kind === 'table') return 'table';
  return 'shape';
}

export interface SlideEditorState
  extends MasterState, SectionState, PageMasterState, Model3dState, ZoomState {
  /** The selection takes a Quick Style (shapes, lines, groups). */
  styleable?: boolean;
  hasDeck: boolean;
  current: number;
  /** Number of slides. */
  count?: number;
  hasSelection: boolean;
  multi: boolean;
  hasText: boolean;
  isGroup: boolean;
  canUndo: boolean;
  canRedo: boolean;
  /** What the internal clipboard holds. */
  clip?: 'shapes' | 'slides';
  /** A table is selected (its frame or cells of it). */
  hasTable: boolean;
  table?: SlideTableFormat;
  /** The selection is one chart. */
  isChart?: boolean;
  /** The selection is one box with an equation. */
  isEquation?: boolean;
  /** The data window of that chart is open. */
  chartData?: boolean;
  /** Elements of the selected chart and their options (CORE-CHART-005). */
  chartElements?: ChartElementsInfo | null;
  /** The selection is one SmartArt. */
  isSmartArt?: boolean;
  /** Every selected shape is a picture (picture tools, CORE-PIC-001). */
  isPicture?: boolean;
  /** Transition kind of the current slide (`none` without one). */
  transition?: string;
  /** One plain shape is selected (edit points). */
  isShape?: boolean;
  /** Every selected object is a line with two ends. */
  openLine?: boolean;
  /** A connector glued to a shape is selected. */
  isGlued?: boolean;
  canRegroup?: boolean;
  /** Align and Distribute go by the slide for several objects too. */
  alignToSlide?: boolean;
  /** Two or more top-level shapes are selected (merge shapes). */
  mergeable?: boolean;
  /** The point editor is open on the selected shape. */
  editingPoints?: boolean;
  /** The slide has comments. */
  hasComments?: boolean;
  /** Any slide has one. */
  deckComments?: boolean;
  /** One object whose text can be edited. */
  canEditText?: boolean;
  /** One shape, text box or line. */
  oneObject?: boolean;
}

/** Is the keyboard focus on the slide (not in the ribbon, a pane or the slide panel)? */
const onStage = () =>
  !!document.activeElement?.closest('[tabindex]')?.querySelector('[data-testid="slide-overlay"]');

/** The keyboard back to the text being edited (after a list of the ribbon). */
const refocusText = () =>
  (document.querySelector('[data-testid="slide-text-editor"]') as HTMLElement | null)?.focus();

/** Keyboard focus to the slide (the element around the overlay that takes the keys). */
const stageElement = () =>
  document.querySelector('[data-testid="slide-overlay"]')?.closest<HTMLElement>('[tabindex]') ??
  null;
const focusStage = () => stageElement()?.focus();

const PPTX_MIME = 'application/vnd.openxmlformats-officedocument.presentationml.presentation';
/** File name without the extension of a deck variant (CORE-FMT-001). */
const deckBase = (name: string) => name.replace(/\.(pptx|pptm|potx|potm|ppsx|ppsm|xml|odp)$/i, '');

/** Files offered by "Insert video / audio" (played when the platform has the codec). */
const VIDEO_FILES = ['.mp4', '.m4v', '.webm', '.ogv', '.mov'];
const AUDIO_FILES = ['.mp3', '.m4a', '.wav', '.ogg', '.oga'];
const MEDIA_FILES = [...VIDEO_FILES, ...AUDIO_FILES];

/** Show position; `at` = place in the playing order (SLIDE-SHOW-001). */
type Pos = ShowPos & { from: number | null; at?: number };

type ColorTarget = 'font' | 'fill' | 'line' | 'highlight';

/** Attribute marking BlueSlide's own copies in the system clipboard's HTML. */
const CLIP_MARK = 'data-bo-slide-clip';

/** What was read is the last copy made in this editor. */
function isOwnCopy(ctrl: SlideController, sys: ClipboardContent): boolean {
  const mark = sys.html ? new RegExp(`${CLIP_MARK}="([^"]+)"`).exec(sys.html)?.[1] : undefined;
  // Shapes without our mark are those of another program, whatever their text.
  return !((sys.drawing || sys.slides) && !mark) && ctrl.isOwnClip(mark, sys.text);
}

/** The ways the clipboard can be pasted: `sys` is null when it is a copy of this presentation. */
function pasteWays(ctrl: SlideController, sys: ClipboardContent | null): PasteSpecialChoice[] {
  if (!sys || isOwnCopy(ctrl, sys)) {
    if (ctrl.last?.clip === 'slides') return ['theme', 'keep'];
    const copy = ctrl.shapesCopy;
    if (copy && ctrl.last?.clip === 'shapes') return slidePasteChoices(copy);
  }
  const picture = sys?.image ? (['picture'] as const) : [];
  if (sys?.drawing || sys?.slides) return ['theme', 'keep', ...picture];
  return [...picture, ...(sys?.text?.trim() ? (['text'] as const) : [])];
}

function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (ch) => `&#${ch.charCodeAt(0)};`);
}

function fromBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** Play a WAV once (the "listen" button of the action dialog). */
function playWav(wav: Uint8Array): void {
  if (typeof Audio === 'undefined' || typeof URL.createObjectURL !== 'function') return;
  const copy = new Uint8Array(wav.byteLength);
  copy.set(wav);
  const url = URL.createObjectURL(new Blob([copy.buffer], { type: 'audio/wav' }));
  const el = new Audio(url);
  el.addEventListener('ended', () => URL.revokeObjectURL(url));
  void el.play()?.catch(() => URL.revokeObjectURL(url));
}

/** Line spacing multiples offered in the format bar (§21.1.2.2.10 lnSpc). */
const LINE_SPACINGS = [1, 1.15, 1.5, 2, 2.5, 3];
/** Typefaces offered in the format bar (any other typeface of the deck is kept). */
const FONTS = [
  'Arial',
  'Calibri',
  'Times New Roman',
  'Tahoma',
  'Carlito',
  'Liberation Sans',
  'Tinos',
];

export function BlueSlideEditor(props: BlueSlideEditorProps) {
  const [i18n] = useState(() => createI18n(props.language));
  const [labels] = useState(() => () => ({
    ok: i18n.t('dlg.ok'),
    cancel: i18n.t('dlg.cancel'),
    close: i18n.t('dlg.close'),
  }));
  return (
    <I18nextProvider i18n={i18n}>
      <DialogButtonLabels value={labels}>
        {props.audience ? (
          <AudienceView platform={props.platform} channel={props.audience} />
        ) : (
          <SlideEditorInner {...props} />
        )}
      </DialogButtonLabels>
    </I18nextProvider>
  );
}

/**
 * Size of an element, tracked with ResizeObserver. Returns a callback ref so
 * the observer follows the element when views swap it out.
 */
function useSize(): [(el: HTMLElement | null) => void, { width: number; height: number }] {
  const [el, setEl] = useState<HTMLElement | null>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  useEffect(() => {
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() =>
      setSize({ width: el.clientWidth, height: el.clientHeight }),
    );
    ro.observe(el);
    return () => ro.disconnect();
  }, [el]);
  return [setEl, size];
}

function SlideEditorInner({
  platform,
  startBlank = false,
  theme: themeSetting = 'auto',
  onLanguageChange,
}: BlueSlideEditorProps) {
  const { t, i18n } = useTranslation();
  // Macro recorder (CORE-SCRIPT-002): it sees every slide command the editor sends.
  const [recorder] = useState(() => new ScriptRecorder('slide'));
  const engine = useMemo(
    () => recordEngine(platform.engine, recorder),
    [platform.engine, recorder],
  );
  const [, setRecorderTick] = useState(0);
  useEffect(() => recorder.subscribe(() => setRecorderTick((n) => n + 1)), [recorder]);
  // Read aloud (CORE-LANG-003): the commands reach the hook through a ref.
  const readAloud = useReadAloud(platform.speech, 'text');
  const [readAloudLink] = useState(() => new ReadAloudLink());
  const uiLang = i18n.language;
  const inputLanguage = useInputLanguage(platform.shell);
  useEffect(() => {
    readAloudLink.attach(readAloud);
  });
  // Translation (CORE-LANG-001): the commands reach the pane through a link.
  const translate = useTranslate(platform.translation, platform.clipboard);
  const [translateLink] = useState(() => new TranslateLink());
  useEffect(() => {
    translateLink.attach(translate);
  });
  // BlueAI (CORE-AI-001): a task pane; slides from an outline work without the provider.
  const ai = useBlueAi(platform.ai, platform.clipboard);
  const [aiLink] = useState(() => new AiLink());
  useEffect(() => {
    aiLink.attach(ai);
  });
  // Thesaurus (CORE-THES-001): a task pane and the text menu's submenu; the command reaches the
  // pane through a ref.
  const thesaurus = useThesaurus(platform.thesaurus);
  const [thesaurusLink] = useState(() => new ThesaurusLink());
  useEffect(() => {
    thesaurusLink.attach(thesaurus);
  });
  const thesMenu = useThesaurusMenu(platform.thesaurus);
  const [readNotes, setReadNotes] = useState(() => {
    try {
      return localStorage.getItem('bo.readAloud.slideNotes') === '1';
    } catch {
      return false;
    }
  });
  // The theme picked in File › Options (remembered) wins over the editor's own setting.
  const theme = useResolvedTheme(useThemePref(themeSetting));
  const [info, setInfo] = useState<DocInfo | null>(null);
  /** The open deck has macros (kept, never run): show the warning bar. */
  const [fileName, setFileName] = useState('');
  /** The template the open deck was created from (CORE-FMT-001: "Edit template"). */
  const [templateFile, setTemplateFile] = useState<{
    bytes: Uint8Array;
    name: string;
    path?: string;
  } | null>(null);
  /** A slide show file (.ppsx / .ppsm) was opened: start the show once it is shown. */
  const [autoShow, setAutoShow] = useState(false);
  /** "Save as" file type dialog. */
  const [saveAsType, setSaveAsType] = useState(false);
  /** Type selected first in that dialog (a new deck of an organization saving in ODF). */
  const [saveAsPreferred, setSaveAsPreferred] = useState<string | undefined>();
  /**
   * What Save writes: a new deck never saved takes the organization's default format
   * (BlueAdmin policy) after asking; one last saved as OpenDocument keeps that type.
   */
  const [saveTarget] = useState(() => ({
    untitled: false,
    odp: false,
    /** The file the deck belongs to. */
    file: new SaveFile(),
  }));
  /** A new deck (or one made from a template) that has no file yet. */
  const [newDeck, setNewDeck] = useState(false);
  const [current, setCurrent] = useState(0);
  const [view, setView] = useState<SlideView>('normal');
  const [returnView, setReturnView] = useState<SlideView>('normal');
  const [notes, setNotes] = useState('');
  const [status, setStatus] = useState('');
  const [error, setError] = useState('');
  const [refused, setRefused] = useState('');
  const [black, setBlack] = useState(false);
  const [startedAt, setStartedAt] = useState(0);
  const [now, setNow] = useState(() => Date.now());
  const [epoch, setEpoch] = useState(0);
  const [revs, setRevs] = useState<number[]>([]);
  const [edit, setEdit] = useState<SlideEditResult | null>(null);
  const [preview, setPreview] = useState<SlidePreview | null>(null);
  const [editing, setEditing] = useState<TextEditing | null>(null);
  const [notesDraft, setNotesDraft] = useState<string | null>(null);
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dropOver, setDropOver] = useState<number | null>(null);
  const [peers, setPeers] = useState<SlidePeer[]>([]);
  const peersOn = useMemo(() => peersBySlide(peers), [peers]);
  /** An encrypted deck waiting for its password ([MS-OFFCRYPTO]). */
  const [passwordPrompt, setPasswordPrompt] = useState<{
    bytes: Uint8Array;
    name: string;
    path?: string;
    wrong: boolean;
  } | null>(null);
  const [savePassword, setSavePassword] = useState(false);
  const [macroBanner, setMacroBanner] = useState(false);
  /** The opened file is signed: a change takes its signatures away. */
  const [signedNotice, setSignedNotice] = useState(false);
  /** Parts of the opened `.ppt` that are not read (keys of `legacy.lost`). */
  const [lostNotice, setLostNotice] = useState<string[]>([]);
  /**
   * Show position with the playing order it moves in (SLIDE-SHOW-001), changed
   * together; `base` = the order the show started with (a kiosk restarts on it).
   */
  const [play, setPlay] = useState<{ pos: Pos; run: ShowRun; base: number[] }>(() => ({
    pos: { slide: 0, click: 0, enter: 'jump', from: null },
    run: newRun([]),
    base: [],
  }));
  const pos = play.pos;
  const showRun = play.run;
  const [white, setWhite] = useState(false);
  const [tool, setTool] = useState<PresenterTool>('pointer');
  const [zoom, setZoom] = useState<ZoomTransform>(NO_ZOOM);
  const ink = useMemo(() => new InkLayer(), []);
  const [inkRev, setInkRev] = useState(0);
  /** Ctrl+M in the show hides the ink; a pen or the eraser shows it. */
  const [inkShown, setInkShown] = useState(true);
  const inkVisible = inkShown || isInkTool(tool);
  /** Where the menu of the show is open. */
  const [showMenuAt, setShowMenuAt] = useState<{ x: number; y: number } | null>(null);
  const [showKeysOpen, setShowKeysOpen] = useState(false);
  const [gridOpen, setGridOpen] = useState(false);
  /** Rehearse timings: the clock while rehearsing. */
  const [clock, setClock] = useState<RehearsalClock | null>(null);
  const rehearsing = clock !== null;
  /** Recording the show (SLIDE-REC-001): its options asked first, then the running recorder. */
  const [recordAsk, setRecordAsk] = useState<{ from: number; only?: boolean } | null>(null);
  const [recOpts, setRecOpts] = useState<RecordOptions>(DEFAULT_RECORD_OPTIONS);
  const [rec, setRec] = useState<{
    recorder: ShowRecorder;
    session: MediaCaptureSession | null;
    opts: RecordOptions;
    /** Whole recording time (pauses left out). */
    total: RehearsalClock;
    notice: string | null;
  } | null>(null);
  const [, setRecRev] = useState(0);
  const recording = rec !== null;
  const [kioskOn, setKioskOn] = useState(false);
  const [endState, setEndState] = useState<EndShowState | null>(null);
  const [endKey, setEndKey] = useState(0);
  const [customOpen, setCustomOpen] = useState(false);
  // Hyperlinks and actions (SLIDE-ACTION-001): the dialog open on the selection (with the
  // text range it applies to), and what the show asks or tells about a link.
  const [actionDialog, setActionDialog] = useState<{
    kind: 'link' | 'action';
    info: SlideActionInfo;
    range: { id: number; start: number; end: number; cell?: [number, number] } | null;
  } | null>(null);
  const [actionButtonsOpen, setActionButtonsOpen] = useState(false);
  const [linkAsk, setLinkAsk] = useState<{
    policy: Extract<ActionPolicy, { kind: 'external' }>;
    link: SlideShowLink;
  } | null>(null);
  /** What the audience screens hear of the links of the show. */
  const [showLinks, setShowLinks] = useState(NO_LINKS);
  const [linkNotice, setLinkNotice] = useState<{ reason: string; detail: string } | null>(null);
  const [setupOpen, setSetupOpen] = useState(false);
  // The monitor of the show and the presenter view, kept on this device.
  const [monitor, setMonitorState] = useState<MonitorChoice>(loadMonitor);
  const displayTarget = monitor.target;
  const setMonitor = useCallback((patch: Partial<MonitorChoice>) => {
    setMonitorState((m) => {
      const next = { ...m, ...patch };
      saveMonitor(next);
      return next;
    });
  }, []);
  const [paneOpen, setPaneOpen] = useState(false);
  // Motion paths (§19.5.4): drawing a new one, editing the points of effect n.
  const [pathDraw, setPathDraw] = useState(false);
  const [pathEdit, setPathEdit] = useState<number | null>(null);
  /** Comments side panel ([MS-PPTX] modern comments). */
  const [commentsOpen, setCommentsOpen] = useState(false);
  /** Symbol picker panel (inserts into the text being edited, else a new text box). */
  const [symbolsOpen, setSymbolsOpen] = useState(false);
  /** The linear form of equations is LaTeX rather than UnicodeMath. */
  const [mathLatex, setMathLatex] = useState(false);
  /** The equation box is open on these equations (none: a new one). */
  const [equationBox, setEquationBox] = useState<Awaited<
    ReturnType<typeof selectedEquations>
  > | null>(null);
  // `placeholder`: the empty one the icon goes into.
  const [iconsOpen, setIconsOpen] = useState<{
    placeholder?: number;
    /** The icon takes the place of the selected picture. */
    change?: boolean;
  } | null>(null);
  const [checkOpen, setCheckOpen] = useState<CheckTab | null>(null);
  const [autoCorrectOpen, setAutoCorrectOpen] = useState(false);
  /** Version history / compare versions pane (CORE-VERSION-001). */
  const [versionsOpen, setVersionsOpen] = useState(false);
  /** The Format chart pane (CORE-CHART-005). */
  const [chartFormatOpen, setChartFormatOpen] = useState(false);
  /** The chart element the Format tab and the pane show. */
  const [chartElement, setChartElement] = useState('chartArea');
  const [chartFontOpen, setChartFontOpen] = useState(false);
  const [altText, setAltText] = useState<SlideShapeFormat | null>(null);
  /** BlueScript pane (CORE-SCRIPT-001). */
  const [scriptOpen, setScriptOpen] = useState(false);
  // "Convert macro VBA to BlueScript" (CORE-SCRIPT-003): opens the converter of the script pane.
  const [vbaRequest, setVbaRequest] = useState(0);
  const vbaRequestHandled = useCallback(() => setVbaRequest(0), []);
  // Read-only macro viewer (CORE-VBA-002): a module goes to the script pane as a draft.
  const macroViewer = useMacroViewer(useCallback(() => setScriptOpen(true), []));
  const showMacros = macroViewer.show;
  // Asked of the engine host itself: looking at macros is not a recorded action.
  const loadMacros = useCallback(
    () => platform.engine.slideCommand({ cmd: 'vbaProject' }) as unknown as Promise<VbaProjectInfo>,
    [platform.engine],
  );
  /** Selection pane: the slide's objects in z-order (CORE-UI-006). */
  const [selectionOpen, setSelectionOpen] = useState(false);
  // Design suggestions pane (CORE-DESIGN-001).
  const [designOpen, setDesignOpen] = useState(false);
  /** Arrange › Align: several objects go by the slide. */
  const [alignToSlide, setAlignToSlide] = useState(false);
  const [formatOpen, setFormatOpen] = useState(false);
  // Where the pane opens; `n` counts the calls.
  const [formatPart, setFormatPart] = useState<{ part: FormatPart; n: number }>({
    part: 'shape',
    n: 0,
  });
  const [replaceFonts, setReplaceFonts] = useState(false);
  /** The captured screen a part of is being picked (Screenshot › Screen clipping). */
  const [languageOpen, setLanguageOpen] = useState(false);
  const [recordSound, setRecordSound] = useState(false);
  const [screenClip, setScreenClip] = useState<Uint8Array | null>(null);
  /** The screen being recorded (Record › Screen Recording). */
  const [screenRec, setScreenRec] = useState<ScreenRecorder | null>(null);
  const [trainingOpen, setTrainingOpen] = useState(false);
  // Task pane layout of BlueSlide, remembered per app (CORE-UI-006).
  const [paneLayout, setPaneLayout] = useTaskPaneLayout('slide', platform.preferences);
  // Selection, animation and comments panes come back when left open (CORE-UI-006).
  useRememberOpenTaskPanes(
    paneLayout,
    setPaneLayout,
    [
      ...(selectionOpen ? ['selection'] : []),
      ...(paneOpen ? ['animation'] : []),
      ...(commentsOpen ? ['comments'] : []),
    ],
    (ids) => {
      if (ids.includes('selection')) setSelectionOpen(true);
      if (ids.includes('animation')) setPaneOpen(true);
      if (ids.includes('comments')) setCommentsOpen(true);
    },
  );
  /** Slide size dialog and master / layout rename dialog (SLIDE-MASTER-001). */
  /** Slide Size: the dialog, or a smaller size that waits for what the content does. */
  const [sizeOpen, setSizeOpen] = useState<
    { cmd: Extract<SlideCommand, { cmd: 'setSlideSize' }> } | 'setup' | null
  >(null);
  const [renameOpen, setRenameOpen] = useState(false);
  const [elementsOpen, setElementsOpen] = useState(false);
  /** Sections (SLIDE-VIEW-001): the header picked last, rename dialog. */
  const [sectionPick, setSectionPick] = useState<number | null>(null);
  const [sectionRename, setSectionRename] = useState(false);
  /** Clipboard history panel (Clipboard group launcher). */
  const [clipPanel, setClipPanel] = useState(false);
  /** Text and picture of the last shapes copied here (paste as picture / text). */
  const [shapesCopy, setShapesCopy] = useState<{ text: string; png?: string } | null>(null);
  /** The last paste of copied shapes while its mode can change (shown while its result
   * is the latest one: any other command ends it). */
  const [pasteUi, setPasteUi] = useState<{
    n: number;
    mode: SlidePasteChoice;
    choices: SlidePasteChoice[];
    result: SlideEditResult;
    /** Being pasted in another mode: the button stays, its menu may be open. */
    switching?: boolean;
  } | null>(null);
  /** A transition or effects playing on the slide (Preview, AutoPreview). */
  const [stagePreview, setStagePreview] = useState<PreviewRequest | null>(null);
  const [autoPlay, setAutoPlay] = useState(autoPreview);
  const playOnStage = useCallback(
    (slide: number, what: PreviewRequest['what']) =>
      setStagePreview((p) => ({ slide, what, run: (p?.run ?? Date.now()) + 1 })),
    [],
  );
  // Bumped by the ribbon's animation painter; forgotten with the pane.
  const [painterToken, setPainterToken] = useState(0);
  if (!paneOpen && painterToken) setPainterToken(0);
  const [ribbonTab, setRibbonTab] = useState('home');
  const [searchOpen, setSearchOpen] = useState(false);
  useCommandSearchShortcut(() => setSearchOpen(true));
  const [smartArtDialog, setSmartArtDialog] = useState<{
    mode: 'insert' | 'edit';
    initial: SmartArtDraft;
    /** The empty placeholder the diagram goes into. */
    placeholder?: number;
  } | null>(null);
  /** The diagram node whose text is edited on the canvas (CORE-SMART-004). */
  const [nodeEdit, setNodeEdit] = useState<SlideSmartArtNode | null>(null);
  /** SmartArt Design tools (CORE-SMART-004): text pane open, current shape, live preview. */
  const [smartPane, setSmartPane] = useState(false);
  const [smartNode, setSmartNode] = useState<number | null>(null);
  const [smartPreview, setSmartPreview] = useState<string | null>(null);
  // 3D models (CORE-3DMODEL-001): pan & zoom mode and the alt text dialog.
  // Pan & zoom is on for one model (off once another object is selected).
  const [panZoomFor, setPanZoomFor] = useState<number | null>(null);
  const [model3dAlt, setModel3dAlt] = useState(false);
  // Zooms (SLIDE-ZOOM-001): the Insert › Zoom picker.
  const [zoomDialog, setZoomDialog] = useState<ZoomDialogKind | null>(null);
  const [selectData, setSelectData] = useState(false);
  const [chartDialog, setChartDialog] = useState<ChartWindow | null>(null);
  // Insert › Table: the size grid under the button.
  const [tablePick, setTablePick] = useState<{
    x: number;
    y: number;
    /** The empty placeholder it goes into. */
    placeholder?: number;
  } | null>(null);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportDocsOpen, setExportDocsOpen] = useState(false);
  /** The File screen opens on its Print page (Ctrl+P). */
  const [printOpen, setPrintOpen] = useState(false);
  const [backstage, setBackstage] = useState(false);
  /** PDF/A, tagged PDF and bookmarks dialog (CORE-FMT-002). */
  const [pdfOptionsOpen, setPdfOptionsOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [videoOpen, setVideoOpen] = useState(false);
  const [sortFrom, setSortFrom] = useState<number | null>(null);
  const [sortOver, setSortOver] = useState<number | null>(null);
  const showRef = useRef<HTMLDivElement>(null);
  const slideRef = useRef<HTMLDivElement>(null);
  const colorId = useId();
  const [colorTarget, setColorTarget] = useState<ColorTarget>('fill');
  const [stageRef, stage] = useSize();
  const [stageEl, setStageEl] = useState<HTMLElement | null>(null);
  // Editing zoom of the slide (CORE-UI-007): `null` = fit the window; the notes pane.
  const [stageZoom, setStageZoom] = useState<number | null>(null);
  const [notesShown, setNotesShown] = useState(true);
  const thumbsEl = useRef<HTMLElement | null>(null);
  const glyphs = useMemo(() => new GlyphStore(engine), [engine]);
  const images = useMemo(() => new ImageStore(engine), [engine]);
  // Closing the editor releases the decoded pictures (CORE-PERF-001).
  useEffect(() => () => images.clear(), [images]);
  const showCache = useMemo(() => new ShowCache(engine), [engine]);

  const count = info?.pageCount ?? 0;
  // Shapes of every slide in reading order for screen readers (WCAG 1.3.1 / 4.1.2).
  const outline = useSlideOutline(engine, count, edit);
  const slideSize = info?.pages[0] ?? { width: 960, height: 540 };
  const modified = edit?.modified ?? false;

  const fail = useCallback(
    (e: unknown) => setError(e instanceof Error ? e.message : String(e)),
    [],
  );

  // Text editing: open until the engine reports it ended (after it started).
  const editingRef = useRef<{ id: number; confirmed: boolean } | null>(null);

  /** Apply an engine result: selection, dirty slides, slide list. */
  const apply = useCallback((r: SlideEditResult) => {
    setEdit(r);
    setPreview(r.preview ?? null);
    setRefused(r.error ?? '');
    setInfo(r.info);
    setCurrent(r.slide);
    if (r.slidesChanged) {
      setRevs((v) => Array.from({ length: r.info.pageCount }, (_, i) => (v[i] ?? 0) + 1));
    } else if (r.dirty.length) {
      setRevs((v) => {
        const n = [...v];
        for (const i of r.dirty) n[i] = (n[i] ?? 0) + 1;
        return n;
      });
    }
  }, []);

  const ctrl = useMemo(() => new SlideController(engine, apply, fail), [engine, apply, fail]);
  // Chart texts the engine generates follow the language of the interface, now and when it changes.
  const engineLanguage = useRef<string | null>(null);
  useEffect(() => {
    const before = engineLanguage.current;
    if (before === uiLang) return;
    engineLanguage.current = uiLang;
    // At the start no slide is drawn yet: the answer is no result of the deck.
    if (before !== null) void ctrl.setUiLanguage(uiLang);
    else
      void engine
        .init()
        .then(() => engine.slideCommand({ cmd: 'setUiLanguage', language: uiLang }))
        .catch(() => undefined);
  }, [engine, ctrl, uiLang]);
  // Stop recording waits for queued commands (CORE-SCRIPT-002).
  useEffect(() => recorder.setSettle(() => ctrl.idle()), [recorder, ctrl]);
  // Dictation (CORE-LANG-002): into the text being edited, one setText per phrase.
  const dictationTarget = useCallback(
    () =>
      slideDictationTarget({
        run: (c) => ctrl.run(c),
        latest: () => ctrl.last,
        idle: () => ctrl.idle(),
      }),
    [ctrl],
  );
  const dictation = useDictation(platform.dictation, dictationTarget);
  const [dictationLink] = useState(() => new DictationLink());
  useEffect(() => {
    dictationLink.attach(dictation);
  });

  // The engine ended text editing (other command, slide change): close the editor.
  useEffect(() => {
    const ed = editingRef.current;
    if (!ed || !edit) return;
    if (edit.textEdit?.id === ed.id) ed.confirmed = true;
    // This may be the result of a key in an equation while the next one has left it already.
    else if (ed.confirmed || (edit.math && !ctrl.last?.textEdit)) {
      editingRef.current = null;
      setEditing(null);
    }
  }, [edit, ctrl]);

  // Live collaboration: collaborators' edits and selected objects.
  useEffect(() => {
    const unChange = engine.onSlideExternalChange?.(apply);
    const unPeers = engine.onSlidePeers?.(setPeers);
    return () => {
      unChange?.();
      unPeers?.();
    };
  }, [engine, apply]);
  usePromptFonts(platform.fonts, edit?.placeholderLooks);
  const run = useCallback((cmd: SlideCommand) => void ctrl.run(cmd), [ctrl]);
  const applySize = useCallback(
    (cmd: SlideCommand) => {
      const master = !!ctrl.last?.masterView;
      // The slides are away while their masters are edited: the size is changed with them.
      if (master) run({ cmd: 'masterView', on: false });
      run(cmd);
      if (master) run({ cmd: 'masterView', on: true });
    },
    [ctrl, run],
  );
  /** A new slide size; content that has to become smaller is asked about first. */
  const sizeSlides = useCallback(
    (cmd: Extract<SlideCommand, { cmd: 'setSlideSize' }>) => {
      const now = ctrl.last?.design;
      if (now && shrinks(now, cmd)) setSizeOpen({ cmd });
      else applySize(cmd);
    },
    [ctrl, applySize],
  );
  // Spelling of the shown slide and of the whole deck (CORE-SPELL-006).
  const spelling = useSlideSpelling(engine, edit, current, count > 0);
  const { setDialog: setSpellDialog, toggle: toggleSpelling, asYouType } = spelling;
  const covers = useSlideCovers(engine, edit, current, [
    ...(edit?.placeholderShapes ?? []),
    ...spelling.marks.map((m) => m.id),
  ]);
  // Cut and Copy take the slides when the slide panel was used last, shapes otherwise.
  const [panelUsed, setPanelUsed] = useState(false);
  // Chart Design gallery of the selected chart (CORE-CHART-007), loaded when a menu opens.
  // The previews and the style the chart has: read again when the chart or its style changes.
  const chartInfo = edit?.chart;
  const chartKey = chartInfo ? `${chartInfo.id}|${chartInfo.kind}|${chartInfo.style ?? ''}` : '';
  const loadGallery = useMemo(() => {
    const load = slideGalleryLoader((cmd) => ctrl.run(cmd));
    return async () => (chartKey ? load() : null);
  }, [ctrl, chartKey]);
  const [saveTemplate, setSaveTemplate] = useState(false);
  const runResult = useCallback((cmd: SlideCommand) => ctrl.run(cmd), [ctrl]);
  const queryResult = useCallback((cmd: SlideCommand) => ctrl.query(cmd), [ctrl]);
  /** Posts a comment / reply with its @mentions and task, then notifies the people (CORE-COMMENT-001). */
  const postComment = useCallback(
    async (parent: string | null, extra: MentionSubmit) => {
      const ids = (r: SlideEditResult | null | undefined) =>
        new Set((r?.comments ?? []).flatMap((th) => th.comments.map((c) => c.id)));
      const before = ids(edit);
      const r = await ctrl.run({
        cmd: 'addComment',
        ...(parent ? { parent } : {}),
        text: extra.text,
        author: platform.auth?.user?.name ?? '',
        date: new Date().toISOString(),
        ...mentionFields(extra.mentions, extra.assignee),
      });
      const added = [...ids(r)].find((id) => !before.has(id));
      if (added) {
        void notifyMentions(platform.people, {
          commentId: added,
          text: extra.text.trim(),
          mentions: extra.mentions,
          assignee: extra.assignee,
          app: 'slide',
        });
      }
    },
    [ctrl, edit, platform],
  );
  // Edit points (CORE-SHAPE-001): the shape whose points are being edited.
  const [pointsFor, setPointsFor] = useState<number | null>(null);
  const selectedId = edit?.selection.length === 1 ? (edit.selection[0]?.id ?? null) : null;
  const selectedIdRef = useRef(selectedId);
  useEffect(() => {
    selectedIdRef.current = selectedId;
  }, [selectedId]);
  /** The picture being cropped on the slide. */
  const [cropFor, setCropFor] = useState<number | null>(null);
  /** The picture whose transparent colour is being picked. */
  const [transparentFor, setTransparentFor] = useState<number | null>(null);
  const cropLeave = useRef<(() => void) | null>(null);
  const setEditingPoints = useCallback(
    (on: boolean) => setPointsFor(on ? selectedIdRef.current : null),
    [],
  );
  // CORE-SEC-001: final mark, password to modify, label.
  const runSecurity = useCallback((cmd: SlideCommand) => ctrl.run(cmd), [ctrl]);
  const protection = useFileProtection(runSecurity, (platform as Partial<Platform>).auth?.user);
  const { run: runProtect, setUi: setProtectUi } = protection;
  const protectionOpened = useRef(protection.opened);
  useEffect(() => {
    protectionOpened.current = protection.opened;
  });
  useEffect(() => {
    if (epoch > 0) void protectionOpened.current();
  }, [epoch]);

  // Symbol picker: typed into the shape text being edited (its textarea sends `setText`
  // on input, one undo step), else placed in a new text box.
  const insertSymbol = useCallback(
    (char: string) => {
      const ta = slideRef.current?.querySelector('textarea');
      if (ta) {
        ta.setRangeText(char, ta.selectionStart, ta.selectionEnd, 'end');
        ta.dispatchEvent(new Event('input', { bubbles: true }));
        return;
      }
      run({ cmd: 'insertTextBox', text: char });
    },
    [run],
  );

  const load = useCallback(
    async (
      bytes: Uint8Array,
      name: string,
      password?: string,
      editTemplate = false,
      path?: string,
    ) => {
      setStatus(t('slideEditor.loading'));
      setError('');
      await engine.init();
      let doc: DocInfo;
      try {
        doc = await engine.open(bytes, name, password);
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes(PASSWORD_REQUIRED) || msg.includes(WRONG_PASSWORD)) {
          setStatus('');
          setPasswordPrompt({ bytes, name, path, wrong: msg.includes(WRONG_PASSWORD) });
          return;
        }
        throw e;
      }
      // CORE-FMT-001: a template (.potx / .potm) starts a new, untitled deck of the
      // matching type unless the user asked to edit it; a slide show starts the show.
      const plan = planOpen(doc.variant, doc.name || name, editTemplate);
      if (plan.saveAs)
        doc = (await engine.slideCommand({ cmd: 'saveFormat', ext: plan.saveAs })).info;
      setTemplateFile(plan.variant?.template ? { bytes, name, path } : null);
      setMacroBanner(!!doc.macros);
      setSignedNotice(!plan.fromTemplate && looksSigned(bytes));
      setLostNotice(doc.lost ?? []);
      images.clear();
      setEditing(null);
      setNotesDraft(null);
      setInfo(doc);
      Object.assign(saveTarget, { untitled: plan.fromTemplate, odp: false });
      saveTarget.file.opened(plan.fromTemplate ? null : path);
      setNewDeck(plan.fromTemplate);
      // .ppt / .odp decks are converted: they are saved as .pptx.
      setFileName(doc.name || name);
      setCurrent(0);
      setRevs([]);
      setEpoch((e) => e + 1);
      setStatus('');
      platform.window.setTitle(`${doc.name || name} — ${t('app.slide')}`);
      await ctrl.run({ cmd: 'state' });
      void ctrl.query(slideAutoCorrect());
      if (plan.fromTemplate) setStatus(t('fileVariants.fromTemplate', { name }));
      setAutoShow(plan.show);
    },
    [engine, images, platform, t, ctrl, saveTarget],
  );

  // Photo album, slides from an outline, reuse slides (SLIDE-ALBUM-001).
  const albumTools = useAlbumTools({
    t,
    language: uiLang,
    platform,
    engine: platform.engine,
    ctrl,
    load,
    hasDeck: count > 0,
    modified,
    slideSize,
    setStatus,
    fail,
  });
  const { openAlbum, pickOutline, toggleReuse, closeReuse, reuseOpen: reusePaneOpen } = albumTools;

  useEffect(() => {
    platform.window.setTitle(t('appTitle.slide'));
  }, [platform, t]);

  // Asks about unsaved changes before another deck takes the place of this one.
  const leaving = useRef<() => Promise<boolean>>(() => Promise.resolve(true));
  useEffect(() => {
    const un = platform.shell.onOpenRequest(
      (f) =>
        void leaving
          .current()
          .then((ok) => (ok ? load(f.bytes, f.name, undefined, false, f.path) : undefined))
          .catch(fail),
    );
    return un;
  }, [platform, load, fail]);

  // Notes for the presenter view.
  useEffect(() => {
    if (!info || view !== 'presenter') return;
    let cancelled = false;
    void engine
      .getSlideNotes(Math.min(pos.slide, count - 1))
      .then((n) => !cancelled && setNotes(n))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [engine, info, pos.slide, count, view]);

  // Clock for the presenter view and the rehearsal timer.
  useEffect(() => {
    if (view !== 'presenter' && !rehearsing && !recording) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [view, rehearsing, recording]);

  const goTo = useCallback(
    (i: number) => {
      const n = Math.max(0, Math.min(i, count - 1));
      setCurrent(n);
      setEditing(null);
      run({ cmd: 'goTo', slide: n });
    },
    [count, run],
  );

  // The spelling dialog shows an issue: its slide, its shape selected.
  const showSpellIssue = useCallback(
    (i: SlideIssue) => {
      if (i.slide !== current) goTo(i.slide);
      if ('id' in i.target) run({ cmd: 'select', ids: [i.target.id] });
    },
    [current, goTo, run],
  );

  const setup: SlideShowSetup = edit?.presenting?.setup ?? DEFAULT_SHOW_SETUP;
  // Audience screen (second window) of the presenter view.
  const audience = useMemo(
    () =>
      new AudienceLink(platform, async () => {
        await ctrl.idle();
        return { name: fileName || 'deck.pptx', bytes: await engine.savePptx() };
      }),
    [platform, engine, ctrl, fileName],
  );
  useEffect(() => () => audience.stop(), [audience]);
  useEffect(() => {
    if (!audience.open) return;
    if (view === 'show' || view === 'presenter') {
      audience.update(
        pos.slide,
        black,
        false,
        pos.click,
        pos.enter,
        {
          white,
          zoom,
          ink: inkVisible ? ink.strokes(pos.slide) : [],
          narration: setup.narration && !recording,
          recording,
          still: showRun.still,
          links: showLinks,
        },
        pos.zoom,
      );
    } else {
      audience.update(current, false, true);
      audience.stop();
    }
  }, [
    audience,
    view,
    current,
    black,
    pos,
    white,
    zoom,
    ink,
    inkRev,
    inkVisible,
    setup.narration,
    recording,
    showRun.still,
    showLinks,
  ]);

  const customShows = edit?.presenting?.customShows;

  const openShow = useCallback(
    (
      from: number,
      presenter: boolean,
      opts: { custom?: number; rehearse?: boolean; record?: boolean; only?: boolean } = {},
    ) => {
      if (!count) return;
      const pr = ctrl.last?.presenting;
      const st = pr?.setup ?? DEFAULT_SHOW_SETUP;
      let order = playOrder(count, {
        setup: st,
        customShows: pr?.customShows,
        hidden: pr?.hidden,
        custom: opts.custom ?? null,
      });
      // `only`: this slide alone (recording it again), hidden or not.
      if (opts.only || order.length === 0) order = [Math.max(0, Math.min(from, count - 1))];
      // A kiosk loops until Esc and restarts after inactivity (§19.2.1.17).
      const kiosk = st.showType === 'kiosk' && !presenter && !opts.rehearse && !opts.record;
      const at = opts.custom !== undefined ? 0 : startAt(order, from);
      const first = order[at] ?? 0;
      setReturnView(view === 'show' || view === 'presenter' ? 'normal' : view);
      setCurrent(first);
      // A new show: no link is followed yet (their text is in the hyperlink colour).
      void engine.slideCommand({ cmd: 'actionResetFollowed' }).catch(() => {});
      setShowLinks(NO_LINKS);
      setLinkAsk(null);
      setLinkNotice(null);
      showCache.clear(!!opts.record);
      setPlay({
        pos: { at, slide: first, click: 0, enter: 'transition', from: null },
        run: newRun(order, { loop: !opts.record && (st.loop || kiosk), still: !st.animation }),
        base: order,
      });
      setBlack(false);
      setWhite(false);
      setTool('pointer');
      setZoom(NO_ZOOM);
      setGridOpen(false);
      setShowMenuAt(null);
      setShowKeysOpen(false);
      setInkShown(true);
      ink.clear();
      setInkRev((n) => n + 1);
      setKioskOn(kiosk);
      setClock(opts.rehearse ? new RehearsalClock(Date.now()) : null);
      setStartedAt(Date.now());
      setNow(Date.now());
      setEditing(null);
      // Browsed by one person: the slides play in the window (reading view).
      const browse = st.showType === 'browse' && !presenter && !opts.rehearse && !opts.record;
      setView(presenter ? 'presenter' : browse ? 'reading' : 'show');
    },
    [count, view, showCache, ctrl, ink, engine],
  );
  const startShow = useCallback(
    (...how: Parameters<typeof openShow>) => ctrl.settled(() => openShow(...how)),
    [ctrl, openShow],
  );

  // .ppsx / .ppsm open straight into the slide show (the deck itself opens normally).
  useEffect(() => {
    if (!autoShow || !count) return;
    const timer = setTimeout(() => {
      setAutoShow(false);
      startShow(0, false);
    }, 0);
    return () => clearTimeout(timer);
  }, [autoShow, count, startShow]);

  const endShow = useCallback(() => {
    setView(returnView);
    // From the end screen: the last slide of the playing order, not of the deck.
    const last = showRun.order[showRun.order.length - 1] ?? 0;
    const n = Math.min(pos.slide < count ? pos.slide : last, Math.max(0, count - 1));
    setCurrent(n);
    run({ cmd: 'goTo', slide: n });
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    const timings = clock ? clock.finish(Date.now()) : null;
    setClock(null);
    setKioskOn(false);
    setGridOpen(false);
    setZoom(NO_ZOOM);
    setTool('pointer');
    setWhite(false);
    const kept = timings && timings.length > 0 ? timings : null;
    if (rec) {
      // A recording: its ink, clicks and clips are saved together (SLIDE-REC-001).
      setRec(null);
      ink.setClock(null);
      const o = rec.opts;
      const aspect = rec.session?.aspect ?? null;
      void rec.recorder.finish().then((takes) => {
        if (!takes.length) return;
        const slides: SlideRecordingInput[] = recordingInput(takes, (s) => ink.timed(s), {
          narration: o.narration,
          camera: o.camera,
          corner: o.corner,
          aspect,
        });
        setEndKey((k) => k + 1);
        setEndState({
          ink: false,
          timings: null,
          recording: { slides, totalMs: takes.reduce((s, x) => s + x.durationMs, 0) },
        });
      });
      return;
    }
    if (!ink.isEmpty() || kept) {
      setEndKey((k) => k + 1);
      setEndState({ ink: !ink.isEmpty(), timings: kept });
    }
  }, [returnView, count, pos.slide, showRun, run, ink, clock, rec]);

  /** Keep (or drop) the show's ink and rehearsed timings: one undo step each. */
  const finishEnd = useCallback(
    (keep: { ink: boolean; timings: boolean; recording?: boolean }) => {
      const st = endState;
      setEndState(null);
      if (!st) return;
      if (keep.recording && st.recording) {
        run({
          cmd: 'saveRecording',
          slides: st.recording.slides,
          names: {
            narration: t('showRecord.narrationName'),
            camera: t('showRecord.cameraName'),
            ink: t('showRecord.inkName'),
          },
        });
      }
      if (keep.ink && st.ink && !ink.isEmpty()) {
        run({ cmd: 'keepInk', ink: ink.toCommand(), name: t('showTools.inkName') });
      }
      if (keep.timings && st.timings) {
        run({
          cmd: 'setTimings',
          timings: st.timings.map((x) => ({ slide: x.slide, ms: x.ms })),
          useTimings: true,
        });
      }
      ink.clear();
      setInkRev((n) => n + 1);
    },
    [endState, ink, run, t],
  );

  /** A new place in the playing order; the slide left is the transition's outgoing one. */
  const placed = useCallback(
    (prev: Pos, next: RunPos): Pos => ({
      ...next,
      from: next.enter === 'transition' && prev.slide < count ? prev.slide : null,
    }),
    [count],
  );

  /** Slide show navigation: clicks play the next effect, then the next slide of the order. */
  const moveShow = useCallback(
    (a: ShowAction) => {
      setBlack(false);
      setWhite(false);
      if (a !== 'next' && a !== 'prev' && a !== 'first' && a !== 'last') return;
      // On the end screen the next step (key or click) leaves the show.
      if (a === 'next' && pos.slide >= count && (view === 'show' || view === 'presenter')) {
        endShow();
        return;
      }
      const clicks = (i: number) => showCache.peek(i)?.clicks ?? 0;
      setPlay((x) => {
        const r0 = x.run.order.length ? x.run : newRun(Array.from({ length: count }, (_, i) => i));
        const r = runStep(r0, runPosOf(x.pos, r0), a, count, clicks);
        return { ...x, run: r.run, pos: placed(x.pos, r.pos) };
      });
    },
    [count, showCache, placed, pos.slide, view, endShow],
  );

  /** A followed text link takes the theme's followed colour the next time its slide shows. */
  const markFollowed = useCallback(
    (link: SlideShowLink) => {
      if (!link.text || !link.key || link.history === false) return;
      const key = link.key;
      setShowLinks((s) => withFollowed(s, key));
      void engine
        .slideCommand({ cmd: 'actionFollowed', key: link.key })
        .then(() => showCache.stale())
        .catch(() => {});
    },
    [engine, showCache],
  );

  /**
   * An action of the show (SLIDE-ACTION-001, docs/security.md): jumps inside the deck run
   * at once; a web or mail address is opened only after the user says so (and never
   * because the pointer passed over it); programs, macros, files and unknown actions are
   * never run — a click on one says so.
   */
  const followLink = useCallback(
    (link: SlideShowLink) => {
      setShowLinks((s) => withHit(s, pos.slide, showCache.peek(pos.slide)?.links ?? [], link));
      const policy = actionPolicy(link);
      const clicked = (link.on ?? 'click') === 'click';
      if (policy.kind === 'blocked') {
        if (clicked) setLinkNotice({ reason: policy.reason, detail: policy.detail });
        return;
      }
      if (policy.kind === 'external') {
        if (clicked) setLinkAsk({ policy, link });
        return;
      }
      markFollowed(link);
      const clicks = (i: number) => showCache.peek(i)?.clicks ?? 0;
      const r = runLink(
        play.run,
        runPosOf(play.pos, play.run),
        // A zoom flies in from its own box.
        link.action.kind === 'zoom' ? { ...link.action, rect: link.rect } : link.action,
        count,
        clicks,
        customShows ?? [],
      );
      if (r === 'end') endShow();
      else setPlay((x) => ({ ...x, run: r.run, pos: placed(x.pos, r.pos) }));
    },
    [play, pos.slide, count, showCache, customShows, endShow, placed, markFollowed],
  );

  /** "Open" in the show's prompt: the address goes to the host, checked once more. */
  const openAskedLink = useCallback(() => {
    const ask = linkAsk;
    if (!ask) return;
    setLinkAsk(null);
    const url = ask.policy.url;
    if (!isAllowedUrl(url)) {
      setLinkNotice({ reason: 'scheme', detail: url });
      return;
    }
    const shell = platform.shell;
    if (!shell.openExternal) {
      setLinkNotice({ reason: 'noHost', detail: url });
      return;
    }
    markFollowed(ask.link);
    void shell.openExternal(url).catch(() => setLinkNotice({ reason: 'noHost', detail: url }));
  }, [linkAsk, platform, markFollowed]);

  /** "Open link" of the editor: asks before a web or mail address, never runs a program. */
  const openSelectedLink = useCallback(async () => {
    const link = linkOf((await ctrl.run({ cmd: 'actionInfo' }))?.action);
    const to = link && openLink(link, current, count);
    if (!link || !to) return;
    if (to.kind === 'goTo') goTo(to.slide);
    else if (to.kind === 'blocked') setLinkNotice({ reason: to.reason, detail: to.detail });
    else {
      setLinkAsk({
        policy: to,
        link: { shapeId: 0, rect: [0, 0, 0, 0], action: link.target, safety: link.safety },
      });
    }
  }, [ctrl, current, count, goTo]);

  /** Insert › Link / Action: the dialog on the selection (a text range keeps its offsets). */
  const openActionDialog = useCallback(
    async (kind: 'link' | 'action') => {
      const r = await ctrl.run({ cmd: 'actionInfo' });
      const te = r?.textEdit;
      // The selected text, or the whole link the caret is in.
      const at = r?.action?.range;
      const range =
        te && at
          ? { id: te.id, start: at[0], end: at[1], ...(te.cell && { cell: te.cell }) }
          : null;
      if (r?.action) setActionDialog({ kind, info: r.action, range });
    },
    [ctrl],
  );

  /** Apply the dialog's actions; it stays open when the engine refuses one. */
  const applyActions = useCallback(
    async (changes: { on: SlideActionTrigger; spec: SlideActionSpec }[]) => {
      const range = actionDialog?.range ?? null;
      for (const c of changes) {
        if (range) {
          // The dialog took the focus: the text range is selected again.
          await ctrl.run({ cmd: 'select', ids: [range.id] });
          await ctrl.run({ cmd: 'textSelect', ...range });
        }
        const r = await ctrl.run({
          cmd: 'actionSet',
          on: c.on,
          spec: c.spec,
          scope: range ? 'auto' : 'shape',
        });
        if (!r || r.error) return;
      }
      setActionDialog(null);
    },
    [ctrl, actionDialog],
  );

  /** Go-to-slide grid: place `at` of the order. */
  const gotoShow = useCallback(
    (at: number) => {
      const clicks = (i: number) => showCache.peek(i)?.clicks ?? 0;
      setGridOpen(false);
      setBlack(false);
      setWhite(false);
      setPlay((x) => {
        const r = runGoto(x.run, runPosOf(x.pos, x.run), at, clicks);
        return { ...x, run: r.run, pos: placed(x.pos, r.pos) };
      });
    },
    [showCache, placed],
  );

  // Phone remote and online presentation (SLIDE-REMOTE-001): commands from the paired phone
  // drive the show like the keyboard; the phone and the viewers get the show's state.
  const showing = view === 'show' || view === 'presenter';
  const remoteCommand = (a: RemoteAction) => {
    if (a === 'start') {
      if (!showing) startShow(current, false);
      return;
    }
    if (!showing) return;
    if (a === 'end') endShow();
    else if (a === 'black' || a === 'white') {
      const c = toggleCover(black ? 'black' : white ? 'white' : 'none', a);
      setBlack(c === 'black');
      setWhite(c === 'white');
    } else moveShow(a);
  };
  const remote = useRemotePresenting({
    provider: platform.remoteShow,
    deck: async () => {
      await ctrl.idle();
      return { name: fileName || 'deck.pptx', bytes: await engine.savePptx() };
    },
    onCommand: remoteCommand,
  });
  const [remoteOpen, setRemoteOpen] = useState(false);
  const [onlineOpen, setOnlineOpen] = useState(false);
  const remoteState = remote.state;
  const remoteSend = remote.send;
  const phoneOn = remoteState.paired || remoteState.phone;
  // The phone's view: slide, notes, thumbnails of this and the next slide, timer.
  const remoteThumbs = useRef(new Map<string, Promise<string | null>>());
  useEffect(() => {
    if (!phoneOn || !count) return;
    let cancelled = false;
    const slide = showing ? Math.min(pos.slide, count - 1) : Math.min(current, count - 1);
    const at = showing ? (pos.at ?? 0) : slide;
    const order = showing ? showRun.order : [];
    const next = showing ? order[at + 1] : slide + 1 < count ? slide + 1 : undefined;
    const thumb = (i: number | undefined) => {
      if (i === undefined || i >= count) return Promise.resolve(null);
      const k = `${epoch}:${revs[i] ?? 0}:${i}`;
      let p = remoteThumbs.current.get(k);
      if (!p) {
        p = slideThumbnail(engine, glyphs, images, i, 360).catch(() => null);
        remoteThumbs.current.set(k, p);
        if (remoteThumbs.current.size > 64)
          remoteThumbs.current.delete(remoteThumbs.current.keys().next().value!);
      }
      return p;
    };
    void Promise.all([engine.getSlideNotes(slide).catch(() => ''), thumb(slide), thumb(next)]).then(
      ([n, cur, nxt]) => {
        if (cancelled) return;
        remoteSend({
          type: 'remote',
          showing,
          slide,
          total: count,
          at: at + 1,
          of: showing ? order.length : count,
          click: showing ? pos.click : 0,
          clicks: showCache.peek(slide)?.clicks ?? 0,
          black,
          white,
          ended: showing && pos.slide >= count,
          notes: n,
          current: cur,
          next: nxt,
          startedAt: showing ? startedAt : null,
        });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [
    phoneOn,
    remoteState.phone,
    showing,
    pos,
    current,
    count,
    black,
    white,
    showRun,
    epoch,
    revs,
    engine,
    glyphs,
    images,
    showCache,
    startedAt,
    remoteSend,
  ]);
  // Viewers of the online presentation follow the show (the same message as the audience screen).
  const onlineOn = remoteState.online !== null;
  useEffect(() => {
    if (!onlineOn) return;
    remoteSend({
      type: 'show',
      live: showing,
      slide: showing ? pos.slide : current,
      black: showing && black,
      ended: showing && pos.slide >= count,
      click: showing ? pos.click : 0,
      enter: showing ? pos.enter : 'jump',
      tools: {
        white: showing && white,
        zoom,
        ink: showing && inkVisible ? ink.strokes(pos.slide) : [],
        narration: setup.narration && !recording,
        recording,
        still: showRun.still,
        links: showLinks,
      },
      ...(showing && pos.zoom ? { zoom: pos.zoom } : {}),
    });
  }, [
    onlineOn,
    showing,
    pos,
    current,
    black,
    white,
    zoom,
    ink,
    inkRev,
    inkVisible,
    count,
    remoteSend,
    setup.narration,
    recording,
    showRun.still,
    showLinks,
  ]);

  // Live subtitles (SLIDE-REMOTE-001): speech → text through the platform's dictation provider.
  const [captionSettings, setCaptionSettings] = useState<CaptionSettings>(() => ({
    ...DEFAULT_CAPTIONS,
    lang: uiLang === 'en-US' ? 'en-US' : 'vi-VN',
  }));
  const [captionsOpen, setCaptionsOpen] = useState(false);
  const captions = useLiveCaptions({
    dictation: platform.dictation,
    translation: platform.translation,
    settings: captionSettings,
    active: captionSettings.enabled && showing,
  });
  const captionsEnabled = captionSettings.enabled;
  const captionsAvailable = captions.available;

  // Rehearsal: time each slide of the order.
  useEffect(() => {
    if (!clock) return;
    // The end screen does not count for the last slide.
    if (pos.slide < count) {
      clock.resume(Date.now());
      clock.enter(pos.slide, Date.now());
    } else clock.pause(Date.now());
  }, [clock, pos.slide, count]);

  // Recording (SLIDE-REC-001): one take per slide (a slide shown again is recorded again, its
  // ink with it), the clicks that play its effects; the end screen stops the clock.
  const recPrev = useRef<{ slide: number; click: number } | null>(null);
  useEffect(() => {
    if (!rec) {
      recPrev.current = null;
      return;
    }
    const r = rec.recorder;
    const slide = pos.slide < count ? pos.slide : null;
    let fresh = false;
    if (r.state !== 'idle') fresh = r.enter(slide);
    else if (slide !== null) {
      r.start(slide);
      fresh = true;
    }
    if (fresh && slide !== null) {
      ink.clear(slide);
      // Redrawn after this effect (the ink layer is not React state).
      queueMicrotask(() => setInkRev((n) => n + 1));
    }
    const prev = recPrev.current;
    if (prev && prev.slide === pos.slide && pos.click > prev.click && pos.enter === 'click') {
      r.click();
    }
    recPrev.current = { slide: pos.slide, click: pos.click };
    if (slide === null) rec.total.pause(Date.now());
    else if (r.state === 'recording') rec.total.resume(Date.now());
  }, [rec, pos.slide, pos.click, pos.enter, count, ink]);

  /** Open the devices and start the show as a recording. */
  const startRecording = useCallback(
    async (from: number, o: RecordOptions, only = false) => {
      setRecordAsk(null);
      setRecOpts(o);
      let session: MediaCaptureSession | null = null;
      let notice: string | null = null;
      if ((o.narration || o.camera) && platform.media) {
        try {
          session = await platform.media.open({ audio: o.narration, video: o.camera });
        } catch {
          notice = t('showRecord.denied');
        }
      }
      const recorder = new ShowRecorder(session);
      startShow(from, false, { record: true, only });
      ink.setClock(() => recorder.inkTime());
      setRec({
        recorder,
        session,
        opts: {
          ...o,
          narration: o.narration && !!session?.audio,
          camera: o.camera && !!session?.video,
        },
        total: new RehearsalClock(Date.now()),
        notice,
      });
    },
    [platform, ink, startShow, t],
  );
  // The recorder goes with the editor.
  const recRef = useRef(rec);
  useEffect(() => {
    recRef.current = rec;
  }, [rec]);
  useEffect(() => () => recRef.current?.recorder.cancel(), []);

  // Kiosk: restart after the inactivity period (§19.2.1.17 kiosk@restart).
  const restartMs = setup.restartMs;
  useEffect(() => {
    if (!kioskOn || view !== 'show') return;
    const timer = new InactivityTimer(restartMs, () => {
      const clicks = (i: number) => showCache.peek(i)?.clicks ?? 0;
      setPlay((x) => {
        const fresh = newRun(x.base, { loop: true, still: x.run.still });
        const r = runGoto(fresh, runPosOf(x.pos, fresh), 0, clicks);
        return { ...x, run: { ...r.run, prev: null }, pos: placed(x.pos, r.pos) };
      });
    });
    timer.start();
    const poke = () => timer.poke();
    window.addEventListener('pointermove', poke);
    window.addEventListener('pointerdown', poke);
    window.addEventListener('keydown', poke);
    return () => {
      timer.stop();
      window.removeEventListener('pointermove', poke);
      window.removeEventListener('pointerdown', poke);
      window.removeEventListener('keydown', poke);
    };
  }, [kioskOn, view, showCache, restartMs, placed]);

  // Prefetch the next slide's show data (its click count decides what "next" does).
  useEffect(() => {
    if ((view === 'show' || view === 'presenter') && pos.slide + 1 < count) {
      void showCache.get(pos.slide + 1);
    }
  }, [view, pos.slide, count, showCache]);

  // Automatic advance (§19.3.1.50 advTm) once the slide's effects are done.
  const autoTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  // S in the show stops the automatic advance; S again starts it from the current slide.
  const autoPausedRef = useRef(false);
  useEffect(
    () => () => {
      if (autoTimer.current) clearTimeout(autoTimer.current);
    },
    [pos, view],
  );
  const onShowIdle = useCallback(
    (s: SlideShowInfo, elapsed: number) => {
      const after = s.transition?.advanceAfterMs;
      if (autoTimer.current) clearTimeout(autoTimer.current);
      // Rehearsing, recording, or timings turned off in the setup (§19.2.1.30 useTimings): by
      // hand.
      if (clock || rec || !setup.useTimings || autoPausedRef.current) return;
      if (!after || s.slide !== pos.slide || pos.click < s.clicks) return;
      autoTimer.current = setTimeout(() => moveShow('next'), Math.max(0, after - elapsed));
    },
    [pos, moveShow, clock, rec, setup.useTimings],
  );
  /** A mouse click in the show (ignored at the end of a slide whose advClick is off). */
  const clickShow = useCallback(() => {
    const s = showCache.peek(pos.slide);
    // At a kiosk clicks do not move the show (timings and hyperlinks do).
    if (kioskOn) return;
    if (s && s.transition && !s.transition.advanceOnClick && pos.click >= s.clicks) return;
    moveShow('next');
  }, [showCache, pos, moveShow, kioskOn]);

  // Full screen while the show runs.
  useEffect(() => {
    if (view === 'show') void showRef.current?.requestFullscreen?.().catch(() => {});
  }, [view]);

  // Leaving full screen with the browser's own Esc ends the show too.
  useEffect(() => {
    const onFs = () => {
      if (!document.fullscreenElement && view === 'show') endShow();
    };
    document.addEventListener('fullscreenchange', onFs);
    return () => document.removeEventListener('fullscreenchange', onFs);
  }, [view, endShow]);

  /** Keys typed while a text is being opened for them; `null`: none is. */
  const typedAhead = useRef<string | null>(null);
  // The other keys pressed meanwhile (Ctrl+A, Delete, Tab, …) and all after them, in their order.
  const keysAhead = useRef<KeyboardEvent[]>([]);
  const [aheadSeq, setAheadSeq] = useState(0);
  /** They are being pressed again: what is typed now goes after them. */
  const replaying = useRef(false);
  /** The key at work now is one of them. */
  const again = useRef(false);
  const clipboardKey = useRef<(e: KeyboardEvent) => void>(() => {});
  const replayAhead = useCallback(() => {
    if (replaying.current || keysAhead.current.length === 0) return;
    replaying.current = true;
    setAheadSeq((n) => n + 1);
  }, []);
  // One key for each drawing: the text is open by now, with what was typed.
  useEffect(() => {
    if (!replaying.current) return;
    // The key before this one opens a text, or something else was pressed: they wait for that.
    const e = typedAhead.current === null ? keysAhead.current.shift() : undefined;
    if (!e) {
      replaying.current = false;
      return;
    }
    const at = document.activeElement ?? document.body;
    again.current = true;
    try {
      if (pressAgain(e, at) && at instanceof HTMLTextAreaElement && !typeKey(at, e)) {
        // The clipboard of a text is the browser's for a real key only.
        clipboardKey.current(e);
      }
    } finally {
      again.current = false;
    }
    void ctrl.idle().then(() => setTimeout(() => setAheadSeq((n) => n + 1)));
  }, [aheadSeq, ctrl]);
  useEffect(() => {
    const later = (e: KeyboardEvent) => {
      if (!replaying.current || again.current) return;
      if (/^(Control|Shift|Alt|Meta|AltGraph|CapsLock)$/.test(e.key)) return;
      const t = e.target;
      // A field or a dialog opened by one of them has its own keys.
      if (t !== document.body && !(t instanceof Element && slideRef.current?.contains(t))) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      keysAhead.current.push(e);
    };
    window.addEventListener('keydown', later, true);
    return () => window.removeEventListener('keydown', later, true);
  }, []);
  const takeTypedAhead = useCallback(() => {
    const insert = typedAhead.current;
    typedAhead.current = null;
    return insert ? { insert } : {};
  }, []);

  const chartWindows = useMemo(() => new ChartWindows(ctrl, setChartDialog), [ctrl]);
  useEffect(() => chartWindows.shown(chartDialog), [chartWindows, chartDialog]);
  useEffect(() => ctrl.watchTyped(chartWindows.typed), [ctrl, chartWindows]);
  useEffect(() => chartWindows.settle(chartInfo), [chartWindows, chartInfo]);
  const openChart = useCallback(
    (mode?: ChartDialogMode) => void chartWindows.open(mode).catch(fail),
    [chartWindows, fail],
  );

  const openings = useRef(0);
  const startEdit = useCallback(
    (
      shape: SlideShapeInfo,
      at?: { x: number; y: number },
      how?: { selectAll?: boolean; insert?: string; sel?: [number, number] },
    ) => {
      if (shape.kind === 'chart') {
        openChart();
        return;
      }
      if (shape.kind === 'smartart') {
        // On a node: its text is edited in place (it becomes the current shape); elsewhere in
        // the frame: the text pane opens.
        const pane = () => setSmartPane(true);
        if (!at) {
          pane();
          return;
        }
        void ctrl.run({ cmd: 'smartArtNodeAt', id: shape.id, x: at.x, y: at.y }).then((r) => {
          if (r?.smartartNode) {
            setSmartNode(r.smartartNode.node);
            setNodeEdit(r.smartartNode);
          } else pane();
        });
        return;
      }
      if (!shape.editableText) return;
      editingRef.current = { id: shape.id, confirmed: false };
      openings.current += 1;
      setEditing({
        id: shape.id,
        opening: openings.current,
        text: shape.text ?? '',
        rect: shape.rect,
        size: edit?.format.size ?? 18,
        at,
        ...takeTypedAhead(),
        ...how,
      });
    },
    [edit, ctrl, openChart, takeTypedAhead],
  );

  /**
   * Typing with nothing selected goes into the first empty placeholder of the slide; false when
   * there is none.
   */
  const typeIntoEmpty = useCallback(
    (keys: string): boolean => {
      const id = (ctrl.last ?? edit)?.placeholderShapes?.[0];
      if (id === undefined) return false;
      typedAhead.current = keys;
      void ctrl.run({ cmd: 'select', ids: [id] }).then((r) => {
        const one = r?.selection[0];
        if (one?.id === id && one.editableText) startEdit(one);
        typedAhead.current = null;
        replayAhead();
      });
      return true;
    },
    [ctrl, edit, startEdit, replayAhead],
  );

  /** Edit the text of a table cell on the canvas (the engine placed the caret). */
  const startCellEdit = useCallback(
    (te: SlideTextEdit) => {
      // Confirmed by the next result showing this text edit (like shapes).
      editingRef.current = { id: te.id, confirmed: false };
      setEditing({
        id: te.id,
        text: te.text,
        rect: te.rect,
        size: edit?.format.size ?? 18,
        cell: te.cell,
        sel: [te.start, te.end],
        ...takeTypedAhead(),
      });
    },
    [edit, takeTypedAhead],
  );

  /** Give the keyboard back to the shape text after using a control. */
  /** Give the keyboard back to the slide (task panes: Escape, F6). */
  const focusSlide = useCallback(() => slideRef.current?.focus(), []);

  /** Puts the caret into an equation: the one at the point, else at its end. */
  const enterEquation = useCallback(
    async (id: number, at?: { x: number; y: number }): Promise<boolean> => {
      const r = await ctrl.run(
        at ? { cmd: 'mathEnter', id, at: [at.x, at.y] } : { cmd: 'mathEnter', id, end: true },
      );
      if (r?.math) {
        editingRef.current = null;
        setEditing(null);
        return true;
      }
      // Markup the caret cannot go into: the equation box edits it.
      if (r?.error === 'mathUnsupported') setEquationBox(await selectedEquations(ctrl));
      return false;
    },
    [ctrl],
  );
  /** A key took the caret out of an equation: on in the text around it, else on the slide. */
  const leaveEquation = useCallback(
    (r: SlideEditResult) => {
      const te = r.textEdit;
      const one = r.selection[0];
      if (te?.cell) startCellEdit(te);
      else if (te && one) startEdit(one, undefined, { sel: [te.start, te.end] });
      else slideRef.current?.focus();
    },
    [startEdit, startCellEdit],
  );

  /** Insert › Equation: into the text of one shape or table cell, or a box of its own. */
  const newEquation = useCallback(async () => {
    // The caret of the equation closes the text that was edited.
    await ctrl.run({ cmd: 'mathNew' });
  }, [ctrl]);

  const exitEdit = useCallback(() => {
    editingRef.current = null;
    setEditing(null);
    run({ cmd: 'textExit' });
    slideRef.current?.focus();
  }, [run]);

  /**
   * Ctrl+Enter in a text: the next text placeholder of the slide gets the caret; after the
   * last one a new slide follows (the layout a new slide gets here) and its first
   * placeholder is edited.
   */
  const nextPlaceholder = useCallback(
    async (selected?: number) => {
      const from = selected ?? editingRef.current?.id;
      editingRef.current = null;
      setEditing(null);
      const cur = await ctrl.run({ cmd: 'textExit' });
      if (!cur) return;
      const editFirst = async (ids: number[]): Promise<boolean> => {
        for (const id of ids) {
          const r = await ctrl.run({ cmd: 'select', ids: [id] });
          const sh = r?.selection[0];
          if (sh && sh.id === id && sh.placeholder !== null && sh.editableText) {
            editingRef.current = { id, confirmed: false };
            setEditing({
              id,
              text: sh.text ?? '',
              rect: sh.rect,
              size: r?.format.size ?? 18,
              selectAll: true,
            });
            return true;
          }
        }
        return false;
      };
      const ids = (cur.objects ?? []).map((o) => o.id);
      const at = from === undefined ? -1 : ids.indexOf(from);
      if (await editFirst(ids.slice(at + 1))) return;
      const added = await ctrl.run({ cmd: 'addSlide' });
      if (!added || added.error) {
        slideRef.current?.focus();
        return;
      }
      setCurrent(added.slide);
      if (!(await editFirst((added.objects ?? []).map((o) => o.id)))) slideRef.current?.focus();
    },
    [ctrl],
  );

  const commitNotes = useCallback(() => {
    if (notesDraft === null) return;
    const text = fromEditorText(notesDraft);
    setNotesDraft(null);
    if (text !== (edit?.notes ?? '')) run({ cmd: 'setNotes', slide: current, text });
  }, [notesDraft, edit, current, run]);
  // Notes and outline text typed but not sent yet: Save, print and closing send it first.
  const [typed] = useState(() => new TypedText());
  useTypedPart(typed, {
    pending: () =>
      notesDraft !== null && fromEditorText(notesDraft) !== (ctrl.last?.notes ?? edit?.notes ?? ''),
    send: () => run({ cmd: 'setNotes', slide: current, text: fromEditorText(notesDraft ?? '') }),
  });
  useTypedPart(typed, { pending: chartWindows.pending, send: () => void ctrl.idle() });

  // The native colour input is found by id (registry commands run outside render).
  const pickColor = useCallback(
    (target: ColorTarget) => {
      setColorTarget(target);
      (document.getElementById(colorId) as HTMLInputElement | null)?.click();
    },
    [colorId],
  );

  // Clipboard: own copies carry a marker so pasting prefers the full internal
  // copy; pictures and text from other programs become a picture / text box.
  const toSystem = useCallback(
    async (r: SlideEditResult | null): Promise<void> => {
      const c = r?.clipboard;
      if (!c) return;
      const kind = r?.clip === 'slides' ? 'slides' : 'shapes';
      const copied = kind === 'shapes' ? { text: c.text, png: c.png } : null;
      ctrl.rememberShapesCopy(copied);
      setShapesCopy(copied);
      clipboardHistory.push({ app: 'slide', kind, text: c.text, png: c.png });
      const mark = ctrl.newClipMark(c.text);
      // Programs that take neither the drawing nor a picture of its own take the one in the page.
      const html = c.png
        ? `<img ${CLIP_MARK}="${mark}" src="data:image/png;base64,${c.png}">`
        : `<div ${CLIP_MARK}="${mark}">${escapeHtml(c.text)}</div>`;
      try {
        const cb = platform.clipboard;
        const png = c.png ? fromBase64(c.png) : undefined;
        const drawing = c.drawing ? fromBase64(c.drawing) : undefined;
        // Made only where it can be written: it takes a while.
        const deck =
          kind === 'slides' && cb.direct
            ? (await ctrl.query({ cmd: 'clipSlides' }))?.clipboard?.slides
            : undefined;
        const slides = deck ? fromBase64(deck) : undefined;
        await (cb.writeItems
          ? cb.writeItems({ text: c.text, html, png, drawing, slides })
          : cb.writeHtml(html, c.text));
      } catch {
        /* no system clipboard: the internal copy still works */
      }
    },
    [platform, ctrl],
  );
  /**
   * Runs an insertion; the new object goes into the empty placeholder it was started from, or
   * the one that takes its kind.
   */
  const insertInto = useCallback(
    (
      kind: InsertKind,
      from: number | undefined,
      insert: (placeholder: number | undefined) => Promise<SlideEditResult | null>,
    ) => {
      const work = async () => {
        const placeholder = from ?? fillTarget(ctrl.last, kind);
        const since =
          placeholder === undefined
            ? undefined
            : (await ctrl.query({ cmd: 'historyLen' }))?.history;
        const r = await insert(placeholder);
        if (placeholder === undefined || !r || r.error) return;
        await ctrl.run({ cmd: 'fillPlaceholder', id: placeholder });
        // One step: the object and its place.
        if (since !== undefined) await ctrl.run({ cmd: 'mergeHistory', since });
      };
      return work().catch(fail);
    },
    [ctrl, fail],
  );

  /** The slides or shapes another program or window copied go onto the internal clipboard; `true`: they
   * are there. */
  const takeDrawing = useCallback(
    async (sys: ClipboardContent) => {
      if (sys.slides) {
        const r = await ctrl.query({ cmd: 'takeSlides', slides: toBase64(sys.slides) });
        if (r && !r.error) {
          ctrl.rememberShapesCopy(null);
          setShapesCopy(null);
          ctrl.newClipMark('\0');
          return true;
        }
      }
      if (!sys.drawing) return false;
      const r = await ctrl.query({ cmd: 'takeDrawing', drawing: toBase64(sys.drawing) });
      if (!r || r.error) return false;
      const png = sys.image && toBase64(sys.image);
      const copied = { text: r.clipboard?.text ?? '', png };
      ctrl.rememberShapesCopy(copied);
      setShapesCopy(copied);
      // The copy made here before is no longer what the engine holds; no text is this one.
      ctrl.newClipMark('\0');
      return true;
    },
    [ctrl],
  );

  const pasteFrom = useCallback(
    async (read: ClipboardContent | null) => {
      const sys = read;
      const external =
        sys &&
        (sys.slides || sys.drawing || sys.image || sys.text?.trim()) &&
        !isOwnCopy(ctrl, sys);
      if (!sys || !external || (await takeDrawing(sys))) {
        // The engine refuses (noClip) when its clipboard is empty.
        const r = await ctrl.run({ cmd: 'paste' });
        const copied = ctrl.shapesCopy;
        if (r && !r.error && r.clip === 'shapes' && copied) {
          setPasteUi((old) => ({
            n: (old?.n ?? 0) + 1,
            mode: 'theme',
            choices: slidePasteChoices(copied),
            result: r,
          }));
        }
        return;
      }
      const { image } = sys;
      if (image)
        await insertInto('picture', undefined, () => ctrl.insertPicture(image, 'clipboard.png'));
      else if (sys.text) await ctrl.run({ cmd: 'insertTextBox', text: fromEditorText(sys.text) });
    },
    [ctrl, insertInto, takeDrawing],
  );

  /** Redo the last shape paste in another mode: undo it, paste again (one undo step overall). */
  const switchPaste = useCallback(
    async (choice: SlidePasteChoice) => {
      const ui = pasteUi && pasteUi.result === edit ? pasteUi : null;
      const copy = shapesCopy;
      if (!ui || !copy || ui.mode === choice) return;
      const pasteAs = (c: SlidePasteChoice) =>
        c === 'picture' && copy.png
          ? ctrl.insertPicture(fromBase64(copy.png), 'clipboard.png')
          : c === 'text'
            ? ctrl.run({ cmd: 'insertTextBox', text: fromEditorText(copy.text) })
            : ctrl.run({ cmd: 'paste', keepSource: c === 'keep' });
      setPasteUi({ ...ui, mode: choice, switching: true });
      // Both queued at once: Ctrl+Z pressed meanwhile undoes the new paste, not what was there
      // before it.
      const undo = ctrl.run({ cmd: 'undo' });
      let r = await pasteAs(choice);
      if ((!r || r.error) && !(await undo)?.error) {
        r = await pasteAs(ui.mode);
        choice = ui.mode;
      }
      // The same button (`n`): its menu may have been opened again meanwhile.
      setPasteUi(r && !r.error ? { ...ui, mode: choice, result: r } : null);
    },
    [ctrl, pasteUi, edit, shapesCopy],
  );

  /** Paste special: the clipboard as shapes (destination theme / source formatting), a picture
   * or plain text. */
  const pasteSpecialAs = useCallback(
    async (c: PasteSpecialChoice, sys: ClipboardContent | null) => {
      const copy = ctrl.shapesCopy;
      if (c === 'theme' || c === 'keep') {
        if ((sys?.drawing || sys?.slides) && !isOwnCopy(ctrl, sys) && !(await takeDrawing(sys)))
          return;
        await ctrl.run({ cmd: 'paste', keepSource: c === 'keep' });
      } else if (c === 'picture') {
        const png = sys?.image ?? (copy?.png ? fromBase64(copy.png) : undefined);
        if (png)
          await insertInto('picture', undefined, () => ctrl.insertPicture(png, 'clipboard.png'));
      } else {
        const text = sys?.text?.trim() ? sys.text : (copy?.text ?? '');
        if (text.trim()) await ctrl.run({ cmd: 'insertTextBox', text: fromEditorText(text) });
      }
    },
    [ctrl, insertInto, takeDrawing],
  );

  /** Paste an item of the clipboard history: our latest shapes copy as shapes, else a
   * picture (copies without text) or a text box. */
  const pasteItem = useCallback(
    async (item: ClipItem) => {
      if (item.app === 'slide' && ctrl.isOwnClip(undefined, item.text)) {
        await ctrl.run({ cmd: 'paste' });
      } else if (item.png && !item.text.trim()) {
        const png = fromBase64(item.png);
        await insertInto('picture', undefined, () => ctrl.insertPicture(png, 'clipboard.png'));
      } else if (item.text.trim()) {
        await ctrl.run({ cmd: 'insertTextBox', text: fromEditorText(item.text) });
      }
    },
    [ctrl, insertInto],
  );

  // Ctrl+V outside text fields arrives as a paste event (no permission needed).
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      if (view !== 'normal' || !info) return;
      e.preventDefault();
      const d = e.clipboardData;
      const file = d
        ? Array.from(d.items ?? [])
            .find((i) => i.type === 'image/png' || i.type === 'image/jpeg')
            ?.getAsFile()
        : null;
      // Read now: the event's data is gone once the handler returns.
      const text = d?.getData('text/plain') || undefined;
      const html = d?.getData('text/html') || undefined;
      void (async () => {
        // A copy still in flight is newer than this event's content.
        const { clipboard } = platform;
        const sys = await ctrl.clipboardForPaste(async () => {
          // The desktop reads more than the event carries.
          const all = clipboard.direct ? await clipboard.read?.().catch(() => null) : null;
          if (all) return all;
          return {
            text,
            html,
            image: file ? new Uint8Array(await file.arrayBuffer()) : undefined,
          };
        });
        await pasteFrom(sys);
      })().catch(fail);
    };
    window.addEventListener('paste', onPaste);
    return () => window.removeEventListener('paste', onPaste);
  }, [view, info, pasteFrom, fail, ctrl, platform]);

  const baseName = useCallback(
    () => fileName.replace(/\.pptx$/i, '') || t('slideEditor.untitled'),
    [fileName, t],
  );

  const previewChart = useCallback(
    async (d: ChartDraft) => (await ctrl.query(chartPreviewCommand(d, t)))?.chartPreview ?? null,
    [ctrl, t],
  );
  const loadSmartArtPreviews = useCallback<SmartArtPreviewLoader>(
    async (colors, style, one) =>
      (await ctrl.query({ cmd: 'smartArtPreviews', colors, style, ...one }))?.smartartPreviews ??
      [],
    [ctrl],
  );
  const pickSmartArtPicture = useMemo(() => smartArtPicturePicker(platform.files), [platform]);
  /** Commit (or drop) the text of the node edited on the canvas: one undo step. */
  const endNodeEdit = useCallback(
    (text: string | null) => {
      const n = nodeEdit;
      setNodeEdit(null);
      if (n && text !== null && text.trim() && text.trim() !== n.text) {
        run({ cmd: 'setSmartArtNodeText', id: n.id, node: n.node, text });
      }
      slideRef.current?.focus();
    },
    [nodeEdit, run],
  );
  // Callbacks read the latest result from the controller: new engine results do not make
  // new callbacks (and a new command registry) on each keystroke (RESULTS.md step 4).
  const openSmartArt = useCallback(() => {
    // With the answer to the last change: the dialog must not start from the one before it.
    void ctrl.idle().then(() => {
      const s = ctrl.last?.smartart;
      if (s) setSmartArtDialog({ mode: 'edit', initial: s });
    });
  }, [ctrl]);
  const newDiagram = useCallback(
    (): SmartArtDraft => ({
      layout: 'process',
      colors: 'colorful',
      style: 'fill',
      items: [1, 2, 3].map((n) => ({
        text: t('slideEditor.smartart.sampleItem', { n }),
        level: 0,
      })),
    }),
    [t],
  );
  // SmartArt Design tab + text pane (CORE-SMART-004): each action is one `setSmartArt`.
  const smartId = edit?.smartart?.id ?? null;
  // Another diagram (or none): no current shape, no preview; the pane closes with the selection.
  const [smartFor, setSmartFor] = useState(smartId);
  if (smartFor !== smartId) {
    setSmartFor(smartId);
    setSmartNode(null);
    setSmartPreview(null);
    if (smartId === null) setSmartPane(false);
  }
  const smartFrame = edit?.smartart
    ? edit.selection.find((x) => x.id === edit.smartart?.id)?.rect
    : undefined;
  const latestPreview = useMemo(() => latestOnly(), []);
  const smartApi = useMemo<SmartArtToolsApi>(
    () => ({
      state: () => ctrl.last?.smartart ?? null,
      node: () => smartNode,
      setNode: setSmartNode,
      apply: (patch) => run({ cmd: 'setSmartArt', ...patch }),
      toShapes: () => run({ cmd: 'smartArtToShapes' }),
      toText: () => run({ cmd: 'smartArtToText' }),
      paneOpen: () => smartPane,
      togglePane: () => setSmartPane((v) => !v),
      loadPreviews: loadSmartArtPreviews,
      preview: (patch) => {
        const s = ctrl.last?.smartart;
        if (!patch || !s || !smartFrame) {
          latestPreview(Promise.resolve(null), setSmartPreview);
          return;
        }
        const layout = patch.layout ?? s.layout;
        latestPreview(
          ctrl
            .query({
              cmd: 'smartArtPreviews',
              layout,
              items: s.items,
              colors: patch.colors ?? s.colors,
              style: patch.style ?? s.style,
              rtl: s.rtl,
              width: smartFrame.w,
              height: smartFrame.h,
            })
            .then((r) => r?.smartartPreviews?.find((p) => p.layout === layout)?.svg ?? null),
          setSmartPreview,
        );
      },
    }),
    [smartNode, smartPane, run, ctrl, loadSmartArtPreviews, smartFrame, latestPreview],
  );
  // A click on a shape inside a diagram selects that shape, as in the office suites: it becomes
  // the current shape of Add Shape, Promote / Demote and the text pane, marked in the frame.
  const smartClicked = useCallback(
    (r: SlideEditResult, at: { x: number; y: number }) => {
      const s = r.smartart;
      if (!s || r.selection.length !== 1 || r.selection[0]?.id !== s.id) return;
      void ctrl
        .query({ cmd: 'smartArtNodeAt', id: s.id, x: at.x, y: at.y })
        .then((n) => setSmartNode(n?.smartartNode?.node ?? null));
    },
    [ctrl],
  );
  const [smartNodeAt, setSmartNodeBox] = useState<SlideSmartArtNode | null>(null);
  const smartNodeBox = smartId !== null && smartNode !== null ? smartNodeAt : null;
  const smartItems = edit?.smartart?.items;
  useEffect(() => {
    if (smartId === null || smartNode === null) return;
    let live = true;
    void ctrl.query({ cmd: 'smartArtNodeAt', id: smartId, node: smartNode }).then((r) => {
      if (live) setSmartNodeBox(r?.smartartNode ?? null);
    });
    return () => {
      live = false;
    };
  }, [ctrl, smartId, smartNode, smartItems]);
  const applySmartArt = useCallback(
    (d: SmartArtDraft) => {
      const at = smartArtDialog;
      setSmartArtDialog(null);
      if (at?.mode === 'insert')
        void insertInto('diagram', at.placeholder, (placeholder) => {
          // Laid out for the size it will have.
          const s = ctrl.last;
          const i =
            placeholder === undefined ? -1 : (s?.placeholderShapes ?? []).indexOf(placeholder);
          const b = s?.placeholders[i];
          const rect = b && { x: b.cx - b.w / 2, y: b.cy - b.h / 2, w: b.w, h: b.h };
          return ctrl.run({ cmd: 'insertSmartArt', ...d, ...(rect && { rect }) });
        });
      else run({ cmd: 'setSmartArt', ...d });
    },
    [smartArtDialog, run, ctrl, insertInto],
  );
  /** Insert › Picture, or the button of a placeholder. */
  const insertPictureFile = useCallback(
    async (placeholder?: number) => {
      const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.svg']);
      if (!f) return;
      await insertInto('picture', placeholder, () =>
        // An SVG keeps its vector original next to a PNG drawn from it (CORE-PIC-001).
        /\.svg$/i.test(f.name)
          ? ctrl.run({ cmd: 'pictureInsertSvg', data: pictureBase64(f.bytes), name: f.name })
          : ctrl.insertPicture(f.bytes, f.name),
      );
    },
    [ctrl, insertInto, platform],
  );
  const promptInsert = useCallback(
    (what: PromptInsert, placeholder: number, button: DOMRect) => {
      if (what === 'picture') insertPictureFile(placeholder).catch(fail);
      else if (what === 'chart')
        setChartDialog({ mode: 'insert', initial: newChartDraft(t), placeholder });
      else if (what === 'diagram')
        setSmartArtDialog({ mode: 'insert', initial: newDiagram(), placeholder });
      else if (what === 'icon') setIconsOpen({ placeholder });
      else if (what === 'video')
        platform.files
          .openFile(VIDEO_FILES)
          .then(
            (f) => f && insertInto('media', placeholder, () => ctrl.insertPicture(f.bytes, f.name)),
          )
          .catch(fail);
      else setTablePick({ x: button.left, y: button.bottom + 2, placeholder });
    },
    [fail, insertPictureFile, t, newDiagram, insertInto, ctrl, platform],
  );
  /** Picture of a shape's fill. */
  const pickPictureData = useCallback(async () => {
    const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif']);
    return f ? pictureBase64(f.bytes) : null;
  }, [platform]);
  const clipboardPicture = useCallback(async () => {
    const read = platform.clipboard.read?.bind(platform.clipboard);
    const c = read ? await read().catch(() => null) : null;
    if (!c?.image) setStatus(t('slideFormat.noClipboardPicture'));
    return c?.image ? pictureBase64(c.image) : null;
  }, [platform, setStatus, t]);
  // One element change of the selected chart = one `setChart` command (one undo step).
  /** Height and Width of the ribbon: the box of the selected object. */
  const resizeObject = useCallback(
    (w: number, h: number) =>
      void ctrl.run({ cmd: 'shapeFormat' }).then((r) => {
        const box = r?.shapeFormat?.box;
        if (box) run({ cmd: 'setShapeBox', box: { ...box, w, h } });
      }),
    [ctrl, run],
  );
  const loadChartSource = useCallback(
    async (range?: string, byRow?: boolean) =>
      (await ctrl.query({ cmd: 'chartSource', range, byRow }))?.chartSource ?? null,
    [ctrl],
  );
  const sendChartElements = useCallback(
    (patch: ChartElementsPatch) => run({ cmd: 'setChart', elements: patch }),
    [run],
  );
  const applyChart = useCallback(
    (d: ChartDraft) => {
      const mode = chartDialog?.mode;
      setChartDialog(null);
      // A chosen chart template brings its type and formatting.
      const tpl = d.template ? { template: d.template, texts: layoutTexts(t) } : {};
      if (mode === 'insert') {
        void insertInto(
          'chart',
          chartDialog?.placeholder,
          () =>
            ctrl.run({
              cmd: 'insertChart',
              ...kindFields(d),
              title: d.title,
              data: d.data,
              ...tpl,
            }),
          // Its data is edited once it is there.
        ).then(() => openChart());
      } else if (mode === 'type') {
        run({ cmd: 'setChart', ...kindFields(d), ...tpl });
      } else {
        // The data window: what it holds and its chart has not.
        void ctrl.idle();
      }
    },
    [chartDialog, ctrl, insertInto, openChart, run, t],
  );

  const exportVideo = useCallback(
    async (
      req: ShowExportRequest,
      onProgress: (done: number, total: number) => void,
      signal: AbortSignal,
    ) => {
      await ctrl.idle();
      const r = await exportShow(engine, platform.video, req, onProgress, signal, platform.media);
      await platform.files.saveFile(r.bytes, `${baseName()}.${r.ext}`, r.mime);
      setStatus(t(r.audioDropped ? 'slideEditor.videoNoAudio' : 'slideEditor.videoExported'));
    },
    [ctrl, engine, platform, baseName, t],
  );

  const deckNarrated = useCallback(
    async () =>
      !!(await ctrl.query({ cmd: 'recordingInfo' }))?.recording?.slides.some(
        (s) => s.narration !== null,
      ),
    [ctrl],
  );

  const exportPng = useCallback(
    async ({ scope, scale }: ExportPngOptions) => {
      setExporting(true);
      try {
        await ctrl.idle();
        const name = baseName();
        if (scope === 'current') {
          const n = Math.min(current, Math.max(0, count - 1));
          const png = await slidePng(engine, glyphs, images, n, scale);
          await platform.files.saveFile(png, `${name}-${n + 1}.png`, 'image/png');
        } else {
          const files: { name: string; data: Uint8Array }[] = [];
          for (let i = 0; i < count; i++) {
            files.push({
              name: `${name}-${i + 1}.png`,
              data: await slidePng(engine, glyphs, images, i, scale),
            });
          }
          await platform.files.saveFile(zipStore(files), `${name}-png.zip`, 'application/zip');
        }
        setExportOpen(false);
        setStatus(t('slideEditor.exported'));
      } catch (e) {
        fail(e);
      } finally {
        setExporting(false);
      }
    },
    [ctrl, baseName, current, count, engine, glyphs, images, platform, t, fail],
  );

  const exportDocs = useCallback(
    async (s: ExportDocsState) => {
      setExporting(true);
      try {
        if (!engine.exportSlides) throw new Error(t('slideExport.unsupported'));
        await ctrl.idle();
        const plan = exportPlan(s, baseName(), current, count);
        const bytes = await engine.exportSlides(plan.options);
        await platform.files.saveFile(bytes, plan.name, plan.mime);
        setExportDocsOpen(false);
        setStatus(t('slideExport.done'));
      } catch (e) {
        fail(e);
      } finally {
        setExporting(false);
      }
    },
    [ctrl, baseName, current, count, engine, platform, t, fail],
  );

  /** Actions of the picture tools tab (CORE-PIC-001), behind the `picture.*` commands. */
  const [pictureHub] = useState(() => new PictureActionsHub());
  /** Embedded / linked workbooks (CORE-EMBED-001), behind the `object.*` commands. */
  const [objectHub] = useState(() => new ObjectActionsHub());
  /** Actions of the clip Playback / Video format tabs (SLIDE-MEDIA-001), behind `media.*`. */
  const [mediaHub] = useState(() => new MediaActionsHub());
  // The deck keeps its type: presentation, template, slide show, with or without
  // macros (CORE-FMT-001).
  const deckVariant = info?.variant;
  // Recovery copies: this one goes once the deck is saved.
  const recovery = useRecovery(
    platform,
    t,
    { prefix: 'blueslide.autosave', ext: 'pptx' },
    {
      name: saveName(deckBase(fileName) || t('slideEditor.untitled'), deckVariant, 'pptx'),
      changed: () => count > 0 && (ctrl.last?.modified ?? false),
      version: () => ctrl.last,
      bytes: () => engine.savePptx(),
      mayLeave: () => leaving.current(),
      // As the deck it was, a template included.
      open: async (file) => {
        await load(file.bytes, file.name, undefined, true);
        return true;
      },
      fail,
    },
  );
  const { recovered, saved: dropCopy } = recovery;
  const saveDeck = useCallback(
    async (variant?: string | null) => {
      // The first save of a new deck where the organization saves in ODF: the type first,
      // ODF selected, with what the format keeps.
      const odf = organizationOdf(platform.policy, 'slide');
      if (variant === undefined && odf && saveTarget.untitled) {
        setSaveAsPreferred(odf);
        setSaveAsType(true);
        return;
      }
      const notify = (reason: 'changed' | 'failed') => setStatus(t(replaceMessage(reason)));
      // Written: the name chosen in the file dialog, and where it is.
      const written = async (saved: SavedFile, state: number) => {
        setFileName(saved.name);
        setNewDeck(false);
        platform.window.setTitle(`${saved.name} — ${t('app.slide')}`);
        await engine.markSaved(state);
        platform.window.leave?.saved();
        await ctrl.run({ cmd: 'state' });
        await dropCopy();
        setStatus(t(savedMessage(saved, 'slideEditor.saved'), { name: saved.path }));
      };
      typed.send();
      await ctrl.idle();
      const state = await engine.beginSave();
      // OpenDocument presentation: a copy written by the ODF writer; Save keeps that type.
      if (variant === 'odp' || (variant === undefined && saveTarget.odp)) {
        const r = await ctrl.run({ cmd: 'exportFile', format: 'odp' });
        if (!r?.file) throw new Error(r?.error ?? 'odp');
        const name = withExtension(deckBase(fileName) || t('slideEditor.untitled'), 'odp');
        const saved = await saveTarget.file.save(
          platform.files,
          fromBase64(r.file),
          name,
          mimeFor(name),
          { as: variant === 'odp', notify },
        );
        if (saved) {
          Object.assign(saveTarget, { untitled: false, odp: true });
          await written(saved, state);
        }
        return;
      }
      const name = saveName(
        deckBase(fileName) || t('slideEditor.untitled'),
        variant ?? deckVariant,
        'pptx',
      );
      const saved = await saveTarget.file.save(
        platform.files,
        await engine.savePptx(),
        name,
        mimeFor(name) || PPTX_MIME,
        { as: variant !== undefined, notify },
      );
      if (saved) {
        Object.assign(saveTarget, { untitled: false, odp: false });
        await written(saved, state);
      }
    },
    [ctrl, fileName, deckVariant, t, platform, engine, saveTarget, typed, dropCopy],
  );
  const {
    mayLeave,
    close: closeDeck,
    asking,
    dialog: leaveDialog,
  } = useLeave(platform, t, {
    name: newDeck ? deckBase(fileName) : fileName,
    changed: () => count > 0 && (ctrl.last?.modified ?? false),
    typing: () => typed.pending,
    idle: () => {
      typed.send();
      return ctrl.idle();
    },
    save: () => saveDeck().catch(fail),
    discard: recovery.drop,
    keep: async () => {
      typed.send();
      await ctrl.idle();
      await recovery.keep();
    },
  });
  const unsaved = modified || asking || recovered;
  useEffect(() => {
    leaving.current = mayLeave;
  });
  /** Save as the type picked in the "Save as" dialog. */
  const saveAsTypeChosen = useCallback(
    async (ext: string) => {
      try {
        if (ext === 'odp') {
          await saveDeck('odp');
          return;
        }
        const r = await ctrl.run({ cmd: 'saveFormat', ext });
        if (!r || r.error) return;
        setInfo(r.info);
        setFileName(r.info.name);
        await saveDeck(ext);
      } catch (e) {
        fail(e);
      }
    },
    [ctrl, saveDeck, fail],
  );

  /** Draw tab tools (CORE-INK-001), behind `draw.*`. */
  const [drawHub] = useState(() => new DrawActionsHub());
  const [shortcutsShown, setShortcutsShown] = useState(false);
  const [findMode, setFindMode] = useState<'find' | 'replace' | null>(null);
  const keyMemory = useMemo(() => new KeyMemory(), []);
  // View › Window (CORE-UI-007): the other windows, side by side, New Window.
  const windowTools = useWindowTools({
    platform,
    app: 'slide',
    title: fileName,
    scroller: () => thumbsEl.current,
    getFile: async () => {
      if (count === 0) return null;
      await ctrl.idle();
      return {
        bytes: await engine.savePptx(),
        name: `${(fileName || 'slides').replace(/\.[^.]+$/, '')}.pptx`,
      };
    },
    notify: setStatus,
    t,
  });
  const {
    newWindow: windowNew,
    arrangeAll: windowArrange,
    cascade: windowCascade,
    sideBySide: windowSideBySide,
    toggleSynchronous: windowToggleSync,
    resetPosition: windowReset,
    synchronous: windowSync,
  } = windowTools;
  const windowPaired = !!windowTools.paired;
  const statusBar = useStatusBarPrefs(platform.shell, 'slide');

  // ---- Everyday behaviour, pass 2 (docs/parity/office-behaviour-slide.md).
  // Insert › Shapes / Text box: drawing on the slide (a click or a drag places the object).
  const [drawing, setDrawing] = useState<
    { kind: 'shape'; preset: string } | { kind: 'text' } | null
  >(null);
  // A line or an outline drawn point by point.
  const [lineTool, setLineTool] = useState<LineTool | null>(null);
  // Format painter: loaded (one use) or kept (double-click), until Esc.
  const [painter, setPainter] = useState<{ sticky: boolean; at: number } | null>(null);
  const [fontDialog, setFontDialog] = useState<FontChoice | null>(null);
  const [paragraphOpen, setParagraphOpen] = useState(false);
  const [bulletsDialog, setBulletsDialog] = useState<'bullet' | 'number' | null>(null);
  // Paste special: its choices and what the clipboard held when it opened.
  const [pasteSpecial, setPasteSpecial] = useState<{
    choices: PasteSpecialChoice[];
    clip: ClipboardContent | null;
  } | null>(null);
  const [hfDialog, setHfDialog] = useState<SlideHfSpec | null>(null);
  // View › Ruler / Gridlines / Guides (off by default, as in the reference); kept per browser.
  // The guides are in the file (viewTools).
  const [ownAids, setAids] = useState<{ ruler: boolean; grid: boolean }>(() => {
    try {
      const v = JSON.parse(localStorage.getItem('bo.slide.viewAids') ?? '{}') as Record<
        string,
        unknown
      >;
      return { ruler: v.ruler === true, grid: v.grid === true };
    } catch {
      return { ruler: false, grid: false };
    }
  });
  // View › Color / Grayscale / Black and White: how slides are drawn, for this session.
  const [colorMode, setColorMode] = useState<ColorMode>('color');
  const runView = useCallback((cmd: SlideCommand) => ctrl.run(cmd), [ctrl]);
  const viewTools = useViewTools(edit?.viewProps, runView);
  const aids = useMemo(
    () => ({ ...ownAids, guides: viewTools.showGuides }),
    [ownAids, viewTools.showGuides],
  );
  const toggleAid = useCallback((k: 'ruler' | 'grid') => {
    setAids((a) => {
      const n = { ...a, [k]: !a[k] };
      try {
        localStorage.setItem('bo.slide.viewAids', JSON.stringify(n));
      } catch {
        // Storage unavailable: the choice lasts for this session.
      }
      return n;
    });
  }, []);
  // Several slides selected in the slide panel (Shift / Ctrl+click); empty: the current one.
  // The selection is dropped when the number of slides changes.
  const [slideSelOf, setSlideSelOf] = useState<{ count: number; sel: number[] }>({
    count: 0,
    sel: [],
  });
  const slideSel = useMemo(
    () => (slideSelOf.count === count ? slideSelOf.sel : []),
    [slideSelOf, count],
  );
  const setSlideSel = useCallback(
    (sel: number[], n?: number) => setSlideSelOf({ count: n ?? count, sel }),
    [count],
  );
  const slideAnchor = useRef(0);
  // The show: S stops / restarts the automatic advance, Ctrl+H hides the pointer.
  const [autoPaused, setAutoPaused] = useState(false);
  const [pointerHidden, setPointerHidden] = useState(false);
  const pauseShow = useCallback(() => {
    const paused = !autoPausedRef.current;
    autoPausedRef.current = paused;
    setAutoPaused(paused);
    if (paused) {
      if (autoTimer.current) clearTimeout(autoTimer.current);
    } else {
      const s = showCache.peek(pos.slide);
      if (s) onShowIdle(s, 0);
    }
  }, [showCache, pos.slide, onShowIdle]);
  // The place in the playing order seen before this one ("Last Viewed").
  const [viewed, setViewed] = useState<{ run: number; at: number; last: number | null }>({
    run: 0,
    at: 0,
    last: null,
  });
  const showAt = pos.at ?? 0;
  if (viewed.run !== startedAt) setViewed({ run: startedAt, at: showAt, last: null });
  else if (viewed.at !== showAt) setViewed({ run: startedAt, at: showAt, last: viewed.at });
  /** The slides the slide commands act on: the selected ones, else the current one. */
  const selectedSlides = useCallback(
    () => (slideSel.length > 1 ? [...slideSel].sort((a, b) => a - b) : [current]),
    [slideSel, current],
  );
  /** Run `cmds` as one undo step. */
  const runAsOne = useCallback(
    async (cmds: SlideCommand[]) => {
      const since = (await ctrl.run({ cmd: 'historyLen' }))?.history;
      for (const c of cmds) {
        const r = await ctrl.run(c);
        if (!r || r.error) break;
      }
      if (cmds.length > 1 && since !== undefined) await ctrl.run({ cmd: 'mergeHistory', since });
    },
    [ctrl],
  );
  // Delete the selected slides (highest first, so the indices stay right): one undo step.
  const deleteSlides = useCallback(async () => {
    const sel = selectedSlides();
    setSlideSel([]);
    await runAsOne(
      [...sel].reverse().map((index): SlideCommand => ({ cmd: 'deleteSlide', index })),
    );
  }, [selectedSlides, setSlideSel, runAsOne]);
  // Copies of the selected slides go after the last of them, in order: one undo step.
  const duplicateSlides = useCallback(async () => {
    const sel = selectedSlides();
    if (sel.length === 1) {
      await ctrl.run({ cmd: 'duplicateSlide', index: sel[0] });
      return;
    }
    const last = sel[sel.length - 1]!;
    const cmds: SlideCommand[] = [];
    sel.forEach((x, k) => {
      cmds.push({ cmd: 'duplicateSlide', index: x });
      cmds.push({ cmd: 'moveSlide', from: x + 1, to: last + 1 + k });
    });
    await runAsOne(cmds);
    setSlideSel(
      sel.map((_, k) => last + 1 + k),
      count + sel.length,
    );
  }, [selectedSlides, ctrl, runAsOne, setSlideSel, count]);
  // The selected slides as a block before slide `to` (drag in the slide panel, Ctrl+↑ / ↓).
  const moveSlides = useCallback(
    async (to: number) => {
      const sel = selectedSlides();
      const cmds: SlideCommand[] = [];
      const order = Array.from({ length: count }, (_, i) => i);
      let at = to;
      for (const x of sel) {
        const from = order.indexOf(x);
        const dest = Math.min(at > from ? at - 1 : at, count - 1);
        if (from !== dest) {
          order.splice(from, 1);
          order.splice(dest, 0, x);
          cmds.push({ cmd: 'moveSlide', from, to: dest });
        }
        at = dest + 1;
      }
      if (cmds.length) await runAsOne(cmds);
      const placedAt = sel.map((x) => order.indexOf(x));
      setSlideSel(placedAt.length > 1 ? placedAt : []);
      const last = placedAt[placedAt.length - 1];
      if (last !== undefined) setCurrent(last);
    },
    [selectedSlides, count, runAsOne, setSlideSel],
  );
  // Format painter: a click loads it for one use, a double-click keeps it, a click while it is
  // loaded puts it away.
  const togglePainter = useCallback(async () => {
    const now = Date.now();
    if (painter && !painter.sticky && now - painter.at < 450) {
      // The second press of a double-click: kept for several uses.
      setPainter({ sticky: true, at: now });
      setStatus(t('slideFeel.painter.locked'));
      return;
    }
    if (painter) {
      setPainter(null);
      return;
    }
    // Loaded at once (a second press of a double-click sees it), taken from the selection.
    setPainter({ sticky: false, at: now });
    const r = await ctrl.run({ cmd: 'copyFormat' });
    if (!r || r.error) setPainter(null);
    else setStatus(t('slideFeel.painter.on'));
  }, [painter, ctrl, t]);

  const registry = useMemo(() => {
    const reg = new CommandRegistry<SlideEditorState>();
    // The organization's policy (BlueAdmin) turns BlueScript / signing commands off.
    reg.setBlocked((id) => policyBlocksCommand(platform.policy, id));
    // The latest engine result, read when a command runs or the ribbon asks: the registry is
    // not rebuilt for each result (it was, on every keystroke; docs/perf/RESULTS.md step 4).
    const cur = () => ctrl.last;
    const showSetup = () => cur()?.presenting?.setup ?? DEFAULT_SHOW_SETUP;
    const guard = async (f: () => Promise<unknown>) => {
      try {
        await f();
      } catch (e) {
        fail(e);
      }
    };
    const base = () => deckBase(fileName) || t('slideEditor.untitled');
    const deck = (s: SlideEditorState) => s.hasDeck;
    const sel = (s: SlideEditorState) => s.hasSelection;
    const text = (s: SlideEditorState) => s.hasText;
    const simple = (
      id: string,
      cmd: SlideCommand,
      isEnabled: (s: SlideEditorState) => boolean,
      shortcut?: string,
    ) => reg.register({ id, shortcut, isEnabled, run: () => run(cmd) });

    // A new presentation: one title slide with empty placeholders.
    reg.register({
      id: 'file.new',
      shortcut: 'Ctrl+N',
      run: () =>
        guard(async () => {
          if (!(await mayLeave())) return;
          await ctrl.idle();
          await engine.init();
          const made = await engine.slideCommand({ cmd: 'newDeck', lang: uiLang });
          if (!made.file) throw new Error(made.error ?? 'newDeck');
          await load(fromBase64(made.file), `${t('slideEditor.untitled')}.pptx`);
          saveTarget.untitled = true;
          setNewDeck(true);
        }),
    });
    reg.register({
      id: 'file.open',
      shortcut: 'Ctrl+O',
      run: () =>
        guard(async () => {
          const f = await platform.files.openFile([
            ...openExtensions('slide'),
            '.ppt',
            '.odp',
            // Flat OPC (CORE-FMT-003).
            ...webOpenExtensions('slide'),
          ]);
          if (f && (await mayLeave())) await load(f.bytes, f.name, undefined, false, f.path);
        }),
    });
    if (platform.window.closeDocument) {
      reg.register({
        id: 'file.close',
        ...(platform.kind === 'desktop' ? { shortcut: 'Ctrl+W' } : {}),
        isEnabled: deck,
        run: () => guard(closeDeck),
      });
    }
    reg.register({
      id: 'file.save',
      shortcut: 'Ctrl+S',
      isEnabled: deck,
      run: () => guard(() => saveDeck()),
    });
    reg.register({
      id: 'file.editTemplate',
      isEnabled: () => !!templateFile,
      run: () =>
        guard(async () => {
          if (templateFile && (await mayLeave()))
            await load(templateFile.bytes, templateFile.name, undefined, true, templateFile.path);
        }),
    });
    reg.register({
      id: 'file.saveAs',
      shortcut: 'Ctrl+Shift+S',
      isEnabled: deck,
      run: () => setSaveAsType(true),
    });
    // A show: the file opens straight into the slide show.
    reg.register({
      id: 'file.saveAsShow',
      isEnabled: deck,
      run: () => saveAsTypeChosen('ppsx'),
    });

    // Theme files (CORE-FMT-001): the deck's theme as a .thmx (apply one: design.themeFile).
    reg.register({
      id: 'design.saveThemeFile',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          const r = await ctrl.run({ cmd: 'saveThemeFile' });
          const b64 = r?.design?.themeFile;
          if (!b64) {
            setStatus(t('fileVariants.noTheme'));
            return;
          }
          const name = `${base()}.thmx`;
          const saved = await platform.files.saveFile(fromBase64(b64), name, THEME_MIME);
          if (saved) {
            // The gallery offers it under "Custom" from now on.
            const look = r.design?.deckThemes?.find((x) => x.name === r.design?.theme);
            if (look) {
              const { colors, fonts, background, decor } = look;
              keepTheme({ name: base(), file: b64, look: { colors, fonts, background, decor } });
            }
            setStatus(t('fileVariants.themeSaved', { name }));
          }
        }),
    });
    // The presentation as Flat OPC, one XML file (CORE-FMT-003).
    for (const f of webFormats('slide')) {
      reg.register({
        id: WEB_FORMAT_COMMANDS[f.id],
        isEnabled: deck,
        run: () =>
          guard(async () => {
            const r = await ctrl.run({ cmd: 'exportFile', format: 'xml' });
            if (!r?.file) {
              setStatus(t('webFormats.failed'));
              return;
            }
            const name = `${base()}.${f.ext}`;
            const saved = await platform.files.saveFile(fromBase64(r.file), name, f.mime);
            if (saved) setStatus(t('webFormats.saved', { name: saved }));
          }),
      });
    }
    reg.register({
      id: 'file.savePassword',
      isEnabled: deck,
      run: () => setSavePassword(true),
    });
    reg.register({
      id: 'file.protect',
      isEnabled: deck,
      run: async () => {
        await runProtect({ cmd: 'security' });
        setProtectUi('panel');
      },
    });
    const printAll = async () => {
      await ctrl.idle();
      await platform.print.printPdf(await engine.exportPdf(), base());
      notePrinted({
        save: async (props) =>
          (await ctrl.run({ cmd: 'setDocProperties', props }))?.docProperties ?? null,
      });
    };
    reg.register({
      id: 'file.exportPdf',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          await ctrl.idle();
          await platform.files.saveFile(
            await engine.exportPdf(),
            `${base()}.pdf`,
            'application/pdf',
          );
        }),
    });
    reg.register({
      id: 'file.print',
      shortcut: 'Ctrl+P',
      isEnabled: deck,
      // The print panel (slides / notes / outline / handouts, pages per sheet, preview).
      run: () =>
        engine.printPdf && engine.printPreview
          ? ctrl.settled(() => {
              setPrintOpen(true);
              setBackstage(true);
            })
          : guard(printAll),
    });
    reg.register({
      id: 'file.printNow',
      isEnabled: deck,
      run: () => guard(printAll),
    });
    reg.register({ id: 'file.exportPng', isEnabled: deck, run: () => setExportOpen(true) });
    reg.register({
      id: 'file.exportVideo',
      isEnabled: (s) => deck(s) && !!engine.videoBegin,
      run: () => setVideoOpen(true),
    });
    reg.register({ id: 'file.exportDocs', isEnabled: deck, run: () => setExportDocsOpen(true) });
    reg.register({
      id: 'file.exportPdfOptions',
      isEnabled: (s) => deck(s) && !!engine.exportSlides,
      run: () => setPdfOptionsOpen(true),
    });
    for (const v of ['normal', 'sorter', 'reading', 'outline', 'notesPage'] as const) {
      reg.register({
        id: `view.${v}`,
        isChecked: () => view === v,
        run: (s) => {
          if (v === 'reading') {
            void ctrl.idle();
            // Reading view plays the slides like the show, in the window.
            showCache.clear();
            setPlay((x) => ({
              ...x,
              run: newRun(Array.from({ length: count }, (_, i) => i)),
              pos: { at: s.current, slide: s.current, click: 0, enter: 'transition', from: null },
            }));
          } else if (view === 'reading') {
            const n = Math.min(pos.slide, Math.max(0, count - 1));
            setCurrent(n);
            run({ cmd: 'goTo', slide: n });
          }
          setView(v);
        },
      });
    }
    reg.register({
      id: 'view.animationPane',
      isEnabled: deck,
      isChecked: () => paneOpen,
      run: () => setPaneOpen((o) => !o),
    });
    reg.register({
      id: 'view.selectionPane',
      shortcut: 'Alt+F10',
      isEnabled: deck,
      isChecked: () => selectionOpen,
      run: () => setSelectionOpen((o) => !o),
    });
    reg.register({
      id: 'design.ideas',
      isEnabled: deck,
      isChecked: () => designOpen,
      run: () => setDesignOpen((o) => !o),
    });

    // Transitions (§19.3.1.50) and animations (§19.5).
    for (const k of TRANSITIONS) {
      reg.register({
        id: `transition.${k}`,
        isEnabled: deck,
        isChecked: (s) => (s.transition ?? 'none') === k,
        run: async () => {
          const r = await runResult({ cmd: 'setTransition', transition: { kind: k } });
          if (r && !r.error && k !== 'none' && autoPlay) playOnStage(r.slide, 'transition');
        },
      });
    }
    reg.register({
      id: 'transition.applyAll',
      isEnabled: (s) => s.hasDeck && (s.transition ?? 'none') !== 'none',
      run: () => {
        const tr = cur()?.transition;
        if (!tr) return;
        run({
          cmd: 'setTransition',
          all: true,
          transition: {
            kind: tr.known ? (tr.kind as SlideTransitionKind) : 'keep',
            dir: tr.dir ?? undefined,
            durMs: tr.durMs,
            advanceOnClick: tr.advanceOnClick,
            advanceAfterMs: tr.advanceAfterMs ?? 0,
          },
        });
      },
    });
    reg.register({
      id: 'transition.onClick',
      isEnabled: deck,
      run: () =>
        run({
          cmd: 'setTransition',
          transition: {
            kind: 'keep',
            advanceOnClick: !(cur()?.transition?.advanceOnClick ?? true),
          },
        }),
    });
    // The gallery gives the selection this effect (in place of the one it has); Add animation
    // adds one more.
    /** AutoPreview: the click with the newest effect of the selection. */
    const playPicked = () => {
      const r = cur();
      const ids = new Set((r?.selection ?? []).map((x) => x.id));
      const a = (r?.animations ?? []).filter((x) => ids.has(x.shapeId)).pop();
      if (r && a && autoPlay) playOnStage(r.slide, a.click || 'effects');
    };
    for (const { cls, effects } of ANIMATION_CLASSES) {
      const kind = cls === 'entr' ? 'in' : cls === 'exit' ? 'out' : 'emph';
      for (const effect of effects) {
        const add: SlideCommand = {
          cmd: 'addAnimation',
          effect,
          ...(cls === 'exit' ? { class: 'exit' } : {}),
        };
        reg.register({
          id: `anim.add.${kind}.${effect}`,
          isEnabled: sel,
          run: async () => {
            await runResult(add);
            playPicked();
          },
        });
        reg.register({
          id: `anim.${kind}.${effect}`,
          isEnabled: sel,
          isChecked: () => {
            const a = currentAnimation(cur());
            return a?.class === cls && a.effect === effect;
          },
          run: async () => {
            const a = currentAnimation(cur());
            if (!a) await runResult(add);
            else if (a.class === cls)
              await runResult({ cmd: 'setAnimation', index: a.index, effect });
            else await runAsOne([{ cmd: 'removeAnimation', index: a.index }, add]);
            playPicked();
          },
        });
      }
    }
    // None: the selected shapes lose every effect.
    reg.register({
      id: 'anim.none',
      isEnabled: sel,
      isChecked: () => (cur()?.selection.length ?? 0) > 0 && !currentAnimation(cur()),
      run: async () => {
        const ids = new Set((cur()?.selection ?? []).map((x) => x.id));
        const own = (cur()?.animations ?? []).filter((a) => ids.has(a.shapeId));
        await runAsOne(
          own
            .map((a) => a.index)
            .sort((a, b) => b - a)
            .map((index): SlideCommand => ({ cmd: 'removeAnimation', index })),
        );
      },
    });
    for (const [id, by] of [
      ['anim.moveEarlier', -1],
      ['anim.moveLater', 1],
    ] as const) {
      const target = () => {
        const r = cur();
        const a = currentAnimation(r);
        const to = (a?.index ?? -1) + by;
        return a && to >= 0 && to < (r?.animations?.length ?? 0) ? { from: a.index, to } : null;
      };
      reg.register({
        id,
        isEnabled: () => target() !== null,
        run: () => {
          const m = target();
          if (m) run({ cmd: 'moveAnimation', ...m });
        },
      });
    }
    // Animation painter: the next shape picked gets the effects of the selected one.
    reg.register({
      id: 'anim.painter',
      isEnabled: () => !!currentAnimation(cur()),
      run: () => {
        setPaneOpen(true);
        setPainterToken((n) => n + 1);
      },
    });
    // Alt+Shift+C / V: the effects of the selected shape, given to others on any slide.
    reg.register({
      id: 'anim.copy',
      shortcut: 'Alt+Shift+C',
      isEnabled: () => {
        const r = cur();
        const id = r?.selection.length === 1 ? r.selection[0]?.id : undefined;
        return id !== undefined && !!r?.animations?.some((a) => a.shapeId === id);
      },
      run: () => {
        const r = cur();
        const from = r?.selection[0]?.id;
        if (r && from !== undefined) keyMemory.takeEffects(from, r.slide);
      },
    });
    reg.register({
      id: 'anim.paste',
      shortcut: 'Alt+Shift+V',
      isEnabled: (s) => s.hasSelection && keyMemory.effects !== null,
      run: () => {
        if (keyMemory.effects) run({ cmd: 'copyAnimations', ...keyMemory.effects });
      },
    });
    reg.register({
      id: 'anim.drawPath',
      isEnabled: sel,
      isChecked: () => pathDraw,
      run: () => {
        setPathEdit(null);
        setPathDraw((d) => !d);
      },
    });
    reg.register({
      id: 'anim.preview',
      isEnabled: () => (cur()?.animations?.length ?? 0) > 0,
      run: () => playOnStage(cur()?.slide ?? 0, 'effects'),
    });
    reg.register({
      id: 'transition.preview',
      isEnabled: (s) =>
        s.hasDeck && ((s.transition ?? 'none') !== 'none' || (cur()?.animations?.length ?? 0) > 0),
      run: () => playOnStage(cur()?.slide ?? 0, 'slide'),
    });
    reg.register({
      id: 'anim.autoPreview',
      isEnabled: deck,
      isChecked: () => autoPlay,
      run: () => {
        setAutoPreview(!autoPlay);
        setAutoPlay(!autoPlay);
      },
    });
    // The slides go to the chosen monitor (or another one than this) with the presenter view
    // here; with one monitor, a browsed show or a kiosk the show plays in this window.
    const playOnMonitor = (from: number) => {
      const speaker = (cur()?.presenting?.setup ?? DEFAULT_SHOW_SETUP).showType === 'speaker';
      if (!speaker || !wantsMonitor(platform, monitor)) return startShow(from, false);
      return guard(async () => {
        const target = await audienceTarget(platform, monitor).catch(() => null);
        if (!target) return startShow(from, false);
        await ctrl.idle();
        await audience.start(from, target);
        startShow(from, monitor.presenter);
      });
    };
    reg.register({
      id: 'show.fromStart',
      shortcut: 'F5',
      isEnabled: deck,
      run: () => playOnMonitor(0),
    });
    reg.register({
      id: 'show.fromCurrent',
      shortcut: 'Shift+F5',
      isEnabled: deck,
      run: (s) => playOnMonitor(s.current),
    });
    reg.register({
      id: 'show.usePresenter',
      isEnabled: deck,
      isChecked: () => monitor.presenter,
      run: () => setMonitor({ presenter: !monitor.presenter }),
    });
    reg.register({
      id: 'show.presenter',
      shortcut: 'Alt+F5',
      isEnabled: deck,
      run: (s) => startShow(s.current, true),
    });
    reg.register({
      id: 'show.audience',
      isEnabled: (s) => s.hasDeck && !!platform.channel,
      run: (s) =>
        guard(async () => {
          await ctrl.idle();
          await audience.start(s.current, displayTarget);
          startShow(s.current, true);
        }),
    });
    // Phone remote, online presentation, live subtitles (SLIDE-REMOTE-001).
    reg.register({
      id: 'show.remote',
      isEnabled: deck,
      // The dialog asks for a pairing code when it opens.
      run: () => setRemoteOpen(true),
    });
    reg.register({ id: 'show.online', isEnabled: deck, run: () => setOnlineOpen(true) });
    reg.register({
      id: 'show.captions',
      isEnabled: deck,
      isChecked: () => captionsEnabled && captionsAvailable === true,
      run: () => {
        if (captionsAvailable === false) setCaptionsOpen(true);
        else setCaptionSettings((c) => ({ ...c, enabled: !c.enabled }));
      },
    });
    reg.register({
      id: 'show.captionSettings',
      isEnabled: deck,
      run: () => setCaptionsOpen(true),
    });

    // Hyperlinks and actions (SLIDE-ACTION-001).
    reg.register({
      id: 'insert.link',
      shortcut: 'Ctrl+K',
      isEnabled: sel,
      run: () => guard(() => openActionDialog('link')),
    });
    reg.register({
      id: 'insert.action',
      isEnabled: sel,
      run: () => guard(() => openActionDialog('action')),
    });
    reg.register({
      id: 'insert.actionButtons',
      isEnabled: deck,
      run: () => setActionButtonsOpen(true),
    });
    reg.register({
      id: 'link.open',
      isEnabled: sel,
      run: () => guard(openSelectedLink),
    });
    reg.register({
      id: 'link.remove',
      isEnabled: sel,
      run: () =>
        run({
          cmd: 'actionSet',
          on: 'click',
          spec: { target: { kind: 'none' }, sound: { kind: 'keep' } },
        }),
    });

    // Slide Show tab (SLIDE-SHOW-001).
    reg.register({ id: 'show.customShows', isEnabled: deck, run: () => setCustomOpen(true) });
    reg.register({ id: 'show.linkCustom', isEnabled: sel, run: () => setCustomOpen(true) });
    reg.register({ id: 'show.setup', isEnabled: deck, run: () => setSetupOpen(true) });
    reg.register({
      id: 'show.rehearse',
      isEnabled: deck,
      run: () => startShow(0, false, { rehearse: true }),
    });
    reg.register({
      id: 'show.useTimings',
      isEnabled: deck,
      isChecked: () => showSetup().useTimings,
      run: () =>
        run({
          cmd: 'setShowSetup',
          setup: { ...showSetup(), useTimings: !showSetup().useTimings },
        }),
    });
    reg.register({
      id: 'show.mediaControls',
      isEnabled: deck,
      isChecked: () => showSetup().mediaControls !== false,
      run: () => {
        const setup = showSetup();
        run({
          cmd: 'setShowSetup',
          setup: { ...setup, mediaControls: setup.mediaControls === false },
        });
      },
    });
    // Review › Ink: left out of the slides and the show, or removed.
    const inked = () => !!cur()?.hasInk;
    reg.register({
      id: 'review.hideInk',
      isEnabled: inked,
      isChecked: () => !!cur()?.hideInk,
      run: () => run({ cmd: 'hideInk', hidden: !cur()?.hideInk }),
    });
    simple('review.deleteInk', { cmd: 'deleteInk' }, inked);
    simple('review.deleteAllInk', { cmd: 'deleteInk', all: true }, inked);
    reg.register({
      id: 'review.language',
      isEnabled: (s) => s.hasSelection || s.hasText,
      run: () => setLanguageOpen(true),
    });
    // Recording the show (SLIDE-REC-001).
    reg.register({
      id: 'show.recordFromCurrent',
      isEnabled: deck,
      run: (s) => setRecordAsk({ from: s.current }),
    });
    reg.register({
      id: 'show.recordFromStart',
      isEnabled: deck,
      run: () => setRecordAsk({ from: 0 }),
    });
    reg.register({
      id: 'show.recordSlide',
      isEnabled: deck,
      run: (s) => setRecordAsk({ from: s.current, only: true }),
    });
    const clearRec = (scope: 'current' | 'all', what: 'recording' | 'timings') => () =>
      run({ cmd: 'clearRecording', scope, what });
    reg.register({
      id: 'show.clearTimingCurrent',
      isEnabled: deck,
      run: clearRec('current', 'timings'),
    });
    reg.register({ id: 'show.clearTimingAll', isEnabled: deck, run: clearRec('all', 'timings') });
    reg.register({
      id: 'show.clearRecordingCurrent',
      isEnabled: deck,
      run: clearRec('current', 'recording'),
    });
    reg.register({
      id: 'show.clearRecordingAll',
      isEnabled: deck,
      run: clearRec('all', 'recording'),
    });
    reg.register({
      id: 'show.playNarration',
      isEnabled: deck,
      isChecked: () => showSetup().narration,
      run: () =>
        run({
          cmd: 'setShowSetup',
          setup: { ...showSetup(), narration: !showSetup().narration },
        }),
    });

    // History and selection.
    simple('edit.undo', { cmd: 'undo' }, (s) => s.canUndo, 'Ctrl+Z');
    simple('edit.redo', { cmd: 'redo' }, (s) => s.canRedo, 'Ctrl+Y');
    reg.register({
      id: 'slide.selectAll',
      isEnabled: deck,
      run: () => setSlideSel(Array.from({ length: count }, (_, i) => i)),
    });
    simple('edit.selectAll', { cmd: 'selectAll' }, deck, 'Ctrl+A');
    // Find (Ctrl+F) and Replace (Ctrl+H) in the texts of the deck.
    reg.register({
      id: 'edit.find',
      shortcut: 'Ctrl+F',
      isEnabled: deck,
      run: () => setFindMode('find'),
    });
    // Shift+F4: the last search goes on, without its dialog.
    reg.register({
      id: 'edit.findNext',
      shortcut: 'Shift+F4',
      isEnabled: deck,
      run: (s) =>
        guard(async () => {
          const last = keyMemory.find;
          if (!last) return setFindMode('find');
          const { query, opts } = last;
          const run = (c: SlideCommand) => ctrl.run(c);
          const hit = await findNext(run, s.count ?? 0, s.current, last.hit, query, opts);
          keyMemory.searched({ query, opts, hit });
          setStatus(
            hit
              ? t('slideEditor.find.found', { slide: hit.slide + 1 })
              : t('slideEditor.find.notFound'),
          );
        }),
    });
    reg.register({
      id: 'edit.replace',
      shortcut: 'Ctrl+H',
      isEnabled: deck,
      run: () => setFindMode('replace'),
    });
    simple('edit.duplicate', { cmd: 'duplicate' }, sel, 'Ctrl+D');
    reg.register({
      id: 'edit.delete',
      shortcut: 'Delete',
      isEnabled: deck,
      run: (s) => {
        const inThumbs = !!document.activeElement?.closest('[data-slide-thumbs]');
        if (inThumbs || !s.hasSelection) {
          if (inThumbs) void deleteSlides();
        } else run({ cmd: 'delete' });
      },
    });

    // Clipboard: in the slide panel it copies slides, elsewhere shapes.
    const inThumbs = () => !!document.activeElement?.closest('[data-slide-thumbs]');
    const copyCmd = (cut: boolean) => (s: SlideEditorState) =>
      guard(async () => {
        if (inThumbs() || (panelUsed && !s.hasSelection)) {
          await ctrl.copy(
            { cmd: cut ? 'cutSlides' : 'copySlides', indices: selectedSlides() },
            toSystem,
          );
        } else if (s.hasSelection) {
          await ctrl.copy({ cmd: cut ? 'cut' : 'copy' }, toSystem);
        }
      });
    reg.register({ id: 'edit.copy', shortcut: 'Ctrl+C', isEnabled: deck, run: copyCmd(false) });
    // F4: the last formatting / insertion again (CORE-UI-004).
    reg.register({
      id: 'edit.repeat',
      shortcut: 'F4',
      isEnabled: deck,
      run: () => guard(() => ctrl.repeat()),
    });
    // The Help tab.
    reg.register({ id: 'help.search', shortcut: 'F1', run: () => setSearchOpen(true) });
    reg.register({
      id: 'help.training',
      isEnabled: deck,
      isChecked: () => trainingOpen,
      run: () => setTrainingOpen((o) => !o),
    });
    const updates = platform.updates;
    if (updates)
      reg.register({
        id: 'file.checkUpdates',
        run: () =>
          guard(async () => {
            setStatus(t('updates.checking'));
            const n = updateNotice(await updates.check());
            setStatus(t(n.key, n.params));
          }),
      });
    reg.register({ id: 'options.shortcuts', run: () => setShortcutsShown(true) });
    reg.register({
      id: 'view.toggleLanguage',
      run: async () => {
        const next: Language = i18n.language === 'vi-VN' ? 'en-US' : 'vi-VN';
        await i18n.changeLanguage(next);
        onLanguageChange?.(next);
      },
    });
    reg.register({ id: 'edit.cut', shortcut: 'Ctrl+X', isEnabled: deck, run: copyCmd(true) });
    reg.register({
      id: 'edit.paste',
      shortcut: 'Ctrl+V',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          const sys = await ctrl.clipboardForPaste(() =>
            Promise.resolve()
              .then(() => platform.clipboard.read?.())
              .catch(() => undefined),
          );
          await pasteFrom(sys);
        }),
    });
    // Ctrl+Alt+V: the forms the clipboard can be pasted as.
    reg.register({
      id: 'edit.pasteSpecial',
      shortcut: 'Ctrl+Alt+V',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          const sys = await ctrl.clipboardForPaste(() =>
            Promise.resolve()
              .then(() => platform.clipboard.read?.())
              .catch(() => undefined),
          );
          setPasteSpecial({ choices: pasteWays(ctrl, sys), clip: sys });
        }),
    });
    // Date & time and Slide number are fields of the same dialog.
    for (const id of ['insert.headerFooter', 'insert.dateTime', 'insert.slideNumber']) {
      reg.register({
        id,
        isEnabled: deck,
        run: () =>
          guard(async () => {
            const r = await ctrl.query({ cmd: 'headerFooterInfo' });
            setHfDialog(r?.headerFooter ?? { slideNumber: false, notOnTitle: false });
          }),
      });
    }
    for (const [id, k, key] of [
      ['view.ruler', 'ruler', undefined],
      ['view.gridlines', 'grid', 'Shift+F9'],
      ['view.guides', 'guides', 'Alt+F9'],
    ] as const) {
      reg.register({
        id,
        shortcut: key,
        isEnabled: deck,
        isChecked: () => aids[k],
        run: async () =>
          k === 'guides' ? viewTools.setShowGuides(!viewTools.showGuides) : toggleAid(k),
      });
    }
    reg.register({
      id: 'slide.copy',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          await ctrl.copy({ cmd: 'copySlides', indices: selectedSlides() }, toSystem);
        }),
    });
    reg.register({
      id: 'slide.cut',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          await ctrl.copy({ cmd: 'cutSlides', indices: selectedSlides() }, toSystem);
        }),
    });
    // The slides of another program or window are newer than those copied here.
    for (const [id, keepSource] of [
      ['slide.paste', undefined],
      ['slide.pasteKeep', true],
    ] as const) {
      reg.register({
        id,
        isEnabled: (s) => s.hasDeck && (s.clip === 'slides' || !!platform.clipboard.direct),
        run: () =>
          guard(async () => {
            const sys = platform.clipboard.direct
              ? await ctrl.clipboardForPaste(async () =>
                  platform.clipboard.read?.().catch(() => undefined),
                )
              : null;
            if (sys?.slides && !isOwnCopy(ctrl, sys)) await takeDrawing(sys);
            if (ctrl.last?.clip === 'slides' || sys?.slides) {
              await ctrl.run({ cmd: 'paste', keepSource });
            }
          }),
      });
    }

    // Slides.
    simple('slide.new', { cmd: 'addSlide' }, deck, 'Ctrl+M');
    reg.register({
      id: 'slide.duplicate',
      shortcut: 'Ctrl+Shift+D',
      isEnabled: deck,
      run: () => guard(duplicateSlides),
    });
    // SLIDE-ALBUM-001: photo album (also without a deck: it can start a new one),
    // slides from an outline file, reuse slides of another presentation.
    reg.register({ id: 'insert.photoAlbum', run: async () => openAlbum() });
    reg.register({ id: 'slide.fromOutline', isEnabled: deck, run: () => guard(pickOutline) });
    reg.register({
      id: 'slide.reuse',
      isEnabled: deck,
      isChecked: () => reusePaneOpen,
      run: async () => toggleReuse(),
    });
    reg.register({
      id: 'slide.delete',
      isEnabled: deck,
      run: () => guard(deleteSlides),
    });
    // Hide slide: the slide stays in the deck and is left out of the show (a toggle).
    reg.register({
      id: 'slide.hide',
      isEnabled: deck,
      isChecked: (s) => (cur()?.presenting?.hidden ?? []).includes(s.current),
      run: () => run({ cmd: 'hideSlides', slides: selectedSlides() }),
    });
    // WCAG 2.5.7: reorder slides without dragging their thumbnails (also Ctrl+Shift+↑ / ↓).
    reg.register({
      id: 'slide.moveUp',
      shortcut: 'Ctrl+ArrowUp',
      isEnabled: (s) => s.hasDeck && s.current > 0,
      run: (s) => run({ cmd: 'moveSlide', from: s.current, to: s.current - 1 }),
    });
    reg.register({
      id: 'slide.moveDown',
      shortcut: 'Ctrl+ArrowDown',
      isEnabled: (s) => s.hasDeck && s.current + 1 < (s.count ?? 0),
      run: (s) => run({ cmd: 'moveSlide', from: s.current, to: s.current + 1 }),
    });

    // Text formatting.
    simple('format.bold', { cmd: 'formatText', format: { kind: 'bold' } }, text, 'Ctrl+B');
    simple('format.italic', { cmd: 'formatText', format: { kind: 'italic' } }, text, 'Ctrl+I');
    simple(
      'format.underline',
      { cmd: 'formatText', format: { kind: 'underline' } },
      text,
      'Ctrl+U',
    );
    // Grow / shrink go to the next / previous size of the font size list; a text of
    // several sizes changes by 2 points each.
    for (const [id, up, key] of [
      ['format.grow', true, 'Ctrl+Shift+>'],
      ['format.shrink', false, 'Ctrl+Shift+<'],
    ] as const) {
      reg.register({
        id,
        shortcut: key,
        isEnabled: text,
        run: () => {
          const size = cur()?.format.size;
          run({
            cmd: 'formatText',
            format:
              typeof size === 'number'
                ? { kind: 'size', points: steppedSize(size, up) }
                : { kind: 'sizeBy', points: up ? 2 : -2 },
          });
        },
      });
    }
    reg.register({ id: 'format.color', isEnabled: text, run: () => pickColor('font') });
    // Ctrl+= subscript, Ctrl+Shift+= superscript: toggles (§21.1.2.3.9 rPr@baseline).
    for (const [id, value, key] of [
      ['format.superscript', SUPERSCRIPT, 'Ctrl+Shift+='],
      ['format.subscript', SUBSCRIPT, 'Ctrl+='],
    ] as const) {
      reg.register({
        id,
        shortcut: key,
        isEnabled: text,
        isChecked: () => {
          const b = cur()?.format.baseline ?? 0;
          return value > 0 ? b > 0 : b < 0;
        },
        run: () => {
          const b = cur()?.format.baseline ?? 0;
          const on = value > 0 ? b > 0 : b < 0;
          run({ cmd: 'formatText', format: { kind: 'baseline', value: on ? 0 : value } });
        },
      });
    }
    // Ctrl+Space: the character formatting goes back to what the placeholder gives.
    simple(
      'format.clearChar',
      { cmd: 'formatText', format: { kind: 'clearChar' } },
      text,
      'Ctrl+Space',
    );
    // Shift+F3: lower case → UPPER CASE → Each Word Capitalised (the selected text, the word at
    // the caret, or all the text of the selected shape).
    const changeCase = (to: (text: string) => string) =>
      guard(async () => {
        const r = cur();
        const te = r?.textEdit;
        if (te) {
          let [a, z] = [Math.min(te.start, te.end), Math.max(te.start, te.end)];
          if (a === z) [a, z] = wordRange(te.text, a);
          if (a === z) return;
          const next = te.text.slice(0, a) + to(te.text.slice(a, z)) + te.text.slice(z);
          await ctrl.run({ cmd: 'setText', id: te.id, text: next, sel: [a, z], cell: te.cell });
          return;
        }
        const one = r?.selection.length === 1 ? r.selection[0] : undefined;
        if (one?.text) await ctrl.run({ cmd: 'setText', id: one.id, text: to(one.text) });
      });
    reg.register({
      id: 'format.changeCase',
      shortcut: 'Shift+F3',
      isEnabled: text,
      run: () => changeCase((x) => nextCase(x, uiLang)),
    });
    for (const mode of CASE_MODES) {
      reg.register({
        id: `format.case.${mode}`,
        isEnabled: text,
        run: () => changeCase((x) => convertCase(x, mode, uiLang)),
      });
    }
    reg.register({
      id: 'format.fontDialog',
      shortcut: 'Ctrl+T',
      isEnabled: text,
      run: async () => setFontDialog(fontChoiceOf(cur()?.format)),
    });
    reg.register({
      id: 'format.paragraphDialog',
      isEnabled: text,
      run: () => setParagraphOpen(true),
    });
    const one = (s: SlideEditorState) => s.hasSelection && !s.multi;
    reg.register({
      id: 'format.altText',
      isEnabled: one,
      run: async () => {
        const f = (await ctrl.run({ cmd: 'shapeFormat' }))?.shapeFormat;
        if (f) setAltText(f);
      },
    });
    const turns = (s: SlideEditorState) => s.hasSelection && !s.isChart;
    simple('arrange.rotate.right', { cmd: 'turnShapes', degrees: 90 }, turns);
    simple('arrange.rotate.left', { cmd: 'turnShapes', degrees: -90 }, turns);
    simple('arrange.flip.vertical', { cmd: 'flipShapes', horizontal: false }, turns);
    simple('arrange.flip.horizontal', { cmd: 'flipShapes', horizontal: true }, turns);
    reg.register({
      id: 'format.shapePane',
      // Open, it can be closed whatever is selected.
      isEnabled: (s) => s.hasSelection || formatOpen,
      isChecked: () => formatOpen,
      run: () => setFormatOpen((o) => !o),
    });
    // The launchers of Shape Styles and WordArt Styles: the pane at the shape or at its text.
    for (const [id, part] of [
      ['format.objectPane', 'shape'],
      ['format.textPane', 'text'],
      ['format.shapeEffects', 'effects'],
      ['format.textEffects', 'textEffects'],
      ['format.sizePane', 'size'],
      ['format.textBoxPane', 'textBox'],
    ] as const)
      reg.register({
        id,
        isEnabled: (s) => s.hasSelection,
        run: () => {
          setFormatPart((f) => ({ part, n: f.n + 1 }));
          setFormatOpen(true);
        },
      });
    // The pane shows the background while no object is selected.
    reg.register({
      id: 'design.formatBackground',
      isEnabled: (s) => s.hasDeck && !s.pageMaster,
      run: () => {
        run({ cmd: 'select', ids: [] });
        setFormatOpen(true);
      },
    });
    reg.register({
      id: 'edit.replaceFonts',
      isEnabled: deck,
      run: () => setReplaceFonts(true),
    });
    // Format painter (Home › Clipboard): a click loads it once, a double-click keeps it.
    reg.register({
      id: 'format.painter',
      isEnabled: sel,
      isChecked: () => !!painter,
      run: () => guard(togglePainter),
    });
    // Ctrl+Shift+C / Ctrl+Shift+V: copy / paste the formatting without the painter.
    reg.register({
      id: 'format.copyFormat',
      shortcut: 'Ctrl+Shift+C',
      isEnabled: sel,
      run: () => run({ cmd: 'copyFormat' }),
    });
    reg.register({
      id: 'format.pasteFormat',
      shortcut: 'Ctrl+Shift+V',
      isEnabled: sel,
      run: () => run({ cmd: 'pasteFormat' }),
    });
    for (const [id, align, key] of [
      ['format.alignLeft', 'left', 'Ctrl+L'],
      ['format.alignCenter', 'center', 'Ctrl+E'],
      ['format.alignRight', 'right', 'Ctrl+R'],
      ['format.justify', 'justify', 'Ctrl+J'],
    ] as const) {
      simple(id, { cmd: 'formatText', format: { kind: 'align', align } }, text, key);
    }
    simple('format.bullets', { cmd: 'formatText', format: { kind: 'bullets' } }, text);
    simple('format.numbering', { cmd: 'formatText', format: { kind: 'numbering' } }, text);
    for (const [id, tab] of [
      ['format.bulletsDialog', 'bullet'],
      ['format.numberingDialog', 'number'],
    ] as const)
      reg.register({ id, isEnabled: text, run: () => setBulletsDialog(tab) });
    simple(
      'format.strike',
      { cmd: 'formatText', format: { kind: 'strike' } },
      text,
      'Ctrl+Shift+X',
    );
    reg.register({ id: 'format.highlight', isEnabled: text, run: () => pickColor('highlight') });
    simple(
      'format.noHighlight',
      { cmd: 'formatText', format: { kind: 'highlight', hex: null } },
      text,
    );
    simple('format.indent', { cmd: 'formatText', format: { kind: 'level', delta: 1 } }, text);
    simple('format.outdent', { cmd: 'formatText', format: { kind: 'level', delta: -1 } }, text);
    for (const v of LINE_SPACINGS) {
      simple(
        `format.lineSpacing.${v}`,
        { cmd: 'formatText', format: { kind: 'lineSpacing', value: v } },
        text,
      );
    }
    for (const typeface of FONTS) {
      simple(
        `format.font.${typeface}`,
        { cmd: 'formatText', format: { kind: 'font', typeface } },
        text,
      );
    }
    simple('format.shadow', { cmd: 'formatText', format: { kind: 'shadow' } }, text);
    for (const [k, points] of CHAR_SPACINGS) {
      simple(
        `format.charSpacing.${k}`,
        { cmd: 'formatText', format: { kind: 'spacing', points } },
        text,
      );
    }
    for (const columns of TEXT_COLUMNS) {
      simple(
        `format.columns.${columns}`,
        { cmd: 'formatText', format: { kind: 'body', columns } },
        text,
      );
    }
    for (const vert of TEXT_DIRECTIONS) {
      simple(
        `format.direction.${vert}`,
        { cmd: 'formatText', format: { kind: 'body', vert } },
        text,
      );
    }
    for (const anchor of TEXT_ANCHORS) {
      simple(
        `format.anchor.${anchor}`,
        { cmd: 'formatText', format: { kind: 'body', anchor } },
        text,
      );
    }
    reg.register({ id: 'format.fill', isEnabled: sel, run: () => pickColor('fill') });
    simple('format.noFill', { cmd: 'setFill', color: null }, sel);
    simple('format.noLine', { cmd: 'setLine', color: null }, sel);
    reg.register({ id: 'format.line', isEnabled: sel, run: () => pickColor('line') });

    // Insert.
    // A new text box or shape is selected with the keyboard on the slide: typing goes
    // straight into it.
    // Like the reference: the button arms the pointer, a click on the slide puts the object
    // at its default size, a drag at the dragged size (Enter: the default size in the middle).
    const armed: [string, NonNullable<typeof drawing>][] = [
      ['insert.textBox', { kind: 'text' }],
      ['insert.rect', { kind: 'shape', preset: 'rect' }],
      ['insert.ellipse', { kind: 'shape', preset: 'ellipse' }],
      ['insert.arrow', { kind: 'shape', preset: 'rightArrow' }],
      ['insert.triangle', { kind: 'shape', preset: 'triangle' }],
    ];
    for (const [id, mode] of armed) {
      reg.register({
        id,
        isEnabled: deck,
        isChecked: () => !!drawing && JSON.stringify(drawing) === JSON.stringify(mode),
        run: async () => {
          rememberShape(id);
          setPainter(null);
          setLineTool(null);
          setDrawing(mode);
          setStatus(t(mode.kind === 'text' ? 'slideFeel.draw.text' : 'slideFeel.draw.shape'));
          focusStage();
        },
      });
    }
    reg.register({ id: 'insert.symbol', isEnabled: deck, run: async () => setSymbolsOpen(true) });
    reg.register({ id: 'insert.icon', isEnabled: deck, run: async () => setIconsOpen({}) });
    reg.register({
      id: 'equation.dialog',
      isEnabled: deck,
      run: async () => {
        const own = await selectedEquations(ctrl);
        const q = own ?? (await ctrl.query({ cmd: 'equation' }))?.equation;
        if (q) setEquationBox(own ?? { ...q, id: null, items: [] });
      },
    });
    registerEquationCommands(reg, (cmd) => ctrl.run(cmd), {
      latex: setMathLatex,
      inText: () => !!ctrl.last?.math?.text,
      after: focusMath,
    });
    reg.register({
      id: 'equation.edit',
      isEnabled: (s) => deck(s) && !!s.isEquation,
      run: async () => setEquationBox(await selectedEquations(ctrl)),
    });
    reg.register({
      id: 'review.checkDocument',
      isEnabled: deck,
      run: async () => setCheckOpen('inspector'),
    });
    reg.register({
      id: 'review.autoCorrect',
      isEnabled: deck,
      run: async () => setAutoCorrectOpen(true),
    });
    reg.register({
      id: 'review.spellingDialog',
      shortcut: 'F7',
      isEnabled: deck,
      run: async () => setSpellDialog(true),
    });
    reg.register({
      id: 'review.spelling',
      isEnabled: deck,
      isChecked: () => asYouType,
      run: async () => toggleSpelling(),
    });
    registerDictationCommands(reg, {
      enabled: deck,
      current: () => dictationLink.current(),
    });
    registerReadAloudCommands(reg, {
      enabled: deck,
      begin: async () => {
        const req = await slideReadRequest({
          run: (c) => ctrl.run(c),
          edit: cur(),
          withNotes: readNotes,
          fallbackLang: uiLang || 'vi-VN',
        });
        await readAloudLink.aloud()?.start(req);
      },
      current: () => readAloudLink.aloud(),
    });
    registerAiCommands(reg, {
      enabled: deck,
      features: SLIDE_AI_COMMANDS,
      isOff: () => aiLink.off,
      begin: (_s, feature) =>
        aiLink.open({
          features: slideAiFeatures({
            t: (key, options) => t(key, options ?? {}),
            run: (c) => ctrl.run(c),
          }),
          feature,
        }),
    });
    // Thesaurus (CORE-THES-001): the word at the caret of the edited text; a replacement is one
    // `setText` of the shape's text.
    reg.register({
      id: 'review.thesaurus',
      shortcut: 'Shift+F7',
      isEnabled: deck,
      run: () => {
        const exec = (c: SlideCommand) => ctrl.run(c);
        const editing = !!cur()?.textEdit;
        thesaurusLink.open({
          target: {
            word: slideWordAtCaret(cur())?.word ?? '',
            ...(editing
              ? {
                  replace: (text: string, word: string) => slideReplaceWord(exec, word, text),
                  insert: (text: string) => spliceEdited(exec, cur(), text, true),
                }
              : {}),
          },
        });
      },
    });
    registerTranslateCommands(reg, {
      enabled: deck,
      actions: { deck: 'review.translateDeck', shapes: 'review.translateShapes' },
      begin: async (_s, action) => {
        const exec = (c: SlideCommand) => ctrl.run(c);
        const provider = platform.translation;
        const editing = !!cur()?.textEdit;
        const shapes = cur()?.selection ?? [];
        const single = !editing && shapes.length === 1 ? shapes[0] : undefined;
        // Where the text is: the user may be on another slide once it is translated.
        const slide = cur()?.slide ?? 0;
        const textId = cur()?.textEdit?.id;
        const splice = (tr: string, replace: boolean) =>
          cur()?.slide === slide && cur()?.textEdit?.id === textId
            ? spliceEdited(exec, cur(), tr, replace)
            : Promise.resolve(setStatus(t('translate.done.moved')));
        const shapesAction: TranslateAction = {
          id: 'shapes',
          label: t('translate.actions.shapes'),
          run: async ({ from, to, signal, onProgress }) => {
            if (!provider) return;
            let left = 0;
            const n = await translateSelectedShapes(
              exec,
              shapes,
              provider,
              from,
              to,
              { signal, onProgress },
              { slide, onLeft: (count) => (left = count) },
            );
            if (left) return t('translate.done.left', { count: n, left });
            return n ? t('translate.done.shapes', { count: n }) : t('translate.done.nothing');
          },
        };
        const deckAction: TranslateAction = {
          id: 'deck',
          label: t('translate.actions.deck'),
          run: async ({ from, to, signal, onProgress }) => {
            if (!provider) return;
            await ctrl.idle();
            const texts = await readDeckTexts(
              exec,
              count,
              cur()?.slide ?? 0,
              shapes.map((s) => s.id),
            );
            // The copy is made of what was read: edits made while translating stay out of it.
            const bytes = await engine.savePptx();
            const { deck: done, count: n } = await translateDeckTexts(texts, provider, from, to, {
              signal,
              onProgress,
            });
            if (!n) return t('translate.done.nothing');
            // The copy opens in this window: the changes of the open deck are asked about first.
            if (!(await mayLeave())) return;
            const name = translatedName(fileName || 'presentation.pptx', to, 'pptx');
            await load(bytes, name);
            await applyDeckTexts(exec, done);
            return t('translate.done.deck', { name, count: n });
          },
        };
        translateLink.open({
          source: {
            text: editing ? editedSelection(cur()) : (single?.text ?? '').replace(/\v/g, '\n'),
            ...(editing
              ? {
                  replace: (tr: string) => splice(tr, true),
                  insert: (tr: string) => splice(tr, false),
                }
              : single
                ? {
                    replace: async (tr: string) => {
                      const item = { id: single.id, was: single.text ?? '', text: tr };
                      if (!(await writeShapeTexts(exec, slide, [item])))
                        setStatus(t('translate.done.moved'));
                    },
                  }
                : {}),
          },
          actions: shapes.length && !editing ? [shapesAction, deckAction] : [deckAction],
          autoRun: action,
        });
      },
    });
    reg.register({
      id: 'review.readAloudNotes',
      isEnabled: deck,
      isChecked: () => readNotes,
      run: async () => {
        const on = !readNotes;
        setReadNotes(on);
        try {
          localStorage.setItem('bo.readAloud.slideNotes', on ? '1' : '0');
        } catch {
          // Storage unavailable: the choice lasts for this session.
        }
      },
    });
    reg.register({
      id: 'review.comments',
      isEnabled: deck,
      isChecked: () => commentsOpen,
      run: async () => setCommentsOpen((o) => !o),
    });
    // Ctrl+Alt+M: the comments pane, ready for a new comment.
    reg.register({
      id: 'review.newComment',
      shortcut: 'Ctrl+Alt+M',
      isEnabled: deck,
      run: async () => setCommentsOpen(true),
    });
    // Status bar and View › Window (CORE-UI-007).
    reg.register({
      id: 'view.notes',
      isEnabled: deck,
      isChecked: () => notesShown,
      run: async () => setNotesShown((o) => !o),
    });
    for (const mode of COLOR_MODES)
      reg.register({
        id: `view.${mode}`,
        isEnabled: deck,
        isChecked: () => colorMode === mode,
        run: () => setColorMode(mode),
      });
    reg.register({
      id: 'view.fitWindow',
      shortcut: 'Ctrl+Alt+O',
      isEnabled: deck,
      isChecked: () => stageZoom === null,
      run: async () => setStageZoom(null),
    });
    reg.register({ id: 'window.new', run: () => windowNew() });
    reg.register({ id: 'window.arrangeAll', run: () => windowArrange() });
    reg.register({
      id: 'window.sideBySide',
      isChecked: () => windowPaired,
      run: async () => windowSideBySide(),
    });
    reg.register({
      id: 'window.syncScroll',
      isEnabled: () => windowPaired,
      isChecked: () => windowPaired && windowSync,
      run: async () => windowToggleSync(),
    });
    reg.register({
      id: 'window.resetPosition',
      isEnabled: () => windowPaired,
      run: async () => windowReset(),
    });
    reg.register({
      id: 'review.versions',
      isEnabled: deck,
      isChecked: () => versionsOpen,
      run: async () => setVersionsOpen((o) => !o),
    });
    reg.register({
      id: 'script.editor',
      isEnabled: deck,
      isChecked: () => scriptOpen,
      run: async () => setScriptOpen((o) => !o),
    });
    // Macro VBA → BlueScript draft (CORE-SCRIPT-003): VBA is only read, never run.
    reg.register({
      id: 'script.convertVba',
      isEnabled: deck,
      run: async () => {
        setScriptOpen(true);
        setVbaRequest((n) => n + 1);
      },
    });
    // Macro source of the open file, read-only (CORE-VBA-002); VBA is never run.
    reg.register({ id: 'script.viewMacros', isEnabled: deck, run: async () => showMacros() });
    // Macro recorder (CORE-SCRIPT-002): Stop opens the recorded script in the pane.
    reg.register({
      id: 'script.record',
      isEnabled: deck,
      isChecked: () => recorder.recording,
      run: async () => {
        if (!recorder.recording) {
          await recorder.start();
          return;
        }
        await recorder.stop();
        setScriptOpen(true);
      },
    });
    // Insert › Table: the size grid under the button.
    reg.register({
      id: 'insert.table',
      isEnabled: deck,
      run: async () => {
        const b = document.querySelector('[data-command="insert.table"]')?.getBoundingClientRect();
        setTablePick(b ? { x: b.left, y: b.bottom + 2 } : { x: 120, y: 120 });
      },
    });
    simple('insert.connector', { cmd: 'insertConnector' }, (s) => s.multi);
    simple(
      'insert.elbowConnector',
      { cmd: 'insertConnector', preset: 'bentConnector3' },
      (s) => s.multi,
    );
    reg.register({
      id: 'insert.picture',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          await insertPictureFile();
        }),
    });
    // A window or screen picked in the system's own picker, whole or a part of it.
    const capture = platform.shell.captureScreen;
    if (capture) {
      reg.register({
        id: 'insert.screenshot',
        isEnabled: deck,
        run: () =>
          guard(async () => {
            const png = await capture();
            if (png)
              await insertInto('picture', undefined, () =>
                ctrl.insertPicture(png, 'Screenshot.png'),
              );
          }),
      });
      reg.register({
        id: 'insert.screenClipping',
        isEnabled: deck,
        run: () => guard(async () => setScreenClip(await capture())),
      });
    }
    reg.register({
      id: 'insert.model3d',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          const f = await platform.files.openFile(MODEL3D_FILES);
          if (f) await insertInto('model', undefined, () => ctrl.insertPicture(f.bytes, f.name));
        }),
    });
    const record = platform.shell.recordScreen;
    if (record)
      reg.register({
        id: 'insert.screenRecording',
        isEnabled: (s) => s.hasDeck && !screenRec,
        isChecked: () => !!screenRec,
        run: () =>
          guard(async () => {
            const rec = await record();
            if (!rec) return;
            setScreenRec(rec);
            try {
              const clip = await rec.done;
              const ext = clip?.mime === 'video/mp4' ? 'mp4' : 'webm';
              if (clip)
                await insertInto('media', undefined, () =>
                  ctrl.insertPicture(clip.bytes, `Screen recording.${ext}`),
                );
            } finally {
              setScreenRec(null);
            }
          }),
      });
    for (const [id, files] of [
      ['insert.video', VIDEO_FILES],
      ['insert.audio', AUDIO_FILES],
    ] as const)
      reg.register({
        id,
        isEnabled: deck,
        run: () =>
          guard(async () => {
            const f = await platform.files.openFile(files);
            if (f) await insertInto('media', undefined, () => ctrl.insertPicture(f.bytes, f.name));
          }),
      });
    if (platform.media?.available().microphone)
      reg.register({
        id: 'insert.recordAudio',
        isEnabled: deck,
        run: () => setRecordSound(true),
      });
    reg.register({
      id: 'insert.media',
      isEnabled: deck,
      run: () =>
        guard(async () => {
          const f = await platform.files.openFile(MEDIA_FILES);
          if (f) await insertInto('media', undefined, () => ctrl.insertPicture(f.bytes, f.name));
        }),
    });
    reg.register({
      id: 'insert.chart',
      isEnabled: deck,
      run: () => setChartDialog({ mode: 'insert', initial: newChartDraft(t) }),
    });
    const chart = (s: SlideEditorState) => !!s.isChart;
    reg.register({ id: 'chart.edit', isEnabled: chart, run: () => openChart() });
    reg.register({ id: 'chart.changeType', isEnabled: chart, run: () => openChart('type') });
    reg.register({ id: 'chart.font', isEnabled: chart, run: () => setChartFontOpen(true) });
    reg.register({ id: 'chart.saveTemplate', isEnabled: chart, run: () => setSaveTemplate(true) });
    // These two work on the cells of the open data window.
    const cells = (s: SlideEditorState) => chart(s) && !!s.chartData;
    reg.register({
      id: 'chart.switchRowColumn',
      isEnabled: cells,
      run: () => {
        void chartWindows.onCells((c) => chartSwitch(ctrl, () => transposed(c.data))).catch(fail);
      },
    });
    reg.register({ id: 'chart.selectData', isEnabled: chart, run: () => setSelectData(true) });
    reg.register({
      id: 'chart.refreshData',
      isEnabled: cells,
      run: () => void chartWindows.onCells(() => ctrl.run({ cmd: 'setChartSource' })).catch(fail),
    });
    // Add chart element choices and the Format chart pane (CORE-CHART-005).
    registerChartElementCommands<SlideEditorState>(
      (c) => reg.register({ ...c, isEnabled: (s) => chart(s) && c.isEnabled(s) }),
      {
        t,
        info: (s) => s.chartElements,
        apply: (patch) => run({ cmd: 'setChart', elements: patch }),
        openPane: () => setChartFormatOpen((v) => !v),
      },
    );
    reg.register({
      id: 'insert.smartart',
      isEnabled: deck,
      run: () => setSmartArtDialog({ mode: 'insert', initial: newDiagram() }),
    });
    const smart = (s: SlideEditorState) => !!s.isSmartArt;
    reg.register({ id: 'smartart.edit', isEnabled: smart, run: openSmartArt });
    registerSmartArtTools(reg, () => smartApi, smart);
    for (const k of ['column', 'bar', 'line', 'area', 'pie'] as SlideChartKind[]) {
      simple(`chart.type.${k}`, { cmd: 'setChart', kind: k }, chart);
    }

    // Table (while cells are selected).
    const tbl = (s: SlideEditorState) => !!s.hasTable;
    simple('table.insertRowAbove', { cmd: 'tableInsertRow', below: false }, tbl);
    simple('table.insertRowBelow', { cmd: 'tableInsertRow', below: true }, tbl);
    simple('table.insertColLeft', { cmd: 'tableInsertCol', right: false }, tbl);
    simple('table.insertColRight', { cmd: 'tableInsertCol', right: true }, tbl);
    simple('table.deleteRows', { cmd: 'tableDeleteRows' }, tbl);
    simple('table.deleteCols', { cmd: 'tableDeleteCols' }, tbl);

    // Arrange.
    simple('arrange.front', { cmd: 'zOrder', to: 'front' }, sel, 'Ctrl+Shift+]');
    simple('arrange.back', { cmd: 'zOrder', to: 'back' }, sel, 'Ctrl+Shift+[');
    simple('arrange.forward', { cmd: 'zOrder', to: 'forward' }, sel, 'Ctrl+]');
    simple('arrange.backward', { cmd: 'zOrder', to: 'backward' }, sel, 'Ctrl+[');
    simple('arrange.group', { cmd: 'group' }, (s) => s.multi, 'Ctrl+G');
    simple('arrange.ungroup', { cmd: 'ungroup' }, (s) => s.isGroup, 'Ctrl+Shift+G');
    for (const to of ['left', 'center', 'right', 'top', 'middle', 'bottom'] as const) {
      reg.register({
        id: `arrange.align.${to}`,
        isEnabled: sel,
        run: (s) => run({ cmd: s.alignToSlide ? 'alignOnSlide' : 'align', to }),
      });
    }
    for (const [id, axis] of [
      ['arrange.distributeH', 'horizontal'],
      ['arrange.distributeV', 'vertical'],
    ] as const)
      reg.register({
        id,
        isEnabled: sel,
        run: (s) => run({ cmd: s.alignToSlide ? 'distributeOnSlide' : 'distribute', axis }),
      });
    reg.register({
      id: 'arrange.toSlide',
      isEnabled: sel,
      isChecked: (s) => !!s.alignToSlide || !s.multi,
      run: () => setAlignToSlide(true),
    });
    reg.register({
      id: 'arrange.toObjects',
      isEnabled: (s) => s.multi,
      isChecked: (s) => !s.alignToSlide && s.multi,
      run: () => setAlignToSlide(false),
    });
    simple('arrange.regroup', { cmd: 'regroup' }, (s) => !!s.canRegroup, 'Ctrl+Shift+J');
    simple('shape.reroute', { cmd: 'rerouteConnectors' }, (s) => !!s.isGlued);
    registerMasterCommands(reg, {
      run,
      openSize: (preset) => {
        const now = ctrl.last?.design;
        if (!preset || !now) return setSizeOpen('setup');
        const cmd = presetSize(now, preset);
        if (cmd) sizeSlides(cmd);
      },
      openElements: () => setElementsOpen(true),
      openRename: () => setRenameOpen(true),
      pickThemeFile: async () => {
        const f = await platform.files.openFile(['.thmx', '.pptx']);
        return f?.bytes ?? null;
      },
      names: () => ({
        layout: t('slideEditor.master.newLayout'),
        master: t('slideEditor.master.newMaster'),
      }),
    });
    // Picture tools (CORE-PIC-001): buttons of the "Picture tools" tab.
    registerPictureCommands(
      reg,
      (st) => !!st.isPicture,
      () => pictureHub.get(),
    );
    registerObjectCommands(reg, deck, () => objectHub.get());
    registerMediaCommands(reg, mediaHub);
    registerDrawCommands(reg, drawHub);
    // 3D models (CORE-3DMODEL-001): registered with the registry so the ribbon sees them at once.
    registerModel3dCommands(reg, run, {
      togglePanZoom: (s) =>
        setPanZoomFor((id) => (id !== null && id === s.model3dId ? null : (s.model3dId ?? null))),
      openAltText: () => setModel3dAlt(true),
    });
    // Zooms (SLIDE-ZOOM-001).
    registerZoomCommands(reg, run, {
      openInsert: (k) => setZoomDialog(k),
      pickImage: () =>
        void guard(async () => {
          const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif']);
          if (f) await ctrl.run({ cmd: 'zoomImage', data: pictureBase64(f.bytes) });
        }),
    });
    // SLIDE-VIEW-001: notes / handout master views (edited in the normal view) and sections.
    registerPageMasterCommands(reg, (cmd) => {
      if (cmd.cmd === 'pageMasterView' && cmd.on) setView('normal');
      run(cmd);
    });
    registerSectionCommands(reg, {
      run: (cmd) => {
        setSectionPick(null);
        run(cmd);
      },
      openRename: () => setSectionRename(true),
      names: () => ({
        section: t('slideEditor.sections.newSection'),
        first: t('slideEditor.sections.firstSection'),
      }),
      collapse: (ids) => run({ cmd: 'collapseSections', ids }),
    });
    return reg;
  }, [
    keyMemory,
    setSlideSel,
    autoPlay,
    sizeSlides,
    playOnStage,
    runResult,
    i18n,
    onLanguageChange,
    insertInto,
    insertPictureFile,
    saveTarget,
    showMacros,
    openActionDialog,
    openSelectedLink,
    readAloudLink,
    dictationLink,
    translateLink,
    thesaurusLink,
    aiLink,
    readNotes,
    uiLang,
    fail,
    fileName,
    saveDeck,
    mayLeave,
    closeDeck,
    templateFile,
    t,
    platform,
    load,
    engine,
    view,
    startShow,
    run,
    runAsOne,
    ctrl,
    pickColor,
    toSystem,
    takeDrawing,
    pasteFrom,
    audience,
    showCache,
    count,
    displayTarget,
    monitor,
    setMonitor,
    captionsEnabled,
    captionsAvailable,
    paneOpen,
    pathDraw,
    selectionOpen,
    designOpen,
    formatOpen,
    screenRec,
    trainingOpen,
    saveAsTypeChosen,
    commentsOpen,
    notesShown,
    stageZoom,
    windowNew,
    windowArrange,
    windowSideBySide,
    windowToggleSync,
    windowReset,
    windowPaired,
    windowSync,
    versionsOpen,
    openAlbum,
    pickOutline,
    toggleReuse,
    reusePaneOpen,
    scriptOpen,
    newDiagram,
    openSmartArt,
    smartApi,
    openChart,
    chartWindows,
    pos.slide,
    runProtect,
    setProtectUi,
    pictureHub,
    objectHub,
    setSpellDialog,
    toggleSpelling,
    panelUsed,
    asYouType,
    mediaHub,
    drawHub,
    recorder,
    drawing,
    painter,
    aids,
    colorMode,
    toggleAid,
    viewTools,
    togglePainter,
    selectedSlides,
    deleteSlides,
    duplicateSlides,
  ]);

  // Add-ins of the organisation catalogue (CORE-ADDIN-001): ribbon commands, task panes.
  // Their calls go through the BlueScript API (ADR-0012), without moving the focus.
  const selectedShapes = (edit?.selection ?? []).map((x) => x.id);
  const addins = useAddins({
    app: 'slide',
    catalog: platform.addins,
    registry,
    host: () => (count > 0 ? slideScriptHost({ run: runResult }) : null),
    selection: async () => slideSelection(edit?.slide ?? current, selectedShapes),
    selectionKey: `${edit?.slide ?? current}:${selectedShapes.join(',')}`,
    documentKey: `${epoch}:${revs.join(',')}`,
  });
  // Saved scripts on a shortcut / the Quick Access Toolbar (CORE-SCRIPT-002).
  const scriptBindings = useScriptBindings({
    app: 'slide',
    registry,
    host: () => (count > 0 ? slideScriptHost({ run: runResult, onEnd: focusSlide }) : null),
    recorder,
    label: (id) => t(`commands.${id}`),
    onResult: (sc, r) => {
      if (!r.ok) {
        setStatus(t('script.boundFailed', { message: `${sc.name}: ${r.error?.message ?? ''}` }));
      }
    },
  });

  const chartDataOf = chartDialog?.mode === 'edit' ? chartDialog.chart : undefined;
  // Its chart is on another slide than the one shown: the data window goes.
  const chartSlide = chartDataOf === undefined ? undefined : chartDialog?.slide;
  if (chartSlide !== undefined && edit && edit.slide !== chartSlide) setChartDialog(null);
  const state: SlideEditorState = useMemo(() => {
    const s = edit?.selection ?? [];
    return {
      hasDeck: count > 0,
      current,
      count,
      hasSelection: s.length > 0,
      isEquation: s.length === 1 && !!s[0]?.equation,
      multi: s.length > 1,
      // Selected shapes with text, a table, or a table cell's text being edited.
      hasText: s.some((x) => x.editableText) || !!edit?.textEdit || !!edit?.tableFormat,
      isGroup: s.some((x) => x.kind === 'group'),
      canUndo: edit?.canUndo ?? false,
      canRedo: edit?.canRedo ?? false,
      clip: edit?.clip,
      hasTable: !!edit?.table || (s.length === 1 && s[0]?.kind === 'table'),
      table: edit?.tableFormat,
      isChart: s.length === 1 && s[0]?.kind === 'chart' && !!edit?.chart,
      chartData: chartDataOf !== undefined && chartDataOf === edit?.chart?.id,
      chartElements: edit?.chart?.elements ?? null,
      isSmartArt: s.length === 1 && s[0]?.kind === 'smartart' && !!edit?.smartart,
      isPicture: s.length > 0 && s.every((x) => x.kind === 'picture'),
      isModel3d: s.length === 1 && s[0]?.kind === 'model3d' && !!edit?.model3d,
      model3dId: edit?.model3d?.id,
      isZoom: s.length === 1 && s[0]?.kind === 'zoom' && !!edit?.zoom,
      zoom: edit?.zoom,
      panZoom3d:
        s.length === 1 && s[0]?.kind === 'model3d' && panZoomFor === (edit?.model3d?.id ?? null),
      transition: edit?.transition?.kind ?? 'none',
      isShape: s.length === 1 && s[0]?.kind === 'shape',
      openLine: s.length > 0 && s.every((x) => x.openLine),
      isGlued: !!edit?.connector?.attached.some(Boolean),
      canRegroup: !!edit?.canRegroup,
      alignToSlide,
      styleable: s.some((x) => ['shape', 'connector', 'group'].includes(x.kind)),
      mergeable: s.length > 1 && s.every((x) => x.kind === 'shape'),
      editingPoints: pointsFor !== null && pointsFor === selectedId,
      hasComments: (edit?.comments?.length ?? 0) > 0,
      deckComments: !!edit?.deckComments,
      canEditText: s.length === 1 && !!s[0]?.editableText,
      oneObject: s.length === 1 && ['shape', 'connector'].includes(s[0]!.kind),
      ...masterState(edit),
      ...sectionState(edit?.sections, current, sectionPick),
      ...pageMasterState(edit),
    };
  }, [
    count,
    current,
    edit,
    sectionPick,
    pointsFor,
    selectedId,
    panZoomFor,
    chartDataOf,
    alignToSlide,
  ]);
  // Built-in themes and variants (one command each).
  // Every engine result carries the design list afresh: registered again only when it changed
  // (re-registering on each keystroke re-rendered the whole ribbon twice; RESULTS.md step 4).
  const designJson = edit?.design ? JSON.stringify(edit.design) : '';
  const design = useMemo(
    () =>
      designJson ? (JSON.parse(designJson) as NonNullable<SlideEditResult['design']>) : undefined,
    [designJson],
  );
  const ownDesign = useSyncExternalStore(onCustomDesign, customDesign);
  const [themeSet, setThemeSet] = useState<ThemeSetEdit | null>(null);
  useEffect(
    () => registerDesignChoices(registry, run, design, { sets: ownDesign, edit: setThemeSet }),
    [registry, run, design, ownDesign],
  );
  useEffect(
    () => registerShapeTools(registry, run, setEditingPoints),
    [registry, run, setEditingPoints],
  );
  useEffect(() => registerShapeEffects(registry, run), [registry, run]);
  useEffect(
    () =>
      registry.register({
        id: 'insert.equation',
        shortcut: 'Alt+=',
        isEnabled: (s) => s.hasDeck && !s.multi,
        run: newEquation,
      }),
    [registry, newEquation],
  );
  useEffect(
    () =>
      registerPictureMenus(registry, () => ({
        crop: () => {
          if (cropLeave.current) cropLeave.current();
          else setCropFor(selectedIdRef.current);
        },
        icon: () => setIconsOpen({ change: true }),
        transparent: () => setTransparentFor(selectedIdRef.current),
        clipboard: clipboardPicture,
        send: run,
      })),
    [registry, run, clipboardPicture],
  );

  useEffect(
    () =>
      registerStyleTools(registry, {
        run: (cmd) => run(onTable(cmd, ctrl.last)),
        slides: selectedSlides,
        wordArtText: () => t('slideStyles.wordArtText'),
      }),
    [registry, run, ctrl, selectedSlides, t],
  );
  const tableTools = useTableTools();
  useEffect(
    () =>
      registerShapeLibrary(
        registry,
        (preset) => {
          setPainter(null);
          setLineTool(null);
          setDrawing({ kind: 'shape', preset });
          setStatus(t('slideFeel.draw.shape'));
          focusStage();
        },
        (tool) => {
          setPainter(null);
          setDrawing(null);
          setLineTool(tool);
          setStatus(
            t(tool.kind === 'line' ? 'slideView.draw.lineHint' : 'slideView.draw.pathHint'),
          );
        },
        {
          ...(drawing?.kind === 'shape' ? { preset: drawing.preset } : {}),
          ...(lineTool ? { tool: lineTool } : {}),
        },
      ),
    [registry, t, drawing, lineTool],
  );
  useEffect(
    () =>
      registerViewTools(registry, viewTools, {
        cascade: windowCascade,
        showNotes: () => setNotesShown(true),
      }),
    [registry, viewTools, windowCascade],
  );
  const commentTools = useCommentTools();
  useEffect(
    () =>
      registerCommentTools(registry, commentTools, {
        last: () => ctrl.last,
        run: (cmd) => ctrl.run(cmd),
        query: (cmd) => ctrl.query(cmd),
        goTo,
        openPane: () => setCommentsOpen(true),
      }),
    [registry, commentTools, ctrl, goTo],
  );
  useEffect(
    () =>
      registerMenuCommands(registry, {
        run,
        editText: () => {
          const one = ctrl.last?.selection[0];
          if (one && onlyEquation(one)) void enterEquation(one.id);
          else if (one) startEdit(one, undefined, { selectAll: true });
        },
        savePicture: async () => {
          const r = await ctrl.query({ cmd: 'selectionPicture' });
          const png = r?.clipboard?.png;
          if (!png) return;
          const name = ctrl.last?.selection[0]?.name || t('slideView.picture');
          await platform.files.saveFile(fromBase64(png), `${name}.png`, 'image/png');
        },
      }),
    [registry, run, ctrl, startEdit, enterEquation, platform, t],
  );
  useEffect(() => registerTableTools(registry, run, tableTools), [registry, run, tableTools]);
  // The style galleries are drawn in the theme of the current slide: asked again with it.
  const styleKey = `${designJson}|${current}`;
  const loadStyles = useMemo<GalleryLoader>(
    () => async () =>
      styleKey ? ((await runResult({ cmd: 'styleGallery' }))?.styleGallery ?? null) : null,
    [runResult, styleKey],
  );
  const loadPalette = useMemo<PaletteLoader>(
    () => async () =>
      styleKey ? ((await queryResult({ cmd: 'paintPalette' }))?.paintPalette ?? null) : null,
    [queryResult, styleKey],
  );
  const loadTableStyles = useCallback(
    async () => (await queryResult({ cmd: 'tableStyles' }))?.tableStyles ?? null,
    [queryResult],
  );
  const loadWarpPreviews = useMemo(() => warpPreviewLoader(runResult), [runResult]);
  // Commands that need what the engine has not answered yet: run once it has, on that state.
  const [waitingSeq, setWaitingSeq] = useState(0);
  useEffect(() => {
    for (const id of ctrl.takeWaiting()) void registry.execute(id, state);
  }, [waitingSeq, registry, state, ctrl]);
  const exec = useCallback(
    (id: string) => {
      // Undo / redo typed in quick succession arrive before the previous result has refreshed
      // `canUndo` / `canRedo`: send them anyway (the engine ignores an empty history).
      if ((id === 'edit.undo' || id === 'edit.redo') && state.hasDeck) {
        if (id === 'edit.undo') run({ cmd: 'undo' });
        else void ctrl.redoOrRepeat();
        return;
      }
      if (/^(file|show|window)\./.test(id) && typed.pending) {
        typed.send();
        void ctrl.idle().then(() => registry.execute(id, state));
        return;
      }
      // Not possible yet (Ctrl+G right after the click that selects the second shape), or a dialog
      // that opens with the format of the moment (Ctrl+T right after an undo).
      if (id === 'format.fontDialog' || !registry.isEnabled(id, state)) {
        void ctrl.waitFor(id).then(() => setWaitingSeq((n) => n + 1));
        return;
      }
      void registry.execute(id, state);
    },
    [registry, state, run, ctrl, typed],
  );
  const startedBlank = useRef(false);
  useEffect(() => {
    if (!startBlank || startedBlank.current) return;
    startedBlank.current = true;
    exec('file.new');
  }, [startBlank, exec]);
  /** File › New: an empty presentation in one of the themes. */
  const startFromTheme = async (theme: string, name: string) => {
    if (!(await mayLeave())) return;
    await ctrl.idle();
    await engine.init();
    const made = await engine.slideCommand({ cmd: 'newDeck', lang: uiLang, theme });
    if (!made.file) throw new Error(made.error ?? 'newDeck');
    await load(fromBase64(made.file), `${name}.pptx`);
    Object.assign(saveTarget, { untitled: true });
    setNewDeck(true);
  };
  // The File screen (CORE-UI-002).
  const closeBackstage = useCallback(() => setBackstage(false), []);
  const place = useMemo(
    () =>
      filePlace(
        platform,
        () => saveTarget.file.place,
        () => saveTarget.file.size,
      ),
    [platform, saveTarget],
  );
  const backstageCommands = useMemo(
    () => ({
      has: (id: string) => registry.has(id),
      enabled: (id: string) => registry.isEnabled(id, state),
      run: exec,
    }),
    [registry, state, exec],
  );
  const docProperties = useMemo<BackstagePropertiesAccess>(
    () => ({
      load: async () => (await ctrl.run({ cmd: 'docProperties' }))?.docProperties ?? null,
      save: async (props) =>
        (await ctrl.run({ cmd: 'setDocProperties', props }))?.docProperties ?? null,
    }),
    [ctrl],
  );

  // Picture tools tab (CORE-PIC-001) for the selected pictures.
  const picture = usePictureTools({
    labels: pictureTabLabels(t),
    enabled: !!state.isPicture,
    selectionKey: JSON.stringify([current, (edit?.selection ?? []).map((x) => x.id)]),
    run: (c) => ctrl.run(c),
    exec,
    pickFile: () => platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.svg']),
    shapes: true,
    hub: pictureHub,
  });
  // Embedded / linked workbooks (CORE-EMBED-001): insert dialog, editing grid, update links.
  const objects = useObjectTools({
    labels: objectToolsLabels(t),
    run: (c) => ctrl.run(c),
    ...objectPlatform(platform),
    onError: (code) => fail(t(`objectTools.error.${code}`)),
    onUpdated: (count) => setStatus(t('objectTools.updated', { count })),
    hub: objectHub,
  });
  // Playback / Video format tabs (SLIDE-MEDIA-001) for one selected clip.
  const selectedClip = useMemo(() => {
    const s = edit?.selection ?? [];
    return s.length === 1 ? ((edit?.media ?? []).find((m) => m.id === s[0]?.id) ?? null) : null;
  }, [edit]);
  const [playingMedia, setPlayingMedia] = useState<number | null>(null);
  const mediaTools = useMediaTools({
    engine,
    clip: selectedClip,
    animations: edit?.animations ?? [],
    run: (c) => ctrl.run(c),
    pickFile: (accept) => platform.files.openFile(accept),
    hub: mediaHub,
    playing: !!selectedClip && playingMedia === selectedClip.id,
    onPlay: () =>
      setPlayingMedia((p) => (selectedClip && p !== selectedClip.id ? selectedClip.id : null)),
    saveFile: (bytes, name, mime) => platform.files.saveFile(bytes, name, mime),
  });
  // Draw tab (CORE-INK-001): pen, highlighter, erasers, ruler, ink replay.
  const drawShown = Math.min(current, Math.max(0, count - 1));
  const draw = useDrawTools({
    t,
    hub: drawHub,
    enabled: count > 0 && view === 'normal' && !state.masterView && !state.pageMaster,
    slide: drawShown,
    size: info?.pages[drawShown] ?? slideSize,
    run: (c) => ctrl.run(c),
    glyphs,
    images,
    revision: epoch * 1_000_000 + (revs[drawShown] ?? 0),
    // Ink → text / math (CORE-INK-002).
    ...(platform.handwriting ? { handwriting: platform.handwriting } : {}),
    lang: uiLang,
    notify: setStatus,
  });
  // Only while a picture is selected: its panels are new on every render.
  const pictureTools = state.isPicture ? picture : null;

  /** Opens the slide context menu (set once the menu exists, below). */
  const slideMenuOpen = useRef<(m: SlideMenu) => void>(() => {});
  /** Digits typed in the show (a slide number, then Enter). */
  const showDigits = useRef('');
  /** Zooms the slide by one step (set once its size is known, below). */
  const zoomBy = useRef<(by: 1 | -1) => void>(() => {});
  /** One clip is selected. */
  const playClip = useRef(false);
  useEffect(() => {
    playClip.current = !!selectedClip && !editing;
  });
  /** When Shift+F10 opened the menu: the browser's own keyboard context menu event follows. */
  const keyMenuAt = useRef(-Infinity);
  // Shortcuts typed inside the shape text (format.*, edit.*).
  const textShortcut = useCallback(
    (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
        exec('format.fontDialog');
        return true;
      }
      const cmd = registry.match(e);
      // Inside a text Ctrl+] / Ctrl+[ change the font size (on a shape: its layer).
      const inText: Record<string, string> = {
        'arrange.forward': 'format.grow',
        'arrange.backward': 'format.shrink',
      };
      const id = cmd ? (inText[cmd.id] ?? cmd.id) : '';
      if (
        /^format|^edit\.(undo|redo|repeat|find|findNext|replace)|^help\.search|^(file|show|view|insert|review|link|comment)\./.test(
          id,
        )
      ) {
        exec(id);
        return true;
      }
      if (id !== 'slide.new') return false;
      // A new slide from inside a text: the keyboard goes to it.
      exec(id);
      // Closed here: the answers of the last keys and of this may be drawn together.
      editingRef.current = null;
      setEditing(null);
      focusStage();
      return true;
    },
    [registry, exec],
  );

  useEffect(() => {
    clipboardKey.current = (e) => {
      const id = registry.match(e)?.id;
      if (id && /^edit\.(copy|cut|paste)$/.test(id)) exec(id);
    };
  }, [registry, exec]);

  // Keyboard: shortcuts everywhere, editing keys on the slide, navigation in views and the show.
  // (With the paint, not after it: a key typed as soon as the slide shows is not lost.)
  useLayoutEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) {
        // In a field outside a dialog or in a window beside the slide: Save; where nothing is
        // typed (a choice), Undo too.
        const type = (target as HTMLInputElement).type;
        const works = /^(radio|checkbox|range)$/.test(type)
          ? ['file.save', 'edit.undo', 'edit.redo']
          : type === 'number' ||
              !target.closest('[role="dialog"]') ||
              target.closest('[data-f6-region="window"]')
            ? ['file.save']
            : [];
        const id = e.ctrlKey || e.metaKey ? registry.match(e)?.id : undefined;
        // (The text of a shape has its own keys and has handled this one.)
        if (id && works.includes(id) && !e.defaultPrevented) {
          e.preventDefault();
          exec(id);
        }
        return;
      }
      if (
        view !== 'show' &&
        view !== 'presenter' &&
        !(e.ctrlKey || e.metaKey) &&
        target instanceof Element &&
        target.closest('[role="dialog"]')
      ) {
        // Esc, Enter and the arrows in a dialog are not for the object behind it.
        return;
      }
      if (view === 'normal' && typedAhead.current !== null) {
        // A press is with the engine or a text is on its way open: the keys wait for it.
        const typing = isTypingKey(e);
        if (typing && keysAhead.current.length === 0) {
          e.preventDefault();
          typedAhead.current += e.key;
          return;
        }
        if (typing || actsOnSelection(e, !!registry.match(e))) {
          e.preventDefault();
          keysAhead.current.push(e);
          return;
        }
      }
      if (
        (view === 'show' || view === 'presenter' || view === 'reading') &&
        (linkAsk || linkNotice)
      ) {
        // The show waits for the answer about a link: Esc says no, other keys do nothing.
        if (e.key === 'Escape') {
          e.preventDefault();
          setLinkAsk(null);
          setLinkNotice(null);
        }
        return;
      }
      if (view === 'show' || view === 'presenter') {
        // Its menu has its own keys; the list of keys closes with Esc.
        if (showMenuAt) return;
        if (showKeysOpen) {
          if (e.key === 'Escape') {
            e.preventDefault();
            setShowKeysOpen(false);
          }
          return;
        }
        const more = kioskOn ? null : showKey(e);
        if (more) {
          e.preventDefault();
          if (typeof more === 'object') runShowMediaKey(more.media);
          else if (more === 'menu') {
            setShowMenuAt({
              x: Math.round(window.innerWidth / 2),
              y: Math.round(window.innerHeight / 2),
            });
          } else if (more === 'help') setShowKeysOpen(true);
          else if (more === 'grid') setGridOpen((g) => !g);
          else if (more === 'ink') setInkShown((v) => !v);
          else if (more === 'pointer') setPointerHidden((v) => !v);
          else exec('show.captions');
          return;
        }
        // Presenter tools (BlueSlide's own keys): Ctrl+P pen, Ctrl+I highlighter,
        // Ctrl+L laser, Ctrl+E eraser, Ctrl+A pointer, E clear ink, G grid, Z zoom.
        if (!kioskOn) {
          const k = e.key.toLowerCase();
          const tools: Record<string, PresenterTool> = {
            p: 'pen',
            i: 'highlighter',
            l: 'laser',
            e: 'eraser',
            a: 'pointer',
          };
          const pick = tools[k];
          if ((e.ctrlKey || e.metaKey) && (k === 'h' || k === 'u')) {
            // Ctrl+H hides the pointer; Ctrl+U shows it again (it hides when not moved).
            e.preventDefault();
            setPointerHidden(k === 'h');
            return;
          }
          if ((e.ctrlKey || e.metaKey) && pick) {
            e.preventDefault();
            if (pick === 'pointer') setPointerHidden(false);
            setTool(pick);
            return;
          }
          if (!e.ctrlKey && !e.metaKey && !e.altKey && k === 'h') {
            // H: the next slide when it is hidden (left out of the show).
            e.preventDefault();
            const clicks = (i: number) => showCache.peek(i)?.clicks ?? 0;
            setPlay((x) => {
              const r = runHidden(x.run, runPosOf(x.pos, x.run), count, clicks);
              return r ? { ...x, run: r.run, pos: placed(x.pos, r.pos) } : x;
            });
            return;
          }
          if (!e.ctrlKey && !e.metaKey && !e.altKey && (k === 's' || e.key === '+')) {
            // S (or +): stop / start the automatic advance.
            e.preventDefault();
            pauseShow();
            return;
          }
          if (!e.ctrlKey && !e.metaKey && !e.altKey) {
            if (k === 'e') {
              e.preventDefault();
              ink.clear(pos.slide);
              setInkRev((n) => n + 1);
              return;
            }
            if (k === 'g' || e.key === '-') {
              e.preventDefault();
              setGridOpen((g) => !g);
              return;
            }
            if (k === 'z') {
              e.preventDefault();
              if (zoom.scale > 1) setZoom(NO_ZOOM);
              else setTool((x) => (x === 'zoom' ? 'pointer' : 'zoom'));
              return;
            }
          }
        }
        // A slide number, then Enter: that slide.
        if (!kioskOn && !e.ctrlKey && !e.metaKey && !e.altKey) {
          if (/^[0-9]$/.test(e.key)) {
            e.preventDefault();
            showDigits.current = (showDigits.current + e.key).slice(-4);
            return;
          }
          const typed = showDigits.current;
          showDigits.current = '';
          if (e.key === 'Enter' && typed) {
            e.preventDefault();
            const at = play.run.order.indexOf(Number(typed) - 1);
            if (at >= 0) gotoShow(at);
            return;
          }
        }
        const a = showAction(e.key);
        if (!a) return;
        e.preventDefault();
        if (kioskOn && !kioskAllows(a)) return;
        if (a === 'exit') {
          // Esc first closes the grid, the zoom or the tool, then ends the show.
          if (gridOpen) setGridOpen(false);
          else if (zoom.scale > 1) setZoom(NO_ZOOM);
          else if (tool !== 'pointer') setTool('pointer');
          else endShow();
        } else if (a === 'black' || a === 'white') {
          const c = toggleCover(black ? 'black' : white ? 'white' : 'none', a);
          setBlack(c === 'black');
          setWhite(c === 'white');
        } else if (!gridOpen) moveShow(a);
        return;
      }
      if (view === 'reading') {
        const a = showAction(e.key);
        if (a === 'next' || a === 'prev' || a === 'first' || a === 'last') {
          e.preventDefault();
          moveShow(a);
          return;
        }
        if (a === 'exit') {
          e.preventDefault();
          exec('view.normal');
          return;
        }
      }
      if (
        isContextMenuKey(e) &&
        view === 'normal' &&
        count > 0 &&
        // A section header opens its own menu.
        !document.activeElement?.closest('[data-section-header]')
      ) {
        e.preventDefault();
        keyMenuAt.current = e.timeStamp;
        const thumb = document.activeElement?.closest('[data-slide-thumbs] button');
        if (thumb) {
          slideMenuOpen.current({
            ...(menuPointOf(thumb) ?? { x: 0, y: 0 }),
            context: 'thumbnail',
          });
          return;
        }
        const sel = slideRef.current?.querySelector('[data-testid="selection-box"]');
        const at = menuPointOf(sel) ?? menuPointOf(slideRef.current);
        if (at && edit) slideMenuOpen.current({ ...at, context: slideMenuContext(edit) });
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (view === 'normal' && (drawing || painter) && e.key === 'Escape') {
        // Esc leaves the drawing pointer / the format painter.
        e.preventDefault();
        setDrawing(null);
        setPainter(null);
        setStatus('');
        return;
      }
      if (view === 'normal' && drawing && e.key === 'Enter' && !mod) {
        // From the keyboard: the new object at its default size in the middle of the slide.
        e.preventDefault();
        const d = drawing;
        setDrawing(null);
        setStatus('');
        run(
          d.kind === 'text'
            ? { cmd: 'insertTextBox', text: '' }
            : { cmd: 'insertShape', preset: d.preset },
        );
        focusStage();
        return;
      }
      if (mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f' && view === 'normal') {
        e.preventDefault();
        exec('format.fontDialog');
        return;
      }
      // F12: Save as (next to the command's own shortcut).
      if (e.key === 'F12' && !mod && !e.altKey && !e.shiftKey && count > 0) {
        e.preventDefault();
        exec('file.saveAs');
        return;
      }
      const thumbFocus =
        view === 'normal' &&
        count > 0 &&
        !state.masterView &&
        !state.pageMaster &&
        !!document.activeElement?.closest('[data-slide-thumbs]');
      if (thumbFocus && !e.altKey) {
        // The slide panel: Enter adds a slide, Backspace deletes, Ctrl+D / Ctrl+Shift+D
        // duplicate, Ctrl+↑ / ↓ move the slide by one, Ctrl+Shift+↑ / ↓ to the start / end.
        const k = e.key.toLowerCase();
        const up = e.key === 'ArrowUp';
        let did = true;
        const many = slideSel.length > 1;
        if (e.key === 'Enter' && !mod && !e.shiftKey) exec('slide.new');
        else if ((e.key === 'Backspace' || (e.key === 'Delete' && many)) && !mod) {
          void deleteSlides();
        } else if (mod && k === 'd') exec('slide.duplicate');
        else if (mod && !e.shiftKey && k === 'a') {
          // Ctrl+A in the slide panel: every slide.
          exec('slide.selectAll');
        } else if (mod && (up || e.key === 'ArrowDown') && many) {
          const sel = selectedSlides();
          const first = sel[0]!;
          const last = sel[sel.length - 1]!;
          const to = e.shiftKey ? (up ? 0 : count) : up ? first - 1 : last + 2;
          if (to >= 0 && to <= count) void moveSlides(to);
        } else if (mod && (up || e.key === 'ArrowDown')) {
          const to = e.shiftKey ? (up ? 0 : count - 1) : current + (up ? -1 : 1);
          if (to >= 0 && to < count && to !== current) {
            run({ cmd: 'moveSlide', from: current, to });
          }
        } else if (!mod && e.shiftKey && (up || e.key === 'ArrowDown')) {
          // Shift+↑ / ↓: the selection grows from the anchor slide.
          const to = Math.max(0, Math.min(count - 1, current + (up ? -1 : 1)));
          const a = slideAnchor.current;
          setSlideSel(Array.from({ length: Math.abs(to - a) + 1 }, (_, i) => Math.min(a, to) + i));
          goTo(to);
        } else did = false;
        if (did) {
          e.preventDefault();
          return;
        }
      }
      if (
        view === 'normal' &&
        editingRef.current &&
        isTypingKey(e) &&
        (!document.activeElement || document.activeElement === document.body || onStage()) &&
        !document.querySelector('[data-testid="slide-text-editor"]')
      ) {
        // Keys typed while the text editor is still opening follow the key that opened it.
        e.preventDefault();
        setEditing((x) => (x ? { ...x, insert: (x.insert ?? '') + e.key } : x));
        return;
      }
      if (mod && !e.altKey && !e.shiftKey && platform.kind === 'desktop') {
        // Ctrl+Q closes; Ctrl++ (number pad) and Ctrl+- zoom. A browser keeps these keys.
        const by = e.code === 'NumpadAdd' ? 1 : e.key === '-' ? -1 : 0;
        if (e.key.toLowerCase() === 'q') {
          e.preventDefault();
          exec('file.close');
          return;
        }
        if (by && view === 'normal' && count > 0) {
          e.preventDefault();
          zoomBy.current(by);
          return;
        }
      }
      if (mod && e.shiftKey && !e.altKey && e.key === 'Tab' && count > 0) {
        // The slides beside the slide, or their outline.
        e.preventDefault();
        exec(view === 'outline' ? 'view.normal' : 'view.outline');
        return;
      }
      if (mod && e.key === ' ' && !e.shiftKey && !e.altKey && playClip.current) {
        // Ctrl+Space on a clip plays it (on a text it clears the formatting).
        e.preventDefault();
        exec('media.play');
        return;
      }
      // The selection as the engine last reported it: a key typed right after a click must
      // not act on the selection of the render before.
      const sel = (ctrl.last ?? edit)?.selection ?? [];
      const onSlide = view === 'normal' && !thumbFocus && sel.length > 0;
      if (onSlide) {
        // Arrows on the selected objects: move, Shift resize, Alt rotate (Ctrl: fine steps).
        const mods = { shift: e.shiftKey, ctrl: mod, alt: e.altKey };
        const nudge = (objects: typeof sel) =>
          nudgeCommand(e.key, mods, objects.length === 1 ? objects[0]!.rect : null);
        const n = nudge(sel);
        if (n) {
          e.preventDefault();
          // A turn is told by the new angle: from the one the keys before it leave.
          if (e.altKey) void ctrl.runLate((last) => nudge(last?.selection ?? sel));
          else run(n);
          return;
        }
      }
      const cmd = registry.match(e);
      if (cmd) {
        // Moving a slide from the keyboard belongs to the slide panel.
        if (cmd.id === 'slide.moveUp' || cmd.id === 'slide.moveDown') return;
        e.preventDefault();
        exec(cmd.id);
        return;
      }
      // Tab / Shift+Tab cycle through the shapes of the slide.
      if (e.key === 'Tab' && !e.ctrlKey && !e.altKey && view === 'normal' && count > 0) {
        const a = document.activeElement;
        if (!a || a === document.body || slideRef.current?.contains(a)) {
          e.preventDefault();
          run({ cmd: 'selectNext', back: e.shiftKey });
          return;
        }
      }
      if (onSlide) {
        if (e.key === 'Backspace') {
          e.preventDefault();
          run({ cmd: 'delete' });
          return;
        }
        if (e.key === 'Escape') {
          run({ cmd: 'select', ids: [] });
          return;
        }
        if (e.key === 'Enter' && mod && !e.shiftKey && !e.altKey && sel.length === 1) {
          // Ctrl+Enter: the next text placeholder after the selected one.
          e.preventDefault();
          void nextPlaceholder(sel[0]!.id).catch(fail);
          return;
        }
        if ((e.key === 'Enter' || e.key === 'F2') && !mod && !e.altKey && sel.length === 1) {
          // The text of the selected shape, all of it selected.
          e.preventDefault();
          if (onlyEquation(sel[0]!)) void enterEquation(sel[0]!.id);
          else startEdit(sel[0]!, undefined, { selectAll: true });
          return;
        }
        // Typing on a selected shape goes into its text, after what is there.
        const a = document.activeElement;
        const slideFocus = !a || a === document.body || !!slideRef.current?.contains(a);
        if (
          slideFocus &&
          sel.length === 1 &&
          sel[0]!.editableText &&
          sel[0]!.kind === 'shape' &&
          isTypingKey(e)
        ) {
          e.preventDefault();
          if (onlyEquation(sel[0]!)) {
            // At the end of the equation.
            void ctrl.run({ cmd: 'mathInsert', text: e.key });
          } else startEdit(sel[0]!, undefined, { insert: e.key });
          return;
        }
      }
      const active = document.activeElement;
      const onIt = !active || active === document.body || !!slideRef.current?.contains(active);
      if (view === 'normal' && sel.length === 0 && onIt && isTypingKey(e)) {
        if (typeIntoEmpty(e.key)) {
          e.preventDefault();
          return;
        }
      }
      const a = showAction(e.key);
      if (a === 'next' || a === 'prev' || a === 'first' || a === 'last') {
        if (e.key === ' ' || e.key === 'Enter' || e.key === 'Backspace') return;
        e.preventDefault();
        const to = Math.min(step(current, count, a), Math.max(0, count - 1));
        if (view === 'normal') goTo(to);
        else setCurrent(to);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [
    linkAsk,
    linkNotice,
    view,
    count,
    current,
    registry,
    exec,
    endShow,
    edit,
    run,
    startEdit,
    enterEquation,
    typeIntoEmpty,
    goTo,
    moveShow,
    kioskOn,
    ink,
    zoom,
    tool,
    gridOpen,
    black,
    white,
    pos.slide,
    state.masterView,
    state.pageMaster,
    play.run.order,
    gotoShow,
    nextPlaceholder,
    fail,
    ctrl,
    drawing,
    painter,
    slideSel,
    showCache,
    placed,
    onShowIdle,
    pauseShow,
    showMenuAt,
    showKeysOpen,
    platform.kind,
    deleteSlides,
    moveSlides,
    selectedSlides,
    setSlideSel,
  ]);

  // The keyboard focus of the slide panel follows the current slide (new, moved, deleted
  // slides): the keys typed next act on the slide that is shown.
  useEffect(() => {
    const a = document.activeElement;
    const nav = thumbsEl.current;
    if (!nav || !a || !nav.contains(a) || !a.matches('[data-testid^="thumb-"]')) return;
    const cur = nav.querySelector<HTMLElement>(`[data-testid="thumb-${current + 1}"]`);
    if (cur && cur !== a) cur.focus();
  }, [current, count]);

  // The user's keyboard shortcuts (CORE-UI-004).
  const ribbonTabsRef = useRef<RibbonTab[]>([]);
  const shortcuts = useCustomShortcuts({
    app: 'slide',
    registry,
    store: platform.shell,
    files: platform.files,
    commands: () =>
      shortcutCommands(ribbonTabsRef.current, registry, (id) => commandLabel(i18n, id)),
    open: shortcutsShown,
    onOpenChange: setShortcutsShown,
  });
  // The user's ribbon and Quick Access Toolbar (CORE-UI-005).
  const ribbonCustom = useRibbonCustomization({
    app: 'slide',
    registry,
    store: platform.shell,
    files: platform.files,
    tabs: () => ribbonTabsRef.current,
    extraCommands: () => shortcutCommands([], registry, (id) => commandLabel(i18n, id)),
    shortcuts,
    enabled: (id) => registry.isEnabled(id, state),
    run: (id) => exec(id),
  });
  const shortcutsVersion = shortcuts.version;
  // Font name and size boxes of the Home tab and the floating mini toolbar (CORE-UI-003).
  const fontBox = useCallback(
    (testId: string) => (
      <select
        className={ribbonStyles.fontBox}
        data-testid={testId}
        aria-label={t('slideEditor.font')}
        disabled={!state.hasText}
        value={edit?.format.font ?? ''}
        onChange={(e) => {
          exec(`format.font.${e.target.value}`);
          refocusText();
        }}
      >
        {[...new Set([edit?.format.font ?? '', ...FONTS])].map((f) => (
          <option key={f} value={f} disabled={!FONTS.includes(f)}>
            {f}
          </option>
        ))}
      </select>
    ),
    [t, state.hasText, edit, exec],
  );
  const sizeBox = useCallback(
    (testId: string) => (
      <select
        className={ribbonStyles.sizeBox}
        data-testid={testId}
        aria-label={t('slideEditor.fontSize')}
        disabled={!state.hasText}
        value={String(edit?.format.size ?? '')}
        onChange={(e) => {
          const points = Number(e.target.value);
          if (points > 0) run({ cmd: 'formatText', format: { kind: 'size', points } });
          refocusText();
        }}
      >
        {[...new Set([edit?.format.size ?? null, ...FONT_SIZES])]
          .sort((a, b) => (a ?? 0) - (b ?? 0))
          .map((v) => (
            <option key={v ?? ''} value={String(v ?? '')} disabled={v === null}>
              {v === null ? '' : v.toLocaleString()}
            </option>
          ))}
      </select>
    ),
    [t, state.hasText, edit, run],
  );
  const { peers: windowPeers, switchTo: windowSwitchTo } = windowTools;
  const openWindows = useMemo(
    () =>
      windowItems(
        { peers: windowPeers, switchTo: windowSwitchTo },
        fileName,
        t('windows.untitled'),
      ),
    [windowPeers, windowSwitchTo, fileName, t],
  );
  const ribbonContext: RibbonContext = useMemo(() => {
    // Rebuilt when the user's shortcuts change (tooltips show them).
    void shortcutsVersion;
    const item = (
      id: string,
      label: string,
      icon: ReactNode,
      size: 'large' | 'small' = 'large',
      checked?: boolean,
    ) => ({
      id,
      label,
      icon,
      size,
      shortcut: registry.get(id)?.shortcut,
      enabled: registry.isEnabled(id, state),
      checked: checked ?? registry.isChecked(id, state),
      iconName: SLIDE_ICONS[id],
      onSelect: () => exec(id),
    });
    return {
      t,
      item,
      state,
      edit,
      run,
      exec,
      slides: selectedSlides(),
      gallery: loadStyles,
      palette: loadPalette,
      own: ownDesign,
      editThemeSet: setThemeSet,
      diagrams: loadSmartArtPreviews,
      query: queryResult,
      drawPage: (page, width) => (
        <PageThumb page={page} width={width} glyphs={glyphs} images={images} />
      ),
      paste: {
        choices: () => {
          const copied = ctrl.shapesCopy;
          return copied && ctrl.last?.clip === 'shapes' ? slidePasteChoices(copied) : [];
        },
        onPick: (c) => void pasteSpecialAs(c, null).catch(fail),
      },
      pickPicture: pickPictureData,
      pickColor: platform.shell.pickScreenColor,
    };
  }, [
    t,
    registry,
    state,
    edit,
    run,
    exec,
    selectedSlides,
    shortcutsVersion,
    loadStyles,
    loadPalette,
    ownDesign,
    loadSmartArtPreviews,
    queryResult,
    pickPictureData,
    platform,
    glyphs,
    images,
    ctrl,
    pasteSpecialAs,
    fail,
  ]);
  const masterId = state.masterView ? 'slideMaster' : state.pageMaster ? 'pageMaster' : null;
  useMasterTabInFront(masterId, ribbonTab, setRibbonTab);
  const ribbonTabs: RibbonTab[] = useMemo(() => {
    const rc = ribbonContext;
    const { item } = rc;
    const picked = edit?.selection.length === 1 ? edit.selection[0] : undefined;
    const objectTab = {
      language: uiLang,
      size: picked ? { width: picked.rect.w, height: picked.rect.h } : null,
      onResize: resizeObject,
    };
    const tableTab = {
      tools: tableTools,
      language: uiLang,
      query: queryResult,
      pickPicture: pickPictureData,
      look: styleKey,
      loadStyles: loadTableStyles,
      wordArt: shapeStyleGroups(t, item, loadStyles, true).filter((g) => g.id === 'wordArtStyles'),
    };
    const host = {
      capture: !!platform.shell.captureScreen,
      record: !!platform.shell.recordScreen,
      microphone: !!platform.media?.available().microphone,
      updates: !!platform.updates,
    };
    const equationItem = equationMenu(
      item('insert.equation', t('commands.insert.equation'), null),
      ctrl,
      () => exec('insert.equation'),
      { label: t('commands.equation.dialog'), run: () => exec('equation.dialog') },
    );
    const tabs = [
      ...(state.masterView ? [stacked(masterTab(rc, state))] : []),
      ...(state.pageMaster ? [pageMasterTab(t, item, state.pageMaster)] : []),
      stacked(
        homeTab(rc, {
          painterOn: !!painter,
          canCopy: state.hasSelection || panelUsed,
          fontBox: fontBox('slide-font'),
          sizeBox: sizeBox('slide-font-size'),
          lineSpacings: LINE_SPACINGS,
          onClipboardPane: () => setClipPanel((o) => !o),
        }),
      ),
      stacked(insertTab(rc, zoomInsertItems(t, item), host, equationItem)),
      drawTab(
        t,
        item,
        draw.state,
        draw.handwriting,
        draw.box,
        registry.isEnabled('draw.pen', state),
      ),
      stacked(designTab(rc)),
      stacked(transitionsTab(rc, { pickSound: () => platform.files.openFile(['.wav']) })),
      stacked(animationsTab(rc)),
      stacked(
        slideShowTab(t, item, setup, captionSettings.enabled, {
          presenter: monitor.presenter,
          field: (
            <MonitorField
              t={t}
              platform={platform}
              value={monitor.target}
              onChange={(target) => setMonitor({ target })}
            />
          ),
        }),
      ),
      recordTab(rc, host),
      stacked(reviewTab(rc)),
      ...(state.isShape || state.mergeable
        ? [
            shapeFormatTab({
              t,
              state,
              enabled: (id) => registry.isEnabled(id, state),
              exec,
              shapes: shapesGallery(rc),
              extraGroups: shapeFormatGroups(
                rc,
                objectTab,
                shapeStyleGroups(t, item, loadStyles, state.hasText),
                effectItems(rc, loadWarpPreviews),
              ),
            }),
          ]
        : []),
      ...(state.isModel3d ? [model3dTab(t, item)] : []),
      ...(state.isZoom ? [zoomTab(t, item, edit?.zoom, run)] : []),
      ...(state.isSmartArt ? smartArtTabs(rc, smartApi, objectTab) : []),
      ...(state.isChart
        ? chartTabs(rc, {
            ...objectTab,
            tr: t,
            load: loadGallery,
            element: chartElement,
            onElement: setChartElement,
            paneOpen: chartFormatOpen,
          })
        : []),
      ...(pictureTools
        ? [
            pictureTab(rc, {
              ...objectTab,
              info: pictureTools.info,
              panels: pictureTools.panels,
              cropping: cropFor !== null && cropFor === selectedId,
              send: (cmd) => void ctrl.run(cmd),
              artistic: async () =>
                (await ctrl.run({ cmd: 'pictureArtisticPreviews', size: 96 }))?.picture?.previews ??
                null,
            }),
          ]
        : []),
      ...(state.hasTable ? [tableDesignTab(rc, tableTab), tableLayoutTab(rc, tableTab)] : []),
      // Equation and embedded object tabs (CORE-UI-008).
      ...slideObjectTabs(
        t,
        item,
        slideObjectContexts(edit?.selection),
        slideEquationTab({
          t,
          ctrl,
          menu: {
            ...equationItem,
            id: 'equation.menu',
            iconName: 'insert.equation',
            size: 'large',
          },
          item: (id, label) => item(id, label, null),
          latex: mathLatex,
          math: edit?.math,
          after: focusMath,
        }),
      ),
      stacked(viewTab(rc, aids, colorMode, openWindows)),
      helpTab(rc, host),
    ];
    return tabsOfMaster(tabs, masterId, t('slideEditor.master.groupTheme'));
  }, [
    t,
    registry,
    platform,
    state,
    tableTools,
    queryResult,
    pickPictureData,
    styleKey,
    loadTableStyles,
    aids,
    colorMode,
    painter,
    panelUsed,
    ribbonContext,
    fontBox,
    sizeBox,
    chartFormatOpen,
    chartElement,
    pictureTools,
    cropFor,
    selectedId,
    ctrl,
    uiLang,
    resizeObject,
    exec,
    edit,
    run,
    loadGallery,
    setup,
    captionSettings.enabled,
    monitor,
    setMonitor,
    loadWarpPreviews,
    loadStyles,
    draw.state,
    draw.handwriting,
    draw.box,
    smartApi,
    masterId,
    openWindows,
    mathLatex,
  ]);

  // Context menus (CORE-UI-003): shape, picture, table, chart, text, thumbnail, empty slide.
  // With the add-ins' commands and the Add-in tab (CORE-ADDIN-001).
  const allRibbonTabs = addins.applyTabs(
    withMediaTabs(ribbonTabs, mediaTools.tabs, selectedClip?.kind === 'video'),
  );
  const listMenu = (kind: 'bullet' | 'number') =>
    listLines(kind === 'bullet' ? BULLETS : NUMBERS, {
      now: edit?.format?.bullet,
      label: (sample) => t('listLibrary.item', { sample }),
      none: t('slideBullets.none'),
      more: t('slideBullets.more'),
      onPick: (bullet) => run({ cmd: 'formatText', format: { kind: 'bullet', bullet } }),
      onMore: () => exec(kind === 'bullet' ? 'format.bulletsDialog' : 'format.numberingDialog'),
    });
  // Commands on no tab (Delete…) keep their entry in the context menus.
  const menuLookup = ribbonMenuLookup(
    [...allRibbonTabs, searchOnlyTab(ribbonContext)],
    registryMenuLookup(
      registry,
      () => state,
      (id) => commandLabel(i18n, id),
      (id) => exec(id),
    ),
  );
  /** The small toolbar: over selected text, or over the menu of a shape. */
  const [mini, setMini] = useState<{ x: number; y: number; shape?: boolean } | null>(null);
  const menuClosed = () => {
    // A click in the bar closes the menu only.
    if (!document.querySelector('[data-testid="mini-toolbar"]:hover')) setMini(null);
  };
  const resolveSlideMenu = (m: SlideMenu) => {
    const onLink = !!linkOf(m.action);
    const onTabs = allRibbonTabs.flatMap((tb) => tb.groups.flatMap((g) => g.items));
    const layout = onTabs.find((i) => i.id === 'slide.layout');
    const diagrams = onTabs.find((i) => i.menu?.[0]?.id.startsWith('format.toSmartArt.'));
    const lookup = withSubmenus(menuLookup, {
      name: (id) => t(`contextMenu.${id.replace('.', '_')}`),
      icon: (n) => (hasIcon(n) ? <Icon name={n} size={16} /> : undefined),
      layout: layout ? { label: layout.label, items: layout.menu ?? [] } : null,
      diagrams: diagrams ? { label: diagrams.label, items: diagrams.menu ?? [] } : null,
      lists: { bullets: listMenu('bullet'), numbering: listMenu('number') },
      chartPart: t('contextMenu.chart_formatPart', {
        part: state.chartElements
          ? chartElementName(chartElement, state.chartElements, t)
          : t('chartFormat.element.chartArea'),
      }),
    });
    const plain = resolveMenu(slideMenuSpec(m.context, m.action, current, count), (id) => {
      const e = lookup(id);
      return e && id === 'insert.link' && onLink ? { ...e, label: t('docLink.edit') } : e;
    });
    const lines = withPasteOptions(plain, m.offer ?? null, {
      heading: t('contextMenu.pasteHeading'),
      name: (c) => t(`pasteOptions.slide.${c}`),
      icon: (name, size) => <Icon name={name} size={size} />,
      onPick: (c) => void pasteSpecialAs(c, m.offer?.clip ?? null).catch(fail),
    });
    // Synonyms of the word at the caret of the edited text (CORE-THES-001).
    const synonyms =
      m.context === 'text' && editing
        ? thesaurusMenuEntry(
            thesMenu.state,
            (key, o) => t(key, o ?? {}),
            (text, word) => {
              void slideReplaceWord((c) => ctrl.run(c), word, text);
            },
            () => exec('review.thesaurus'),
          )
        : null;
    return withAccessKeys(
      synonyms ? [...lines, { separator: true } as const, { ...synonyms, accessKey: 'y' }] : lines,
      SLIDE_MENU_KEYS,
    );
  };
  const slideMenu = useContextMenu<SlideMenu>(
    t('contextMenu.label'),
    resolveSlideMenu,
    menuClosed,
    menuSearch([...allRibbonTabs, searchOnlyTab(ribbonContext)], {
      placeholder: t('contextMenu.search'),
      noResults: t('commandSearch.noResults'),
    }),
  );
  /** What the clipboard offers here. A browser would ask before it lets the system's be read, so
   *  there only the copy of this presentation counts. */
  const pasteOffer = async (): Promise<SlidePasteOffer | null> => {
    const read = platform.clipboard.direct
      ? ctrl.clipboardForPaste(() =>
          Promise.resolve()
            .then(() => platform.clipboard.read?.())
            .catch(() => undefined),
        )
      : Promise.resolve(null);
    const late = new Promise<undefined>((done) => setTimeout(() => done(undefined), 150));
    const clip = await Promise.race([read, late]).catch(() => undefined);
    return clip === undefined ? null : { choices: pasteWays(ctrl, clip), clip };
  };
  /** The menu of the slide panel: only slides are pasted there. */
  const openThumbMenu = async (at: { x: number; y: number }) => {
    const found = await pasteOffer();
    const { clip } = found ?? {};
    const offer =
      clip && !isOwnCopy(ctrl, clip)
        ? clip.slides
          ? found
          : null
        : ctrl.last?.clip === 'slides'
          ? found
          : null;
    slideMenu.open({ ...at, context: 'thumbnail', offer });
  };
  /** Opens a menu; the text menu of an edited text first looks the word at the caret up. */
  const openSlideMenu = async (m: SlideMenu, word?: string | null) => {
    thesMenu.prepare(
      m.context === 'text' && editing ? (word ?? slideWordAtCaret(edit)?.word) : null,
    );
    const action = (await ctrl.run({ cmd: 'actionInfo' }))?.action;
    slideMenu.open({ ...m, action, offer: editing ? null : await pasteOffer() });
    if (m.context === 'shape') setMini({ x: m.x, y: m.y, shape: true });
  };
  useEffect(() => {
    ribbonTabsRef.current = allRibbonTabs;
    slideMenuOpen.current = (m) => void openSlideMenu(m);
  });
  const latestEdit = useRef(edit);
  useEffect(() => {
    latestEdit.current = edit;
  }, [edit]);
  /** Right click on the slide: select what is under the pointer, then its menu. */
  const onSlideContextMenu = async (e: ReactMouseEvent) => {
    e.preventDefault();
    if (e.timeStamp - keyMenuAt.current < 600) return;
    const at = { x: e.clientX, y: e.clientY };
    setMini(null);
    const cur = latestEdit.current;
    if (editing && cur) {
      // The text area has the caret the right click placed (the engine hears of it later).
      const ta = e.target instanceof HTMLTextAreaElement ? e.target : null;
      const word = ta ? wordInText(ta.value, ta.selectionStart, ta.selectionEnd)?.word : undefined;
      const te = cur.textEdit;
      if (ta && te) {
        const [start, end] = [ta.selectionStart, ta.selectionEnd];
        await ctrl.run({ cmd: 'textSelect', id: te.id, start, end, cell: te.cell });
      }
      await openSlideMenu({ ...at, context: slideMenuContext(cur) }, word);
      return;
    }
    const box = slideRef.current?.getBoundingClientRect();
    const size = info?.pages[shown] ?? slideSize;
    if (!box || box.width === 0) return;
    const x = ((e.clientX - box.left) / box.width) * size.width;
    const y = ((e.clientY - box.top) / box.height) * size.height;
    const h = await ctrl.run({ cmd: 'hitTest', x, y });
    const hits = h?.hits ?? [];
    const selected = new Set((cur?.selection ?? []).map((s) => s.id));
    let r = h;
    if (hits.length === 0) r = await ctrl.run({ cmd: 'select', ids: [] });
    else if (!hits.some((id) => selected.has(id))) r = await ctrl.run({ cmd: 'click', x, y });
    if (r) await openSlideMenu({ ...at, context: slideMenuContext(r) });
  };

  // Mini toolbar over text selected with the mouse in a shape (CORE-UI-003).
  const homeItems = new Map<string, RibbonItem>(
    ribbonTabs.flatMap((tb) =>
      tb.groups.flatMap((g) =>
        g.items.flatMap((i) => (i.menuOnly ? (i.menu ?? []) : [i])).map((i) => [i.id, i] as const),
      ),
    ),
  );
  const miniBox = (id: string, render: ReactNode): RibbonItem => ({
    id,
    label: id,
    onSelect: () => {},
    render,
  });
  const miniItems = [
    ...(mini
      ? [
          miniBox('format.fontName', fontBox('mini-font-family')),
          miniBox('format.fontSize', sizeBox('mini-font-size')),
        ]
      : []),
    ...SLIDE_MINI.flatMap((id) => {
      const it = homeItems.get(id);
      return it && !it.render ? [it] : [];
    }),
  ];
  const onTextSelectEnd = (at: { x: number; y: number }) => {
    void ctrl.idle().then(() => {
      const te = latestEdit.current?.textEdit;
      if (te && te.start !== te.end) setMini(at);
    });
  };

  const revision = (i: number) => epoch * 1_000_000 + (revs[i] ?? 0);
  const canvas = (index: number, width: number, className?: string) => (
    <SlideCanvas
      engine={engine}
      glyphs={glyphs}
      images={images}
      index={index}
      slide={info?.pages[index] ?? slideSize}
      width={width}
      revision={revision(index)}
      className={className}
      label={t('slideEditor.slideOf', { n: index + 1, total: count })}
      colorMode={view === 'show' || view === 'presenter' ? 'color' : colorMode}
    />
  );

  const mediaLabels = {
    play: t('slideEditor.playMedia'),
    stop: t('slideEditor.stopMedia'),
    unsupported: t('slideEditor.mediaUnsupported'),
  };
  const showStage = (width: number) => (
    <ShowStage
      engine={engine}
      glyphs={glyphs}
      images={images}
      cache={showCache}
      mediaControls={setup.mediaControls !== false}
      pos={pos}
      from={pos.from}
      slide={info?.pages[pos.slide] ?? slideSize}
      width={width}
      onIdle={onShowIdle}
      label={t('slideEditor.slideOf', { n: pos.slide + 1, total: count })}
      mediaLabels={mediaLabels}
      still={showRun.still}
      onLink={
        view === 'show' || view === 'presenter' || view === 'reading' ? followLink : undefined
      }
      narration={setup.narration && !recording}
    />
  );
  /** The show's slide with the presenter tools over it. */
  const surface = (width: number) => {
    const page = info?.pages[pos.slide] ?? slideSize;
    const height = page.width > 0 ? Math.round((width * page.height) / page.width) : 0;
    const cover = black ? 'black' : white ? 'white' : 'none';
    return (
      <ShowSurface
        width={width}
        height={height}
        slide={page}
        index={pos.slide}
        tool={tool}
        onTool={setTool}
        ink={ink}
        onInk={() => setInkRev((n) => n + 1)}
        zoom={zoom}
        onZoom={setZoom}
        cover={cover}
        onCover={(c) => {
          const next = toggleCover(cover, c);
          setBlack(next === 'black');
          setWhite(next === 'white');
        }}
        onGrid={() => setGridOpen(true)}
        penColor={setup.penColor}
        inkShown={inkVisible}
      >
        {showStage(width)}
      </ShowSurface>
    );
  };
  /** A show browsed in the window has a scroll bar through its slides, unless turned off. */
  const browseBar = setup.showType === 'browse' && setup.scrollbar && count > 0;
  const linkPrompt = (
    <ShowLinkPrompt
      ask={linkAsk?.policy ?? null}
      notice={linkNotice}
      onOpen={openAskedLink}
      onCancel={() => setLinkAsk(null)}
      onDismiss={() => setLinkNotice(null)}
    />
  );
  const showMenuHost = (): ShowMenuHost => ({
    first: showAt === 0 && pos.click === 0,
    onMove: moveShow,
    onLastViewed: viewed.last === null ? null : () => gotoShow(viewed.last ?? 0),
    onGrid: () => setGridOpen(true),
    zoomed: zoom.scale > 1,
    onZoom: () => (zoom.scale > 1 ? setZoom(NO_ZOOM) : setTool('zoom')),
    customShows: (customShows ?? []).map((s) => ({
      name: s.name,
      onStart: () => startShow(0, view === 'presenter', { custom: s.id }),
    })),
    onPresenter: view === 'show' ? () => setView('presenter') : null,
    cover: black ? 'black' : white ? 'white' : 'none',
    onCover: (c) => {
      const next = toggleCover(black ? 'black' : white ? 'white' : 'none', c);
      setBlack(next === 'black');
      setWhite(next === 'white');
    },
    inkShown,
    onInkShown: () => setInkShown((v) => !v),
    hasInk: ink.strokes(pos.slide).length > 0,
    onClearInk: () => {
      ink.clear(pos.slide);
      setInkRev((n) => n + 1);
    },
    tool,
    onTool: (k) => {
      setPointerHidden(false);
      setTool(k);
    },
    paused:
      setup.useTimings && showCache.peek(pos.slide)?.transition?.advanceAfterMs ? autoPaused : null,
    onPause: pauseShow,
    onKeys: () => setShowKeysOpen(true),
    onEnd: endShow,
  });
  /** A right click in the show opens its menu; a kiosk has none. */
  const openShowMenu = (e: ReactMouseEvent) => {
    e.preventDefault();
    if (!kioskOn) setShowMenuAt({ x: e.clientX, y: e.clientY });
  };
  const showOverlays = (
    <>
      {gridOpen && (
        <SlideGrid
          order={showRun.order}
          at={pos.at ?? 0}
          thumb={(s, w) => canvas(s, w)}
          onPick={gotoShow}
          onClose={() => setGridOpen(false)}
        />
      )}
      {clock && (
        <RehearsalBar
          slideMs={clock.current(now)}
          totalMs={clock.total(now)}
          paused={clock.paused}
          onNext={() => moveShow('next')}
          onPause={() => {
            if (clock.paused) clock.resume(Date.now());
            else clock.pause(Date.now());
            setNow(Date.now());
          }}
          onRepeat={() => {
            clock.repeat(Date.now());
            setNow(Date.now());
          }}
        />
      )}
      {rec && (
        <RecordingBar
          state={rec.recorder.state}
          slideMs={rec.recorder.elapsed()}
          totalMs={rec.total.total(now)}
          notice={rec.notice}
          onPause={() => {
            const r = rec.recorder;
            if (r.state === 'paused') {
              r.resume();
              rec.total.resume(Date.now());
            } else {
              r.pause();
              rec.total.pause(Date.now());
            }
            setRecRev((n) => n + 1);
            setNow(Date.now());
          }}
          onRestart={() => {
            rec.recorder.restartSlide();
            ink.clear(pos.slide);
            setInkRev((n) => n + 1);
            setNow(Date.now());
          }}
          onStop={endShow}
        />
      )}
      {rec?.session?.video && <CameraPreview session={rec.session} corner={rec.opts.corner} />}
      {captionSettings.enabled && <CaptionOverlay captions={captions} settings={captionSettings} />}
      {linkPrompt}
      {showKeysOpen && <ShowKeysPanel onClose={() => setShowKeysOpen(false)} />}
      <ShowMenu
        at={showMenuAt}
        host={showMenuHost}
        kiosk={kioskOn}
        onClose={() => setShowMenuAt(null)}
      />
    </>
  );

  const shown = Math.min(current, Math.max(0, count - 1));
  // Section headers (SLIDE-VIEW-001) before their slides; collapsed sections hide them.
  const entries = paneEntries(count, edit?.sections);
  const sectionHeader = (k: number, sec: NonNullable<SlideEditResult['sections']>[number]) => (
    <SectionHeader
      key={`s${sec.id}`}
      section={sec}
      index={k}
      collapsed={!!sec.collapsed}
      current={state.section === k}
      onToggle={() => run({ cmd: 'collapseSections', ids: foldToggled(edit?.sections, sec.id) })}
      onPick={() => {
        setSectionPick(sec.count > 0 ? null : k);
        if (sec.count > 0) goTo(sec.first);
      }}
      onRename={() => {
        setSectionPick(k);
        setSectionRename(true);
      }}
      onMenu={(at) => {
        setSectionPick(k);
        slideMenu.open({ ...at, context: 'section' });
      }}
    />
  );
  const thumbs = (
    <nav
      className={styles.thumbs}
      aria-label={t('slideEditor.thumbnails')}
      data-slide-thumbs
      ref={thumbsEl}
      onFocus={() => setPanelUsed(true)}
      onContextMenu={(e) => {
        // Beside or under the slides: the same menu, New Slide first.
        if (e.target !== e.currentTarget || !count) return;
        e.preventDefault();
        void openThumbMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      {entries.map((en) => {
        if (en.kind === 'section') return sectionHeader(en.index, en.section);
        const i = en.index;
        return (
          <button
            key={i}
            type="button"
            draggable
            data-testid={`thumb-${i + 1}`}
            className={`${i === shown ? styles.thumbActive : styles.thumb} ${
              dropOver === i && dragFrom !== null && dragFrom !== i ? styles.thumbDrop : ''
            } ${edit?.masterView?.items[i]?.kind === 'layout' ? masterStyles.thumbLayout : ''}`}
            data-selected={slideSel.length > 1 && slideSel.includes(i) ? 'true' : undefined}
            title={
              edit?.masterView?.items[i] ? masterThumbLabel(t, edit.masterView.items[i]) : undefined
            }
            aria-current={i === shown}
            data-hidden={
              !edit?.masterView && edit?.presenting?.hidden.includes(i) ? 'true' : undefined
            }
            aria-label={thumbLabel(i, outline[i], (k, o) => String(t(k, o)))}
            aria-describedby={`slide-a11y-thumb-${i}`}
            onClick={(e) => {
              // Ctrl+click adds / takes away a slide, Shift+click selects up to it.
              if ((e.ctrlKey || e.metaKey) && !state.masterView) {
                const now = slideSel.length > 1 ? slideSel : [shown];
                const next = now.includes(i) ? now.filter((x) => x !== i) : [...now, i];
                setSlideSel(next.length > 1 ? next : []);
                slideAnchor.current = i;
                if (next.includes(i)) goTo(i);
                else if (next.length) goTo(next[next.length - 1]!);
                return;
              }
              if (e.shiftKey && !state.masterView) {
                const a = slideSel.length > 1 ? slideAnchor.current : shown;
                slideAnchor.current = a;
                setSlideSel(
                  Array.from({ length: Math.abs(i - a) + 1 }, (_, k) => Math.min(a, i) + k),
                );
                goTo(i);
                return;
              }
              slideAnchor.current = i;
              setSlideSel([]);
              goTo(i);
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              if (e.timeStamp - keyMenuAt.current < 600) return;
              // A right click inside the selection keeps it.
              if (slideSel.length > 1 && slideSel.includes(i)) {
                void openThumbMenu({ x: e.clientX, y: e.clientY });
                return;
              }
              setSlideSel([]);
              if (i !== shown) goTo(i);
              void openThumbMenu({ x: e.clientX, y: e.clientY });
            }}
            onDragStart={(e) => {
              setDragFrom(i);
              e.dataTransfer?.setData('text/plain', String(i));
            }}
            onDragOver={(e) => {
              e.preventDefault();
              setDropOver(i);
            }}
            onDragEnd={() => {
              setDragFrom(null);
              setDropOver(null);
            }}
            onDrop={(e) => {
              e.preventDefault();
              const from = dragFrom ?? Number(e.dataTransfer?.getData('text/plain'));
              setDragFrom(null);
              setDropOver(null);
              if (slideSel.length > 1 && slideSel.includes(from)) {
                // Several slides: they go together, before the slide dropped on.
                if (!slideSel.includes(i)) void moveSlides(i > from ? i + 1 : i);
                return;
              }
              if (Number.isInteger(from) && from !== i) run({ cmd: 'moveSlide', from, to: i });
            }}
          >
            <span className={styles.thumbNo}>{i + 1}</span>
            <ThumbDescription id={`slide-a11y-thumb-${i}`} shapes={outline[i]} />
            {canvas(i, 138)}
            <PeerBadges peers={peersOn.get(i)} />
            {edit?.masterView?.items[i] && (
              <span className={masterStyles.thumbName}>
                {edit.masterView.items[i].name || t('slideEditor.master.unnamed')}
              </span>
            )}
          </button>
        );
      })}
    </nav>
  );

  // Documents keep their size on screen when the system's text size changes.
  useSyncExternalStore(onTextScaleChange, textScale);
  // The slide fits the stage unless the user zoomed (status bar slider).
  const fitted = fit(slideSize, { width: stage.width - 32, height: stage.height - 32 });
  const fitZoom = slideSize.width > 0 ? fitted.width / (slideSize.width * pxPerPt()) : 1;
  const main =
    stageZoom === null
      ? fitted
      : {
          width: Math.round(slideSize.width * pxPerPt() * stageZoom),
          height: Math.round(slideSize.height * pxPerPt() * stageZoom),
        };
  const shownZoom = stageZoom ?? (fitZoom > 0 ? fitZoom : 1);
  const stageHost = useCallback(
    (el: HTMLElement | null) => {
      stageRef(el);
      setStageEl(el);
    },
    [stageRef],
  );
  const zoomStep = (by: number) =>
    setStageZoom(Math.min(4, Math.max(0.1, Math.round((shownZoom + by / 10) * 10) / 10)));
  useEffect(() => {
    zoomBy.current = zoomStep;
  });
  useSlideWheel(stageEl, {
    turn: (by) => {
      const to = Math.max(0, Math.min(count - 1, shown + by));
      if (count > 0 && to !== shown) goTo(to);
    },
    zoom: zoomStep,
  });
  const uiLanguage = t(`spell.lang.${i18n.language}`, { defaultValue: i18n.language });
  // Status bar texts (also the current values in its "customise" checklist).
  const statusValues: Record<string, string | undefined> = {
    slide: count > 0 ? t('slideEditor.slideOf', { n: shown + 1, total: count }) : undefined,
    language: uiLanguage,
    notes: notesShown ? t('statusBar.on') : t('statusBar.off'),
    comments: commentsOpen ? t('statusBar.on') : t('statusBar.off'),
    zoom: `${Math.round(shownZoom * 100)}%`,
  };
  const elapsed = formatElapsed(now - startedAt);
  const nextInOrder = showRun.order[(pos.at ?? 0) + 1];
  const message = error
    ? t('slideEditor.error', { message: engineErrorText(t, error) ?? error })
    : refused
      ? (engineErrorText(t, refused) ?? t('slideEditor.refused', { code: refused }))
      : status;

  return (
    <BlueFluentProvider
      app="slide"
      mode={theme}
      className={`bo-root ${styles.root}`}
      data-theme={theme}
      data-app="slide"
      data-pointer-hidden={
        pointerHidden && (view === 'show' || view === 'presenter') ? 'true' : undefined
      }
      data-auto-paused={autoPaused ? 'true' : undefined}
    >
      {view !== 'show' && view !== 'presenter' && (
        <TitleBar
          app="slide"
          appName={t('app.slide')}
          // Nothing to say of a new deck before its first change: it is not on disk.
          docName={newDeck ? deckBase(fileName) : fileName}
          saveState={
            state.hasDeck && fileName && (unsaved || !newDeck)
              ? unsaved
                ? 'unsaved'
                : 'saved'
              : null
          }
          saveLabel={t(
            recovered ? 'titleBar.recovered' : unsaved ? 'titleBar.unsaved' : 'titleBar.saved',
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
                  allRibbonTabs,
                  scriptBindings.quickAccess.map((sc) => ({
                    id: `script.run.${sc.id}`,
                    icon: 'script.run',
                    label: t('script.runBound', { name: sc.name }),
                    shortcut: sc.shortcut,
                    enabled: count > 0,
                    onSelect: () => exec(`script.run.${sc.id}`),
                  })),
                )
          }
        />
      )}
      {picture.dialogs}
      {altText && (
        <AltTextDialog
          shape={altText}
          onClose={() => setAltText(null)}
          onSave={(p) => run({ cmd: 'setShapeProps', ...p })}
        />
      )}
      {objects.dialogs}
      {mediaTools.dialogs}
      {slideMenu.element}
      {mini?.shape && (
        <MiniToolbar
          x={mini.x}
          y={mini.y}
          items={shapeBarItems(ribbonTabs)}
          label={t('contextMenu.quickBar')}
          overMenu
          onClose={() => setMini(null)}
        />
      )}
      {mini && !mini.shape && miniItems.length > 0 && !slideMenu.menu && editing && (
        <MiniToolbar
          x={mini.x}
          y={mini.y}
          items={miniItems}
          label={t('miniToolbar.label')}
          onClose={() => setMini(null)}
        />
      )}
      {shortcuts.element}
      {tablePick && (
        <TableSizePicker
          anchor={tablePick}
          onClose={() => setTablePick(null)}
          onDraw={() => {
            setTablePick(null);
            tableTools.setTool('draw');
          }}
          onSheet={() => {
            setTablePick(null);
            exec('object.insert');
          }}
          onPick={(rows, cols) => {
            const { placeholder } = tablePick;
            setTablePick(null);
            focusStage();
            typedAhead.current = '';
            void insertInto('table', placeholder, () =>
              ctrl.run({ cmd: 'insertTable', rows, cols }),
            ).then(async () => {
              // The caret goes into the first cell.
              const b = ctrl.last?.selection[0];
              if (b?.kind !== 'table') {
                typedAhead.current = null;
                replayAhead();
                return;
              }
              const { cx, cy, w, h } = b.rect;
              const r = await ctrl.run({
                cmd: 'cellTextHit',
                x: cx - w / 2 + 2,
                y: cy - h / 2 + 2,
              });
              if (r?.textEdit?.cell) startCellEdit(r.textEdit);
              typedAhead.current = null;
              replayAhead();
            });
          }}
        />
      )}
      {fontDialog && (
        <FontDialog
          initial={fontDialog}
          fonts={FONTS}
          onClose={() => setFontDialog(null)}
          onApply={(changes) => {
            setFontDialog(null);
            void runAsOne(changes.map((format): SlideCommand => ({ cmd: 'formatText', format })))
              .then(() => refocusText())
              .catch(fail);
          }}
        />
      )}
      {paragraphOpen && (
        <ParagraphDialog
          format={edit?.format}
          onClose={() => setParagraphOpen(false)}
          onApply={(changes) => {
            setParagraphOpen(false);
            void runAsOne(changes.map((format): SlideCommand => ({ cmd: 'formatText', format })))
              .then(() => refocusText())
              .catch(fail);
          }}
        />
      )}
      {bulletsDialog && (
        <BulletsDialog
          tab={bulletsDialog}
          bullet={edit?.format.bullet}
          palette={loadPalette}
          pickPicture={pickPictureData}
          onClose={() => setBulletsDialog(null)}
          onApply={(bullet) => {
            setBulletsDialog(null);
            run({ cmd: 'formatText', format: { kind: 'bullet', bullet } });
            refocusText();
          }}
        />
      )}
      <ViewDialogs
        tools={viewTools}
        zoom={{ set: stageZoom, shown: shownZoom }}
        onZoom={setStageZoom}
        aids={aids}
        toggle={toggleAid}
      />
      <MoreColorsHost t={t} />
      <TableDialogs tools={tableTools} table={edit?.tableFormat} run={run} />
      {replaceFonts && (
        <ReplaceFontsDialog
          fonts={FONTS}
          current={edit?.format.font ?? null}
          query={queryResult}
          onReplace={(from, to) => ctrl.run({ cmd: 'replaceFont', from, to }).catch(fail)}
          onClose={() => setReplaceFonts(false)}
        />
      )}
      {pasteSpecial && (
        <PasteSpecialDialog
          choices={pasteSpecial.choices}
          onClose={() => setPasteSpecial(null)}
          onPaste={(c) => {
            const clip = pasteSpecial.clip;
            setPasteSpecial(null);
            void pasteSpecialAs(c, clip).catch(fail);
          }}
        />
      )}
      {hfDialog && (
        <HeaderFooterDialog
          initial={hfDialog}
          today={new Date().toLocaleDateString(i18n.language)}
          onClose={() => setHfDialog(null)}
          onApply={(spec, all) => {
            setHfDialog(null);
            run(
              all
                ? { cmd: 'headerFooter', spec, all: true }
                : { cmd: 'headerFooter', spec, slides: selectedSlides() },
            );
          }}
        />
      )}
      <FindReplaceDialog
        onSearch={(f) => keyMemory.searched(f)}
        mode={findMode}
        onClose={() => setFindMode(null)}
        run={(c) => ctrl.run(c)}
        count={count}
        current={current}
        onError={fail}
      />
      {ribbonCustom.element}
      {addins.element}
      <CommandSearch
        tabs={searchOpen ? [...allRibbonTabs, searchOnlyTab(ribbonContext)] : allRibbonTabs}
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        labels={{
          title: t('commandSearch.title'),
          placeholder: t('commandSearch.placeholder'),
          noResults: t('commandSearch.noResults'),
        }}
      />
      {view !== 'show' && view !== 'presenter' && (
        <Ribbon
          tabs={allRibbonTabs}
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
          // Contextual tabs come and go with the selection; the ribbon falls back by itself.
          value={ribbonTab}
          onValueChange={setRibbonTab}
        />
      )}
      {ribbonCustom.below && view !== 'show' && view !== 'presenter' && (
        <QuickAccessBar
          below
          label={ribbonCustom.qatLabel}
          items={ribbonCustom.quickAccess(allRibbonTabs)}
        />
      )}
      <FileBackstage
        app="slide"
        open={backstage}
        onClose={closeBackstage}
        commands={backstageCommands}
        hasDocument={state.hasDeck}
        fileName={fileName}
        variant={info?.variant}
        macros={info?.macros}
        properties={docProperties}
        facts={[{ id: 'slides', value: count }]}
        check={{ inspect: slideCheckBridge(runResult).inspect, open: setCheckOpen }}
        copies={recovery.copies}
        shell={platform.shell}
        openPath={
          platform.files.openPath
            ? (path) =>
                void platform.files.openPath?.(path).then(
                  async (f) => {
                    if (await mayLeave()) await load(f.bytes, f.name, undefined, false, f.path);
                  },
                  (e: unknown) => fail(e),
                )
            : undefined
        }
        odf={organizationOdf(platform.policy, 'slide')}
        onSaveAs={(ext) => void saveAsTypeChosen(ext)}
        place={place}
        onTemplate={(id, name) => void startFromTheme(id, name).catch(fail)}
        initialPage={printOpen ? 'print' : undefined}
        printPage={
          engine.printPdf &&
          engine.printPreview && (
            <PrintPanel
              app="slide"
              host={{
                printPdf: engine.printPdf.bind(engine),
                printPreview: engine.printPreview.bind(engine),
                getGlyphOutlines: engine.getGlyphOutlines.bind(engine),
                getMedia: engine.getMedia.bind(engine),
              }}
              initial={{ current, selected: selectedSlides() }}
              allowSelection
              revision={revs.reduce((a, b) => a + b, epoch * 1_000_000)}
              setup={{
                label: t('print.slide.headerFooter'),
                onOpen: () => {
                  closeBackstage();
                  exec('insert.headerFooter');
                },
              }}
              service={platform.print}
              onPrinted={() => notePrinted(docProperties)}
              title={fileName.replace(/\.pptx$/i, '') || t('slideEditor.untitled')}
              onClose={closeBackstage}
              fail={fail}
            />
          )
        }
      />
      <SaveAsTypeDialog
        open={saveAsType}
        app="slide"
        current={info?.variant}
        macros={info?.macros}
        odf={organizationOdf(platform.policy, 'slide')}
        preferred={saveAsPreferred}
        onCancel={() => {
          setSaveAsType(false);
          setSaveAsPreferred(undefined);
        }}
        onConfirm={(ext) => {
          setSaveAsType(false);
          setSaveAsPreferred(undefined);
          void saveAsTypeChosen(ext);
        }}
      />
      {view === 'normal' && recovery.bar}
      {macroBanner && view === 'normal' && (
        <MacroBanner
          inline
          onView={showMacros}
          signatureDropped={!!info?.vbaSignatureDropped}
          onDismiss={() => setMacroBanner(false)}
        />
      )}
      {signedNotice && view === 'normal' && (
        <div className={styles.macroBar} role="status" data-testid="signed-notice">
          <span>{t('sign.signedFile')}</span>
          <button type="button" onClick={() => setSignedNotice(false)}>
            {t('security.dismiss')}
          </button>
        </div>
      )}
      {lostNotice.length > 0 && view === 'normal' && (
        <div className={styles.macroBar} role="status" data-testid="lost-notice">
          <span>{lostText(lostNotice, t)}</span>
          <button type="button" onClick={() => setLostNotice([])}>
            {t('security.dismiss')}
          </button>
        </div>
      )}
      {view === 'normal' && <FileProtectionUi app="slide" p={protection} name={fileName} />}
      {passwordPrompt && (
        <PasswordDialog
          name={passwordPrompt.name}
          wrong={passwordPrompt.wrong}
          onSubmit={(pw) => {
            const p = passwordPrompt;
            setPasswordPrompt(null);
            void load(p.bytes, p.name, pw, false, p.path).catch(fail);
          }}
          onCancel={() => setPasswordPrompt(null)}
        />
      )}
      {savePassword && (
        <SavePasswordPanel
          onSet={(password) => {
            run({ cmd: 'setSavePassword', password });
            setStatus(password ? t('security.passwordSet') : t('security.passwordRemoved'));
          }}
          onClose={() => setSavePassword(false)}
        />
      )}
      {view === 'normal' && (
        <div className={styles.normal}>
          {thumbs}
          <div
            className={styles.center}
            onFocus={() => setPanelUsed(false)}
            onPointerDown={() => setPanelUsed(false)}
          >
            <div className={styles.stageRow}>
              <div
                className={styles.stage}
                ref={stageHost}
                data-testid="slide-stage"
                data-zoomed={stageZoom === null ? undefined : 'true'}
              >
                {count > 0 ? (
                  <div
                    className={styles.slideWrap}
                    ref={slideRef}
                    tabIndex={-1}
                    // A ring only for who comes here with F6: else the selection shows the focus.
                    onKeyUp={(e) => {
                      if (e.key === 'F6' && e.target === e.currentTarget)
                        e.currentTarget.dataset.focusRing = '';
                    }}
                    onBlur={(e) => {
                      if (e.target === e.currentTarget) delete e.currentTarget.dataset.focusRing;
                    }}
                    style={{ width: main.width, height: main.height }}
                    onContextMenu={(e) => void onSlideContextMenu(e)}
                    onPointerDown={() => setMini(null)}
                  >
                    {aids.ruler && (
                      <>
                        <SlideRuler
                          axis="h"
                          length={main.width}
                          points={(info?.pages[shown] ?? slideSize).width}
                          lang={i18n.language}
                        />
                        <SlideRuler
                          axis="v"
                          length={main.height}
                          points={(info?.pages[shown] ?? slideSize).height}
                          lang={i18n.language}
                        />
                      </>
                    )}
                    {canvas(shown, main.width, styles.mainSlide)}
                    <SlideStageMirror
                      index={shown}
                      shapes={outline[shown]}
                      selection={edit?.selection ?? []}
                    />
                    {asYouType && !state.masterView && (
                      <SlideSpellLayer
                        engine={engine}
                        controller={ctrl}
                        container={slideRef}
                        slide={shown}
                        size={info?.pages[shown] ?? slideSize}
                        width={main.width}
                        marks={spelling.marks}
                        covers={covers}
                        onChanged={spelling.refresh}
                        menuTail={() =>
                          resolveMenu(slideMenuSpec('text', null, current, count), menuLookup)
                        }
                      />
                    )}
                    <SlideOverlay
                      slide={info?.pages[shown] ?? slideSize}
                      index={shown}
                      width={main.width}
                      edit={edit}
                      preview={preview}
                      controller={ctrl}
                      editing={editing}
                      onStartEdit={(shape, at, sel) => startEdit(shape, at, sel && { sel })}
                      onPress={(on) => {
                        // Undo / Redo waiting for the press before this one: this one does not
                        // overtake them.
                        for (let e = keysAhead.current[0]; on && e; e = keysAhead.current[0]) {
                          const id = registry.match(e)?.id;
                          if (id !== 'edit.undo' && id !== 'edit.redo') break;
                          keysAhead.current.shift();
                          exec(id);
                        }
                        const keys = typedAhead.current;
                        typedAhead.current = on ? '' : null;
                        // Typed while a shape was being selected: into its text.
                        const one = ctrl.last?.selection.length === 1 && ctrl.last.selection[0];
                        if (!on && keys && one && one.kind === 'shape' && one.editableText)
                          startEdit(one, undefined, { insert: keys });
                        else if (!on && keys && ctrl.last?.selection.length === 0) {
                          // The press hit nothing: the shortcuts go after these keys as well.
                          if (typeIntoEmpty(keys)) return;
                        }
                        if (!on) replayAhead();
                      }}
                      onClicked={smartClicked}
                      onExitEdit={exitEdit}
                      onTextShortcut={textShortcut}
                      covers={covers}
                      inputLanguage={inputLanguage}
                      onPromptInsert={drawing || painter ? undefined : promptInsert}
                      onNextPlaceholder={() => void nextPlaceholder().catch(fail)}
                      onTextSelectEnd={onTextSelectEnd}
                      label={t('slideEditor.editor')}
                      editorLabel={t('slideEditor.textEditor')}
                      adjustLabel={t('slideEditor.adjustHandle')}
                      connectorLabel={t('slideEditor.connectorEnd')}
                      onStartCellEdit={startCellEdit}
                      drawing={drawing ? drawing.kind : null}
                      onDraw={(rect) => {
                        const d = drawing;
                        setDrawing(null);
                        setStatus('');
                        if (!d) return;
                        run(
                          d.kind === 'text'
                            ? { cmd: 'insertTextBox', text: '', rect }
                            : { cmd: 'insertShape', preset: d.preset, rect },
                        );
                        focusStage();
                      }}
                      painting={!!painter}
                      onPaint={() => {
                        if (!painter?.sticky) setPainter(null);
                        run({ cmd: 'pasteFormat' });
                      }}
                      grid={{
                        show: aids.grid,
                        step: viewTools.grid.spacing,
                        snap: viewTools.grid.snap,
                        smart: viewTools.grid.smart,
                      }}
                      guides={
                        aids.guides
                          ? (viewTools.guides ?? {
                              x: [(info?.pages[shown] ?? slideSize).width / 2],
                              y: [(info?.pages[shown] ?? slideSize).height / 2],
                            })
                          : null
                      }
                      onGuideMove={(axis, index, to) => {
                        const sz = info?.pages[shown] ?? slideSize;
                        // One vertical and one horizontal through the middle until moved.
                        const cur = viewTools.guides ?? { x: [sz.width / 2], y: [sz.height / 2] };
                        const list = [...cur[axis]];
                        if (to === null) list.splice(index, 1);
                        else list[index] = to;
                        viewTools.setGuides({ ...cur, [axis]: list });
                      }}
                      guideLabel={(pt) => {
                        const u = rulerUnit(i18n.language);
                        const v = (Math.abs(pt) / u.pt).toLocaleString(i18n.language, {
                          maximumFractionDigits: 2,
                        });
                        return t(u.pt === 72 ? 'slideFeel.guideIn' : 'slideFeel.guideCm', {
                          value: v,
                        });
                      }}
                      onActivateObject={() => void objectHub.activate()}
                      onEditEquation={enterEquation}
                      onLeaveEquation={leaveEquation}
                      peers={peers
                        .filter((p) => p.slide === shown && !p.slideOnly)
                        .map((p) => {
                          const name = p.name || t('collab.anonymous');
                          return { ...p, name, label: t('collab.selected', { name }) };
                        })}
                    />
                    {lineTool && (
                      <DrawLayer
                        tool={lineTool}
                        slide={info?.pages[shown] ?? slideSize}
                        width={main.width}
                        label={t('slideView.draw.layer')}
                        onDone={(cmd) => {
                          setLineTool(null);
                          setStatus('');
                          if (cmd) run(cmd);
                          focusStage();
                        }}
                      />
                    )}
                    {commentTools.markup && edit?.slide === shown && (
                      <CommentMarkers
                        threads={edit.comments ?? []}
                        edit={edit}
                        scale={main.width / (slideSize.width || 1)}
                        active={commentTools.active}
                        onPick={(id) => {
                          commentTools.setActive(id);
                          setCommentsOpen(true);
                        }}
                      />
                    )}
                    <HandoutSlots
                      info={edit?.pageMaster}
                      scale={main.width / (slideSize.width || 1)}
                    />
                    {nodeEdit && edit?.slide === shown && (
                      <SmartArtNodeEditor
                        key={`${nodeEdit.id}:${nodeEdit.node}`}
                        node={nodeEdit}
                        scale={main.width / (slideSize.width || 1)}
                        label={t('slideEditor.smartart.nodeEditor')}
                        onDone={endNodeEdit}
                      />
                    )}
                    {state.isSmartArt &&
                      smartFrame &&
                      edit?.slide === shown &&
                      (() => {
                        // The selected diagram: the arrow on its frame (text pane) and the live
                        // preview of a gallery choice over it (CORE-SMART-004).
                        const sc = main.width / (slideSize.width || 1);
                        const box = {
                          left: (smartFrame.cx - smartFrame.w / 2) * sc,
                          top: (smartFrame.cy - smartFrame.h / 2) * sc,
                          width: smartFrame.w * sc,
                          height: smartFrame.h * sc,
                        };
                        const nb =
                          smartNodeBox && smartNodeBox.id === smartId
                            ? {
                                left: smartNodeBox.x * sc,
                                top: smartNodeBox.y * sc,
                                width: smartNodeBox.w * sc,
                                height: smartNodeBox.h * sc,
                              }
                            : null;
                        return (
                          <>
                            <SmartArtSelection
                              frame={box}
                              node={smartPreview ? null : nb}
                              nodeIndex={smartNode}
                            />
                            {smartPreview && <SmartArtLivePreview svg={smartPreview} style={box} />}
                            <SmartArtPaneToggle
                              open={smartPane}
                              label={t('slideEditor.smartart.pane.toggle')}
                              style={{ left: box.left, top: box.top + box.height / 2 }}
                              onToggle={() => setSmartPane((v) => !v)}
                            />
                          </>
                        );
                      })()}
                    {edit?.slide === shown &&
                      ((edit.tableGrids?.length ?? 0) > 0 || tableTools.tool === 'draw') && (
                        <TableLines
                          slide={info?.pages[shown] ?? slideSize}
                          width={main.width}
                          edit={edit}
                          tools={tableTools}
                          run={run}
                          labels={{
                            draw: t('slideTable.drawHint'),
                            erase: t('slideTable.eraseHint'),
                          }}
                        />
                      )}
                    {transparentFor !== null &&
                      transparentFor === selectedId &&
                      edit?.slide === shown && (
                        <TransparentColorPicker
                          scale={main.width / (info?.pages[shown] ?? slideSize).width}
                          run={(cmd) => ctrl.run(cmd)}
                          onExit={() => setTransparentFor(null)}
                          label={t('slideMenus.transparentColor')}
                        />
                      )}
                    {stagePreview?.slide === shown && (
                      <StagePreview
                        key={stagePreview.run}
                        engine={engine}
                        glyphs={glyphs}
                        images={images}
                        request={stagePreview}
                        slide={info?.pages[shown] ?? slideSize}
                        width={main.width}
                        label={t('slideEditor.preview')}
                        onEnd={() => setStagePreview(null)}
                      />
                    )}
                    {cropFor !== null && cropFor === selectedId && edit?.slide === shown && (
                      <CropOverlay
                        key={cropFor}
                        scale={main.width / (info?.pages[shown] ?? slideSize).width}
                        run={(cmd) => ctrl.run(cmd)}
                        onExit={() => setCropFor(null)}
                        leaveRef={cropLeave}
                        labels={{
                          overlay: t('slideMenus.cropping'),
                          handle: (h) => t(`slideMenus.cropHandle.${h}`),
                        }}
                      />
                    )}
                    {state.editingPoints && edit?.freeform && edit.slide === shown && (
                      <EditPointsOverlay
                        key={edit.freeform.id}
                        slide={info?.pages[shown] ?? slideSize}
                        width={main.width}
                        freeform={edit.freeform}
                        run={runResult}
                        onExit={() => setEditingPoints(false)}
                        labels={{
                          overlay: t('slideEditor.shapeTools.overlay'),
                          point: (n) => t('slideEditor.shapeTools.point', { n }),
                          handle: t('slideEditor.shapeTools.handle'),
                          addHint: t('slideEditor.shapeTools.addHint'),
                          deletePoint: t('slideEditor.shapeTools.deletePoint'),
                          corner: t('slideEditor.shapeTools.corner'),
                          smooth: t('slideEditor.shapeTools.smooth'),
                          symmetric: t('slideEditor.shapeTools.symmetric'),
                          straight: t('slideEditor.shapeTools.straight'),
                          curved: t('slideEditor.shapeTools.curved'),
                        }}
                      />
                    )}
                    {edit?.slide === shown &&
                      (pathDraw ||
                        ((paneOpen || ribbonTab === 'animations') &&
                          (edit.animations ?? []).some(
                            (a) => a.path && edit.selection.some((x) => x.id === a.shapeId),
                          ))) && (
                        <MotionPathOverlay
                          slide={info?.pages[shown] ?? slideSize}
                          width={main.width}
                          paths={(edit.animations ?? []).filter(
                            (a) => a.path && edit.selection.some((x) => x.id === a.shapeId),
                          )}
                          editing={pathEdit}
                          drawing={pathDraw}
                          run={run}
                          onDrawn={() => setPathDraw(false)}
                          labels={{
                            path: (name) => t('slideEditor.motionPath', { name }),
                            point: (n) => t('slideEditor.pathPoint', { n }),
                            drawHint: t('slideEditor.drawPathHint'),
                          }}
                        />
                      )}
                    {draw.layer}
                    {draw.replay(main.width)}
                    {edit?.slide === shown && state.isModel3d && edit.model3d && (
                      <Model3dLayer
                        key={edit.model3d.id}
                        model={edit.model3d}
                        scale={main.width / (slideSize.width || 1)}
                        panZoom={!!state.panZoom3d}
                        run={runResult}
                        labels={{
                          rotate: t('slideEditor.model3d.rotate'),
                          panZoom: t('slideEditor.model3d.panZoomHint'),
                        }}
                      />
                    )}
                    {edit?.slide === shown && (edit.media?.length ?? 0) > 0 && (
                      <MediaButtons
                        engine={engine}
                        media={edit.media ?? []}
                        scale={main.width / (slideSize.width || 1)}
                        labels={mediaLabels}
                        playing={playingMedia}
                        onPlay={setPlayingMedia}
                        link={mediaTools.link}
                        selected={selectedClip?.id ?? null}
                        slide={main}
                      />
                    )}
                  </div>
                ) : (
                  <div className={styles.empty}>
                    <p>{t('slideEditor.empty')}</p>
                    <button
                      type="button"
                      data-testid="new-presentation"
                      onClick={() => exec('file.new')}
                    >
                      {t('slideEditor.newDeck')}
                    </button>{' '}
                    <button type="button" onClick={() => exec('file.open')}>
                      {t('slideEditor.open')}
                    </button>
                  </div>
                )}
              </div>
              {count > 0 && (
                <SlideScroller
                  current={shown}
                  count={count}
                  onSlide={goTo}
                  labels={{ previous: t('slideEditor.previous'), next: t('slideEditor.next') }}
                />
              )}
            </div>
            {count > 0 && notesShown && !state.masterView && !state.pageMaster && (
              <NotesPane label={t('slideEditor.notes')} resizeLabel={t('slideEditor.notesResize')}>
                <textarea
                  className={styles.notesEditor}
                  data-testid="notes-editor"
                  aria-label={t('slideEditor.notes')}
                  placeholder={t('slideEditor.notesPlaceholder')}
                  value={notesDraft ?? toEditorText(edit?.notes ?? '')}
                  onChange={(e) => setNotesDraft(e.target.value)}
                  onBlur={commitNotes}
                />
              </NotesPane>
            )}
          </div>
          {checkOpen && (
            <SlideCheckDocumentDialog
              run={runResult}
              initialTab={checkOpen}
              onClose={() => setCheckOpen(null)}
            />
          )}
          {autoCorrectOpen && (
            <SlideAutoCorrectDialog
              controller={ctrl}
              onClose={() => {
                setAutoCorrectOpen(false);
                focusStage();
              }}
            />
          )}
          {macroViewer.open && (
            <MacroViewer
              load={loadMacros}
              onConvert={macroViewer.convert}
              onClose={macroViewer.close}
            />
          )}
          {spelling.dialog && (
            <SlideSpellDialog
              engine={engine}
              controller={ctrl}
              onClose={() => setSpellDialog(false)}
              onShow={showSpellIssue}
              onChanged={spelling.refresh}
            />
          )}
          {sizeOpen === 'setup' && edit?.design && (
            <SlideSizeDialog
              setup={edit.design}
              onClose={() => setSizeOpen(null)}
              onApply={(cmd) => {
                setSizeOpen(null);
                sizeSlides(cmd);
              }}
            />
          )}
          {sizeOpen && sizeOpen !== 'setup' && (
            <FitDialog
              onClose={() => setSizeOpen(null)}
              onPick={(mode) => {
                setSizeOpen(null);
                applySize({ ...sizeOpen.cmd, mode });
              }}
            />
          )}
          {elementsOpen && state.elements && (
            <MasterLayoutDialog
              has={state.elements}
              onClose={() => setElementsOpen(false)}
              onApply={run}
            />
          )}
          <SectionRenameDialog
            open={sectionRename}
            initial={state.section != null ? (edit?.sections?.[state.section]?.name ?? '') : ''}
            onClose={() => setSectionRename(false)}
            onRename={(name) => {
              setSectionRename(false);
              if (state.section != null) run({ cmd: 'renameSection', index: state.section, name });
            }}
          />
          <ThemeSetDialogs
            edit={themeSet}
            design={design}
            fonts={FONTS}
            palette={loadPalette}
            run={run}
            onClose={() => setThemeSet(null)}
          />
          <RenameDialog
            open={renameOpen}
            initial={edit?.masterView?.items[edit.slide]?.name ?? ''}
            onClose={() => setRenameOpen(false)}
            onRename={(name) => {
              setRenameOpen(false);
              run({ cmd: 'renameMasterItem', name });
            }}
          />
          <SlideClipboardUi
            paste={pasteUi && (pasteUi.switching || pasteUi.result === edit) ? pasteUi : null}
            anchor={selectionCorner}
            onChoose={(c) => void switchPaste(c).catch(fail)}
            panel={clipPanel}
            onPasteItem={(item) => void pasteItem(item).catch(fail)}
            onClosePanel={() => setClipPanel(false)}
          />
          {equationBox && (
            <SlideEquationDialog
              t={t}
              ctrl={ctrl}
              equations={equationBox}
              onClose={() => setEquationBox(null)}
            />
          )}
          {symbolsOpen && (
            <SymbolPanel
              fonts={[...new Set([edit?.format.font, ...FONTS].filter((x): x is string => !!x))]}
              font={edit?.format.font ?? undefined}
              onInsert={insertSymbol}
              onClose={() => setSymbolsOpen(false)}
            />
          )}
          {iconsOpen && (
            <IconPanel
              onInsert={(icons) =>
                void (iconsOpen.change && icons[0]
                  ? ctrl.run({
                      cmd: 'pictureChange',
                      data: toBase64(new TextEncoder().encode(icons[0].svg)),
                      name: icons[0].name,
                    })
                  : icons.length === 1
                    ? insertInto('picture', iconsOpen.placeholder, async () => {
                        await insertSlideIcons(ctrl, icons);
                        return ctrl.last;
                      })
                    : insertSlideIcons(ctrl, icons).catch(fail))
              }
              onClose={() => setIconsOpen(null)}
            />
          )}
          <TaskPaneHost
            placement="flex"
            layout={paneLayout}
            onLayout={setPaneLayout}
            panes={[
              ...(trainingOpen && count > 0
                ? [
                    {
                      id: 'training',
                      title: t('training.title'),
                      content: <SlideTraining commands={backstageCommands} />,
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(designOpen && count > 0
                ? [
                    {
                      id: 'designIdeas',
                      title: t('designIdeas.title'),
                      icon: <Sparkles size={14} aria-hidden />,
                      content: (
                        <DesignIdeasPane
                          glyphs={glyphs}
                          images={images}
                          slide={shown}
                          revision={revision(shown)}
                          run={runResult}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(formatOpen && count > 0
                ? [
                    {
                      id: 'formatShape',
                      title: t(
                        state.hasSelection || state.pageMaster
                          ? state.isPicture
                            ? 'slideFormat.formatPicture'
                            : 'slideFormat.shape'
                          : 'slideFormat.formatBackground',
                      ),
                      icon: <Shapes size={14} aria-hidden />,
                      content:
                        state.hasSelection || state.pageMaster ? (
                          <FormatShapePane
                            open={formatPart}
                            edit={edit}
                            query={queryResult}
                            run={(cmd) => run(onTable(cmd, edit))}
                            pickPicture={pickPictureData}
                            clipboardPicture={clipboardPicture}
                            slideSize={[slideSize.width, slideSize.height]}
                          />
                        ) : (
                          <BackgroundPane
                            edit={edit}
                            slide={shown}
                            master={!!state.masterView}
                            sources={{
                              query: queryResult,
                              file: pickPictureData,
                              clipboard: clipboardPicture,
                            }}
                            run={run}
                            hidden={!!state.hideGraphics}
                            onHide={() =>
                              exec(`design.hideGraphics.${state.hideGraphics ? 'off' : 'on'}`)
                            }
                            onReset={() => exec('design.resetBackground')}
                          />
                        ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(selectionOpen && count > 0
                ? [
                    {
                      id: 'selection',
                      title: t('taskPane.selection.title'),
                      icon: <Layers size={14} aria-hidden />,
                      content: (
                        <SelectionPane
                          objects={edit?.objects ?? []}
                          selected={(edit?.selection ?? []).map((o) => o.id)}
                          run={run}
                          runAll={(cmds) => void runAsOne(cmds).catch(fail)}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(paneOpen && count > 0
                ? [
                    {
                      id: 'animation',
                      title: t('slideEditor.animPane'),
                      icon: <PanelRight size={14} aria-hidden />,
                      content: (
                        <AnimationPane
                          embedded
                          engine={engine}
                          glyphs={glyphs}
                          images={images}
                          edit={edit}
                          slideSize={info?.pages[shown] ?? slideSize}
                          revision={revision(shown)}
                          run={run}
                          onClose={() => setPaneOpen(false)}
                          painterToken={painterToken}
                          pickSound={() => platform.files.openFile(['.wav'])}
                          onDrawPath={() => exec('anim.drawPath')}
                          editingPath={pathEdit}
                          onEditPath={setPathEdit}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(commentsOpen && count > 0
                ? [
                    {
                      id: 'comments',
                      title: t('slideEditor.comments.title'),
                      icon: <MessageSquareText size={14} aria-hidden />,
                      content: (
                        <CommentThreads
                          embedded
                          threads={(edit?.comments ?? []).map((th) => ({
                            ...th,
                            anchor: t('slideEditor.slideOf', { n: shown + 1, total: count }),
                          }))}
                          labels={{
                            title: t('slideEditor.comments.title'),
                            empty: t('slideEditor.comments.empty'),
                            newComment: t('slideEditor.comments.new'),
                            newPlaceholder: t('slideEditor.comments.newPlaceholder'),
                            reply: t('slideEditor.comments.reply'),
                            replyPlaceholder: t('slideEditor.comments.replyPlaceholder'),
                            resolve: t('slideEditor.comments.resolve'),
                            reopen: t('slideEditor.comments.reopen'),
                            delete: t('slideEditor.comments.delete'),
                            close: t('slideEditor.comments.close'),
                            resolved: t('slideEditor.comments.resolved'),
                            assignTo: t('comments.assignTo'),
                            noMatches: t('comments.noMatches'),
                            people: t('comments.people'),
                            assignedTo: t('comments.assignedTo', { name: '{name}' }),
                            taskDone: t('comments.taskDone', { name: '{name}' }),
                          }}
                          newAnchor={t('slideEditor.slideOf', { n: shown + 1, total: count })}
                          searchPeople={
                            platform.people ? (q) => platform.people!.search(q) : undefined
                          }
                          onAdd={(_text, extra) => void postComment(null, extra)}
                          onReply={(parent, _text, extra) => void postComment(parent, extra)}
                          onResolve={(id, done) => run({ cmd: 'resolveComment', id, done })}
                          onDelete={(id) => run({ cmd: 'deleteComment', id })}
                          activeId={commentTools.active}
                          onSelect={commentTools.setActive}
                          onClose={() => setCommentsOpen(false)}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(versionsOpen
                ? [
                    {
                      id: 'versions',
                      title: t('versions.slideTitle'),
                      icon: <History size={14} aria-hidden />,
                      content: (
                        <SlideVersionsPane
                          embedded
                          engine={engine}
                          versions={platform.versions}
                          openFile={() =>
                            platform.files.openFile(['.pptx', '.pptm', '.ppt', '.odp'])
                          }
                          onShow={(slide, shapeId) => {
                            if (slide !== current) goTo(slide);
                            if (shapeId !== undefined) run({ cmd: 'select', ids: [shapeId] });
                          }}
                          onClose={() => setVersionsOpen(false)}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(reusePaneOpen
                ? [
                    {
                      id: 'reuse',
                      title: t('slideEditor.reuse.title'),
                      icon: <FileStack size={14} aria-hidden />,
                      content: albumTools.reusePane,
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(scriptOpen
                ? [
                    {
                      id: 'script',
                      title: t('script.title'),
                      icon: <SquareTerminal size={14} aria-hidden />,
                      content: (
                        <ScriptPane
                          app="slide"
                          host={() =>
                            count > 0
                              ? slideScriptHost({ run: runResult, onEnd: focusSlide })
                              : null
                          }
                          recorder={recorder}
                          checkShortcut={scriptBindings.checkShortcut}
                          vbaRequest={vbaRequest}
                          onVbaRequestHandled={vbaRequestHandled}
                          vbaDraft={macroViewer.draft}
                          onVbaDraftHandled={macroViewer.draftHandled}
                          {...(platform.scriptSchedules
                            ? { schedules: platform.scriptSchedules }
                            : {})}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(chartFormatOpen && count > 0
                ? [
                    {
                      id: 'chartFormat',
                      title: t('chartFormat.title'),
                      icon: <SlidersHorizontal size={14} aria-hidden />,
                      closeTestId: 'chart-format-close',
                      content: (
                        <ChartFormatPane
                          info={state.isChart ? edit?.chart?.elements : undefined}
                          apply={sendChartElements}
                          element={chartElement}
                        />
                      ),
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(ai.active && count > 0
                ? [
                    {
                      id: 'ai',
                      title: t('ai.title'),
                      icon: <Sparkles size={14} aria-hidden />,
                      closeTestId: 'ai-close',
                      content: ai.content,
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(thesaurus.active && count > 0
                ? [
                    {
                      id: 'thesaurus',
                      title: t('thesaurus.title'),
                      icon: <BookA size={14} aria-hidden />,
                      closeTestId: 'thesaurus-close',
                      content: thesaurus.content,
                    } satisfies TaskPaneDef,
                  ]
                : []),
              ...(count > 0 ? addins.panes : []),
            ]}
            onClose={(id) => {
              if (addins.close(id)) return;
              if (id === 'ai') ai.close();
              else if (id === 'thesaurus') thesaurus.close();
              else if (id === 'selection') setSelectionOpen(false);
              else if (id === 'animation') setPaneOpen(false);
              else if (id === 'comments') setCommentsOpen(false);
              else if (id === 'script') setScriptOpen(false);
              else if (id === 'reuse') closeReuse();
              else if (id === 'chartFormat') setChartFormatOpen(false);
              else setVersionsOpen(false);
            }}
            labels={taskPaneLabels(t)}
            focusApp={focusSlide}
          />
        </div>
      )}
      {view === 'sorter' && (
        <div className={styles.sorter}>
          {entries.map((en) => {
            if (en.kind === 'section')
              return (
                <div key={`s${en.section.id}`} style={{ flexBasis: '100%' }}>
                  {sectionHeader(en.index, en.section)}
                </div>
              );
            const i = en.index;
            return (
              <button
                key={i}
                type="button"
                draggable
                data-testid={`sorter-${i + 1}`}
                className={`${i === shown ? styles.sortItemActive : styles.sortItem} ${
                  sortOver === i && sortFrom !== null && sortFrom !== i ? styles.thumbDrop : ''
                }`}
                onClick={() => goTo(i)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setSlideSel([]);
                  if (i !== shown) goTo(i);
                  void openThumbMenu({ x: e.clientX, y: e.clientY });
                }}
                onDoubleClick={() => {
                  goTo(i);
                  setView('normal');
                }}
                onDragStart={(e) => {
                  setSortFrom(i);
                  e.dataTransfer?.setData('text/plain', String(i));
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  setSortOver(i);
                }}
                onDragEnd={() => {
                  setSortFrom(null);
                  setSortOver(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const from = sortFrom ?? Number(e.dataTransfer?.getData('text/plain'));
                  setSortFrom(null);
                  setSortOver(null);
                  if (Number.isInteger(from) && from !== i) run({ cmd: 'moveSlide', from, to: i });
                }}
              >
                {canvas(i, 220)}
                <span>{i + 1}</span>
              </button>
            );
          })}
        </div>
      )}
      {view === 'outline' && (
        <OutlineView
          typed={typed}
          runResult={runResult}
          revision={revs.reduce((a, b) => a + b, epoch * 1_000_000)}
          current={shown}
          onSelect={goTo}
          preview={count > 0 ? canvas(shown, 420) : undefined}
        />
      )}
      {view === 'notesPage' && (
        <NotesPageView
          typed={typed}
          runResult={runResult}
          run={run}
          revision={revs.reduce((a, b) => a + b, epoch * 1_000_000)}
          current={shown}
          onSelect={goTo}
          canvas={(i, w) => canvas(i, w)}
        />
      )}
      {view === 'reading' && (
        <div
          className={styles.reading}
          ref={stageRef}
          data-testid="reading-view"
          style={browseBar ? { paddingRight: BROWSE_BAR_WIDTH } : undefined}
          onClick={clickShow}
        >
          {count > 0 && pos.slide < count ? (
            showStage(
              fit(slideSize, {
                width: stage.width - (browseBar ? BROWSE_BAR_WIDTH : 0),
                height: stage.height - 48,
              }).width,
            )
          ) : (
            <p className={styles.endText}>{t('slideEditor.end')}</p>
          )}
          {browseBar && (
            <BrowseScrollbar
              at={pos.at ?? pos.slide}
              count={showRun.order.length}
              onGo={gotoShow}
              labels={{ previous: t('slideEditor.previous'), next: t('slideEditor.next') }}
            />
          )}
          {linkPrompt}
          <div className={styles.readingNav} onClick={(e) => e.stopPropagation()}>
            <button type="button" data-testid="reading-prev" onClick={() => moveShow('prev')}>
              {t('slideEditor.previous')}
            </button>
            <span data-testid="reading-status">
              {t('slideEditor.slideOf', { n: Math.min(pos.slide, count - 1) + 1, total: count })}
            </span>
            <button type="button" data-testid="reading-next" onClick={() => moveShow('next')}>
              {t('slideEditor.next')}
            </button>
          </div>
        </div>
      )}
      {view === 'show' && (
        <div className={styles.show} ref={showRef} onClick={clickShow} onContextMenu={openShowMenu}>
          {pos.slide < count ? (
            surface(fit(slideSize, { width: window.innerWidth, height: window.innerHeight }).width)
          ) : (
            <p className={styles.endText}>{t('slideEditor.end')}</p>
          )}
          {showOverlays}
        </div>
      )}
      {view === 'presenter' && (
        <div className={styles.presenter}>
          <div className={styles.presenterMain} ref={stageRef} onContextMenu={openShowMenu}>
            {pos.slide < count ? (
              surface(main.width)
            ) : (
              <p className={styles.endText}>{t('slideEditor.end')}</p>
            )}
            {showOverlays}
          </div>
          <aside className={styles.presenterSide}>
            <div className={styles.timer}>
              <span>
                {t('slideEditor.elapsed')}: <strong>{elapsed}</strong>
              </span>
              <span>
                {t('slideEditor.clock')}: {new Date(now).toLocaleTimeString()}
              </span>
            </div>
            <h3>{t('slideEditor.next')}</h3>
            {nextInOrder !== undefined ? canvas(nextInOrder, 280) : <p>{t('slideEditor.end')}</p>}
            <h3>{t('slideEditor.notes')}</h3>
            <div className={styles.presenterNotes}>{notes || t('slideEditor.noNotes')}</div>
            <div className={styles.presenterButtons}>
              <button type="button" onClick={() => moveShow('prev')}>
                {t('slideEditor.previous')}
              </button>
              <button type="button" onClick={() => moveShow('next')}>
                {t('slideEditor.next')}
              </button>
              <button
                type="button"
                onClick={() => {
                  setBlack((b) => !b);
                  setWhite(false);
                }}
              >
                {t('slideEditor.blackScreen')}
              </button>
              <button
                type="button"
                data-testid="presenter-white"
                onClick={() => {
                  setWhite((w) => !w);
                  setBlack(false);
                }}
              >
                {t('showTools.white')}
              </button>
              <button type="button" data-testid="presenter-grid" onClick={() => setGridOpen(true)}>
                {t('showTools.grid')}
              </button>
              {!audience.open && platform.channel && (
                <button type="button" onClick={() => exec('show.audience')}>
                  {t('slideEditor.audienceWindow')}
                </button>
              )}
              <button type="button" onClick={endShow}>
                {t('slideEditor.exit')}
              </button>
            </div>
          </aside>
        </div>
      )}
      <input
        id={colorId}
        type="color"
        className={styles.colorInput}
        tabIndex={-1}
        aria-hidden="true"
        onChange={(e) => {
          const hex = hexOf(e.target.value);
          if (!hex) return;
          const target = colorTarget;
          if (target === 'font') run({ cmd: 'formatText', format: { kind: 'color', hex } });
          else if (target === 'highlight') {
            run({ cmd: 'formatText', format: { kind: 'highlight', hex } });
          } else if (target === 'fill') run({ cmd: 'setFill', color: hex });
          else run({ cmd: 'setLine', color: hex });
        }}
      />
      {smartArtDialog && (
        <SmartArtDialog
          mode={smartArtDialog.mode}
          initial={smartArtDialog.initial}
          loadPreviews={loadSmartArtPreviews}
          pickPicture={pickSmartArtPicture}
          onClose={() => setSmartArtDialog(null)}
          onApply={applySmartArt}
        />
      )}
      {smartPane && edit?.smartart && (
        <SmartArtTextPane
          key={edit.smartart.id}
          items={edit.smartart.items}
          node={smartNode}
          onNode={setSmartNode}
          onCommit={(items) => runResult({ cmd: 'setSmartArt', items })}
          onClose={() => {
            setSmartPane(false);
            focusStage();
          }}
          anchor={() => {
            const r = slideRef.current?.getBoundingClientRect();
            if (!r || !smartFrame) return null;
            const sc = main.width / (slideSize.width || 1);
            return {
              left: r.left + (smartFrame.cx - smartFrame.w / 2) * sc,
              top: r.top + (smartFrame.cy - smartFrame.h / 2) * sc,
              width: smartFrame.w * sc,
              height: smartFrame.h * sc,
            };
          }}
          labels={smartArtDesignLabels(t).pane}
        />
      )}
      {albumTools.dialogs}
      {zoomDialog && (
        <ZoomInsertDialog
          kind={zoomDialog}
          count={count}
          sections={edit?.sections ?? []}
          zoom={edit?.zoom}
          current={current}
          thumb={(i) => canvas(i, 112)}
          t={t}
          onClose={() => setZoomDialog(null)}
          onInsert={(picked) => {
            if (zoomDialog === 'edit') {
              run({ cmd: 'zoomSummarySections', sections: picked });
              return;
            }
            const c = zoomInsertCommand(zoomDialog, picked, {
              title: t('slideEditor.zoom.summaryTitle'),
              summary: t('slideEditor.zoom.summarySection'),
              section: t('slideEditor.zoom.sectionN'),
              first: t('slideEditor.sections.firstSection'),
            });
            if (c) run(c);
          }}
        />
      )}
      {model3dAlt && (
        <Model3dAltTextDialog
          open
          model={edit?.model3d}
          t={t}
          onClose={() => setModel3dAlt(false)}
          onSave={(text) => run({ cmd: 'model3dAltText', text })}
        />
      )}
      {selectData && (
        <SelectDataDialog
          load={loadChartSource}
          apply={async (choice) => {
            const r = await ctrl.run({ cmd: 'setChartSource', ...choice });
            return !!r && !r.error;
          }}
          onClose={() => setSelectData(false)}
        />
      )}
      {chartDialog && (
        <ChartDialog
          key={`chart-${chartDialog.load ?? 0}`}
          open
          modeless
          onDraft={chartWindows.onDraft}
          mode={chartDialog.mode}
          initial={chartDialog.initial}
          onClose={() => setChartDialog(null)}
          onApply={applyChart}
          preview={previewChart}
        />
      )}
      {chartFontOpen && state.chartElements && (
        <ChartFontDialog
          text={state.chartElements.text}
          fonts={FONTS}
          onApply={(elements) => run({ cmd: 'setChart', elements })}
          onClose={() => setChartFontOpen(false)}
        />
      )}
      {saveTemplate && (
        <SaveChartTemplateDialog
          load={loadGallery}
          onClose={() => setSaveTemplate(false)}
          onSaved={(name) => setStatus(t('chartDesign.templateSaved', { name }))}
        />
      )}
      <CustomShowsDialog
        open={customOpen}
        shows={customShows ?? []}
        count={count}
        slideLabel={(i) => t('showTools.slideN', { n: i + 1 })}
        canLink={state.hasSelection}
        error={customOpen ? refused : undefined}
        onClose={() => setCustomOpen(false)}
        onSave={(id, name, slides) =>
          run({ cmd: 'setCustomShow', ...(id !== undefined ? { id } : {}), name, slides })
        }
        onDelete={(id) => run({ cmd: 'deleteCustomShow', id })}
        onPlay={(id) => {
          setCustomOpen(false);
          startShow(0, false, { custom: id });
        }}
        onLink={(id, ret) =>
          run({ cmd: 'setShowLink', action: { kind: 'customShow', id, return: ret } })
        }
      />
      {remoteOpen && (
        <RemoteDialog
          state={remoteState}
          onPair={() => void remote.pair()}
          onRevoke={() => void remote.revoke()}
          onClose={() => setRemoteOpen(false)}
        />
      )}
      {onlineOpen && (
        <OnlineDialog
          state={remoteState}
          onStart={() => void remote.startOnline()}
          onEnd={() => void remote.endOnline()}
          onClose={() => setOnlineOpen(false)}
        />
      )}
      {captionsOpen && (
        <CaptionDialog
          settings={captionSettings}
          captions={captions}
          onChange={setCaptionSettings}
          onClose={() => setCaptionsOpen(false)}
        />
      )}
      {screenRec && <ScreenRecordingBar recorder={screenRec} />}
      {languageOpen && (
        <SlideLanguageDialog
          initial={i18n.language}
          run={run}
          onClose={() => setLanguageOpen(false)}
        />
      )}
      {recordSound && platform.media && (
        <RecordAudioDialog
          media={platform.media}
          onInsert={(bytes, name) => {
            setRecordSound(false);
            void insertInto('media', undefined, () => ctrl.insertPicture(bytes, name)).catch(fail);
          }}
          onClose={() => setRecordSound(false)}
        />
      )}
      {screenClip && (
        <ScreenClipDialog
          png={screenClip}
          onInsert={(png) => {
            setScreenClip(null);
            void insertInto('picture', undefined, () => ctrl.insertPicture(png, 'Screenshot.png'));
          }}
          onClose={() => setScreenClip(null)}
        />
      )}
      {setupOpen && (
        <SetupShowDialog
          open
          setup={setup}
          customShows={customShows ?? []}
          count={count}
          displays={platform.displays?.capabilities()}
          findScreens={platform.displays ? () => platform.displays!.screens() : undefined}
          target={displayTarget}
          onClose={() => setSetupOpen(false)}
          onApply={(s, target) => {
            setMonitor({ target });
            setSetupOpen(false);
            run({ cmd: 'setShowSetup', setup: s });
          }}
        />
      )}
      {actionDialog?.kind === 'link' && (
        <LinkDialog
          info={actionDialog.info}
          count={count}
          customShows={customShows ?? []}
          thumb={(i, w) => canvas(i, w)}
          error={refused || undefined}
          onClose={() => setActionDialog(null)}
          onApply={(spec) => void applyActions([{ on: 'click', spec }])}
          onRemove={() =>
            void applyActions([
              { on: 'click', spec: { target: { kind: 'none' }, sound: { kind: 'keep' } } },
            ])
          }
        />
      )}
      {actionDialog?.kind === 'action' && (
        <ActionDialog
          info={actionDialog.info}
          count={count}
          customShows={customShows ?? []}
          pickSound={() => platform.files.openFile(['.wav'])}
          preview={playWav}
          error={refused || undefined}
          onClose={() => setActionDialog(null)}
          onApply={(changes) => void applyActions(changes)}
        />
      )}
      {view === 'normal' && (linkAsk || linkNotice) && (
        <div className={styles.linkPrompt}>{linkPrompt}</div>
      )}
      {actionButtonsOpen && (
        <ActionButtonsDialog
          onClose={() => setActionButtonsOpen(false)}
          onPick={(preset) => {
            setActionButtonsOpen(false);
            run({ cmd: 'actionButton', preset });
          }}
        />
      )}
      <EndShowDialog key={endKey} state={endState} onDone={finishEnd} />
      {recordAsk && (
        <RecordSetupDialog
          devices={platform.media?.available() ?? null}
          initial={recOpts}
          onCancel={() => setRecordAsk(null)}
          onStart={(o) => void startRecording(recordAsk.from, o, recordAsk.only)}
        />
      )}
      {exportOpen && (
        <ExportDialog
          open
          slide={slideSize}
          count={count}
          busy={exporting}
          onClose={() => setExportOpen(false)}
          onExport={(o) => void exportPng(o)}
        />
      )}
      {videoOpen && (
        <ExportVideoDialog
          slide={slideSize}
          video={platform.video}
          onClose={() => setVideoOpen(false)}
          run={exportVideo}
          narrated={deckNarrated}
        />
      )}
      {pdfOptionsOpen && (
        <PdfExportDialog
          app="slide"
          onClose={() => setPdfOptionsOpen(false)}
          onExport={(c) => {
            void (async () => {
              setExporting(true);
              try {
                if (!engine.exportSlides) throw new Error(t('slideExport.unsupported'));
                await ctrl.idle();
                const bytes = await engine.exportSlides(c);
                await platform.files.saveFile(bytes, `${baseName()}.pdf`, 'application/pdf');
                setStatus(t('slideExport.done'));
              } catch (e) {
                fail(e);
              } finally {
                setExporting(false);
              }
            })();
          }}
        />
      )}
      {exportDocsOpen && (
        <ExportDocsDialog
          open
          count={count}
          slide={slideSize}
          today={new Date().toLocaleDateString(i18n.language)}
          busy={exporting}
          onClose={() => setExportDocsOpen(false)}
          onExport={(s) => void exportDocs(s)}
        />
      )}
      {view !== 'show' && (
        <StatusBar
          customize={{
            label: t('statusBar.customize'),
            items: STATUS_ITEMS.slide.map((d) => ({
              id: d.id,
              label: t(`statusBar.items.${d.id}`),
              checked: statusBar.shown(d.id),
              ...(statusValues[d.id] !== undefined ? { value: statusValues[d.id] } : {}),
            })),
            onToggle: statusBar.toggle,
            resetLabel: t('statusBar.reset'),
            onReset: statusBar.reset,
          }}
          left={
            <>
              {(message || statusBar.shown('slide')) && (
                <span data-testid="slide-status">{message || (statusValues.slide ?? '')}</span>
              )}
              {count > 0 && statusBar.shown('language') && (
                <button
                  type="button"
                  className={styles.statusButton}
                  data-testid="status-language"
                  title={t('commands.review.spellingDialog')}
                  onClick={() => exec('review.spellingDialog')}
                >
                  {uiLanguage}
                </button>
              )}
              {count > 0 && <ProtectionStatus info={protection.info} />}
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
            </>
          }
          right={
            <>
              {/* The window caption of the desktop tells the file and its state. */}
              {!platform.window.chrome && (
                <span>
                  {fileName}
                  {modified && (
                    <span
                      className={styles.modified}
                      data-testid="status-modified"
                      title={t('slideEditor.unsaved')}
                    >
                      {t('slideEditor.modified')}
                    </span>
                  )}
                </span>
              )}
              {count > 0 && (statusBar.shown('notes') || statusBar.shown('comments')) && (
                <StatusButtons
                  label={t('statusBar.items.notes')}
                  testId="status-panes"
                  buttons={[
                    ...(statusBar.shown('notes')
                      ? [
                          {
                            id: 'notes',
                            label: t('statusBar.notes'),
                            text: true,
                            icon: <StickyNote size={14} />,
                            pressed: notesShown,
                            onClick: () => exec('view.notes'),
                          },
                        ]
                      : []),
                    ...(statusBar.shown('comments')
                      ? [
                          {
                            id: 'comments',
                            label: t('statusBar.comments'),
                            text: true,
                            icon: <MessageSquare size={14} />,
                            pressed: commentsOpen,
                            onClick: () => exec('review.comments'),
                          },
                        ]
                      : []),
                  ]}
                />
              )}
              {count > 0 && statusBar.shown('viewButtons') && (
                <StatusButtons
                  label={t('statusBar.views')}
                  testId="status-views"
                  exclusive
                  buttons={(
                    [
                      ['normal', 'slideEditor.normal', <Rows3 key="i" size={14} />],
                      ['sorter', 'slideEditor.sorter', <LayoutGrid key="i" size={14} />],
                      ['reading', 'slideEditor.reading', <BookOpen key="i" size={14} />],
                    ] as const
                  ).map(([v, label, icon]) => ({
                    id: v,
                    label: t(label),
                    icon,
                    pressed: view === v,
                    onClick: () => exec(`view.${v}`),
                  }))}
                />
              )}
              {count > 0 && statusBar.shown('viewButtons') && (
                <StatusButtons
                  label={t('slideEditor.showTab')}
                  buttons={[
                    {
                      id: 'show',
                      label: t('commands.show.fromCurrent'),
                      icon: <Presentation size={14} />,
                      onClick: () => exec('show.fromCurrent'),
                    },
                  ]}
                />
              )}
              {count > 0 &&
                view === 'normal' &&
                (statusBar.shown('zoomSlider') || statusBar.shown('zoom')) && (
                  <StatusZoom
                    zoom={shownZoom}
                    min={0.1}
                    max={4}
                    slider={statusBar.shown('zoomSlider')}
                    percent={statusBar.shown('zoom')}
                    onZoom={setStageZoom}
                    onPercent={() => exec('view.zoomDialog')}
                    labels={{
                      slider: t('statusBar.zoomSlider'),
                      zoomIn: t('commands.view.zoomIn'),
                      zoomOut: t('commands.view.zoomOut'),
                      percent: t('slideView.zoomStatus', {
                        value: Math.round(shownZoom * 100),
                      }),
                    }}
                  />
                )}
              {count > 0 && view === 'normal' && statusBar.shown('fit') && (
                <StatusButtons
                  label={t('statusBar.fit')}
                  buttons={[
                    {
                      id: 'fit',
                      label: t('statusBar.fit'),
                      icon: <Maximize2 size={14} />,
                      pressed: stageZoom === null,
                      onClick: () => exec('view.fitWindow'),
                    },
                  ]}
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
      {leaveDialog}
    </BlueFluentProvider>
  );
}
