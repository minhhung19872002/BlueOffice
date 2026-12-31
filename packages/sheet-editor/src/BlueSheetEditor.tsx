import { SheetA11y } from './SheetA11y';
import { ALIGN_COMMANDS, ORDER_COMMANDS, TURN_COMMANDS, useFrameLayers } from './arrange';
import {
  ShapeDrawing,
  drawingOf,
  idOf,
  idsOf,
  objectsOf,
  useShapeSelection,
  type ObjectId,
} from './shapes';
import { LastCopy } from './lastCopy';
import { readObjects, takeCells, writeCells, writeObjects } from './cellClipboard';
import { CUT_CHANNEL, CutDesk } from './cutLink';
import { fitColumns, hideLines, linesAtEdge } from './edgeLines';
import {
  registerShapeFormat,
  shapeLabel,
  shapesDrop,
  WordArtHub,
  wordArtDrop,
  useShapeFormat,
  type ShapeFormatState,
} from './shapeTabs';
import { SheetSelectionPane } from './SelectionPane';
import { SHEET_DRAW_COMMANDS, SheetDrawHub, useSheetDraw } from './sheetDraw';
import {
  focusMath,
  registerEquationCommands,
  slideEquationTab,
} from '@blueoffice/slide-editor/shapes';
import { EquationLink, EquationOverlay, useEquationInPlace } from './equationInPlace';
import { ShapeTextEditor, type ShapeTextHandle } from './shapeText';
import {
  cellNear,
  chromePage,
  expandMerges,
  geometryFromPage,
  hitLocal,
  rangeBox,
  segSize,
  type GridGeometry,
  type LocalHit,
  type Merge,
  PT_PER_PX,
} from './gridView';
import { overlayCommands, parseColor } from './gridOverlay';
import { along, arrowWay, scrollAlong, scrolledX } from './rtl';
import {
  CELL_FONT_FAMILY,
  bottomBaseline,
  caretAt,
  cellFontFor,
  editorWidth,
  loadCellFonts,
  resizeTip,
  selectionZoom,
  wheelRows,
  wheelScrollPt,
  type FontMetrics,
} from './gridFeel';
import { equationMenu, shapeEquations, SheetEquationDialog, type EquationBox } from './equations';
import { clickTab, forOneSheet, groupable, groupedSheetHost, SheetGroup } from './sheetGroup';
import { cellPlace, registerGridCommands } from './gridCommands';
import { menuSpec, sheetMenuLookup } from './sheetMenus';
import { dressMenu, pasteWays } from './sheetMenuKeys';
import { useLockKeys } from './lockKeys';
import { PasteNameDialog } from './pasteName';
import {
  calculatedText,
  nextCorner,
  nextModes,
  NO_MODES,
  otherKeyCommand,
  ROW_END,
  tableStep,
  throughModes,
  type GridModes,
  type MoveKey,
} from './sheetKeys';
import { MoveCopySheetDialog, UnhideSheetDialog } from './sheetTabs';
import { DRAG_SCROLL_MS, dragScrollPt, dragStep } from './dragScroll';
import { GlyphStore, ImageStore, pxPerPt, renderPage } from '@blueoffice/canvas-host';
import {
  createI18n,
  engineErrorText,
  I18nextProvider,
  useTranslation,
  type Language,
} from '@blueoffice/i18n';
import type {
  CellAt,
  PageSetupInfo,
  TimelineInfo,
  SlicerInfo,
  BorderSpec,
  CellFormatState,
  ChartElementsInfo,
  ChartElementsPatch,
  ChartInfo,
  SheetSmartArtInfo,
  SmartArtFrameNode,
  SmartArtPreview,
  PivotActiveField,
  PivotInfo,
  PivotShowAs,
  Platform,
  Rejection,
  Rgba,
  SheetCommand,
  SheetDrawing,
  SheetHit,
  SheetHost,
  SheetObjects,
  SheetPlaces,
  SheetRange,
  SheetNote,
  SheetStats,
  SheetThreadInfo,
  SheetView,
  StylePatch,
  WorkbookInfo,
  RangeStats,
  AutoSumFunction,
  AutoSumPlan,
  FlashFillResult,
  SortRegion,
  AutoFillMode,
  FormulaCheck,
  InvalidCellsResult,
  SheetPermissions,
  FormControlInfo,
  SheetSecurityResult,
  SparklineGroupInfo,
  ForecastInfo,
  TableInfo,
  TableList,
  PivotSettings,
  PivotStyle,
  TableStyleEntry,
  SheetEquations,
} from '@blueoffice/platform';
import {
  onTextScaleChange,
  textScale,
  ARRAY_PART,
  MERGED_PART,
  MERGED_SIZE,
  TABLE_PART,
  OWN_VIEW_SORT,
  PASSWORD_REQUIRED,
  SaveFile,
  ChangeCount,
  countSheetChanges,
  type LeaveGuard,
  replaceMessage,
  savedMessage,
  type SavedFile,
  SECURITY_ERRORS,
  SHEET_PROTECTED,
  THEME_MIME,
  WORKBOOK_PROTECTED,
  WRONG_PASSWORD,
  WRONG_PROTECTION_PASSWORD,
  mentionFields,
  looksSigned,
  mimeFor,
  notifyMentions,
  openExtensions,
  TABULAR_FORMATS,
  TABULAR_OPEN_EXTENSIONS,
  WEB_FORMAT_COMMANDS,
  webFormats,
  webOpenExtensions,
  withExtension,
  organizationOdf,
  policyBlocksCommand,
  updateNotice,
} from '@blueoffice/platform';
import {
  DialogButtonLabels,
  CommentThreads,
  type MentionSubmit,
  Ribbon,
  ribbonLabels,
  RIBBON_CONTEXTS,
  CommandSearch,
  StatusAccessibility,
  StatusBar,
  StatusButtons,
  StatusZoom,
  STATUS_ITEMS,
  useAccessibilityState,
  useStatusBarPrefs,
  useSeparatorsPref,
  useThemePref,
  type Separators,
  TitleBar,
  titleBarWindow,
  QuickAccessBar,
  useCommandSearchShortcut,
  useResolvedTheme,
  TaskPaneHost,
  useTaskPaneLayout,
  useRememberOpenTaskPanes,
  type RibbonItem,
  type RibbonTab,
  type TaskPaneDef,
  type ThemeSetting,
  SHEET_MENUS,
  isContextMenuKey,
  MiniToolbar,
  MoreColorsHost,
  registryMenuLookup,
  menuSearch,
  resolveMenu,
  type PasteWay,
  ribbonMenuLookup,
  type SheetMenuContext,
  BackgroundRemovalMode,
  PictureActionsHub,
  type BackgroundPreviewValue,
  hasIcon,
  Icon,
  type MenuEntry,
} from '@blueoffice/ui';
import {
  AArrowDown,
  AArrowUp,
  Bold,
  History,
  Italic,
  Lock,
  Plus,
  SeparatorHorizontal,
  Sparkles,
  Grid3x3,
  Table2,
  Trash2,
  Pencil,
  MessageSquareText,
  SlidersHorizontal,
  SquareTerminal,
  FileText,
  BookA,
  Check,
  X,
} from 'lucide-react';
import { SplitBar, SplitPane } from './SplitPane';
import {
  freezeFromSplit,
  splitAtCell,
  splitNeedsUnfreeze,
  updateSplit,
  type SheetSplit,
} from './sheetSplit';
import { recordSheetHost, ScriptPane, ScriptRecorder, sheetScriptHost } from '@blueoffice/script';
import { sheetSelection, useAddins } from '@blueoffice/addins';
import {
  Fragment,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type MutableRefObject,
  type ReactNode,
  useSyncExternalStore,
} from 'react';
import { flushSync } from 'react-dom';
import {
  CommandRegistry,
  FileBackstage,
  useLeave,
  useRecovery,
  useWindowTools,
  FileProtectionUi,
  ProtectionStatus,
  useFileProtection,
  MacroBanner,
  MacroViewer,
  useMacroViewer,
  PasswordDialog,
  PdfExportDialog,
  SaveAsTypeDialog,
  SavePasswordPanel,
  securityMessage,
  SmartArtDialog,
  smartArtPicturePicker,
  type SmartArtPatch,
  type SmartArtPreviewLoader,
  SmartArtLivePreview,
  SmartArtPaneToggle,
  SmartArtSelection,
  SmartArtTextPane,
  registerSmartArtTools,
  smartArtDesignGroups,
  smartArtDesignLabels,
  type SmartArtToolsApi,
  latestOnly,
  ScreenClipDialog,
  SymbolPanel,
  IconPanel,
  insertSheetIcons,
  notePrinted,
  PrintPanel,
  todaySerial,
  filePlace,
  type BackstagePageId,
  type CheckTab,
  clipboardHistory,
  fromBase64,
  planOpen,
  ReadAloudLink,
  DictationLink,
  registerDictationCommands,
  useDictation,
  registerReadAloudCommands,
  registerTranslateCommands,
  TranslateLink,
  useTranslate,
  useThesaurus,
  AiLink,
  registerAiCommands,
  useBlueAi,
  type TranslateAction,
  ThesaurusLink,
  saveName,
  taskPaneLabels,
  toBase64,
  useReadAloud,
  useScriptBindings,
  type BackstagePropertiesAccess,
  type ClipItem,
  type SmartArtDraft,
  commandLabel,
  shortcutCommands,
  useContextMenu,
  useCustomShortcuts,
  useRibbonCustomization,
  type OpenContextMenu,
  pictureTabLabels,
  ChartFormatPane,
  CHART_FORMAT_COMMAND,
  ChartElementsList,
  registerChartElementCommands,
  PasteOptionsButton,
  TrainingPane,
} from '@blueoffice/editor';
import { cycleReference } from './formulaRef';
import { editableInput, isArrayEntry } from './arrayFormula';
import { EditLinksDialog } from './links';
import { EditRangesDialog } from './editRanges';
import { usePlaces } from './places';
import { findNote, NotesLayer, NotesLink, type NoteState } from './notes';
import {
  FormulaLink,
  argumentHint,
  callAt,
  canPoint,
  formulaRefs,
  functionMatches,
  functionPrefix,
  mirrorParts,
  refText,
} from './formulaEdit';
import { sheetReadUnits } from './readAloud';
import { sheetDictationTarget } from './dictation';
import { asTextInput, translateCells, type CellTranslateMode } from './translate';
import { cellWord } from './thesaurus';
import { SHEET_AI_COMMANDS, SheetAiTargetLink, sheetAiFeatures } from './sheetAi';
import { useSheetQueries } from './queries';
import { useDataModel } from './dataModel';
import {
  SheetClipboardUi,
  sheetPasteCommand,
  type SheetPasteBase,
  type SheetPasteChoice,
} from './pasteOptions';
import { AnalysisDialog } from './analysis';
import { QuickAnalysis, RecommendedChartsDialog, RecommendedPivotsDialog } from './quickAnalysis';
import { AUTO_SUM_COMMANDS, AUTO_SUM_FUNCTIONS, AutoSumLink, autoSumCommand } from './autoSum';
import { registerMapDatasets } from './mapDatasets';
import {
  ConsolidateDialog,
  InvalidCircles,
  MAX_CIRCLES,
  RemoveDuplicatesDialog,
  SubtotalDialog,
  TextToColumnsDialog,
  type CircleRect,
} from './dataTools';
import {
  CALC_MODES,
  CalcOptionsDialog,
  CalcStatus,
  CircularWarning,
  ErrorMarks,
  ErrorCheckDialog,
  EvaluateFormulaDialog,
  TraceArrowsOverlay,
  WatchWindow,
  useAudit,
} from './audit';
import { ProtectSheetDialog, UnprotectDialog, UnshareDialog } from './protection';
import { ScenarioDialog } from './scenarios';
import { useScreenScale } from './screenScale';
import {
  EditSparklineDataDialog,
  InsertSparklinesDialog,
  SparklineOptionsDialog,
  groupAt,
  registerSparklineCommands,
  sparklineTabGroups,
  useSparklines,
} from './sparklines';
import {
  TableAutoBar,
  TableNameDialog,
  TableAltTextDialog,
  TableResizeDialog,
  TableStyleGrid,
  TableTotalsDialog,
  registerTableCommands,
  tableAt,
  useTables,
} from './tableDesign';
import { nameOf, useRangeNames } from './rangeNames';
import {
  FrameOptionsDialog,
  InsertFramesDialog,
  PivotChartFilters,
  SlicerFrame,
  TimelineFrame,
  timelineShowOf,
} from './slicers';
import { EditOptions, enterWay, getEditPrefs } from './editPrefs';
import { PrintLayout, useSheetMargins } from './printLayout';
import { gridLines, loadSnap, saveSnap } from './snap';
import { SeparatorOptions } from './separatorOptions';
import { SheetCheckDocumentDialog, type SheetGoTo } from './inspect';
import { SheetShowChangesPane } from './showChanges';
import { SheetEditSpelling, SheetSpellDialog, useSheetSpelling } from './spelling';
import {
  SaveChartTemplateDialog,
  chartDesignGroups,
  exportChartTemplate,
  importChartTemplate,
  layoutTexts,
  templateMenuItems,
  templateOfItem,
  useChartGallery,
} from './chartStyles';
import { FormatControlDialog, FormControlLayer, INSERTABLE } from './formControls';
import {
  type AltTextTarget,
  type CellPictureTarget,
  CellPictureAltDialog,
  clickCheckbox,
  deleteCheckboxes,
  loadRequestedImages,
  mediaState,
  registerCellMediaCommands,
  sheetMediaSource,
} from './cellMedia';
import { EditOpening, playKeys, putText, type HeldKey } from './cellTyping';
import { SHEET_LESSONS } from './lessons';
import type {
  CellMediaState,
  DocProperties,
  InspectReport,
  SlideEditResult,
  VbaProjectInfo,
} from '@blueoffice/platform';
import { CfManagerDialog } from './cfManager';
import { CfMenu } from './cfMenu';
import { FilterMenu } from './filterMenu';
import { FindMemory, FindReplaceDialog, findStep } from './findCells';
import {
  clearRanges,
  FILL_MENU,
  FIND_MENU,
  FunctionLink,
  GridLink,
  HomeDialogs,
  MINI_BAR,
  nowText,
  oneStep,
  PASTE_MENU,
  pasteChoice,
  registerHomeCommands,
  type HomeDialog,
} from './homeExtras';
import { useShowCells } from './cellPreview';
import { ruleOn } from './cfText';
import type { PasteChoice } from './pasteSpecial';
import {
  ChartDialog,
  CHART_TYPES,
  GoalSeekDialog,
  DataTableDialog,
  SolverDialog,
  Menu,
  MessageDialog,
  type MenuItem,
} from './dialogs';
import { FunctionArgumentsDialog, type FunctionCallTarget } from './FunctionArgumentsDialog';
import { callFor, callsOf, relativeRef } from './functionCall';
import { argumentWord, functionInfo, userFunctions } from './functionInfo';
import { InsertFunctionDialog } from './InsertFunctionDialog';
import { DataValidationDialog, InputMessage } from './DataValidationDialog';
import { EntryQuestion, useEntryQuestion } from './entryQuestion';
import { RangePickBar, pickedRef, type RangeRequest } from './rangePick';
import { FormatCellsDialog, type FormatCellsTab } from './formatCells/FormatCellsDialog';
import type { NumberPreset } from './homeControls';
import {
  BORDER_MENU,
  COMMA_STYLE,
  formatKeyCommand,
  shownDecimals,
  stepDecimals,
  stepFontSize,
} from './homeFormat';
import {
  CellsDialog,
  ConfirmDialog,
  CreateTableDialog,
  NumberFormatBox,
  SizeDialog,
  SplitButton,
} from './homeControls';
import { VERTICAL_TEXT, shownRotation } from './orientation';
import { areaText } from './hfCodes';
import { PageSetupDialog, PrintPreviewDialog, parseAreas } from './pageSetup';
import { rememberFunction } from './functionCategories';
import {
  ACCOUNTING_CURRENCIES,
  accountingCode,
  CHART_FAMILIES,
  HEADER_MARGINS,
  MARGIN_PRESETS,
  PAPER_PRESETS,
  ribbonButtons,
  sheetRibbonTabs,
} from './ribbonTabs';
import { AdvancedFilterDialog, SortDialog, SortWarningDialog } from './sortFilter';
import { hexOf, SheetColorMenu, SheetRoot, useSheetTheme } from './themeColor';
import { NameList } from './NameList';
import { useChartFormatTab } from './chartFormatTab';
import {
  axisFields,
  canGroupField,
  detailFields,
  fieldAround,
  registerPivotCommands,
} from './pivotCommands';
import { PivotDetailDialog, PivotOptionsDialog, PivotPagesDialog } from './pivotOptions';
import { lastMargins } from './lastMargins';
import { useObjectPick } from './objectPick';
import { FontNameBox, FontSizeBox, useSheetFonts, useThemeFonts } from './fontBoxes';
import { askTarget, GoToDialog, noTargetKey, PlacesBefore, rangesFormula } from './goTo';
import { PageLayoutView } from './pageLayout';
import { ApplyNamesDialog } from './namesApply';
import { OutlineSettingsDialog } from './outlineSettings';
import { withArea } from './printAreas';
import { CreateNamesDialog, NameEditDialog, NameManagerDialog, absoluteRef } from './names';
import { SeriesDialog } from './fillSeries';
import {
  CustomViewsDialog,
  PageBreakOverlay,
  TempViewsDialog,
  useSheetViews,
  useTempViews,
} from './sheetViews';
import { findComment } from './commentNav';
import { PIVOT_STYLE_OPTIONS, pivotTabs, tableDesignTab } from './contextTabs';
import { ConnectionsDialog, RecentSourcesDialog } from './connections';
import { ForecastDialog } from './forecast';
import { LinkDialog, linkCommands, type CellLink } from './hyperlinks';
import {
  AssignMacroDialog,
  ObjectLinks,
  registerObjectCommands,
  type ObjectDialog,
} from './objectLinks';
import { OutlineBar, outlineBarSize } from './outlineBar';
import {
  PivotDialog,
  PivotPanel,
  drillButton,
  onDrillButton,
  pivotAt,
  pivotSelectionItems,
  usePivotField,
  usePivotLabels,
} from './pivot';
import { MoveChartDialog, SelectDataDialog } from './chartData';
import { useFormulaBar, ZoomDialog } from './viewTools';
import { WorkbookStatsDialog } from './workbookStats';
import {
  PivotCalcDialog,
  PivotCalcItemDialog,
  PivotFieldDialog,
  PivotMoveDialog,
  PivotSourceDialog,
  PivotValueDialog,
  areasOf,
} from './pivot-dialogs';
import {
  a1,
  cellsOf,
  fillTarget,
  colName,
  MAX_COL,
  copiedRange,
  extendTo,
  MAX_ROW,
  parseA1,
  parseNumber,
  parseTsv,
  pasteCells,
  rangeA1,
  rangeOf,
  single,
  span,
  wholeSpan,
  type CellPos,
  type Direction,
  type HiddenSpans,
  type Range,
  type Selection,
} from './grid';
import {
  advanceOver,
  isOneCell,
  moveOver,
  runReturn,
  shownCell,
  shownSelection,
} from './mergedSelection';
import { asPercent, isPercentFormat, overtypedPercent, startsPercent } from './percentEntry';
import { PeerSelections, usePeerBoxes } from './peers';
import { pendingSteps } from './pendingSteps';
import styles from './SheetEditor.module.css';

/**
 * Contexts whose tab is activated when they appear (CORE-UI-001);
 * the active cell moves through tables and sparklines while typing: those tabs only show.
 */
const AUTO_CONTEXTS = RIBBON_CONTEXTS.filter(
  (c) => c !== 'table' && c !== 'sparkline' && c !== 'pivot',
);

export interface BlueSheetEditorProps {
  platform: Platform;
  language?: Language;
  /** Light, dark or follow the OS (the embedding host sets it, prompt §6A.2). */
  theme?: ThemeSetting;
  /** File › Options › Language switched the interface language (the shell may remember it). */
  onLanguageChange?: (language: Language) => void;
}

/** Editor state passed to commands. */
/** Commands F4 repeats on the new selection (CORE-UI-004); dialogs and menus are left out. */
export const SHEET_REPEATABLE =
  /^(?:format\.(?:bold|italic|underline|strike|align\w+|wrap|indentInc|indentDec|fontGrow|fontShrink|percent|comma|currency|date|mergeAcross|mergeCells|unmerge|clear|lockCell|decimalInc|decimalDec|num(?:General|Number|Time|Date|Currency|Scientific)|bordersLast|border(?:Outline|None)|fontColorLast|fillColorLast)|cells\.(?:insert|delete|hide|unhide|autofit)\w*|data\.sort(?:Asc|Desc)|edit\.(?:clear|fillDown|fillRight))$/;

/**
 * The orientation menu: `textRotation` of each choice (ECMA-376 Part 1, §18.8.1: 0–90
 * counter-clockwise, 91–180 clockwise, 255 vertical).
 */
const ORIENTATIONS: Record<string, number> = {
  ccw: 45,
  cw: 135,
  vertical: VERTICAL_TEXT,
  up: 90,
  down: 180,
};

/**
 * Whether the first row of `r` looks like column names (Create table): every cell of it
 * holds text (no number, no formula) and data rows follow.
 */
async function guessHeaders(
  host: Pick<SheetHost, 'cell'>,
  sheet: number,
  r: Range,
): Promise<boolean> {
  if (r.r1 <= r.r0) return false;
  const cols = Math.min(r.c1 - r.c0 + 1, 64);
  const first = await Promise.all(
    Array.from({ length: cols }, (_, i) => host.cell(sheet, r.r0, r.c0 + i)),
  );
  const numeric = (s: string) =>
    Number.isFinite(Number(s.replace(/[.\s]/g, '').replace(',', '.').replace('%', '')));
  return first.every((c) => {
    const v = c.input.trim();
    return v !== '' && !v.startsWith('=') && !numeric(v);
  });
}

/** Items of a two-row ribbon group: the `top` ids on the first row, the others below. */
function twoRows(top: string[], items: RibbonItem[]): RibbonItem[] {
  return items.map((i) => ({ ...i, row: top.includes(i.id) ? 1 : 2 }));
}
/** Font group: name, size and the size steps on top; styles, borders and colours below. */
const FONT_TOP_ROW = ['format.fontName', 'format.fontSize', 'format.fontGrow', 'format.fontShrink'];
/** Alignment group: vertical alignment, orientation and wrapping on top. */
const ALIGN_TOP_ROW = [
  'format.alignTop',
  'format.alignMiddle',
  'format.alignBottom',
  'format.orientation',
  'format.wrap',
];
/** Number group: the format box on top, the format buttons below. */
const NUMBER_TOP_ROW = ['format.numberFormatBox'];
/** Room the names of AutoSum, Fill and Clear take at most (px, any language). */
const SMALL_NAMES_WIDTH = 96;
/** Commands without a ribbon button of their own that the command search still finds. */
const SEARCH_ONLY = [
  'format.strike',
  'format.numberFormat',
  'format.quickAnalysis',
  'chart.edit',
  'chart.delete',
  'view.zoomIn',
  'view.zoomOut',
  'format.fontTab',
  'format.alignTab',
  'format.numberTab',
];

/**
 * Drop-down menus of the Home tab that list commands (command id, label key): Clear, the
 * merge choices, and Insert / Delete / Format of the Cells group.
 */
const COMMAND_MENUS: Record<string, [string, string][]> = {
  clear: [
    ['edit.clearAll', 'sheetEditor.clearAll'],
    ['format.clear', 'sheetEditor.clearFormats'],
    ['edit.clear', 'sheetEditor.clear'],
    ['edit.clearComments', 'sheetRibbon.cmd.edit.clearComments'],
    ['edit.clearLinks', 'sheetRibbon.cmd.edit.clearLinks'],
    ['edit.removeLinks', 'sheetRibbon.cmd.edit.removeLinks'],
  ],
  merge: [
    ['format.mergeCenter', 'sheetEditor.mergeCenter'],
    ['format.mergeAcross', 'sheetEditor.mergeAcross'],
    ['format.mergeCells', 'sheetEditor.mergeCells'],
    ['format.unmerge', 'sheetEditor.unmerge'],
  ],
  insert: [
    ['cells.insert', 'sheetEditor.insertCells'],
    ['cells.insertRow', 'sheetEditor.insertRow'],
    ['cells.insertCol', 'sheetEditor.insertCol'],
    ['sheet.add', 'sheetEditor.addSheet'],
  ],
  delete: [
    ['cells.delete', 'sheetEditor.deleteCells'],
    ['cells.deleteRow', 'sheetEditor.deleteRow'],
    ['cells.deleteCol', 'sheetEditor.deleteCol'],
    ['sheet.delete', 'sheetEditor.deleteSheet'],
  ],
  cellFormat: [
    ['cells.rowHeight', 'sheetEditor.rowHeightTitle'],
    ['cells.autofitRow', 'sheetEditor.autofitRow'],
    ['cells.colWidth', 'sheetEditor.colWidthTitle'],
    ['cells.autofitCol', 'sheetEditor.autofitCol'],
    ['cells.defaultWidth', 'sheetRibbon.cmd.cells.defaultWidth'],
    ['cells.hideRows', 'sheetEditor.hideRows'],
    ['cells.unhideRows', 'sheetEditor.unhideRows'],
    ['cells.hideCols', 'sheetEditor.hideCols'],
    ['cells.unhideCols', 'sheetEditor.unhideCols'],
    ['sheet.rename', 'sheetEditor.renameSheet'],
    ['sheet.moveLeft', 'sheetEditor.moveSheetLeft'],
    ['sheet.moveRight', 'sheetEditor.moveSheetRight'],
    ['sheet.moveCopy', 'sheetNative.tabMoveCopy'],
    ['sheet.hide', 'sheetEditor.sheets.hide'],
    ['sheet.unhide', 'sheetEditor.sheets.unhide'],
    ['cells.tabColor', 'contextMenu.tabColor'],
    ['review.protectSheet', 'sheetRibbon.cmd.review.protectSheet'],
    ['format.lockCell', 'sheetEditor.protection.lockCell'],
    ['format.cells', 'sheetEditor.fmt.title'],
  ],
};

/** Commands whose picture stands before them in the context menus. */
const MENU_ICONS = new Set([
  'edit.cut',
  'edit.copy',
  'edit.paste',
  'format.quickAnalysis',
  'review.newComment',
  'format.cells',
  'insert.link',
  'review.protectSheet',
  'chart.selectData',
  'data.fromTable',
]);
/** The pictures of Paste Options. */
const PASTE_ICONS: Readonly<Record<string, string>> = {
  'edit.pasteValues': 'paste.values',
  'edit.pasteFormulas': 'paste.formulas',
  'edit.pasteTranspose': 'paste.transpose',
  'edit.pasteFormats': 'paste.formats',
  'edit.pasteLink': 'paste.link',
};
/** Commands that ask first: their names end in dots in the context menus. */
const MENU_ASKS = new Set([
  'cells.insert',
  'cells.delete',
  'format.cells',
  'formulas.defineName',
  'insert.link',
  'review.protectSheet',
]);
/** A command of a context menu with its picture and its dots. */
/** The menu of the selected objects: a chart alone has its own. */
const objectMenu = (picks: readonly ObjectId[]): SheetMenuContext =>
  picks.length === 1 && picks[0]! < 0 ? 'chart' : 'shape';
const menuLook = (e: MenuEntry | undefined): MenuEntry | undefined =>
  e && {
    ...e,
    label: MENU_ASKS.has(e.id) && !/(…|\.\.\.)$/.test(e.label) ? `${e.label}…` : e.label,
    icon: MENU_ICONS.has(e.id) && hasIcon(e.id) ? <Icon name={e.id} size={16} /> : e.icon,
  };

/** An open BlueSheet context menu (CORE-UI-003); `sheet` for a sheet tab. */
type SheetMenu = OpenContextMenu & { context: SheetMenuContext; sheet?: number };

export interface SheetEditorState {
  host: SheetHost;
  sheet: number;
  selection: Selection;
  hasWorkbook: boolean;
  /** Formatting of the active cell (ribbon toggles). */
  fmt: CellFormatState | null;
  /** Selected chart (click on a chart). */
  chart: number | null;
  /** Elements of the selected chart and their options (CORE-CHART-005). */
  chartElements: ChartElementsInfo | null;
  /** Selected SmartArt diagram (CORE-SMART-005). */
  smartArt: number | null;
  /** Selected picture, shape or group of shapes (the last clicked one). */
  shape: number | null;
  /** All of them. */
  shapes: readonly number[];
  /** Every selected object over the cells, charts too (`ObjectId`). */
  picks: readonly ObjectId[];
  /** None of them is a chart or a group with one. */
  objectsTurn: boolean;
  /** The only selected object takes text. */
  shapeTyping: boolean;
  /** The only selected shape has an equation. */
  shapeEquation: boolean;
  /** A group of objects is selected. */
  shapeGroup: boolean;
  /** The selected objects over the cells, by kind. */
  shapeKinds: ShapeFormatState['shapeKinds'];
  /** Pivot table containing the active cell. */
  pivot: number | null;
  /** Every range of a multi-range (Ctrl) selection, the current one last. */
  ranges: Range[];
  /** The current sheet is protected (§18.3.1.85). */
  sheetProtected: boolean;
  /** The workbook structure is locked (§18.2.29). */
  structureLocked: boolean;
  /** The workbook is shared the old way (a revision log): nothing can be protected. */
  shared: boolean;
  /** Sparkline group of the active cell. */
  sparkline: SparklineGroupInfo | null;
  /** Table of the active cell (SHEET-TABLE-001). */
  table: TableInfo | null;
  /** Automatic table behaviour options. */
  tableAuto: { autoExpand: boolean; autoCalc: boolean } | null;
  /** The sheet has page breaks set by hand (§18.3.1.74 rowBreaks, §18.3.1.14 colBreaks). */
  manualBreaks: boolean;
}

/** A file waiting for its password ([MS-OFFCRYPTO]). */
interface PendingFile {
  bytes: Uint8Array;
  name: string;
  path?: string;
}

type SecurityPanel =
  | { kind: 'savePassword' }
  | { kind: 'editRanges' }
  | { kind: 'unshare' }
  | { kind: 'protect'; workbook: boolean }
  | { kind: 'unprotect'; workbook: boolean; wrong: boolean };

const XLSX_MIME = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
const ZOOMS = [0.5, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 2];
/** Fonts offered by the symbol picker besides the active cell's font. */
const SYMBOL_FONTS = [
  'Calibri',
  'Arial',
  'Times New Roman',
  'Tahoma',
  'Carlito',
  'Liberation Sans',
];
/** Selections larger than this skip the status-bar statistics. */
/** Selections above this many cells get their statistics after a short pause. */
const STATS_ASYNC = 50_000;
/** A sheet without merged ranges (one object: the selection does not change identity). */
const NO_MERGES: Merge[] = [];
/** Pause after a key before a Flash Fill suggestion is asked for (ms). */
const FLASH_HINT_DELAY = 150;
/** Most suggested cells drawn at once (the visible ones). */
const FLASH_HINT_SHOWN = 300;

/** A Flash Fill suggestion for the text typed in (`row`, `col`). */
interface FlashHint {
  sheet: number;
  row: number;
  col: number;
  text: string;
  /** Other cells of the column (rows) or of the row (`across`: columns) and what they would get. */
  cells: [number, string][];
  across: boolean;
}
/** Selection statistics in the order the status bar shows them: item id, label key. */
const STAT_ITEMS: readonly (readonly [string, string])[] = [
  ['average', 'sheetEditor.average'],
  ['count', 'sheetEditor.count'],
  ['numericalCount', 'statusBar.numericalCount'],
  ['min', 'statusBar.min'],
  ['max', 'statusBar.max'],
  ['sum', 'sheetEditor.sum'],
];
const STAT_TEST_IDS: Record<string, string> = { numericalCount: 'numerical-count' };
const NO_STATS: RangeStats = {
  sum: 0,
  count: 0,
  numbers: 0,
  average: null,
  min: null,
  max: null,
};
const statsKeyOf = (sheet: number, ranges: Range[], revision: number) =>
  `${sheet}:${ranges.map((r) => `${r.r0},${r.c0},${r.r1},${r.c1}`).join(';')}:${revision}`;

/** Preview colours of the cell style gallery (fill, text). */
const STYLE_PREVIEW: Record<string, [string, string, boolean]> = {
  Normal: ['FFFFFF', '1B1F24', false],
  Good: ['D8F3E3', '1E6B3C', false],
  Bad: ['FADBD8', '9B1C1C', false],
  Neutral: ['FDF0C4', '7A5A00', false],
  Title: ['FFFFFF', '1F3A5F', true],
  'Heading 1': ['FFFFFF', '1F3A5F', true],
  'Heading 2': ['FFFFFF', '1F3A5F', true],
  Total: ['FFFFFF', '1B1F24', true],
  Note: ['FFF8D6', '1B1F24', false],
};

/** Wall-clock time (recent files). */
const nowMs = () => Date.now();

const toRange = (r: Range): SheetRange => ({ r0: r.r0, c0: r.c0, r1: r.r1, c1: r.c1 });
/** No object selected (one array, so effects do not run again). */
const NO_OBJECTS: readonly SheetDrawing[] = [];
const NO_SHAPES: number[] = [];

const norm = (s: string) => s.replace(/\r\n?/g, '\n').replace(/\n$/, '');

/** Numbers workbook loads; only the latest started one is shown. */
class LoadTickets {
  private n = 0;
  next(): number {
    this.n += 1;
    return this.n;
  }
  /** Any load still running is not shown any more. */
  cancel(): void {
    this.n += 1;
  }
  isLatest(ticket: number): boolean {
    return ticket === this.n;
  }
}

export function BlueSheetEditor(props: BlueSheetEditorProps) {
  const [i18n] = useState(() => createI18n(props.language));
  const [labels] = useState(() => () => ({
    ok: i18n.t('dlg.ok'),
    cancel: i18n.t('dlg.cancel'),
    close: i18n.t('dlg.close'),
  }));
  return (
    <I18nextProvider i18n={i18n}>
      <DialogButtonLabels value={labels}>
        <SheetEditorInner {...props} />
      </DialogButtonLabels>
    </I18nextProvider>
  );
}

interface EditState {
  pos: CellPos;
  text: string;
  /** Started with F2 / double-click: arrows move the caret instead of the cell. */
  inPlace: boolean;
  /** Number format the cell takes when the proposed formula is entered (auto total). */
  numFmt?: string;
  /** Sheet of the edited cell (another sheet may be shown while picking references). */
  sheet?: number;
  /** A percent sign came with the first digit. */
  percent?: boolean;
  /** Began with the content of the cell: parts of it with fonts of their own keep them. */
  opened?: boolean;
  /** The arrows point at the cells of a reference. */
  pointing?: boolean;
}

type DialogState =
  | { kind: 'format'; tab?: FormatCellsTab }
  /** Column width (characters) / row height (points). */
  | { kind: 'size'; rows: boolean; initial: number }
  /** Insert / Delete cells: how the other cells shift. */
  | { kind: 'cells'; insert: boolean }
  /** Merging several filled cells keeps only the upper-left value. */
  | { kind: 'mergeWarn'; center: boolean; across: boolean }
  /** Writing over cells that hold data: asked first, `run` does the write. */
  | { kind: 'replaceWarn'; run: () => void }
  | { kind: 'lostWarn'; run: () => void }
  /** Create table: its range and whether the first row holds the names. */
  | { kind: 'table'; range: string; headers: boolean; style?: string; query?: boolean }
  | { kind: 'link'; row: number; col: number; link: CellLink | null; text: string; locked: boolean }
  | ObjectDialog
  | { kind: 'recentSources' }
  | { kind: 'connections' }
  | { kind: 'forecast'; range: SheetRange; info: ForecastInfo }
  | { kind: 'sort' }
  /** A quick sort of one column inside a wider block: expand the selection? */
  | { kind: 'sortWarning'; descending: boolean; col: number; range: SheetRange }
  /** Defined names: the Name Manager, New name, Create from Selection. */
  | { kind: 'nameManager' }
  | { kind: 'editLinks' }
  /** Home › Fill › Series. */
  | { kind: 'series'; firstIsDate: boolean }
  | { kind: 'defineName' }
  | { kind: 'createNames'; guess: { top: boolean; left: boolean } }
  | { kind: 'applyNames' }
  | { kind: 'outlineSettings' }
  | { kind: 'advancedFilter' }
  /** Dialogs of the Home tab with commands of their own (homeExtras.tsx). */
  | { kind: 'home'; open: HomeDialog }
  | { kind: 'cfManage' }
  | { kind: 'dv' }
  | { kind: 'goalSeek' }
  | { kind: 'scenarios' }
  | { kind: 'sparklineInsert'; type?: 'column' | 'stacked' }
  | { kind: 'sparklineOptions' }
  | { kind: 'sparklineData'; single?: boolean }
  | { kind: 'tableRename' }
  | { kind: 'tableResize' }
  | { kind: 'tableAlt' }
  | { kind: 'tableTotals' }
  | { kind: 'checkDocument'; tab?: CheckTab }
  | { kind: 'stats'; stats: SheetStats }
  | { kind: 'dataTable' }
  | { kind: 'solver' }
  | { kind: 'analysis' }
  | { kind: 'textToColumns' }
  | { kind: 'dedupe' }
  | { kind: 'consolidate' }
  | { kind: 'subtotal' }
  | { kind: 'chart'; index: number | null }
  | { kind: 'chartData'; index: number }
  | { kind: 'chartMove'; index: number }
  | { kind: 'zoom' }
  | { kind: 'goto' }
  | { kind: 'pageSetup'; tab?: 'margins' | 'headerFooter' | 'sheet' }
  | { kind: 'printPreview' }
  | { kind: 'customViews' }
  | { kind: 'tempViews' }
  | { kind: 'pivot'; chart?: boolean }
  | { kind: 'recommendedPivots' }
  | { kind: 'pivotField'; pivot: PivotInfo; field: number }
  | { kind: 'pivotValue'; pivot: PivotInfo; idx: number; start?: PivotShowAs }
  | { kind: 'pasteName' }
  | { kind: 'pivotOptions'; pivot: PivotInfo }
  | { kind: 'pivotPages'; pivot: PivotInfo }
  /** The field to add below the innermost one of an axis. */
  | { kind: 'pivotDetail'; pivot: PivotInfo; axis: 'rows' | 'cols' }
  | { kind: 'pivotCalc'; pivot: PivotInfo }
  | { kind: 'pivotCalcItem'; pivot: PivotInfo }
  | { kind: 'pivotMove'; pivot: PivotInfo }
  | { kind: 'moveCopySheet' }
  | { kind: 'unhideSheet' }
  | { kind: 'pivotSource'; pivot: PivotInfo }
  /** Slicers / timelines to insert over the fields of a pivot table. */
  | { kind: 'frameInsert'; pivot: PivotInfo; frames: 'slicer' | 'timeline' }
  /** Slicers to insert over the columns of a table. */
  | { kind: 'tableSlicers'; table: TableInfo }
  /** Asks before the table becomes plain cells or loses its query. */
  | { kind: 'tableWarn'; what: 'convert' | 'unlink'; run: () => unknown }
  /** Options and report connections of a slicer / timeline of the sheet. */
  | { kind: 'frameOptions'; frames: 'slicer' | 'timeline'; index: number }
  | { kind: 'message'; title: string; message: string };

type MenuState = { kind: string; x: number; y: number };

/** Cursors over the column / row headers: a small black arrow pointing into the grid. */
const arrowCursor = (path: string, hx: number, hy: number, fallback: string) =>
  `url("data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><path d='${path}' fill='black' stroke='white' stroke-width='1'/></svg>`,
  )}") ${hx} ${hy}, ${fallback}`;
const HEADER_CURSOR_DOWN = arrowCursor('M6.5 1.5h3v7h3l-4.5 6-4.5-6h3z', 8, 15, 's-resize');
const HEADER_CURSOR_RIGHT = arrowCursor('M1.5 6.5v3h7v3l6-4.5-6-4.5v3z', 15, 8, 'e-resize');

/** A 2D context for measuring text (shared; created on first use). */
let measuring: CanvasRenderingContext2D | null | undefined;
function measureContext(): CanvasRenderingContext2D | null {
  if (measuring === undefined)
    measuring =
      typeof document === 'undefined' ? null : document.createElement('canvas').getContext('2d');
  return measuring;
}

type Drag =
  | { kind: 'select' }
  /** Dragging over the column (or row) headers from `anchor`. */
  | { kind: 'headers'; rows: boolean; anchor: number }
  /** Picking a reference for the formula being typed. */
  | { kind: 'point' }
  | { kind: 'fill'; source: Range }
  /** Dragging the selection by its border (Ctrl: copy). */
  | { kind: 'move'; source: Range; start: CellPos; to: Range | null }
  | { kind: 'resize'; rows: boolean; index: number; start: number; size: number }
  /** Moving (or, with `resize`, sizing) a diagram, slicer or timeline: anchors in cells. */
  | {
      kind: 'frame';
      /** The frame of a slicer or timeline, else a SmartArt diagram (CORE-SMART-005). */
      frame?: 'slicer' | 'timeline';
      index: number;
      resize: boolean;
      start: CellPos;
      from: [number, number];
      to: [number, number];
    };

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

function SheetEditorInner({
  platform,
  theme: themeSetting = 'auto',
  onLanguageChange,
}: BlueSheetEditorProps) {
  const { t, i18n } = useTranslation();
  // A new workbook never saved (the organization's default format applies to it), and one
  // last saved as OpenDocument (Save keeps that type); the changes not saved yet.
  const [saveState] = useState(() => new SaveTarget(platform.window.leave));
  // Macro recorder (CORE-SCRIPT-002): it sees every sheet host call the editor makes.
  const [recorder] = useState(() => new ScriptRecorder('sheet'));
  // Sheets selected together: edits of the one shown are made on all of them.
  const [sheetGroup] = useState(() => new SheetGroup());
  const grouped = useSyncExternalStore(sheetGroup.subscribe, sheetGroup.get);
  const host = useMemo(
    () =>
      platform.sheet
        ? groupedSheetHost(
            countSheetChanges(recordSheetHost(platform.sheet, recorder), saveState.changes),
            sheetGroup.get,
          )
        : platform.sheet,
    [platform.sheet, recorder, saveState, sheetGroup],
  );
  const [, setRecorderTick] = useState(0);
  useEffect(() => recorder.subscribe(() => setRecorderTick((n) => n + 1)), [recorder]);
  // The theme picked in File › Options (remembered) wins over the editor's own setting.
  const theme = useResolvedTheme(useThemePref(themeSetting));
  // Decimal separator of the numbers: the engine names it (the region's); until it answers, the
  // one of the interface's language.
  const [engineDecimal, setEngineDecimal] = useState<',' | '.' | null>(null);
  const decimal: ',' | '.' = engineDecimal ?? (i18n.language === 'en-US' ? '.' : ',');
  /** The separators of the system, shown in File › Options. */
  const [systemSeparators, setSystemSeparators] = useState<Separators | null>(null);
  const ownSeparators = useSeparatorsPref();
  /** Language tag that writes numbers of the interface with these separators. */
  const numberLocale = decimal === ',' ? 'vi-VN' : 'en-US';

  const [info, setInfo] = useState<WorkbookInfo | null>(null);
  /** The template the open workbook was created from (CORE-FMT-001: "Edit template"). */
  const [templateFile, setTemplateFile] = useState<PendingFile | null>(null);
  /** "Save as" file type dialog. */
  const [saveAsType, setSaveAsType] = useState(false);
  // Type preselected in the Save as dialog: the organization's ODF default for a new workbook.
  const [saveAsPreferred, setSaveAsPreferred] = useState<string | undefined>();
  /** PDF/A, tagged PDF and bookmarks dialog (CORE-FMT-002). */
  const [pdfOptions, setPdfOptions] = useState(false);
  const [fileName, setFileName] = useState('');
  const [sheet, setSheet] = useState(0);
  /** The sheet shown now (read by BlueScript runs). */
  const sheetNow = useRef(sheet);
  useEffect(() => {
    sheetNow.current = sheet;
  }, [sheet]);
  /** Where the user moved to; `selection` is what that selects (merged cells, see
   * `mergedSelection.ts`). Movement goes on from here, everything else uses `selection`. */
  const [position, setSelection] = useState<Selection>(single({ row: 0, col: 0 }));
  const merges = info?.sheets[sheet]?.merges ?? NO_MERGES;
  const selection = useMemo(() => shownSelection(position, merges), [position, merges]);
  /** The selection now (read by add-ins, CORE-ADDIN-001). */
  const selectionNow = useRef(selection);
  useEffect(() => {
    selectionNow.current = selection;
  }, [selection]);
  const [scroll, setScroll] = useState({ x: 0, y: 0 });
  const [size, setSize] = useState({ w: 800, h: 500 });
  /** Size of the sheet in points, with room for the view, and the `scale` it was worked out for. */
  const [content, setContent] = useState<{
    w: number;
    h: number;
    sheet: number | null;
    scale: number;
  }>({ w: 2000, h: 4000, sheet: null, scale: 0 });
  /** The sheet whose own zoom is the one shown, as `loadSeq:sheet`. */
  const [zoomed, setZoomed] = useState('');
  const [zoom, setZoom] = useState(1);
  const [edit, setEdit] = useState<EditState | null>(null);
  const [barText, setBarText] = useState('');
  // From the engine when the drawn grid cannot be read (see localRects).
  const [engineSelRect, setSelRect] = useState<Rect | null>(null);
  const [engineActiveRect, setActiveRect] = useState<Rect | null>(null);
  /** The formula bar shows several lines (Ctrl+Shift+U). */
  const [barExpanded, setBarExpanded] = useState(false);
  // What End, F8 and Shift+F8 switched on (`sheetKeys.ts`).
  const [modes, setModes] = useState<GridModes>(NO_MODES);
  const [barShown, toggleBar] = useFormulaBar(platform.shell);
  const [status, setStatus] = useState('');
  // Quick Analysis panel and Insert › Recommended charts (CORE-DESIGN-001).
  const [quickOpen, setQuickOpen] = useState(false);
  const [fnDialog, setFnDialog] = useState(false);
  /** Function Arguments: its call, and the entry it was opened from (back on Cancel). */
  const [fnArgs, setFnArgs] = useState<{
    target: FunctionCallTarget;
    entry: EditState;
    back: EditState | null;
  } | null>(null);
  const [fnText, setFnText] = useState('');
  const [recommendOpen, setRecommendOpen] = useState(false);
  /** Cells converted from TCVN3 / VNI fonts to Unicode on open (0 = no notice). */
  const [legacyNotice, setLegacyNotice] = useState(0);
  /** What the opened binary workbook has and is not shown; saving asks once. */
  const [lostNotice, setLostNotice] = useState<string[]>([]);
  /** The opened file is signed: a change takes its signatures away. */
  const [signedNotice, setSignedNotice] = useState(false);
  const [lostAsk, setLostAsk] = useState(false);
  const [stats, setStats] = useState<(RangeStats & { key: string }) | null>(null);
  /** Split panes of the grid (View › Window › Split); a view of this window only. */
  const [split, setSplit] = useState<SheetSplit | null>(null);
  const [renaming, setRenaming] = useState<number | null>(null);
  /** When the sheet name box opened: the grid's deferred focus right after is ignored. */
  const renameOpened = useRef(0);
  useEffect(() => {
    if (renaming !== null) renameOpened.current = performance.now();
  }, [renaming]);
  const [revision, setRevision] = useState(0);
  const [loadSeq, setLoadSeq] = useState(0);
  const [fmt, setFmt] = useState<CellFormatState | null>(null);
  // The in-cell editor draws with the cell's own bundled font (no jump of the text when
  // editing starts); its metrics place the baseline where the engine draws it.
  const cellFamily = cellFontFor(fmt?.fontName);
  const [cellFontMetrics, setCellFontMetrics] = useState<Record<string, FontMetrics | null>>({});
  useEffect(() => {
    let live = true;
    void loadCellFonts(platform.fonts, cellFamily).then(
      (m) => live && setCellFontMetrics((f) => (cellFamily in f ? f : { ...f, [cellFamily]: m })),
    );
    return () => {
      live = false;
    };
  }, [platform.fonts, cellFamily]);
  const [presets, setPresets] = useState<{
    numberFormats: NumberPreset[];
    cellStyles: string[];
    pivotStyles: string[];
  }>({
    pivotStyles: [],
    numberFormats: [],
    cellStyles: [],
  });
  const [dialog, setDialog] = useState<DialogState | null>(null);
  // Sparkline group of the active cell (SHEET-SPARK-001): the contextual tab and its commands.
  const sparklines = useSparklines(host, sheet, revision);
  const themeColors = useSheetTheme(host, revision);
  const fonts = useSheetFonts(host);
  const themeFonts = useThemeFonts(host, revision);
  const sparkGroup = groupAt(sparklines, selection.active.row, selection.active.col);
  // Table of the active cell (SHEET-TABLE-001): the Table Design contextual tab.
  const tables = useTables(host, sheet, revision);
  const rangeNames = useRangeNames(host, revision);
  const activeTable = tableAt(tables, selection.active.row, selection.active.col);
  const manualBreaks = info?.sheets[sheet]?.manualBreaks ?? false;
  const tableAuto = useMemo(
    () => (tables ? { autoExpand: tables.autoExpand, autoCalc: tables.autoCalc } : null),
    [tables],
  );
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [filterMenu, setFilterMenu] = useState<{ col: number; x: number; y: number } | null>(null);
  const [dvList, setDvList] = useState<string[] | null>(null);
  /** The open drop-down of entries under the active cell (validation list or Alt+Down). */
  const [pick, setPick] = useState<{ items: string[]; index: number } | null>(null);
  /** Cells marked by the last copy / cut (moving border) until Esc, an entry or a paste. */
  const [copyMark, setCopyMark] = useState<{
    sheet: number;
    range: Range;
    cut: boolean;
    /** The other copied ranges. */
    areas: Range[];
  } | null>(null);
  /** Cut cells and the other windows. */
  const [cuts] = useState(() => new CutDesk());
  useEffect(() => {
    const bus = platform.channel?.(CUT_CHANNEL);
    return bus && cuts.open(bus);
  }, [platform, cuts]);
  const [copyRect, setCopyRect] = useState<{ mark: object; rects: (Rect | null)[] } | null>(null);
  /** Size of the row / column headers on screen (px), for their selection highlight. */
  const [headers, setHeaders] = useState<{ w: number; h: number } | null>(null);
  /** Caret of the edit (argument hint, completion list). */
  const [caret, setCaret] = useState(0);
  /** Function names of the engine (completion while typing a formula). */
  const fnNames = useRef<string[] | null>(null);
  /** Completion list of function names: where the typed name starts, the matches. */
  const [fnPick, setFnPick] = useState<{ from: number; items: string[]; index: number } | null>(
    null,
  );
  /** The reference being picked with the arrow keys / mouse (point mode). */
  const picking = useRef<{
    start: number;
    end: number;
    anchor: CellPos;
    focus: CellPos;
    /** Sheet the reference is picked on. */
    sheet?: number;
    /** Only the sheet is picked so far (`Sheet2!`): the next arrow / click picks the cell. */
    pending?: boolean;
  } | null>(null);
  /** Enter after a run of Tabs goes to the next row of the column the run started in. */
  const tabRun = useRef<{ startCol: number; at: CellPos } | null>(null);
  /** Text entries of the column around the edited cell (AutoComplete). */
  const entries = useRef<{ key: string; list: string[] } | null>(null);
  /** Boxes of the references of the formula being typed (coloured borders). */
  const [refBoxes, setRefBoxes] = useState<{
    text: string;
    sheet: string;
    boxes: (Rect & { color: string })[];
  } | null>(null);
  /** The active cell has a data validation rule (inputs are checked). */
  const [hasRule, setHasRule] = useState(false);
  /** The input message of the active cell's rule. */
  const [prompt, setPrompt] = useState<{ title: string; text: string } | null>(null);
  const entryQuestion = useEntryQuestion();
  const askEntry = entryQuestion.ask;
  /** A dialog waits for a range of the sheet. */
  const [rangeRequest, setRangeRequest] = useState<RangeRequest | null>(null);
  const [painter, setPainter] = useState<Range | null>(null);
  /** Format painter kept on after a double click; when it was turned on. */
  const [painterKeep, setPainterKeep] = useState({ sticky: false, at: 0 });
  const [fillRect, setFillRect] = useState<Rect | null>(null);
  /** What the selected chart has. */
  const [chartInfo, setChartInfo] = useState<ChartInfo | null>(null);
  const frameTarget = useRef<{ from: [number, number]; to: [number, number] } | null>(null);
  const [guide, setGuide] = useState<{ x?: number; y?: number } | null>(null);
  /** Size tip shown while a column / row boundary is dragged (CSS px in the grid). */
  const [sizeTip, setSizeTip] = useState<{ x: number; y: number; text: string } | null>(null);
  /**
   * Geometry of the grid as last drawn (points) and the zoom it was drawn at: clicks are
   * hit-tested and the selection drawn from it in the same frame (no engine round trip).
   */
  const [grid, setGrid] = useState<{ g: GridGeometry; scale: number } | null>(null);
  const overlayRef = useRef<HTMLCanvasElement>(null);
  const [cursor, setCursor] = useState('cell');
  /** The Format chart pane (CORE-CHART-005). */
  const [chartFormatOpen, setChartFormatOpen] = useState(false);
  /** The chart element Current Selection is on. */
  const [chartElement, setChartElement] = useState('chartArea');
  /** Selected SmartArt diagram, its anchors and on-screen box (px) (CORE-SMART-005). */
  const [smartArt, setSmartArt] = useState<number | null>(null);
  const [smartInfo, setSmartInfo] = useState<SheetSmartArtInfo | null>(null);
  /** Steps on the diagram the engine has not answered yet: `smartInfo` is ahead of it. */
  const smartSteps = useMemo(() => pendingSteps(), []);
  /** Selected pictures, shapes, groups and charts; they belong to one sheet of one opened file. */
  const [shapeAt, setShapeAt] = useState<{ key: string; list: number[] } | null>(null);
  const shapeKey = `${loadSeq}:${sheet}`;
  /** Every selected object, the last clicked one last. */
  const picks = shapeAt?.key === shapeKey ? shapeAt.list : NO_SHAPES;
  const object = picks.at(-1) ?? null;
  const { indexes: shapes, charts } = useMemo(() => objectsOf(picks), [picks]);
  const shape = shapes.at(-1) ?? null;
  /** The chart that is selected alone: its tabs, panes and buttons are there. */
  const chart = picks.length === 1 ? (charts[0] ?? null) : null;
  /** The cells are selected, not a chart or another object over them. */
  const cellsPicked = smartArt === null && object === null;
  const selectShapes = useCallback(
    (list: ObjectId[]) => setShapeAt(list.length ? { key: shapeKey, list } : null),
    [shapeKey],
  );
  /** Selects a chart of the sheet alone. */
  const selectChart = useCallback((index: number) => selectShapes([~index]), [selectShapes]);
  /** Typing into the selected shape. */
  const shapeText = useRef<ShapeTextHandle>(null);
  /** The object whose text is to be opened (its key and place). */
  const [shapeOpen, setShapeOpen] = useState<string | null>(null);
  /** Copied objects, and the text put on the clipboard for them. */
  const [copied] = useState(() => new LastCopy());
  const clearShape = useCallback(() => setShapeAt(null), []);
  /**
   * Deselects the objects `run` deletes before the engine answers, so that one clicked meanwhile
   * stays selected. They are selected again when it refused and nothing else is.
   */
  const deleting = useCallback(async (run: () => Promise<unknown>) => {
    let was: typeof shapeAt = null;
    setShapeAt((now) => {
      was = now;
      return null;
    });
    if ((await run()) === null) setShapeAt((now) => now ?? was);
  }, []);
  const [smartBox, setSmartBox] = useState<Rect | null>(null);
  const [smartArtDialog, setSmartArtDialog] = useState<{
    mode: 'insert' | 'edit';
    index: number | null;
    initial: SmartArtDraft;
  } | null>(null);
  /** "Save as template…" of the selected chart is open. */
  const [saveTemplate, setSaveTemplate] = useState(false);
  const [pivots, setPivots] = useState<{ sheet: number; list: PivotInfo[] }>({
    sheet: -1,
    list: [],
  });
  /** The field list shows when the active cell is inside a pivot table. */
  const [pivotPanel, setPivotPanel] = useState(true);
  /** Threaded comments side panel ([MS-XLSX] threaded comments). */
  const [commentsOpen, setCommentsOpen] = useState(false);
  // Show Changes / version history pane (CORE-VERSION-001).
  const [versionsOpen, setVersionsOpen] = useState(false);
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
    () =>
      platform.sheet
        ? platform.sheet.exec<VbaProjectInfo>({ cmd: 'vbaProject' })
        : Promise.reject(new Error('no sheet engine')),
    [platform.sheet],
  );
  // Task pane layout of BlueSheet, remembered per app (CORE-UI-006).
  const [paneLayout, setPaneLayout] = useTaskPaneLayout('sheet', platform.preferences);
  // The comments pane comes back when it was left open (CORE-UI-006); the PivotTable field
  // list follows the active cell, version history and the other panes are contextual.
  useRememberOpenTaskPanes(paneLayout, setPaneLayout, commentsOpen ? ['comments'] : [], (ids) => {
    if (ids.includes('comments')) setCommentsOpen(true);
  });
  const [threads, setThreads] = useState<SheetThreadInfo[]>([]);
  /** The notes of the sheet, for the commands; their boxes are read by `NotesLayer`. */
  const [notes, setNotes] = useState<readonly NoteState[]>([]);
  const [notesLink] = useState(() => new NotesLink());
  /** Symbol picker panel (insert into the cell being edited, else the active cell). */
  const [symbolsOpen, setSymbolsOpen] = useState(false);
  /** The equation box is open for these equations. */
  const [equationBox, setEquationBox] = useState<EquationBox | null>(null);
  /** The window or screen a part of is being picked from. */
  const [screenClip, setScreenClip] = useState<Uint8Array | null>(null);
  const [iconsOpen, setIconsOpen] = useState(false);
  /** Clipboard history panel (Edit group launcher). */
  const [clipPanel, setClipPanel] = useState(false);
  /** The last paste of copied cells while its mode can change (paste options button). */
  const [pasteUi, setPasteUi] = useState<{
    n: number;
    mode: SheetPasteChoice;
    base: SheetPasteBase;
    /** The selection the paste set: another selection ends the paste options. */
    sel: Selection;
  } | null>(null);
  /** The last fill-handle fill while Auto Fill Options can redo it another way. */
  const [fillUi, setFillUi] = useState<{
    n: number;
    mode: AutoFillMode;
    source: SheetRange;
    target: SheetRange;
    sel: Selection;
  } | null>(null);
  /** The last copy was a cut (pasted once: no paste options). */
  const [lastCut, setLastCut] = useState(false);
  const pivotLabels = usePivotLabels();

  const scrollerRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const barRef = useRef<HTMLTextAreaElement>(null);
  /** The pages of the page layout view, while it is shown. */
  const pageLayoutRef = useRef<HTMLDivElement | null>(null);
  const spellInputs = useMemo(() => [inputRef, barRef], []);
  // Ctrl+wheel zooms the grid by 10 % steps (not the page).
  const gridShown = !!info;
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const step = e.deltaY < 0 ? 0.1 : -0.1;
      const lo = ZOOMS[0] ?? 0.5;
      const hi = ZOOMS[ZOOMS.length - 1] ?? 2;
      setZoom((z) => Math.min(hi, Math.max(lo, Math.round((z + step) * 10) / 10)));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [gridShown]);
  /** Input that last had the caret while editing (the symbol picker inserts there). */
  const lastInput = useRef<'cell' | 'bar'>('cell');
  const glyphs = useMemo(() => (host ? new GlyphStore(host) : null), [host]);
  // Pictures in cells and IMAGE pictures of the display list (SHEET-CELL-001).
  const cellImages = useMemo(() => (host ? new ImageStore(sheetMediaSource(host)) : null), [host]);
  // Closing the editor releases the decoded pictures (CORE-PERF-001).
  useEffect(() => () => cellImages?.clear(), [cellImages]);
  const renderSeq = useRef(0);
  const drag = useRef<Drag | null>(null);
  const fillTo = useRef<Range | null>(null);
  /** Cells are being selected with the mouse: the Name Box tells how many. */
  const [dragSelecting, setDragSelecting] = useState(false);
  const composing = useRef(false);
  /** TSV text of our last copy (paste uses the internal cell records when it matches). */
  const [lastCopy, setLastCopy] = useState<string | null>(null);
  /** Other ranges of a Ctrl multi-range selection (the current one is `selection`). */
  const [extra, setExtra] = useState<Range[]>([]);
  const [engineExtraRects, setExtraRects] = useState<Rect[]>([]);
  /** Sheet whose invalid data is circled (`null`: none). */
  const [circlesOn, setCirclesOn] = useState<number | null>(null);
  const [circleRects, setCircleRects] = useState<CircleRect[]>([]);
  const [passwordPrompt, setPasswordPrompt] = useState<{
    file: PendingFile;
    wrong: boolean;
  } | null>(null);
  const [security, setSecurity] = useState<SecurityPanel | null>(null);
  const [tabMenu, setTabMenu] = useState<{ sheet: number; x: number; y: number } | null>(null);
  const [dragTab, setDragTab] = useState<number | null>(null);
  const [macroBanner, setMacroBanner] = useState(false);
  const hovering = useRef(false);

  // Documents keep their size on screen when the system's text size changes.
  useSyncExternalStore(onTextScaleChange, textScale);
  const scale = pxPerPt() * zoom;
  /** The columns run right to left (§18.3.1.87). */
  const rtl = !!info?.sheets[sheet]?.rtl;
  const view: SheetView = useMemo(
    () => ({
      sheet,
      scrollX: scroll.x,
      scrollY: scroll.y,
      width: size.w / scale,
      height: size.h / scale,
      ...(rtl ? { rtl } : {}),
    }),
    [sheet, scroll, size, scale, rtl],
  );
  const summary = info?.sheets[sheet];
  const hidden: HiddenSpans = useMemo(
    () => ({ rows: summary?.hiddenRows ?? [], cols: summary?.hiddenCols ?? [] }),
    [summary],
  );

  const fail = useCallback(
    (e: unknown) => {
      const message = e instanceof Error ? e.message : String(e);
      // Changing part of an array formula is refused with a message.
      if (message.includes(ARRAY_PART))
        setDialog({
          kind: 'message',
          title: t('sheetEditor.arrayFormula.title'),
          message: t('sheetEditor.arrayFormula.partRefused'),
        });
      // So is writing where a merged range would hide it, or tearing one apart.
      else if (message.includes(MERGED_PART) || message.includes(MERGED_SIZE))
        setDialog({
          kind: 'message',
          title: t('sheetEditor.mergedCells.title'),
          message: t(
            message.includes(MERGED_PART)
              ? 'sheetEditor.mergedCells.part'
              : 'sheetEditor.mergedCells.size',
          ),
        });
      // Inserted or deleted cells would tear a table.
      else if (message.includes(TABLE_PART))
        setDialog({
          kind: 'message',
          title: t('sheetEditor.tablePart.title'),
          message: t('sheetEditor.tablePart.refused'),
        });
      else if (message.includes(OWN_VIEW_SORT))
        setDialog({
          kind: 'message',
          title: t('sheetViews.ownTitle'),
          message: t('sheetViews.ownSortRefused'),
        });
      // Refusals of sheet / workbook protection get their own message.
      else if (message.includes(SHEET_PROTECTED)) setStatus(t('sheetEditor.protection.refused'));
      else if (message.includes(WORKBOOK_PROTECTED))
        setStatus(t('sheetEditor.protection.workbookRefused'));
      else if (message.includes(WRONG_PROTECTION_PASSWORD))
        setStatus(t('sheetEditor.protection.wrongPassword'));
      // CORE-SEC-001: the workbook is open read-only.
      else if (message.includes(SECURITY_ERRORS.readOnly)) setStatus(t('protect.err.readOnly'));
      else setStatus(t('sheetEditor.error', { message: engineErrorText(t, e) ?? message }));
    },
    [t],
  );

  /** Where a sheet is scrolled to, maybe past its used cells: there is room for the view there. */
  const room = useRef<{ sheet: number; x: number; y: number } | null>(null);
  const makeRoom = useCallback(
    (to: number, at: { x: number; y: number }) => {
      room.current = { sheet: to, ...at };
      // Another sheet has a zoom of its own: its room is made once it is shown.
      const [w, h] = [at.x + size.w / scale, at.y + size.h / scale];
      setContent((c) => ({ ...c, w: Math.max(c.w, w), h: Math.max(c.h, h) }));
    },
    [size, scale],
  );

  const {
    enter: enterSheet,
    opened: openedPlaces,
    store: storePlaces,
    placeFor,
    scrollSheet,
  } = usePlaces({
    host: host ?? null,
    info,
    sheet,
    selection,
    scroll,
    scale,
    scroller: scrollerRef,
    // A place in points is a place in pixels once the sheet has its zoom.
    laidOut:
      content.scale === scale && (loadSeq === 0 || zoomed === `${loadSeq}:${sheet}`)
        ? content.sheet
        : null,
    makeRoom,
  });
  /** The workbook as a file, with the places its sheets are at. */
  const fileBytes = useCallback(
    async (format: Parameters<SheetHost['save']>[0]) => {
      if (!host) throw new Error('no workbook');
      await storePlaces(sheetGroup.get()).catch(() => {});
      saveState.writing();
      return host.save(format, sheet);
    },
    [host, sheet, sheetGroup, storePlaces, saveState],
  );

  // ------------------------------------------------------------- loading

  const loaded = useCallback(
    (wb: WorkbookInfo, name: string, places: SheetPlaces | null) => {
      // Pictures of the previous workbook (media part names repeat across files).
      cellImages?.clear();
      saveState.changes.saved();
      setInfo(wb);
      setLegacyNotice(wb.legacyConverted ?? 0);
      setLostNotice(wb.lost ?? []);
      setSignedNotice(false);
      setLostAsk(!!wb.lost?.length);
      setFileName(name);
      // Its size is that of the workbook before.
      setContent((c) => ({ ...c, sheet: null }));
      sheetGroup.open(places?.group ?? []);
      const first = openedPlaces(wb, places);
      setSheet(first.sheet);
      setSelection(first.selection);
      setScroll({ x: 0, y: 0 });
      setPainter(null);
      setLastCopy(null);
      copied.setCells(null);
      setExtra([]);
      setMacroBanner(!!wb.macros);
      setLoadSeq((n) => n + 1);
      setRevision((r) => r + 1);
      setStatus('');
      platform.window.setTitle(`${name} — ${t('app.sheet')}`);
    },
    [platform, t, cellImages, copied, openedPlaces, saveState, sheetGroup],
  );

  /**
   * Opens a workbook (file or new). Only the most recently *started* load is
   * shown: a slower earlier one (the start-up blank workbook, a previous file)
   * must not reset the selection of the file the user opened afterwards.
   */
  const [loadTicket] = useState(() => new LoadTickets());
  // Busy from mount until the start-up workbook (or a file) is shown.
  const [loading, setLoading] = useState(true);
  const [searchOpen, setSearchOpen] = useState(false);
  /** Help › Show Training. */
  const [trainingOpen, setTrainingOpen] = useState(false);
  useCommandSearchShortcut(() => setSearchOpen(true));
  const load = useCallback(
    async (start: () => Promise<WorkbookInfo>, name: string): Promise<boolean> => {
      const ticket = loadTicket.next();
      try {
        await null;
        setLoading(true);
        const wb = await start();
        // The sheet the file shows first, and where each one was left.
        const places = await host?.exec<SheetPlaces>({ cmd: 'places' }).catch(() => null);
        const latest = loadTicket.isLatest(ticket);
        if (latest) loaded(wb, name, places ?? null);
        return latest;
      } finally {
        if (loadTicket.isLatest(ticket)) setLoading(false);
      }
    },
    [host, loaded, loadTicket],
  );

  /** Opens a file; an encrypted one ([MS-OFFCRYPTO]) asks for its password. */
  const openFile = useCallback(
    async (f: PendingFile, password?: string, editTemplate = false): Promise<boolean> => {
      if (!host) return false;
      try {
        // CORE-FMT-001: a template (.xltx / .xltm) starts a new, untitled workbook of the
        // matching type unless the user asked to edit the template itself.
        let fromTemplate = false;
        let shown = f.name;
        await load(async () => {
          const wb = await host.open(f.bytes, f.name, password);
          const plan = planOpen(wb.variant, f.name, editTemplate);
          setTemplateFile(plan.variant?.template ? f : null);
          if (!plan.saveAs) return wb;
          await host.exec({ cmd: 'saveFormat', ext: plan.saveAs });
          fromTemplate = true;
          shown = plan.name;
          return { ...wb, name: plan.name, variant: plan.saveAs };
        }, f.name).then((isShown) => {
          // Only when this file is the one shown (a later load may have replaced it).
          if (isShown) {
            saveState.reset(false);
            saveState.file.opened(fromTemplate ? null : f.path);
            setSignedNotice(!fromTemplate && looksSigned(f.bytes));
          }
          if (fromTemplate) {
            setFileName(shown);
            setStatus(t('fileVariants.fromTemplate', { name: f.name }));
          }
        });
        return true;
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes(PASSWORD_REQUIRED) || msg.includes(WRONG_PASSWORD)) {
          setStatus('');
          setPasswordPrompt({ file: f, wrong: msg.includes(WRONG_PASSWORD) });
          return false;
        }
        throw e;
      }
    },
    [host, load, t, setPasswordPrompt, saveState],
  );

  // Asks about unsaved changes before another workbook takes the place of this one.
  // The commands are made before the question is: they reach it through this holder.
  const [leaving] = useState(() => {
    let ask: () => Promise<boolean> = () => Promise.resolve(true);
    let close: () => Promise<void> = () => Promise.resolve();
    return {
      ask: () => ask(),
      close: () => close(),
      use: (question: typeof ask, end: typeof close) => {
        ask = question;
        close = end;
      },
    };
  });
  // Before the first workbook: it is laid out once.
  const rowsChanged = useCallback(() => setRevision((r) => r + 1), []);
  useScreenScale(host, rowsChanged);

  useEffect(() => {
    if (!host) return;
    void load(
      () => host.newWorkbook(`${t('sheetEditor.untitled')}.xlsx`),
      `${t('sheetEditor.untitled')}.xlsx`,
    ).catch(fail);
    let cancelled = false;
    void host
      .exec<typeof presets>({ cmd: 'presets' })
      .then((p) => !cancelled && p && setPresets((old) => ({ ...old, ...p })))
      .catch(() => {});
    const un = platform.shell.onOpenRequest((f) => {
      void leaving.ask().then((ok) => ok && openFile(f).catch(fail));
    });
    return () => {
      cancelled = true;
      // A load still running for this host is not shown any more.
      loadTicket.cancel();
      un();
    };
    // Only on mount / host change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host]);

  // ------------------------------------------------------------- rendering

  useEffect(() => {
    scrollerRef.current?.scrollTo(0, 0);
    // Ready for typing straight away (IME included).
    if (loadSeq > 0) inputRef.current?.focus({ preventScroll: true });
  }, [loadSeq]);

  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (!host || !info) return;
    let later: number | undefined;
    let left = false;
    const ask = async () => {
      const [w, h, rest] = await host.contentSize(sheet);
      if (left) return;
      // Rows below the window are fitted to their text a slice at a time, between other work.
      if (rest) later = window.setTimeout(() => void ask().catch(() => {}), 30);
      const el = scrollerRef.current;
      const more = room.current?.sheet === sheet ? room.current : null;
      setContent((c) => {
        // A view past the used cells stays where it is.
        const seen = el && c.sheet === sheet;
        const [vw, vh] = el ? [el.clientWidth / scale, el.clientHeight / scale] : [0, 0];
        return {
          w: Math.max(w, more ? more.x + vw : 0, seen ? scrolledX(el) / scale + vw : 0),
          h: Math.max(h, more ? more.y + vh : 0, seen ? el.scrollTop / scale + vh : 0),
          sheet,
          scale,
        };
      });
    };
    void ask().catch(() => {});
    return () => {
      left = true;
      window.clearTimeout(later);
    };
  }, [host, info, sheet, revision, scale]);

  const [drawn, setDrawn] = useState(0);
  const redraw = useCallback(() => setDrawn((n) => n + 1), []);
  const showCells = useShowCells(host, redraw);
  useEffect(() => {
    if (!host || !glyphs || !info) return;
    const seq = ++renderSeq.current;
    const frame = requestAnimationFrame(() => {
      void (async () => {
        const page = await host.render(view);
        await Promise.all([glyphs.ensure(page), cellImages?.ensure(page)]);
        if (seq !== renderSeq.current) return;
        const canvas = canvasRef.current;
        const ctx = canvas?.getContext('2d');
        if (!canvas || !ctx) return;
        const dpr = window.devicePixelRatio || 1;
        canvas.width = Math.round(size.w * dpr);
        canvas.height = Math.round(size.h * dpr);
        canvas.style.width = `${size.w}px`;
        canvas.style.height = `${size.h}px`;
        const sum = info.sheets[view.sheet];
        const geom = geometryFromPage(page, {
          rows: sum?.frozenRows ?? 0,
          cols: sum?.frozenCols ?? 0,
        });
        // Neutral grid chrome, grid lines on device pixels; the selection layer redraws with
        // the geometry of exactly this picture.
        renderPage(
          ctx,
          chromePage(page, scale * dpr, geom),
          glyphs,
          scale * dpr,
          cellImages ?? undefined,
        );
        setGrid(geom ? { g: geom, scale } : null);
        canvas.dataset.rendered = String(seq);
        // IMAGE formulas: fetch what the engine still needs, then draw again.
        if (await loadRequestedImages(host, platform.images)) setRevision((r) => r + 1);
      })().catch(fail);
    });
    return () => cancelAnimationFrame(frame);
    // `drawn` paints what a gallery previews.
  }, [host, glyphs, cellImages, info, view, size, scale, revision, drawn, fail, platform.images]);

  const px = useCallback(
    (x: Rect | null) => x && { x: x.x * scale, y: x.y * scale, w: x.w * scale, h: x.h * scale },
    [scale],
  );

  // Live collaboration: share the own selection, show the collaborators' ones.
  const sheetName = summary?.name;
  const peerBoxes = usePeerBoxes(host, view, sheetName, px, revision);
  useEffect(() => {
    if (sheetName !== undefined) host?.collabSelect?.(sheetName, rangeA1(rangeOf(selection)));
  }, [host, sheetName, selection]);

  // Selection rectangles from the drawn grid, before the browser paints (same frame as the
  // mouse-down / key press); the engine is asked only when the grid could not be read.
  const hasGrid = grid !== null;
  const localBox = useCallback(
    (r: Range): Rect | null => {
      if (!grid) return null;
      const b = rangeBox(grid.g, expandMerges(r, merges), hidden);
      const k = grid.scale;
      return b && { x: b.x * k, y: b.y * k, w: b.w * k, h: b.h * k };
    },
    [grid, merges, hidden],
  );
  const localRects = useMemo(() => {
    if (!grid) return null;
    const a = selection.active;
    return {
      sel: localBox(rangeOf(selection)),
      active: localBox({ r0: a.row, c0: a.col, r1: a.row, c1: a.col }),
      extra: extra.map(localBox).filter((x): x is Rect => !!x),
    };
  }, [grid, selection, extra, localBox]);
  const selRect = localRects ? localRects.sel : engineSelRect;
  const activeRect = localRects ? localRects.active : engineActiveRect;
  const extraRects = localRects ? localRects.extra : engineExtraRects;

  // Mouse wheel: three rows a notch, the top row lined up (touchpads scroll smoothly).
  const wheelGrid = useRef(grid);
  useEffect(() => {
    wheelGrid.current = grid;
  }, [grid]);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      const rows = wheelRows(e);
      const g = wheelGrid.current;
      if (rows === null || !g) return;
      e.preventDefault();
      el.scrollTop = Math.max(0, el.scrollTop + wheelScrollPt(g.g, rows) * g.scale);
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  // The selection layer: highlighted headers, shading, border and fill handle.
  const [accent, setAccent] = useState<Rgba>([0x0b, 0x7a, 0x6b, 255]);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const css = getComputedStyle(el).getPropertyValue('--bo-sheet-accent');
    setAccent((a) => parseColor(css, a));
  }, [theme]);
  useLayoutEffect(() => {
    const canvas = overlayRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(size.w * dpr);
    const h = Math.round(size.h * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      canvas.style.width = `${size.w}px`;
      canvas.style.height = `${size.h}px`;
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const last = info?.sheets[sheet];
    if (!grid || !glyphs || last?.noCells) return;
    const cmds = overlayCommands(
      grid.g,
      {
        range: rangeOf(selection),
        active: selection.active,
        extra,
        hidden,
        merges: merges ?? [],
        wholeRowsFrom: Math.max(last?.lastRow ?? 0, 999),
        wholeColsFrom: Math.max(last?.lastCol ?? 0, 25),
        accent,
        showRange: cellsPicked,
        painter: painter !== null,
      },
      { s: grid.scale * dpr, dpr },
    );
    renderPage(
      ctx,
      { width: grid.g.width, height: grid.g.height, commands: cmds },
      glyphs,
      grid.scale * dpr,
      undefined,
      { transparent: true },
    );
    canvas.dataset.sel = rangeA1(rangeOf(selection));
  }, [
    grid,
    glyphs,
    selection,
    extra,
    hidden,
    merges,
    accent,
    cellsPicked,
    painter,
    size,
    info,
    sheet,
  ]);

  // Selection overlay + formula bar contents.
  /**
   * An entry was refused (formula syntax, validation) and its edit given back: a read of
   * the cell the commit had moved to, still on its way, must not blank the formula bar.
   */
  const holdBar = useRef(false);
  /** The cell whose content the formula bar shows. */
  const barCell = useRef<(CellPos & { sheet: number }) | null>(null);
  useEffect(() => {
    if (!host || !info) return;
    const showInBar = (input: string) => {
      if (edit || holdBar.current) return;
      barCell.current = { sheet, ...selection.active };
      setBarText(input);
    };
    // An edit given back after a refused entry is shown again: drop the hold.
    if (edit) holdBar.current = false;
    const r = rangeOf(selection);
    let cancelled = false;
    if (hasGrid) {
      // Rectangles come from the drawn grid; only the formula bar needs the engine.
      void host
        .cell(sheet, selection.active.row, selection.active.col)
        .then((cell) => {
          if (!cancelled) showInBar(cell.input);
        })
        .catch(() => {});
      return () => {
        cancelled = true;
      };
    }
    void (async () => {
      const [rect, act, cell] = await Promise.all([
        host.rangeRect(view, r.r0, r.c0, r.r1, r.c1),
        host.rangeRect(
          view,
          selection.active.row,
          selection.active.col,
          selection.active.row,
          selection.active.col,
        ),
        host.cell(sheet, selection.active.row, selection.active.col),
      ]);
      if (cancelled) return;
      setSelRect(px(rect));
      setActiveRect(px(act));
      showInBar(cell.input);
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, sheet, selection, view, px, revision, edit, hasGrid]);

  // Overlays of the other ranges of a multi-range selection.
  useEffect(() => {
    if (!host || !info || extra.length === 0 || hasGrid) return;
    let cancelled = false;
    void Promise.all(extra.map((r) => host.rangeRect(view, r.r0, r.c0, r.r1, r.c1)))
      .then((rects) => {
        if (!cancelled) setExtraRects(rects.map(px).filter((x): x is Rect => !!x));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, extra, view, px, revision, hasGrid]);

  // Coloured borders around the references of the formula being typed (those of this sheet).
  const editText = edit?.text;
  // References without a sheet name are on the edited cell's sheet.
  const editHome = info?.sheets[edit?.sheet ?? sheet]?.name;
  useEffect(() => {
    const refs = editText ? formulaRefs(editText) : [];
    if (!host || !editText || !refs.length) return;
    let cancelled = false;
    const here = refs.filter(
      (r) => (r.sheet ?? editHome)?.toLowerCase() === sheetName?.toLowerCase(),
    );
    void Promise.all(
      here.map((r) => host.rangeRect(view, r.range.r0, r.range.c0, r.range.r1, r.range.c1)),
    )
      .then((rects) => {
        if (cancelled) return;
        const boxes: (Rect & { color: string })[] = [];
        rects.forEach((x, i) => {
          const b = px(x);
          if (b) boxes.push({ ...b, color: here[i]!.color });
        });
        setRefBoxes({ text: editText, sheet: sheetName ?? '', boxes });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, editText, view, px, sheetName, editHome]);

  // The moving border of the copied cells.
  useEffect(() => {
    if (!host || !copyMark || copyMark.sheet !== sheet) return;
    let cancelled = false;
    const ranges = [copyMark.range, ...copyMark.areas];
    void Promise.all(ranges.map((r) => host.rangeRect(view, r.r0, r.c0, r.r1, r.c1)))
      .then((x) => !cancelled && setCopyRect({ mark: copyMark, rects: x.map((b) => px(b)) }))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, copyMark, sheet, view, px]);

  // The header sizes: the top-left corner of A1 when nothing is scrolled.
  useEffect(() => {
    if (!host || !info) return;
    let cancelled = false;
    void host
      .rangeRect({ ...view, scrollX: 0, scrollY: 0 }, 0, 0, 0, 0)
      .then((r) => {
        const b = px(r && along(r, view.width, view.rtl));
        if (!cancelled && b)
          setHeaders((h) => (h && h.w === b.x && h.h === b.y ? h : { w: b.x, h: b.y }));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, view, px]);

  // Circles around invalid data: the list is fetched again after every edit, so a
  // corrected cell loses its circle.
  useEffect(() => {
    if (!host || !info || circlesOn !== sheet) return;
    let cancelled = false;
    void (async () => {
      const r = await host.exec<InvalidCellsResult>({ cmd: 'invalidCells', sheet });
      const cells = r.cells.slice(0, MAX_CIRCLES);
      const rects = await Promise.all(
        cells.map(([row, col]) => host.rangeRect(view, row, col, row, col)),
      );
      if (!cancelled) setCircleRects(rects.map(px).filter((x): x is Rect => !!x));
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, sheet, circlesOn, view, px, revision]);

  // Status-bar statistics of the selection (CORE-UI-007): the engine counts every range
  // once, limited to the used cells; a large selection is asked for after a short pause so
  // dragging stays smooth (the bar shows "Calculating…" meanwhile).
  useEffect(() => {
    if (!host || !info) return;
    const all = [...extra, rangeOf(selection)];
    const cells = all.reduce((n, r) => n + cellsOf(r), 0);
    if (cells <= 1) return;
    const key = statsKeyOf(sheet, all, revision);
    const lastRow = info.sheets[sheet]?.lastRow ?? -1;
    const lastCol = info.sheets[sheet]?.lastCol ?? -1;
    const ranges = all
      .map((r) => ({
        r0: r.r0,
        c0: r.c0,
        r1: Math.min(r.r1, lastRow),
        c1: Math.min(r.c1, lastCol),
      }))
      .filter((r) => r.r1 >= r.r0 && r.c1 >= r.c0);
    const active: [number, number] = [selection.active.row, selection.active.col];
    let cancelled = false;
    const timer = setTimeout(
      () => {
        void (
          ranges.length
            ? host.exec<RangeStats>({ cmd: 'rangeStats', sheet, ranges, active })
            : Promise.resolve<RangeStats>(NO_STATS)
        )
          .then((st) => !cancelled && st && setStats({ ...st, key }))
          .catch(() => {});
      },
      cells > STATS_ASYNC ? 150 : 0,
    );
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [host, info, sheet, extra, selection, revision]);

  // The File screen (CORE-UI-002) and the page it opens on (Ctrl+P: Print).
  const [backstage, setBackstage] = useState(false);
  const [filePage, setFilePage] = useState<BackstagePageId | undefined>(undefined);
  const openFileScreen = useCallback((page?: BackstagePageId) => {
    setFilePage(page);
    setBackstage(true);
  }, []);
  // Whether the active cell shows a percentage; asked for when a digit is typed before it is known.
  const percentCell = useRef<{ sheet: number; row: number; col: number; percent: boolean } | null>(
    null,
  );
  const percentAsked = useRef<Promise<boolean> | null>(null);
  // Formatting + validation of the active cell (ribbon state, dropdown).
  useEffect(() => {
    if (!host || !info) return;
    let cancelled = false;
    const { row, col } = selection.active;
    void (async () => {
      const [f, dv] = await Promise.all([
        host.exec<CellFormatState>({ cmd: 'formatState', sheet, row, col }),
        host.exec<{
          list: string[] | null;
          kind?: string | null;
          prompt?: string | null;
          promptTitle?: string | null;
          showInput?: boolean;
        }>({
          cmd: 'validation',
          sheet,
          row,
          col,
        }),
      ]);
      if (cancelled) return;
      setFmt(f ?? null);
      percentCell.current = { sheet, row, col, percent: isPercentFormat(f?.numFmt ?? '') };
      setDvList(dv?.list ?? null);
      setHasRule(!!dv?.kind);
      const shown = dv?.showInput !== false && !!(dv?.prompt || dv?.promptTitle);
      setPrompt(shown ? { title: dv?.promptTitle ?? '', text: dv?.prompt ?? '' } : null);
      setPick(null);
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, sheet, selection.active, revision]);

  // Checkbox / picture of the active cell, and the alt-text dialog (SHEET-CELL-001).
  const [activeMedia, setActiveMedia] = useState<CellMediaState | null>(null);
  const [altDialog, setAltDialog] = useState<AltTextTarget | null>(null);
  // Background removal mode of a cell picture (CORE-PIC-002).
  const [bgTarget, setBgTarget] = useState<CellPictureTarget | null>(null);
  // Checkbox / picture of the active cell (Space toggles a checkbox).
  useEffect(() => {
    if (!host || !info) return;
    let cancelled = false;
    const { row, col } = selection.active;
    void mediaState(host, sheet, row, col)
      .then((m) => !cancelled && setActiveMedia(m))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, sheet, selection.active, revision]);

  // What the selected chart has: its type, elements and data.
  useEffect(() => {
    if (!host || chart === null) return;
    let cancelled = false;
    void (async () => {
      const list = await host.exec<ChartInfo[]>({ cmd: 'charts', sheet });
      const c = list?.[chart];
      if (!cancelled && c) setChartInfo(c);
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, chart, sheet, revision]);

  // Selected SmartArt: anchors and selection box.
  useEffect(() => {
    if (!host || smartArt === null) return;
    let cancelled = false;
    void (async () => {
      const a = await host
        .exec<SheetSmartArtInfo>({ cmd: 'smartArtInfo', sheet, index: smartArt })
        .catch(() => null);
      if (cancelled) return;
      if (!a) {
        setSmartArt(null);
        return;
      }
      const r = await host.rangeRect(view, a.from[0], a.from[1], a.to[0] - 1, a.to[1] - 1);
      if (cancelled) return;
      setSmartInfo((s) => (smartSteps.waiting() && s?.index === a.index ? s : a));
      setSmartBox(px(r));
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, smartArt, sheet, view, px, revision, smartSteps]);

  // The pivot table a selected pivot chart plots: its fields get filter buttons on the chart.
  const [chartPivotLoaded, setChartPivotLoaded] = useState<{
    sheet: number;
    info: PivotInfo;
  } | null>(null);
  const chartPivotAt = chart !== null ? (chartInfo?.pivotAt ?? null) : null;
  const chartPivotSheet = chartPivotAt?.[0] ?? -1;
  const chartPivotIndex = chartPivotAt?.[1] ?? -1;
  useEffect(() => {
    if (!host || chartPivotSheet < 0) return;
    let cancelled = false;
    void host
      .exec<PivotInfo[]>({ cmd: 'pivots', sheet: chartPivotSheet })
      .then((list) => {
        const p = list?.[chartPivotIndex];
        if (!cancelled) setChartPivotLoaded(p ? { sheet: chartPivotSheet, info: p } : null);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, chartPivotSheet, chartPivotIndex, revision]);
  const chartPivot =
    chartPivotLoaded &&
    chartPivotLoaded.sheet === chartPivotSheet &&
    chartPivotLoaded.info.index === chartPivotIndex
      ? chartPivotLoaded
      : null;

  // The selected slicer / timeline frame (options, delete, move and size). The selection
  // belongs to one sheet of one opened file.
  const frameKey = `${loadSeq}:${sheet}`;
  const [frameSelAt, setFrameSelAt] = useState<{
    key: string;
    kind: 'slicer' | 'timeline';
    index: number;
  } | null>(null);
  const frameSel = frameSelAt?.key === frameKey ? frameSelAt : null;
  const setFrameSel = useCallback(
    (v: { kind: 'slicer' | 'timeline'; index: number } | null) =>
      setFrameSelAt(v && { key: frameKey, ...v }),
    [frameKey],
  );

  // Timelines of the sheet: a strip of periods over the grid.
  const [timelines, setTimelines] = useState<{ info: TimelineInfo; rect: Rect }[]>([]);
  useEffect(() => {
    if (!host) return;
    let cancelled = false;
    void (async () => {
      const list = (await host.exec<TimelineInfo[]>({ cmd: 'timelines', sheet })) ?? [];
      const placed = await Promise.all(
        list.map(async (info) => {
          const r = await host.rangeRect(
            view,
            info.from[0],
            info.from[1],
            info.to[0] - 1,
            info.to[1] - 1,
          );
          const rect = px(r);
          return rect ? { info, rect } : null;
        }),
      );
      if (!cancelled)
        setTimelines(placed.filter((x): x is { info: TimelineInfo; rect: Rect } => !!x));
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, view, px, revision]);

  // Slicers of the sheet: item buttons over the grid.
  const [slicers, setSlicers] = useState<{ info: SlicerInfo; rect: Rect }[]>([]);
  useEffect(() => {
    if (!host) return;
    let cancelled = false;
    void (async () => {
      const list = (await host.exec<SlicerInfo[]>({ cmd: 'slicers', sheet })) ?? [];
      const placed = await Promise.all(
        list.map(async (info) => {
          const r = await host.rangeRect(
            view,
            info.from[0],
            info.from[1],
            info.to[0] - 1,
            info.to[1] - 1,
          );
          const rect = px(r);
          return rect ? { info, rect } : null;
        }),
      );
      if (!cancelled) setSlicers(placed.filter((x): x is { info: SlicerInfo; rect: Rect } => !!x));
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, view, px, revision]);

  const layers = useFrameLayers(
    host ?? null,
    sheet,
    view,
    px,
    revision,
    slicers.length + timelines.length > 0,
  );

  /** The slicer / timeline whose options dialog is open. */
  const frameDialog =
    dialog?.kind === 'frameOptions'
      ? dialog.frames === 'slicer'
        ? (slicers.find((x) => x.info.index === dialog.index)?.info ?? null)
        : (timelines.find((x) => x.info.index === dialog.index)?.info ?? null)
      : null;

  // Form controls of the sheet: selected one (design mode), list, settings dialog.
  // The selection belongs to one sheet of one opened file.
  const [formSelAt, setFormSelAt] = useState<{ key: string; index: number } | null>(null);
  const formKey = `${loadSeq}:${sheet}`;
  const formSel = formSelAt?.key === formKey ? formSelAt.index : null;
  const setFormSel = useCallback(
    (index: number | null) => setFormSelAt(index === null ? null : { key: formKey, index }),
    [formKey],
  );
  const [formList, setFormList] = useState<FormControlInfo[]>([]);
  const [formDialog, setFormDialog] = useState<FormControlInfo | null>(null);

  // Pivot tables of the sheet (field list panel).
  useEffect(() => {
    if (!host || !info?.sheets[sheet]?.pivots) return;
    let cancelled = false;
    void host
      .exec<PivotInfo[]>({ cmd: 'pivots', sheet })
      .then((list) => !cancelled && setPivots({ sheet, list: list ?? [] }))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, info, sheet, revision]);
  const activePivot =
    summary?.pivots && pivots.sheet === sheet
      ? pivotAt(pivots.list, selection.active.row, selection.active.col)
      : null;

  const activeField = usePivotField(
    host,
    sheet,
    activePivot !== null,
    selection.active.row,
    selection.active.col,
    revision,
  );
  // Keep the hidden/visible cell input focused so IME composition starts in it.
  const focusInput = useCallback(() => {
    // Page layout view: the pages take the keys (the grid is not shown), or the cell
    // editor drawn on a page while a cell is edited there.
    const pages = pageLayoutRef.current;
    if (pages?.isConnected) {
      const cell = inputRef.current;
      (cell && pages.contains(cell) ? cell : pages).focus({ preventScroll: true });
      return;
    }
    // A selected shape takes the text typed.
    if (shapeText.current?.focus()) return;
    // An equation with the caret in it.
    if (focusMath()) return;
    // Right away, so keys typed straight after (Name Box Enter, a click) reach the
    // grid even when animation frames are delayed (background tab); again on the
    // next frame for an input that is only rendered by this update.
    inputRef.current?.focus({ preventScroll: true });
    requestAnimationFrame(() => {
      // Another text box was clicked meanwhile: what is typed goes there.
      if (document.activeElement === barRef.current) return;
      if (!shapeText.current?.focus() && !focusMath())
        inputRef.current?.focus({ preventScroll: true });
    });
  }, []);

  // ------------------------------------------------------------- editing

  /** Keys pressed while an edit waits for the content of its cell. */
  const [opening] = useState(() => new EditOpening());
  /** The entries being made (checked and written by the engine). */
  const entering = useRef<Promise<unknown>>(Promise.resolve());
  /** Counts what is typed and entered: an answer to an earlier state is not used. */
  const typed = useRef(0);
  /** The editor in use: the cell's or the formula bar. */
  const editInput = useCallback(
    () => (lastInput.current === 'bar' ? barRef.current : inputRef.current),
    [],
  );
  /** Shows `text` in both editors, with `from..to` selected in the one in use. */
  const putEditText = useCallback(
    (text: string, from: number, to = from) => {
      for (const el of [inputRef.current, barRef.current])
        if (el && el.value !== text) el.value = text;
      putText(editInput, text, from, to);
    },
    [editInput],
  );

  const refreshInfo = useCallback(async () => {
    if (!host) return;
    setInfo(await host.info());
    setRevision((r) => r + 1);
  }, [host]);

  // Spelling of typed text and of every text cell (CORE-SPELL-006).
  const spelling = useSheetSpelling(host, fileName, i18n.language);
  const { setDialog: setSpellDialog, toggle: toggleSpelling, asYouType } = spelling;

  // Collaborators' edits arrive through the host: redraw.
  useEffect(
    () => host?.onExternalChange?.(() => void refreshInfo().catch(() => {})),
    [host, refreshInfo],
  );

  const exec = useCallback(
    async <T,>(cmd: SheetCommand, refresh = true): Promise<T | null> => {
      if (!host) return null;
      try {
        const r = await host.exec<T>(cmd);
        if (refresh) await refreshInfo();
        return r;
      } catch (e) {
        fail(e);
        return null;
      }
    },
    [host, refreshInfo, fail],
  );

  /** Puts a picture at a cell of the sheet shown, in its own size. */
  const putPicture = useCallback(
    (bytes: Uint8Array, { row, col }: CellPos) => {
      void exec<{ index: number }>({
        cmd: 'putDrawing',
        sheet,
        rect: [0, 0, 0, 0],
        cell: [row, col],
        image: toBase64(bytes),
        name: t('sheetEditor.shapeTools.picture'),
      }).then((r) => {
        if (r) selectShapes([r.index]);
      });
    },
    [exec, selectShapes, sheet, t],
  );
  /** Puts an equation at the active cell. */
  const putEquation = useCallback(
    (text: string, latex = false) => {
      const { row, col } = selection.active;
      void exec<{ index: number }>({
        cmd: 'insertEquation',
        sheet,
        cell: [row, col],
        text,
        latex,
        name: t('sheetEditor.shapeTools.textBox'),
      }).then((r) => {
        if (r) selectShapes([r.index]);
      });
    },
    [exec, selectShapes, selection.active, sheet, t],
  );
  /** The equation box for a new equation. */
  const openEquationBox = useCallback(async () => {
    const equations = await exec<SheetEquations>({ cmd: 'equation', sheet }, false);
    if (equations) setEquationBox({ sheet, index: null, equations });
  }, [exec, sheet]);

  /** Shows sheet `i` with its own selection. */
  const goSheet = useCallback(
    (i: number) => {
      setSheet(i);
      setSelection(enterSheet(i));
      clearShape();
    },
    [enterSheet, clearShape],
  );
  // Another set of sheets, or a sheet outside the group shown: the group ends.
  const tabNames = info?.sheets.map((s) => `${s.hidden ? '-' : '+'}${s.name}`).join('\n');
  useEffect(() => sheetGroup.restart(), [sheetGroup, tabNames]);
  useEffect(() => {
    if (!sheetGroup.get().includes(sheet)) sheetGroup.set([]);
  }, [sheetGroup, sheet]);
  /** Moves sheet `from`, or puts a copy of it, before sheet `before`. */
  const placeSheet = (from: number, before: number, copy: boolean) => {
    const all = sheetGroup.get();
    if (all.length > 1 && all.includes(from)) {
      // Those selected with it go along; the one shown is shown there.
      void exec<{ sheets: number[] }>({
        cmd: 'arrangeSheets',
        sheets: [...all],
        before,
        copy,
      }).then((r) => {
        if (r) goSheet(r.sheets[all.indexOf(from)] ?? before);
      });
      return;
    }
    const to = !copy && before > from ? before - 1 : before;
    if (!copy && to === from) return;
    void exec(copy ? { cmd: 'copySheet', sheet: from, to } : { cmd: 'moveSheet', from, to }).then(
      (r) => {
        if (r !== null) goSheet(to);
      },
    );
  };

  const [snap, setSnap] = useState(loadSnap);
  useEffect(() => saveSnap(snap), [snap]);
  const shapeSel = useShapeSelection({
    host: host ?? null,
    sheet,
    view,
    scale,
    revision,
    selected: picks,
    onSelect: selectShapes,
    exec,
    label: t('sheetEditor.shape'),
    chartLabel: (i) => t('sheetEditor.objects.chart', { n: i + 1 }),
    snap,
    lines: () => (grid ? gridLines(grid.g) : null),
  });
  const objectPick = useObjectPick({
    host: host ?? null,
    sheet,
    view,
    scale,
    onSelect: selectShapes,
  });
  /** Keys pressed since a click, until it is known what it selects and whether that takes text. */
  const shapeKeys = useRef<readonly HeldKey[] | null>(null);
  const playShapeKeys = useCallback(
    (target: () => HTMLTextAreaElement | null) => {
      const keys = shapeKeys.current;
      shapeKeys.current = null;
      if (keys && opening.done(keys)) playKeys(target, keys);
    },
    [opening],
  );
  const holdShapeKeys = () => {
    if (shapeKeys.current) return;
    const keys = opening.begin();
    shapeKeys.current = keys;
    // Never without a keyboard, whatever the engine does.
    if (keys)
      window.setTimeout(() => {
        if (shapeKeys.current === keys) playShapeKeys(editInput);
      }, 3000);
  };
  const textless = picks.length !== 1 || (shapeSel.objects.length === 1 && !shapeSel.takesText);
  useEffect(() => {
    if (textless) playShapeKeys(editInput);
  }, [textless, picks, playShapeKeys, editInput]);
  // A click that selected no other object, once its selection is shown.
  const [clicked, setClicked] = useState(0);
  useEffect(() => {
    if (clicked) playShapeKeys(() => shapeText.current?.box() ?? editInput());
  }, [clicked, playShapeKeys, editInput]);
  const { on: pickingObjects, set: setPickingObjects } = objectPick;
  const shapeTyping = shapeSel.takesText;
  const shapeEquation = shapeSel.objects.length === 1 && !!shapeSel.objects[0]?.equation;
  const equation = useEquationInPlace({
    host: host ?? null,
    sheet,
    selected: shapeEquation ? shape : null,
    refresh: refreshInfo,
    fail,
    onGone: clearShape,
  });
  const { enter: enterMath, run: runMath, query: queryMath, inText: mathInText } = equation;
  const { latex: mathLatex, setLatex: setMathLatex } = equation;
  const mathShown = equation.shown?.math;
  const [equationLink] = useState(() => new EquationLink());
  useEffect(
    () =>
      equationLink.follow({
        run: runMath,
        query: queryMath,
        inText: mathInText,
        after: focusInput,
      }),
    [equationLink, runMath, queryMath, mathInText, focusInput],
  );
  /** Puts the caret into the equation of an object; the box takes what the caret cannot. */
  const enterEquation = useCallback(
    async (index: number, at?: [number, number]) => {
      const r = await enterMath(index, at);
      if (r?.error !== 'mathUnsupported' || !host) return;
      setEquationBox(await shapeEquations(host, sheet, index));
    },
    [enterMath, host, sheet],
  );
  const shapeTextShown = shape !== null && shapeTyping && !!shapeSel.box;
  // The text box of a shape goes away with its selection, or when an object without text (a
  // picture) is selected instead: the grid has the keyboard again.
  useEffect(() => {
    if (!shapeTextShown && document.activeElement === document.body) focusInput();
  }, [shape, shapeTextShown, focusInput]);
  const shapeGroup = shapeSel.group;
  const shapeObjects = shapeSel.objects;
  const chartBox = chart !== null ? shapeSel.box : null;
  const shapeKinds = useMemo(() => {
    const pictures = shapeObjects.filter((o) => o.object === 'picture').length;
    const text = shapeObjects.filter((o) => o.takesText).length;
    const drawn = shapeObjects.filter((o) => o.kind === 'shapeGroup').length;
    return {
      pictures,
      shapes: drawn - pictures,
      text,
      group: shapeObjects.some((o) => o.group),
      link: shapeObjects[0]?.link ?? null,
    };
  }, [shapeObjects]);
  const objectsTurn = shapeObjects.every((o) => o.kind === 'shapeGroup' && o.turns !== false);
  /** The shape the next drag over the cells draws. */
  const [shapeArmed, setShapeArmed] = useState<string | null>(null);
  const [shapePane, setShapePane] = useState(false);
  const [shapeAlt, setShapeAlt] = useState(false);
  const [shapePictures] = useState(() => new PictureActionsHub());
  const [wordArtHub] = useState(() => new WordArtHub());
  const [drawHub] = useState(() => new SheetDrawHub());
  /** Page Layout › Selection Pane. */
  const [objectsOpen, setObjectsOpen] = useState(false);
  /** Charts, pictures or shapes may be over the cells: only the engine knows what is hit. */
  const overCells = !!(info?.sheets[sheet]?.charts || info?.sheets[sheet]?.shapes);

  /** Names a value field of the report (the Active Field box). */
  const renamePivotValue = useCallback(
    (p: PivotInfo, value: number, name: string) => {
      const areas = areasOf(p);
      return exec({
        cmd: 'pivotUpdate',
        sheet,
        index: p.index,
        labels: pivotLabels,
        ...areas,
        values: areas.values.map((v, i) => (i === value ? { ...v, name } : v)),
      });
    },
    [exec, sheet, pivotLabels],
  );

  const renamePivot = useCallback(
    (p: PivotInfo, name: string) =>
      exec({
        cmd: 'pivotUpdate',
        sheet,
        index: p.index,
        labels: pivotLabels,
        ...areasOf(p),
        name,
      }),
    [exec, sheet, pivotLabels],
  );

  // New tables and their unnamed columns are named in the language of the interface; typed and
  // shown numbers use the separators of the region, or of the language where the host has no
  // region. The formula bar follows the engine's answer (`decimal`).
  const language = i18n.language;
  const engineLanguage = useRef(language);
  const engineSeparators = useRef(ownSeparators);
  useEffect(() => {
    const switched =
      engineLanguage.current !== language || engineSeparators.current !== ownSeparators;
    engineLanguage.current = language;
    engineSeparators.current = ownSeparators;
    void host
      ?.exec<{ decimal?: string; system?: Separators }>({
        cmd: 'setUiLanguage',
        language,
        numbers: true,
        ...(ownSeparators ? { separators: ownSeparators } : {}),
      })
      .then((r) => {
        if (r?.decimal) setEngineDecimal(r.decimal === '.' ? '.' : ',');
        if (r?.system) setSystemSeparators(r.system);
        return switched ? refreshInfo() : undefined;
      })
      .catch(() => undefined);
  }, [host, language, ownSeparators, refreshInfo]);

  // One element change of the selected chart = one `chartDesign` command (one undo step).
  const sendChartElements = useCallback(
    (patch: ChartElementsPatch) => {
      if (chart !== null) void exec({ cmd: 'chartDesign', sheet, index: chart, elements: patch });
    },
    [exec, sheet, chart],
  );

  // Flash Fill suggestion shown while typing (SHEET-FLASH-001): grey values for the rest
  // of the column; Enter accepts them (one more undo step), typing on updates them.
  const [flashHint, setFlashHint] = useState<FlashHint | null>(null);
  const flashHintRef = useRef<FlashHint | null>(null);
  useEffect(() => {
    flashHintRef.current = flashHint;
  }, [flashHint]);

  /** Runs a read-only command (no refresh). */
  const query = useCallback(
    <T,>(cmd: SheetCommand): Promise<T | null> => exec<T>(cmd, false),
    [exec],
  );

  // Typing in a cell: ask for a Flash Fill suggestion (a short pause after each key).
  const flashText =
    edit && (edit.sheet ?? sheet) === sheet && !edit.text.startsWith('=') ? edit.text : null;
  const flashRow = edit?.pos.row ?? -1;
  const flashCol = edit?.pos.col ?? -1;
  useEffect(() => {
    if (flashText === null || !flashText.trim()) return;
    let live = true;
    const id = window.setTimeout(() => {
      void host
        ?.exec<{ cells: [number, string][]; across?: boolean }>({
          cmd: 'flashFillPreview',
          sheet,
          row: flashRow,
          col: flashCol,
          text: flashText,
        })
        .then((r) => {
          if (!live) return;
          setFlashHint(
            r && r.cells.length > 0
              ? {
                  sheet,
                  row: flashRow,
                  col: flashCol,
                  text: flashText,
                  cells: r.cells,
                  across: r.across === true,
                }
              : null,
          );
        })
        .catch(() => {});
    }, FLASH_HINT_DELAY);
    return () => {
      live = false;
      window.clearTimeout(id);
    };
  }, [host, sheet, flashText, flashRow, flashCol]);
  // Shown only for the text as it is now.
  const shownFlash =
    flashHint &&
    flashText !== null &&
    flashHint.text === flashText &&
    flashHint.sheet === sheet &&
    flashHint.row === flashRow &&
    flashHint.col === flashCol
      ? flashHint
      : null;

  // Get & Transform data (SHEET-PQ-001): ribbon actions, query editor, Queries pane.
  const queries = useSheetQueries({
    host,
    platform,
    sheet,
    cell: selection.active,
    onChanged: refreshInfo,
    goToSheet: setSheet,
    editing: edit !== null,
    fail,
  });
  const {
    startFrom: queryFrom,
    startFromTable: queryTable,
    startRecent: queryRecent,
    edit: queryEdit,
    properties: queryProperties,
    refresh: queryRefresh,
    unlink: queryUnlink,
    showStatus: queryStatus,
    stopRefresh: queryStop,
    refreshed: queryRefreshed,
    refreshing: queryRunning,
    togglePane: toggleQueries,
    paneOpen: queriesOpen,
  } = queries;

  // Data model (SHEET-DM-001): tables, relationships, measures, pivot tables over the model.
  const dataModel = useDataModel({
    host,
    labels: pivotLabels,
    onChanged: refreshInfo,
    onPivot: (s, index) => {
      if (!host) return;
      void host
        .exec<PivotInfo[]>({ cmd: 'pivots', sheet: s })
        .then((list) => {
          const p = list?.[index];
          setSheet(s);
          setPivotPanel(true);
          if (p) setSelection(single({ row: p.location.r0, col: p.location.c0 }));
          setStatus(t('sheetModel.created'));
        })
        .catch(fail);
    },
    fail,
  });
  const { open: openModel, createPivot: modelPivot } = dataModel;

  // The dialog of diagrams: layout thumbnails from the engine, node pictures from a file.
  const loadSmartArtPreviews = useCallback<SmartArtPreviewLoader>(
    async (colors, style, one) =>
      (
        await host?.exec<{ previews: SmartArtPreview[] }>({
          cmd: 'smartArtPreviews',
          colors,
          style,
          ...one,
        })
      )?.previews ?? [],
    [host],
  );
  const pickSmartArtPicture = useMemo(() => smartArtPicturePicker(platform.files), [platform]);
  // SmartArt Design tools (CORE-SMART-004): text pane, current shape, live preview; each action
  // is one `setSmartArt` of the selected diagram (one undo step).
  const [smartPane, setSmartPane] = useState(false);
  const [smartNode, setSmartNode] = useState<number | null>(null);
  const [smartPreview, setSmartPreview] = useState<string | null>(null);
  // Another diagram (or none): no current shape, no preview; the pane closes with the selection.
  const smartKey = smartArt === null ? null : `${sheet}:${smartArt}`;
  const [smartFor, setSmartFor] = useState(smartKey);
  if (smartFor !== smartKey) {
    setSmartFor(smartKey);
    setSmartNode(null);
    setSmartPreview(null);
    if (smartKey === null) setSmartPane(false);
  }
  const latestPreview = useMemo(() => latestOnly(), []);
  /** One step on the selected diagram. Its outline is then the engine's answer to the last step:
   * one read for the step before may still be on its way. */
  const changeSmartArt = useCallback(
    async (patch: SmartArtPatch) => {
      if (smartArt === null) return false;
      smartSteps.begin();
      const r = await exec<{ index: number; smartArt: SheetSmartArtInfo }>({
        cmd: 'setSmartArt',
        sheet,
        index: smartArt,
        ...patch,
      });
      const last = smartSteps.end();
      if (r && last) setSmartInfo((s) => (s?.index === r.index ? r.smartArt : s));
      return r !== null;
    },
    [exec, sheet, smartArt, smartSteps],
  );
  const smartApi = useMemo<SmartArtToolsApi>(
    () => ({
      state: () => (smartArt !== null ? smartInfo : null),
      node: () => smartNode,
      setNode: setSmartNode,
      apply: async (patch) => {
        if (smartArt === null) return;
        // The outline shows the change at once: the text pane opened now, or the next action,
        // must not start from the one before it.
        setSmartInfo((s) => s && { ...s, ...patch });
        if (!(await changeSmartArt(patch))) setSmartInfo(smartInfo);
      },
      toShapes: async () => {
        if (smartArt === null) return;
        await exec({ cmd: 'smartArtToShapes', sheet, index: smartArt });
        setSmartArt(null);
      },
      paneOpen: () => smartPane,
      togglePane: () => setSmartPane((v) => !v),
      loadPreviews: loadSmartArtPreviews,
      preview: (patch) => {
        if (!patch || !smartInfo || !smartBox || !host) {
          latestPreview(Promise.resolve(null), setSmartPreview);
          return;
        }
        const layout = patch.layout ?? smartInfo.layout;
        latestPreview(
          host
            .exec<{ previews: SmartArtPreview[] }>({
              cmd: 'smartArtPreviews',
              layout,
              items: smartInfo.items,
              colors: patch.colors ?? smartInfo.colors,
              style: patch.style ?? smartInfo.style,
              rtl: smartInfo.rtl,
              width: smartBox.w,
              height: smartBox.h,
            })
            .then((r) => r.previews.find((p) => p.layout === layout)?.svg ?? null),
          setSmartPreview,
        );
      },
    }),
    [
      smartArt,
      smartInfo,
      smartBox,
      smartNode,
      smartPane,
      sheet,
      exec,
      changeSmartArt,
      host,
      loadSmartArtPreviews,
      latestPreview,
      setSmartArt,
      setSmartNode,
      setSmartPane,
    ],
  );
  // The current shape's box in the frame (shares of it): marked like a shape selected inside a
  // diagram.
  const [smartNodeAt, setSmartNodeBox] = useState<SmartArtFrameNode | null>(null);
  const smartNodeBox = smartArt !== null && smartNode !== null ? smartNodeAt : null;
  useEffect(() => {
    if (!host || smartArt === null || smartNode === null) return;
    let live = true;
    void host
      .exec<SmartArtFrameNode | null>({
        cmd: 'smartArtNodeAt',
        sheet,
        index: smartArt,
        node: smartNode,
      })
      .then((n) => {
        if (live) setSmartNodeBox(n ?? null);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [host, sheet, smartArt, smartNode, smartInfo]);
  /** Open the SmartArt dialog on diagram `index` of sheet `sh` (CORE-SMART-005). */
  const openSmartArt = useCallback(
    async (sh: number, index: number) => {
      if (!host) return;
      const a = await host
        .exec<SheetSmartArtInfo>({ cmd: 'smartArtInfo', sheet: sh, index })
        .catch(() => null);
      if (!a) return;
      setSmartArtDialog({
        mode: 'edit',
        index,
        initial: { layout: a.layout, items: a.items, colors: a.colors, style: a.style },
      });
    },
    [host, setSmartArtDialog],
  );

  // Workbook views (SHEET-VIEW-001): view type, show formulas, temporary views.
  const sheetViews = useSheetViews({
    host,
    sheet,
    revision,
    loadKey: loadSeq,
    zoom,
    setZoom,
    onZoomed: setZoomed,
    exec,
  });
  const {
    mode: viewMode,
    setMode: setViewMode,
    toggleFormulas,
    toggleOutlineSymbols,
    toggleOwn,
    toggleShown,
  } = sheetViews;
  const gridlinesShown = sheetViews.state?.gridlines ?? true;
  const headingsShown = sheetViews.state?.headings ?? true;
  // Page layout view: when the editor drawn on a page goes away (Enter, Esc), the keys
  // go back to the pages.
  const editingNow = !!edit;
  useEffect(() => {
    if (viewMode !== 'pageLayout' || editingNow) return;
    const a = document.activeElement;
    if (!a || a === document.body) pageLayoutRef.current?.focus({ preventScroll: true });
  }, [viewMode, editingNow]);
  const showingFormulas = !!sheetViews.state?.showFormulas;
  // The outline bar beside the grid (SHEET-DATA-002), unless hidden (Ctrl+8).
  const outlineShown = sheetViews.state?.outlineSymbols ?? true;
  const rulerShown = sheetViews.state?.ruler ?? true;
  const outlineSize = outlineBarSize(
    viewMode !== 'pageLayout' && outlineShown ? summary?.outline : null,
  );
  const tempViews = useTempViews();

  // Formula auditing and calculation (SHEET-AUDIT-001).
  const audit = useAudit({ host, sheet, revision, loadSeq, onDone: refreshInfo, fail });
  const {
    trace: auditTrace,
    calcMode,
    circular: calcCircular,
    setCalcMode,
    calculate: auditCalculate,
    removeArrows,
    setDialog: setAuditDialog,
    setWatchOpen,
    traces: auditTraces,
    watchOpen,
  } = audit;

  // Table style gallery (SHEET-TABLE-001): swatch colours from the engine.
  const loadTableStyles = useCallback(
    async () => (host ? ((await host.exec<TableStyleEntry[]>({ cmd: 'tableStyles' })) ?? []) : []),
    [host],
  );
  // PivotTable gallery, in the theme colours of the open workbook.
  const loadPivotStyles = useCallback(
    async () => (host ? ((await host.exec<TableStyleEntry[]>({ cmd: 'pivotStyles' })) ?? []) : []),
    // Another workbook has other theme colours.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [host, loadSeq],
  );
  // WordArt gallery of the Insert tab, in the theme colours of the open workbook.
  const loadWordArt = useCallback(
    async () => {
      const command = { cmd: 'styleGallery' } as const;
      const r = await host?.exec<{ result: SlideEditResult | null }>({
        cmd: 'formatShapes',
        sheet: 0,
        indexes: [],
        command,
      });
      return r?.result?.styleGallery ?? null;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [host, loadSeq],
  );
  // Chart Design gallery of the selected chart (previews follow the edits).
  const loadGallery = useChartGallery(host, sheet, chart, revision);
  /**
   * Shows and selects cells of a sheet, the first range with the active cell. `keys`: pressed
   * since then, for the cells gone to.
   */
  const goToRanges = useCallback(
    async (to: number, ranges: SheetRange[], keys?: readonly HeldKey[] | null) => {
      const [first, ...rest] = ranges;
      if (!first) return;
      const there = info?.sheets[to]?.merges ?? NO_MERGES;
      const start = { row: first.r0, col: first.c0 };
      // A covered cell is its merged range's top-left cell, for what follows too.
      const next =
        cellsOf(first) === 1
          ? single(shownCell(start, there))
          : span(start, { row: first.r1, col: first.c1 });
      const shown = { w: size.w / scale, h: size.h / scale };
      const at = await placeFor(to, toRange(rangeOf(next)), shown).catch(() => null);
      if (keys && !opening.done(keys)) return;
      flushSync(() => {
        setSheet(to);
        setSelection(next);
        setExtra(rest.map((r) => ({ r0: r.r0, c0: r.c0, r1: r.r1, c1: r.c1 })));
        clearShape();
        if (!at) return;
        makeRoom(to, at);
        scrollSheet(to, at);
      });
      if (keys) playKeys(editInput, keys);
    },
    [info, size, scale, placeFor, makeRoom, scrollSheet, clearShape, opening, editInput],
  );
  // They change with the selection and the scroll position; the commands are built once.
  const [gridLink] = useState(() => new GridLink());
  const [objectLinks] = useState(() => new ObjectLinks());
  const goToRange = useCallback((to: SheetGoTo) => gridLink.show(to.sheet, [to]), [gridLink]);
  const spellShow = useCallback(
    (s: number, row: number, col: number) =>
      goToRange({ sheet: s, r0: row, c0: col, r1: row, c1: col }),
    [goToRange],
  );
  // CORE-SEC-001: final mark, read-only recommendation, password to modify,
  // labels, protected ranges.
  const runSecurity = useCallback(
    async (cmd: SheetCommand) => {
      if (!host) return null;
      try {
        const r = await host.exec<SheetSecurityResult>(cmd);
        await refreshInfo();
        return r;
      } catch (e) {
        return { error: e instanceof Error ? e.message : String(e) };
      }
    },
    [host, refreshInfo],
  );
  const protection = useFileProtection(runSecurity, (platform as Partial<Platform>).auth?.user);
  const { run: runProtect, setUi: setProtectUi } = protection;
  const protectionOpened = useRef(protection.opened);
  useEffect(() => {
    protectionOpened.current = protection.opened;
  });
  // Each opened workbook: identity, then the read-only prompt when it asks for one.
  useEffect(() => {
    if (loadSeq > 0) void protectionOpened.current();
  }, [loadSeq]);

  const chooseSlicerItems = useCallback(
    (info: SlicerInfo, items: string[]) => {
      void exec({ cmd: 'slicerSelect', sheet, index: info.index, items });
    },
    [exec, sheet],
  );
  const deleteFrame = useCallback(
    async (kind: 'slicer' | 'timeline', index: number) => {
      setFrameSel(null);
      await exec({ cmd: kind === 'slicer' ? 'deleteSlicer' : 'deleteTimeline', sheet, index });
    },
    [exec, sheet, setFrameSel],
  );
  /** The source records of a pivot table value cell on a new sheet (drill-down). */
  const drillDown = useCallback(
    async (row: number, col: number) => {
      const r = await exec<{ sheet: number; name: string; rows: number }>({
        cmd: 'pivotDrillDown',
        sheet,
        row,
        col,
        name: t('sheetSlicer.detailSheet'),
        labels: pivotLabels,
      });
      if (!r) return;
      setSheet(r.sheet);
      setSelection(single({ row: 0, col: 0 }));
      setStatus(t('sheetSlicer.detailShown', { count: r.rows, name: r.name }));
    },
    [exec, sheet, t, pivotLabels],
  );

  /** Expand or collapse the pivot item labelled in a cell, or every item of an outer field. */
  const drill = useCallback(
    (at: CellPos, state: 'expand' | 'collapse' | 'toggle', field?: number) =>
      exec({ cmd: 'pivotDrill', sheet, ...at, state, field, labels: pivotLabels }),
    [exec, sheet, pivotLabels],
  );

  // ------------------------------------------------------------- comments

  const hasThreads = (info?.threads ?? 0) > 0;
  const hasLinks = (info?.links ?? 0) > 0;
  const hasNames = (info?.names ?? 0) > 0;
  const [threadsRev, setThreadsRev] = useState(0);
  const hasBook = !!info;
  useEffect(() => {
    if (!host || !hasBook) return;
    let cancelled = false;
    void host
      .exec<SheetThreadInfo[]>({ cmd: 'comments', sheet })
      .then((r) => {
        if (cancelled) return;
        const next = Array.isArray(r) ? r : [];
        // The same threads keep their array: nothing renders again after a cell edit.
        setThreads((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, hasBook, revision, threadsRev]);
  useEffect(() => {
    if (!host || !hasBook) return;
    let live = true;
    void host
      .exec<SheetNote[]>({ cmd: 'notes', sheet })
      .then((all) => {
        const next = all.map(({ row, col, visible }) => ({ row, col, visible }));
        if (live) setNotes((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, sheet, hasBook, revision]);
  const activeNote = notes.find(
    (n) => n.row === selection.active.row && n.col === selection.active.col,
  );
  const allNotesShown = notes.length > 0 && notes.every((n) => n.visible);
  /** Runs a comment command (one undo step) and reloads the threads. */
  const commentCmd = useCallback(
    async (cmd: SheetCommand) => {
      const r = await exec<{ id?: string }>(cmd);
      setThreadsRev((n) => n + 1);
      return r;
    },
    [exec],
  );
  /** The thread on the active cell (Review ▸ Delete). */
  const activeThread = useMemo(
    () =>
      threads.find((x) => x.row === selection.active.row && x.col === selection.active.col)?.id ??
      null,
    [threads, selection.active.row, selection.active.col],
  );
  // Page Layout ▸ Background: whether the sheet has a picture behind its cells.
  const [background, setBackground] = useState(false);
  useEffect(() => {
    if (!host || !hasBook) return;
    let cancelled = false;
    void host
      .exec<{ image: string | null }>({ cmd: 'sheetBackground', sheet })
      .then((r) => !cancelled && setBackground(!!r?.image))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, hasBook, revision]);
  /** Where the grid scrolls once a new zoom is laid out (View ▸ Zoom to Selection), in pixels. */
  const [scrollGoal, setScrollGoal] = useState<{ x: number; y: number; rtl: boolean } | null>(null);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!scrollGoal || !el) return;
    scrollAlong(el, scrollGoal.x, scrollGoal.rtl);
    el.scrollTop = scrollGoal.y;
  }, [scrollGoal]);
  /** Cells to fill the window with (10–400 %, as the zoom box), brought to its corner. */
  const [zoomGoal, setZoomGoal] = useState<{ sheet: number; range: SheetRange } | null>(null);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!zoomGoal || !host || !el) return;
    let cancelled = false;
    const { sheet: at, range: r } = zoomGoal;
    const all = { sheet: at, scrollX: 0, scrollY: 0, width: 1e6, height: 1e6 };
    void Promise.all([host.rangeRect(all, r.r0, r.c0, r.r1, r.c1), host.rangeRect(all, 0, 0, 0, 0)])
      .then((boxes) => {
        const [box, first] = boxes.map((b) => b && along(b, all.width, rtl));
        if (cancelled || !box || !first) return;
        const fit = selectionZoom(
          { w: box.w, h: box.h },
          { w: el.clientWidth, h: el.clientHeight },
          { w: first.x, h: first.y },
          pxPerPt(),
        );
        setZoom(fit);
        setScrollGoal({
          x: (box.x - first.x) * pxPerPt() * fit,
          y: (box.y - first.y) * pxPerPt() * fit,
          rtl,
        });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [zoomGoal, host, rtl]);
  /** Posts a comment / reply with its @mentions and task, then notifies the people (CORE-COMMENT-001). */
  const postComment = useCallback(
    async (target: { row: number; col: number } | { parent: string }, extra: MentionSubmit) => {
      const r = await commentCmd({
        cmd: 'addComment',
        sheet,
        ...target,
        text: extra.text,
        author: platform.auth?.user?.name ?? '',
        date: new Date().toISOString(),
        ...mentionFields(extra.mentions, extra.assignee),
      });
      if (r?.id) {
        void notifyMentions(platform.people, {
          commentId: r.id,
          text: extra.text.trim(),
          mentions: extra.mentions,
          assignee: extra.assignee,
          app: 'sheet',
        });
      }
    },
    [commentCmd, sheet, platform],
  );
  const commentLabels = useMemo(
    () => ({
      title: t('sheetEditor.comments.title'),
      empty: t('sheetEditor.comments.empty'),
      newComment: t('sheetEditor.comments.new'),
      newPlaceholder: t('sheetEditor.comments.newPlaceholder'),
      reply: t('sheetEditor.comments.reply'),
      replyPlaceholder: t('sheetEditor.comments.replyPlaceholder'),
      resolve: t('sheetEditor.comments.resolve'),
      reopen: t('sheetEditor.comments.reopen'),
      delete: t('sheetEditor.comments.delete'),
      close: t('sheetEditor.comments.close'),
      resolved: t('sheetEditor.comments.resolved'),
      assignTo: t('comments.assignTo'),
      noMatches: t('comments.noMatches'),
      people: t('comments.people'),
      assignedTo: t('comments.assignedTo', { name: '{name}' }),
      taskDone: t('comments.taskDone', { name: '{name}' }),
    }),
    [t],
  );

  /** Enters what is being typed; `false`: refused, the cell editor stays or the cell is as it was. */
  const enter = useCallback(
    async (
      next?: Selection,
      acceptFlash = false,
      entry: EditState | null = edit,
    ): Promise<boolean> => {
      if (!host || !entry) {
        if (next) setSelection(next);
        return true;
      }
      typed.current += 1;
      let e = entry;
      const asked = e.percent ? null : percentAsked.current;
      percentAsked.current = null;
      const hint = flashHintRef.current;
      setFlashHint(null);
      // The edited cell's sheet (references may have been picked on another one).
      const target = e.sheet ?? sheet;
      setEdit(null);
      if (target !== sheet) setSheet(target);
      // An entry ends the copy mark (the marked cells can no longer be pasted with Enter).
      setCopyMark(null);
      if (inputRef.current) inputRef.current.value = '';
      // Move first so typing that follows lands in the next cell.
      if (next) setSelection(next);
      try {
        // Typed and entered before the format of the cell was known.
        if (asked && (await asked)) e = { ...e, text: asPercent(e.text) };
        // A formula that does not parse (even read with `;` separators, decimal commas
        // and closing parentheses added) is not entered: the editor stays open on it.
        if (e.text.length > 1 && e.text.startsWith('=')) {
          const chk = await host.exec<FormulaCheck>({ cmd: 'checkFormula', formula: e.text });
          if (chk && chk.error) {
            holdBar.current = true;
            setSelection(single(e.pos));
            setEdit(e);
            setBarText(e.text);
            if (inputRef.current) inputRef.current.value = e.text;
            setDialog({
              kind: 'message',
              title: t('sheetEditor.formulaError.title'),
              message: t('sheetEditor.formulaError.message'),
            });
            return false;
          }
        }
        if (hasRule) {
          // Cells with a validation rule are checked by the engine (§18.3.1.32) before they change.
          const r = await host.exec<{ refused: Rejection | null }>({
            cmd: 'checkInput',
            sheet: target,
            row: e.pos.row,
            col: e.pos.col,
            input: e.text,
          });
          if (r?.refused) {
            setSelection(single(e.pos));
            const answer = await askEntry(r.refused);
            if (answer === 'edit') {
              holdBar.current = true;
              setEdit(e);
              setBarText(e.text);
              if (inputRef.current) inputRef.current.value = e.text;
              focusInput();
              return false;
            }
            if (answer === 'drop') {
              focusInput();
              return false;
            }
            if (next) setSelection(next);
          }
        }
        if (e.numFmt && e.text.startsWith('=')) {
          // A proposed total takes the number format of its numbers in the same undo step.
          const at = { r0: e.pos.row, c0: e.pos.col, r1: e.pos.row, c1: e.pos.col };
          await host.exec({
            cmd: 'batch',
            cmds: [
              { cmd: 'setInputs', sheet: target, cells: [[e.pos.row, e.pos.col, e.text]] },
              { cmd: 'format', sheet: target, range: at, patch: { numFmt: e.numFmt } },
            ],
          });
        } else if (e.opened) {
          await host.exec({
            cmd: 'setInputs',
            sheet: target,
            cells: [[e.pos.row, e.pos.col, e.text]],
            edited: true,
          });
        } else {
          await host.setInputs(target, [[e.pos.row, e.pos.col, e.text]]);
        }
        if (
          acceptFlash &&
          hint &&
          hint.sheet === target &&
          hint.row === e.pos.row &&
          hint.col === e.pos.col &&
          hint.text === e.text
        ) {
          // Enter on a Flash Fill suggestion fills the rest of the column or row as shown.
          await host.exec({
            cmd: 'flashFill',
            sheet: target,
            row: e.pos.row,
            col: e.pos.col,
            across: hint.across,
          });
        }
        await refreshInfo();
      } catch (err) {
        // Part of an array formula: the entry stays in the editor (Esc gives it up).
        if (String(err instanceof Error ? err.message : err).includes(ARRAY_PART)) {
          holdBar.current = true;
          setSelection(single(e.pos));
          setEdit(e);
          setBarText(e.text);
          if (inputRef.current) inputRef.current.value = e.text;
        }
        fail(err);
        focusInput();
        return false;
      }
      focusInput();
      return true;
    },
    [host, edit, sheet, refreshInfo, fail, focusInput, hasRule, askEntry, t],
  );

  const commit = useCallback(
    (...entry: Parameters<typeof enter>): Promise<boolean> => {
      const made = enter(...entry);
      entering.current = Promise.allSettled([entering.current, made]);
      return made;
    },
    [enter],
  );

  /** Enters the text being typed in a cell; `null` when there is none. */
  const [entry] = useState(() => {
    let settle: (() => Promise<boolean>) | null = null;
    return {
      settle: () => settle,
      use: (enter: typeof settle) => {
        settle = enter;
      },
    };
  });
  useLayoutEffect(() => {
    entry.use(edit ? () => commit(single(edit.pos)) : null);
  });

  const cancelEdit = useCallback(() => {
    setEdit(null);
    if (inputRef.current) inputRef.current.value = '';
    focusInput();
  }, [focusInput]);

  /**
   * Opens the cell editor with `initial`, or with the content of the cell (`at`, else the
   * active one). Keys pressed until the content is there go into the edit in their order;
   * `held`: the wait began already (a double click whose target the engine tells).
   */
  const startEdit = useCallback(
    async (
      inPlace: boolean,
      initial?: string,
      at?: CellPos,
      held?: readonly HeldKey[] | null,
    ): Promise<string | null> => {
      if (!host) return null;
      const pos = at ?? selection.active;
      const inBar = !!barRef.current && document.activeElement === barRef.current;
      if (!inBar) lastInput.current = 'cell';
      const open = (text: string) => {
        setEdit({ pos, text, inPlace, sheet, opened: initial === undefined });
        setBarText(text);
        if (!inBar) focusInput();
        putEditText(text, text.length);
      };
      if (initial !== undefined) {
        open(initial);
        return initial;
      }
      const keys = held ?? opening.begin();
      if (!keys) return null;
      let text: string;
      try {
        // An entry still being made is read back as entered.
        await entering.current;
        text = editableInput(await host.cell(sheet, pos.row, pos.col));
      } catch (e) {
        if (opening.done(keys)) fail(e);
        return null;
      }
      if (!opening.done(keys)) return null;
      // Text of an input method came through meanwhile.
      if (!inBar) text += inputRef.current?.value ?? '';
      flushSync(() => open(text));
      playKeys(editInput, keys);
      return text;
    },
    [host, selection, sheet, focusInput, putEditText, editInput, opening, fail],
  );

  /**
   * Opens the cell editor on `pos` with a proposed formula and `from..to` of it selected
   * (auto total: the range to adjust; insert function: the caret between the parentheses).
   * Enter commits, Esc cancels, as for any edit.
   */
  const proposeFormula = useCallback(
    (pos: CellPos, text: string, from: number, to: number, numFmt?: string) => {
      setSelection(single(pos));
      setExtra([]);
      setEdit({ pos, text, inPlace: true, ...(numFmt ? { numFmt } : {}) });
      setBarText(text);
      lastInput.current = 'cell';
      focusInput();
      putEditText(text, from, to);
    },
    [focusInput, putEditText],
  );

  /** Makes the active cell visible by adjusting the scroll position. */
  const reveal = useCallback(
    async (s: Selection) => {
      if (!host) return;
      const r = await host.rangeRect(view, s.active.row, s.active.col, s.active.row, s.active.col);
      const el = scrollerRef.current;
      if (!el) return;
      if (!r) {
        const { row, col } = s.active;
        const shown = { w: size.w / scale, h: size.h / scale };
        const to = await placeFor(sheet, { r0: row, c0: col, r1: row, c1: col }, shown);
        setContent((c) => ({
          ...c,
          w: Math.max(c.w, to.x + shown.w),
          h: Math.max(c.h, to.y + shown.h),
        }));
        scrollSheet(sheet, to);
        return;
      }
      const w = r.w * scale;
      const h = r.h * scale;
      const x = along(r, size.w / scale, rtl).x * scale;
      const y = r.y * scale;
      // From where the view was when the place was asked for: keys that follow each other
      // quickly must not add the same way twice.
      const [left, top] = [view.scrollX * scale, view.scrollY * scale];
      const to = { x: scrolledX(el), y: el.scrollTop };
      if (x + w > size.w) to.x = Math.max(to.x, left + x + w - size.w + 4);
      else if (x < 40) to.x = Math.max(0, Math.min(to.x, left - (40 - x)));
      if (y + h > size.h) to.y = Math.max(to.y, top + y + h - size.h + 4);
      else if (y < 20) to.y = Math.max(0, Math.min(to.y, top - (20 - y)));
      if (to.x + el.clientWidth > el.scrollWidth || to.y + el.clientHeight > el.scrollHeight) {
        // Past the used cells there is no room to scroll to yet.
        const at = { x: to.x / scale, y: to.y / scale };
        setContent((c) => ({
          ...c,
          w: Math.max(c.w, at.x + size.w / scale),
          h: Math.max(c.h, at.y + size.h / scale),
        }));
        scrollSheet(sheet, at);
        return;
      }
      if (to.x !== scrolledX(el)) scrollAlong(el, to.x, rtl);
      if (to.y !== el.scrollTop) el.scrollTop = to.y;
    },
    [host, view, scale, size, rtl, sheet, placeFor, scrollSheet],
  );

  const select = useCallback(
    (s: Selection) => {
      setSelection(s);
      setExtra([]);
      clearShape();
      void reveal(s);
    },
    [reveal, clearShape],
  );
  /** The validation list of the active cell, else the text entries of its column. */
  const openPickList = useCallback(async () => {
    if (dvList) {
      setPick({ items: dvList, index: 0 });
      return;
    }
    const { row, col } = selection.active;
    const list = await host?.exec<string[]>({ cmd: 'columnEntries', sheet, row, col });
    const items = [...(list ?? [])].sort((x, y) =>
      x.localeCompare(y, i18n.language, { sensitivity: 'base' }),
    );
    if (items.length) setPick({ items, index: 0 });
  }, [dvList, host, sheet, selection, i18n]);
  /** Selects several ranges at once; the first one holds the active cell. */
  const selectRanges = useCallback(
    (ranges: SheetRange[]) => {
      const [first, ...rest] = ranges.map((r) =>
        span({ row: r.r0, col: r.c0 }, { row: r.r1, col: r.c1 }),
      );
      if (!first) return;
      select(first);
      setExtra(rest.map(rangeOf));
    },
    [select],
  );

  // The latest `select` (it changes with the scroll position), the cell editor and whether a
  // cell is being edited, for the auto total commands, which are built once.
  const [autoSumLink] = useState(() => new AutoSumLink<Selection>());
  useEffect(() => {
    autoSumLink.attach(select, proposeFormula, edit !== null);
  });

  /**
   * Auto total (Σ, Alt+=): the engine plans it (`autoSum`, read only) and the plan runs as one
   * batch — one undo step. One cell: the formula is proposed in the cell editor instead.
   */
  const runAutoSum = useCallback(
    async (s: SheetEditorState, fn: AutoSumFunction) => {
      if (autoSumLink.editing()) return;
      const plan = await s.host.exec<AutoSumPlan>({
        cmd: 'autoSum',
        sheet: s.sheet,
        range: toRange(rangeOf(s.selection)),
        function: fn,
      });
      if (plan.mode === 'edit') {
        autoSumLink.propose(
          { row: plan.row, col: plan.col },
          plan.text,
          plan.selStart,
          plan.selEnd,
          plan.numFmt ?? undefined,
        );
        return;
      }
      const cmd = autoSumCommand(plan, s.sheet, t('tableDesign.totalLabel'));
      if (plan.mode === 'none' || !cmd) {
        setStatus(t('autoSum.nothing'));
        return;
      }
      if ((await exec(cmd)) === null) return;
      const to = plan.select;
      autoSumLink.select(span({ row: to.r0, col: to.c0 }, { row: to.r1, col: to.c1 }));
    },
    [exec, t, autoSumLink],
  );

  // Read aloud (CORE-LANG-003): the selected cells row by row; the active cell follows.
  const readAloud = useReadAloud(platform.speech, 'cell');
  const [readAloudLink] = useState(() => new ReadAloudLink<SheetEditorState>());
  const beginRead = useCallback(
    async (st: SheetEditorState) => {
      const sel = st.selection;
      const { units, cells } = await sheetReadUnits(
        st.host,
        st.sheet,
        rangeOf(sel),
        spelling.lang || i18n.language || 'en-US',
      );
      await readAloudLink.aloud()?.start({
        units,
        onUnit: (i) => {
          const c = cells[i];
          if (!c) return;
          const next = { ...sel, active: { row: c.row, col: c.col } };
          setSelection(next);
          void reveal(next);
        },
      });
    },
    [spelling.lang, i18n.language, reveal, readAloudLink],
  );
  useEffect(() => {
    readAloudLink.attach(readAloud, beginRead);
  });

  // Dictation (CORE-LANG-002): into the active cell editor at its caret (an in-place edit of
  // the active cell opens when none is). The target reads the editor through refs.
  const dictLive = useRef({ edit, selection, sheet, host });
  useEffect(() => {
    dictLive.current = { edit, selection, sheet, host };
  });
  const dictationTarget = useCallback(() => {
    const input = () => (lastInput.current === 'bar' ? barRef.current : inputRef.current);
    const set = (text: string, caret: number, pos?: CellPos) => {
      const live = dictLive.current;
      const next: EditState = live.edit
        ? { ...live.edit, text }
        : { pos: pos ?? live.selection.active, text, inPlace: true };
      live.edit = next;
      setEdit(next);
      setBarText(text);
      putEditText(text, caret);
    };
    return sheetDictationTarget({
      editing: () => {
        const el = input();
        if (!dictLive.current.edit || !el) return null;
        const text = el.value;
        return {
          text,
          start: el.selectionStart ?? text.length,
          end: el.selectionEnd ?? text.length,
        };
      },
      begin: async () => {
        const { host: h, sheet: sh, selection: sel } = dictLive.current;
        if (!h) return null;
        const pos = sel.active;
        const c = await h.cell(sh, pos.row, pos.col);
        lastInput.current = 'cell';
        set(c.input, c.input.length, pos);
        return { text: c.input, start: c.input.length, end: c.input.length };
      },
      set: (text, caret) => set(text, caret),
    });
  }, [putEditText]);
  const dictation = useDictation(platform.dictation, dictationTarget);
  const [dictationLink] = useState(() => new DictationLink());
  useEffect(() => {
    dictationLink.attach(dictation);
  });

  // Translation (CORE-LANG-001): the active cell in the pane; the selected cells in place or
  // into new columns.
  const translate = useTranslate(platform.translation, platform.clipboard);
  const [translateLink] = useState(() => new TranslateLink());
  useEffect(() => {
    translateLink.attach(translate);
  });
  const beginTranslate = useCallback(
    async (st: SheetEditorState, action?: string) => {
      const range = rangeOf(st.selection);
      const { row, col } = st.selection.active;
      const cell = await st.host.cell(st.sheet, row, col);
      const cellsAction = (id: string, mode: CellTranslateMode): TranslateAction => ({
        id,
        label: t(`translate.actions.${id}`),
        run: async ({ from, to, signal, onProgress }) => {
          const provider = platform.translation;
          if (!provider) return;
          const n = await translateCells(st.host, st.sheet, range, provider, from, to, mode, {
            signal,
            onProgress,
          });
          if (n) await refreshInfo();
          return n ? t('translate.done.cells', { count: n }) : t('translate.done.nothing');
        },
      });
      const text = cell.input.startsWith('=') ? '' : cell.display;
      translateLink.open({
        source: {
          text,
          replace: async (tr) => {
            await st.host.setInputs(st.sheet, [[row, col, asTextInput(tr)]]);
            await refreshInfo();
          },
        },
        actions: [
          cellsAction('cellsNewColumn', 'newColumn'),
          cellsAction('cellsInPlace', 'inPlace'),
        ],
        autoRun: action,
      });
    },
    [platform.translation, refreshInfo, t, translateLink],
  );

  // Map chart boundary datasets found next to the app (CORE-CHART-006), registered once per engine.
  // The engine directly, not the recorded host: this is no user action.
  useEffect(() => {
    if (platform.sheet) void registerMapDatasets(platform.sheet, platform.mapDatasets);
  }, [platform.sheet, platform.mapDatasets]);

  // Thesaurus (CORE-THES-001): the pane on the word of the active cell (a cell holding one word);
  // a replacement writes the cell (one undoable edit) in the word's capitalisation.
  const thesaurus = useThesaurus(platform.thesaurus);
  const [thesaurusLink] = useState(() => new ThesaurusLink());
  useEffect(() => {
    thesaurusLink.attach(thesaurus);
  });
  const beginThesaurus = useCallback(
    async (st: SheetEditorState) => {
      const { row, col } = st.selection.active;
      const at = { sheet: st.sheet, row, col };
      const cell = await st.host.cell(at.sheet, row, col);
      const word = cellWord(cell.input, cell.display);
      thesaurusLink.open({
        target: {
          word: word ?? '',
          ...(word
            ? {
                replace: async (text: string, expected: string) => {
                  const now = await st.host.cell(at.sheet, at.row, at.col);
                  if (cellWord(now.input, now.display) !== expected) return false;
                  await st.host.setInputs(at.sheet, [[at.row, at.col, asTextInput(text)]]);
                  await refreshInfo();
                  return true;
                },
              }
            : {}),
        },
      });
    },
    [refreshInfo, thesaurusLink],
  );

  // BlueAI (CORE-AI-001): a task pane; its features read the selection of the moment they run.
  const ai = useBlueAi(platform.ai, platform.clipboard);
  const [aiLink] = useState(() => new AiLink());
  const [aiTarget] = useState(() => new SheetAiTargetLink());
  useEffect(() => {
    aiLink.attach(ai);
  });
  const beginAi = useCallback(
    (_st: SheetEditorState, feature?: string) =>
      aiLink.open({
        features: sheetAiFeatures({
          t: (key, options) => t(key, options ?? {}),
          target: () => aiTarget.get(),
          changed: refreshInfo,
        }),
        feature,
      }),
    [aiLink, aiTarget, refreshInfo, t],
  );

  /** Every range of the selection (multi-range with Ctrl), the current one last. */
  const allRanges = useMemo(() => [...extra, rangeOf(selection)], [extra, selection]);

  const clearSelection = useCallback(async () => {
    if (!host) return;
    const cells: [number, number, string][] = [];
    const seen = new Set<string>();
    for (const r of allRanges) {
      const lastRow = Math.min(r.r1, info?.sheets[sheet]?.lastRow ?? r.r1);
      const lastCol = Math.min(r.c1, info?.sheets[sheet]?.lastCol ?? r.c1);
      for (let row = r.r0; row <= lastRow; row++)
        for (let col = r.c0; col <= lastCol; col++) {
          const k = `${row}:${col}`;
          if (seen.has(k)) continue;
          seen.add(k);
          cells.push([row, col, '']);
        }
    }
    setCopyMark(null);
    if (cells.length) {
      await host.setInputs(sheet, cells);
      await refreshInfo();
    }
  }, [host, allRanges, info, sheet, refreshInfo]);

  const copyNow = useCallback(
    async (cut: boolean) => {
      if (!host) return;
      if (picks.length) {
        const res = await exec<{ data: string; text: string }>(
          { cmd: 'copyShapes', sheet, ...objectsOf(picks), cut, name: fileName },
          cut,
        );
        if (!res) {
          copied.fail();
          return;
        }
        copied.setShapes(res);
        setLastCopy(null);
        setCopyMark(null);
        if (cut) clearShape();
        await writeObjects(platform.clipboard, res);
        setStatus(cut ? t('sheetEditor.cutDone') : t('sheetEditor.copied'));
        return;
      }
      const r = rangeOf(selection);
      const res = await host
        .exec<{ text: string }>({
          cmd: 'copy',
          sheet,
          range: toRange(copiedRange(selection)),
          cut,
          ...(extra.length ? { areas: extra.map(toRange) } : {}),
        })
        .catch((e: unknown) => {
          // Said, and the next paste brings nothing instead of the copy before.
          copied.fail();
          setLastCopy(null);
          setCopyMark(null);
          fail(e);
          return null;
        });
      if (!res) return;
      const text = res.text;
      copied.setCells(text);
      setLastCopy(text);
      setLastCut(cut);
      const name = cuts.start(cut);
      setCopyMark({ sheet, range: r, cut, areas: extra });
      clipboardHistory.push({ app: 'sheet', kind: 'cells', text });
      const whole = await writeCells(host, platform.clipboard, text, fileName, name);
      if (!whole) setStatus(t('sheetEditor.copiedPart'));
      else setStatus(cut ? t('sheetEditor.cutDone') : t('sheetEditor.copied'));
    },
    [
      host,
      selection,
      extra,
      sheet,
      platform,
      t,
      picks,
      exec,
      clearShape,
      copied,
      fail,
      fileName,
      cuts,
    ],
  );
  const copy = useCallback((cut: boolean) => copied.track(copyNow(cut)), [copied, copyNow]);

  /** A choice of the Paste menu or of Paste Special. */
  const pasteAs = useCallback(
    async (choice: PasteChoice): Promise<void> => {
      if (!host) return;
      const r = rangeOf(selection);
      if (choice.kind === 'picture' || choice.kind === 'linkedPicture') {
        const shown = await host.exec<{ index: number } | null>({
          cmd: 'pastePicture',
          sheet,
          row: r.r0,
          col: r.c0,
          linked: choice.kind === 'linkedPicture',
          name: t('sheetEditor.shapeTools.picture'),
        });
        if (!shown) setStatus(t('sheetEditor.pasteSpecial.empty'));
        await refreshInfo();
        if (shown) selectShapes([shown.index]);
        return;
      }
      const got = await pasteChoice(host, choice, {
        sheet,
        row: r.r0,
        col: r.c0,
        range: toRange(r),
      });
      if (!got) {
        setStatus(t('sheetEditor.pasteSpecial.empty'));
        return;
      }
      setSelection(span({ row: got.r0, col: got.c0 }, { row: got.r1, col: got.c1 }));
      await refreshInfo();
    },
    [host, selection, sheet, refreshInfo, selectShapes, t],
  );

  /** Where Go To went from. */
  const [placesBefore] = useState(() => new PlacesBefore());
  /** Find and Replace beside the sheet, and what it looks for. */
  const [finding, setFinding] = useState<{ replace: boolean } | null>(null);
  const [findMemory] = useState(() => new FindMemory());
  const [functionLink] = useState(() => new FunctionLink());
  /** Where Find starts; several selected cells are searched alone. */
  const findPlace = useMemo(() => {
    const r = rangeOf(shownSelection(selection, merges));
    const several = extra.length > 0 || !isOneCell(r, merges);
    return {
      sheet,
      active: selection.active,
      ranges: several ? [r, ...extra].map(toRange) : [],
    };
  }, [selection, extra, merges, sheet]);
  /** Shows a found cell; the selected cells it was looked for in stay selected. */
  const showFound = useCallback(
    (at: CellAt) => {
      const pos = { row: at.row, col: at.col };
      const areas = at.sheet === sheet && findPlace.ranges.length ? findPlace.ranges : [];
      const i = areas.findIndex(
        (a) => pos.row >= a.r0 && pos.row <= a.r1 && pos.col >= a.c0 && pos.col <= a.c1,
      );
      const area = areas[i];
      if (!area) {
        void goToRanges(at.sheet, [{ r0: pos.row, c0: pos.col, r1: pos.row, c1: pos.col }]);
        return;
      }
      const inside = {
        anchor: { row: area.r0, col: area.c0 },
        focus: { row: area.r1, col: area.c1 },
        active: pos,
      };
      setSelection(inside);
      setExtra(areas.filter((_, k) => k !== i));
      clearShape();
      void reveal(inside);
    },
    [sheet, findPlace, goToRanges, clearShape, reveal],
  );
  const settleEdit = useCallback(async () => (await entry.settle()?.()) ?? true, [entry]);
  useEffect(() => {
    findMemory.attach(async (back) => {
      if (!host || !findMemory.usable) {
        setFinding({ replace: false });
        return;
      }
      if (!(await settleEdit())) return;
      const at = await findStep(host, findMemory.settings, findPlace, back);
      if (at) showFound(at);
      else
        setDialog({
          kind: 'message',
          title: t('sheetDlg.find.title'),
          message: t('sheetDlg.find.none'),
        });
    });
  });

  // Another window pasted the cells cut here: they leave this workbook.
  useEffect(() => {
    if (!host) return;
    const held = (name: string) => !edit && !!copyMark?.cut && cuts.isOwn(name);
    return cuts.serve({
      held,
      leave: async (name, place) => {
        if (!held(name)) return false;
        cuts.letGo();
        setCopyMark(null);
        const { removed } = await host.exec<{ removed: boolean }>({ cmd: 'cutTaken', ...place });
        if (removed) {
          setStatus(t('sheetEditor.cutLeft'));
          await refreshInfo();
        }
        return removed;
      },
    });
  }, [host, edit, copyMark, refreshInfo, t, cuts]);

  /** Paste our own copied cells, then offer the other paste modes. */
  const ownPaste = useCallback(
    async (cut = lastCut): Promise<boolean> => {
      if (!host) return false;
      const r = rangeOf(selection);
      const base: SheetPasteBase = { sheet, row: r.r0, col: r.c0, range: toRange(r) };
      let res: { range: SheetRange; objectsLeft?: boolean } | null;
      try {
        res = await host.exec(sheetPasteCommand('all', base));
      } catch (e) {
        fail(e);
        return true;
      }
      if (!res) return false;
      if (res.objectsLeft) setStatus(t('sheetEditor.pasteObjectsLeft'));
      const sel = span(
        { row: res.range.r0, col: res.range.c0 },
        { row: res.range.r1, col: res.range.c1 },
      );
      setSelection(sel);
      await refreshInfo();
      setPasteUi(cut ? null : (old) => ({ n: (old?.n ?? 0) + 1, mode: 'all', base, sel }));
      // Cut cells move once: their mark ends with the paste (copied ones stay marked).
      if (cut) setCopyMark(null);
      const name = cuts.brought();
      if (name) {
        const left = await cuts.taken(name, {
          book: fileName || (info?.name ?? ''),
          to: info?.sheets[sheet]?.name ?? '',
          row: res.range.r0,
          col: res.range.c0,
        });
        if (!left) setStatus(t('sheetEditor.cutKept'));
        // Nothing is there for a second time.
        setLastCopy(null);
        copied.setCells('');
        await platform.clipboard.writeText('');
      }
      return true;
    },
    [host, selection, sheet, refreshInfo, lastCut, fail, t, info, fileName, copied, platform, cuts],
  );

  /** Redo the last paste in another mode: undo it, paste again (one undo step overall). */
  const switchPaste = useCallback(
    async (choice: SheetPasteChoice) => {
      const ui = pasteUi && pasteUi.sel === position ? pasteUi : null;
      if (!host || !ui || ui.mode === choice) return;
      if (!(await host.undo())) return;
      let res = await host.exec<{ range: SheetRange } | null>(sheetPasteCommand(choice, ui.base));
      if (!res) {
        res = await host.exec<{ range: SheetRange } | null>(sheetPasteCommand(ui.mode, ui.base));
        choice = ui.mode;
      }
      if (res) {
        const got = res.range;
        const sel = span({ row: got.r0, col: got.c0 }, { row: got.r1, col: got.c1 });
        setSelection(sel);
        setPasteUi({ n: ui.n + 1, mode: choice, base: ui.base, sel });
      }
      await refreshInfo();
    },
    [host, pasteUi, position, refreshInfo],
  );

  /** Paste text (tab-separated values) at the selection. */
  const pasteTsv = useCallback(
    async (text: string) => {
      if (!host) return;
      const rows = parseTsv(text);
      if (!rows.length) return;
      const r = rangeOf(selection);
      const cells = pasteCells({ row: r.r0, col: r.c0 }, rows);
      await host.exec({ cmd: 'setInputs', sheet, cells, pasted: true });
      const lastRow = r.r0 + rows.length - 1;
      const lastCol = r.c0 + Math.max(...rows.map((x) => x.length)) - 1;
      setSelection(span({ row: r.r0, col: r.c0 }, { row: lastRow, col: lastCol }));
      await refreshInfo();
    },
    [host, selection, sheet, refreshInfo],
  );

  /** Paste an item of the clipboard history: our latest copy as cells, others as text. */
  const pasteItem = useCallback(
    async (item: ClipItem) => {
      if (item.app === 'sheet' && lastCopy !== null && norm(item.text) === norm(lastCopy)) {
        if (await ownPaste()) return;
      }
      await pasteTsv(item.text);
    },
    [lastCopy, ownPaste, pasteTsv],
  );

  const paste = useCallback(async () => {
    if (!host) return;
    const { shapes: shapeClip, cells: lastCells } = await copied.settled();
    const text = await platform.clipboard.readText();
    // Copied objects: beside the selected one, else at the active cell.
    const pasteObjects = async (data: string, foreign: boolean) => {
      const { row, col } = selection.active;
      const res = await exec<SheetObjects>({
        cmd: 'pasteShapes',
        sheet,
        data,
        ...(picks.length ? {} : { at: [row, col] }),
        ...(foreign ? { foreign } : {}),
      });
      if (res) selectShapes(idsOf(res));
    };
    if (shapeClip && norm(text) === norm(shapeClip.text)) {
      // Charts without a title have no text: another window may have copied since.
      const other = text ? null : await readObjects(platform.clipboard);
      const foreign = other !== null && other !== shapeClip.data;
      await pasteObjects(foreign ? other : shapeClip.data, foreign);
      return;
    }
    // Our own copy: paste the cell records (formats, adjusted formulas).
    if (lastCells !== null && norm(text) === norm(lastCells)) {
      if (await ownPaste()) return;
    }
    if (copied.isStale(text)) {
      setStatus(t('sheetEditor.pasteSpecial.empty'));
      return;
    }
    // Cells of another window, or a table of another program.
    const taken = await takeCells(host, platform.clipboard, (name) => cuts.held(name));
    if (taken?.objects) {
      await pasteObjects(taken.objects, true);
      return;
    }
    if (taken) {
      cuts.bring(taken.cut);
      copied.setCells(text);
      setLastCopy(text);
      setLastCut(taken.cut !== null);
      setCopyMark(null);
      if (await ownPaste(taken.cut !== null)) {
        if (taken.stay) setStatus(t('sheetEditor.cutCopied'));
        return;
      }
    }
    await pasteTsv(text);
  }, [
    host,
    platform,
    selection,
    sheet,
    ownPaste,
    pasteTsv,
    picks,
    exec,
    selectShapes,
    copied,
    t,
    cuts,
  ]);

  /** Enter with copied cells marked: paste them once and end the mark. */
  const enterPaste = useCallback(async () => {
    if (!(await ownPaste())) await paste();
    setCopyMark(null);
  }, [ownPaste, paste]);

  /** One command per range of the selection, as one undo step when there are several. */
  const onRanges = useCallback(
    (make: (range: SheetRange) => SheetCommand) => oneStep(allRanges.map((r) => make(toRange(r)))),
    [allRanges],
  );
  const onAllRanges = useCallback(
    (make: (range: SheetRange) => SheetCommand) => exec(onRanges(make)),
    [exec, onRanges],
  );

  const formatSel = useCallback(
    (patch: StylePatch) => onAllRanges((range) => ({ cmd: 'format', sheet, range, patch })),
    [onAllRanges, sheet],
  );

  /** The command that formats the selection, for the live preview. */
  const look = useCallback(
    (patch: StylePatch) => onRanges((range) => ({ cmd: 'format', sheet, range, patch })),
    [onRanges, sheet],
  );

  const borderSel = useCallback(
    (spec: BorderSpec) => onAllRanges((range) => ({ cmd: 'borders', sheet, range, spec })),
    [onAllRanges, sheet],
  );

  /** Colours and border the Home split buttons apply: the ones picked last. */
  const [lastUsed, setLastUsed] = useState({ font: 'FF0000', fill: 'FFFF00', border: 'bottom' });
  const setLast = useCallback(
    (patch: Partial<{ font: string; fill: string; border: string }>) =>
      setLastUsed((l) => ({ ...l, ...patch })),
    [],
  );
  /** A border of the borders menu on every range of the selection (one undo step). */
  const applyBorder = useCallback(
    (id: string) => {
      const specs = BORDER_MENU[id] ?? [];
      const cmds: SheetCommand[] = allRanges.flatMap((r) =>
        specs.map((spec) => ({ cmd: 'borders' as const, sheet, range: toRange(r), spec })),
      );
      if (!cmds.length) return Promise.resolve(null);
      return exec(cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds });
    },
    [allRanges, sheet, exec],
  );
  /** The split buttons: the last colour / border again. */
  const applyLast = useCallback(
    (which: 'font' | 'fill' | 'border') => {
      if (which === 'border') return applyBorder(lastUsed.border);
      return formatSel(
        which === 'font' ? { fontColor: lastUsed.font } : { fillColor: lastUsed.fill },
      );
    },
    [applyBorder, formatSel, lastUsed],
  );
  /**
   * Format painter button: on / off; a second click soon after the first (a double click)
   * keeps it on for several targets until Esc or another click.
   */
  const togglePainter = useCallback(
    (sel: Selection) => {
      const now = Date.now();
      if (painter && !painterKeep.sticky && now - painterKeep.at < 450) {
        setPainterKeep({ sticky: true, at: painterKeep.at });
        return;
      }
      setPainterKeep({ sticky: false, at: now });
      setPainter((p) => (p ? null : rangeOf(sel)));
    },
    [painter, painterKeep],
  );
  /**
   * A table over `r`; without names in its first row, a row of names (Column1, …) is put
   * above the data first, all in one undo step.
   */
  const createTable = useCallback(
    async (r: Range, headers: boolean, style?: string): Promise<number | null> => {
      if (!host) return null;
      if (headers && !style) {
        const made = await exec<{ index: number }>({
          cmd: 'createTable',
          sheet,
          range: toRange(r),
        });
        return made?.index ?? null;
      }
      const since = (await host.exec<{ history: number } | null>({ cmd: 'historyLen' }))?.history;
      /** The new table with the style picked under Format as Table ▾. */
      const make = async (range: SheetRange) => {
        const made = await exec<{ index: number }>({ cmd: 'createTable', sheet, range });
        if (made && style) await exec({ cmd: 'tableUpdate', sheet, table: made.index, style });
        if (since !== undefined) await host.exec({ cmd: 'mergeHistory', since });
        // Refused: the row of names put above the data goes too.
        if (!made && !headers) await host.undo();
        await refreshInfo();
        return made?.index ?? null;
      };
      if (headers) return make(toRange(r));
      try {
        await host.exec({
          cmd: 'shiftCells',
          sheet,
          range: { r0: r.r0, c0: r.c0, r1: r.r0, c1: r.c1 },
          down: true,
          insert: true,
        });
      } catch (e) {
        // No room for the names: the first row of the data must not take them.
        fail(e);
        return null;
      }
      await host.setInputs(
        sheet,
        Array.from(
          { length: r.c1 - r.c0 + 1 },
          (_, i) =>
            [r.r0, r.c0 + i, t('sheetEditor.createTable.column', { n: i + 1 })] as [
              number,
              number,
              string,
            ],
        ),
      );
      return make({ r0: r.r0, c0: r.c0, r1: r.r1 + 1, c1: r.c1 });
    },
    [host, exec, sheet, t, refreshInfo, fail],
  );
  /**
   * The create-table question (Ctrl+T, Format as Table ▾): the data around a single cell,
   * "the first row holds the names" guessed from the cells.
   */
  const askTable = useCallback(
    async (at: Range, more: { style?: string; query?: boolean } = {}) => {
      if (!host) return;
      let r = at;
      if (isOneCell(r, merges)) {
        const reg = await exec<SheetRange>({ cmd: 'region', sheet, range: toRange(r) });
        if (reg) r = { r0: reg.r0, c0: reg.c0, r1: reg.r1, c1: reg.c1 };
      }
      const headers = await guessHeaders(host, sheet, r);
      setDialog({ kind: 'table', range: rangeA1(r), headers, ...more });
    },
    [host, exec, sheet, merges],
  );
  const focusBox = useCallback((testId: string) => {
    document.querySelector<HTMLElement>(`[data-testid="${testId}"]`)?.focus();
  }, []);

  const anchorOf = (id: string): { x: number; y: number } => {
    const el = document.querySelector(`[data-command="${id}"]`);
    const b = el?.getBoundingClientRect();
    return b ? { x: b.left, y: b.bottom + 2 } : { x: 80, y: 120 };
  };

  // ------------------------------------------------------------- commands

  /** An undo / redo in a shared workbook met a step it can no longer reach: say so. */
  const tellLost = useCallback(
    (what: 'undo' | 'redo') => {
      const text = t(`sheetEditor.stepLost.${what}`);
      setStatus(text);
      window.setTimeout(() => setStatus((now) => (now === text ? '' : now)), 10_000);
    },
    [t],
  );

  /** The workbook was written: the name chosen in the file dialog, and where it is. */
  // Recovery copies: this one goes once the workbook is saved.
  const recovery = useRecovery(
    platform,
    t,
    { prefix: 'bluesheet.autosave', ext: 'xlsx' },
    {
      name: saveName(fileName.replace(/\.[^.]+$/, ''), info?.variant, 'xlsx'),
      changed: () => saveState.changes.changed,
      version: () => saveState.changes.now,
      bytes: async () => {
        if (!host) throw new Error('no workbook');
        // Remembers what the opened file has that is not in the copy.
        return host.save('recovery', sheet);
      },
      mayLeave: leaving.ask,
      // As the workbook it was, a template included.
      open: (file) => openFile(file, undefined, true),
      fail,
    },
  );
  const dropCopy = recovery.saved;
  const showSaved = useCallback(
    (saved: SavedFile) => {
      setFileName(saved.name);
      platform.window.setTitle(`${saved.name} — ${t('app.sheet')}`);
      setStatus(t(savedMessage(saved, 'sheetEditor.saved'), { name: saved.path }));
      return dropCopy();
    },
    [platform, t, dropCopy],
  );

  /** Names of `lost` parts for a sentence. */
  const lostNames = (lost: string[]) => lost.map((k) => t(`legacy.lost.${k}`)).join(', ');
  /** Saves with `run`; the first time, after a question when parts of the file will be missing. */
  const saveOrAsk = useCallback(
    async (run: () => Promise<void>) => {
      if (!lostAsk) return run();
      setDialog({ kind: 'lostWarn', run: () => void run().catch(fail) });
    },
    [lostAsk, fail],
  );

  /** Save as the type picked in the "Save as" dialog (CORE-FMT-001). */
  const writeAsType = useCallback(
    async (ext: string) => {
      if (!host) return;
      try {
        // OpenDocument spreadsheet (the organization's default format): a copy written by
        // the ODF writer; Save keeps that type.
        if (ext === 'ods') {
          const name = withExtension(
            fileName.replace(/\.[^.]+$/, '') || t('sheetEditor.untitled'),
            'ods',
          );
          const saved = await saveState.file.save(
            platform.files,
            await fileBytes('ods'),
            name,
            mimeFor(name),
            { as: true },
          );
          if (saved) {
            saveState.saved(true);
            await showSaved(saved);
          }
          return;
        }
        const r = await host.exec<{ ok: boolean }>({ cmd: 'saveFormat', ext });
        if (!r.ok) return;
        const name = withExtension(fileName || t('sheetEditor.untitled'), ext);
        setFileName(name);
        await refreshInfo();
        const saved = await saveState.file.save(
          platform.files,
          await fileBytes('xlsx'),
          name,
          mimeFor(name),
          { as: true },
        );
        if (saved) {
          saveState.saved(false);
          await showSaved(saved);
        }
      } catch (e) {
        fail(e);
      }
    },
    [host, fileName, t, refreshInfo, platform, fileBytes, fail, saveState, showSaved],
  );
  const saveAsTypeChosen = (ext: string) => saveOrAsk(() => writeAsType(ext));

  const [shortcutsShown, setShortcutsShown] = useState(false);
  // View › Window (CORE-UI-007): the other windows, side by side, New Window.
  const windowTools = useWindowTools({
    platform,
    app: 'sheet',
    title: fileName,
    scroller: () => scrollerRef.current,
    getFile: async () => {
      if (!host || !info) return null;
      return {
        bytes: await fileBytes('xlsx'),
        name: `${(fileName || info.name).replace(/\.[^.]+$/, '')}.xlsx`,
      };
    },
    notify: setStatus,
    t,
  });
  const {
    newWindow: windowNew,
    arrangeAll: windowArrange,
    sideBySide: windowSideBySide,
    toggleSynchronous: windowToggleSync,
    resetPosition: windowReset,
    synchronous: windowSync,
  } = windowTools;
  const windowPaired = !!windowTools.paired;
  const { peers: windowPeers, switchTo: windowSwitch } = windowTools;
  const { hidden: windowHidden, hide: windowHide, unhide: windowUnhide } = windowTools;
  const { canUnhide: windowCanUnhide, reveal: windowReveal } = windowTools;
  useEffect(() => {
    // A workbook opened in a hidden window is seen.
    if (loadSeq > 0) windowReveal();
  }, [loadSeq, windowReveal]);
  const statusBar = useStatusBarPrefs(platform.shell, 'sheet');
  const locks = useLockKeys(
    statusBar.shown('capsLock') || statusBar.shown('numLock') || statusBar.shown('scrollLock'),
  );
  const accessibility = useAccessibilityState({
    check: async () =>
      host?.exec<InspectReport>({ cmd: 'inspect', accessibilityOnly: true }) ?? null,
    revision,
    document: loadSeq,
    enabled: !!info && statusBar.shown('accessibility'),
  });

  /** Split at the active cell (again: remove the split). A frozen sheet is unfrozen first. */
  const toggleSplit = useCallback(
    async (s: SheetEditorState) => {
      if (split) {
        setSplit(null);
        return;
      }
      if (!host) return;
      const frozen = {
        rows: info?.sheets[s.sheet]?.frozenRows ?? 0,
        cols: info?.sheets[s.sheet]?.frozenCols ?? 0,
      };
      if (splitNeedsUnfreeze(frozen)) {
        await exec({ cmd: 'freeze', sheet: s.sheet, rows: 0, cols: 0 });
        setStatus(t('windows.splitUnfroze'));
      }
      const { row, col } = s.selection.active;
      if (viewMode === 'pageLayout') {
        // The pages split in the middle, the second pane at the active cell.
        const middle = { orientation: 'horizontal', ratio: 0.5, scroll: { x: 0, y: 0 } } as const;
        setSplit({ ...middle, cell: { row, col }, zoom });
        return;
      }
      const [rect, origin] = await Promise.all([
        host.rangeRect(view, row, col, row, col),
        host.rangeRect({ ...view, scrollX: 0, scrollY: 0 }, 0, 0, 0, 0),
      ]);
      setSplit(
        splitAtCell({
          cell: { row, col },
          rect: rect && along(rect, view.width, rtl),
          headers: { x: origin ? along(origin, view.width, rtl).x : 0, y: origin?.y ?? 0 },
          view,
          zoom,
        }),
      );
    },
    [split, host, info, exec, view, viewMode, zoom, rtl, t],
  );
  // Another sheet or workbook: the split belonged to the one shown before.
  const splitScope = `${loadSeq}:${sheet}`;
  const [splitFor, setSplitFor] = useState(splitScope);
  if (splitFor !== splitScope) {
    setSplitFor(splitScope);
    setSplit(null);
  }

  const registry = useMemo(() => {
    const reg = new CommandRegistry<SheetEditorState>();
    // The organization's policy (BlueAdmin) turns BlueScript / signing commands off.
    reg.setBlocked((id) => policyBlocksCommand(platform.policy, id));
    const guard = async (
      st: SheetEditorState,
      f: (s: SheetEditorState) => Promise<unknown>,
    ): Promise<void> => {
      try {
        await f(st);
      } catch (e) {
        fail(e);
      }
    };
    const rng = (s: SheetEditorState) => toRange(rangeOf(s.selection));
    const add = (
      id: string,
      run: (s: SheetEditorState) => Promise<unknown>,
      extra: Partial<{
        shortcut: string;
        isEnabled: (s: SheetEditorState) => boolean;
        isChecked: (s: SheetEditorState) => boolean;
      }> = {},
    ) =>
      reg.register({
        id,
        run: (st) => guard(st, run),
        ...extra,
        ...(grouped.length > 1 && forOneSheet(id) && { isEnabled: () => false }),
      });
    const open = (d: DialogState) => async () => setDialog(d);
    const popup = (kind: string, id: string) => async () => setMenu({ kind, ...anchorOf(id) });

    // File
    add(
      'file.new',
      async (s) => {
        // On the desktop every workbook has its own window.
        if (platform.kind === 'desktop' && s.hasWorkbook)
          return platform.window.openNew('?app=sheet&start=1&new=1').catch(fail);
        const name = `${t('sheetEditor.untitled')}.xlsx`;
        if (!(await leaving.ask())) return;
        if (await load(() => s.host.newWorkbook(name), name)) saveState.reset(true);
      },
      { shortcut: 'Ctrl+N' },
    );
    add(
      'file.open',
      async () => {
        const f = await platform.files.openFile([
          '.xlsx',
          '.xlsm',
          '.xltx',
          '.xltm',
          '.xlsb',
          '.xls',
          '.ods',
          '.csv',
          // XML Spreadsheet 2003, Flat OPC, HTML tables (CORE-FMT-003).
          ...webOpenExtensions('sheet'),
          // SYLK, DIF, formatted text, dBASE tables (CORE-FMT-004).
          ...TABULAR_OPEN_EXTENSIONS,
        ]);
        if (!f || !(await leaving.ask())) return;
        setStatus(t('sheetEditor.loading'));
        if (!(await openFile(f))) return;
        await platform.shell.addRecentFile({
          name: f.name,
          path: f.path ?? f.name,
          openedAt: nowMs(),
        });
      },
      { shortcut: 'Ctrl+O' },
    );
    const baseName = () =>
      fileName.replace(
        /\.(xlsx|xlsm|xltx|xltm|ods|csv|xml|html?|mht|mhtml|slk|sylk|dif|prn|dbf)$/i,
        '',
      ) || t('sheetEditor.untitled');
    const has = { isEnabled: (s: SheetEditorState) => s.hasWorkbook };
    // The workbook keeps its type: .xlsx, .xlsm, .xltx or .xltm (CORE-FMT-001).
    const saveWorkbook = async (s: SheetEditorState, variant?: string | null) => {
      // The first save of a new workbook where the organization saves in ODF: the type
      // first, ODF selected, with what the format keeps.
      const odf = organizationOdf(platform.policy, 'sheet');
      if (variant === undefined && odf && saveState.untitled) {
        setSaveAsPreferred(odf);
        setSaveAsType(true);
        return;
      }
      const ods = variant === undefined && saveState.ods;
      const bytes = await fileBytes(ods ? 'ods' : 'xlsx');
      const name = ods
        ? withExtension(baseName(), 'ods')
        : saveName(baseName(), variant ?? info?.variant, 'xlsx');
      const saved = await saveState.file.save(
        platform.files,
        bytes,
        name,
        mimeFor(name) || XLSX_MIME,
        { notify: (reason) => setStatus(t(replaceMessage(reason))) },
      );
      if (saved) {
        saveState.saved(ods);
        await showSaved(saved);
      }
    };
    add('file.save', (s) => saveOrAsk(() => saveWorkbook(s)), { shortcut: 'Ctrl+S', ...has });
    if (platform.window.closeDocument) {
      add('file.close', () => leaving.close(), {
        ...(platform.kind === 'desktop' ? { shortcut: 'Ctrl+W' } : {}),
        ...has,
      });
    }
    // Save as: the file type first.
    add('file.saveAs', async () => setSaveAsType(true), { shortcut: 'Ctrl+Shift+S', ...has });
    add(
      'file.editTemplate',
      async () => {
        if (templateFile && (await leaving.ask())) await openFile(templateFile, undefined, true);
      },
      { isEnabled: () => !!templateFile },
    );
    // Theme files (CORE-FMT-001): apply the theme of a .thmx (or another file), save ours.
    add(
      'file.themeFile',
      async (s) => {
        const f = await platform.files.openFile([
          '.thmx',
          ...openExtensions('sheet'),
          '.docx',
          '.pptx',
        ]);
        if (!f) return;
        const r = await s.host.exec<{ ok: boolean }>({
          cmd: 'applyThemeFile',
          file: toBase64(f.bytes),
        });
        if (r.ok) await refreshInfo();
        setStatus(
          r.ok ? t('fileVariants.themeApplied', { name: f.name }) : t('fileVariants.noTheme'),
        );
      },
      has,
    );
    add(
      'file.saveThemeFile',
      async (s) => {
        const r = await s.host.exec<{ ok: boolean; file?: string }>({ cmd: 'saveThemeFile' });
        if (!r.ok || !r.file) {
          setStatus(t('fileVariants.noTheme'));
          return;
        }
        const name = `${baseName()}.thmx`;
        const saved = await platform.files.saveFile(fromBase64(r.file), name, THEME_MIME);
        if (saved) setStatus(t('fileVariants.themeSaved', { name }));
      },
      has,
    );
    add(
      'file.saveCsv',
      async (s) => {
        const bytes = await s.host.save('csv', s.sheet);
        const saved = await platform.files.saveFile(bytes, `${baseName()}.csv`, 'text/csv');
        if (saved) setStatus(t('sheetEditor.saved', { name: saved }));
      },
      has,
    );
    // The workbook as HTML tables, a single-file web page or Flat OPC (CORE-FMT-003).
    for (const f of webFormats('sheet')) {
      // EPUB is a format of documents only.
      if (f.id === 'epub') continue;
      const format = f.id;
      add(
        WEB_FORMAT_COMMANDS[f.id],
        async (s) => {
          const bytes = await s.host.save(format, s.sheet);
          const saved = await platform.files.saveFile(bytes, `${baseName()}.${f.ext}`, f.mime);
          if (saved) setStatus(t('webFormats.saved', { name: saved }));
        },
        has,
      );
    }
    // The current sheet as SYLK, DIF or formatted text (CORE-FMT-004).
    for (const f of TABULAR_FORMATS) {
      add(
        f.command,
        async (s) => {
          const bytes = await s.host.save(f.id, s.sheet);
          const saved = await platform.files.saveFile(bytes, `${baseName()}.${f.ext}`, f.mime);
          if (saved) setStatus(t('tabularFormats.saved', { name: saved }));
        },
        has,
      );
    }
    add(
      'file.exportPdf',
      async (s) => {
        const pdf = await s.host.exportPdf();
        await platform.files.saveFile(pdf, `${baseName()}.pdf`, 'application/pdf');
      },
      has,
    );
    add('file.exportPdfOptions', async () => setPdfOptions(true), has);
    const printNow = async (s: SheetEditorState) => {
      await platform.print.printPdf(await s.host.exportPdf(), baseName());
      notePrinted({
        save: (props) => s.host.exec<DocProperties>({ cmd: 'setDocProperties', props }),
      });
    };
    // The print panel (sheets, selection, titles, gridlines, pages per sheet, preview).
    add(
      'file.print',
      async (s) => {
        if (s.host.printPdf && s.host.printPreview) openFileScreen('print');
        else await printNow(s);
      },
      { shortcut: 'Ctrl+P', ...has },
    );
    add('file.printNow', printNow, has);

    // Edit / clipboard
    add(
      'edit.undo',
      async (s) => {
        if (await s.host.undo()) await refreshInfo();
        if (s.host.collabStepLost?.()) tellLost('undo');
      },
      { shortcut: 'Ctrl+Z' },
    );
    // TCVN3 / VNI cells → Unicode (also done once on open); one undo step.
    add('edit.convertLegacyText', async (s) => {
      const r = await s.host.exec<{ converted: number }>({ cmd: 'convertLegacyText' });
      if (r && r.converted > 0) {
        setLegacyNotice(r.converted);
        await refreshInfo();
      }
    });
    add(
      'edit.redo',
      async (s) => {
        if (await s.host.redo()) await refreshInfo();
        if (s.host.collabStepLost?.()) tellLost('redo');
      },
      { shortcut: 'Ctrl+Y' },
    );
    add('edit.copy', () => copy(false), { shortcut: 'Ctrl+C' });
    add('edit.cut', () => copy(true), { shortcut: 'Ctrl+X' });
    add('edit.paste', paste, { shortcut: 'Ctrl+V' });
    registerHomeCommands(add, {
      t,
      language: () => i18n.language,
      exec: (cmd) => exec(cmd),
      open: (d) => setDialog({ kind: 'home', open: d }),
      selectRanges: gridLink.selectRanges,
      goTo: gridLink.goTo,
      paste: gridLink.paste,
      type: gridLink.type,
      tabColor: (s) => setTabMenu({ sheet: s.sheet, ...anchorOf('cells.formatMenu') }),
      fillDownable: () => (info?.sheets.length ?? 0) > 1,
      filtering: () => !!summary?.autoFilter,
      icon: () => gridLink.place()?.icon ?? null,
      pickList: gridLink.pickList,
    });
    registerGridCommands(add, {
      exec: (cmd) => exec(cmd),
      place: gridLink.place,
      selectRanges: gridLink.selectRanges,
      type: gridLink.type,
      openLink: gridLink.openLink,
      removeLinks: (s) => reg.execute('edit.removeLinks', s),
      pivotLabels,
      drill: (s, state) => drill(s.selection.active, state),
      openField: (pivot, field) => setDialog({ kind: 'pivotField', pivot, field }),
      openValue: (pivot, idx, start) =>
        setDialog({ kind: 'pivotValue', pivot, idx, ...(start ? { start } : {}) }),
      selectSheet: gridLink.selectSheet,
      switchWindow: gridLink.switchWindow,
      hasWindows: () => windowPeers.length > 0,
      pasteName: () => setDialog({ kind: 'pasteName' }),
      hasNames: () => hasNames,
    });
    add(
      'edit.clear',
      async (s) => {
        if (s.smartArt !== null) {
          await exec({ cmd: 'deleteSmartArt', sheet: s.sheet, index: s.smartArt });
          setSmartArt(null);
          return;
        }
        if (s.picks.length) {
          await deleting(() =>
            exec({ cmd: 'deleteObjects', sheet: s.sheet, ...objectsOf(s.picks) }),
          );
          return;
        }
        // Checkbox cells: values first, then the control (SHEET-CELL-001).
        if (await deleteCheckboxes((cmd) => exec(cmd), s.sheet, rng(s))) return;
        await clearSelection();
      },
      { shortcut: 'Delete' },
    );
    add(
      'formulas.arrayEnter',
      async (s) => {
        const cell = await s.host.cell(s.sheet, s.selection.active.row, s.selection.active.col);
        const text = editableInput(cell);
        if (!text.startsWith('=')) return;
        await s.host.exec({ cmd: 'setArrayFormula', sheet: s.sheet, range: rng(s), formula: text });
        await refreshInfo();
      },
      has,
    );
    add(
      'edit.fillDown',
      async (s) => {
        if (!s.picks.length) {
          await exec({ cmd: 'fillDir', sheet: s.sheet, range: rng(s), dir: 'down' });
          return;
        }
        // Ctrl+D on objects: copies of them.
        const r = await exec<SheetObjects>({
          cmd: 'duplicateShapes',
          sheet: s.sheet,
          ...objectsOf(s.picks),
        });
        if (r) selectShapes(idsOf(r));
      },
      {
        shortcut: 'Ctrl+D',
      },
    );
    add('shape.editText', async (s) => setShapeOpen(`${shapeKey}:${s.shape}`), {
      isEnabled: (s) => s.shapeTyping,
    });
    add(
      'edit.fillRight',
      (s) => exec({ cmd: 'fillDir', sheet: s.sheet, range: rng(s), dir: 'right' }),
      {
        shortcut: 'Ctrl+R',
      },
    );
    add('edit.fillSeries', async (s) => {
      const r = rangeOf(s.selection);
      // A date in the first cell (shown as a date in the formula bar) proposes date steps.
      const first = await s.host.cell(s.sheet, r.r0, r.c0);
      setDialog({
        kind: 'series',
        firstIsDate: /^\d{1,4}[/.-]\d{1,2}[/.-]\d{1,4}/.test(first.input),
      });
    });
    add('edit.find', async () => setFinding({ replace: false }), { shortcut: 'Ctrl+F' });
    add('edit.replace', async () => setFinding({ replace: true }), { shortcut: 'Ctrl+H' });
    // The last search again, with the dialog or without it.
    add('edit.findNext', findMemory.next, { shortcut: 'Shift+F4' });
    add('edit.findPrevious', findMemory.previous, { shortcut: 'Ctrl+Shift+F4' });
    add('edit.goto', open({ kind: 'goto' }), { shortcut: 'Ctrl+G' });
    add('view.formulaBar', async () => setBarExpanded((x) => !x), {
      shortcut: 'Ctrl+Shift+U',
    });
    add('view.showFormulaBar', async () => toggleBar(), { isChecked: () => barShown });

    // Font
    const toggle = (key: 'bold' | 'italic' | 'strike') => (s: SheetEditorState) =>
      formatSel({ [key]: !(s.fmt?.[key] ?? false) });
    add('format.bold', toggle('bold'), { shortcut: 'Ctrl+B', isChecked: (s) => !!s.fmt?.bold });
    add('format.italic', toggle('italic'), {
      shortcut: 'Ctrl+I',
      isChecked: (s) => !!s.fmt?.italic,
    });
    add('format.underline', (s) => formatSel({ underline: s.fmt?.underline ? 'none' : 'single' }), {
      shortcut: 'Ctrl+U',
      isChecked: (s) => !!s.fmt?.underline,
    });
    add(
      'format.doubleUnderline',
      (s) => formatSel({ underline: s.fmt?.underline === 'double' ? 'none' : 'double' }),
      { isChecked: (s) => s.fmt?.underline === 'double' },
    );
    add('format.strike', toggle('strike'), {
      shortcut: 'Ctrl+5',
      isChecked: (s) => !!s.fmt?.strike,
    });
    // Through the size list (8 … 72), like the font size box.
    add('format.fontGrow', (s) => formatSel({ fontSize: stepFontSize(s.fmt?.fontSize ?? 11, 1) }));
    add('format.fontShrink', (s) =>
      formatSel({ fontSize: stepFontSize(s.fmt?.fontSize ?? 11, -1) }),
    );
    // The boxes themselves apply; the commands put the focus in them.
    add('format.fontName', async () => focusBox('sheet-font-name'));
    add('format.fontSize', async () => focusBox('sheet-font-size'));
    add('format.fontTab', open({ kind: 'format', tab: 'font' }));
    add('format.alignTab', open({ kind: 'format', tab: 'alignment' }));
    add('format.numberTab', open({ kind: 'format', tab: 'number' }));
    add('format.fontColor', popup('fontColor', 'format.fontColor'));
    add('format.fillColor', popup('fillColor', 'format.fillColor'));
    // Split buttons: the colour / border used last (red text, yellow fill, bottom border
    // until another is picked).
    add('format.fontColorLast', () => applyLast('font'));
    add('format.fillColorLast', () => applyLast('fill'));
    add('format.borders', popup('borders', 'format.borders'));
    add('format.bordersLast', () => applyLast('border'));
    add('format.borderOutline', () => borderSel({ preset: 'outline', style: 'thin' }));
    add('format.borderNone', () => borderSel({ preset: 'none' }));
    // Alignment
    const align = (h: string) => (s: SheetEditorState) =>
      formatSel({ hAlign: s.fmt?.hAlign === h ? '' : h });
    const valign = (v: string) => () => formatSel({ vAlign: v });
    add('format.alignLeft', align('left'), { isChecked: (s) => s.fmt?.hAlign === 'left' });
    add('format.alignCenter', align('center'), { isChecked: (s) => s.fmt?.hAlign === 'center' });
    add('format.alignRight', align('right'), { isChecked: (s) => s.fmt?.hAlign === 'right' });
    add('format.alignTop', valign('top'), { isChecked: (s) => s.fmt?.vAlign === 'top' });
    add('format.alignMiddle', valign('center'), { isChecked: (s) => s.fmt?.vAlign === 'center' });
    add('format.alignBottom', valign(''), { isChecked: (s) => !!s.fmt && !s.fmt.vAlign });
    add('format.orientation', popup('orientation', 'format.orientation'));
    add('format.wrap', (s) => formatSel({ wrap: !s.fmt?.wrap }), {
      isChecked: (s) => !!s.fmt?.wrap,
    });
    // An indent needs a left (or right / distributed) alignment: a General or centred cell
    // becomes left-aligned (§18.8.1 alignment/@indent).
    add('format.indentInc', (s) =>
      formatSel({
        indent: Math.min(250, (s.fmt?.indent ?? 0) + 1),
        ...(['left', 'right', 'distributed'].includes(s.fmt?.hAlign ?? '')
          ? {}
          : { hAlign: 'left' }),
      }),
    );
    add('format.indentDec', (s) => formatSel({ indent: Math.max(0, (s.fmt?.indent ?? 0) - 1) }));
    // Merging several filled cells keeps the upper-left value only: asked first.
    const merge = (center: boolean, across: boolean) => async (s: SheetEditorState) => {
      const range = rng(s);
      const check = await exec<{ loses: boolean }>({
        cmd: 'mergeCheck',
        sheet: s.sheet,
        range,
        across,
      });
      if (check?.loses) {
        setDialog({ kind: 'mergeWarn', center, across });
        return;
      }
      await exec({ cmd: 'merge', sheet: s.sheet, range, center, ...(across ? { across } : {}) });
    };
    add(
      'format.mergeCenter',
      (s) =>
        s.fmt?.merged
          ? exec({ cmd: 'unmerge', sheet: s.sheet, range: rng(s) })
          : merge(true, false)(s),
      { isChecked: (s) => !!s.fmt?.merged },
    );
    add('format.mergeAcross', merge(false, true));
    add('format.mergeCells', merge(false, false));
    add('format.unmerge', (s) => exec({ cmd: 'unmerge', sheet: s.sheet, range: rng(s) }));
    // Number
    const preset = (id: string, fallback: string) => () =>
      formatSel({ numFmt: presets.numberFormats.find((p) => p.id === id)?.code ?? fallback });
    add('format.numberFormat', popup('numFmt', 'format.numberFormat'));
    // The money button applies the accounting format (symbol and dash for zero aligned),
    // the comma style the same without the symbol.
    add(
      'format.currency',
      preset('accounting', '_-* #,##0 [$₫-42A]_-;-* #,##0 [$₫-42A]_-;_-* "-" [$₫-42A]_-;_-@_-'),
    );
    for (const id of Object.keys(ACCOUNTING_CURRENCIES))
      add(`format.accounting${id}`, () => formatSel({ numFmt: accountingCode(id) }));
    add('format.percent', preset('percent', '0%'), { shortcut: 'Ctrl+Shift+%' });
    add('format.comma', () => formatSel({ numFmt: COMMA_STYLE }));
    add('format.date', preset('date', 'dd/mm/yyyy'));
    // Ctrl+Shift+~ ! @ # $ ^ (formatKeyCommand): General, number with two decimals and
    // thousands, time with AM/PM, date with day, month and year, currency, scientific.
    add('format.numGeneral', () => formatSel({ numFmt: 'General' }));
    add('format.numNumber', () => formatSel({ numFmt: '#,##0.00' }));
    add('format.numTime', () => formatSel({ numFmt: 'h:mm AM/PM' }));
    add('format.numDate', () => formatSel({ numFmt: 'd-mmm-yy' }));
    add('format.numCurrency', () =>
      formatSel({ numFmt: decimal === ',' ? '#,##0.00 [$₫-42A]' : '[$$-409]#,##0.00' }),
    );
    add('format.numScientific', () => formatSel({ numFmt: '0.00E+00' }));
    // Increase / Decrease decimal: from the active cell's format (General: the decimals
    // it shows).
    const decimals = (dir: 1 | -1) => async (s: SheetEditorState) => {
      const code = s.fmt?.numFmt ?? 'General';
      const { row, col } = s.selection.active;
      const shown = shownDecimals((await s.host.cell(s.sheet, row, col)).display, decimal);
      await formatSel({ numFmt: stepDecimals(code, shown, dir) });
    };
    add('format.decimalInc', decimals(1));
    add('format.decimalDec', decimals(-1));
    // Styles
    add('format.cellStyles', popup('styles', 'format.cellStyles'));
    add('format.conditional', open({ kind: 'home', open: { kind: 'cfNew' } }));
    add('format.conditionalManage', open({ kind: 'cfManage' }));
    add('format.clearConditional', (s) =>
      exec(oneStep(s.ranges.map((r) => ({ cmd: 'clearCf', sheet: s.sheet, range: toRange(r) })))),
    );
    // On an object Ctrl+1 formats the object.
    const formatCells = open({ kind: 'format' });
    add('format.cells', async (s) => (s.shapes.length ? setShapePane(true) : formatCells()), {
      shortcut: 'Ctrl+1',
    });
    // A second click soon after the first (a double click) keeps the painter on for
    // several targets until Esc or another click on the button.
    add('edit.selectObjects', async () => setPickingObjects(!pickingObjects), {
      isChecked: () => pickingObjects,
      isEnabled: (s) => s.hasWorkbook,
    });
    add('format.painter', async (s) => togglePainter(s.selection), {
      isChecked: () => painter !== null,
    });
    add('format.clear', (s) => {
      const cmds: SheetCommand[] = s.ranges.map((r) => ({
        cmd: 'clearFormats',
        sheet: s.sheet,
        range: toRange(r),
      }));
      return exec(cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds });
    });
    // Clear › All: contents and formats, one undo step.
    add('edit.clearAll', async (s) => {
      const since = (await s.host.exec<{ history: number } | null>({ cmd: 'historyLen' }))?.history;
      await clearSelection();
      const cmds: SheetCommand[] = s.ranges.map((r) => ({
        cmd: 'clearFormats',
        sheet: s.sheet,
        range: toRange(r),
      }));
      await exec(cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds });
      if (notes.length)
        await exec({ cmd: 'deleteNotes', sheet: s.sheet, ranges: s.ranges.map(toRange) });
      if (since !== undefined) await s.host.exec({ cmd: 'mergeHistory', since });
    });
    // Protection (§18.3.1.85, §18.2.29) and encryption ([MS-OFFCRYPTO])
    add('format.lockCell', async (s) => formatSel({ locked: !(s.fmt?.locked ?? true) }), {
      ...has,
      isChecked: (s) => s.fmt?.locked ?? true,
    });
    const canProtect = (s: SheetEditorState) => s.hasWorkbook && !s.shared;
    add(
      'review.protectSheet',
      async (s) =>
        setSecurity(
          s.sheetProtected
            ? { kind: 'unprotect', workbook: false, wrong: false }
            : { kind: 'protect', workbook: false },
        ),
      { isEnabled: canProtect, isChecked: (s) => s.sheetProtected },
    );
    add(
      'review.protectWorkbook',
      async (s) =>
        setSecurity(
          s.structureLocked
            ? { kind: 'unprotect', workbook: true, wrong: false }
            : { kind: 'protect', workbook: true },
        ),
      { isEnabled: canProtect, isChecked: (s) => s.structureLocked },
    );
    add('review.unshareWorkbook', async () => setSecurity({ kind: 'unshare' }), {
      isEnabled: (s) => s.shared,
    });
    add('review.savePassword', async () => setSecurity({ kind: 'savePassword' }), has);
    // The ranges are set while the sheet is not protected.
    add('review.allowEditRanges', async () => setSecurity({ kind: 'editRanges' }), {
      isEnabled: (s) => canProtect(s) && !s.sheetProtected,
    });
    add('review.checkDocument', open({ kind: 'checkDocument' }), has);
    add(
      'review.workbookStats',
      async (s) => {
        const stats = await query<SheetStats>({ cmd: 'workbookStats', sheet: s.sheet });
        if (stats) setDialog({ kind: 'stats', stats });
      },
      has,
    );
    add('review.spellingDialog', async () => setSpellDialog(true), { ...has, shortcut: 'F7' });
    add('review.spelling', async () => toggleSpelling(), {
      ...has,
      isChecked: () => asYouType,
    });
    registerDictationCommands(reg, {
      enabled: (st) => st.hasWorkbook,
      current: () => dictationLink.current(),
    });
    registerReadAloudCommands(reg, {
      enabled: (st) => st.hasWorkbook,
      begin: (st) => readAloudLink.begin(st),
      current: () => readAloudLink.aloud(),
    });
    registerTranslateCommands(reg, {
      enabled: (st) => st.hasWorkbook,
      begin: beginTranslate,
      actions: {
        cellsNewColumn: 'review.translateCells',
        cellsInPlace: 'review.translateCellsInPlace',
      },
    });
    reg.register({
      id: 'review.thesaurus',
      shortcut: 'Shift+F7',
      isEnabled: (st) => st.hasWorkbook,
      run: beginThesaurus,
    });
    registerAiCommands(reg, {
      enabled: (st) => st.hasWorkbook,
      features: SHEET_AI_COMMANDS,
      isOff: () => aiLink.off,
      begin: beginAi,
    });
    // CORE-SEC-001: final mark, write protection, label, protected ranges.
    add(
      'file.protect',
      async () => {
        await runProtect({ cmd: 'security' });
        setProtectUi('panel');
      },
      has,
    );

    // Cells, rows and columns
    const structural = (rows: boolean, remove: boolean) => async (s: SheetEditorState) => {
      const r = rangeOf(s.selection);
      const at = rows ? r.r0 : r.c0;
      const count = rows ? r.r1 - r.r0 + 1 : r.c1 - r.c0 + 1;
      await s.host.structural(s.sheet, rows, at, Math.min(count, 10_000), remove);
      await refreshInfo();
    };
    add('cells.insertRow', structural(true, false));
    add('cells.insertCol', structural(false, false));
    add('cells.deleteRow', structural(true, true));
    add('cells.deleteCol', structural(false, true));
    // Ctrl++ / Ctrl+-: whole rows or columns selected are inserted / deleted at once;
    // other cells ask how to shift their neighbours.
    const cellsCmd = (insert: boolean) => async (s: SheetEditorState) => {
      const r = rangeOf(s.selection);
      const last = { rows: MAX_ROW, cols: MAX_COL };
      if (r.c0 === 0 && r.c1 >= last.cols) return structural(true, !insert)(s);
      if (r.r0 === 0 && r.r1 >= last.rows) return structural(false, !insert)(s);
      setDialog({ kind: 'cells', insert });
    };
    add('cells.insert', cellsCmd(true));
    add('cells.delete', cellsCmd(false));
    // Format › Column width / Row height: the size of the active cell's column / row.
    const sizeDialog = (rows: boolean) => async (s: SheetEditorState) => {
      const { row, col } = s.selection.active;
      const r = await s.host.exec<{ size: number }>({
        cmd: 'sizeOf',
        sheet: s.sheet,
        rows,
        index: rows ? row : col,
      });
      setDialog({ kind: 'size', rows, initial: r.size });
    };
    add('cells.colWidth', sizeDialog(false));
    add('cells.rowHeight', sizeDialog(true));
    const hide = (rows: boolean, hidden: boolean) => (s: SheetEditorState) =>
      onAllRanges((r) => hideLines(s.sheet, r, rows, hidden));
    add('cells.autofitCol', (s) => onAllRanges((r) => fitColumns(s.sheet, r)));
    add('cells.autofitRow', (s) =>
      onAllRanges((r) => ({ cmd: 'autofit', sheet: s.sheet, rows: true, first: r.r0, last: r.r1 })),
    );
    add('cells.hideRows', hide(true, true));
    add('cells.unhideRows', hide(true, false));
    add('cells.hideCols', hide(false, true));
    add('cells.unhideCols', hide(false, false));

    // Sheets
    // A new sheet goes after the active one (+ button), or before it (Shift+F11), as one
    // undo step.
    const newSheet = (after: boolean) => async (s: SheetEditorState) => {
      const since = (await s.host.exec<{ history: number } | null>({ cmd: 'historyLen' }))?.history;
      const i = await s.host.addSheet();
      const to = after ? s.sheet + 1 : s.sheet;
      if (to !== i && since !== undefined) {
        await s.host.exec({ cmd: 'moveSheet', from: i, to });
        await s.host.exec({ cmd: 'mergeHistory', since });
      }
      await refreshInfo();
      setSheet(to);
      setSelection(single({ row: 0, col: 0 }));
    };
    add('sheet.add', newSheet(true));
    add('sheet.insertBefore', newSheet(false));
    // Ctrl+PgUp / Ctrl+PgDn: the previous / next visible sheet.
    const stepSheet = (by: -1 | 1) => async (s: SheetEditorState) => {
      const sheets = info?.sheets ?? [];
      for (let i = s.sheet + by; i >= 0 && i < sheets.length; i += by) {
        if (sheets[i]?.hidden) continue;
        setSheet(i);
        setSelection(enterSheet(i));
        clearShape();
        return;
      }
    };
    add('sheet.previous', stepSheet(-1));
    add('sheet.next', stepSheet(1));
    add('sheet.rename', async (s) => setRenaming(s.sheet));
    add(
      'sheet.delete',
      async (s) => {
        const all = sheetGroup.get();
        if (all.length < 2) {
          await s.host.deleteSheet(s.sheet);
          setSheet(Math.max(0, s.sheet - 1));
        } else {
          const { history } = await s.host.exec<{ history: number }>({ cmd: 'historyLen' });
          // From the last one: the places of the others stay.
          for (const i of [...all].sort((a, b) => b - a)) await s.host.deleteSheet(i);
          await s.host.exec({ cmd: 'mergeHistory', since: history });
          setSheet(Math.max(0, Math.min(...all) - 1));
        }
        await refreshInfo();
      },
      {
        // A sheet with a tab has to stay.
        isEnabled: () =>
          (info?.sheets.length ?? 0) > 1 &&
          grouped.length < (info?.sheets.filter((x) => !x.hidden).length ?? 0),
      },
    );
    // WCAG 2.5.7: reorder sheets without dragging their tabs.
    const moveSheet = (by: -1 | 1) => async (s: SheetEditorState) => {
      const to = s.sheet + by;
      const r = await exec({ cmd: 'moveSheet', from: s.sheet, to });
      if (r !== null) setSheet(to);
    };
    add('sheet.moveLeft', moveSheet(-1), { isEnabled: (s) => s.sheet > 0 });
    add('sheet.moveRight', moveSheet(1), {
      isEnabled: (s) => s.sheet + 1 < (info?.sheets.length ?? 0),
    });

    add('sheet.moveCopy', open({ kind: 'moveCopySheet' }), has);
    add(
      'sheet.hide',
      async (s) => {
        const sheets = info?.sheets ?? [];
        const all = sheetGroup.get().length > 1 ? sheetGroup.get() : [s.sheet];
        const stays = (i: number) => !sheets[i]?.hidden && !all.includes(i);
        const next = sheets.findIndex((_, i) => i > s.sheet && stays(i));
        const r = await exec({
          cmd: 'batch',
          cmds: all.map((i) => ({ cmd: 'setSheetHidden', sheet: i, hidden: true })),
        });
        if (r === null) return;
        const back = sheets.findLastIndex((_, i) => i < s.sheet && stays(i));
        goSheet(next >= 0 ? next : Math.max(0, back));
      },
      {
        isEnabled: () =>
          (info?.sheets.filter((x) => !x.hidden).length ?? 0) > Math.max(1, grouped.length),
      },
    );
    // Sheets selected together (`sheetGroup.ts`).
    const tabs = groupable(info?.sheets ?? []);
    add('sheet.selectAll', async () => sheetGroup.set(tabs), {
      isEnabled: () => tabs.length > 1 && grouped.length < tabs.length,
    });
    if (grouped.length > 1) add('sheet.ungroup', async () => sheetGroup.set([]));
    // The macros of the file, only read (CORE-VBA-002).
    if (info?.macros) add('sheet.viewCode', async () => showMacros());
    add('sheet.unhide', open({ kind: 'unhideSheet' }), {
      isEnabled: () => info?.sheets.some((x) => x.hidden) ?? false,
    });

    // Comments ([MS-XLSX] threaded comments)
    add('review.comments', async () => setCommentsOpen((o) => !o), {
      ...has,
      isChecked: () => commentsOpen,
    });
    add(
      'review.newComment',
      async () => {
        setCommentsOpen(true);
        // The composer is there after the pane has opened.
        setTimeout(
          () =>
            document
              .querySelector<HTMLElement>('[data-testid="comment-threads"] :is(textarea, input)')
              ?.focus(),
          60,
        );
      },
      has,
    );
    add(
      'review.deleteComment',
      async (s) => {
        if (activeThread !== null)
          await commentCmd({ cmd: 'deleteComment', sheet: s.sheet, id: activeThread });
      },
      { isEnabled: () => activeThread !== null },
    );
    const toComment = (forward: boolean) => async (s: SheetEditorState) => {
      const to = await findComment(
        s.host,
        info?.sheets.length ?? 1,
        { sheet: s.sheet, ...s.selection.active },
        forward,
      );
      if (!to) {
        setStatus(t('sheetEditor.comments.empty'));
        return;
      }
      goToRange({ sheet: to.sheet, r0: to.row, c0: to.col, r1: to.row, c1: to.col });
    };
    // Notes (§18.7.3 comment without a thread)
    const noThread = (s: SheetEditorState) => s.hasWorkbook && activeThread === null;
    add('review.newNote', async (s) => notesLink.edit(s.selection.active), {
      isEnabled: noThread,
      shortcut: 'Shift+F2',
    });
    add(
      'review.deleteNote',
      async (s) => {
        await exec({ cmd: 'deleteNotes', sheet: s.sheet, ranges: s.ranges.map(toRange) });
      },
      { isEnabled: () => activeNote !== undefined },
    );
    add(
      'review.showNote',
      async (s) => {
        const { row, col } = s.selection.active;
        const visible = !activeNote?.visible;
        await exec({ cmd: 'showNotes', sheet: s.sheet, at: [row, col], visible });
      },
      { isEnabled: () => activeNote !== undefined, isChecked: () => !!activeNote?.visible },
    );
    add(
      'review.showAllNotes',
      async (s) => {
        await exec({ cmd: 'showNotes', sheet: s.sheet, visible: !allNotesShown });
      },
      { ...has, isChecked: () => allNotesShown },
    );
    const toNote = (forward: boolean) => async (s: SheetEditorState) => {
      const at = { sheet: s.sheet, ...s.selection.active };
      const to = await findNote(s.host, info?.sheets.length ?? 1, at, forward);
      if (!to) {
        setStatus(t('sheetNotes.none'));
        return;
      }
      goToRange({ sheet: to.sheet, r0: to.row, c0: to.col, r1: to.row, c1: to.col });
    };
    add('review.prevNote', toNote(false), has);
    add('review.nextNote', toNote(true), has);
    add('review.prevComment', toComment(false), { isEnabled: () => hasThreads });
    add('review.nextComment', toComment(true), { isEnabled: () => hasThreads });
    add('review.versions', async () => setVersionsOpen((o) => !o), {
      ...has,
      isChecked: () => versionsOpen,
    });
    add('script.editor', async () => setScriptOpen((o) => !o), {
      ...has,
      isChecked: () => scriptOpen,
    });
    // Macro VBA → BlueScript draft (CORE-SCRIPT-003): VBA is only read, never run.
    add(
      'script.convertVba',
      async () => {
        setScriptOpen(true);
        setVbaRequest((n) => n + 1);
      },
      has,
    );
    // Macro source of the open file, read-only (CORE-VBA-002); VBA is never run.
    // The macros are at hand while the window is hidden, too.
    add('script.viewMacros', async () => showMacros(), {
      isEnabled: (s) => s.hasWorkbook || windowHidden,
    });
    // Macro recorder (CORE-SCRIPT-002): Stop opens the recorded script in the pane.
    add(
      'script.record',
      async () => {
        if (!recorder.recording) {
          await recorder.start();
          return;
        }
        await recorder.stop();
        setScriptOpen(true);
      },
      { ...has, isChecked: () => recorder.recording },
    );

    // Insert
    add('insert.chart', popup('chart', 'insert.chart'), has);
    add('insert.sparklinesColumn', open({ kind: 'sparklineInsert', type: 'column' }), has);
    add('insert.sparklinesWinLoss', open({ kind: 'sparklineInsert', type: 'stacked' }), has);
    // The chart types of the family buttons, over the selection's data.
    for (const kind of [...Object.values(CHART_FAMILIES).flat(), 'regionMap'])
      add(
        kind === 'regionMap' ? 'insert.chartMap' : `insert.chartKind.${kind}`,
        async (s) => {
          const res = await exec<{ index: number }>({
            cmd: 'insertChart',
            sheet: s.sheet,
            range: rng(s),
            kind,
            texts: layoutTexts(t),
          });
          if (res) selectChart(res.index);
        },
        has,
      );
    // Alt+F1: a clustered column chart of the selection's data on this sheet, selected.
    add(
      'insert.chartDefault',
      async (s) => {
        const res = await exec<{ index: number }>({
          cmd: 'insertChart',
          sheet: s.sheet,
          range: toRange(rangeOf(s.selection)),
          kind: 'column',
          texts: layoutTexts(t),
        });
        if (res) selectChart(res.index);
      },
      { shortcut: 'Alt+F1', ...has },
    );
    // F11: the same chart on a new sheet of its own before this one, as one undo step.
    add(
      'insert.chartSheet',
      async (s) => {
        const since = (await s.host.exec<{ history: number } | null>({ cmd: 'historyLen' }))
          ?.history;
        const made = await exec<{ index: number }>({
          cmd: 'insertChart',
          sheet: s.sheet,
          range: toRange(rangeOf(s.selection)),
          kind: 'column',
          texts: layoutTexts(t),
        });
        if (!made) return;
        const names = new Set(info?.sheets.map((x) => x.name.toLowerCase()));
        const base = t('sheetChart.chartSheetPrefix');
        let n = 1;
        while (names.has(`${base}${n}`.toLowerCase())) n += 1;
        const moved = await exec<{ sheet: number; index: number }>({
          cmd: 'moveChartTo',
          sheet: s.sheet,
          index: made.index,
          newSheet: `${base}${n}`,
        });
        if (since !== undefined) await s.host.exec({ cmd: 'mergeHistory', since });
        await refreshInfo();
        if (moved) goSheet(moved.sheet);
      },
      { shortcut: 'F11', ...has },
    );
    add('insert.chartRecommended', async () => setRecommendOpen(true), has);
    // Quick Analysis of a multi-cell selection (CORE-DESIGN-001).
    add('format.quickAnalysis', async () => setQuickOpen((o) => !o), {
      isEnabled: (s) => {
        const sel = rangeOf(s.selection);
        return s.hasWorkbook && (sel.r0 !== sel.r1 || sel.c0 !== sel.c1);
      },
    });
    // SmartArt (CORE-SMART-005): the BlueSlide layout library over cells from the active one.
    add(
      'insert.smartart',
      async () =>
        setSmartArtDialog({
          mode: 'insert',
          index: null,
          initial: {
            layout: 'process',
            items: [1, 2, 3].map((n) => ({
              text: t('slideEditor.smartart.sampleItem', { n }),
              level: 0,
            })),
            colors: 'colorful',
            style: 'fill',
          },
        }),
      has,
    );
    add(
      'smartart.edit',
      async (s) => {
        if (s.smartArt !== null) await openSmartArt(s.sheet, s.smartArt);
      },
      { isEnabled: (s) => s.smartArt !== null },
    );
    // SmartArt Design tab (CORE-SMART-004), convert to shapes included.
    registerSmartArtTools(
      {
        register: (c) =>
          add(c.id, async (st) => c.run(st), { isEnabled: c.isEnabled, isChecked: c.isChecked }),
      },
      () => smartApi,
      (s: SheetEditorState) => s.smartArt !== null,
    );
    add(
      'smartart.delete',
      async (s) => {
        if (s.smartArt === null) return;
        await exec({ cmd: 'deleteSmartArt', sheet: s.sheet, index: s.smartArt });
        setSmartArt(null);
      },
      { isEnabled: (s) => s.smartArt !== null },
    );
    add('insert.symbol', async () => setSymbolsOpen(true), has);
    // Hand drawing (Draw tab, Review › Hide Ink).
    for (const id of SHEET_DRAW_COMMANDS) add(id, () => drawHub.run(id), has);
    add(
      'insert.equation',
      async (s) => {
        // An empty one with the caret in it.
        const { row, col } = s.selection.active;
        const r = await exec<{ index: number }>({
          cmd: 'insertEquation',
          sheet: s.sheet,
          cell: [row, col],
          text: '',
          blank: true,
          name: t('sheetEditor.shapeTools.textBox'),
        });
        if (!r) return;
        selectShapes([r.index]);
        await enterEquation(r.index);
      },
      has,
    );
    add('equation.dialog', openEquationBox, has);
    registerEquationCommands(reg, equationLink.run, {
      latex: setMathLatex,
      inText: equationLink.inText,
      after: equationLink.after,
    });
    add(
      'equation.edit',
      async (s) => {
        if (s.shape !== null) await enterEquation(s.shape);
      },
      { isEnabled: (s) => s.shapeEquation },
    );
    // A window or screen picked in the system's own picker, whole or a part of it.
    const capture = platform.shell.captureScreen?.bind(platform.shell);
    if (capture) {
      add(
        'insert.screenshot',
        async (s) => {
          const png = await capture();
          if (png) putPicture(png, s.selection.active);
        },
        has,
      );
      add('insert.screenClipping', async () => setScreenClip(await capture()), has);
    }
    add('insert.icon', async () => setIconsOpen(true), has);
    add('insert.pivot', open({ kind: 'pivot' }), has);
    add('insert.pivotRecommended', open({ kind: 'recommendedPivots' }), has);
    add(
      'insert.link',
      async (s) => {
        if (s.shapes.length) return reg.execute('shape.link', s);
        const { row, col } = s.selection.active;
        const [link, cell] = await Promise.all([
          s.host.exec<CellLink | null>({ cmd: 'hyperlink', sheet: s.sheet, row, col }),
          s.host.cell(s.sheet, row, col),
        ]);
        const input = cell.input;
        const locked =
          input.startsWith('=') ||
          (input !== '' && Number.isFinite(Number(input.replace(',', '.').replace(/%$/, ''))));
        // The dialog shows the text, without the apostrophe that marks it as one.
        setDialog({ kind: 'link', row, col, link, text: input.replace(/^'/, ''), locked });
      },
      // A chart takes no link.
      {
        shortcut: 'Ctrl+K',
        isEnabled: (s) => s.hasWorkbook && (s.chart === null || s.shapes.length > 0),
      },
    );
    registerObjectCommands(add, {
      exec: (cmd) => exec(cmd),
      open: (d) => setDialog(d),
      follow: gridLink.followLink,
    });
    add('insert.table', (s) => askTable(rangeOf(s.selection)), { shortcut: 'Ctrl+T', ...has });
    registerSparklineCommands(add, {
      range: rng,
      exec: (cmd) => exec(cmd),
      openInsert: () => setDialog({ kind: 'sparklineInsert' }),
      openOptions: () => setDialog({ kind: 'sparklineOptions' }),
      openEditData: (mode) =>
        setDialog(
          mode === 'single' ? { kind: 'sparklineData', single: true } : { kind: 'sparklineData' },
        ),
    });
    registerTableCommands(add, {
      exec: (cmd) => exec(cmd),
      totalLabel: () => t('tableDesign.totalLabel'),
      openRename: () => setDialog({ kind: 'tableRename' }),
      openResize: () => setDialog({ kind: 'tableResize' }),
      openAltText: () => setDialog({ kind: 'tableAlt' }),
      openTotals: () => setDialog({ kind: 'tableTotals' }),
      openDedupe: (r) => {
        setSelection({
          anchor: { row: r.r0, col: r.c0 },
          focus: { row: r.r1, col: r.c1 },
          active: { row: r.r0, col: r.c0 },
        });
        setDialog({ kind: 'dedupe' });
      },
      openSlicers: (table) => setDialog({ kind: 'tableSlicers', table }),
      confirm: (what, run) => setDialog({ kind: 'tableWarn', what, run }),
    });
    // In a pivot table: slicers over its fields; otherwise for the table column of the cell.
    add(
      'insert.slicer',
      async (s) => {
        if (activePivot) {
          setDialog({ kind: 'frameInsert', pivot: activePivot, frames: 'slicer' });
          return;
        }
        if (s.table?.headerRow) {
          setDialog({ kind: 'tableSlicers', table: s.table });
          return;
        }
        await exec({
          cmd: 'insertSlicer',
          sheet: s.sheet,
          row: s.selection.active.row,
          col: s.selection.active.col,
        });
      },
      has,
    );
    add(
      'insert.timeline',
      async () => {
        if (activePivot) setDialog({ kind: 'frameInsert', pivot: activePivot, frames: 'timeline' });
      },
      { isEnabled: (s) => s.pivot !== null && !!activePivot },
    );
    // Expand Field / Collapse Field: every item of the active field that has others below it.
    const outerField = (): number | null => {
      const f = activeField?.field;
      if (!activePivot || f === undefined) return null;
      const outer = [...activePivot.rows.slice(0, -1), ...activePivot.cols.slice(0, -1)];
      return outer.includes(f) ? f : null;
    };
    const onAxis = () =>
      !!activePivot &&
      activeField?.field !== undefined &&
      axisFields(activePivot).includes(activeField.field);
    // The innermost field has nothing below it yet: Expand asks for the field to add there.
    const innermost = () => !!activePivot && onAxis() && detailFields(activePivot).length > 0;
    for (const state of ['expand', 'collapse'] as const) {
      add(
        `pivot.${state}Field`,
        async (s) => {
          const f =
            outerField() ??
            (state === 'collapse' ? fieldAround(activePivot, activeField?.field) : null);
          if (f !== null) await drill(s.selection.active, state, f);
          else if (state === 'expand' && activePivot && innermost())
            setDialog({
              kind: 'pivotDetail',
              pivot: activePivot,
              axis: activePivot.rows.includes(activeField!.field!) ? 'rows' : 'cols',
            });
        },
        {
          isEnabled: (s) =>
            s.pivot !== null &&
            (outerField() !== null || (state === 'collapse' ? onAxis() : innermost())),
        },
      );
    }
    add('pivot.showDetails', (s) => drillDown(s.selection.active.row, s.selection.active.col), {
      isEnabled: (s) => {
        const a = activePivot?.dataArea;
        const at = s.selection.active;
        return (
          s.pivot !== null &&
          !!a &&
          !activePivot?.model &&
          at.row >= a.r0 &&
          at.row <= a.r1 &&
          at.col >= a.c0 &&
          at.col <= a.c1
        );
      },
    });
    add(
      'slicer.settings',
      async () => {
        if (frameSel)
          setDialog({ kind: 'frameOptions', frames: frameSel.kind, index: frameSel.index });
      },
      { isEnabled: () => frameSel !== null },
    );
    add(
      'slicer.delete',
      async () => {
        if (frameSel) await deleteFrame(frameSel.kind, frameSel.index);
      },
      { isEnabled: () => frameSel !== null },
    );
    // Arrange: the selected slicer, timeline, chart, SmartArt, picture or shape.
    const selectedDrawing = (s: SheetEditorState) =>
      frameSel ??
      (s.smartArt !== null
        ? { kind: 'smartArt' as const, index: s.smartArt }
        : drawingOf(s.picks.at(-1) ?? null));
    for (const [id, to] of Object.entries(ORDER_COMMANDS))
      add(
        id,
        async (s) => {
          const d = selectedDrawing(s);
          if (d)
            await exec({ cmd: 'drawingOrder', sheet: s.sheet, kind: d.kind, index: d.index, to });
        },
        { isEnabled: (s) => selectedDrawing(s) !== null },
      );
    for (const part of ['grid', 'shape'] as const)
      add(
        part === 'grid' ? 'arrange.snapGrid' : 'arrange.snapShape',
        async () => setSnap((v) => ({ ...v, [part]: !v[part] })),
        { isEnabled: has.isEnabled, isChecked: () => snap[part] },
      );
    // Several objects: aligned, grouped, turned.
    const objects = (
      id: string,
      least: number,
      make: (s: SheetEditorState) => SheetCommand,
      extra?: (s: SheetEditorState) => boolean,
    ) =>
      add(
        id,
        async (s) => {
          const r = await exec<Partial<SheetObjects>>(make(s));
          if (r?.indexes) selectShapes(idsOf({ ...r, indexes: r.indexes }));
        },
        { isEnabled: (s) => s.picks.length >= least && (extra?.(s) ?? true) },
      );
    for (const [id, to] of Object.entries(ALIGN_COMMANDS))
      objects(id, to.startsWith('distribute') ? 3 : 2, (s) => ({
        cmd: 'alignShapes',
        sheet: s.sheet,
        ...objectsOf(s.picks),
        to,
      }));
    for (const [id, turn] of Object.entries(TURN_COMMANDS))
      objects(
        id,
        1,
        (s) => ({ cmd: 'turnShapes', sheet: s.sheet, indexes: s.shapes, ...turn }),
        // Neither a chart nor a group with one turns.
        (s) => s.objectsTurn,
      );
    objects('arrange.group', 2, (s) => ({
      cmd: 'groupShapes',
      sheet: s.sheet,
      ...objectsOf(s.picks),
    }));
    objects(
      'arrange.ungroup',
      1,
      (s) => ({ cmd: 'ungroupShapes', sheet: s.sheet, indexes: s.shapes }),
      (s) => s.shapeGroup,
    );
    registerShapeFormat<SheetEditorState>(reg, {
      run: (s, command) =>
        exec({ cmd: 'formatShapes', sheet: s.sheet, indexes: s.shapes, command }),
      hub: shapePictures,
      arm: setShapeArmed,
      putWordArt: (style) => wordArtHub.put(style),
      togglePane: () => setShapePane((v) => !v),
      paneOpen: shapePane,
      altText: () => setShapeAlt(true),
    });
    add(
      'insert.pictureOverCells',
      async (s) => {
        const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.svg']);
        if (!f) return;
        const { row, col } = s.selection.active;
        const r = await exec<{ index: number }>({
          cmd: 'putDrawing',
          sheet: s.sheet,
          rect: [0, 0, 0, 0],
          cell: [row, col],
          image: toBase64(f.bytes),
          name: t('sheetEditor.shapeTools.picture'),
        });
        if (r) selectShapes([r.index]);
      },
      has,
    );
    add('arrange.selectionPane', async () => setObjectsOpen((v) => !v), {
      shortcut: 'Alt+F10',
      isEnabled: (s) => s.hasWorkbook,
    });
    // Checkboxes and pictures in cells (SHEET-CELL-001).
    registerCellMediaCommands<SheetEditorState>(
      add,
      (s) => ({
        host: s.host,
        hasWorkbook: s.hasWorkbook,
        sheet: s.sheet,
        active: s.selection.active,
        range: rng(s),
      }),
      {
        exec: (cmd) => exec(cmd),
        pickFile: (accept) => platform.files.openFile(accept),
        openAltText: (d) => setAltDialog(d),
        openBackground: (d) => setBgTarget(d),
        fail,
      },
    );
    // Form controls ([MS-XLSX] control properties, legacy VML client data).
    for (const kind of INSERTABLE) {
      add(
        `insert.formControl.${kind}`,
        async (s) => {
          const label = t(`sheetEditor.formControl.kinds.${kind}`);
          const n = formList.filter((c) => c.kind === kind).length + 1;
          const r = await exec<{ index: number }>({
            cmd: 'insertFormControl',
            sheet: s.sheet,
            kind,
            row: s.selection.active.row,
            col: s.selection.active.col,
            text: label,
            name: `${label} ${n}`,
          });
          if (r) setFormSel(r.index);
        },
        has,
      );
    }
    const selectedControl = () => formList.find((c) => c.index === formSel) ?? null;
    const editable = () => {
      const c = selectedControl();
      return !!c && c.kind !== 'activeX';
    };
    add(
      'formControl.format',
      async () => {
        const c = selectedControl();
        if (c && c.kind !== 'activeX') setFormDialog(c);
      },
      { isEnabled: editable },
    );
    add(
      'formControl.delete',
      async (s) => {
        const c = selectedControl();
        if (!c || c.kind === 'activeX') return;
        setFormSel(null);
        await exec({ cmd: 'deleteFormControl', sheet: s.sheet, index: c.index });
      },
      { isEnabled: editable },
    );
    add(
      'pivot.refresh',
      async (s) => {
        if (s.pivot === null) return;
        const done = await exec({
          cmd: 'pivotRefresh',
          sheet: s.sheet,
          index: s.pivot,
          labels: pivotLabels,
        });
        if (done) setStatus(t('sheetEditor.pivot.refreshed'));
      },
      { isEnabled: (s) => s.pivot !== null },
    );
    add('pivot.fieldList', async () => setPivotPanel((v) => !v), {
      isEnabled: (s) => s.pivot !== null,
      isChecked: (s) => s.pivot !== null && pivotPanel,
    });
    const inPivot = { isEnabled: (s: SheetEditorState) => s.pivot !== null && !!activePivot };
    // The report as the engine has it now: what is on screen may be from before a change that
    // is still being worked out (a field just ticked in the field list).
    const pivotNow = async (s: SheetEditorState) =>
      s.pivot === null
        ? null
        : ((await query<PivotInfo[]>({ cmd: 'pivots', sheet: s.sheet }))?.find(
            (p) => p.index === s.pivot,
          ) ?? null);
    const withPivot = (f: (p: PivotInfo) => DialogState) => async (s: SheetEditorState) => {
      const pivot = await pivotNow(s);
      if (pivot) setDialog(f(pivot));
    };
    add(
      'pivot.options',
      withPivot((pivot) => ({ kind: 'pivotOptions', pivot })),
      inPivot,
    );
    add(
      'pivot.fieldSettings',
      async (s) => {
        const pivot = await pivotNow(s);
        if (!pivot) return;
        const { row, col } = s.selection.active;
        const at = await query<PivotActiveField>({
          cmd: 'pivotActiveField',
          sheet: s.sheet,
          row,
          col,
        });
        // The active field, else the first row / column field, else the first value field.
        const field = at?.field ?? pivot.rows[0] ?? pivot.cols[0];
        if (at?.value !== undefined) setDialog({ kind: 'pivotValue', pivot, idx: at.value });
        else if (field !== undefined) setDialog({ kind: 'pivotField', pivot, field });
        else if (pivot.values.length > 0) setDialog({ kind: 'pivotValue', pivot, idx: 0 });
      },
      {
        isEnabled: (s) =>
          s.pivot !== null &&
          !!activePivot &&
          activePivot.rows.length + activePivot.cols.length + activePivot.values.length > 0,
      },
    );
    add(
      'pivot.calculatedField',
      withPivot((pivot) => ({ kind: 'pivotCalc', pivot })),
      inPivot,
    );
    add(
      'pivot.move',
      withPivot((pivot) => ({ kind: 'pivotMove', pivot })),
      inPivot,
    );
    add(
      'pivot.changeSource',
      withPivot((pivot) => ({ kind: 'pivotSource', pivot })),
      inPivot,
    );
    for (const layout of ['compact', 'outline', 'tabular'] as const) {
      const id = `pivot.layout${layout.charAt(0).toUpperCase()}${layout.slice(1)}`;
      add(
        id,
        async (s) => {
          const pivot = await pivotNow(s);
          if (!pivot) return;
          await exec({
            cmd: 'pivotUpdate',
            sheet: s.sheet,
            index: pivot.index,
            labels: pivotLabels,
            ...areasOf(pivot),
            layout,
          });
        },
        { ...inPivot, isChecked: () => activePivot?.layout === layout },
      );
    }
    // PivotTable Design.
    const setPivot = (patch: (p: PivotInfo) => PivotSettings) => async (s: SheetEditorState) => {
      const pivot = await pivotNow(s);
      if (!pivot) return;
      await exec({
        cmd: 'pivotUpdate',
        sheet: s.sheet,
        index: pivot.index,
        labels: pivotLabels,
        ...areasOf(pivot),
        ...patch(pivot),
      });
    };
    registerPivotCommands<SheetEditorState>(add, {
      active: activePivot,
      now: pivotNow,
      exec,
      labels: pivotLabels,
      select: (r) =>
        setSelection({
          anchor: { row: r.r0, col: r.c0 },
          active: { row: r.r0, col: r.c0 },
          focus: { row: r.r1, col: r.c1 },
        }),
      openPages: (pivot) => setDialog({ kind: 'pivotPages', pivot }),
    });
    add(
      'pivot.groupField',
      withPivot((pivot) => ({ kind: 'pivotField', pivot, field: activeField!.field! })),
      {
        isEnabled: () =>
          !!activePivot &&
          activeField?.field !== undefined &&
          axisFields(activePivot).includes(activeField.field) &&
          canGroupField(activePivot, activeField.field),
      },
    );
    const styleOf = (p: PivotInfo): PivotStyle =>
      p.style ?? {
        name: 'PivotStyleLight16',
        rowHeaders: true,
        colHeaders: true,
        rowStripes: false,
        colStripes: false,
        lastColumn: true,
      };
    for (const k of PIVOT_STYLE_OPTIONS)
      add(
        `pivot.style.${k}`,
        setPivot((p) => ({ style: { ...styleOf(p), [k]: !styleOf(p)[k] } })),
        { ...inPivot, isChecked: () => !!activePivot && styleOf(activePivot)[k] },
      );
    for (const name of presets.pivotStyles)
      add(
        `pivot.styleName.${name}`,
        setPivot((p) => ({ style: { ...styleOf(p), name } })),
        { ...inPivot, isChecked: () => activePivot?.style?.name === name },
      );
    add(
      'pivot.valuesOnRows',
      async (s) => {
        const pivot = await pivotNow(s);
        if (!pivot) return;
        await exec({
          cmd: 'pivotUpdate',
          sheet: s.sheet,
          index: pivot.index,
          labels: pivotLabels,
          ...areasOf(pivot),
          dataOnRows: !pivot.dataOnRows,
        });
      },
      {
        isEnabled: (s) => s.pivot !== null && (activePivot?.values.length ?? 0) > 1,
        isChecked: () => !!activePivot?.dataOnRows,
      },
    );
    add(
      'pivot.chart',
      async (s) => {
        // Outside a report: a new one is made first.
        if (s.pivot === null) {
          setDialog({ kind: 'pivot', chart: true });
          return;
        }
        const done = await exec<{ index: number }>({
          cmd: 'pivotChart',
          sheet: s.sheet,
          index: s.pivot,
        });
        if (done) {
          selectChart(done.index);
          setStatus(t('sheetEditor.pivot.chartInserted'));
        }
      },
      has,
    );
    add(
      'pivot.calculatedItem',
      withPivot((pivot) => ({ kind: 'pivotCalcItem', pivot })),
      {
        isEnabled: (s) =>
          s.pivot !== null &&
          !!activePivot &&
          activePivot.rows.length + activePivot.cols.length > 0,
      },
    );
    // Manual groups: the item labels in the selection.
    const groupSelection = (ungroup: boolean) => async (s: SheetEditorState) => {
      const pivot = await pivotNow(s);
      if (!pivot) return;
      const r = rangeOf(s.selection);
      const texts: string[] = [];
      for (let row = r.r0; row <= Math.min(r.r1, r.r0 + 500); row++) {
        for (let col = r.c0; col <= Math.min(r.c1, r.c0 + 50); col++) {
          texts.push((await s.host.cell(s.sheet, row, col)).display);
        }
      }
      const sel = pivotSelectionItems(pivot, texts);
      if (!sel) {
        setStatus(t('sheetEditor.pivot.selectItems'));
        return;
      }
      await exec({
        cmd: 'pivotGroupItems',
        sheet: s.sheet,
        index: pivot.index,
        field: sel.field,
        items: sel.items,
        ungroup,
        labels: pivotLabels,
      });
    };
    add('pivot.groupSelection', groupSelection(false), inPivot);
    add('pivot.ungroupSelection', groupSelection(true), inPivot);
    add(
      'pivot.delete',
      async (s) => {
        if (s.pivot === null) return;
        const done = await exec({ cmd: 'pivotDelete', sheet: s.sheet, index: s.pivot });
        if (done) setStatus(t('sheetEditor.pivot.deleted'));
      },
      { isEnabled: (s) => s.pivot !== null },
    );
    add(
      'pivot.refreshAll',
      async () => {
        const done = await exec<{ count: number }>({ cmd: 'pivotRefreshAll', labels: pivotLabels });
        if (done) setStatus(t('sheetEditor.pivot.refreshedAll', { n: done.count }));
      },
      { isEnabled: () => !!info?.sheets.some((x) => x.pivots > 0) },
    );
    add('chart.edit', async (s) => setDialog({ kind: 'chart', index: s.chart }), {
      isEnabled: () => (summary?.charts ?? 0) > 0,
    });
    const onChart = { isEnabled: (s: SheetEditorState) => s.chart !== null };
    add(
      'chart.switchRowColumn',
      async (s) => {
        if (s.chart !== null)
          await exec({ cmd: 'switchRowColumn', sheet: s.sheet, index: s.chart });
      },
      onChart,
    );
    add(
      'chart.selectData',
      async (s) => {
        if (s.chart !== null) setDialog({ kind: 'chartData', index: s.chart });
      },
      onChart,
    );
    add(
      'chart.move',
      async (s) => {
        if (s.chart !== null) setDialog({ kind: 'chartMove', index: s.chart });
      },
      onChart,
    );
    // Add chart element choices and the Format chart pane (CORE-CHART-005).
    registerChartElementCommands<SheetEditorState>(
      (c) =>
        add(c.id, async (s) => c.run(s), {
          isEnabled: (s) => s.chart !== null && c.isEnabled(s),
          ...(c.isChecked ? { isChecked: c.isChecked } : {}),
        }),
      {
        t,
        info: (s) => (s.chart !== null ? s.chartElements : null),
        apply: (patch, s) => {
          if (s.chart !== null)
            void exec({ cmd: 'chartDesign', sheet: s.sheet, index: s.chart, elements: patch });
        },
        openPane: () => setChartFormatOpen((v) => !v),
      },
    );
    add('chart.altText', async () => setShapeAlt(true), { isEnabled: (s) => s.chart !== null });
    add(
      'chart.delete',
      async (s) => {
        const index = s.chart;
        if (index !== null)
          await deleting(() => exec({ cmd: 'deleteChart', sheet: s.sheet, index }));
      },
      { isEnabled: (s) => s.chart !== null },
    );

    // Data
    // A→Z / Z→A: a single cell sorts its block of data, a range itself; the first row is
    // kept in place when it looks like labels. One column of a wider block asks first
    // whether to expand the selection (the default) or sort that column alone.
    const quickSort = (descending: boolean) => async (s: SheetEditorState) => {
      const r = rangeOf(s.selection);
      const g = await query<SortRegion>({ cmd: 'sortRegion', sheet: s.sheet, range: toRange(r) });
      if (!g) return;
      const col = s.selection.active.col;
      if (r.c0 === r.c1 && r.r0 !== r.r1 && (g.around.c0 < r.c0 || g.around.c1 > r.c1)) {
        setDialog({ kind: 'sortWarning', descending, col, range: toRange(r) });
        return;
      }
      await exec({
        cmd: 'sort',
        sheet: s.sheet,
        range: g.range,
        keys: [{ col, descending }],
        hasHeader: g.hasHeader,
      });
    };
    add('data.sortAsc', quickSort(false));
    add('data.sortDesc', quickSort(true));
    add('data.sort', open({ kind: 'sort' }));
    add('data.filter', (s) => exec({ cmd: 'toggleFilter', sheet: s.sheet, range: rng(s) }), {
      shortcut: 'Ctrl+Shift+L',
      isChecked: () => !!summary?.autoFilter,
    });
    add('data.advancedFilter', open({ kind: 'advancedFilter' }));
    add(
      'data.reapply',
      async (s) => {
        const { row, col } = s.selection.active;
        const r = await exec<{ applied: boolean; hidden: number }>({
          cmd: 'reapplyFilter',
          sheet: s.sheet,
          row,
          col,
        });
        if (r)
          setStatus(
            r.applied
              ? t('sheetRibbon.reapplied', { count: r.hidden })
              : t('sheetRibbon.nothingToReapply'),
          );
      },
      { shortcut: 'Ctrl+Alt+L', isEnabled: () => !!summary?.filtered },
    );
    add(
      'data.forecastSheet',
      async (s) => {
        const range = rng(s);
        try {
          const found = await s.host.exec<ForecastInfo>({
            cmd: 'forecastInfo',
            sheet: s.sheet,
            range,
          });
          setDialog({ kind: 'forecast', range, info: found });
        } catch {
          setDialog({
            kind: 'message',
            title: t('sheetForecast.title'),
            message: t('sheetForecast.noData'),
          });
        }
      },
      has,
    );
    add('data.showAllData', (s) => exec({ cmd: 'showAllData', sheet: s.sheet }), {
      isEnabled: () => !!summary?.filtered,
    });
    add('data.validation', open({ kind: 'dv' }));
    add(
      'data.flashFill',
      async (s) => {
        const { row, col } = s.selection.active;
        const r = await exec<FlashFillResult>({ cmd: 'flashFill', sheet: s.sheet, row, col });
        if (!r) return;
        setStatus(
          r.found && r.filled > 0
            ? t('sheetEditor.flashFill.done', { count: r.filled })
            : t('sheetEditor.flashFill.none'),
        );
      },
      { shortcut: 'Ctrl+E' },
    );
    add('data.goalSeek', open({ kind: 'goalSeek' }));
    add('data.scenarios', open({ kind: 'scenarios' }));
    add('data.dataTable', open({ kind: 'dataTable' }));
    add('data.solver', open({ kind: 'solver' }));
    add('data.analysis', open({ kind: 'analysis' }));
    add('data.textToColumns', open({ kind: 'textToColumns' }));
    add('data.removeDuplicates', open({ kind: 'dedupe' }));
    add('data.consolidate', open({ kind: 'consolidate' }));
    add('data.subtotal', open({ kind: 'subtotal' }));
    add('data.fromCsv', () => queryFrom('csv'));
    add('data.fromJson', () => queryFrom('json'));
    add('data.fromXml', () => queryFrom('xml'));
    add('data.fromWorkbook', () => queryFrom('workbook'));
    add('data.fromFolder', () => queryFrom('folder'));
    add('data.fromWeb', () => queryFrom('web'));
    // The table at the active cell, or a new one around it.
    add(
      'data.fromTable',
      async (s) => {
        if (s.table) await queryTable(s.table.name);
        else await askTable(rangeOf(s.selection), { query: true });
      },
      has,
    );
    add('data.recentSources', open({ kind: 'recentSources' }), has);
    add('data.connections', open({ kind: 'connections' }), has);
    add('data.queries', async () => toggleQueries(), {
      isChecked: () => queriesOpen,
    });
    add(
      'data.properties',
      async (s) => {
        if (s.table?.query) await queryProperties(s.table.query);
      },
      { isEnabled: (s) => !!s.table?.query },
    );
    add(
      'tableDesign.unlink',
      async (s) => {
        const query = s.table?.query;
        if (query) setDialog({ kind: 'tableWarn', what: 'unlink', run: () => queryUnlink(query) });
      },
      { isEnabled: (s) => !!s.table?.query },
    );
    add(
      'data.refresh',
      async (s) => {
        if (s.table?.query) await queryRefresh([s.table.query]);
      },
      { isEnabled: (s) => !!s.table?.query },
    );
    add('data.outlineSettings', open({ kind: 'outlineSettings' }), has);
    add('data.refreshAll', () => queryRefresh(), { shortcut: 'Ctrl+Alt+F5' });
    add('data.refreshStatus', async () => queryStatus(), { isEnabled: () => queryRefreshed });
    add('data.cancelRefresh', async () => queryStop(), { isEnabled: () => queryRunning });
    add('data.editLinks', open({ kind: 'editLinks' }), { isEnabled: () => hasLinks });
    add('data.modelTables', () => openModel('tables'));
    add('data.modelRelationships', () => openModel('relationships'));
    add('data.modelMeasures', () => openModel('measures'));
    add('data.modelPivot', () => modelPivot());
    const outlineGroup = (rows: boolean, ungroup: boolean) => (s: SheetEditorState) => {
      const r = rangeOf(s.selection);
      return exec({
        cmd: 'outlineGroup',
        sheet: s.sheet,
        rows,
        first: rows ? r.r0 : r.c0,
        last: rows ? r.r1 : r.c1,
        ungroup,
      });
    };
    add('data.groupRows', outlineGroup(true, false));
    add('data.ungroupRows', outlineGroup(true, true));
    add('data.groupCols', outlineGroup(false, false));
    add('data.ungroupCols', outlineGroup(false, true));
    // Alt+Shift+→ / ←: whole columns selected group the columns, anything else the rows.
    const wholeCols = (s: SheetEditorState) => {
      const r = rangeOf(s.selection);
      return r.r0 === 0 && r.r1 >= Math.max(info?.sheets[s.sheet]?.lastRow ?? 0, 999);
    };
    add('data.group', (s) => outlineGroup(!wholeCols(s), false)(s), {
      shortcut: 'Alt+Shift+ArrowRight',
    });
    add('data.ungroup', (s) => outlineGroup(!wholeCols(s), true)(s), {
      shortcut: 'Alt+Shift+ArrowLeft',
    });
    add('data.autoOutline', async (s) => {
      const r = rangeOf(s.selection);
      try {
        await s.host.exec({
          cmd: 'autoOutline',
          sheet: s.sheet,
          range: isOneCell(r, info?.sheets[s.sheet]?.merges ?? []) ? null : toRange(r),
        });
        await refreshInfo();
      } catch (e) {
        if (String(e instanceof Error ? e.message : e).includes('autoOutline: none')) {
          setStatus(t('sheetEditor.dataTools.outline.none'));
        } else throw e;
      }
    });
    add('data.clearOutline', (s) => exec({ cmd: 'clearOutline', sheet: s.sheet }));
    const showLevel = (level: number) => (s: SheetEditorState) =>
      exec({
        cmd: 'batch',
        cmds: [
          { cmd: 'outlineShowLevel', sheet: s.sheet, rows: true, level },
          { cmd: 'outlineShowLevel', sheet: s.sheet, rows: false, level },
        ],
      });
    add('data.collapseOutline', showLevel(1));
    add('data.expandOutline', showLevel(8));
    // Show / Hide Detail: the row group at the active cell, else its column group
    // (columns first when whole columns are selected).
    const detail = (show: boolean) => async (s: SheetEditorState) => {
      const a = s.selection.active;
      const order = wholeCols(s) ? [false, true] : [true, false];
      for (const rows of order) {
        const r = await exec<{ changed: boolean }>({
          cmd: 'outlineDetail',
          sheet: s.sheet,
          rows,
          at: rows ? a.row : a.col,
          show,
        });
        if (r?.changed) return;
      }
    };
    add('data.showDetail', detail(true));
    add('data.hideDetail', detail(false));
    add(
      'data.circleInvalid',
      async (s) => {
        const r = await exec<InvalidCellsResult>({ cmd: 'invalidCells', sheet: s.sheet }, false);
        if (!r) return;
        setCirclesOn(r.cells.length > 0 ? s.sheet : null);
        const n = r.cells.length;
        setStatus(
          n === 0
            ? t('sheetEditor.dataTools.invalid.none')
            : r.truncated || n > MAX_CIRCLES
              ? t('sheetEditor.dataTools.invalid.truncated', { count: MAX_CIRCLES })
              : t('sheetEditor.dataTools.invalid.found', { count: n }),
        );
      },
      { isChecked: (s) => circlesOn === s.sheet },
    );
    add('data.clearCircles', async () => setCirclesOn(null), {
      isEnabled: () => circlesOn !== null,
    });

    // Page layout
    add('page.setup', open({ kind: 'pageSetup' }), has);
    add('page.marginsTab', open({ kind: 'pageSetup', tab: 'margins' }), has);
    add('insert.headerFooter', open({ kind: 'pageSetup', tab: 'headerFooter' }), has);
    // Picture behind the cells, or none again (§18.3.1.67 picture).
    add(
      'page.background',
      async (s) => {
        if (background) {
          await exec({ cmd: 'setSheetBackground', sheet: s.sheet });
          return;
        }
        const f = await platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif', '.bmp']);
        if (!f) return;
        try {
          await s.host.exec({
            cmd: 'setSheetBackground',
            sheet: s.sheet,
            image: toBase64(f.bytes),
          });
          await refreshInfo();
        } catch (e) {
          if (String(e).includes('badPicture')) setStatus(t('sheetRibbon.badPicture'));
          else fail(e);
        }
      },
      has,
    );
    add('page.printTitles', open({ kind: 'pageSetup', tab: 'sheet' }), has);
    // The choices of the Margins, Orientation and Size menus.
    add(
      'page.marginsCustom',
      async (s) => {
        const m = lastMargins();
        if (m) await exec({ cmd: 'setPageSetup', sheet: s.sheet, ...m });
      },
      { isEnabled: (s) => s.hasWorkbook && !!lastMargins() },
    );
    for (const [id, margins] of Object.entries(MARGIN_PRESETS))
      add(
        `page.${id}`,
        (s) =>
          exec({
            cmd: 'setPageSetup',
            sheet: s.sheet,
            margins,
            hfMargins: HEADER_MARGINS[id],
          }),
        has,
      );
    for (const orientation of ['portrait', 'landscape'] as const)
      add(
        `page.${orientation}`,
        (s) => exec({ cmd: 'setPageSetup', sheet: s.sheet, orientation }),
        has,
      );
    for (const [id, paperSize] of Object.entries(PAPER_PRESETS))
      add(`page.${id}`, (s) => exec({ cmd: 'setPageSetup', sheet: s.sheet, paperSize }), has);
    add('page.setPrintArea', (s) =>
      exec({ cmd: 'setPageSetup', sheet: s.sheet, printArea: rng(s) }),
    );
    // Offered as soon as there is an area the selection does not touch.
    add(
      'page.addPrintArea',
      async (s) => {
        const p = await s.host.exec<PageSetupInfo>({ cmd: 'pageSetup', sheet: s.sheet });
        const areas = withArea(parseAreas(areaText(p.printArea)) ?? [], rng(s));
        if (areas) await exec({ cmd: 'setPageSetup', sheet: s.sheet, printAreas: areas });
        else setStatus(t('sheetRibbon.areaTaken'));
      },
      has,
    );
    add('page.morePaper', open({ kind: 'pageSetup' }), has);
    add('page.clearPrintArea', (s) =>
      exec({ cmd: 'setPageSetup', sheet: s.sheet, printArea: null }),
    );
    add('page.preview', open({ kind: 'printPreview' }), has);
    // Manual page breaks go before the active cell's row and column (row / column 0: none).
    const pageBreak = (remove: boolean) => (s: SheetEditorState) =>
      exec({
        cmd: 'pageBreak',
        sheet: s.sheet,
        row: s.selection.active.row,
        col: s.selection.active.col,
        remove,
      });
    // Nothing is before A1; with an object selected there is no active cell to break at.
    const canBreak = (s: SheetEditorState) =>
      s.hasWorkbook &&
      selectedDrawing(s) === null &&
      (s.selection.active.row > 0 || s.selection.active.col > 0);
    add('page.insertBreak', pageBreak(false), { isEnabled: canBreak });
    add('page.removeBreak', pageBreak(true), { isEnabled: canBreak });
    add('page.resetBreaks', (s) => exec({ cmd: 'resetPageBreaks', sheet: s.sheet }), {
      isEnabled: (s) => s.manualBreaks,
    });

    // View
    // Not in Page Layout view, as in the desktop spreadsheet.
    const freezable = {
      isEnabled: (s: SheetEditorState) => s.hasWorkbook && viewMode !== 'pageLayout',
    };
    const freeze = (rows: number, cols: number) => (s: SheetEditorState) =>
      exec({ cmd: 'freeze', sheet: s.sheet, rows, cols });
    // Freezing a split sheet removes the split (frozen panes take its place).
    const freezeTop = freeze(1, 0);
    const freezeFirst = freeze(0, 1);
    add(
      'view.freezeTopRow',
      (s) => {
        setSplit(null);
        return freezeTop(s);
      },
      freezable,
    );
    add(
      'view.freezeFirstCol',
      (s) => {
        setSplit(null);
        return freezeFirst(s);
      },
      freezable,
    );
    add(
      'view.freezePanes',
      (s) => {
        // Frozen: the button unfreezes (it reads "Unfreeze panes" then).
        if (!split && (summary?.frozenRows ?? 0) + (summary?.frozenCols ?? 0) > 0)
          return exec({ cmd: 'freeze', sheet: s.sheet, rows: 0, cols: 0 });
        // On a split sheet the split becomes frozen panes at the cell it was made at.
        const at = split
          ? freezeFromSplit(split)
          : { rows: s.selection.active.row, cols: s.selection.active.col };
        if (split) {
          setSplit(null);
          setStatus(t('windows.splitToFreeze'));
        }
        return exec({ cmd: 'freeze', sheet: s.sheet, ...at });
      },
      freezable,
    );
    // Window (CORE-UI-007): second window, split panes, side by side.
    const seen = { isEnabled: () => !windowHidden };
    add('window.new', () => windowNew(), seen);
    add('window.arrangeAll', () => windowArrange(), seen);
    add('window.split', async (s) => toggleSplit(s), {
      isChecked: () => !!split,
      isEnabled: (s) => s.hasWorkbook,
    });
    add('window.hide', async () => windowHide(), { isEnabled: (s) => s.hasWorkbook });
    add('window.unhide', async () => windowUnhide(), { isEnabled: () => windowCanUnhide });
    add('window.sideBySide', async () => windowSideBySide(), {
      isChecked: () => windowPaired,
      isEnabled: () => !windowHidden && (windowPaired || windowPeers.length > 0),
    });
    add('window.syncScroll', async () => windowToggleSync(), {
      isEnabled: () => windowPaired,
      isChecked: () => windowPaired && windowSync,
    });
    add('window.resetPosition', async () => windowReset(), { isEnabled: () => windowPaired });
    add('view.unfreeze', freeze(0, 0), {
      isEnabled: () => (summary?.frozenRows ?? 0) + (summary?.frozenCols ?? 0) > 0,
    });
    add('view.zoom', open({ kind: 'zoom' }), seen);
    add('view.zoom100', async () => setZoom(1), seen);
    add('view.zoomSelection', async (s) => setZoomGoal({ sheet: s.sheet, range: rng(s) }), has);
    add('view.gridlines', () => toggleShown('gridlines'), {
      isChecked: () => gridlinesShown,
      ...has,
    });
    add('view.headings', () => toggleShown('headings'), {
      isChecked: () => headingsShown,
      ...has,
    });
    add('view.ruler', () => toggleShown('ruler'), {
      isChecked: () => rulerShown,
      isEnabled: (s) => s.hasWorkbook && viewMode === 'pageLayout',
    });
    add('view.zoomIn', async () => setZoom((z) => ZOOMS.find((v) => v > z) ?? z));
    add('view.zoomOut', async () => setZoom((z) => [...ZOOMS].reverse().find((v) => v < z) ?? z));
    // Workbook views (SHEET-VIEW-001).
    for (const m of ['normal', 'pageBreakPreview', 'pageLayout'] as const) {
      add(`view.${m}`, () => setViewMode(m), { isChecked: () => viewMode === m, ...has });
    }
    add('view.showFormulas', () => toggleFormulas(), {
      shortcut: 'Ctrl+`',
      isChecked: () => showingFormulas,
      ...has,
    });
    add('view.outlineSymbols', () => toggleOutlineSymbols(), {
      shortcut: 'Ctrl+8',
      isChecked: () => sheetViews.state?.outlineSymbols ?? true,
      ...has,
    });
    add('view.customViews', open({ kind: 'customViews' }), has);
    add('view.tempViews', open({ kind: 'tempViews' }), has);
    add('view.ownView', () => toggleOwn(), {
      isChecked: () => sheetViews.state?.own ?? false,
      ...has,
    });

    // Formulas: auditing and calculation (SHEET-AUDIT-001)
    const traceCmd = (dependents: boolean) => async (s: SheetEditorState) => {
      const { row, col } = s.selection.active;
      if ((await auditTrace(dependents, { sheet: s.sheet, row, col })) === 'none') {
        setStatus(t(dependents ? 'sheetAudit.noDependents' : 'sheetAudit.noPrecedents'));
      }
    };
    add('formulas.tracePrecedents', traceCmd(false));
    add('formulas.traceDependents', traceCmd(true));
    add('formulas.removeArrows', async () => removeArrows(), has);
    for (const [id, dependents] of [
      ['formulas.removePrecedentArrows', false],
      ['formulas.removeDependentArrows', true],
    ] as const)
      add(id, async () => removeArrows(dependents), {
        isEnabled: () => auditTraces.some((x) => x.dependents === dependents),
      });
    // The cells an error value comes from.
    add('formulas.traceError', traceCmd(false), has);
    add('formulas.errorCheck', async () => setAuditDialog({ kind: 'errors' }));
    add('formulas.evaluate', async (s) =>
      setAuditDialog({ kind: 'evaluate', cell: { sheet: s.sheet, ...s.selection.active } }),
    );
    add('formulas.watch', async () => setWatchOpen((o) => !o), { isChecked: () => watchOpen });
    add('formulas.calcOptions', async () => setAuditDialog({ kind: 'options' }));
    for (const mode of CALC_MODES)
      add(`formulas.calcMode.${mode}`, () => setCalcMode(mode), {
        isChecked: () => calcMode === mode,
        ...has,
      });
    add('formulas.calcNow', () => auditCalculate('workbook'), { shortcut: 'F9' });
    add('formulas.calcSheet', () => auditCalculate('sheet'), { shortcut: 'Shift+F9' });
    add('formulas.calcFull', () => auditCalculate('full'), { shortcut: 'Ctrl+Alt+F9' });
    // Auto total (Σ, Alt+=) and the other functions of its menu.
    for (const fn of AUTO_SUM_FUNCTIONS)
      add(
        AUTO_SUM_COMMANDS[fn],
        (s) => runAutoSum(s, fn),
        fn === 'sum' ? { shortcut: 'Alt+=', ...has } : has,
      );
    add('formula.moreFunctions', async () => setFnDialog(true), has);
    add('formula.insertFunction', async () => functionLink.open(), {
      shortcut: 'Shift+F3',
      ...has,
    });
    // Defined names.
    add('formulas.nameManager', open({ kind: 'nameManager' }), { shortcut: 'Ctrl+F3', ...has });
    add('formulas.defineName', open({ kind: 'defineName' }), has);
    add('formulas.applyNames', open({ kind: 'applyNames' }), {
      isEnabled: (s) => s.hasWorkbook && hasNames,
    });
    add(
      'formulas.createFromSelection',
      async (s) => {
        // Ticked at first: the top row / left column when its first label cell holds text.
        const r = rangeOf(s.selection);
        const text = async (row: number, col: number) => {
          const c = await s.host.cell(s.sheet, row, col);
          return c.input !== '' && !c.input.startsWith('=') && Number.isNaN(Number(c.display));
        };
        const top = r.c1 > r.c0 ? await text(r.r0, r.c0 + 1) : await text(r.r0, r.c0);
        const left = r.r1 > r.r0 ? await text(r.r0 + 1, r.c0) : false;
        setDialog({ kind: 'createNames', guess: { top, left: left && r.c1 > r.c0 } });
      },
      { shortcut: 'Ctrl+Shift+F3', ...has },
    );
    // F4 outside a formula: the last formatting / row-column command again (CORE-UI-004).
    reg.trackRepeat((id) => SHEET_REPEATABLE.test(id));
    add(
      'edit.repeat',
      async (s) => {
        const last = reg.lastRepeatable;
        if (last) await reg.execute(last, s);
      },
      { shortcut: 'F4', ...has },
    );
    add('options.shortcuts', async () => setShortcutsShown(true));
    add('view.toggleLanguage', async () => {
      const next: Language = i18n.language === 'vi-VN' ? 'en-US' : 'vi-VN';
      await i18n.changeLanguage(next);
      onLanguageChange?.(next);
    });
    // The Help tab.
    add('help.search', async () => setSearchOpen(true));
    add('help.training', async () => setTrainingOpen((o) => !o), {
      isChecked: () => trainingOpen,
    });
    const updates = platform.updates;
    if (updates)
      add('file.checkUpdates', async () => {
        setStatus(t('updates.checking'));
        const n = updateNotice(await updates.check());
        setStatus(t(n.key, n.params));
      });
    return reg;
  }, [
    grouped.length,
    putPicture,
    sheetGroup,
    openFileScreen,
    snap,
    i18n,
    gridLink,
    findMemory,
    functionLink,
    onLanguageChange,
    leaving,
    goSheet,
    enterSheet,
    fileBytes,
    windowPeers.length,
    selectChart,
    saveOrAsk,
    trainingOpen,
    shapePane,
    shapePictures,
    wordArtHub,
    drawHub,
    barShown,
    clearShape,
    deleting,
    selectShapes,
    shapeKey,
    toggleBar,
    saveState,
    borderSel,
    applyLast,
    togglePainter,
    focusBox,
    decimal,
    deleteFrame,
    drill,
    drillDown,
    activeField,
    frameSel,
    showMacros,
    openSmartArt,
    smartApi,
    readAloudLink,
    dictationLink,
    beginTranslate,
    beginAi,
    beginThesaurus,
    aiLink,
    auditTrace,
    auditCalculate,
    removeArrows,
    calcMode,
    setCalcMode,
    setAuditDialog,
    setWatchOpen,
    hasLinks,
    hasNames,
    enterEquation,
    equationLink,
    openEquationBox,
    setMathLatex,
    hasThreads,
    auditTraces,
    watchOpen,
    t,
    openFile,
    fail,
    load,
    platform,
    fileName,
    templateFile,
    refreshInfo,
    askTable,
    copy,
    paste,
    clearSelection,
    info,
    exec,
    query,
    formatSel,
    presets,
    pickingObjects,
    setPickingObjects,
    painter,
    summary,
    onAllRanges,
    pivotLabels,
    pivotPanel,
    commentsOpen,
    versionsOpen,
    scriptOpen,
    activePivot,
    formList,
    formSel,
    setFormSel,
    runProtect,
    setProtectUi,
    circlesOn,
    setSpellDialog,
    toggleSpelling,
    asYouType,
    viewMode,
    setViewMode,
    toggleFormulas,
    toggleOutlineSymbols,
    toggleOwn,
    rulerShown,
    sheetViews.state,
    showingFormulas,
    split,
    toggleSplit,
    windowNew,
    windowArrange,
    windowSideBySide,
    windowHide,
    windowUnhide,
    windowCanUnhide,
    windowHidden,
    windowToggleSync,
    windowReset,
    windowPaired,
    windowSync,
    recorder,
    queryFrom,
    queryRefresh,
    queryUnlink,
    queryStatus,
    queryStop,
    queryRefreshed,
    queryRunning,
    queryProperties,
    queryTable,
    background,
    toggleShown,
    gridlinesShown,
    headingsShown,
    goToRange,
    activeThread,
    activeNote,
    allNotesShown,
    notes.length,
    notesLink,
    commentCmd,
    toggleQueries,
    queriesOpen,
    openModel,
    modelPivot,
    runAutoSum,
    showSaved,
    tellLost,
  ]);

  // Add-ins of the organisation catalogue (CORE-ADDIN-001): ribbon commands, task panes.
  // Their calls go through the BlueScript API (ADR-0012) on the host the UI uses.
  const selRange = rangeOf(selection);
  const addins = useAddins({
    app: 'sheet',
    catalog: platform.addins,
    registry,
    host: () =>
      host && info
        ? sheetScriptHost({
            host,
            activeSheet: () => sheetNow.current,
            decimal,
            onEnd: refreshInfo,
          })
        : null,
    selection: (h) =>
      sheetSelection(h, {
        sheet: sheetNow.current,
        sheetName: sheetName ?? '',
        range: rangeOf(selectionNow.current),
        active: selectionNow.current.active,
      }),
    selectionKey: `${sheet}:${selRange.r0},${selRange.c0},${selRange.r1},${selRange.c1}:${selection.active.row},${selection.active.col}`,
    documentKey: revision,
  });
  // Saved scripts on a shortcut / the Quick Access Toolbar (CORE-SCRIPT-002).
  const scriptBindings = useScriptBindings({
    app: 'sheet',
    registry,
    host: () =>
      host && info
        ? sheetScriptHost({
            host,
            activeSheet: () => sheetNow.current,
            decimal,
            onEnd: refreshInfo,
          })
        : null,
    recorder,
    label: (id) => t(`commands.${id}`),
    onResult: (sc, r) => {
      if (!r.ok)
        setStatus(t('script.boundFailed', { message: `${sc.name}: ${r.error?.message ?? ''}` }));
    },
  });

  const state: SheetEditorState | null = useMemo(
    () =>
      host
        ? {
            host,
            sheet,
            selection,
            hasWorkbook: !!info && !windowHidden,
            fmt,
            chart,
            chartElements: chart !== null ? (chartInfo?.elements ?? null) : null,
            smartArt,
            shape,
            shapes,
            picks,
            objectsTurn,
            shapeTyping,
            shapeEquation,
            shapeGroup,
            shapeKinds,
            pivot: activePivot?.index ?? null,
            ranges: allRanges,
            sheetProtected: !!info?.sheets[sheet]?.protected,
            structureLocked: !!info?.structureLocked,
            shared: !!info?.shared,
            sparkline: sparkGroup,
            table: activeTable,
            tableAuto,
            manualBreaks,
          }
        : null,
    [
      host,
      sheet,
      chartInfo,
      selection,
      info,
      windowHidden,
      fmt,
      chart,
      smartArt,
      shape,
      shapes,
      picks,
      objectsTurn,
      shapeTyping,
      shapeEquation,
      shapeGroup,
      shapeKinds,
      activePivot?.index,
      allRanges,
      sparkGroup,
      activeTable,
      tableAuto,
      manualBreaks,
    ],
  );
  useEffect(() => {
    aiTarget.set(
      state?.hasWorkbook
        ? {
            host: state.host,
            sheet: state.sheet,
            range: rangeOf(state.selection),
            active: state.selection.active,
          }
        : null,
    );
  }, [aiTarget, state]);
  const run = useCallback(
    (id: string) => {
      if (!state) return;
      const settle = entry.settle();
      // What is being typed in a cell belongs to the saved file, its copies and its print.
      if (settle && /^(file|window)\./.test(id))
        void settle().then((entered) => entered && registry.execute(id, state));
      else void registry.execute(id, state);
    },
    [registry, state, entry],
  );
  const leave = useLeave(platform, t, {
    name: fileName,
    changed: () => saveState.changes.changed,
    typing: () => entry.settle() !== null,
    idle: async () => entry.settle()?.(),
    save: async () => {
      if (state && !entry.settle()) await registry.execute('file.save', state);
    },
    discard: recovery.drop,
    keep: async () => {
      await entry.settle()?.();
      await recovery.keep();
    },
  });
  useEffect(() => {
    leaving.use(leave.mayLeave, leave.close);
  });
  const closeBackstage = useCallback(() => setBackstage(false), []);
  const openPageSetup = () => {
    closeBackstage();
    setDialog({ kind: 'pageSetup' });
  };
  const place = useMemo(
    () =>
      filePlace(
        platform,
        () => saveState.file.place,
        () => saveState.file.size,
      ),
    [platform, saveState],
  );
  const backstageCommands = useMemo(
    () => ({
      has: (id: string) => registry.has(id),
      enabled: (id: string) => !!state && registry.isEnabled(id, state),
      run,
    }),
    [registry, state, run],
  );
  const docProperties = useMemo<BackstagePropertiesAccess | undefined>(
    () =>
      host && {
        load: () => host.exec<DocProperties>({ cmd: 'docProperties' }),
        save: (props) => host.exec<DocProperties>({ cmd: 'setDocProperties', props }),
      },
    [host],
  );

  // ------------------------------------------------------------- input

  /** File › New: a workbook of its own, made by the engine. */
  const startFromTemplate = async (id: string, name: string) => {
    if (!host || !(await leaving.ask())) return;
    const lang = i18n.language;
    const made = await host.exec<{ file: string }>({
      cmd: 'template',
      id,
      lang,
      today: todaySerial(),
    });
    const title = `${name}.xlsx`;
    if (await load(() => host.open(fromBase64(made.file), title), title)) saveState.reset(true);
  };
  const printMargins = useSheetMargins(host ?? null, sheet, revision, backstage, exec);

  const navKey: Record<string, Direction> = {
    ArrowUp: 'up',
    ArrowDown: 'down',
    ArrowLeft: arrowWay('left', rtl),
    ArrowRight: arrowWay('right', rtl),
  };

  /** Whole columns / rows of the selection, as a click on their headers selects them. */
  const wholeColumns = (s: Selection): Selection => {
    const r = rangeOf(s);
    return { ...wholeSpan('columns', r.c0, r.c1, info?.sheets[sheet]), active: s.active };
  };
  const wholeRows = (s: Selection): Selection => {
    const r = rangeOf(s);
    return { ...wholeSpan('rows', r.r0, r.r1, info?.sheets[sheet]), active: s.active };
  };

  // Shift+F8: the next cell moved to starts another range.
  const addNext = useRef(true);
  /** Selects what a key moved to; in "add to selection" the other ranges stay. */
  const moveTo = (s: Selection, extending: boolean) => {
    if (modes.select !== 'add') {
      select(s);
      return;
    }
    if (!extending && addNext.current) setExtra((x) => [...x, rangeOf(selection)]);
    addNext.current = extending;
    setSelection(s);
    clearShape();
    void reveal(s);
  };

  /**
   * Ready-mode movement and selection keys of the reference spreadsheet: Ctrl+arrows to the
   * edge of the data (Shift extends), Home, Ctrl+Home, Ctrl+End, Ctrl+Space / Shift+Space,
   * Ctrl+A (current region, then the sheet), Alt+PgUp / Alt+PgDn. True when handled.
   */
  const navigate = (e: MoveKey): boolean => {
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key;
    const last = info?.sheets[sheet];
    const select = (s: Selection) => moveTo(s, e.shiftKey);
    const inside = (what: 'all' | 'columns' | 'rows'): boolean => {
      const r = tableStep(what, activeTable, toRange(rangeOf(selection)));
      if (r)
        select({
          anchor: { row: r.r0, col: r.c0 },
          focus: { row: r.r1, col: r.c1 },
          active: selection.active,
        });
      return r !== null;
    };
    // Moves the focus (Shift) or the active cell to `p`.
    const to = (p: CellPos) =>
      select(
        e.shiftKey
          ? { anchor: selection.anchor, focus: p, active: selection.active }
          : single(shownCell(p, merges)),
      );
    if (ctrl && !e.altKey && key.toLowerCase() === 'a' && !e.shiftKey) {
      e.preventDefault();
      const whole = span(
        { row: 0, col: 0 },
        { row: Math.max(last?.lastRow ?? 0, 999), col: Math.max(last?.lastCol ?? 0, 25) },
      );
      if (inside('all')) return true;
      const cur = rangeOf(selection);
      const a = selection.active;
      void query<SheetRange>({
        cmd: 'region',
        sheet,
        range: { r0: a.row, c0: a.col, r1: a.row, c1: a.col },
      }).then((g) => {
        const lone = !g || (g.r0 === g.r1 && g.c0 === g.c1);
        const same =
          !!g && g.r0 === cur.r0 && g.c0 === cur.c0 && g.r1 === cur.r1 && g.c1 === cur.c1;
        if (lone || same) select({ ...whole, active: a });
        else
          select({ anchor: { row: g.r0, col: g.c0 }, focus: { row: g.r1, col: g.c1 }, active: a });
      });
      return true;
    }
    if (key === ' ' && !e.altKey && ctrl !== e.shiftKey) {
      e.preventDefault();
      if (!inside(ctrl ? 'columns' : 'rows'))
        select(ctrl ? wholeColumns(selection) : wholeRows(selection));
      return true;
    }
    if (ctrl && key === '.' && !e.altKey && !e.shiftKey) {
      e.preventDefault();
      const active = nextCorner(toRange(rangeOf(selection)), selection.active);
      setSelection({ ...selection, active });
      void reveal({ ...selection, active });
      return true;
    }
    if (key === 'Backspace' && ctrl !== e.shiftKey && !e.altKey) {
      e.preventDefault();
      // Ctrl: the active cell comes into view; Shift: it alone stays selected.
      if (ctrl) void reveal(selection);
      else select(single(selection.active));
      return true;
    }
    if (key === 'Home' && !e.altKey) {
      e.preventDefault();
      const from = e.shiftKey ? selection.focus : selection.active;
      // Ctrl+Home: the first cell of the scrolling pane (below / right of frozen panes).
      to(
        ctrl
          ? { row: summary?.frozenRows ?? 0, col: summary?.frozenCols ?? 0 }
          : { row: from.row, col: 0 },
      );
      return true;
    }
    if (key === ROW_END) {
      e.preventDefault();
      const { row } = shownCell(e.shiftKey ? position.focus : position.active, merges);
      const col = Math.min((last?.lastCol ?? 0) + 1, MAX_COL);
      void query<CellPos>({ cmd: 'dataEdge', sheet, row, col, dir: 'left' }).then((p) => {
        if (p) to({ row: p.row, col: p.col });
      });
      return true;
    }
    if (key === 'End' && ctrl && !e.altKey) {
      e.preventDefault();
      to({ row: last?.lastRow ?? 0, col: last?.lastCol ?? 0 });
      return true;
    }
    if ((key === 'PageDown' || key === 'PageUp') && e.altKey && !ctrl) {
      e.preventDefault();
      const cols = Math.max(1, Math.floor(size.w / (48 * scale)));
      const way = key === 'PageDown' ? 'right' : 'left';
      select(moveOver(position, way, e.shiftKey, cols, hidden, merges));
      return true;
    }
    const dir = navKey[key];
    if (dir && ctrl && !e.altKey) {
      e.preventDefault();
      const from = shownCell(e.shiftKey ? position.focus : position.active, merges);
      void query<CellPos>({ cmd: 'dataEdge', sheet, row: from.row, col: from.col, dir }).then(
        (p) => {
          if (p) to({ row: p.row, col: p.col });
        },
      );
      return true;
    }
    return false;
  };

  const tabFrom = (s: Selection, back: boolean): Selection => {
    const next = advanceOver(s, back ? 'left' : 'right', hidden, merges);
    const one = isOneCell(rangeOf(shownSelection(s, merges)), merges);
    const run = tabRun.current;
    const continued = run && run.at.row === s.active.row && run.at.col === s.active.col;
    tabRun.current = one
      ? { startCol: continued ? run.startCol : s.active.col, at: next.active }
      : null;
    return next;
  };
  const enterFrom = (s: Selection, up: boolean): Selection => {
    const run = tabRun.current;
    tabRun.current = null;
    const one = isOneCell(rangeOf(shownSelection(s, merges)), merges);
    const way = enterWay(up);
    // With the move switched off Enter still walks through selected cells.
    if (!way && one) return s;
    const next = advanceOver(s, way ?? (up ? 'up' : 'down'), hidden, merges);
    if (!one) return next;
    if (way === 'down' && run && run.at.row === s.active.row && run.at.col === s.active.col)
      return runReturn(next.active.row, run.startCol, merges);
    return next;
  };

  /** Puts `text` in the edit (both editors) with the caret / selection `from..to`. */
  const setEditText = (text: string, from: number, to = from, patch?: Partial<EditState>) => {
    if (!edit) return;
    setEdit({ ...edit, pointing: false, ...patch, text });
    setBarText(text);
    putEditText(text, from, to);
    setCaret(to);
  };

  /**
   * Point mode: an arrow key (or a click) while the caret can take a reference puts the
   * reference of the moved cell there; more arrows move it, Shift extends it.
   */
  const pointMove = (dir: Direction | null, extend: boolean, at?: CellPos) => {
    if (!edit) return;
    const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
    const p = picking.current;
    const caretAt = el?.selectionStart ?? edit.text.length;
    const base = p ?? { start: caretAt, end: caretAt, anchor: edit.pos, focus: edit.pos };
    let anchor = base.anchor;
    let focus = base.focus;
    const live = !!p && !p.pending;
    if (at) {
      if (extend && live) focus = at;
      else anchor = focus = at;
    } else if (dir) {
      const s = moveOver({ anchor, focus, active: focus }, dir, extend && live, 1, hidden, merges);
      if (extend && live) focus = s.focus;
      else anchor = focus = s.focus;
    }
    // A reference to another sheet than the edited cell's carries the sheet name.
    const home = edit.sheet ?? sheet;
    // A merged cell is referred to by its top-left cell.
    const picked = rangeOf(shownSelection({ anchor, focus, active: focus }, merges));
    const ref = refText(
      isOneCell(picked, merges) ? { ...picked, r1: picked.r0, c1: picked.c0 } : picked,
      sheet !== home ? info?.sheets[sheet]?.name : undefined,
    );
    const text = edit.text.slice(0, base.start) + ref + edit.text.slice(base.end);
    picking.current = { start: base.start, end: base.start + ref.length, anchor, focus, sheet };
    const caretAfter = base.start + ref.length;
    setEditText(text, caretAfter, caretAfter, { pointing: true });
  };

  /** Whether the caret of the formula being typed can take a picked reference now. */
  const pointable = (): boolean => {
    if (!edit) return false;
    const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
    return !!picking.current || canPoint(edit.text, el?.selectionStart ?? edit.text.length);
  };

  /** A sheet tab clicked while picking: `Sheet2!` goes into the formula, that sheet shows. */
  const pointSheet = (i: number) => {
    if (!edit) return;
    const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
    const p = picking.current;
    const caretAt = el?.selectionStart ?? edit.text.length;
    const start = p?.start ?? caretAt;
    const end = p?.end ?? caretAt;
    const home = edit.sheet ?? sheet;
    const name = info?.sheets[i]?.name ?? '';
    const prefix =
      i === home ? '' : refText({ r0: 0, c0: 0, r1: 0, c1: 0 }, name).replace(/A1$/, '');
    const text = edit.text.slice(0, start) + prefix + edit.text.slice(end);
    const a1 = { row: 0, col: 0 };
    picking.current = {
      start,
      end: start + prefix.length,
      anchor: a1,
      focus: a1,
      sheet: i,
      pending: true,
    };
    setEdit({ ...edit, text, sheet: home });
    setBarText(text);
    putEditText(text, start + prefix.length);
    setSheet(i);
    setCaret(start + prefix.length);
    // The sheet tab that was clicked takes the focus after this.
    el?.focus({ preventScroll: true });
    requestAnimationFrame(() => el?.focus({ preventScroll: true }));
  };

  /** Accepts the highlighted function of the completion list: `NAME(` replaces the prefix. */
  const acceptFunction = (name: string) => {
    if (!edit || !fnPick) return;
    const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
    const caretAt = el?.selectionStart ?? edit.text.length;
    const text = `${edit.text.slice(0, fnPick.from)}${name}(${edit.text.slice(caretAt)}`;
    setFnPick(null);
    setEditText(text, fnPick.from + name.length + 1);
  };

  /** Ctrl+Enter: the entry goes into every selected cell, the selection stays. */
  const fillEntry = async () => {
    if (!host || !edit) return;
    const e = edit;
    setEdit(null);
    setFnPick(null);
    setCopyMark(null);
    picking.current = null;
    if (inputRef.current) inputRef.current.value = '';
    await exec({
      cmd: 'fillInputs',
      sheet,
      row: e.pos.row,
      col: e.pos.col,
      text: e.text,
      ranges: allRanges.map(toRange),
    });
    focusInput();
  };

  /**
   * Ctrl+Shift+Enter: the entry becomes one array formula over the selection (a single
   * cell of an existing array formula: that whole array); the selection stays.
   */
  const commitArray = async () => {
    if (!host || !edit) return;
    const e = edit;
    if (!e.text.startsWith('=')) {
      void commit(selection);
      return;
    }
    setEdit(null);
    setCopyMark(null);
    if (inputRef.current) inputRef.current.value = '';
    try {
      await host.exec({
        cmd: 'setArrayFormula',
        sheet: e.sheet ?? sheet,
        range: toRange(rangeOf(selection)),
        formula: e.text,
      });
      await refreshInfo();
    } catch (err) {
      holdBar.current = true;
      setEdit(e);
      setBarText(e.text);
      if (inputRef.current) inputRef.current.value = e.text;
      fail(err);
    }
    focusInput();
  };

  /** Keys while a cell is being edited, in the cell or in the formula bar (same rules). */
  const onEditKey = (e: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (!edit) return;
    const other = registry.match(e)?.id ?? otherKeyCommand(e);
    if (other?.startsWith('file.') && registry.has(other)) {
      // Save, Print, Open: the entry is made first (see `run`).
      e.preventDefault();
      picking.current = null;
      setFnPick(null);
      run(other);
      return;
    }
    if (other === 'formulas.pasteName' || other === 'view.formulaBar') {
      e.preventDefault();
      run(other);
      return;
    }
    const el = e.currentTarget;
    if (e.key === 'F9' && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      // The selected part of the formula, or all of it, becomes its value.
      e.preventDefault();
      if (!host) return;
      const [from, to] = [el.selectionStart ?? 0, el.selectionEnd ?? 0];
      const { text, pos } = edit;
      const at = { sheet: edit.sheet ?? sheet, row: pos.row, col: pos.col };
      void calculatedText(host, at, text, from, to).then((got) => {
        // Something typed meanwhile stays.
        if (!got || el.value !== text) return;
        picking.current = null;
        setEditText(got.text, got.from, got.to);
      }, fail);
      return;
    }
    if (e.key === 'Delete' && e.ctrlKey && !e.altKey && !e.shiftKey) {
      // To the end of the line.
      e.preventDefault();
      const a = el.selectionStart ?? 0;
      const b = el.selectionEnd ?? a;
      const line = edit.text.indexOf('\n', b);
      const end = a !== b ? b : line < 0 ? edit.text.length : line;
      picking.current = null;
      setEditText(edit.text.slice(0, a) + edit.text.slice(end), a);
      return;
    }
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
    if (fnPick && fnPick.items.length && plain) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const n = fnPick.items.length;
        setFnPick({ ...fnPick, index: (fnPick.index + (e.key === 'ArrowDown' ? 1 : n - 1)) % n });
        return;
      }
      if (e.key === 'Tab' && !e.shiftKey) {
        e.preventDefault();
        acceptFunction(fnPick.items[fnPick.index]!);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        setFnPick(null);
        return;
      }
    }
    if (e.key.toLowerCase() === 'a' && e.ctrlKey && !e.altKey) {
      const at = el.selectionStart ?? edit.text.length;
      const typed = at === el.selectionEnd ? typedCall(edit.text, at) : null;
      if (typed) {
        e.preventDefault();
        const { from, name } = typed;
        const rest = edit.text.slice(at);
        const open = edit.text[at - 1] === '(';
        const before = `${edit.text.slice(0, from)}${name}(`;
        if (e.shiftKey) {
          // Ctrl+Shift+A: the names of the arguments, the first one selected.
          const words = functionInfo(name)!.fixed.map((p) => argumentWord(t, p.name));
          const start = before.length;
          setFnPick(null);
          setEditText(
            `${before}${words.join(',')})${open ? rest.replace(/^\)/, '') : rest}`,
            start,
            start + (words[0]?.length ?? 0),
          );
        } else openArguments(open ? `${before}${rest}` : `${before})${rest}`, from, edit, edit);
        return;
      }
    }
    if (e.ctrlKey && !e.altKey && e.code === 'Semicolon') {
      // Today's date, with Shift the time, where the caret is.
      e.preventDefault();
      const a = el.selectionStart ?? edit.text.length;
      const b = el.selectionEnd ?? a;
      const now = nowText(e.shiftKey ? 'time' : 'date', i18n.language);
      picking.current = null;
      setEditText(`${edit.text.slice(0, a)}${now}${edit.text.slice(b)}`, a + now.length);
      return;
    }
    if (e.key === 'Enter' && e.altKey && !e.ctrlKey) {
      // A line break inside the cell.
      e.preventDefault();
      const a = el.selectionStart ?? edit.text.length;
      const b = el.selectionEnd ?? a;
      picking.current = null;
      setEditText(`${edit.text.slice(0, a)}\n${edit.text.slice(b)}`, a + 1);
      return;
    }
    if (isArrayEntry(e)) {
      e.preventDefault();
      picking.current = null;
      setFnPick(null);
      void commitArray();
      return;
    }
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.shiftKey) {
      e.preventDefault();
      void fillEntry();
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      picking.current = null;
      setFnPick(null);
      void commit(enterFrom(position, e.shiftKey), true);
    } else if (e.key === 'Tab' && plain) {
      e.preventDefault();
      picking.current = null;
      setFnPick(null);
      void commit(tabFrom(position, e.shiftKey));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      picking.current = null;
      setFnPick(null);
      cancelEdit();
    } else if (e.key === 'F2' && plain) {
      // Enter mode ⇄ Edit mode.
      e.preventDefault();
      picking.current = null;
      setEdit({ ...edit, inPlace: !edit.inPlace });
    } else if (navKey[e.key] && !edit.inPlace && !e.altKey) {
      e.preventDefault();
      const caretAt = el.selectionStart ?? edit.text.length;
      if (!e.ctrlKey && !e.metaKey && (picking.current || canPoint(edit.text, caretAt))) {
        pointMove(navKey[e.key]!, e.shiftKey);
        return;
      }
      tabRun.current = null;
      void commit(moveOver(position, navKey[e.key]!, false, 1, hidden, merges));
    } else if (e.key === 'F4' && plain) {
      e.preventDefault();
      cycleRefIn(el);
    }
  };

  const onKeyDown = (e: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (composing.current || e.nativeEvent.isComposing) return;
    if (opening.hold(e)) return;
    if (edit) {
      onEditKey(e);
      return;
    }
    if (pick) {
      // The pick list (Alt+Down): arrows choose, Enter writes the entry, Esc closes.
      const n = pick.items.length;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        setPick({ ...pick, index: (pick.index + (e.key === 'ArrowDown' ? 1 : n - 1)) % n });
        return;
      }
      if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault();
        const v = pick.items[pick.index];
        setPick(null);
        if (v !== undefined) choosePick(v);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        setPick(null);
        return;
      }
      setPick(null);
    }
    if (isContextMenuKey(e)) {
      e.preventDefault();
      const c = canvasRef.current?.getBoundingClientRect();
      const box = object !== null ? shapeSel.box : selRect;
      if (c && box) {
        const at = { x: c.left + box.x, y: c.top + box.y + box.h };
        if (object !== null) sheetMenu.open({ ...at, context: objectMenu(picks) });
        else void openCellMenu(at, selection);
      }
      return;
    }
    const kept = nextModes(e, modes);
    if (kept !== modes) {
      setModes(kept);
      if (e.key === 'F8') addNext.current = true;
      if (['F8', 'End', 'Escape'].includes(e.key)) {
        e.preventDefault();
        return;
      }
    }
    // Scroll Lock: the arrows move the view, not the cell.
    if (navKey[e.key] && !e.ctrlKey && !e.altKey && e.getModifierState('ScrollLock')) {
      e.preventDefault();
      const el = scrollerRef.current;
      const { row, col } = selection.active;
      const back = e.key === 'ArrowUp' || e.key === 'ArrowLeft';
      const down = e.key === 'ArrowUp' || e.key === 'ArrowDown';
      const step = (grid && segSize(grid.g, down, down ? row : col)) || (down ? 15 : 48);
      const by = step * scale * (back ? -1 : 1);
      el?.scrollBy({ top: down ? by : 0, left: down ? 0 : by, behavior: 'instant' });
      return;
    }
    const moved = throughModes(e, modes);
    // Ctrl+Shift+Space: every cell, or every object beside the selected one.
    if (e.key === ' ' && e.ctrlKey && e.shiftKey && !e.altKey) {
      e.preventDefault();
      if (object !== null) selectShapes([...shapeSel.all]);
      else void navigate({ ...moved, key: 'a', shiftKey: false });
      return;
    }
    if ((object === null || !['Backspace', ' '].includes(e.key)) && navigate(moved)) return;
    if (e.key === 'F5') {
      e.preventDefault();
      run('edit.goto');
      return;
    }
    // Alt+Down on a heading of the AutoFilter: its drop-down.
    const af = summary?.autoFilter;
    const at = selection.active;
    if (
      e.altKey &&
      e.key === 'ArrowDown' &&
      af &&
      at.row === af[0] &&
      at.col >= af[1] &&
      at.col <= af[3]
    ) {
      e.preventDefault();
      const c = canvasRef.current?.getBoundingClientRect();
      if (c && selRect)
        setFilterMenu({ col: at.col, x: c.left + selRect.x, y: c.top + selRect.y + selRect.h });
      return;
    }
    if (e.altKey && e.key === 'ArrowDown' && !e.ctrlKey && !e.shiftKey) {
      // The validation list, else the text entries of the column (pick from the list).
      e.preventDefault();
      void openPickList();
      return;
    }
    if (
      e.key === ' ' &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      !e.shiftKey &&
      activeMedia?.checkbox
    ) {
      e.preventDefault();
      run('cell.toggleCheckbox');
      return;
    }
    // A selected picture or shape takes the arrow keys and Escape.
    if (object !== null && !e.altKey && !e.metaKey) {
      if (e.key === 'Escape') {
        clearShape();
        inputRef.current?.focus({ preventScroll: true });
        return;
      }
      // Every object, as Ctrl+A takes every cell.
      if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'a') {
        e.preventDefault();
        selectShapes([...shapeSel.all]);
        return;
      }
      if (shapeSel.key(e.key, e.shiftKey)) {
        e.preventDefault();
        return;
      }
    }
    // Formatting, cells and sheet shortcuts bound to physical keys (homeFormat.ts).
    const formatKey = formatKeyCommand(e);
    if (formatKey) {
      e.preventDefault();
      run(formatKey);
      return;
    }
    const cmd =
      registry.match(e) ??
      // Alt+= by its physical key: layouts where Alt changes the character of the key.
      (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && e.code === 'Equal'
        ? registry.match({
            key: '=',
            altKey: true,
            ctrlKey: false,
            metaKey: false,
            shiftKey: false,
          })
        : undefined);
    const id = cmd?.id ?? otherKeyCommand(e);
    if (id && (cmd || registry.has(id))) {
      e.preventDefault();
      run(id);
      return;
    }
    // No other key goes to the cells behind a selected object.
    if (object !== null) {
      if (e.key === 'Tab' || e.key === 'Enter' || e.key === 'Backspace') e.preventDefault();
      // Tab goes through the objects, back to front.
      if (e.key === 'Tab' && shapeSel.all.length) {
        const n = shapeSel.all.length;
        const next = shapeSel.all.indexOf(object) + (e.shiftKey ? n - 1 : 1);
        selectShapes([shapeSel.all[next % n]!]);
      }
      if (e.key === 'Backspace') run('edit.clear');
      return;
    }
    if (e.key === 'Escape' && pickingObjects) {
      setPickingObjects(false);
      return;
    }
    if (e.key === 'Escape' && painter) {
      setPainterKeep({ sticky: false, at: 0 });
      setPainter(null);
      return;
    }
    if (e.key === 'Escape' && copyMark) {
      setCopyMark(null);
      return;
    }
    const dir = navKey[e.key];
    if (dir) {
      e.preventDefault();
      tabRun.current = null;
      moveTo(moveOver(position, dir, moved.shiftKey, 1, hidden, merges), moved.shiftKey);
    } else if (e.key === 'PageDown' || e.key === 'PageUp') {
      e.preventDefault();
      tabRun.current = null;
      const rows = Math.max(1, Math.floor(size.h / (20 * scale)));
      const way = e.key === 'PageDown' ? 'down' : 'up';
      moveTo(moveOver(position, way, moved.shiftKey, rows, hidden, merges), moved.shiftKey);
    } else if (e.key === 'Enter' && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      // With cells marked by a copy, Enter pastes them once and ends the mark.
      if (copyMark && !e.shiftKey) {
        tabRun.current = null;
        void enterPaste();
        return;
      }
      select(enterFrom(position, e.shiftKey));
    } else if (e.key === 'Tab' && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      select(tabFrom(position, e.shiftKey));
    } else if (e.key === 'F2') {
      e.preventDefault();
      void startEdit(true);
    } else if (e.key === 'Backspace') {
      e.preventDefault();
      void startEdit(false, '');
    }
  };

  /** Ctrl shortcuts also work from a slicer or a button of the window, not only in the grid. */
  const onShellKey = (e: ReactKeyboardEvent<HTMLElement>) => {
    const el = e.target;
    if (e.defaultPrevented || !(e.ctrlKey || e.metaKey) || !(el instanceof HTMLElement)) return;
    // Text boxes, dialogs and menus have their own keys (portals bubble here too).
    if (!e.currentTarget.contains(el) || edit) return;
    if (el.closest('input:not([type="checkbox"]), textarea, select, [contenteditable]')) return;
    if (el.closest('[role="dialog"], [role="menu"]')) return;
    const cmd = registry.match(e);
    if (!cmd) return;
    e.preventDefault();
    run(cmd.id);
  };

  // Symbol picker: at the caret of the edit in progress, else appended to the active
  // cell's content in a new in-place edit (committed with Enter as usual).
  const insertSymbol = (char: string, back = 0) => {
    const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
    const put = (base: string, start: number, end: number, pos: CellPos) => {
      const text = base.slice(0, start) + char + base.slice(end);
      const caret = start + char.length - back;
      setEdit({ pos, text, inPlace: true, opened: edit ? edit.opened : true });
      setBarText(text);
      putEditText(text, caret);
    };
    if (edit && el) {
      const start = el.selectionStart ?? el.value.length;
      put(
        edit.text,
        Math.min(start, edit.text.length),
        Math.min(el.selectionEnd ?? start, edit.text.length),
        edit.pos,
      );
      return;
    }
    if (!host) return;
    const pos = selection.active;
    void host
      .cell(sheet, pos.row, pos.col)
      .then((c) => {
        lastInput.current = 'cell';
        put(c.input, c.input.length, c.input.length, pos);
      })
      .catch(fail);
  };

  // A function or name goes to the caret of the formula being typed; `false` when none is.
  const [formulaLink] = useState(() => new FormulaLink());
  useEffect(() => {
    formulaLink.attach((text, back) => {
      if (!edit?.text.startsWith('=')) return false;
      insertSymbol(text, back);
      return true;
    });
  });

  /** Function Arguments on the call at `from` of `text`, which `entry` would put in its cell. */
  const openArguments = (text: string, from: number, entry: EditState, back: EditState | null) => {
    picking.current = null;
    setFnPick(null);
    setEdit(null);
    if (inputRef.current) inputRef.current.value = '';
    setFnText(text);
    const at = { sheet: entry.sheet ?? sheet, row: entry.pos.row, col: entry.pos.col };
    setFnArgs({ target: { text, from, ...at }, entry, back });
  };

  /** Ctrl+A behind the name of a function being typed: its arguments in the dialog. */
  const typedCall = (text: string, caretAt: number): { from: number; name: string } | null => {
    if (!text.startsWith('=')) return null;
    const m = /([\p{L}_][\p{L}\p{N}_.]*)\($/u.exec(text.slice(0, caretAt));
    const from = m ? caretAt - m[0].length : functionPrefix(text, caretAt)?.from;
    if (from === undefined) return null;
    const name = text.slice(from, m ? caretAt - 1 : caretAt).toUpperCase();
    return functionInfo(name) ? { from, name } : null;
  };

  // fx and Shift+F3: the call at the caret, the call of the active cell, else the list.
  useEffect(() => {
    functionLink.openWith(() => {
      if (edit) {
        const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
        const caretAt = el?.selectionStart ?? edit.text.length;
        const found = callsOf(edit.text).some((c) => c.from <= caretAt && caretAt <= c.close)
          ? callFor(edit.text, caretAt)
          : null;
        if (found) openArguments(edit.text, found.from, edit, edit);
        else setFnDialog(true);
        return;
      }
      if (!host) return;
      const pos = selection.active;
      void host
        .cell(sheet, pos.row, pos.col)
        .then((c) => {
          const text = editableInput(c);
          const found = callFor(text, 0);
          if (found) openArguments(text, found.from, { pos, text, inPlace: true, sheet }, null);
          else setFnDialog(true);
        })
        .catch(fail);
    });
  });

  // F4 in a formula: the reference at the caret cycles A1 → $A$1 → A$1 → $A1 (CORE-UI-004).
  const cycleRefIn = (el: HTMLTextAreaElement) => {
    if (!edit) return;
    const c = cycleReference(edit.text, el.selectionEnd ?? el.value.length);
    if (!c) return;
    setEdit({ ...edit, text: c.text });
    setBarText(c.text);
    putEditText(c.text, c.start, c.end);
  };

  // Right click on the grid: select what is under the pointer unless it is in the selection,
  // then its menu (CORE-UI-003).
  const openCellMenu = async (at: { x: number; y: number }, s: Selection, same = true) => {
    if (!host) return;
    const { row, col } = s.active;
    const pivot = summary?.pivots && pivots.sheet === sheet ? pivotAt(pivots.list, row, col) : null;
    gridLink.setPlace(await cellPlace(host, sheet, s.active, pivot).catch(() => null));
    const table = tableAt(tables, row, col);
    const context =
      same && activeMedia?.image ? 'picture' : pivot ? 'pivot' : table ? 'table' : 'cell';
    sheetMenu.open({ ...at, context });
  };
  const onGridContextMenu = async (e: ReactMouseEvent) => {
    e.preventDefault();
    const at = { x: e.clientX, y: e.clientY };
    if (edit) await commit();
    const hit = await hitAt(e);
    if (!hit) return;
    const rg = rangeOf(selection);
    const last = info?.sheets[sheet];
    const inRows = (row: number) => row >= rg.r0 && row <= rg.r1;
    const inCols = (col: number) => col >= rg.c0 && col <= rg.c1;
    if (hit.kind === 'cell') {
      const p = shownCell({ row: hit.row, col: hit.col }, merges);
      const same = p.row === selection.active.row && p.col === selection.active.col;
      if (!(inRows(p.row) && inCols(p.col))) setSelection(single(p));
      const chosen = inRows(p.row) && inCols(p.col) ? selection : single(p);
      await openCellMenu(at, chosen, same);
      setMini(at);
    } else if (hit.kind === 'rowHeader' || hit.kind === 'rowEdge') {
      if (!(inRows(hit.row) && rg.c0 === 0))
        setSelection(wholeSpan('rows', hit.row, hit.row, last));
      sheetMenu.open({ ...at, context: 'rowHeader' });
    } else if (hit.kind === 'columnHeader' || hit.kind === 'columnEdge') {
      if (!(inCols(hit.col) && rg.r0 === 0))
        setSelection(wholeSpan('columns', hit.col, hit.col, last));
      sheetMenu.open({ ...at, context: 'columnHeader' });
    } else if (hit.kind === 'chart') {
      setSmartArt(null);
      setFrameSel(null);
      const had = picks.includes(~hit.index);
      if (!had) selectChart(hit.index);
      sheetMenu.open({ ...at, context: objectMenu(had ? picks : [~hit.index]) });
    } else if (hit.kind === 'shape') {
      setSmartArt(null);
      setFrameSel(null);
      // A click on one of several selected objects keeps them.
      if (!picks.includes(hit.index)) selectShapes([hit.index]);
      sheetMenu.open({ ...at, context: 'shape' });
    }
  };

  /** An entry of the pick list (validation list / Alt+Down) written into the active cell. */
  const choosePick = (v: string) => {
    void exec({
      cmd: 'setInputs',
      sheet,
      cells: [[selection.active.row, selection.active.col, v]],
    }).then(focusInput);
  };

  // Typing (including IME output) lands in the input and switches to edit mode.
  const onInput = (text: string, el?: HTMLTextAreaElement, inputType?: string) => {
    // A selected picture or line takes no text, and the cell behind it must not.
    if (!edit && object !== null) {
      if (el) el.value = '';
      return;
    }
    // An Enter whose key went elsewhere (Name Box, a dialog) and whose line break landed here.
    if (!edit && (inputType === 'insertLineBreak' || text === '\n')) {
      if (el) el.value = '';
      return;
    }
    // The text of an input method waits in the editor for the content of the cell.
    if (opening.waiting) return;
    const turn = (typed.current += 1);
    const pos = edit?.pos ?? selection.active;
    const at = el?.selectionEnd ?? text.length;
    const next: EditState = edit ? { ...edit, text } : { pos, text, inPlace: false, sheet };
    if (!edit) percentAsked.current = null;
    if (el && !composing.current && !next.inPlace) {
      const over = next.percent ? overtypedPercent(text, at) : null;
      if (over !== null) {
        text = over;
        putEditText(text, text.length);
      } else if (
        !next.percent &&
        getEditPrefs().autoPercent &&
        startsPercent(text) &&
        at === text.length &&
        (!inputType || inputType === 'insertText' || inputType === 'insertCompositionText')
      ) {
        const known = percentCell.current;
        const sign = () => {
          next.percent = true;
          text = `${text}%`;
          putEditText(text, at);
        };
        if (known?.sheet === sheet && known.row === pos.row && known.col === pos.col) {
          if (known.percent) sign();
        } else
          percentAsked.current ??= query<CellFormatState>({
            cmd: 'formatState',
            sheet,
            row: pos.row,
            col: pos.col,
          }).then((f) => isPercentFormat(f?.numFmt ?? ''));
      }
      next.text = text;
    }
    // Typing ends the reference being picked with the arrows.
    picking.current = null;
    setCaret(at);
    // Function names completing the one being typed (Tab accepts).
    const fn = functionPrefix(text, at);
    if (fn) {
      const show = (names: string[]) => {
        const items = functionMatches(names, fn.prefix, userFunctions());
        setFnPick(items.length ? { from: fn.from, items, index: 0 } : null);
      };
      if (fnNames.current) show(fnNames.current);
      else
        void query<{ names: string[] }>({ cmd: 'functionList' }).then((r) => {
          fnNames.current = [...(r?.names ?? [])].sort();
          // Only if the same name is still being typed (more keys may have come meanwhile).
          const now = el ? functionPrefix(el.value, el.selectionEnd ?? el.value.length) : fn;
          if (now?.from === fn.from && now.prefix === fn.prefix) show(fnNames.current);
        });
    } else setFnPick(null);
    setEdit(next);
    setBarText(text);
    // AutoComplete: typed text (at the end of the entry, not a deletion) completed from the
    // column's entries when exactly one of them starts with it; the rest stays selected.
    const typing = !inputType || inputType.startsWith('insert');
    if (
      el &&
      !next.inPlace &&
      getEditPrefs().autoComplete &&
      typing &&
      text &&
      !text.startsWith('=') &&
      at === text.length &&
      parseNumber(text, decimal) === null
    ) {
      const key = `${revision}:${sheet}:${pos.row}:${pos.col}`;
      const complete = (list: string[]) => {
        if (typed.current !== turn || el.value !== text || el.selectionEnd !== text.length) return;
        const low = text.toLocaleLowerCase();
        // The entries are distinct ignoring case: one hit is one possible completion.
        const hits = list.filter((v) => v.toLocaleLowerCase().startsWith(low));
        if (hits.length !== 1 || hits[0]!.length <= text.length) return;
        const full = text + hits[0]!.slice(text.length);
        el.value = full;
        el.setSelectionRange(text.length, full.length);
        setEdit({ ...next, text: full });
        setBarText(full);
      };
      if (entries.current?.key === key) complete(entries.current.list);
      else
        void query<string[]>({ cmd: 'columnEntries', sheet, row: pos.row, col: pos.col }).then(
          (list) => {
            entries.current = { key, list: list ?? [] };
            complete(entries.current.list);
          },
        );
    }
  };

  const point = (e: { clientX: number; clientY: number }) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect) return null;
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  };

  const hitAt = async (e: { clientX: number; clientY: number }) => {
    if (!host) return null;
    const p = point(e);
    if (!p) return null;
    return host.hitTest(view, p.x, p.y);
  };

  /** Start moving (header) or sizing (corner handle) a slicer / timeline: anchors in cells. */
  const startFrameDrag = async (
    e: ReactMouseEvent,
    frame: 'slicer' | 'timeline',
    f: { index: number; from: [number, number]; to: [number, number] },
    resize: boolean,
  ) => {
    if (resize) {
      e.preventDefault();
      e.stopPropagation();
    }
    const at = { clientX: e.clientX, clientY: e.clientY };
    const hit = await hitAt(at);
    const start =
      hit && 'row' in hit && 'col' in hit
        ? { row: hit.row, col: hit.col }
        : { row: f.from[0], col: f.from[1] };
    drag.current = {
      kind: 'frame',
      frame,
      index: f.index,
      resize,
      start,
      from: f.from,
      to: f.to,
    };
  };

  // The frames call the latest handler through a ref (it reads the current view and host).
  const frameDrag = useRef<typeof startFrameDrag>(async () => {});
  useEffect(() => {
    frameDrag.current = startFrameDrag;
  });

  /** Hit test on the drawn grid (synchronous); `null` when the grid could not be read. */
  const hitNow = (e: { clientX: number; clientY: number }): LocalHit | null => {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!grid || !rect) return null;
    return hitLocal(
      grid.g,
      (e.clientX - rect.left) / grid.scale,
      (e.clientY - rect.top) / grid.scale,
      { hidden, merges: merges ?? [], autoFilter: summary?.autoFilter ?? null },
    );
  };

  /** Whether a client point is on the + / − button of the pivot item in a cell. */
  const onDrill = (e: { clientX: number; clientY: number }, at: CellPos): boolean => {
    if (pivots.sheet !== sheet) return false;
    const left = drillButton(pivots.list, at.row, at.col);
    const p = left === null ? null : gridPoint(e);
    if (!p || !grid) return false;
    const box = rangeBox(grid.g, { r0: at.row, c0: at.col, r1: at.row, c1: at.col }, hidden);
    return !!box && onDrillButton(left, rtl ? box.x + box.w - p.x : p.x - box.x);
  };

  /** The same `x` points into a cell of the page layout view. */
  const onPageDrill = (row: number, col: number, x: number) =>
    pivots.sheet === sheet && onDrillButton(drillButton(pivots.list, row, col), x);

  /** Points of a client position on the drawn grid. */
  const gridPoint = (e: { clientX: number; clientY: number }) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!grid || !rect) return null;
    return { x: (e.clientX - rect.left) / grid.scale, y: (e.clientY - rect.top) / grid.scale };
  };

  /** Whether a client point is on the border of the selection (drag to move it). */
  const onSelectionBorder = (e: { clientX: number; clientY: number }) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!selRect || !rect || extra.length > 0 || object !== null) return false;
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const { x: l, y: t, w, h } = selRect;
    // A narrow band: 3 px outside the border, 2 px inside it.
    const inside = x > l + 2 && x < l + w - 2 && y > t + 2 && y < t + h - 2;
    const outer = x >= l - 3 && x <= l + w + 3 && y >= t - 3 && y <= t + h + 3;
    // Not on the fill handle (the corner where the selection ends).
    const handle = Math.abs(x - (rtl ? l : l + w)) <= 6 && Math.abs(y - (t + h)) <= 6;
    return outer && !inside && !handle;
  };

  const onMouseDown = async (e: ReactMouseEvent) => {
    if (e.button !== 0) return;
    // The canvas takes no focus: left to the browser, the click would take it from the cell
    // input until the next frame, and letters typed right after it would be lost.
    e.preventDefault();
    if (edit) {
      // A click while the caret of a formula can take a reference picks the clicked cell.
      const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
      const at = el?.selectionStart ?? edit.text.length;
      if (picking.current || canPoint(edit.text, at)) {
        const now = hitNow(e);
        const hit = now?.kind === 'cell' ? now : await hitAt(e);
        if (hit?.kind === 'cell') {
          pointMove(null, e.shiftKey && !!picking.current, { row: hit.row, col: hit.col });
          drag.current = { kind: 'point' };
        }
        return;
      }
    }
    // The grid as drawn answers at once; the engine only when it could not be read, or when
    // charts may cover the cells (they are not in the drawn geometry).
    const local = hitNow(e);
    const quick =
      local !== null &&
      local.kind !== 'none' &&
      !pickingObjects &&
      (local.kind !== 'cell' || !overCells) &&
      !(local.kind === 'cell' && e.altKey);
    if (
      quick &&
      local.kind === 'cell' &&
      !e.shiftKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      onSelectionBorder(e)
    ) {
      // Dragging the selection by its border moves it (Ctrl: copies it).
      const at = gridPoint(e);
      const start = at && cellNear(grid!.g, at.x, at.y);
      if (start) {
        if (edit) await commit();
        drag.current = { kind: 'move', source: rangeOf(selection), start, to: null };
        focusInput();
        return;
      }
    }
    const before = selection;
    if (edit) {
      if (quick) void commit();
      else await commit();
    }
    // Letters typed right after the click belong to what it selects.
    if (!quick) holdShapeKeys();
    const hit = quick ? local : await hitAt(e);
    const id = hit?.kind === 'chart' ? ~hit.index : hit?.kind === 'shape' ? hit.index : null;
    if (hit && host) await gridMouseDown(e, hit, before, quick);
    if (!quick && (id === null || picks.includes(id))) setClicked((n) => n + 1);
  };

  const gridMouseDown = async (
    e: ReactMouseEvent,
    hit: SheetHit | LocalHit,
    before: Selection,
    quick: boolean,
  ) => {
    if (!host) return;
    if (pickingObjects && hit.kind !== 'shape' && hit.kind !== 'chart' && hit.kind !== 'smartArt') {
      const canvas = canvasRef.current;
      if (!canvas) return;
      objectPick.start(e, canvas, e.ctrlKey || e.metaKey || e.shiftKey ? picks : []);
      focusInput();
      return;
    }
    const selection = before;
    const last = info?.sheets[sheet];
    setSmartArt(null);
    if (hit.kind !== 'shape' && hit.kind !== 'chart') clearShape();
    setFormSel(null);
    setFrameSel(null);
    // F8 is like Shift held down, Shift+F8 like Ctrl.
    const grow = e.shiftKey || modes.select === 'extend';
    const multi = (e.ctrlKey || e.metaKey || modes.select === 'add') && !grow;
    // Ctrl+click / Ctrl+drag starts another range of a multi-range selection.
    if (multi && (hit.kind === 'cell' || hit.kind === 'columnHeader' || hit.kind === 'rowHeader'))
      setExtra((x) => [...x, rangeOf(selection)]);
    // The edge of a header sizes what is selected.
    else if (!grow && hit.kind !== 'columnEdge' && hit.kind !== 'rowEdge') setExtra([]);
    if (hit.kind === 'cell' && !multi && !grow && onDrill(e, hit)) {
      // The + / − button of a pivot item (the selection stays where it was, as in the
      // reference).
      await drill({ row: hit.row, col: hit.col }, 'toggle');
      focusInput();
      return;
    }
    if (hit.kind === 'cell') {
      const p = { row: hit.row, col: hit.col };
      setSelection(grow ? extendTo(selection, p) : single(shownCell(p, merges)));
      drag.current = { kind: 'select' };
      focusInput();
      if (quick) {
        // Drawn already; the engine confirms what is under the point (a SmartArt diagram is
        // not in the drawn geometry) and the selection goes back if it was one.
        const eng = await hitAt(e);
        if (eng && (eng.kind === 'smartArt' || eng.kind === 'chart' || eng.kind === 'shape')) {
          drag.current = null;
          setSelection(before);
          await gridMouseDown(e, eng, before, false);
          return;
        }
      }
      // A click on a checkbox toggles it (one undo step).
      const at = point(e);
      if (!grow && !multi && at) {
        const local =
          grid && rangeBox(grid.g, { r0: hit.row, c0: hit.col, r1: hit.row, c1: hit.col }, hidden);
        const box = local ?? (await host.rangeRect(view, hit.row, hit.col, hit.row, hit.col));
        if (await clickCheckbox(host, (c) => exec(c), sheet, hit.row, hit.col, box, at.x, at.y))
          drag.current = null;
      }
    } else if (hit.kind === 'columnEdge' || hit.kind === 'rowEdge') {
      const rows = hit.kind === 'rowEdge';
      const index = rows ? hit.row : hit.col;
      const start = rows ? e.clientY : e.clientX;
      const known = grid && segSize(grid.g, rows, index);
      let size = known ?? 0;
      if (known === null || known === undefined) {
        const r = rows
          ? await host.rangeRect(view, index, 0, index, 0)
          : await host.rangeRect(view, 0, index, 0, index);
        size = r ? (rows ? r.h : r.w) : 0;
      }
      drag.current = { kind: 'resize', rows, index, start, size };
      const at = point(e);
      if (at) setGuide(rows ? { y: at.y * scale } : { x: at.x * scale });
      showSizeTip(e, rows, size);
    } else if (hit.kind === 'filterButton') {
      setFilterMenu({ col: hit.col, x: e.clientX, y: e.clientY + 4 });
    } else if (hit.kind === 'shape' || hit.kind === 'chart') {
      const id = hit.kind === 'chart' ? ~hit.index : hit.index;
      const had = picks.includes(id);
      if (e.ctrlKey || e.metaKey || e.shiftKey) {
        // Adds the object; a click on a selected one takes it away, a drag moves them all.
        if (!had) selectShapes([...picks, id]);
        shapeSel.grab(e, id, () => had && selectShapes(picks.filter((i) => i !== id)));
      } else {
        const link = had || id < 0 ? null : await objectLinks.of(host, sheet, revision, id);
        if (!had) {
          selectShapes([id]);
          if (!link) holdShapeKeys();
        }
        shapeSel.grab(e, id, () => {
          if (link) {
            // A click on an object with a link follows it; Ctrl or the right button selects.
            clearShape();
            void openLinkTo(link);
          } else if (had && picks.length > 1) selectShapes([id]);
        });
      }
      focusInput();
    } else if (hit.kind === 'smartArt') {
      setSmartArt(hit.index);
      const at = point(e);
      const a = await host
        .exec<SheetSmartArtInfo>({ cmd: 'smartArtInfo', sheet, index: hit.index })
        .catch(() => null);
      if (a && at && !e.shiftKey && !multi) {
        // A click on a shape inside the diagram selects that shape (the current shape of Add
        // Shape, Promote / Demote and the text pane), as in the office suites.
        const index = hit.index;
        void host
          .rangeRect(view, a.from[0], a.from[1], a.to[0] - 1, a.to[1] - 1)
          .then((r) =>
            r && r.w > 0 && r.h > 0
              ? host.exec<SmartArtFrameNode | null>({
                  cmd: 'smartArtNodeAt',
                  sheet,
                  index,
                  x: (at.x - r.x) / r.w,
                  y: (at.y - r.y) / r.h,
                })
              : null,
          )
          .then((n) => setSmartNode(n?.node ?? null))
          .catch(() => {});
      }
      if (a) {
        drag.current = {
          kind: 'frame',
          index: hit.index,
          resize: false,
          start: { row: hit.row, col: hit.col },
          from: a.from,
          to: a.to,
        };
      }
    } else if (hit.kind === 'columnHeader') {
      const from = grow ? selection.anchor.col : hit.col;
      const to = wholeSpan('columns', from, hit.col, last);
      setSelection(grow ? { ...to, active: selection.active } : to);
      // Dragging over the headers selects several columns.
      drag.current = {
        kind: 'headers',
        rows: false,
        anchor: grow ? selection.anchor.col : hit.col,
      };
    } else if (hit.kind === 'rowHeader') {
      const from = grow ? selection.anchor.row : hit.row;
      const to = wholeSpan('rows', from, hit.row, last);
      setSelection(grow ? { ...to, active: selection.active } : to);
      drag.current = {
        kind: 'headers',
        rows: true,
        anchor: grow ? selection.anchor.row : hit.row,
      };
    } else if (hit.kind === 'corner') {
      setSelection({
        ...span({ row: 0, col: 0 }, { row: last?.lastRow ?? 0, col: last?.lastCol ?? 0 }),
        whole: 'columns',
      });
    }
    focusInput();
  };

  /** Column-width / row-height tip next to the pointer while a boundary is dragged. */
  const showSizeTip = (e: { clientX: number; clientY: number }, rows: boolean, sizePt: number) => {
    const rect = scrollerRef.current?.getBoundingClientRect();
    if (!rect) return;
    const { value, px: pixels } = resizeTip(rows, sizePt);
    const num = new Intl.NumberFormat(numberLocale, {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(value);
    setSizeTip({
      x: e.clientX - rect.left + 12,
      y: e.clientY - rect.top - 28,
      text: t(rows ? 'sheetEditor.gridFeel.heightTip' : 'sheetEditor.gridFeel.widthTip', {
        value: num,
        px: pixels,
      }),
    });
  };

  /** Pointer moves while a drag runs (listened on the window: drags may leave the grid). */
  const onDragMove = async (e: MouseEvent) => {
    const d = drag.current;
    if (!d) return;
    if (d.kind === 'resize') {
      const at = point(e);
      if (at) setGuide(d.rows ? { y: at.y * scale } : { x: at.x * scale });
      const delta =
        (((d.rows ? e.clientY : e.clientX) - d.start) / scale) * (!d.rows && rtl ? -1 : 1);
      showSizeTip(e, d.rows, Math.max(0, d.size + delta));
      return;
    }
    const at = gridPoint(e);
    const near = grid && at ? cellNear(grid.g, at.x, at.y) : null;
    if (d.kind === 'headers') {
      if (!near) return;
      const last = info?.sheets[sheet];
      setSelection(
        d.rows
          ? wholeSpan('rows', d.anchor, near.row, last)
          : wholeSpan('columns', d.anchor, near.col, last),
      );
      return;
    }
    if (d.kind === 'move') {
      if (!near) return;
      const dr = Math.max(near.row - d.start.row, -d.source.r0);
      const dc = Math.max(near.col - d.start.col, -d.source.c0);
      const to =
        dr === 0 && dc === 0
          ? null
          : {
              r0: d.source.r0 + dr,
              c0: d.source.c0 + dc,
              r1: d.source.r1 + dr,
              c1: d.source.c1 + dc,
            };
      d.to = to;
      setFillRect(to ? localBox(to) : null);
      return;
    }
    if (d.kind === 'select') {
      if (grid) {
        // Live, from the drawn grid; past the edge the range stops at the last visible cell.
        if (near) {
          setSelection((s) =>
            s.focus.row === near.row && s.focus.col === near.col ? s : { ...s, focus: near },
          );
          setDragSelecting(true);
        }
        return;
      }
      const hit = await hitAt(e);
      if (hit?.kind === 'cell') {
        setSelection((s) => ({ ...s, focus: { row: hit.row, col: hit.col } }));
      }
      return;
    }
    if (d.kind === 'point') {
      // Dragging while picking a reference: the picked range grows to the cell under the mouse.
      let cell: CellPos | null = near;
      if (!cell) {
        const hit = await hitAt(e);
        if (hit?.kind === 'cell') cell = { row: hit.row, col: hit.col };
      }
      const p = picking.current;
      if (cell && p && (p.focus.row !== cell.row || p.focus.col !== cell.col))
        pointMove(null, true, { row: cell.row, col: cell.col });
      return;
    }
    if (d.kind === 'fill' && grid) {
      if (!near) return;
      const target = fillTarget(d.source, near);
      fillTo.current = target;
      setFillRect(target ? localBox(target) : null);
      return;
    }
  };
  /** Scrolls one step while a drag rests past an edge of the grid; `false` inside it. */
  const dragScroll = (e: MouseEvent): boolean => {
    const d = drag.current;
    const at = gridPoint(e);
    const el = scrollerRef.current;
    if (!d || !at || !grid || !el || d.kind === 'resize' || d.kind === 'frame') return false;
    const step = dragStep(grid.g, at.x, at.y, {
      rows: d.kind !== 'headers' || d.rows,
      cols: d.kind !== 'headers' || !d.rows,
    });
    if (step.rows === 0 && step.cols === 0) return false;
    const by = dragScrollPt(grid.g, step);
    const [x, y] = [by.x * grid.scale, by.y * grid.scale];
    // Past the used cells: room for the rows and columns still to come.
    const right = scrolledX(el) + x + el.clientWidth - el.scrollWidth;
    const below = el.scrollTop + y + el.clientHeight - el.scrollHeight;
    if ((x > 0 && right > 0) || (y > 0 && below > 0))
      setContent((c) => ({
        ...c,
        w: x > 0 && right > 0 ? c.w + (right + el.clientWidth) / scale : c.w,
        h: y > 0 && below > 0 ? c.h + (below + el.clientHeight) / scale : c.h,
      }));
    el.scrollBy({ left: grid.g.rtl ? -x : x, top: y, behavior: 'instant' });
    return true;
  };
  const dragMove = useRef<(e: MouseEvent) => void>(() => {});
  const dragPast = useRef<(e: MouseEvent) => boolean>(() => false);
  useEffect(() => {
    dragMove.current = (e) => void onDragMove(e);
    dragPast.current = dragScroll;
  });
  useEffect(() => {
    let timer: number | null = null;
    let last: MouseEvent | null = null;
    const stop = () => {
      if (timer !== null) window.clearInterval(timer);
      timer = null;
    };
    const tick = () => {
      // The grid drawn since the last step gives the cell under the resting pointer.
      if (last) dragMove.current(last);
      if (!last || !dragPast.current(last)) stop();
    };
    const move = (e: MouseEvent) => {
      last = e;
      dragMove.current(e);
      if (timer === null && dragPast.current(e)) timer = window.setInterval(tick, DRAG_SCROLL_MS);
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', stop, true);
    return () => {
      stop();
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', stop, true);
    };
  }, []);

  /** Hover cursor from the drawn grid (synchronous). */
  const hoverCursor = (e: ReactMouseEvent): string | null => {
    const hit = hitNow(e);
    if (!hit) return null;
    if (pickingObjects) return 'default';
    if (painter) return 'copy';
    switch (hit.kind) {
      case 'columnEdge':
        return 'col-resize';
      case 'rowEdge':
        return 'row-resize';
      case 'columnHeader':
        return HEADER_CURSOR_DOWN;
      case 'rowHeader':
        return HEADER_CURSOR_RIGHT;
      case 'filterButton':
        return 'pointer';
      case 'cell':
        if (overCells) return null;
        return onSelectionBorder(e) ? 'move' : 'cell';
      default:
        return 'default';
    }
  };

  const onMouseMove = async (e: ReactMouseEvent) => {
    const d = drag.current;
    if (d && d.kind !== 'frame' && (d.kind !== 'fill' || grid)) return;
    if (!d) {
      const c = hoverCursor(e);
      if (c !== null) {
        setCursor(c);
        return;
      }
    }
    if (d?.kind === 'frame') {
      const hit = await hitAt(e);
      if (!hit || !('row' in hit && 'col' in hit) || !host) return;
      const dr = d.resize ? 0 : Math.max(hit.row - d.start.row, -d.from[0]);
      const dc = d.resize ? 0 : Math.max(hit.col - d.start.col, -d.from[1]);
      const from: [number, number] = [d.from[0] + dr, d.from[1] + dc];
      const to: [number, number] = d.resize
        ? [Math.max(hit.row + 1, from[0] + 1), Math.max(hit.col + 1, from[1] + 1)]
        : [d.to[0] + dr, d.to[1] + dc];
      const same =
        from[0] === d.from[0] && from[1] === d.from[1] && to[0] === d.to[0] && to[1] === d.to[1];
      frameTarget.current = same ? null : { from, to };
      setFillRect(
        same ? null : px(await host.rangeRect(view, from[0], from[1], to[0] - 1, to[1] - 1)),
      );
      return;
    }
    if (d?.kind === 'fill') {
      const hit = await hitAt(e);
      if (hit?.kind !== 'cell' || !host) return;
      const target = fillTarget(d.source, { row: hit.row, col: hit.col });
      fillTo.current = target;
      setFillRect(
        target ? px(await host.rangeRect(view, target.r0, target.c0, target.r1, target.c1)) : null,
      );
      return;
    }
    // Hover: cursor for resize handles, filter buttons and charts.
    if (hovering.current) return;
    hovering.current = true;
    try {
      const hit = await hitAt(e);
      const link =
        host && hit?.kind === 'shape' && !picks.includes(hit.index)
          ? await objectLinks.of(host, sheet, revision, hit.index)
          : null;
      setCursor(
        hit?.kind === 'columnEdge'
          ? 'col-resize'
          : hit?.kind === 'rowEdge'
            ? 'row-resize'
            : hit?.kind === 'filterButton' || hit?.kind === 'chart' || hit?.kind === 'smartArt'
              ? 'pointer'
              : hit?.kind === 'shape'
                ? link
                  ? 'pointer'
                  : 'move'
                : painter
                  ? 'copy'
                  : 'cell',
      );
    } finally {
      hovering.current = false;
    }
  };

  /** Fills `target` from `source` (one undo step); the Auto Fill Options button follows. */
  const runFill = async (source: Range, target: Range, mode: AutoFillMode) => {
    const done = await exec({
      cmd: 'autofill',
      sheet,
      source: toRange(source),
      target: toRange(target),
      mode,
    });
    if (done === null) return;
    const sel = span({ row: target.r0, col: target.c0 }, { row: target.r1, col: target.c1 });
    setSelection(sel);
    setFillUi((u) => ({
      n: (u?.n ?? 0) + 1,
      mode,
      source: toRange(source),
      target: toRange(target),
      sel,
    }));
  };

  /** Auto Fill Options: the last fill again in another way (replacing it). */
  const switchFill = async (mode: AutoFillMode) => {
    const ui = fillUi && fillUi.sel === position ? fillUi : null;
    if (!host || !ui || ui.mode === mode) return;
    if (!(await host.undo())) return;
    await exec({ cmd: 'autofill', sheet, source: ui.source, target: ui.target, mode });
    setSelection(ui.sel);
    setFillUi({ ...ui, n: ui.n + 1, mode });
    focusInput();
  };

  // Mouse-up ends drags anywhere on the page.
  /** Opens a link: a place of the workbook or an address (the platform checks it). */
  const openLinkTo = async (
    link: Omit<CellLink, 'display'> | null | undefined,
    { row, col } = selection.active,
  ) => {
    if (link?.target) {
      await platform.shell
        .openExternal?.(link.target)
        .catch(() => setStatus(t('sheetLink.refused', { target: link.target })));
    } else if (link?.location) {
      const to = host
        ? await askTarget(host, sheet, { row, col }, link.location).catch(() => null)
        : null;
      if (to && !to.not) void goToRanges(to.sheet, to.ranges);
      else setStatus(t('sheetLink.refused', { target: link.location }));
    }
  };
  const followLink = async (row: number, col: number) =>
    openLinkTo(
      await host?.exec<CellLink | null>({ cmd: 'hyperlink', sheet, row, col }).catch(() => null),
      { row, col },
    );
  useEffect(() => {
    gridLink.attach({
      selectRanges,
      show: (to, ranges) => void goToRanges(to, ranges),
      goTo: (to, ranges) => {
        const from = toRange(rangeOf(selection));
        placesBefore.add(rangesFormula(info?.sheets[sheet]?.name ?? '', [from]).slice(1));
        focusInput();
        void goToRanges(to, ranges, opening.begin());
      },
      paste: pasteAs,
      type: (s, text) => proposeFormula(s.selection.active, text, text.length, text.length),
      pickList: openPickList,
      openLink: (row, col) => followLink(row, col),
      followLink: (link) => openLinkTo(link),
      selectSheet: (by) => {
        const tabs = groupable(info?.sheets ?? []);
        const now = grouped.length > 1 ? grouped : [sheet];
        const to = tabs[tabs.indexOf(sheet) + by];
        if (to === undefined) return;
        // Back over sheets selected already the group gets smaller.
        const next = now.includes(to)
          ? now.filter((i) => i !== sheet)
          : [...now, to].sort((a, b) => a - b);
        sheetGroup.set(next);
        goSheet(to);
      },
      switchWindow: (by) => {
        const to = windowPeers[by > 0 ? 0 : windowPeers.length - 1];
        if (to) windowSwitch(to.id);
      },
    });
  });
  const endDrag = useRef<(e: MouseEvent) => void>(() => {});
  const onDragEnd = (e: MouseEvent) => {
    const d = drag.current;
    drag.current = null;
    setDragSelecting(false);
    if (!d || !host) return;
    if (d.kind === 'resize') {
      setGuide(null);
      setSizeTip(null);
      const delta =
        (((d.rows ? e.clientY : e.clientX) - d.start) / scale) * (!d.rows && rtl ? -1 : 1);
      const sizePt = Math.max(0, d.size + delta);
      if (Math.abs(delta) > 0.5)
        void exec(
          oneStep(
            linesAtEdge(allRanges, d.rows, d.index).map(([first, last]) => ({
              cmd: 'resize',
              sheet,
              rows: d.rows,
              first,
              last,
              size: sizePt,
            })),
          ),
        );
    } else if (d.kind === 'frame') {
      const target = frameTarget.current;
      frameTarget.current = null;
      setFillRect(null);
      if (target) {
        void exec({
          cmd:
            d.frame === 'slicer'
              ? 'moveSlicer'
              : d.frame === 'timeline'
                ? 'moveTimeline'
                : 'moveSmartArt',
          sheet,
          index: d.index,
          from: target.from,
          to: target.to,
        });
      }
    } else if (d.kind === 'fill') {
      const target = fillTo.current;
      fillTo.current = null;
      setFillRect(null);
      // Ctrl held when the handle is released: a single number counts up, a series copies.
      if (target) void runFill(d.source, target, e.ctrlKey || e.metaKey ? 'toggle' : 'auto');
    } else if (d.kind === 'move') {
      setFillRect(null);
      const to = d.to;
      if (to) {
        // One undo step: cut (or, with Ctrl, copy) and paste at the drop place; the moved
        // cells stay selected.
        const copy = e.ctrlKey || e.metaKey;
        const drop = () =>
          void exec({
            cmd: 'batch',
            cmds: [
              { cmd: 'copy', sheet, range: toRange(d.source), cut: !copy },
              { cmd: 'paste', sheet, row: to.r0, col: to.c0 },
            ],
          }).then((r) => {
            if (r !== null)
              setSelection(span({ row: to.r0, col: to.c0 }, { row: to.r1, col: to.c1 }));
          });
        // Dropping onto cells that hold data asks first (the dragged cells themselves
        // do not count).
        void query<boolean>({
          cmd: 'occupied',
          sheet,
          range: toRange(to),
          except: toRange(d.source),
        }).then((busy) => {
          if (busy) setDialog({ kind: 'replaceWarn', run: drop });
          else drop();
        });
      }
    } else if (d.kind === 'select' && painter) {
      const to = rangeOf(selection);
      if (!painterKeep.sticky) setPainter(null);
      void exec({ cmd: 'paintFormat', sheet, from: toRange(painter), to: toRange(to) });
    } else if (
      d.kind === 'select' &&
      e.button === 0 &&
      e.detail === 1 &&
      !e.shiftKey &&
      !e.ctrlKey
    ) {
      // A plain click on a cell with a hyperlink follows it (§18.3.1.47).
      const { row, col } = selection.active;
      const r = rangeOf(selection);
      if (extra.length === 0 && isOneCell(r, merges)) void followLink(row, col);
    }
  };
  useEffect(() => {
    endDrag.current = onDragEnd;
  });
  useEffect(() => {
    const up = (e: MouseEvent) => endDrag.current(e);
    window.addEventListener('mouseup', up);
    return () => window.removeEventListener('mouseup', up);
  }, []);

  const onDoubleClick = async (e: ReactMouseEvent) => {
    const clickX = e.clientX;
    const local = hitNow(e);
    const quick = local && local.kind !== 'none' && (local.kind !== 'cell' || !overCells);
    const keys = opening.begin();
    const hit = quick ? local : await hitAt(e).catch(() => null);
    const pivot = hit?.kind === 'cell' && pivots.sheet === sheet;
    const source = pivot ? pivotAt(pivots.list, hit.row, hit.col) : null;
    const a = source && !source.model ? source.dataArea : null;
    const onValue =
      !!a &&
      hit?.kind === 'cell' &&
      hit.row >= a.r0 &&
      hit.row <= a.r1 &&
      hit.col >= a.c0 &&
      hit.col <= a.c1;
    const onItem = pivot && drillButton(pivots.list, hit.row, hit.col) !== null;
    if (hit?.kind === 'cell' && !onValue && !onItem) {
      // Edit in place with the caret where the cell was double-clicked.
      const pos = shownCell({ row: hit.row, col: hit.col }, merges);
      const text = await startEdit(true, undefined, pos, keys);
      if (text !== null) placeCaret(clickX, text);
      return;
    }
    // No edit after all: the keys pressed meanwhile are for the sheet.
    if (keys && opening.done(keys)) playKeys(editInput, keys);
    if (!hit) return;
    if (hit.kind === 'columnEdge' || hit.kind === 'rowEdge') {
      const rows = hit.kind === 'rowEdge';
      const index = rows ? hit.row : hit.col;
      void exec(
        oneStep(
          linesAtEdge(allRanges, rows, index).map(([first, last]) => ({
            cmd: 'autofit',
            sheet,
            rows,
            first,
            last,
          })),
        ),
      );
    } else if (hit.kind === 'chart') {
      setDialog({ kind: 'chart', index: hit.index });
    } else if (hit.kind === 'shape') {
      const math = host ? await shapeEquations(host, sheet, hit.index).catch(() => null) : null;
      if (math) {
        const box = shapeSel.box;
        const over = canvasRef.current?.getBoundingClientRect();
        selectShapes([hit.index]);
        await enterEquation(
          hit.index,
          box && over
            ? [(e.clientX - over.left - box.x) / scale, (e.clientY - over.top - box.y) / scale]
            : undefined,
        );
      } else setShapeOpen(`${shapeKey}:${hit.index}`);
    } else if (hit.kind === 'smartArt') {
      void openSmartArt(sheet, hit.index);
    } else if (hit.kind === 'cell') {
      // Two quick clicks on a + / − button were two clicks; on the item's name they expand or
      // collapse it.
      if (onDrill(e, hit)) return;
      if (onItem) {
        await drill({ row: hit.row, col: hit.col }, 'toggle');
        return;
      }
      // A value cell of a pivot table shows its source records instead of being edited.
      void drillDown(hit.row, hit.col);
    }
  };

  /**
   * Box, font and alignment of the in-cell editor: over the cell's border box with the
   * cell's font and the engine's padding and baseline, so the text does not move when editing
   * starts; it grows (right, or left for right-aligned text) to fit what is typed.
   */
  const cellEditorLayout = (r: Rect, e: EditState, lines = 1) => {
    const sizePx = (fmt?.fontSize ?? 11) * scale;
    // One pixel of the sheet at 100 %.
    const px = scale * PT_PER_PX;
    const font = `${fmt?.italic ? 'italic ' : ''}${fmt?.bold ? 'bold ' : ''}${sizePx}px ${CELL_FONT_FAMILY(cellFamily)}`;
    let ascent = sizePx * 0.8;
    let descent = sizePx * 0.25;
    let textW = sizePx * 0.5 * e.text.length;
    const measureCtx = measureContext();
    if (measureCtx) {
      measureCtx.font = font;
      // Alt+Enter lines: the widest one sets the width.
      textW = Math.max(...e.text.split('\n').map((l) => measureCtx.measureText(l).width));
      const probe = measureCtx.measureText('Hg');
      if (probe.fontBoundingBoxAscent) ascent = probe.fontBoundingBoxAscent;
      if (probe.fontBoundingBoxDescent) descent = probe.fontBoundingBoxDescent;
    }
    const metrics = cellFontMetrics[cellFamily];
    const baseline = metrics ? bottomBaseline(r.h, sizePx, metrics, px) : r.h - px - descent;
    const lineH = ascent + descent;
    const border = 2;
    // The border box runs from one pixel before the cell to one pixel after it (like the
    // selection border); text starts 2 px (scaled) inside the cell as the engine draws it.
    const padTop = Math.max(0, baseline - ascent - (border - 1));
    // Each further line (Alt+Enter) adds one line height.
    const boxH = r.h + 2 + Math.max(0, lines - 1) * lineH;
    const padBottom = Math.max(0, boxH - 2 * border - padTop - lineH * Math.max(1, lines));
    const padX = Math.max(0, 2 * px - (border - 1));
    const numeric = parseNumber(e.text, decimal) !== null;
    const align: 'left' | 'right' | 'center' =
      fmt?.hAlign === 'right' ||
      (e.inPlace && numeric && (!fmt?.hAlign || fmt.hAlign === 'general'))
        ? 'right'
        : fmt?.hAlign === 'center'
          ? 'center'
          : 'left';
    const maxW = align === 'right' ? r.x + r.w + 1 : size.w - r.x;
    const width = editorWidth(textW, r.w + 2, padX + border, Math.max(r.w + 2, maxW));
    const left = align === 'right' ? r.x + r.w + 1 - width : r.x - 1;
    return {
      align,
      style: {
        left,
        top: r.y - 1,
        width,
        height: boxH,
        padding: `${padTop}px ${padX}px ${padBottom}px ${padX}px`,
        lineHeight: `${lineH}px`,
        font,
        textAlign: align,
      } as const,
    };
  };

  /** Puts the in-cell editor's caret at a client x (after the editor has been laid out). */
  const placeCaret = (clientX: number, text: string) => {
    let put = text.length;
    const set = () => {
      const el = inputRef.current;
      const measureCtx = measureContext();
      if (!el || !measureCtx) return;
      // Keys pressed since then went on from where the caret was.
      if (el.value !== text || el.selectionStart !== put || el.selectionEnd !== put) return;
      const cs = getComputedStyle(el);
      measureCtx.font = cs.font || `${cs.fontSize} ${cs.fontFamily}`;
      const measure = (s: string) => measureCtx.measureText(s).width;
      const b = el.getBoundingClientRect();
      const l = b.left + parseFloat(cs.borderLeftWidth || '0') + parseFloat(cs.paddingLeft || '0');
      const rr =
        b.right - parseFloat(cs.borderRightWidth || '0') - parseFloat(cs.paddingRight || '0');
      const w = measure(text);
      const start =
        cs.textAlign === 'right' ? rr - w : cs.textAlign === 'center' ? (l + rr - w) / 2 : l;
      const i = caretAt(text, clientX - start, measure);
      el.setSelectionRange(i, i);
      put = i;
    };
    requestAnimationFrame(() => {
      set();
      requestAnimationFrame(set);
    });
  };

  /**
   * Double-click on the fill handle: fills the selection down as far as the block of data
   * it belongs to goes (the neighbouring column of a list), like dragging the handle there.
   */
  const fillDownToData = async () => {
    const src = rangeOf(selection);
    const region = await query<SheetRange>({
      cmd: 'region',
      sheet,
      range: { r0: src.r0, c0: src.c0, r1: src.r0, c1: src.c0 },
    });
    if (!region || region.r1 <= src.r1) return;
    const target = fillTarget(src, { row: region.r1, col: src.c0 });
    if (!target) return;
    await runFill(src, target, 'auto');
  };

  /**
   * Enter in the Name Box: goes to the cells or the object named; a new name is given to the
   * selected object, or else to the selected cells (workbook scope).
   */
  const onNameBox = async (typed: string) => {
    const text = typed.trim();
    focusInput();
    if (!host || !text) return;
    // What is typed next is for the cells gone to.
    const keys = opening.begin();
    const end = () => {
      if (keys && opening.done(keys)) playKeys(editInput, keys);
    };
    try {
      const to = await askTarget(host, sheet, selection.active, text);
      if (!to.not) {
        await goToRanges(to.sheet, to.ranges, keys);
        return;
      }
      if (to.not === 'known' || to.not === 'valid') {
        const objects = await host.exec<SheetDrawing[]>({ cmd: 'drawings', sheet });
        const same = text.toLowerCase();
        const found = objects.find(
          (d) => (d.kind === 'shapeGroup' || d.kind === 'chart') && d.name?.toLowerCase() === same,
        );
        if (found) {
          selectShapes([idOf(found)]);
          return;
        }
        const own = picks.length === 1 ? objects.find((d) => idOf(d) === picks[0]) : undefined;
        if (own?.kind === 'shapeGroup') {
          await exec({ cmd: 'setShapeProps', sheet, indexes: [own.index], name: text });
          return;
        }
      }
      if (to.not === 'known') {
        const area = rangeOf(selection);
        const one = isOneCell(area, merges);
        const cells = [one ? { ...area, r1: area.r0, c1: area.c0 } : area, ...extra];
        await exec({
          cmd: 'defineName',
          name: text,
          refersTo: rangesFormula(info?.sheets[sheet]?.name ?? '', cells.map(toRange)),
        });
        return;
      }
      setDialog({
        kind: 'message',
        title: t('sheetEditor.nameBox'),
        message: t(noTargetKey(to.not)),
      });
    } catch (e) {
      fail(e);
    } finally {
      end();
    }
  };

  // ------------------------------------------------------------- view

  // The user's keyboard shortcuts (CORE-UI-004).
  const ribbonTabsRef = useRef<RibbonTab[]>([]);
  const shortcuts = useCustomShortcuts({
    app: 'sheet',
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
    app: 'sheet',
    registry,
    store: platform.shell,
    files: platform.files,
    tabs: () => ribbonTabsRef.current,
    extraCommands: () => shortcutCommands([], registry, (id) => commandLabel(i18n, id)),
    shortcuts,
    // Undo and Redo are grey with nothing to undo or redo. The shortcuts still ask the engine,
    // which may know of an edit this window has not heard of yet.
    enabled: (id) =>
      !!state &&
      registry.isEnabled(id, state) &&
      (id !== 'edit.undo' || (!!info && info.canUndo !== false)) &&
      (id !== 'edit.redo' || (!!info && info.canRedo !== false)),
    run: (id) => run(id),
  });
  const shortcutsVersion = shortcuts.version;
  const shownSheet = info?.sheets[sheet];
  const frozenPanes = (shownSheet?.frozenRows ?? 0) + (shownSheet?.frozenCols ?? 0) > 0;
  const active = selection.active;
  /** The function in the formula being typed, or in a new one, with its arguments in the dialog. */
  useEffect(() => {
    functionLink.putWith(async (name) => {
      if (edit?.text.startsWith('=')) {
        const el = lastInput.current === 'bar' ? barRef.current : inputRef.current;
        const a = el?.selectionStart ?? edit.text.length;
        const b = el?.selectionEnd ?? a;
        const text = `${edit.text.slice(0, a)}${name}()${edit.text.slice(b)}`;
        openArguments(text, a, edit, edit);
        return;
      }
      // Totals start with the numbers beside the cell.
      const total = { SUM: 'sum', AVERAGE: 'average', COUNT: 'count', MAX: 'max', MIN: 'min' }[
        name
      ] as AutoSumFunction | undefined;
      const at = { r0: active.row, c0: active.col, r1: active.row, c1: active.col };
      const plan = total
        ? await query<AutoSumPlan>({ cmd: 'autoSum', sheet, range: at, function: total })
        : null;
      const found = plan?.mode === 'edit' && plan.row === active.row && plan.col === active.col;
      const text = found && callFor(plan.text, 0)?.name === name ? plan.text : `=${name}()`;
      openArguments(text, 1, { pos: active, text, inPlace: true, sheet }, edit);
    });
  });
  const insertFunction = useCallback(
    (name: string) => {
      rememberFunction(name);
      void functionLink.put(name);
    },
    [functionLink],
  );
  /** Formulas › Use in Formula: a name at the caret of the formula, or in a new one. */
  const insertName = useCallback(
    (name: string) => {
      if (formulaLink.insert(name, 0)) return;
      autoSumLink.propose(active, `=${name}`, name.length + 1, name.length + 1);
    },
    [autoSumLink, active, formulaLink],
  );
  const ribbonItem = useCallback(
    (id: string, label: string, icon: ReactNode, size: 'large' | 'small' = 'large') => {
      // Rebuilt when the user's shortcuts change (tooltips show them).
      void shortcutsVersion;
      return {
        id,
        label,
        icon,
        size,
        shortcut: registry.get(id)?.shortcut,
        enabled:
          state && !(grouped.length > 1 && forOneSheet(id)) ? registry.isEnabled(id, state) : false,
        checked: state && registry.get(id)?.isChecked ? registry.isChecked(id, state) : undefined,
        onSelect: () => run(id),
      };
    },
    [registry, state, run, shortcutsVersion, grouped],
  );
  const pickPicture = useCallback(
    () => platform.files.openFile(['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.svg']),
    [platform],
  );
  const shapeFormat = useShapeFormat({
    t,
    item: ribbonItem,
    host: host ?? null,
    sheet,
    shapes,
    // A chart alone has its own tabs.
    objects: chart === null ? shapeObjects : NO_OBJECTS,
    language: i18n.language,
    revision,
    exec,
    execId: run,
    hub: shapePictures,
    pickFile: pickPicture,
    fail,
    focusGrid: focusInput,
    onSmartArt: (index) => {
      selectShapes([]);
      setSmartArt(index);
      focusInput();
    },
  });

  const drawing = useSheetDraw({
    t,
    hub: drawHub,
    host: host ?? null,
    sheet,
    view,
    scale,
    area: useMemo(() => {
      if (!grid || !state?.hasWorkbook) return null;
      const [left, top] = [grid.g.headerW * grid.scale, grid.g.headerH * grid.scale];
      return { left: rtl ? 0 : left, top, width: size.w - left, height: size.h - top };
    }, [grid, state?.hasWorkbook, rtl, size]),
    revision,
    workbook: loadSeq,
    selected: shapes,
    exec,
    onSelect: selectShapes,
    repaint: useCallback(() => setRevision((n) => n + 1), []),
    notify: setStatus,
    focus: focusInput,
  });

  // A new WordArt goes to the middle of what is in view.
  useEffect(() => {
    wordArtHub.set(async (wordArt) => {
      const { scrollX, scrollY, width, height } = view;
      const r = await exec<{ index: number }>({
        cmd: 'putDrawing',
        sheet,
        rect: [0, 0, width, height],
        view: { scrollX, scrollY, width, height },
        text: t('slideStyles.wordArtText'),
        wordArt,
        name: shapeLabel(t, 'rect'),
      });
      if (r) selectShapes([r.index]);
      focusInput();
    });
  }, [wordArtHub, view, sheet, exec, t, selectShapes, focusInput]);

  const chartFormat = useChartFormatTab({
    t,
    tr: t,
    item: ribbonItem,
    language: i18n.language,
    sheet,
    chart,
    elements: chartInfo?.elements ?? null,
    element: chartElement,
    onElement: setChartElement,
    paneOpen: chartFormatOpen,
    palette: shapeFormat.palette,
    box: shapeObjects[0]?.rect ?? null,
    apply: sendChartElements,
    exec,
    focusGrid: focusInput,
  });
  const ribbonTabs: RibbonTab[] = useMemo(() => {
    const item = ribbonItem;
    const s = 16;
    const b = ribbonButtons({ t, item });
    /** The commands of a Home menu (Insert ▾, Merge ▾) under their menu names. */
    const listed = (kind: string) =>
      (COMMAND_MENUS[kind] ?? []).map(([id, label]) => item(id, t(label), null, 'small'));
    const equationButton = (button: RibbonItem) =>
      equationMenu(button, host ?? null, sheet, putEquation, {
        label: t('commands.equation.dialog'),
        run: () => void openEquationBox(),
      });
    // New … Print are on the File screen, Save / Undo / Redo in the title bar, Dictate on Review.
    const tabs: RibbonTab[] = [
      {
        id: 'home',
        label: t('ribbon.tabs.home'),
        groups: [
          {
            id: 'clipboard',
            label: t('ribbon.groups.clipboard'),
            smallColumns: true,
            launcher: {
              id: 'edit.clipboardPanel',
              label: t('clipHistory.open'),
              onSelect: () => setClipPanel((o) => !o),
            },
            items: [
              b.big('edit.paste', { menu: b.menu(...PASTE_MENU) }),
              b.mini('edit.cut'),
              b.mini('edit.copy'),
              b.mini('format.painter'),
            ],
          },
          {
            id: 'font',
            label: t('sheetEditor.groupFont'),
            launcher: b.launcher('format.fontTab'),
            items: twoRows(FONT_TOP_ROW, [
              {
                ...item('format.fontName', t('sheetEditor.fontName'), null, 'small'),
                render: (
                  <FontNameBox
                    value={state?.fmt?.fontName ?? ''}
                    disabled={!state?.hasWorkbook}
                    preview={look}
                    onApply={(patch) => void formatSel(patch)}
                    onDone={focusInput}
                  />
                ),
              },
              {
                ...item('format.fontSize', t('sheetEditor.fontSizeBox'), null, 'small'),
                render: (
                  <FontSizeBox
                    value={state?.fmt?.fontSize ?? null}
                    disabled={!state?.hasWorkbook}
                    preview={(fontSize) => look({ fontSize })}
                    onApply={(fontSize) => void formatSel({ fontSize })}
                    onDone={focusInput}
                  />
                ),
              },
              item('format.bold', t('sheetEditor.bold'), <Bold size={s} />, 'small'),
              item('format.italic', t('sheetEditor.italic'), <Italic size={s} />, 'small'),
              b.mini('format.underline', {
                menu: b.menu('format.underline', 'format.doubleUnderline'),
              }),
              item('format.fontGrow', t('sheetEditor.fontGrow'), <AArrowUp size={s} />, 'small'),
              item(
                'format.fontShrink',
                t('sheetEditor.fontShrink'),
                <AArrowDown size={s} />,
                'small',
              ),
              {
                ...item(
                  'format.bordersLast',
                  t('sheetEditor.bordersLast', {
                    border: t(`sheetEditor.border.${lastUsed.border}`),
                  }),
                  null,
                  'small',
                ),
                render: (
                  <SplitButton
                    id="format.bordersLast"
                    menuId="format.borders"
                    label={t('sheetEditor.bordersLast', {
                      border: t(`sheetEditor.border.${lastUsed.border}`),
                    })}
                    menuLabel={t('sheetEditor.borders')}
                    icon={<Icon name="format.bordersLast" size={20} />}
                    disabled={!state?.hasWorkbook}
                    onApply={() => run('format.bordersLast')}
                    onMenu={() => run('format.borders')}
                  />
                ),
              },
              {
                ...item('format.fillColorLast', t('sheetEditor.fillColorLast'), null, 'small'),
                render: (
                  <SplitButton
                    id="format.fillColorLast"
                    menuId="format.fillColor"
                    label={t('sheetEditor.fillColorLast')}
                    menuLabel={t('sheetEditor.fillColor')}
                    icon={
                      <span className={styles.colorSplit}>
                        <Icon name="format.fillColorLast" size={16} />
                        <span
                          className={styles.colorSplitBar}
                          data-color={lastUsed.fill}
                          style={{ background: `#${hexOf(lastUsed.fill)}` }}
                        />
                      </span>
                    }
                    disabled={!state?.hasWorkbook}
                    onApply={() => run('format.fillColorLast')}
                    onMenu={() => run('format.fillColor')}
                  />
                ),
              },
              {
                ...item('format.fontColorLast', t('sheetEditor.fontColorLast'), null, 'small'),
                render: (
                  <SplitButton
                    id="format.fontColorLast"
                    menuId="format.fontColor"
                    label={t('sheetEditor.fontColorLast')}
                    menuLabel={t('sheetEditor.fontColor')}
                    icon={
                      <span className={styles.colorSplit}>
                        <Icon name="format.fontColorLast" size={16} />
                        <span
                          className={styles.colorSplitBar}
                          data-color={lastUsed.font}
                          style={{ background: `#${hexOf(lastUsed.font)}` }}
                        />
                      </span>
                    }
                    disabled={!state?.hasWorkbook}
                    onApply={() => run('format.fontColorLast')}
                    onMenu={() => run('format.fontColor')}
                  />
                ),
              },
            ]),
          },
          {
            id: 'alignment',
            label: t('sheetEditor.groupAlignment'),
            compactFirst: true,
            launcher: b.launcher('format.alignTab'),
            items: twoRows(ALIGN_TOP_ROW, [
              b.mini('format.alignTop'),
              b.mini('format.alignMiddle'),
              b.mini('format.alignBottom'),
              b.mini('format.orientation', { opensPanel: true }),
              b.named('format.wrap'),
              b.mini('format.alignLeft'),
              b.mini('format.alignCenter'),
              b.mini('format.alignRight'),
              b.mini('format.indentDec'),
              b.mini('format.indentInc'),
              b.named('format.mergeCenter', { menu: listed('merge') }),
            ]),
          },
          {
            id: 'number',
            label: t('sheetEditor.groupNumber'),
            compactFirst: true,
            launcher: b.launcher('format.numberTab'),
            items: twoRows(NUMBER_TOP_ROW, [
              {
                ...item('format.numberFormatBox', t('sheetEditor.numberFormatBox'), null, 'small'),
                render: (
                  <NumberFormatBox
                    code={state?.fmt?.numFmt ?? 'General'}
                    presets={presets.numberFormats}
                    disabled={!state?.hasWorkbook}
                    onPick={(numFmt) => {
                      void formatSel({ numFmt });
                      focusInput();
                    }}
                    onMore={() => setDialog({ kind: 'format', tab: 'number' })}
                  />
                ),
              },
              b.mini('format.currency', {
                menu: b.menu(
                  ...Object.keys(ACCOUNTING_CURRENCIES).map((x) => `format.accounting${x}`),
                  'format.numberTab',
                ),
              }),
              b.mini('format.percent'),
              b.mini('format.comma'),
              b.mini('format.decimalInc', { compactRow: 3 }),
              b.mini('format.decimalDec', { compactRow: 3 }),
            ]),
          },
          {
            id: 'styles',
            label: t('sheetEditor.groupStyles'),
            // Three large buttons; in a narrower window a column of small ones with their names.
            compactFirst: true,
            compactNamed: true,
            items: [
              {
                ...b.big('format.conditionalMenu'),
                enabled: !!state?.hasWorkbook,
                menuOnly: true,
                menuContent: (close) =>
                  state && (
                    <CfMenu
                      host={host ?? null}
                      close={close}
                      inTable={!!state.table}
                      inPivot={!!activePivot}
                      onQuick={(rule) =>
                        setDialog({ kind: 'home', open: { kind: 'cfQuick', rule } })
                      }
                      preview={(rule) => ruleOn(sheet, state.ranges, rule)}
                      onRule={(rule) => void exec(ruleOn(sheet, state.ranges, rule))}
                      onNew={(start) =>
                        setDialog({
                          kind: 'home',
                          open: { kind: 'cfNew', ...(start ? { start } : {}) },
                        })
                      }
                      onClear={(scope) => {
                        const ranges = clearRanges(
                          scope,
                          state.ranges.map(toRange),
                          state.table?.range,
                          activePivot?.area,
                        );
                        if (ranges.length)
                          void exec(
                            oneStep(ranges.map((range) => ({ cmd: 'clearCf', sheet, range }))),
                          );
                      }}
                      onManage={() => setDialog({ kind: 'cfManage' })}
                    />
                  ),
              },
              {
                ...b.big('format.asTable', { iconName: 'sheet.formatTable' }),
                enabled: !!state?.hasWorkbook,
                menuOnly: true,
                menuContent: (close) => (
                  <TableStyleGrid
                    load={loadTableStyles}
                    current={state?.table?.style ?? undefined}
                    preview={(style) =>
                      state?.table
                        ? { cmd: 'tableUpdate', sheet, table: state.table.index, style }
                        : null
                    }
                    onPick={(name) => {
                      close();
                      // In a table: its new style; elsewhere the cells become a table with it.
                      if (state?.table) run(`tableDesign.style.${name}`);
                      else if (state) void askTable(rangeOf(state.selection), { style: name });
                    }}
                  />
                ),
              },
              b.big('format.cellStyles', { opensPanel: true }),
            ],
          },
          {
            id: 'cells',
            label: t('sheetEditor.groupCells'),
            smallColumns: true,
            compactNamed: true,
            items: [
              b.named('cells.insert', { menu: listed('insert') }),
              b.named('cells.delete', { menu: listed('delete') }),
              b.drop(b.named('cells.formatMenu'), listed('cellFormat')),
            ],
          },
          {
            id: 'editing',
            label: t('sheetEditor.groupEditing'),
            smallColumns: true,
            compactColumns: true,
            // The names of the small buttons come last, in a window with room for them.
            grow: { step: SMALL_NAMES_WIDTH, max: 1 },
            namesGrow: true,
            items: [
              b.named('formula.autoSum', { menu: b.autoSumMenu() }),
              b.drop(b.named('edit.fillMenu'), b.menu(...FILL_MENU)),
              b.drop(b.named('edit.clearMenu'), listed('clear')),
              b.drop(
                b.big('data.sortFilterMenu'),
                b.menu(
                  'data.sortAsc',
                  'data.sortDesc',
                  'data.sort',
                  'data.filter',
                  'data.showAllData',
                  'data.reapply',
                ),
              ),
              b.drop(b.big('edit.findMenu'), b.menu(...FIND_MENU)),
            ],
          },
        ],
      },
      ...sheetRibbonTabs({
        t,
        item,
        host: host ?? null,
        language: i18n.language,
        updates: !!platform.updates,
        sheet,
        revision,
        exec: (cmd) => exec(cmd),
        hasWorkbook: !!state?.hasWorkbook,
        frameSelected: !!state && registry.isEnabled('slicer.settings', state),
        sheetProtected: !!state?.sheetProtected,
        hasNote: !!activeNote,
        structureLocked: !!state?.structureLocked,
        hasNames,
        frozen: frozenPanes,
        windows: {
          title: fileName,
          peers: windowPeers,
          switchTo: windowSwitch,
          hidden: windowHidden,
        },
        view: { gridlines: gridlinesShown, headings: headingsShown },
        background,
        insertFunction,
        insertName,
        circular: calcCircular,
        goToCell: (at) => spellShow(at.sheet, at.row, at.col),
        shapes: shapesDrop({ t, item }, 'large'),
        wordArt: wordArtDrop({ t, item }, loadWordArt),
        capture: !!platform.shell.captureScreen,
        draw: drawing.state,
        inkHidden: drawing.hidden,
        equation: equationButton,
      }),
    ];
    // PivotTable contextual tabs while the active cell is in a pivot table.
    if (state && state.pivot !== null) {
      tabs.push(
        ...pivotTabs(
          { t, item },
          {
            pivot: activePivot,
            field: activeField,
            loadStyles: loadPivotStyles,
            renameValue: (value, name) => {
              if (activePivot) void renamePivotValue(activePivot, value, name);
            },
            rename: (name) => {
              if (activePivot) void renamePivot(activePivot, name);
            },
            run,
          },
        ),
      );
    }
    // Sparkline contextual tab (SHEET-SPARK-001) while the active cell shows a sparkline.
    if (state?.sparkline) {
      tabs.push({
        id: 'sparkline',
        context: 'sparkline',
        label: t('sparkline.tab'),
        groups: sparklineTabGroups(t, item),
      });
    }
    // Table Design contextual tab (SHEET-TABLE-001) while the active cell is in a table.
    if (state?.table) {
      tabs.push(
        tableDesignTab(
          { t, item },
          {
            table: state.table,
            sheet,
            exec: (cmd) => exec(cmd),
            loadStyles: loadTableStyles,
            run,
          },
        ),
      );
    }
    // SmartArt contextual tab (CORE-SMART-005) while a diagram is selected.
    if (smartArt !== null) {
      tabs.push({
        id: 'smartart',
        context: 'smartArt',
        label: t('slideEditor.smartart.tab'),
        groups: [
          ...smartArtDesignGroups({
            api: smartApi,
            labels: smartArtDesignLabels(t).design,
            mk: (id, label, icon, size) => item(id, label, icon, size),
          }),
          {
            id: 'smartartEdit',
            label: t('slideEditor.smartart.group'),
            items: [
              item('smartart.edit', t('slideEditor.smartart.design.edit'), <Pencil size={18} />),
              item('smartart.delete', t('sheetEditor.smartArt.delete'), <Trash2 size={18} />),
            ],
          },
        ],
      });
    }
    // Shape Format and Picture Format while pictures or shapes are selected.
    tabs.push(...shapeFormat.tabs);
    if (shapeEquation) {
      tabs.push(
        slideEquationTab({
          t,
          ctrl: equationLink,
          menu: {
            ...equationButton(item('insert.equation', t('commands.insert.equation'), null)),
            id: 'equation.menu',
            iconName: 'insert.equation',
            size: 'large',
          },
          item: (id, label) => item(id, label, null),
          latex: mathLatex,
          math: mathShown,
          after: equationLink.after,
        }),
      );
    }
    // Chart Design contextual tab (CORE-CHART-007) while a chart is selected.
    if (chart === null) return tabs;
    const [layouts, looks, ...templates] = chartDesignGroups({
      t,
      sheet,
      index: chart,
      load: loadGallery,
      exec: (cmd) => exec(cmd),
      onSaveTemplate: () => setSaveTemplate(true),
      onExportTemplate: () => {
        if (!host) return;
        void exportChartTemplate(
          loadGallery,
          host,
          platform.files,
          fileName.replace(/\.(xlsx|xlsm|csv)$/i, '') || t('sheetEditor.untitled'),
        )
          .then((saved) => {
            if (saved) setStatus(t('chartDesign.templateSaved', { name: saved }));
          })
          .catch(fail);
      },
      onImportTemplate: () => {
        if (!host) return;
        void importChartTemplate(host, platform.files)
          .then((name) => {
            if (name) setStatus(t('chartDesign.templateSaved', { name }));
          })
          .catch(fail);
      },
    });
    return [
      ...tabs,
      {
        id: 'chartDesign',
        context: 'chart',
        label: t('chartDesign.tab'),
        groups: [
          // Add Chart Element, Quick Layout and the format pane share the first group.
          ...(layouts
            ? [
                {
                  ...layouts,
                  items: [
                    b.big('chart.addElement', {
                      menuOnly: true,
                      enabled: !!chartInfo?.elements,
                      menuContent: (close) => (
                        <ChartElementsList
                          t={t}
                          info={chartInfo?.elements}
                          run={run}
                          close={close}
                        />
                      ),
                    }),
                    ...layouts.items,
                    b.big(CHART_FORMAT_COMMAND, { checked: chartFormatOpen }),
                  ],
                },
              ]
            : []),
          ...(looks ? [looks] : []),
          b.group('chartData', [b.big('chart.switchRowColumn'), b.big('chart.selectData')]),
          b.group('chartType', [b.big('chart.edit')]),
          b.group('chartLocation', [b.big('chart.move'), b.big('chart.delete')]),
          ...templates,
        ],
      },
      ...(chartFormat ? [chartFormat] : []),
    ];
  }, [
    drawing.state,
    drawing.hidden,
    putEquation,
    t,
    registry,
    state,
    ribbonItem,
    shapeFormat.tabs,
    chartFormat,
    i18n.language,
    run,
    chart,
    chartInfo,
    chartFormatOpen,
    smartArt,
    sheet,
    loadGallery,
    exec,
    host,
    platform,
    fileName,
    fail,
    loadTableStyles,
    loadWordArt,
    loadPivotStyles,
    activeField,
    renamePivotValue,
    renamePivot,
    windowPeers,
    windowHidden,
    windowSwitch,
    presets,
    look,
    formatSel,
    focusInput,
    lastUsed,
    revision,
    frozenPanes,
    gridlinesShown,
    headingsShown,
    background,
    activePivot,
    activeNote,
    insertFunction,
    insertName,
    calcCircular,
    spellShow,
    smartApi,
    askTable,
    hasNames,
    shapeEquation,
    equationLink,
    openEquationBox,
    mathLatex,
    mathShown,
  ]);

  // Context menus (CORE-UI-003): cell, row / column header, sheet tab, chart, picture.
  const [mini, setMini] = useState<{ x: number; y: number } | null>(null);
  const menuLookup = ribbonMenuLookup(
    ribbonTabs,
    registryMenuLookup(
      registry,
      () => state,
      (id) => {
        const key = `sheetRibbon.cmd.${id}`;
        const [, set, what] = /^pivot\.(sumBy|showAs)\.(\w+)$/.exec(id) ?? [];
        if (what) return t(`sheetEditor.pivot.${set === 'sumBy' ? 'fn' : 'showAsOpt'}.${what}`);
        return commandLabel(i18n, id) ?? (i18n.exists(key) ? t(key) : null);
      },
      (id) => run(id),
    ),
  );
  const sideLookup = sheetMenuLookup(
    (id) => menuLook(menuLookup(id)),
    (id) => t(`sheetRibbon.cmd.${id}`),
  );
  /** Ctrl+K on a cell with a link changes that link. */
  const linkLook = (id: string, e: MenuEntry | undefined) =>
    e && id === 'insert.link' && gridLink.place()?.link
      ? { ...e, label: t('contextMenu.editLink') }
      : e;
  const miniItems: RibbonItem[] = mini
    ? (() => {
        const items = ribbonTabs[0]?.groups.flatMap((g) => g.items) ?? [];
        return MINI_BAR.flatMap((id) => items.find((i) => i.id === id) ?? []);
      })()
    : [];
  // Ribbon with the add-ins' commands and the Add-in tab (CORE-ADDIN-001).
  const shownTabs = addins.applyTabs(ribbonTabs);
  useEffect(() => {
    ribbonTabsRef.current = shownTabs;
  });
  // Command search also finds the commands that have no button or menu entry.
  const onRibbon = new Set(
    shownTabs
      .flatMap((tab) => tab.groups.flatMap((g) => g.items.flatMap((i) => [i, ...(i.menu ?? [])])))
      .map((i) => i.id),
  );
  const menuCommands = SEARCH_ONLY.filter((id) => !onRibbon.has(id)).map((id): [string, string] => [
    id,
    `sheetRibbon.cmd.${id}`,
  ]);
  const searchTabs: RibbonTab[] = [
    ...shownTabs,
    {
      id: 'homeMenus',
      label: t('ribbon.tabs.home'),
      groups: [
        {
          id: 'homeMenus',
          label: t('sheetEditor.groupCells'),
          items: menuCommands.map(([id, label]) => ({
            id,
            label: t(label),
            enabled: state ? registry.isEnabled(id, state) : false,
            onSelect: () => run(id),
          })),
        },
      ],
    },
  ];
  const pasteWay = (id: string): PasteWay[] => {
    const e = sideLookup(id);
    return e
      ? [
          {
            id,
            label: e.label,
            icon: <Icon name={PASTE_ICONS[id] ?? 'edit.paste'} size={20} />,
            onSelect: e.onSelect,
          },
        ]
      : [];
  };
  const menuLines = (m: SheetMenu) =>
    resolveMenu(menuSpec(SHEET_MENUS[m.context], m.context, viewMode !== 'normal'), (id) =>
      // Only where there is something to do.
      (id === 'equation.edit' && !shapeEquation) || (id === 'shape.editText' && shapeEquation)
        ? undefined
        : id === 'sheet.tabColor'
          ? {
              id,
              label: t('contextMenu.tabColor'),
              onSelect: () => setTabMenu({ sheet: m.sheet ?? sheet, x: m.x, y: m.y }),
            }
          : linkLook(id, sideLookup(id)),
    );
  const sheetMenu = useContextMenu<SheetMenu>(
    t('contextMenu.label'),
    (m) =>
      dressMenu(menuLines(m), {
        heading: t('docCtx.pasteOptions'),
        icon: <Icon name="edit.paste" size={16} />,
        ways: pasteWays(m.context, !!copyMark && !copyMark.cut).flatMap(pasteWay),
      }),
    focusInput,
    menuSearch(searchTabs, {
      placeholder: t('docCtx.searchMenus'),
      noResults: t('commandSearch.noResults'),
    }),
  );

  const r = rangeOf(selection);
  const pageSelection = useMemo(
    () => ({ active: selection.active, range: rangeOf(selection) }),
    [selection],
  );
  /**
   * The Name Box: the selected object, the size of a range being dragged, the name of the
   * selected cells, else the active cell.
   */
  const boxName =
    windowHidden || picks.length > 1
      ? ''
      : (shapeSel.name ??
        (dragSelecting && !isOneCell(r, merges)
          ? `${r.r1 - r.r0 + 1}R x ${r.c1 - r.c0 + 1}C`
          : (nameOf(rangeNames, sheet, r) ??
            (isOneCell(r, merges)
              ? nameOf(rangeNames, sheet, { ...r, r1: r.r0, c1: r.c0 })
              : null) ??
            a1(selection.active))));
  const statCells = allRanges.reduce((n, x) => n + (isOneCell(x, merges) ? 1 : cellsOf(x)), 0);
  const shownStats =
    statCells > 1 && stats && stats.key === statsKeyOf(sheet, allRanges, revision) ? stats : null;
  const statsPending = statCells > STATS_ASYNC && !shownStats;
  // Ten digits in all, as a cell of the General format shows.
  const fmtNum = (n: number) => {
    const whole = Math.trunc(Math.abs(n)).toFixed(0).length;
    const maximumFractionDigits = Math.max(0, 10 - whole);
    return new Intl.NumberFormat(numberLocale, { maximumFractionDigits }).format(n);
  };
  // Status bar texts (also the current values in its "customise" checklist).
  const cellMode = edit ? (edit.pointing ? 'point' : edit.inPlace ? 'edit' : 'enter') : 'ready';
  // The cell editor shows on the edited cell's sheet (not while picking on another one).
  const editHere = !!edit && (edit.sheet ?? sheet) === sheet;
  // Page layout view: the cell editor is drawn over the cell on its page (the grid and
  // its editor are hidden); it is the cell input while it is shown.
  const pageEditing = viewMode === 'pageLayout' && editHere;
  const pageEditor =
    pageEditing && edit
      ? (fontScale: number) => (
          <textarea
            ref={(el) => {
              (inputRef as MutableRefObject<HTMLTextAreaElement | null>).current = el;
              if (el && !el.dataset.ready) {
                el.dataset.ready = '1';
                el.value = edit.text;
                if (edit.inPlace) {
                  lastInput.current = 'cell';
                  el.focus({ preventScroll: true });
                  el.setSelectionRange(el.value.length, el.value.length);
                }
              }
            }}
            rows={1}
            data-testid="page-layout-cell-editor"
            aria-label={t('sheetEditor.cellEditor')}
            style={{ fontSize: 11 * fontScale }}
            autoComplete="off"
            spellCheck={false}
            onFocus={() => {
              lastInput.current = 'cell';
            }}
            onKeyDown={onKeyDown}
            onSelect={(e) => setCaret(e.currentTarget.selectionEnd ?? 0)}
            onInput={(e) =>
              onInput(
                e.currentTarget.value,
                e.currentTarget,
                (e.nativeEvent as InputEvent).inputType,
              )
            }
            onCompositionStart={() => {
              composing.current = true;
            }}
            onCompositionEnd={(e) => {
              composing.current = false;
              onInput(e.currentTarget.value, e.currentTarget);
            }}
          />
        )
      : undefined;
  // Overlays computed for the current text / mark only (older answers are ignored).
  const shownRefBoxes =
    edit && refBoxes && refBoxes.text === edit.text && refBoxes.sheet === (summary?.name ?? '')
      ? refBoxes.boxes
      : [];
  const copyBoxes = copyMark && copyRect?.mark === copyMark ? copyRect.rects : [];
  const editorRefs = editHere && edit ? formulaRefs(edit.text) : [];
  const editLines = edit ? edit.text.split('\n').length : 1;
  const call = edit ? callAt(edit.text, Math.min(caret, edit.text.length)) : null;
  const hint = call ? argumentHint(call.name, call.arg, (w) => argumentWord(t, w)) : null;
  const filterMode = !!summary?.autoFilter && (summary?.hiddenRows.length ?? 0) > 0;
  // Fewer than two filled cells: nothing to summarise (the bar stays empty).
  const filledStats = shownStats && shownStats.count > 1 ? shownStats : null;
  const numeric = filledStats && filledStats.numbers > 0 ? filledStats : null;
  const texts = numeric?.texts;
  const statValues: Record<string, string | undefined> = {
    cellMode:
      cellMode === 'edit'
        ? t('statusBar.edit')
        : cellMode === 'point'
          ? t('statusBar.point')
          : cellMode === 'enter'
            ? t('statusBar.enter')
            : t('sheetEditor.ready'),
    selectionMode: modes.select ? t(`statusBar.select.${modes.select}`) : t('statusBar.off'),
    endMode: modes.end ? t('statusBar.on') : t('statusBar.off'),
    capsLock: locks.CapsLock ? t('statusBar.on') : t('statusBar.off'),
    numLock: locks.NumLock ? t('statusBar.on') : t('statusBar.off'),
    scrollLock: locks.ScrollLock ? t('statusBar.on') : t('statusBar.off'),
    average: numeric ? (texts?.average ?? fmtNum(numeric.sum / numeric.numbers)) : undefined,
    count: filledStats ? String(filledStats.count) : undefined,
    numericalCount: filledStats ? String(filledStats.numbers) : undefined,
    min:
      numeric && typeof numeric.min === 'number' ? (texts?.min ?? fmtNum(numeric.min)) : undefined,
    max:
      numeric && typeof numeric.max === 'number' ? (texts?.max ?? fmtNum(numeric.max)) : undefined,
    sum: numeric ? (texts?.sum ?? fmtNum(numeric.sum)) : undefined,
    zoom: `${Math.round(zoom * 100)}%`,
  };

  if (!host) return null;

  const common = {
    host,
    sheet,
    onClose: () => {
      setDialog(null);
      focusInput();
    },
    onDone: refreshInfo,
    fail,
  };

  /** Goes to a pivot table just made, with a chart of it for a PivotChart. */
  const showPivot = async (at: number, index: number, chart = false) => {
    try {
      const list = await host.exec<PivotInfo[]>({ cmd: 'pivots', sheet: at });
      const p = list?.[index];
      setSheet(at);
      setPivotPanel(true);
      if (p) setSelection(single({ row: p.location.r0, col: p.location.c0 }));
      setStatus(t('sheetEditor.pivot.created'));
      if (!chart) return;
      const done = await exec<{ index: number }>({ cmd: 'pivotChart', sheet: at, index });
      if (done) {
        // The sheet shown is another one than when the dialog was opened.
        setShapeAt({ key: `${loadSeq}:${at}`, list: [~done.index] });
        setStatus(t('sheetEditor.pivot.chartInserted'));
      }
    } catch (e) {
      fail(e);
    }
  };

  /** The dialog steps aside until cells are picked; the selection it was opened for comes back. */
  const pickRange = (name: string, text: string, relative = false) =>
    new Promise<string | null>((resolve) => {
      const before = { sheet, selection, extra };
      setRangeRequest({
        name,
        text,
        home: sheet,
        relative,
        done: (got) => {
          setRangeRequest(null);
          setSheet(before.sheet);
          setSelection(before.selection);
          setExtra(before.extra);
          resolve(got);
        },
      });
    });

  const menuItems = (kind: string): MenuItem[] => {
    switch (kind) {
      case 'borders':
        return [
          ...Object.keys(BORDER_MENU).map((p) => ({ id: p, label: t(`sheetEditor.border.${p}`) })),
          { id: 'more', label: t('sheetEditor.border.more') },
        ];
      case 'orientation':
        return [
          ...Object.keys(ORIENTATIONS).map((id) => ({
            id,
            label: t(`sheetEditor.orientation.${id}`),
          })),
          { id: 'more', label: t('sheetEditor.orientation.more') },
        ];
      case 'styles':
        return presets.cellStyles.map((n) => {
          const [bg, fg, b] = STYLE_PREVIEW[n] ?? ['FFFFFF', '000000', false];
          return {
            id: n,
            label: t(`sheetEditor.cellStyle.${n.replace(/\s/g, '')}`),
            live: { cmd: 'cellStyle', sheet, range: toRange(r), name: n },
            preview: (
              <span
                className={styles.stylePreview}
                style={{ background: `#${bg}`, color: `#${fg}`, fontWeight: b ? 700 : 400 }}
              >
                Aa
              </span>
            ),
          };
        });
      case 'numFmt':
        return presets.numberFormats.map((p) => ({
          id: p.code,
          label: t(`sheetEditor.numFmt.${p.id}`),
        }));
      case 'chart':
        return [
          ...CHART_TYPES.map((k) => ({ id: k, label: t(`sheetEditor.chart.types.${k}`) })),
          ...templateMenuItems(t),
        ];
      default:
        return [];
    }
  };
  /** Inserts a chart of `kind` over the selection and selects it (recommended charts). */
  const insertChartKind = (kind: string) => {
    setQuickOpen(false);
    void exec<{ index: number }>({
      cmd: 'insertChart',
      sheet,
      range: toRange(r),
      kind,
      texts: layoutTexts(t),
    }).then((res) => {
      if (res) selectChart(res.index);
    });
  };
  const pickMenu = (kind: string, id: string) => {
    if (kind === 'orientation') {
      if (id === 'more') {
        setDialog({ kind: 'format', tab: 'alignment' });
        return;
      }
      // The same choice again goes back to horizontal text.
      const rotation = shownRotation(ORIENTATIONS[id] ?? 0, rtl);
      void formatSel({ rotation: fmt?.rotation === rotation ? 0 : rotation });
      focusInput();
      return;
    }
    const range = toRange(r);
    if (kind === 'borders') {
      if (id === 'more') {
        setDialog({ kind: 'format', tab: 'border' });
        return;
      }
      setLast({ border: id });
      void applyBorder(id);
    } else if (kind === 'styles') void exec({ cmd: 'cellStyle', sheet, range, name: id });
    else if (kind === 'numFmt') void formatSel({ numFmt: id });
    else if (kind === 'chart') {
      // A saved chart template inserts its type with its formatting.
      const template = templateOfItem(id);
      void exec<{ index: number }>({
        cmd: 'insertChart',
        sheet,
        range,
        kind: template?.kind ?? id,
        // The placeholder title of a new chart, the titles of a template.
        texts: layoutTexts(t),
        ...(template ? { template } : {}),
      }).then((res) => {
        if (res) selectChart(res.index);
      });
    }
    focusInput();
  };

  return (
    <SheetRoot
      colors={themeColors}
      fonts={fonts}
      themeFonts={themeFonts}
      showCells={showCells}
      app="sheet"
      mode={theme}
      // `bo-root`: the shared theme rules (focus ring of every control, WCAG 2.4.7) apply here too.
      className={`bo-root ${styles.root}`}
      data-theme={theme}
      data-app="sheet"
      data-load-seq={loadSeq}
      aria-busy={loading}
      onKeyDown={onShellKey}
      onMouseDownCapture={() => {
        opening.cancel();
        shapeKeys.current = null;
      }}
    >
      <TitleBar
        app="sheet"
        appName={t('app.sheet')}
        docName={grouped.length > 1 ? t('sheetEditor.groupTitle', { name: fileName }) : fileName}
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
                shownTabs,
                scriptBindings.quickAccess.map((sc) => ({
                  id: `script.run.${sc.id}`,
                  icon: 'script.run',
                  label: t('script.runBound', { name: sc.name }),
                  shortcut: sc.shortcut,
                  enabled: !!info,
                  onSelect: () => run(`script.run.${sc.id}`),
                })),
              )
        }
      />
      <CommandSearch
        tabs={searchTabs}
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        labels={{
          title: t('commandSearch.title'),
          placeholder: t('commandSearch.placeholder'),
          noResults: t('commandSearch.noResults'),
        }}
      />
      <Ribbon
        tabs={shownTabs}
        labels={ribbonLabels(t)}
        onFocusReleased={focusInput}
        autoActivate={AUTO_CONTEXTS}
        fileMenu={{
          label: t('ribbon.tabs.file'),
          open: backstage,
          onOpen: () => openFileScreen(),
        }}
        {...ribbonCustom.ribbonProps()}
      />
      {ribbonCustom.below && (
        <QuickAccessBar
          below
          label={ribbonCustom.qatLabel}
          items={ribbonCustom.quickAccess(shownTabs)}
        />
      )}
      <FileBackstage
        app="sheet"
        open={backstage}
        onClose={closeBackstage}
        commands={backstageCommands}
        hasDocument={!!info}
        fileName={fileName}
        variant={info?.variant}
        macros={info?.macros}
        properties={docProperties}
        check={{
          inspect: async () => host?.exec<InspectReport>({ cmd: 'inspect' }) ?? null,
          open: (tab) => setDialog({ kind: 'checkDocument', tab }),
        }}
        copies={recovery.copies}
        shell={platform.shell}
        openPath={
          platform.files.openPath
            ? (path) =>
                void platform.files.openPath?.(path).then(
                  async (f) => {
                    if (await leave.mayLeave()) await openFile(f);
                  },
                  (e: unknown) => fail(e),
                )
            : undefined
        }
        odf={organizationOdf(platform.policy, 'sheet')}
        onSaveAs={(ext) => void saveAsTypeChosen(ext)}
        initialPage={filePage}
        place={place}
        onTemplate={(id, name) => void startFromTemplate(id, name).catch(fail)}
        printPage={
          host?.printPdf &&
          host.printPreview && (
            <PrintPanel
              app="sheet"
              revision={revision}
              layout={
                <PrintLayout
                  host={host}
                  sheet={sheet}
                  revision={revision}
                  exec={exec}
                  onMore={openPageSetup}
                />
              }
              host={{
                printPdf: host.printPdf.bind(host),
                printPreview: host.printPreview.bind(host),
                getGlyphOutlines: host.getGlyphOutlines.bind(host),
              }}
              initial={{
                sheet: {
                  scope: 'active',
                  sheets: [sheet],
                  selection: `${colName(r.c0)}${r.r0 + 1}:${colName(r.c1)}${r.r1 + 1}`,
                },
              }}
              service={platform.print}
              margins={printMargins}
              onPrinted={() => notePrinted(docProperties)}
              title={fileName.replace(/\.(xlsx|xlsm|csv)$/i, '') || t('sheetEditor.untitled')}
              onClose={closeBackstage}
              setup={{ label: t('commands.layout.pageSetup'), onOpen: openPageSetup }}
              fail={fail}
            />
          )
        }
        advancedOptions={
          <>
            <EditOptions />
            {systemSeparators && <SeparatorOptions system={systemSeparators} />}
          </>
        }
      />
      {sheetViews.state?.own && (
        <div className={styles.macroBar} role="status" data-testid="own-view-bar">
          <span>{t('sheetViews.ownNotice')}</span>
          <button
            type="button"
            data-testid="own-view-leave"
            onClick={() => {
              void sheetViews.toggleOwn();
              focusInput();
            }}
          >
            {t('sheetViews.ownLeave')}
          </button>
        </div>
      )}
      {signedNotice && (
        <div className={styles.macroBar} role="status" data-testid="signed-notice">
          <span>{t('sign.signedFile')}</span>
          <button
            type="button"
            onClick={() => {
              setSignedNotice(false);
              focusInput();
            }}
          >
            {t('security.dismiss')}
          </button>
        </div>
      )}
      {lostNotice.length > 0 && (
        <div className={styles.macroBar} role="status" data-testid="lost-notice">
          <span>{t('legacy.lost.notice', { parts: lostNames(lostNotice) })}</span>
          <button
            type="button"
            onClick={() => {
              setLostNotice([]);
              // The button goes away: the keys go to the cells again.
              focusInput();
            }}
          >
            {t('security.dismiss')}
          </button>
        </div>
      )}
      {legacyNotice > 0 && (
        <div className={styles.macroBar} role="status" data-testid="legacy-notice">
          <span>{t('legacy.sheetConverted', { count: legacyNotice })}</span>
          <button
            type="button"
            onClick={() => {
              setLegacyNotice(0);
              run('edit.undo');
            }}
          >
            {t('legacy.undo')}
          </button>
          <button
            type="button"
            onClick={() => {
              setLegacyNotice(0);
              focusInput();
            }}
          >
            {t('security.dismiss')}
          </button>
        </div>
      )}
      <div className={styles.formulaBar} hidden={!barShown}>
        <div className={styles.nameField}>
          <input
            className={styles.nameBox}
            aria-label={t('sheetEditor.nameBox')}
            defaultValue={boxName}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                e.preventDefault();
                void onNameBox(e.currentTarget.value);
              } else if (e.key === 'Escape') {
                e.preventDefault();
                e.currentTarget.value = boxName;
                focusInput();
              }
            }}
            onFocus={(e) => e.currentTarget.select()}
            onBlur={(e) => {
              e.currentTarget.value = boxName;
            }}
            ref={(el) => {
              // Uncontrolled typing, controlled display when not focused.
              if (el && document.activeElement !== el) el.value = boxName;
            }}
          />
          <NameList host={windowHidden ? null : host} t={t} onPick={(n) => void onNameBox(n)} />
        </div>
        <div className={styles.barButtons}>
          <button
            type="button"
            data-testid="formula-cancel"
            title={t('sheetEditor.cancelEntry')}
            aria-label={t('sheetEditor.cancelEntry')}
            disabled={!edit}
            onMouseDown={(e) => e.preventDefault()}
            onClick={cancelEdit}
          >
            <X size={15} aria-hidden="true" />
          </button>
          <button
            type="button"
            data-testid="formula-enter"
            title={t('sheetEditor.enterEntry')}
            aria-label={t('sheetEditor.enterEntry')}
            disabled={!edit}
            onMouseDown={(e) => e.preventDefault()}
            // The cell stays the active one.
            onClick={() => edit && void commit(single(edit.pos), true)}
          >
            <Check size={15} aria-hidden="true" />
          </button>
          <button
            type="button"
            data-testid="formula-insert-function"
            title={`${t('sheetEditor.insertFn')} (Shift+F3)`}
            aria-label={t('sheetEditor.insertFn')}
            disabled={windowHidden}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => run('formula.insertFunction')}
          >
            <span className={styles.fx} aria-hidden="true">
              fx
            </span>
          </button>
        </div>
        <textarea
          className={styles.formulaInput}
          ref={barRef}
          rows={barExpanded ? 4 : 1}
          data-expanded={barExpanded || undefined}
          aria-label={t('sheetEditor.formulaBar')}
          // A text box holds line feeds only: with the carriage returns of a file, leaving it
          // would look like typing.
          value={fnArgs ? fnText : object !== null && !edit ? '' : barText.replace(/\r\n?/g, '\n')}
          readOnly={object !== null && !edit}
          disabled={windowHidden}
          spellCheck={false}
          onFocus={() => {
            if (object !== null && !edit) return;
            lastInput.current = 'bar';
            if (edit) return;
            const { row, col } = selection.active;
            const shown = barCell.current;
            if (shown?.sheet === sheet && shown.row === row && shown.col === col)
              setEdit({ pos: selection.active, text: barText, inPlace: true, sheet, opened: true });
            // The bar still shows the cell selected before.
            else void startEdit(true);
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionEnd ?? 0)}
          onChange={(e) => {
            const el = e.currentTarget;
            if (inputRef.current) inputRef.current.value = el.value;
            onInput(el.value, el, (e.nativeEvent as InputEvent).inputType);
            setEdit((cur) => cur && { ...cur, inPlace: true });
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            sheetMenu.open({ x: e.clientX, y: e.clientY, context: 'formulaBar' });
          }}
          onKeyDown={(e) => {
            if (composing.current || e.nativeEvent.isComposing) return;
            if (opening.hold(e)) return;
            if (!edit && e.key === 'Escape') return;
            onEditKey(e);
          }}
        />
        <button
          type="button"
          className={styles.barExpand}
          data-testid="formula-bar-expand"
          aria-label={t(
            barExpanded ? 'sheetEditor.collapseFormulaBar' : 'sheetEditor.expandFormulaBar',
          )}
          title={`${t(barExpanded ? 'sheetEditor.collapseFormulaBar' : 'sheetEditor.expandFormulaBar')} (Ctrl+Shift+U)`}
          aria-expanded={barExpanded}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => setBarExpanded((x) => !x)}
        >
          {barExpanded ? '▴' : '▾'}
        </button>
      </div>
      {recovery.bar}
      {macroBanner && (
        <MacroBanner
          inline
          onView={showMacros}
          signatureDropped={!!info?.vbaSignatureDropped}
          onDismiss={() => setMacroBanner(false)}
        />
      )}
      {pdfOptions && (
        <PdfExportDialog
          app="sheet"
          onClose={() => setPdfOptions(false)}
          onExport={(c) => {
            void (async () => {
              try {
                // The choices hold for one export; plain PDF afterwards.
                const { pdfa, tagged, bookmarks } = c;
                await host.exec({ cmd: 'setPdfExport', pdfa, tagged, bookmarks });
                let pdf: Uint8Array;
                try {
                  pdf = await host.exportPdf();
                } finally {
                  await host.exec({ cmd: 'setPdfExport' });
                }
                const base =
                  fileName.replace(/\.(xlsx|xlsm|xltx|xltm|csv)$/i, '') ||
                  t('sheetEditor.untitled');
                await platform.files.saveFile(pdf, `${base}.pdf`, 'application/pdf');
              } catch (e) {
                fail(e);
              }
            })();
          }}
        />
      )}
      <SaveAsTypeDialog
        open={saveAsType}
        app="sheet"
        current={info?.variant}
        macros={info?.macros}
        odf={organizationOdf(platform.policy, 'sheet')}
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
      <FileProtectionUi
        app="sheet"
        p={protection}
        name={fileName}
        sheet={sheet}
        selectionRef={rangeA1(rangeOf(selection))}
      />
      <div
        className={`${styles.workArea} ${windowHidden ? styles.windowHidden : ''}`}
        data-testid="sheet-work-area"
      >
        {viewMode === 'pageLayout' && host && (
          <div className={styles.splitWrap} data-split={split?.orientation}>
            {[false, true].map((second) => {
              if (second && !split) return null;
              const pane = (
                <PageLayoutView
                  host={host}
                  sheet={sheet}
                  revision={revision}
                  zoom={zoom}
                  exec={exec}
                  onCell={(row, col, extend, x) => {
                    if (!extend && onPageDrill(row, col, x)) {
                      void drill({ row, col }, 'toggle');
                      return;
                    }
                    // A click on another cell ends the edit on the page (Enter mode).
                    if (edit) void commit(single({ row, col }));
                    else if (extend) setSelection((s) => ({ ...s, focus: { row, col } }));
                    else setSelection(single(shownCell({ row, col }, merges)));
                  }}
                  onHeading={(rows, index, extend) => {
                    const at = rows ? { row: index, col: 0 } : { row: 0, col: index };
                    const s = extend ? extendTo(selection, at) : single(at);
                    const whole = rows ? wholeRows(s) : wholeColumns(s);
                    if (edit) void commit(whole);
                    else setSelection(whole);
                  }}
                  onCellDouble={(row, col, x) => {
                    if (onPageDrill(row, col, x)) return;
                    // Double-click edits the cell in place, on the page.
                    const pos = shownCell({ row, col }, merges);
                    setSelection(single(pos));
                    void startEdit(true, undefined, pos);
                  }}
                  {...(second
                    ? { start: split?.cell ?? selection.active }
                    : { regionRef: pageLayoutRef })}
                  ruler={rulerShown}
                  headings={headingsShown}
                  gridlines={gridlinesShown}
                  selection={pageSelection}
                  {...(pageEditor && !second ? { editor: pageEditor } : {})}
                  onKeyDown={(e) => {
                    // Keys of the cell editor on a page are its own (they bubble up to here).
                    if (e.target !== e.currentTarget || opening.hold(e)) return;
                    const c = registry.match(e);
                    if (c) {
                      e.preventDefault();
                      run(c.id);
                      return;
                    }
                    if (e.ctrlKey || e.metaKey || e.altKey || e.nativeEvent.isComposing) return;
                    // Typing on the page edits the selected cell (shown in the formula bar),
                    // F2 edits its content; arrows move the selection.
                    const arrows: Record<string, Direction> = {
                      ArrowUp: 'up',
                      ArrowDown: 'down',
                      ArrowLeft: arrowWay('left', rtl),
                      ArrowRight: arrowWay('right', rtl),
                    };
                    const dir = arrows[e.key];
                    if (dir) {
                      e.preventDefault();
                      setSelection((cur) => moveOver(cur, dir, e.shiftKey, 1, hidden, merges));
                    } else if (e.key.length === 1 || e.key === 'F2') {
                      // Typing on the page edits the selected cell in place (the editor is
                      // drawn over the cell on its page and takes the keys).
                      e.preventDefault();
                      void startEdit(true, e.key === 'F2' ? undefined : e.key);
                    }
                  }}
                  fail={fail}
                />
              );
              return (
                <Fragment key={second ? 'second' : 'pages'}>
                  {second && split && (
                    <SplitBar
                      split={split}
                      label={t('windows.splitBar')}
                      onChange={(c) => setSplit((cur) => cur && updateSplit(cur, c))}
                      onRemove={() => setSplit(null)}
                    />
                  )}
                  <div
                    className={styles.splitPane}
                    style={{
                      flex: `${second ? 1 - (split?.ratio ?? 0) : (split?.ratio ?? 1)} 1 0`,
                    }}
                  >
                    {pane}
                  </div>
                </Fragment>
              );
            })}
          </div>
        )}
        {viewMode !== 'pageLayout' && outlineShown && summary?.outline && (
          <OutlineBar
            outline={summary.outline}
            geometry={grid?.g ?? null}
            scale={grid?.scale ?? scale}
            width={size.w}
            height={size.h}
            onLevel={(rows, level) => void exec({ cmd: 'outlineShowLevel', sheet, rows, level })}
            onToggle={(rows, g) =>
              void exec({
                cmd: 'outlineDetail',
                sheet,
                rows,
                at: g.summary ?? g.first,
                show: g.collapsed,
              })
            }
          />
        )}
        <div
          className={styles.splitWrap}
          data-split={split?.orientation}
          data-rtl={rtl || undefined}
          hidden={viewMode === 'pageLayout'}
          style={
            outlineSize.left + outlineSize.top > 0
              ? {
                  [rtl ? 'marginRight' : 'marginLeft']: outlineSize.left,
                  marginTop: outlineSize.top,
                }
              : undefined
          }
        >
          <div
            className={styles.scroller}
            data-rtl={rtl || undefined}
            ref={scrollerRef}
            style={split ? { flex: `${split.ratio} 1 0` } : undefined}
            onScroll={(e) => {
              const el = e.currentTarget;
              setScroll({ x: scrolledX(el) / scale, y: el.scrollTop / scale });
            }}
          >
            <div className={styles.sticky} style={rtl ? { width: size.w } : undefined}>
              <canvas
                ref={canvasRef}
                aria-hidden="true"
                data-testid="sheet-canvas"
                style={{ cursor }}
                onMouseDown={(e) => void onMouseDown(e)}
                onContextMenu={(e) => void onGridContextMenu(e)}
                onMouseMove={(e) => void onMouseMove(e)}
                onDoubleClick={(e) => void onDoubleClick(e)}
              />
              {/* Selection layer (headers, shading, border, fill handle), same frame as the click. */}
              <canvas
                ref={overlayRef}
                aria-hidden="true"
                data-testid="sheet-overlay"
                className={styles.gridOverlay}
              />
              {sizeTip && (
                <div
                  className={styles.sizeTip}
                  data-testid="resize-tip"
                  role="status"
                  style={{ left: sizeTip.x, top: Math.max(0, sizeTip.y) }}
                >
                  {sizeTip.text}
                </div>
              )}
              {/* The grid for screen readers (the canvas is pixels; WCAG 1.3.1 / 4.1.2). */}
              <SheetA11y
                host={host}
                sheet={sheet}
                view={view}
                active={selection.active}
                fmt={fmt}
                revision={revision}
                label={t('sheetEditor.grid')}
                rows={(summary?.lastRow ?? -1) + 1 || undefined}
                cols={(summary?.lastCol ?? -1) + 1 || undefined}
              />
              {cellsPicked &&
                extra.length > 0 &&
                extraRects.map((x, i) => (
                  <div
                    key={i}
                    className={styles.selectionExtra}
                    data-testid="selection-extra"
                    style={{ left: x.x, top: x.y, width: x.w, height: x.h }}
                  />
                ))}
              <InvalidCircles rects={circlesOn === sheet ? circleRects : []} />
              {viewMode === 'pageBreakPreview' && host && (
                <PageBreakOverlay
                  host={host}
                  view={view}
                  revision={revision}
                  scale={scale}
                  width={size.w}
                  height={size.h}
                  frozen={{ rows: summary?.frozenRows ?? 0, cols: summary?.frozenCols ?? 0 }}
                  onMove={(m) =>
                    void exec<{ scale: number | null }>({
                      cmd: 'movePageBreak',
                      sheet,
                      ...m,
                    }).then((r) => r?.scale && setStatus(t('sheetViews.scaled', { pct: r.scale })))
                  }
                  onAreas={(areas) => void exec({ cmd: 'setPageSetup', sheet, printAreas: areas })}
                />
              )}
              {audit.arrows.length > 0 && (
                <TraceArrowsOverlay
                  host={host}
                  view={view}
                  arrows={audit.arrows}
                  toScreen={px}
                  width={size.w}
                  height={size.h}
                />
              )}
              {host && (
                <NotesLayer
                  host={host}
                  view={view}
                  revision={revision}
                  scale={scale}
                  headers={headers}
                  toScreen={px}
                  threads={threads}
                  author={platform.auth?.user?.name ?? ''}
                  link={notesLink}
                  exec={exec}
                  onDone={focusInput}
                />
              )}
              {host && (
                <ErrorMarks
                  host={host}
                  view={view}
                  revision={revision}
                  rules={audit.rules}
                  toScreen={px}
                  active={selection.active}
                  onDone={refreshInfo}
                  onEdit={() => void startEdit(true)}
                  onEvaluate={(row, col) =>
                    setAuditDialog({ kind: 'evaluate', cell: { sheet, row, col } })
                  }
                  onOptions={() => setAuditDialog({ kind: 'errors' })}
                  fail={fail}
                />
              )}
              <PeerSelections boxes={peerBoxes} />
              {selRect && cellsPicked && headers && (
                <>
                  {/* The headers of the selected columns and rows are highlighted. */}
                  <div
                    className={styles.headerMarkCols}
                    data-testid="header-mark-cols"
                    style={{
                      ...(rtl
                        ? {
                            left: selRect.x,
                            width: Math.max(
                              0,
                              Math.min(size.w - headers.w, selRect.x + selRect.w) - selRect.x,
                            ),
                          }
                        : {
                            left: Math.max(headers.w, selRect.x),
                            width: Math.max(
                              0,
                              selRect.x + selRect.w - Math.max(headers.w, selRect.x),
                            ),
                          }),
                      top: 0,
                      height: headers.h,
                    }}
                  />
                  <div
                    className={styles.headerMarkRows}
                    data-testid="header-mark-rows"
                    style={{
                      left: rtl ? size.w - headers.w : 0,
                      top: Math.max(headers.h, selRect.y),
                      width: headers.w,
                      height: Math.max(0, selRect.y + selRect.h - Math.max(headers.h, selRect.y)),
                    }}
                  />
                </>
              )}
              {selRect && cellsPicked && !info?.sheets[sheet]?.noCells && (
                <div
                  className={painter ? styles.selectionPainter : styles.selection}
                  style={{ left: selRect.x, top: selRect.y, width: selRect.w, height: selRect.h }}
                >
                  {!edit && (
                    <div
                      className={styles.fillHandle}
                      data-testid="fill-handle"
                      title={t('sheetEditor.fillHandle')}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        drag.current = { kind: 'fill', source: rangeOf(selection) };
                      }}
                      onDoubleClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        void fillDownToData();
                      }}
                    />
                  )}
                </div>
              )}
              {selRect && cellsPicked && !edit && (r.r0 !== r.r1 || r.c0 !== r.c1) && (
                <QuickAnalysis
                  sheet={sheet}
                  range={toRange(r)}
                  anchor={{ x: selRect.x + selRect.w, y: selRect.y + selRect.h }}
                  exec={exec}
                  query={query}
                  insertChart={insertChartKind}
                  runCommand={(id) => run(id)}
                  onNotice={setStatus}
                  open={quickOpen}
                  onOpenChange={setQuickOpen}
                />
              )}
              {smartArt !== null && smartBox && smartInfo && (
                <div
                  className={styles.chartSelection}
                  data-testid="smartart-selection"
                  style={{
                    left: smartBox.x,
                    top: smartBox.y,
                    width: smartBox.w,
                    height: smartBox.h,
                  }}
                >
                  {!smartPreview && smartNodeBox && (
                    <SmartArtSelection
                      frame={null}
                      nodeIndex={smartNode}
                      node={{
                        left: smartNodeBox.x * smartBox.w,
                        top: smartNodeBox.y * smartBox.h,
                        width: smartNodeBox.w * smartBox.w,
                        height: smartNodeBox.h * smartBox.h,
                      }}
                    />
                  )}
                  {smartPreview && (
                    <SmartArtLivePreview
                      svg={smartPreview}
                      style={{ left: 0, top: 0, width: '100%', height: '100%' }}
                    />
                  )}
                  <SmartArtPaneToggle
                    open={smartPane}
                    label={t('slideEditor.smartart.pane.toggle')}
                    style={{ left: 0, top: '50%' }}
                    onToggle={() => setSmartPane((v) => !v)}
                  />
                  <div
                    className={styles.chartHandle}
                    data-testid="smartart-resize"
                    title={t('sheetEditor.chart.resize')}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      drag.current = {
                        kind: 'frame',
                        index: smartArt,
                        resize: true,
                        start: { row: smartInfo.to[0], col: smartInfo.to[1] },
                        from: smartInfo.from,
                        to: smartInfo.to,
                      };
                    }}
                  />
                </div>
              )}
              {drawing.layer}
              {shapeSel.frame}
              {objectPick.frame}
              {shapeArmed && (
                <ShapeDrawing
                  shape={shapeArmed}
                  scale={scale}
                  size={size}
                  label={t('sheetEditor.shapeTools.draw')}
                  onDone={(rect) => {
                    const drawn = shapeArmed;
                    setShapeArmed(null);
                    if (!rect) return focusInput();
                    void exec<{ index: number }>({
                      cmd: 'putDrawing',
                      sheet,
                      rect,
                      view: {
                        scrollX: view.scrollX,
                        scrollY: view.scrollY,
                        width: view.width,
                        height: view.height,
                      },
                      shape: drawn,
                      name: shapeLabel(t, drawn),
                    }).then((r) => {
                      if (r) selectShapes([r.index]);
                      focusInput();
                    });
                  }}
                />
              )}
              {host && shape !== null && shapeTyping && shapeSel.box && (
                <ShapeTextEditor
                  key={`${shapeKey}:${shape}`}
                  handle={shapeText}
                  open={shapeOpen === `${shapeKey}:${shape}`}
                  onOpened={() => setShapeOpen(null)}
                  onReady={() => playShapeKeys(() => shapeText.current?.box() ?? null)}
                  host={host}
                  sheet={sheet}
                  index={shape}
                  revision={revision}
                  box={shapeSel.box}
                  scale={scale}
                  label={t('sheetEditor.shapeText', { name: shapeSel.name ?? '' })}
                  onKey={onKeyDown}
                  onShortcut={(e) => {
                    // Saving and printing take the text with them; the rest is the text's.
                    const id = registry.match(e)?.id;
                    return id?.startsWith('file.') ? () => void run(id) : null;
                  }}
                  onChanged={refreshInfo}
                  fail={fail}
                />
              )}
              {equation.shown && shapeSel.box && (
                <EquationOverlay
                  equation={equation}
                  shown={equation.shown}
                  box={shapeSel.box}
                  scale={scale}
                  label={t('sheetEditor.equationText')}
                  onLeave={focusInput}
                  onShortcut={(e) => {
                    const id = registry.match(e)?.id;
                    if (id?.startsWith('file.')) run(id);
                    return !!id?.startsWith('file.');
                  }}
                />
              )}
              {timelines.map(({ info, rect }) => (
                <TimelineFrame
                  key={`t${info.index}`}
                  info={info}
                  rect={rect}
                  layer={layers.get(`timeline${info.index}`)}
                  selected={frameSel?.kind === 'timeline' && frameSel.index === info.index}
                  editable
                  onSelect={() => setFrameSel({ kind: 'timeline', index: info.index })}
                  onDragStart={(e, resize) => void frameDrag.current(e, 'timeline', info, resize)}
                  onSettings={() =>
                    setDialog({ kind: 'frameOptions', frames: 'timeline', index: info.index })
                  }
                  onDelete={() => void deleteFrame('timeline', info.index)}
                  onRange={(start, end) =>
                    void exec({ cmd: 'timelineSelect', sheet, index: info.index, start, end })
                  }
                  onClear={() => void exec({ cmd: 'timelineSelect', sheet, index: info.index })}
                  onLevel={(level) =>
                    void exec({ cmd: 'timelineOptions', sheet, index: info.index, level })
                  }
                  onScroll={(day) =>
                    void exec({
                      cmd: 'timelineScroll',
                      sheet,
                      index: info.index,
                      ...(day === null ? {} : { day }),
                    })
                  }
                />
              ))}
              {slicers.map(({ info, rect }) => (
                <SlicerFrame
                  key={info.index}
                  info={info}
                  rect={rect}
                  layer={layers.get(`slicer${info.index}`)}
                  selected={frameSel?.kind === 'slicer' && frameSel.index === info.index}
                  editable
                  onSelect={() => setFrameSel({ kind: 'slicer', index: info.index })}
                  onDragStart={(e, resize) => void frameDrag.current(e, 'slicer', info, resize)}
                  onSettings={() =>
                    setDialog({ kind: 'frameOptions', frames: 'slicer', index: info.index })
                  }
                  onDelete={() => void deleteFrame('slicer', info.index)}
                  onChoose={(items) => chooseSlicerItems(info, items)}
                  onClear={() =>
                    void exec({ cmd: 'slicerSelect', sheet, index: info.index, items: [] })
                  }
                />
              ))}
              {chart !== null && chartBox && chartPivot && host && (
                <PivotChartFilters
                  pivot={chartPivot.info}
                  rect={chartBox}
                  onApply={async (field, hidden) => {
                    await host.exec({
                      cmd: 'pivotFieldItems',
                      sheet: chartPivot.sheet,
                      index: chartPivot.info.index,
                      field,
                      hidden,
                      labels: pivotLabels,
                    });
                    await refreshInfo();
                  }}
                />
              )}
              <TableAutoBar last={tables?.lastAuto ?? null} run={run} />
              {host && (
                <FormControlLayer
                  host={host}
                  sheet={sheet}
                  view={view}
                  scale={scale}
                  revision={revision}
                  exec={exec}
                  selected={formSel}
                  onSelect={setFormSel}
                  onFormat={setFormDialog}
                  onNotice={setStatus}
                  onList={setFormList}
                />
              )}
              {fillRect && (
                <div
                  className={styles.fillPreview}
                  data-testid="fill-preview"
                  style={{
                    left: fillRect.x,
                    top: fillRect.y,
                    width: fillRect.w,
                    height: fillRect.h,
                  }}
                />
              )}
              {guide && (
                <div
                  className={guide.x !== undefined ? styles.guideV : styles.guideH}
                  style={guide.x !== undefined ? { left: guide.x } : { top: guide.y }}
                />
              )}
              {dvList && activeRect && !edit && (
                <button
                  type="button"
                  className={styles.dvButton}
                  data-testid="dv-button"
                  aria-label={t('sheetEditor.dv.choose')}
                  style={{
                    ...(rtl
                      ? { right: size.w - activeRect.x + 1 }
                      : { left: activeRect.x + activeRect.w + 1 }),
                    top: activeRect.y,
                    height: activeRect.h,
                  }}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    setPick((p) => (p ? null : { items: dvList, index: 0 }));
                  }}
                >
                  ▾
                </button>
              )}
              {prompt && activeRect && !pick && (
                <InputMessage
                  title={prompt.title}
                  text={prompt.text}
                  at={{
                    ...(rtl
                      ? { right: size.w - activeRect.x - activeRect.w / 2 }
                      : { left: activeRect.x + activeRect.w / 2 }),
                    top: activeRect.y + activeRect.h + 4,
                  }}
                />
              )}
              {pick && activeRect && (
                <div
                  className={styles.dvList}
                  role="listbox"
                  data-testid="dv-list"
                  style={{
                    left: activeRect.x,
                    top: activeRect.y + activeRect.h + 1,
                    minWidth: activeRect.w,
                  }}
                >
                  {pick.items.map((v, i) => (
                    <button
                      key={v}
                      type="button"
                      role="option"
                      aria-selected={i === pick.index}
                      className={styles.menuItem}
                      data-current={i === pick.index || undefined}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        setPick(null);
                        choosePick(v);
                      }}
                    >
                      {v}
                    </button>
                  ))}
                </div>
              )}
              {copyMark?.sheet === sheet &&
                copyBoxes.map(
                  (b, i) =>
                    b && (
                      <div
                        key={i}
                        className={styles.copyMark}
                        data-testid="copy-mark"
                        style={{ left: b.x, top: b.y, width: b.w, height: b.h }}
                      />
                    ),
                )}
              {shownFlash && grid && (
                <div aria-hidden="true" data-testid="flash-fill-hint">
                  {shownFlash.cells
                    .filter(([i]) =>
                      (shownFlash.across ? grid.g.cols : grid.g.rows).some(
                        (p) => i >= p.min && i <= p.max,
                      ),
                    )
                    .slice(0, FLASH_HINT_SHOWN)
                    .map(([i, text]) => {
                      const r = shownFlash.across ? shownFlash.row : i;
                      const c = shownFlash.across ? i : shownFlash.col;
                      const b = localBox({ r0: r, c0: c, r1: r, c1: c });
                      return (
                        b && (
                          <div
                            key={i}
                            className={styles.flashHint}
                            data-row={r}
                            data-col={c}
                            style={{
                              left: b.x,
                              top: b.y,
                              width: b.w,
                              height: b.h,
                              lineHeight: `${Math.max(1, b.h - 1)}px`,
                              fontSize: 11 * scale,
                            }}
                          >
                            {text}
                          </div>
                        )
                      );
                    })}
                </div>
              )}
              {edit &&
                shownRefBoxes.map((b, i) => (
                  <div
                    key={i}
                    className={styles.refBox}
                    data-testid="ref-box"
                    data-color={b.color}
                    style={{ left: b.x, top: b.y, width: b.w, height: b.h, borderColor: b.color }}
                  />
                ))}
              {editHere && edit && activeRect && editorRefs.length > 0 && (
                <div
                  className={styles.cellEditorMirror}
                  aria-hidden="true"
                  data-testid="cell-editor-mirror"
                  style={{
                    left: activeRect.x,
                    top: activeRect.y,
                    minWidth: activeRect.w,
                    lineHeight: `${Math.max(1, activeRect.h - 4)}px`,
                    fontSize: 11 * scale,
                  }}
                >
                  {mirrorParts(edit.text, editorRefs).map((p, i) =>
                    p.color ? (
                      <span key={i} style={{ color: p.color }} data-ref-color={p.color}>
                        {p.text}
                      </span>
                    ) : (
                      <span key={i}>{p.text}</span>
                    ),
                  )}
                </div>
              )}
              {editHere && activeRect && fnPick && fnPick.items.length > 0 && (
                <div
                  className={styles.fnList}
                  role="listbox"
                  aria-label={t('sheetEditor.functionList')}
                  data-testid="function-list"
                  style={{
                    left: activeRect.x,
                    top: activeRect.y + activeRect.h * editLines + 2,
                  }}
                >
                  {fnPick.items.map((n, i) => (
                    <div
                      key={n}
                      role="option"
                      aria-selected={i === fnPick.index}
                      data-current={i === fnPick.index || undefined}
                      className={styles.fnItem}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        acceptFunction(n);
                      }}
                    >
                      {n}
                    </div>
                  ))}
                </div>
              )}
              {editHere && activeRect && hint && !(fnPick && fnPick.items.length > 0) && (
                <div
                  className={styles.argHint}
                  role="tooltip"
                  data-testid="argument-hint"
                  style={{
                    left: activeRect.x,
                    top: activeRect.y + activeRect.h * editLines + 2,
                  }}
                >
                  {hint.name}(
                  {hint.args.map((a, i) => (
                    <span key={i}>
                      {i > 0 ? ', ' : ''}
                      {a.current ? <b data-testid="argument-current">{a.text}</b> : a.text}
                    </span>
                  ))}
                  )
                </div>
              )}
              {!pageEditing && (
                <textarea
                  ref={inputRef}
                  data-grid-input
                  rows={1}
                  className={editHere ? styles.cellEditorActive : styles.cellEditor}
                  data-coloured={editorRefs.length > 0 || undefined}
                  onFocus={() => {
                    lastInput.current = 'cell';
                  }}
                  aria-label={t('sheetEditor.cellEditor')}
                  style={
                    activeRect && edit
                      ? cellEditorLayout(activeRect, edit, editLines).style
                      : activeRect
                        ? {
                            left: activeRect.x,
                            top: activeRect.y,
                            minWidth: activeRect.w,
                            height: activeRect.h,
                            fontSize: 11 * scale,
                          }
                        : { left: -9999, top: 0 }
                  }
                  autoComplete="off"
                  spellCheck={false}
                  onKeyDown={onKeyDown}
                  onSelect={(e) => setCaret(e.currentTarget.selectionEnd ?? 0)}
                  onInput={(e) =>
                    onInput(
                      e.currentTarget.value,
                      e.currentTarget,
                      (e.nativeEvent as InputEvent).inputType,
                    )
                  }
                  onCompositionStart={() => {
                    composing.current = true;
                    if (!edit && object === null)
                      setEdit({ pos: selection.active, text: '', inPlace: false, sheet });
                  }}
                  onCompositionEnd={(e) => {
                    composing.current = false;
                    onInput(e.currentTarget.value, e.currentTarget);
                  }}
                />
              )}
            </div>
            <div style={{ width: content.w * scale, height: content.h * scale }} />
          </div>
          {split && glyphs && (
            <SplitPane
              host={host}
              glyphs={glyphs}
              images={cellImages}
              sheet={sheet}
              split={split}
              rtl={rtl}
              content={content}
              revision={revision}
              selection={{ range: toRange(r), active: selection.active }}
              labels={{ pane: t('windows.splitPane'), bar: t('windows.splitBar') }}
              onChange={(c) => setSplit((cur) => cur && updateSplit(cur, c))}
              onRemove={() => setSplit(null)}
              onSelect={(cell, extend) => {
                setExtra([]);
                clearShape();
                setSelection(extend ? extendTo(selection, cell) : single(shownCell(cell, merges)));
                focusInput();
              }}
              fail={fail}
            />
          )}
        </div>
        {fillUi && fillUi.sel === position && !edit && (
          <PasteOptionsButton
            key={fillUi.n}
            testId="autofill-options"
            label={t('sheetEditor.autoFill.button')}
            anchor={() => {
              const c = canvasRef.current?.getBoundingClientRect();
              return c && selRect
                ? { x: c.left + selRect.x + selRect.w, y: c.top + selRect.y + selRect.h }
                : null;
            }}
            options={(['copy', 'series', 'formats', 'values'] as const).map((id) => ({
              id,
              label: t(`sheetEditor.autoFill.${id}`),
            }))}
            current={fillUi.mode}
            onChoose={(id) => void switchFill(id as AutoFillMode)}
          />
        )}
        <SheetClipboardUi
          paste={pasteUi && pasteUi.sel === position ? pasteUi : null}
          anchor={() => {
            const c = canvasRef.current?.getBoundingClientRect();
            return c && selRect
              ? { x: c.left + selRect.x + selRect.w, y: c.top + selRect.y + selRect.h }
              : null;
          }}
          onChoose={(choice) => void switchPaste(choice).then(focusInput)}
          panel={clipPanel}
          onPasteItem={(item) => void pasteItem(item).then(focusInput)}
          onClosePanel={() => {
            setClipPanel(false);
            focusInput();
          }}
        />
        {equationBox && (
          <SheetEquationDialog
            box={equationBox}
            onClose={() => {
              setEquationBox(null);
              focusInput();
            }}
            onApply={(text, latex, place) => {
              if (equationBox.index === null || place === null) return putEquation(text, latex);
              void exec({
                cmd: 'setEquation',
                sheet: equationBox.sheet,
                index: equationBox.index,
                item: place,
                text,
                latex,
              });
            }}
          />
        )}
        {screenClip && (
          <ScreenClipDialog
            png={screenClip}
            onInsert={(png) => {
              setScreenClip(null);
              putPicture(png, selection.active);
            }}
            onClose={() => setScreenClip(null)}
          />
        )}
        {symbolsOpen && (
          <SymbolPanel
            fonts={[...new Set([fmt?.fontName, ...SYMBOL_FONTS].filter((f): f is string => !!f))]}
            font={fmt?.fontName}
            onInsert={(char) => insertSymbol(char)}
            onClose={() => {
              setSymbolsOpen(false);
              focusInput();
            }}
          />
        )}
        {iconsOpen && (
          <IconPanel
            onInsert={(icons) =>
              insertSheetIcons(
                (cmd) => exec(cmd),
                { sheet, row: selection.active.row, col: selection.active.col },
                icons,
              ).catch(fail)
            }
            onClose={() => {
              setIconsOpen(false);
              focusInput();
            }}
          />
        )}
        <TaskPaneHost
          placement="flex"
          layout={paneLayout}
          onLayout={setPaneLayout}
          panes={[
            ...(objectsOpen && host
              ? [
                  {
                    id: 'objects',
                    title: t('taskPane.selection.title'),
                    closeTestId: 'objects-close',
                    content: (
                      <SheetSelectionPane
                        onFocusLost={focusInput}
                        host={host}
                        sheet={sheet}
                        revision={revision}
                        isSelected={(d) =>
                          d.kind === 'shapeGroup' || d.kind === 'chart'
                            ? picks.includes(idOf(d))
                            : d.kind === 'smartArt'
                              ? smartArt === d.index
                              : frameSel?.kind === d.kind && frameSel.index === d.index
                        }
                        onSelect={(d, extend) => {
                          setSmartArt(d.kind === 'smartArt' ? d.index : null);
                          setFrameSel(
                            d.kind === 'slicer' || d.kind === 'timeline'
                              ? { kind: d.kind, index: d.index }
                              : null,
                          );
                          selectShapes(
                            d.kind !== 'shapeGroup' && d.kind !== 'chart'
                              ? []
                              : !extend
                                ? [idOf(d)]
                                : picks.includes(idOf(d))
                                  ? picks.filter((i) => i !== idOf(d))
                                  : [...picks, idOf(d)],
                          );
                        }}
                        exec={exec}
                      />
                    ),
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(trainingOpen
              ? [
                  {
                    id: 'training',
                    title: t('training.title'),
                    content: <TrainingPane commands={backstageCommands} lessons={SHEET_LESSONS} />,
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(commentsOpen
              ? [
                  {
                    id: 'comments',
                    title: commentLabels.title,
                    icon: <MessageSquareText size={14} aria-hidden />,
                    content: (
                      <CommentThreads
                        embedded
                        threads={threads.map((th) => ({ ...th, anchor: th.cell }))}
                        labels={commentLabels}
                        newAnchor={
                          threads.some(
                            (th) =>
                              th.row === selection.active.row && th.col === selection.active.col,
                          )
                            ? null
                            : `${colName(selection.active.col)}${selection.active.row + 1}`
                        }
                        searchPeople={
                          platform.people ? (q) => platform.people!.search(q) : undefined
                        }
                        onAdd={(_text, extra) =>
                          void postComment(
                            { row: selection.active.row, col: selection.active.col },
                            extra,
                          )
                        }
                        onReply={(id, _text, extra) => void postComment({ parent: id }, extra)}
                        onResolve={(id, done) =>
                          void commentCmd({ cmd: 'resolveComment', sheet, id, done })
                        }
                        onDelete={(id) => void commentCmd({ cmd: 'deleteComment', sheet, id })}
                        onSelect={(id) => {
                          const th = threads.find((x) => x.id === id);
                          if (th) setSelection(single({ row: th.row, col: th.col }));
                        }}
                        onClose={() => {
                          setCommentsOpen(false);
                          focusInput();
                        }}
                      />
                    ),
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(versionsOpen
              ? [
                  {
                    id: 'versions',
                    title: t('versions.sheetTitle'),
                    icon: <History size={14} aria-hidden />,
                    content: (
                      <SheetShowChangesPane
                        embedded
                        exec={(cmd) => exec(cmd, false)}
                        versions={platform.versions}
                        openFile={() =>
                          platform.files.openFile(['.xlsx', '.xlsm', '.xls', '.xlsb', '.ods'])
                        }
                        goTo={goToRange}
                        onClose={() => {
                          setVersionsOpen(false);
                          focusInput();
                        }}
                      />
                    ),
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
                        app="sheet"
                        host={() =>
                          host && info
                            ? sheetScriptHost({
                                host,
                                activeSheet: () => sheetNow.current,
                                decimal,
                                onEnd: refreshInfo,
                              })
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
            ...(queries.pane ? [queries.pane] : []),
            ...(shapePane && shapes.length
              ? [
                  {
                    id: 'shapeFormat',
                    title: t(
                      shapeKinds.pictures && !shapeKinds.shapes
                        ? 'sheetEditor.shapeTools.formatPicture'
                        : 'slideFormat.shape',
                    ),
                    content: shapeFormat.pane,
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(chartFormatOpen
              ? [
                  {
                    id: 'chartFormat',
                    title: t('chartFormat.title'),
                    icon: <SlidersHorizontal size={14} aria-hidden />,
                    closeTestId: 'chart-format-close',
                    content: (
                      <ChartFormatPane
                        info={chart !== null ? chartInfo?.elements : undefined}
                        apply={sendChartElements}
                        element={chartElement}
                      />
                    ),
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(ai.active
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
            ...(thesaurus.active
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
            ...(activePivot && pivotPanel && host
              ? [
                  {
                    // PivotTable field list (CORE-UI-006): in the shared host like the other panes.
                    id: 'pivot',
                    title: t('sheetEditor.pivot.panelTitle'),
                    icon: <Table2 size={14} aria-hidden />,
                    closeTestId: 'pivot-close',
                    content: (
                      <PivotPanel
                        embedded
                        host={host}
                        sheet={sheet}
                        pivot={activePivot}
                        labels={pivotLabels}
                        onChanged={refreshInfo}
                        onRefresh={() => run('pivot.refresh')}
                        onClose={() => {
                          setPivotPanel(false);
                          focusInput();
                        }}
                        onSettings={(area, idx) => {
                          if (area === 'values')
                            setDialog({ kind: 'pivotValue', pivot: activePivot, idx });
                          else {
                            const field = (area === 'rows' ? activePivot.rows : activePivot.cols)[
                              idx
                            ];
                            if (field !== undefined)
                              setDialog({ kind: 'pivotField', pivot: activePivot, field });
                          }
                        }}
                        onOptions={() => setDialog({ kind: 'pivotOptions', pivot: activePivot })}
                        onCalc={() => setDialog({ kind: 'pivotCalc', pivot: activePivot })}
                        fail={fail}
                      />
                    ),
                  } satisfies TaskPaneDef,
                ]
              : []),
            ...(info ? addins.panes : []),
          ]}
          onClose={(id) =>
            addins.close(id)
              ? undefined
              : id === 'queries'
                ? queries.closePane()
                : id === 'thesaurus'
                  ? thesaurus.close()
                  : id === 'ai'
                    ? ai.close()
                    : id === 'pivot'
                      ? setPivotPanel(false)
                      : id === 'objects'
                        ? setObjectsOpen(false)
                        : id === 'shapeFormat'
                          ? setShapePane(false)
                          : id === 'training'
                            ? setTrainingOpen(false)
                            : id === 'comments'
                              ? setCommentsOpen(false)
                              : id === 'script'
                                ? setScriptOpen(false)
                                : id === 'chartFormat'
                                  ? setChartFormatOpen(false)
                                  : setVersionsOpen(false)
          }
          labels={taskPaneLabels(t)}
          focusApp={focusInput}
        />
      </div>
      <div
        className={`${styles.tabs} ${windowHidden ? styles.windowHidden : ''}`}
        data-rtl={rtl || undefined}
      >
        {/* Only tabs inside the tab list (WAI-ARIA tabs pattern); "add sheet" sits beside it. */}
        <div className={styles.tabList} role="tablist" aria-label={t('sheetEditor.tabs')}>
          {info?.sheets.map((s, i) =>
            s.hidden ? null : renaming === i ? (
              <input
                key={i}
                className={styles.tabRename}
                defaultValue={s.name}
                autoFocus
                // The whole name is selected: typing replaces it.
                onFocus={(e) => e.currentTarget.select()}
                onBlur={(e) => {
                  // The grid takes the focus back on the frame after the clicks of the
                  // double click: the name box keeps it.
                  if (performance.now() - renameOpened.current < 300) {
                    const box = e.currentTarget;
                    requestAnimationFrame(() => box.focus());
                    return;
                  }
                  setRenaming(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    const name = e.currentTarget.value;
                    setRenaming(null);
                    void host.renameSheet(i, name).then(refreshInfo).catch(fail);
                  } else if (e.key === 'Escape') setRenaming(null);
                }}
              />
            ) : (
              <button
                key={i}
                type="button"
                role="tab"
                aria-selected={i === sheet || grouped.includes(i)}
                aria-current={i === sheet ? 'page' : undefined}
                className={`${i === sheet ? styles.tabActive : styles.tab} ${grouped.includes(i) ? styles.tabGrouped : ''}`}
                data-testid={`sheet-tab-${i}`}
                data-tab-color={s.tabColor ?? undefined}
                style={s.tabColor ? { boxShadow: `inset 0 -4px 0 #${s.tabColor}` } : undefined}
                draggable
                onDragStart={(e) => {
                  setDragTab(i);
                  e.dataTransfer.effectAllowed = 'copyMove';
                  e.dataTransfer.setData('text/plain', String(i));
                }}
                onDragOver={(e) => {
                  if (dragTab === null) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = e.ctrlKey || e.metaKey ? 'copy' : 'move';
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const from = dragTab ?? Number(e.dataTransfer.getData('text/plain'));
                  setDragTab(null);
                  const copy = e.ctrlKey || e.metaKey;
                  if (!Number.isInteger(from) || (from === i && !copy)) return;
                  // With Ctrl a copy goes there, before the tab it is dropped on.
                  if (e.ctrlKey || e.metaKey) {
                    placeSheet(from, i, true);
                    return;
                  }
                  // Several sheets go behind the tab when they come from its left.
                  if (grouped.length > 1 && grouped.includes(from)) {
                    placeSheet(from, from < i ? i + 1 : i, false);
                    return;
                  }
                  void exec({ cmd: 'moveSheet', from, to: i }).then((r) => {
                    if (r !== null) setSheet(i);
                  });
                }}
                onDragEnd={() => setDragTab(null)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (i !== sheet) {
                    setSheet(i);
                    setSelection(enterSheet(i));
                  }
                  sheetMenu.open({
                    x: e.clientX,
                    y: e.clientY - 4,
                    context: 'sheetTab',
                    sheet: i,
                  });
                }}
                onMouseDown={(e) => {
                  // Picking a reference: the editor keeps the caret (no focus change).
                  if (pointable()) e.preventDefault();
                }}
                onClick={(e) => {
                  if (pointable()) {
                    pointSheet(i);
                    return;
                  }
                  const next = clickTab(
                    grouped,
                    sheet,
                    i,
                    { toggle: e.ctrlKey || e.metaKey, extend: e.shiftKey },
                    groupable(info.sheets),
                  );
                  sheetGroup.set(next.group);
                  if (next.show !== sheet) {
                    setSheet(next.show);
                    setSelection(enterSheet(next.show));
                  }
                  clearShape();
                  // The second click of a double click leaves the focus to the name box
                  // that opens (its deferred focus would close the rename at once).
                  if (e.detail < 2) focusInput();
                }}
                onDoubleClick={() => setRenaming(i)}
              >
                {/* A chart sheet takes no typing either way: no lock for that. */}
                {s.protected && !s.noCells && (
                  <Lock size={10} aria-label={t('sheetEditor.protection.protectedSheet')} />
                )}
                {s.name}
              </button>
            ),
          )}
        </div>
        <button
          type="button"
          className={styles.tabAdd}
          aria-label={t('sheetEditor.addSheet')}
          onClick={() => {
            run('sheet.add');
            // The keyboard stays on the grid (Ctrl+PgUp / PgDn, typing).
            focusInput();
          }}
        >
          <Plus size={14} />
        </button>
      </div>
      <StatusBar
        customize={{
          label: t('statusBar.customize'),
          items: STATUS_ITEMS.sheet.map((d) => ({
            id: d.id,
            label: t(`statusBar.items.${d.id}`),
            checked: statusBar.shown(d.id),
            ...(statValues[d.id] !== undefined ? { value: statValues[d.id] } : {}),
          })),
          onToggle: statusBar.toggle,
          resetLabel: t('statusBar.reset'),
          onReset: statusBar.reset,
        }}
        left={
          <>
            {(status || statusBar.shown('cellMode')) && (
              <span data-testid="sheet-status" data-mode={cellMode}>
                {status ||
                  (painter
                    ? t('sheetEditor.painterActive')
                    : chart !== null
                      ? t('sheetEditor.chart.selected')
                      : statValues.cellMode)}
              </span>
            )}
            {modes.end && statusBar.shown('endMode') && (
              <span data-testid="status-end-mode">{t('statusBar.items.endMode')}</span>
            )}
            {modes.select && statusBar.shown('selectionMode') && (
              <span data-testid="status-selection-mode">
                {t(`statusBar.select.${modes.select}`)}
              </span>
            )}
            {(
              [
                ['capsLock', 'CapsLock'],
                ['numLock', 'NumLock'],
                ['scrollLock', 'ScrollLock'],
              ] as const
            ).map(([id, key]) =>
              locks[key] && statusBar.shown(id) ? (
                <span key={id} data-testid={`status-${id}`}>
                  {t(`statusBar.items.${id}`)}
                </span>
              ) : null,
            )}
            {info?.macros && statusBar.shown('macro') && (
              <span data-testid="status-macro">{t('statusBar.macro')}</span>
            )}
            <StatusAccessibility
              state={accessibility}
              labels={{
                good: t('statusBar.accessibilityGood'),
                investigate: t('statusBar.accessibilityInvestigate'),
              }}
              onOpen={() => setDialog({ kind: 'checkDocument', tab: 'accessibility' })}
            />
            {filterMode && statusBar.shown('filter') && (
              <span data-testid="status-filter">{t('statusBar.filterMode')}</span>
            )}
            {info && <ProtectionStatus info={protection.info} />}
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
            <CalcStatus state={audit.calc} onCalculate={() => void auditCalculate('workbook')} />
            {statsPending && (
              <span data-testid="status-calculating">{t('statusBar.calculating')}</span>
            )}
            {STAT_ITEMS.map(([id, label]) =>
              statusBar.shown(id) && statValues[id] !== undefined ? (
                <span key={id} data-testid={`status-${STAT_TEST_IDS[id] ?? id}`}>
                  {t(label)}: {statValues[id]}
                </span>
              ) : null,
            )}
            {info?.encrypted && (
              <span data-testid="sheet-encrypted">{t('security.protected')}</span>
            )}
            {statusBar.shown('viewButtons') && (
              <StatusButtons
                label={t('statusBar.views')}
                testId="status-views"
                exclusive
                buttons={(
                  [
                    ['normal', 'sheetViews.normal', <Grid3x3 key="i" size={14} />],
                    ['pageLayout', 'sheetViews.pageLayout', <FileText key="i" size={14} />],
                    [
                      'pageBreakPreview',
                      'sheetViews.pageBreakPreview',
                      <SeparatorHorizontal key="i" size={14} />,
                    ],
                  ] as const
                ).map(([mode, label, icon]) => ({
                  id: mode,
                  label: t(label),
                  icon,
                  pressed: viewMode === mode,
                  onClick: () => run(`view.${mode}`),
                }))}
              />
            )}
            {(statusBar.shown('zoomSlider') || statusBar.shown('zoom')) && (
              <StatusZoom
                zoom={zoom}
                min={ZOOMS[0] ?? 0.5}
                max={ZOOMS[ZOOMS.length - 1] ?? 2}
                slider={statusBar.shown('zoomSlider')}
                percent={statusBar.shown('zoom')}
                onZoom={setZoom}
                onStep={(d) => run(d > 0 ? 'view.zoomIn' : 'view.zoomOut')}
                onPercent={() => setZoom(1)}
                labels={{
                  slider: t('statusBar.zoomSlider'),
                  zoomIn: t('sheetEditor.zoomIn'),
                  zoomOut: t('sheetEditor.zoomOut'),
                  percent: t('statusBar.zoomPercent', { value: Math.round(zoom * 100) }),
                }}
              />
            )}
          </>
        }
      />
      {windowTools.element}
      {sheetMenu.element}
      {mini && miniItems.length > 0 && (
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
      {tabMenu && (
        <SheetColorMenu
          x={tabMenu.x}
          y={tabMenu.y}
          none="noColor"
          value={info?.sheets[tabMenu.sheet]?.tabColor ?? null}
          onClose={() => setTabMenu(null)}
          onPick={(c) => {
            const target = tabMenu.sheet;
            setTabMenu(null);
            void exec({ cmd: 'setTabColor', sheet: target, color: c || null });
          }}
        />
      )}
      {passwordPrompt && (
        <PasswordDialog
          name={passwordPrompt.file.name}
          wrong={passwordPrompt.wrong}
          onSubmit={(pw) => {
            const f = passwordPrompt.file;
            setPasswordPrompt(null);
            setStatus(t('sheetEditor.loading'));
            void openFile(f, pw).catch(fail);
          }}
          onCancel={() => setPasswordPrompt(null)}
        />
      )}
      {security?.kind === 'savePassword' && (
        <SavePasswordPanel
          onSet={(password) =>
            void exec({ cmd: 'setSavePassword', password }).then(() =>
              setStatus(password ? t('security.passwordSet') : t('security.passwordRemoved')),
            )
          }
          onClose={() => setSecurity(null)}
        />
      )}
      {security?.kind === 'unshare' && (
        <UnshareDialog
          onClose={() => setSecurity(null)}
          onUnshare={() => void exec({ cmd: 'unshareWorkbook' })}
        />
      )}
      {security?.kind === 'editRanges' && (
        <EditRangesDialog
          sheet={sheet}
          selectionRef={allRanges.map(rangeA1).join(' ')}
          run={runProtect}
          message={(error) => securityMessage(t, error)}
          onProtect={() => setSecurity({ kind: 'protect', workbook: false })}
          onClose={() => setSecurity(null)}
        />
      )}
      {security?.kind === 'protect' && (
        <ProtectSheetDialog
          workbook={security.workbook}
          onClose={() => setSecurity(null)}
          onProtect={(password: string, allow: Partial<SheetPermissions>) =>
            void exec(
              security.workbook
                ? { cmd: 'protectWorkbook', password }
                : { cmd: 'protectSheet', sheet, password, allow },
            )
          }
        />
      )}
      {security?.kind === 'unprotect' && (
        <UnprotectDialog
          workbook={security.workbook}
          wrong={security.wrong}
          onClose={() => setSecurity(null)}
          onSubmit={(password) => {
            const cmd: SheetCommand = security.workbook
              ? { cmd: 'unprotectWorkbook', password }
              : { cmd: 'unprotectSheet', sheet, password };
            void host
              .exec(cmd)
              .then(async () => {
                setSecurity(null);
                await refreshInfo();
              })
              .catch((e: unknown) => {
                const msg = e instanceof Error ? e.message : String(e);
                if (msg.includes(WRONG_PROTECTION_PASSWORD))
                  setSecurity({ kind: 'unprotect', workbook: security.workbook, wrong: true });
                else fail(e);
              });
          }}
        />
      )}
      {menu && (menu.kind === 'fontColor' || menu.kind === 'fillColor') && (
        <SheetColorMenu
          x={menu.x}
          y={menu.y}
          none={menu.kind === 'fillColor' ? 'noColor' : 'automatic'}
          value={(menu.kind === 'fillColor' ? fmt?.fillColor : fmt?.fontColor) || null}
          onClose={() => setMenu(null)}
          preview={(c) => look(menu.kind === 'fillColor' ? { fillColor: c } : { fontColor: c })}
          onPick={(c) => {
            void formatSel(menu.kind === 'fillColor' ? { fillColor: c } : { fontColor: c });
            // The split button applies this colour next time.
            if (c) setLast(menu.kind === 'fillColor' ? { fill: c } : { font: c });
            focusInput();
          }}
        />
      )}
      {menu && menu.kind !== 'fontColor' && menu.kind !== 'fillColor' && (
        <Menu
          x={menu.x}
          y={menu.y}
          items={menuItems(menu.kind)}
          testId={`menu-${menu.kind}`}
          onClose={() => setMenu(null)}
          onPick={(id) => pickMenu(menu.kind, id)}
        />
      )}
      {filterMenu && (
        <FilterMenu
          {...common}
          col={filterMenu.col}
          x={filterMenu.x}
          y={filterMenu.y}
          range={
            summary?.autoFilter
              ? {
                  r0: summary.autoFilter[0],
                  c0: summary.autoFilter[1],
                  r1: summary.autoFilter[2],
                  c1: summary.autoFilter[3],
                }
              : { r0: 0, c0: filterMenu.col, r1: 0, c1: filterMenu.col }
          }
          onNotice={setStatus}
          onClose={() => {
            setFilterMenu(null);
            focusInput();
          }}
        />
      )}
      {dialog?.kind === 'format' && (
        <FormatCellsDialog
          {...common}
          ranges={allRanges.map(toRange)}
          active={selection.active}
          rtl={rtl}
          tab={dialog.tab}
        />
      )}
      {dialog?.kind === 'size' && (
        <SizeDialog
          rows={dialog.rows}
          initial={dialog.initial}
          onClose={common.onClose}
          onApply={(size) => {
            const rows = dialog.rows;
            common.onClose();
            void onAllRanges((range) => ({
              cmd: 'resize',
              sheet,
              rows,
              first: rows ? range.r0 : range.c0,
              last: rows ? range.r1 : range.c1,
              size,
              chars: !rows,
            }));
          }}
        />
      )}
      {dialog?.kind === 'cells' && (
        <CellsDialog
          insert={dialog.insert}
          onClose={common.onClose}
          onApply={(shift) => {
            const insert = dialog.insert;
            common.onClose();
            if (shift === 'row' || shift === 'col') {
              const id = `cells.${insert ? 'insert' : 'delete'}${shift === 'row' ? 'Row' : 'Col'}`;
              run(id);
              return;
            }
            void exec({
              cmd: 'shiftCells',
              sheet,
              range: toRange(r),
              down: shift === 'down' || shift === 'up',
              insert,
            });
          }}
        />
      )}
      {dialog?.kind === 'table' && (
        <CreateTableDialog
          range={dialog.range}
          headers={dialog.headers}
          onClose={common.onClose}
          onApply={(text, headers) => {
            const at = parseA1(text);
            common.onClose();
            if (!at) return;
            void createTable(rangeOf(at), headers, dialog.style).then(async (index) => {
              if (index === null || !dialog.query) return;
              const made = await query<TableList>({ cmd: 'tables', sheet });
              const name = made?.tables.find((x) => x.index === index)?.name;
              if (name) await queryTable(name);
            });
          }}
        />
      )}
      {dialog?.kind === 'link' && (
        <LinkDialog
          link={dialog.link}
          text={dialog.text}
          textLocked={dialog.locked}
          sheets={info?.sheets.map((x) => x.name) ?? []}
          onClose={common.onClose}
          onRemove={() => {
            common.onClose();
            void exec({
              cmd: 'batch',
              cmds: linkCommands(sheet, dialog.row, dialog.col, null, null),
            });
          }}
          onApply={(link, text) => {
            common.onClose();
            void exec({
              cmd: 'batch',
              cmds: linkCommands(sheet, dialog.row, dialog.col, link, text),
            });
          }}
        />
      )}
      {dialog?.kind === 'objectLink' && (
        <LinkDialog
          object
          link={dialog.link}
          text=""
          textLocked
          sheets={info?.sheets.map((x) => x.name) ?? []}
          onClose={common.onClose}
          onRemove={() => {
            common.onClose();
            void exec({
              cmd: 'setShapeLink',
              sheet: dialog.on.sheet,
              indexes: dialog.on.indexes,
            });
          }}
          onApply={(link) => {
            common.onClose();
            void exec({
              cmd: 'setShapeLink',
              sheet: dialog.on.sheet,
              indexes: dialog.on.indexes,
              ...link,
            });
          }}
        />
      )}
      {dialog?.kind === 'assignMacro' && (
        <AssignMacroDialog
          names={dialog.names}
          name={dialog.name}
          onClose={common.onClose}
          onApply={(name) => {
            common.onClose();
            void exec({ cmd: 'assignMacro', ...dialog.on, name });
          }}
        />
      )}
      {dialog?.kind === 'recentSources' && (
        <RecentSourcesDialog onClose={common.onClose} onOpen={(s) => void queryRecent(s)} />
      )}
      {dialog?.kind === 'connections' && host && (
        <ConnectionsDialog
          host={host}
          onClose={common.onClose}
          onLinks={() => setDialog({ kind: 'editLinks' })}
          onQuery={(q) => {
            // A loaded query: its table; one that is only a connection opens in the editor.
            void (async () => {
              const list =
                q.sheet !== null ? await query<TableList>({ cmd: 'tables', sheet: q.sheet }) : null;
              const made = list?.tables.find((x) => x.name === q.table);
              if (q.sheet !== null && made) goToRange({ sheet: q.sheet, ...made.range });
              else await queryEdit(q.name);
            })();
          }}
        />
      )}
      {dialog?.kind === 'forecast' && (
        <ForecastDialog
          info={dialog.info}
          onClose={common.onClose}
          onApply={(o) => {
            const { range } = dialog;
            common.onClose();
            void exec<{ sheet: number }>({
              cmd: 'forecastSheet',
              sheet,
              range,
              ...o,
              texts: {
                sheet: t('sheetForecast.sheetName'),
                timeline: t('sheetForecast.timeline'),
                values: t('sheetForecast.values'),
                forecast: t('sheetForecast.columnForecast'),
                lower: t('sheetForecast.columnLower'),
                upper: t('sheetForecast.columnUpper'),
                statistics: [
                  t('sheetForecast.statistic'),
                  t('sheetForecast.value'),
                  'Alpha',
                  'Beta',
                  'Gamma',
                  'MASE',
                  'SMAPE',
                  'MAE',
                  'RMSE',
                ],
              },
            }).then((r) => {
              if (!r) return;
              setSheet(r.sheet);
              setSelection(single({ row: 0, col: 0 }));
            });
          }}
        />
      )}
      {dialog?.kind === 'tableWarn' && (
        <ConfirmDialog
          title={t(`tableDesign.${dialog.what}Warn.title`)}
          message={t(`tableDesign.${dialog.what}Warn.message`)}
          testId="table-warning"
          onClose={common.onClose}
          onOk={() => {
            const { run } = dialog;
            common.onClose();
            void run();
          }}
        />
      )}
      {dialog?.kind === 'replaceWarn' && (
        <ConfirmDialog
          title={t('sheetEditor.replaceWarn.title')}
          message={t('sheetEditor.replaceWarn.message')}
          testId="replace-warning"
          onClose={common.onClose}
          onOk={() => {
            const { run } = dialog;
            common.onClose();
            run();
          }}
        />
      )}
      {dialog?.kind === 'lostWarn' && (
        <ConfirmDialog
          title={t('legacy.lost.title')}
          message={t('legacy.lost.message', { parts: lostNames(info?.lost ?? []) })}
          testId="lost-warning"
          onClose={common.onClose}
          onOk={() => {
            const { run } = dialog;
            common.onClose();
            setLostAsk(false);
            run();
          }}
        />
      )}
      {dialog?.kind === 'mergeWarn' && (
        <ConfirmDialog
          title={t('sheetEditor.mergeWarn.title')}
          message={t('sheetEditor.mergeWarn.message')}
          testId="merge-warning"
          onClose={common.onClose}
          onOk={() => {
            const { center, across } = dialog;
            common.onClose();
            void exec({
              cmd: 'merge',
              sheet,
              range: toRange(r),
              center,
              ...(across ? { across } : {}),
            });
          }}
        />
      )}
      {dialog?.kind === 'sort' && <SortDialog {...common} range={toRange(r)} />}
      {dialog?.kind === 'series' && (
        <SeriesDialog
          {...common}
          range={toRange(r)}
          firstIsDate={dialog.firstIsDate}
          decimal={decimal}
        />
      )}
      {dialog?.kind === 'editLinks' && <EditLinksDialog {...common} platform={platform} />}
      {dialog?.kind === 'nameManager' && (
        <NameManagerDialog
          {...common}
          sheets={info?.sheets.map((x) => x.name) ?? []}
          refersTo={absoluteRef(info?.sheets[sheet]?.name ?? '', toRange(r))}
        />
      )}
      {dialog?.kind === 'defineName' && (
        <NameEditDialog
          {...common}
          sheets={info?.sheets.map((x) => x.name) ?? []}
          refersTo={absoluteRef(info?.sheets[sheet]?.name ?? '', toRange(r))}
        />
      )}
      {dialog?.kind === 'createNames' && (
        <CreateNamesDialog
          {...common}
          range={toRange(r)}
          guess={dialog.guess}
          onCreated={(names) => setStatus(t('sheetNames.created', { count: names.length }))}
        />
      )}
      {dialog?.kind === 'applyNames' && (
        <ApplyNamesDialog
          {...common}
          range={toRange(r)}
          onApplied={(count) => setStatus(t('sheetNames.apply.done', { count }))}
        />
      )}
      {dialog?.kind === 'outlineSettings' && (
        <OutlineSettingsDialog
          {...common}
          range={isOneCell(r, info?.sheets[sheet]?.merges ?? []) ? null : toRange(r)}
          onCreate={async () => {
            if (state) await registry.execute('data.autoOutline', state);
          }}
        />
      )}
      {dialog?.kind === 'sortWarning' && (
        <SortWarningDialog
          onClose={() => setDialog(null)}
          onSort={(expand) => {
            const d = dialog;
            setDialog(null);
            void (async () => {
              // Expand: the block around the first cell; otherwise the selected cells.
              const at = expand
                ? { r0: d.range.r0, c0: d.range.c0, r1: d.range.r0, c1: d.range.c0 }
                : d.range;
              const g = await query<SortRegion>({ cmd: 'sortRegion', sheet, range: at });
              if (!g) return;
              await exec({
                cmd: 'sort',
                sheet,
                range: g.range,
                keys: [{ col: d.col, descending: d.descending }],
                hasHeader: g.hasHeader,
              });
              focusInput();
            })();
          }}
        />
      )}
      {dialog?.kind === 'advancedFilter' && <AdvancedFilterDialog {...common} range={toRange(r)} />}
      {dialog?.kind === 'home' && state && (
        <HomeDialogs
          dialog={dialog.open}
          state={state}
          sheets={(info?.sheets ?? []).map((x) => x.name)}
          pivotIndex={activePivot?.index ?? null}
          pick={pickRange}
          onClose={common.onClose}
          exec={(cmd) => exec(cmd)}
          fail={fail}
          paste={pasteAs}
          selectRanges={selectRanges}
          goTo={gridLink.goTo}
          selectObjects={() => {
            if (!shapeSel.all.length) return false;
            selectShapes([...shapeSel.all]);
            return true;
          }}
        />
      )}
      {dialog?.kind === 'cfManage' && (
        <CfManagerDialog
          {...common}
          sheets={(info?.sheets ?? []).map((x) => x.name)}
          selection={allRanges.map(toRange)}
          inPivot={activePivot !== null}
          pick={pickRange}
        />
      )}
      {dialog?.kind === 'dv' && (
        <DataValidationDialog
          {...common}
          ranges={allRanges.map(toRange)}
          active={selection.active}
          pick={pickRange}
        />
      )}
      {rangeRequest && (
        <RangePickBar
          request={rangeRequest}
          picked={(rangeRequest.relative ? relativeRef : String)(
            pickedRef(
              toRange(rangeOf(selection)),
              info?.sheets[sheet]?.name ?? '',
              info?.sheets[rangeRequest.home]?.name ?? '',
            ),
          )}
          stamp={selection}
        />
      )}
      <EntryQuestion {...entryQuestion} />
      {dialog?.kind === 'dataTable' && <DataTableDialog {...common} range={toRange(r)} />}
      {dialog?.kind === 'solver' && (
        <SolverDialog
          {...common}
          objective={`${colName(selection.active.col)}${selection.active.row + 1}`}
          onCreated={(s) => setSheet(s)}
        />
      )}
      {dialog?.kind === 'analysis' && (
        <AnalysisDialog
          {...common}
          sheets={info?.sheets.map((s) => s.name) ?? []}
          input={rangeA1(r)}
          onCreated={(s) => setSheet(s)}
        />
      )}
      {dialog?.kind === 'textToColumns' && (
        <TextToColumnsDialog
          {...common}
          sheets={info?.sheets.map((s) => s.name) ?? []}
          range={toRange(r)}
        />
      )}
      {dialog?.kind === 'dedupe' && (
        <RemoveDuplicatesDialog
          {...common}
          range={toRange(r)}
          onResult={(res) =>
            setDialog({
              kind: 'message',
              title: t('sheetEditor.dataTools.dedupe.resultTitle'),
              message:
                res.removed === 0
                  ? t('sheetEditor.dataTools.dedupe.none', { remaining: res.remaining })
                  : t('sheetEditor.dataTools.dedupe.result', {
                      removed: res.removed,
                      remaining: res.remaining,
                    }),
            })
          }
        />
      )}
      {dialog?.kind === 'consolidate' && (
        <ConsolidateDialog
          {...common}
          sheets={info?.sheets.map((s) => s.name) ?? []}
          selection={rangeA1(r)}
        />
      )}
      {dialog?.kind === 'subtotal' && <SubtotalDialog {...common} range={toRange(r)} />}
      {dialog?.kind === 'goalSeek' && (
        <GoalSeekDialog
          {...common}
          target={`${colName(selection.active.col)}${selection.active.row + 1}`}
        />
      )}
      {dialog?.kind === 'stats' && (
        <WorkbookStatsDialog stats={dialog.stats} onClose={common.onClose} />
      )}
      {dialog?.kind === 'checkDocument' && (
        <SheetCheckDocumentDialog
          exec={exec}
          goTo={goToRange}
          onClose={common.onClose}
          initialTab={dialog.tab}
        />
      )}
      {macroViewer.open && (
        <MacroViewer
          load={loadMacros}
          onConvert={macroViewer.convert}
          onClose={macroViewer.close}
        />
      )}
      {readAloud.bar}
      {dictation.bar}
      {translate.pane}
      {queries.element}
      {dataModel.element}
      <SheetEditSpelling
        host={host}
        inputs={spellInputs}
        text={edit ? edit.text : null}
        lang={spelling.lang}
        enabled={spelling.asYouType}
      />
      {spelling.dialog && host && (
        <SheetSpellDialog
          host={host}
          lang={spelling.lang}
          setLang={spelling.setLang}
          onClose={() => {
            setSpellDialog(false);
            focusInput();
          }}
          onShow={spellShow}
          onChanged={refreshInfo}
        />
      )}
      {bgTarget && (
        <BackgroundRemovalMode
          open
          labels={pictureTabLabels(t)}
          preview={async (spec) =>
            (await exec<BackgroundPreviewValue>({
              cmd: 'cellImageBackgroundPreview',
              ...bgTarget,
              ...spec,
            })) ?? null
          }
          onKeep={(spec) => {
            const target = bgTarget;
            setBgTarget(null);
            void exec({ cmd: 'cellImageRemoveBackground', ...target, ...spec, source: false });
          }}
          onDiscard={() => setBgTarget(null)}
        />
      )}
      {shapeFormat.dialogs}
      {shapeAlt && (shapes.length > 0 || chart !== null) && (
        <CellPictureAltDialog
          object
          initial={(chart === null ? shapeObjects[0]?.descr : chartInfo?.descr) ?? ''}
          onClose={() => {
            setShapeAlt(false);
            focusInput();
          }}
          onApply={async (alt) => {
            setShapeAlt(false);
            await exec(
              chart === null
                ? { cmd: 'setShapeProps', sheet, indexes: [...shapes], descr: alt ?? '' }
                : { cmd: 'chartAltText', sheet, index: chart, descr: alt ?? '' },
            );
            focusInput();
          }}
        />
      )}
      {altDialog && (
        <CellPictureAltDialog
          initial={altDialog.alt}
          decorative={altDialog.decorative}
          onClose={() => {
            setAltDialog(null);
            focusInput();
          }}
          onApply={async (alt, decorative) => {
            const d = altDialog;
            setAltDialog(null);
            await exec({
              cmd: 'cellImageAlt',
              sheet: d.sheet,
              row: d.row,
              col: d.col,
              alt,
              decorative,
            });
            focusInput();
          }}
        />
      )}
      {formDialog && (
        <FormatControlDialog
          info={formDialog}
          onClose={() => {
            setFormDialog(null);
            focusInput();
          }}
          onApply={async (spec) => {
            const done = await exec({
              cmd: 'formatFormControl',
              sheet,
              index: formDialog.index,
              spec,
            });
            if (done) setFormDialog(null);
          }}
        />
      )}
      {dialog?.kind === 'tableRename' && activeTable && (
        <TableNameDialog
          sheet={sheet}
          table={activeTable}
          exec={(cmd) => exec(cmd)}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'tableResize' && activeTable && (
        <TableResizeDialog
          sheet={sheet}
          table={activeTable}
          exec={(cmd) => exec(cmd)}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'tableAlt' && activeTable && (
        <TableAltTextDialog
          sheet={sheet}
          table={activeTable}
          exec={(cmd) => exec(cmd)}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'pasteName' && (
        <PasteNameDialog
          host={host}
          sheet={sheet}
          onClose={common.onClose}
          onPick={(name) => {
            setDialog(null);
            insertName(name);
          }}
          onList={
            edit
              ? null
              : (names) => {
                  common.onClose();
                  const { row, col } = selection.active;
                  void exec({
                    cmd: 'setInputs',
                    sheet,
                    cells: names.flatMap((n, i): [number, number, string][] => [
                      [row + i, col, n.name],
                      [row + i, col + 1, `'${n.refersTo}`],
                    ]),
                  });
                }
          }
        />
      )}
      {dialog?.kind === 'tableTotals' && activeTable && (
        <TableTotalsDialog
          sheet={sheet}
          table={activeTable}
          exec={(cmd) => exec(cmd)}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'sparklineInsert' && (
        <InsertSparklinesDialog
          sheet={sheet}
          initialType={dialog.type}
          selection={rangeOf(selection)}
          exec={(cmd) => exec(cmd)}
          onClose={common.onClose}
        />
      )}
      {dialog?.kind === 'sparklineData' && sparkGroup && (
        <EditSparklineDataDialog
          sheet={sheet}
          group={sparkGroup}
          {...(dialog.single ? { single: selection.active } : {})}
          exec={(cmd) => exec(cmd)}
          onClose={common.onClose}
        />
      )}
      {dialog?.kind === 'sparklineOptions' && sparkGroup && (
        <SparklineOptionsDialog
          sheet={sheet}
          group={sparkGroup}
          exec={(cmd) => exec(cmd)}
          onClose={common.onClose}
        />
      )}
      {audit.dialog?.kind === 'evaluate' && (
        <EvaluateFormulaDialog
          host={host}
          cell={audit.dialog.cell}
          onClose={() => {
            setAuditDialog(null);
            focusInput();
          }}
        />
      )}
      {audit.dialog?.kind === 'errors' && (
        <ErrorCheckDialog
          host={host}
          sheet={sheet}
          rules={audit.rules}
          onRules={audit.setRules}
          onGoto={(row, col) => setSelection(single({ row, col }))}
          onEvaluate={(row, col) => setAuditDialog({ kind: 'evaluate', cell: { sheet, row, col } })}
          onDone={refreshInfo}
          onClose={() => {
            setAuditDialog(null);
            focusInput();
          }}
          fail={fail}
        />
      )}
      {audit.dialog?.kind === 'options' && (
        <CalcOptionsDialog
          host={host}
          onClose={() => {
            setAuditDialog(null);
            focusInput();
          }}
          onDone={async (s) => {
            audit.setCalc(s);
            await refreshInfo();
          }}
          fail={fail}
        />
      )}
      {audit.dialog?.kind === 'circular' && (
        <CircularWarning
          labels={audit.dialog.labels}
          onOptions={() => setAuditDialog({ kind: 'options' })}
          onClose={() => {
            setAuditDialog(null);
            focusInput();
          }}
        />
      )}
      {watchOpen && (
        <WatchWindow
          host={host}
          watches={audit.watches}
          revision={revision}
          selection={rangeOf(selection)}
          sheet={sheet}
          onAdd={audit.addWatches}
          onRemove={(i) => audit.setWatches((w) => w.filter((_, j) => j !== i))}
          onGoto={(c) => {
            setSheet(c.sheet);
            setSelection(single({ row: c.row, col: c.col }));
          }}
          onClose={() => setWatchOpen(false)}
        />
      )}
      {dialog?.kind === 'scenarios' && (
        <ScenarioDialog
          {...common}
          sheets={info?.sheets.map((s) => s.name) ?? []}
          selection={rangeA1(rangeOf(selection))}
          author={platform.auth?.user?.name ?? ''}
          onReport={(s) => {
            setSheet(s);
            setSelection(single({ row: 0, col: 0 }));
          }}
        />
      )}
      {dialog?.kind === 'chart' && <ChartDialog {...common} index={dialog.index} />}
      {dialog?.kind === 'chartData' && host && (
        <SelectDataDialog
          host={host}
          sheet={sheet}
          index={dialog.index}
          exec={(cmd) => exec(cmd)}
          onClose={common.onClose}
        />
      )}
      {dialog?.kind === 'chartMove' && info && (
        <MoveChartDialog
          sheets={info.sheets.map((s, i) => ({ index: i, name: s.name }))}
          sheet={sheet}
          index={dialog.index}
          exec={(cmd) => exec(cmd)}
          onMoved={(to) => {
            setSheet(to.sheet);
            setShapeAt({ key: `${loadSeq}:${to.sheet}`, list: [~to.index] });
          }}
          onClose={common.onClose}
        />
      )}
      {dialog?.kind === 'zoom' && (
        <ZoomDialog
          zoom={zoom}
          onZoom={setZoom}
          onFit={() => run('view.zoomSelection')}
          onClose={common.onClose}
        />
      )}
      {fnDialog && (
        <InsertFunctionDialog
          query={query}
          onInsert={insertFunction}
          onClose={() => {
            setFnDialog(false);
            focusInput();
          }}
        />
      )}
      {fnArgs && (
        <FunctionArgumentsDialog
          host={host}
          target={fnArgs.target}
          decimal={decimal}
          pick={pickRange}
          onText={setFnText}
          onOk={(text) => {
            const entry = { ...fnArgs.entry, text };
            setFnArgs(null);
            setBarText(text);
            void commit(single(entry.pos), false, entry);
          }}
          onClose={() => {
            const { back } = fnArgs;
            setFnArgs(null);
            if (back) {
              setEdit(back);
              setBarText(back.text);
              if (inputRef.current) inputRef.current.value = back.text;
            }
            focusInput();
          }}
        />
      )}
      {recommendOpen && (
        <RecommendedChartsDialog
          sheet={sheet}
          range={toRange(r)}
          query={query}
          onInsert={insertChartKind}
          onClose={() => {
            setRecommendOpen(false);
            focusInput();
          }}
        />
      )}
      {smartPane && smartArt !== null && smartInfo && (
        <SmartArtTextPane
          key={`${sheet}:${smartArt}`}
          items={smartInfo.items}
          node={smartNode}
          onNode={setSmartNode}
          onCommit={(items) => changeSmartArt({ items })}
          onClose={() => {
            setSmartPane(false);
            focusInput();
          }}
          anchor={() =>
            document.querySelector('[data-testid="smartart-selection"]')?.getBoundingClientRect() ??
            null
          }
          labels={smartArtDesignLabels(t).pane}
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
            focusInput();
          }}
          onApply={(d) => {
            const { mode, index } = smartArtDialog;
            setSmartArtDialog(null);
            const at: [number, number] = [selection.active.row, selection.active.col];
            void exec<{ index: number }>(
              mode === 'insert' || index === null
                ? { cmd: 'insertSmartArt', sheet, from: at, ...d }
                : { cmd: 'setSmartArt', sheet, index, ...d },
            ).then((r) => {
              if (r) {
                clearShape();
                setSmartArt(r.index);
              }
            });
            focusInput();
          }}
        />
      )}
      {saveTemplate && chart !== null && (
        <SaveChartTemplateDialog
          load={loadGallery}
          onClose={() => {
            setSaveTemplate(false);
            focusInput();
          }}
          onSaved={(name) => setStatus(t('chartDesign.templateSaved', { name }))}
        />
      )}
      {dialog?.kind === 'pivot' && (
        <PivotDialog
          {...common}
          range={toRange(rangeOf(selection))}
          sheets={info?.sheets.map((s) => s.name) ?? []}
          labels={pivotLabels}
          chart={dialog.chart}
          onCreated={(s, index) => void showPivot(s, index, dialog.chart)}
        />
      )}
      {dialog?.kind === 'recommendedPivots' && (
        <RecommendedPivotsDialog
          sheet={sheet}
          range={toRange(rangeOf(selection))}
          query={query}
          onBlank={() => setDialog({ kind: 'pivot' })}
          onClose={common.onClose}
          onInsert={async (source, pick) => {
            const made = await exec<{ sheet: number; index: number }>({
              cmd: 'pivotCreate',
              ...source,
              dest: null,
              labels: pivotLabels,
              rows: pick.rows,
              values: pick.values,
            });
            if (made) await showPivot(made.sheet, made.index);
          }}
        />
      )}
      {dialog?.kind === 'pivotField' && (
        <PivotFieldDialog
          {...common}
          pivot={dialog.pivot}
          labels={pivotLabels}
          field={dialog.field}
        />
      )}
      {dialog?.kind === 'pivotValue' && (
        <PivotValueDialog
          {...common}
          pivot={dialog.pivot}
          labels={pivotLabels}
          idx={dialog.idx}
          start={dialog.start}
        />
      )}
      {dialog?.kind === 'pivotPages' && (
        <PivotPagesDialog {...common} pivot={dialog.pivot} labels={pivotLabels} />
      )}
      {dialog?.kind === 'pivotDetail' && (
        <PivotDetailDialog
          {...common}
          pivot={dialog.pivot}
          axis={dialog.axis}
          labels={pivotLabels}
        />
      )}
      {dialog?.kind === 'pivotOptions' && (
        <PivotOptionsDialog {...common} pivot={dialog.pivot} labels={pivotLabels} />
      )}
      {dialog?.kind === 'pivotCalcItem' && (
        <PivotCalcItemDialog {...common} pivot={dialog.pivot} labels={pivotLabels} />
      )}
      {dialog?.kind === 'pivotCalc' && (
        <PivotCalcDialog {...common} pivot={dialog.pivot} labels={pivotLabels} />
      )}
      {dialog?.kind === 'pivotSource' && (
        <PivotSourceDialog {...common} pivot={dialog.pivot} labels={pivotLabels} />
      )}
      {dialog?.kind === 'frameInsert' && host && (
        <InsertFramesDialog
          pivot={dialog.pivot}
          kind={dialog.frames}
          onClose={() => setDialog(null)}
          onInsert={async (fields) => {
            try {
              for (const field of fields)
                await host.exec({
                  cmd: dialog.frames === 'slicer' ? 'insertPivotSlicer' : 'insertTimeline',
                  sheet,
                  pivot: dialog.pivot.index,
                  field,
                  labels: pivotLabels,
                });
            } finally {
              await refreshInfo();
            }
          }}
        />
      )}
      {dialog?.kind === 'tableSlicers' && host && (
        <InsertFramesDialog
          pivot={null}
          columns={dialog.table.columns.map((c) => c.name)}
          kind="slicer"
          onClose={() => setDialog(null)}
          onInsert={async (columns) => {
            const { r0, c0 } = dialog.table.range;
            try {
              for (const c of columns)
                await host.exec({ cmd: 'insertSlicer', sheet, row: r0, col: c0 + c });
            } finally {
              await refreshInfo();
            }
          }}
        />
      )}
      {dialog?.kind === 'frameOptions' && host && frameDialog && (
        <FrameOptionsDialog
          kind={dialog.frames}
          caption={frameDialog.caption}
          columns={'columns' in frameDialog ? frameDialog.columns : undefined}
          style={frameDialog.style ?? null}
          connections={frameDialog.pivots ?? []}
          customStyles={frameDialog.customStyles}
          show={'periods' in frameDialog ? timelineShowOf(frameDialog) : undefined}
          colors={frameDialog.colors}
          onCreateStyle={async (s) => {
            // New Slicer / Timeline Style: one undo step; the frames list then offers it.
            try {
              await host.exec({
                cmd: 'createFrameStyle',
                sheet,
                name: s.name,
                timeline: dialog.frames === 'timeline',
                ...s.formats,
              });
            } finally {
              await refreshInfo();
            }
          }}
          onClose={() => setDialog(null)}
          onApply={async (o) => {
            const index = dialog.index;
            const was = (frameDialog.pivots ?? []).filter((p) => p.connected).map((p) => p.name);
            const rewired =
              !!o.pivots &&
              (o.pivots.length !== was.length || o.pivots.some((n) => !was.includes(n)));
            const cmds: SheetCommand[] =
              dialog.frames === 'slicer'
                ? [
                    {
                      cmd: 'slicerOptions',
                      sheet,
                      index,
                      caption: o.caption,
                      columns: o.columns,
                      style: o.style,
                    },
                  ]
                : [
                    {
                      cmd: 'timelineOptions',
                      sheet,
                      index,
                      caption: o.caption,
                      style: o.style,
                      ...(o.show
                        ? {
                            showHeader: o.show.header,
                            showSelectionLabel: o.show.selectionLabel,
                            showTimeLevel: o.show.timeLevel,
                            showScrollbar: o.show.scrollbar,
                          }
                        : {}),
                    },
                  ];
            if (rewired && o.pivots)
              cmds.push({
                cmd: dialog.frames === 'slicer' ? 'slicerConnect' : 'timelineConnect',
                sheet,
                index,
                pivots: o.pivots,
                labels: pivotLabels,
              });
            try {
              // One undo step for the options and the connections.
              await host.exec({ cmd: 'batch', cmds });
            } finally {
              await refreshInfo();
            }
          }}
        />
      )}
      {dialog?.kind === 'pivotMove' && (
        <PivotMoveDialog
          {...common}
          pivot={dialog.pivot}
          labels={pivotLabels}
          sheets={info?.sheets.map((x) => x.name) ?? []}
          onMoved={(s, index) => {
            void host
              .exec<PivotInfo[]>({ cmd: 'pivots', sheet: s })
              .then((list) => {
                const p = list?.[index];
                setSheet(s);
                if (p) setSelection(single({ row: p.location.r0, col: p.location.c0 }));
              })
              .catch(fail);
          }}
        />
      )}
      {dialog?.kind === 'moveCopySheet' && info && (
        <MoveCopySheetDialog
          sheets={info.sheets}
          sheet={sheet}
          onClose={common.onClose}
          onPick={(to, copy) => placeSheet(sheet, to, copy)}
        />
      )}
      {dialog?.kind === 'unhideSheet' && info && (
        <UnhideSheetDialog
          sheets={info.sheets}
          onClose={common.onClose}
          onPick={(i) => {
            void exec({ cmd: 'setSheetHidden', sheet: i, hidden: false }).then((r) => {
              if (r !== null) goSheet(i);
            });
          }}
        />
      )}
      {dialog?.kind === 'pageSetup' && (
        <PageSetupDialog
          {...common}
          initialTab={dialog.tab}
          range={toRange(r)}
          pickFile={(accept) => platform.files.openFile(accept)}
        />
      )}
      {dialog?.kind === 'customViews' && host && (
        <CustomViewsDialog
          host={host}
          exec={exec}
          sheet={sheet}
          current={() => ({
            zoom,
            active: [selection.active.row, selection.active.col],
            sqref: rangeA1(rangeOf(selection)),
          })}
          onApplied={(v) => {
            setSheet(v.sheet);
            if (v.zoom) setZoom(v.zoom / 100);
            if (v.active) setSelection(single({ row: v.active[0], col: v.active[1] }));
          }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'tempViews' && (
        <TempViewsDialog
          views={tempViews.views}
          onKeep={(name) => tempViews.add({ name, sheet, zoom, scroll, active: selection.active })}
          onShow={(v) => {
            setSheet(v.sheet);
            setZoom(v.zoom);
            setSelection(single(v.active));
            const px = pxPerPt() * v.zoom;
            requestAnimationFrame(() => {
              const el = scrollerRef.current;
              if (!el) return;
              scrollAlong(el, v.scroll.x * px, info?.sheets[v.sheet]?.rtl);
              el.scrollTop = v.scroll.y * px;
            });
          }}
          onDelete={tempViews.remove}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.kind === 'printPreview' && (
        <PrintPreviewDialog
          {...common}
          onSetup={() => setDialog({ kind: 'pageSetup' })}
          onPrint={() => {
            setDialog(null);
            run('file.printNow');
          }}
        />
      )}
      {finding && (
        <FindReplaceDialog
          {...common}
          place={findPlace}
          memory={findMemory}
          request={finding}
          settle={settleEdit}
          onClose={() => {
            setFinding(null);
            focusInput();
          }}
          onSelect={showFound}
        />
      )}
      {dialog?.kind === 'goto' && (
        <GoToDialog
          host={host}
          sheet={sheet}
          at={selection.active}
          before={placesBefore.seenFrom(info?.sheets[sheet]?.name ?? '')}
          fail={fail}
          onClose={common.onClose}
          onSpecial={() => setDialog({ kind: 'home', open: { kind: 'goSpecial' } })}
          onGo={gridLink.goTo}
        />
      )}
      {dialog?.kind === 'message' && (
        <MessageDialog title={dialog.title} message={dialog.message} onClose={common.onClose} />
      )}
      {leave.dialog}
      <MoreColorsHost t={t} />
    </SheetRoot>
  );
}

/**
 * What Save writes: a new workbook never saved takes the organization's default format
 * (BlueAdmin policy) after asking; one last saved as OpenDocument keeps that type.
 */
class SaveTarget {
  /** The file the workbook belongs to. */
  readonly file = new SaveFile();
  /** The changes made since the workbook was opened or saved. */
  readonly changes = new ChangeCount();
  untitled = true;
  ods = false;
  private inFile = 0;
  constructor(private readonly leave?: LeaveGuard) {}
  /** The bytes of the workbook are taken now: later changes are not in the file. */
  writing(): void {
    this.inFile = this.changes.now;
  }
  /** A new workbook (`untitled`) or an opened file. */
  reset(untitled: boolean): void {
    this.untitled = untitled;
    this.ods = false;
    this.file.opened(null);
  }
  /** Saved, as OpenDocument or not. */
  saved(ods: boolean): void {
    this.untitled = false;
    this.ods = ods;
    this.changes.saved(this.inFile);
    this.leave?.saved();
  }
}
