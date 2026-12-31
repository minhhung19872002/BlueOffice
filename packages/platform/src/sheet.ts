/**
 * BlueSheet engine host: the same API whether `bo_engine::SheetEngine` runs as
 * WASM in a Web Worker (web) or natively behind Tauri commands (desktop).
 * Sizes and coordinates are in points, relative to the viewport.
 */
import type { InspectCommand } from './inspect';
import type { DataToolsCommand } from './sheetDataTools';
import type { PictureCommand } from './picture';
import type { SparklineCommand } from './sparkline';
import type { TableCommand } from './sheetTable';
import type {
  EquationInfo,
  EquationTemplate,
  GlyphOutline,
  MathSection,
  PageDisplayList,
  SheetPeer,
  SlideCommand,
  SlideMathState,
  SlideSmartArtColors,
  SlideSmartArtItem,
  SlideSmartArtLayout,
  SlideSmartArtStyle,
} from './types';

export interface SheetSummary {
  name: string;
  lastRow: number | null;
  lastCol: number | null;
  frozenRows: number;
  frozenCols: number;
  /** Columns run right to left (§18.3.1.87 `rightToLeft`; absent: left to right). */
  rtl?: boolean;
  /** A chart sheet (§18.3.1.12): one chart and no cells; nothing on it can be changed. */
  noCells?: boolean;
  hidden: boolean;
  /** Hidden row spans `[first, last]` (hidden or filtered out). */
  hiddenRows: [number, number][];
  hiddenCols: [number, number][];
  /** AutoFilter range `[r0, c0, r1, c1]`. */
  autoFilter: [number, number, number, number] | null;
  /** The AutoFilter or a table has a filter set (absent: none). */
  filtered?: boolean;
  /** Merged ranges `[r0, c0, r1, c1]`. */
  merges: [number, number, number, number][];
  charts: number;
  /** Number of pictures, shapes and groups that are shown (absent: none). */
  shapes?: number;
  /** Number of pivot tables on the sheet. */
  pivots: number;
  /** `sheetProtection/@sheet` (ECMA-376 Part 1, §18.3.1.85). */
  protected: boolean;
  /** `tabColor` as `RRGGBB` (§18.3.1.93). */
  tabColor: string | null;
  /** The sheet has page breaks set by hand (absent when it has none). */
  manualBreaks?: boolean;
  /** The row / column outline (absent when the sheet has none). */
  outline?: SheetOutlineInfo;
}

/** A line of Workbook Statistics; what is absent there is none of and is not listed. */
export type SheetStatName =
  'cells' | 'tables' | 'pivots' | 'formulas' | 'charts' | 'objects' | 'comments' | 'notes';

/** Review › Workbook Statistics. */
export interface SheetStats {
  /** Last cell in use of the current sheet, `null` when it is empty. */
  end: string | null;
  sheet: Partial<Record<SheetStatName, number>>;
  workbook: Partial<Record<SheetStatName | 'sheets', number>>;
}

/** One group of the outline bar (`bo_sheet::outline::OutlineGroup`). */
export interface SheetOutlineGroup {
  /** 1 = outermost. */
  level: number;
  first: number;
  last: number;
  /** Summary row / column (where the +/− button sits), `null` at the sheet edge. */
  summary: number | null;
  /** Every row / column of the detail is hidden. */
  collapsed: boolean;
}

/** Row / column outline of a sheet (`bo_engine::OutlineInfo`). */
export interface SheetOutlineInfo {
  rowLevels: number;
  colLevels: number;
  rows: SheetOutlineGroup[];
  cols: SheetOutlineGroup[];
}

/** A threaded comment thread anchored on a cell. */
export interface SheetThreadInfo {
  id: string;
  row: number;
  col: number;
  /** A1 reference. */
  cell: string;
  done: boolean;
  /** First comment, then the replies. */
  comments: import('./people').ThreadCommentInfo[];
}

/** A note of a cell (§18.7.3 `comment`): the old kind, without replies. */
export interface SheetNote {
  row: number;
  col: number;
  /** A1 reference. */
  cell: string;
  author: string;
  text: string;
  runs: {
    text: string;
    font?: string | null;
    size?: number | null;
    bold?: boolean;
    italic?: boolean;
    strike?: boolean;
    underline?: boolean;
    color?: string | null;
  }[];
  /** Always shown, not only under the pointer. */
  visible: boolean;
  /** `#RRGGBB`; none: the colour of notes. */
  fill: string | null;
  /** Its box and its cell on the drawn grid (points), when a view was given and they are on it. */
  rect?: { x: number; y: number; w: number; h: number } | null;
  at?: { x: number; y: number; w: number; h: number } | null;
}

export interface WorkbookInfo {
  name: string;
  sheets: SheetSummary[];
  /** Saved with a password ([MS-OFFCRYPTO]). */
  encrypted: boolean;
  /** Has a VBA project / macro sheets (kept, never run). */
  macros: boolean;
  /**
   * What the opened `.xls` / `.xlsb` has and the reader leaves out, so saving drops it:
   * `charts`, `pictures`, `validation`… (`bo_binary::Lost`).
   */
  lost?: string[];
  /** `workbookProtection/@lockStructure` (§18.2.29). */
  structureLocked: boolean;
  /** Shared for several people the old way: it has a revision log (§18.11). */
  shared?: boolean;
  /** Cells converted from TCVN3 / VNI fonts to Unicode on open (undo restores them). */
  legacyConverted?: number;
  /** Package variant the next `.xlsx` save produces (`xlsx`, `xlsm`, `xltx`, `xltm`). */
  variant?: string;
  /** The VBA project of the opened `.xls` was signed: the signature is left out on save. */
  vbaSignatureDropped?: boolean;
  /** Number of links to other workbooks (absent: none). */
  links?: number;
  /** Number of defined names people see (absent: none). */
  names?: number;
  /** Number of cells with a comment thread in the workbook (absent: none). */
  threads?: number;
  /** There is an edit to undo / an undone one to redo (absent: not known). */
  canUndo?: boolean;
  canRedo?: boolean;
}

/** What stays allowed on a protected sheet (§18.3.1.85, inverted flags). */
export interface SheetPermissions {
  selectLockedCells: boolean;
  selectUnlockedCells: boolean;
  formatCells: boolean;
  formatColumns: boolean;
  formatRows: boolean;
  insertColumns: boolean;
  insertRows: boolean;
  insertHyperlinks: boolean;
  deleteColumns: boolean;
  deleteRows: boolean;
  sort: boolean;
  autoFilter: boolean;
  pivotTables: boolean;
  objects: boolean;
}

export interface ProtectionState {
  sheet: { protected: boolean; hasPassword: boolean; allow: SheetPermissions };
  workbook: { structure: boolean; windows: boolean; hasPassword: boolean };
}

/** Status-bar figures of a (multi-range) selection. */
export interface RangeStats {
  sum: number;
  count: number;
  numbers: number;
  average: number | null;
  /** Smallest / largest number (`null` without numbers; absent from older engines). */
  min?: number | null;
  max?: number | null;
  /** The figures in the number format of the active cell (when it was named). */
  texts?: { sum?: string; average?: string; min?: string; max?: string };
}

/** Result of the `flashFill` command. */
export interface FlashFillResult {
  /** A consistent, unambiguous pattern was found. */
  found: boolean;
  /** Cells filled. */
  filled: number;
}

/** A defined name (`nameList`). */
export interface DefinedNameInfo {
  name: string;
  /** With its `=`: `=Sheet1!$B$2:$B$4`. */
  refersTo: string;
  /** Sheet index, or null for the workbook. */
  scope: number | null;
  comment: string | null;
}

/** How the fill handle fills (`autofill` command). */
export type AutoFillMode = 'auto' | 'toggle' | 'copy' | 'series' | 'formats' | 'values';

/** Result of the `sortRegion` command. */
export interface SortRegion {
  /** The range a quick sort uses (a single cell's current region). */
  range: SheetRange;
  /** Whether its first row looks like column labels. */
  hasHeader: boolean;
  /** The current region around the selection's first cell. */
  around: SheetRange;
}

/** Engine error text of an edit refused by sheet protection. */
export const SHEET_PROTECTED = 'sheet protected';
/** Engine error text of a sheet operation refused by workbook protection. */
export const WORKBOOK_PROTECTED = 'workbook protected';
/** Engine error text of an edit that would change only some cells of an array formula. */
export const ARRAY_PART = 'part of an array';
/** Refusal of an edit that would write under a merged range or cut through one. */
export const MERGED_PART = 'part of a merged cell';
/** Refusal of a fill or a sort over merged ranges that are not all alike. */
export const MERGED_SIZE = 'merged cells of different sizes';

/** Refusal of inserted or deleted cells that would tear a table or a pivot report. */
export const TABLE_PART = 'part of a table';
/** Refusal of a sort in an own view of the sheet: it would move the cells of everybody. */
export const OWN_VIEW_SORT = 'sorting moves the shared cells';
/** Engine error text of a wrong sheet / workbook protection password. */
export const WRONG_PROTECTION_PASSWORD = 'wrong protection password';

export type SheetHit =
  | { kind: 'cell'; row: number; col: number }
  | { kind: 'columnHeader'; col: number }
  | { kind: 'rowHeader'; row: number }
  /** Near the right edge of a column header (drag to resize, double-click to autofit). */
  | { kind: 'columnEdge'; col: number }
  | { kind: 'rowEdge'; row: number }
  | { kind: 'filterButton'; row: number; col: number }
  /** A chart, and the cell under the point. */
  | { kind: 'chart'; index: number; row: number; col: number }
  /** A SmartArt diagram (CORE-SMART-005), and the cell under the point. */
  | { kind: 'smartArt'; index: number; row: number; col: number }
  /** A picture, shape or group of shapes, and the cell under the point. */
  | { kind: 'shape'; index: number; row: number; col: number }
  | { kind: 'corner' }
  | { kind: 'none' };

export interface ScreenRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface CellDetails {
  address: string;
  /** Editable input (`=FORMULA`, number, text). */
  input: string;
  /** Formatted display text. */
  display: string;
  /**
   * Range (`A1:B3`) of the legacy array formula the cell belongs to: `input` is then the
   * formula in braces (`{=…}`) and only the whole range can be changed.
   */
  array?: string;
}

/** The visible window of a sheet. */
export interface SheetView {
  sheet: number;
  scrollX: number;
  scrollY: number;
  width: number;
  height: number;
  /** The sheet runs right to left: for the layers drawn over the grid (the engine knows). */
  rtl?: boolean;
}

/**
 * `html`: every sheet as an HTML table; `html-sheet`: the given sheet only; `mht`: the
 * tables as a single-file web page; `xml`: Flat OPC
 * of the `.xlsx` package (CORE-FMT-003).
 */
export type SheetSaveFormat =
  | 'xlsx'
  /** An `.xlsx` that remembers what the opened `.xls` / `.xlsb` has more (AutoRecover). */
  | 'recovery'
  | 'csv'
  | 'ods'
  | 'html'
  | 'html-sheet'
  | 'mht'
  | 'xml'
  // The given sheet as SYLK, DIF or formatted text, space delimited (CORE-FMT-004).
  | 'slk'
  | 'dif'
  | 'prn';

// ------------------------------------------------- editing commands (mirrors bo_engine::sheet::cmd)

/** Zero-based inclusive range. */
export interface SheetRange {
  r0: number;
  c0: number;
  r1: number;
  c1: number;
}

/** Partial cell formatting; colours are `RRGGBB` (`''` = automatic / no fill). */
export interface StylePatch {
  numFmt?: string;
  fontName?: string;
  /** With `fontName`: the font follows the headings (`major`) or the text of the theme. */
  fontScheme?: 'major' | 'minor';
  fontSize?: number;
  bold?: boolean;
  italic?: boolean;
  underline?: 'none' | 'single' | 'double' | 'singleAccounting' | 'doubleAccounting';
  strike?: boolean;
  fontColor?: string;
  fillColor?: string;
  hAlign?: string;
  vAlign?: string;
  wrap?: boolean;
  indent?: number;
  rotation?: number;
  /** `alignment/@shrinkToFit` (§18.8.1). */
  shrink?: boolean;
  /** `protection/@locked` (§18.8.33). */
  locked?: boolean;
  /** `protection/@hidden` (§18.8.33). */
  formulaHidden?: boolean;
  /** Pattern of the fill (§18.18.55); `keep`: each cell keeps its own, only colours change. */
  fillPattern?: string;
  patternColor?: string;
  gradient?: CellGradient;
  vertAlign?: string;
  /** 0 context, 1 left-to-right, 2 right-to-left. */
  readingOrder?: number;
  justifyLastLine?: boolean;
}

/** A gradient fill (§18.8.24). */
export interface CellGradient {
  /** From an inner rectangle (`inner`: distances 0–1 from left, right, top, bottom). */
  path: boolean;
  /** Angle of a linear gradient, clockwise from left to right. */
  degree: number;
  inner: [number, number, number, number];
  /** Position 0–1 and `RRGGBB`. */
  stops: [number, string][];
}

/** The lines a selection can have (§18.8.4). */
export type EdgeName =
  | 'top'
  | 'innerHorizontal'
  | 'bottom'
  | 'left'
  | 'innerVertical'
  | 'right'
  | 'diagonalUp'
  | 'diagonalDown';

/** A line: style (`''` = none) and `RRGGBB` (`''` = automatic). */
export interface EdgeLine {
  style: string;
  color: string;
}

export interface FillState {
  /** `none`, `solid` or a pattern. */
  pattern: string;
  color: string;
  patternColor: string;
  gradient: CellGradient | null;
}

/** What the selected cells share (`rangeFormat`); `null`: they differ. */
export interface RangeFormat {
  numFmt: string | null;
  fontName: string | null;
  fontSize: number | null;
  bold: boolean | null;
  italic: boolean | null;
  underline: string | null;
  strike: boolean | null;
  vertAlign: string | null;
  fontColor: string | null;
  fill: FillState | null;
  hAlign: string | null;
  vAlign: string | null;
  wrap: boolean | null;
  indent: number | null;
  rotation: number | null;
  shrink: boolean | null;
  readingOrder: number | null;
  justifyLastLine: boolean | null;
  locked: boolean | null;
  formulaHidden: boolean | null;
  merged: boolean | null;
  hasRows: boolean;
  hasCols: boolean;
  edges: Record<EdgeName, EdgeLine | null>;
  normalFont: [string, number, string?];
  customFormats: string[];
}

/** A value shown in a number format (`numberSamples`). */
export interface NumberSample {
  text: string;
  color: string | null;
  /** The code can be read. */
  valid: boolean;
}

export type BorderPreset =
  'outline' | 'all' | 'inside' | 'none' | 'top' | 'bottom' | 'left' | 'right';

export interface BorderSpec {
  preset: BorderPreset;
  style?: string;
  color?: string | null;
}

export interface CellFormatState {
  numFmt: string;
  fontName: string;
  fontSize: number;
  bold: boolean;
  italic: boolean;
  underline: string;
  strike: boolean;
  fontColor: string;
  /** The colours as a patch takes them: `RRGGBB@index,tint` for one of the theme. */
  fontColorText?: string;
  fillColorText?: string;
  fillColor: string;
  hAlign: string;
  vAlign: string;
  wrap: boolean;
  indent: number;
  rotation: number;
  /** Shrink to fit (`shrinkToFit`). */
  shrink?: boolean;
  /** top, right, bottom, left line styles (`''` = none). */
  borders: [string, string, string, string];
  styleName: string;
  merged: boolean;
  locked: boolean;
  formulaHidden: boolean;
}

export interface CfStyle {
  fill?: string;
  fontColor?: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
  /** Colour of a thin line around the cell. */
  border?: string | null;
  /** Number format code. */
  numFmt?: string | null;
}

export type CfRuleSpec =
  | { kind: 'cellIs'; operator: string; formula1: string; formula2?: string; style: CfStyle }
  | { kind: 'expression'; formula: string; style: CfStyle }
  | {
      kind: 'containsText';
      text: string;
      match?: 'containsText' | 'notContainsText' | 'beginsWith' | 'endsWith';
      style: CfStyle;
    }
  | {
      kind: 'content';
      content: 'containsBlanks' | 'notContainsBlanks' | 'containsErrors' | 'notContainsErrors';
      style: CfStyle;
    }
  | {
      kind: 'aboveAverage';
      below?: boolean;
      equal?: boolean;
      /** Standard deviations away from the average, 0: the average itself. */
      stdDev?: number;
      style: CfStyle;
    }
  /** Dates around today (`today`, `last7Days`, `thisMonth`…: ST_TimePeriod). */
  | { kind: 'timePeriod'; period: string; style: CfStyle }
  | { kind: 'top10'; rank: number; bottom?: boolean; percent?: boolean; style: CfStyle }
  | { kind: 'duplicateValues'; unique?: boolean; style: CfStyle }
  | {
      kind: 'colorScale';
      minColor: string;
      midColor?: string | null;
      maxColor: string;
      /** Where the colours stand (lowest value, 50th percentile, highest value). */
      min?: CfvoSpec | null;
      mid?: CfvoSpec | null;
      max?: CfvoSpec | null;
    }
  | { kind: 'dataBar'; color: string; options?: DataBarOptions }
  | { kind: 'iconSet'; set: string; reverse?: boolean; options?: IconSetOptions };

/** A data bar / icon set threshold (ECMA-376 §18.3.1.11 `cfvo`). */
export interface CfvoSpec {
  /** num, percent, percentile, formula, min, max; data bars also autoMin / autoMax. */
  kind: string;
  value?: string | null;
  /** The band starts at values ≥ the threshold (false: >). */
  gte?: boolean;
}

/** Data bar options ([MS-XLSX] x14 dataBar: negative bars, axis, border, gradient). */
export interface DataBarOptions {
  min: CfvoSpec;
  max: CfvoSpec;
  minLength?: number;
  maxLength?: number;
  gradient?: boolean;
  border?: boolean;
  borderColor?: string | null;
  negativeColor?: string | null;
  negativeBorderColor?: string | null;
  negativeSameColor?: boolean;
  negativeSameBorder?: boolean;
  /** automatic | middle | none */
  axisPosition?: string;
  axisColor?: string | null;
  /** context | leftToRight | rightToLeft */
  direction?: string;
  showValue?: boolean;
}

/** An icon of a custom icon set ([MS-XLSX] x14:cfIcon). */
export interface CfIconSpec {
  set: string;
  id: number;
}

/** Icon set options: thresholds above the lowest band, icon only, custom icons. */
export interface IconSetOptions {
  thresholds: CfvoSpec[];
  showValue?: boolean;
  icons?: CfIconSpec[];
}

/** What Go To Special looks for. */
export type SpecialKind =
  | 'comments'
  | 'constants'
  | 'formulas'
  | 'blanks'
  | 'currentArray'
  | 'rowDifferences'
  | 'columnDifferences'
  | 'precedents'
  | 'dependents'
  | 'lastCell'
  | 'visible'
  | 'conditionalFormats'
  | 'validation';

export type ValueKind = 'numbers' | 'text' | 'logicals' | 'errors';

export interface SpecialCells {
  ranges: SheetRange[];
  /** More separate ranges than a selection holds. */
  tooMany: boolean;
  /** Precedents and dependents of another sheet. */
  sheet?: number;
}

/** A search with everything the Find dialog offers. `query`: `*`, `?` and `~`. */
export interface FindSpec {
  query: string;
  matchCase?: boolean;
  wholeCell?: boolean;
  lookIn?: 'formulas' | 'values' | 'notes' | 'comments';
  byColumns?: boolean;
  /** One sheet; left out: the workbook. */
  sheet?: number | null;
  /** Only these cells of the sheet; empty: all. */
  ranges?: SheetRange[];
  /** Formatting the cells must have. */
  format?: StylePatch | null;
}

export interface FoundCell extends CellAt {
  sheetName: string;
  /** Defined name of the cell. */
  name: string;
  value: string;
  formula: string;
}

export interface FoundCells {
  matches: FoundCell[];
  /** The list was cut. */
  more: boolean;
}

/** One side of copied cells (Paste Special). */
export type PasteAspect = 'numberFormats' | 'widths' | 'comments' | 'validation' | 'link';

/** A rule listed by the conditional formatting rules manager (`listCf`). */
export interface CfRuleInfo {
  block: number;
  rule: number;
  priority: number;
  kind: string;
  range: string;
  stopIfTrue: boolean;
  pivot: boolean;
  ext: boolean;
  spec: CfRuleSpec | null;
}

/** A change made in the rules manager (`editCf`). */
export type CfOp =
  | { op: 'moveUp' }
  | { op: 'moveDown' }
  | { op: 'delete' }
  | { op: 'stopIfTrue'; value: boolean }
  | { op: 'setRange'; range: string }
  | { op: 'replace'; rule: CfRuleSpec };

export interface ValidationSpec {
  kind: string;
  operator?: string;
  formula1: string;
  formula2?: string;
  allowBlank?: boolean;
  errorTitle?: string;
  error?: string;
  errorStyle?: string;
  prompt?: string;
  promptTitle?: string;
  /** Show the input message / error alert (default true). */
  showInput?: boolean;
  showError?: boolean;
  /** Lists: offer the in-cell drop-down (default true). */
  inCellDropdown?: boolean;
}

/** The data validation of a selection (`validationRules`), its texts in the user's notation. */
export interface ValidationRules {
  /** No rule, one rule on all cells, one on some of them, or different rules. */
  coverage: 'none' | 'all' | 'part' | 'mixed';
  /** The active cell's rule, else the first one found. */
  rule: Required<ValidationSpec> | null;
}

/** Why `setValidationRule` changed nothing, and the box to go back to. */
export interface ValidationProblem {
  problem:
    | 'missing'
    | 'notNumber'
    | 'notWhole'
    | 'notDate'
    | 'notTime'
    | 'order'
    | 'badFormula'
    | 'listShape'
    | 'listTooLong'
    /** The formula gives an error now; `confirmed` keeps it. */
    | 'error';
  field: 'formula1' | 'formula2';
}

export interface FilterSpec {
  values?: string[];
  conditions?: { operator: string; value: string }[];
  and?: boolean;
  /** Years (or months of a year) to keep. */
  dates?: { year: number; month?: number }[];
  /** Relative date / average filter (`today`, `thisMonth`, `lastYear`, `aboveAverage`, …). */
  dynamic?: string;
  /** Keep cells filled with / written in this `RRGGBB` colour. */
  cellColor?: string;
  fontColor?: string;
  /** Keep the largest (`top`, default) or smallest `val` items, or `val` percent of them. */
  top10?: { top?: boolean; percent?: boolean; val: number };
  /** Keep cells showing icon `id` of conditional-format icon set `set` (no `id`: no icon). */
  icon?: { set: string; id?: number };
}

/** A conditional-format icon: icon set name and zero-based icon. */
export interface SheetIcon {
  set: string;
  id: number;
}

/** Result of `advancedFilter`. */
export interface AdvancedFilterResult {
  matched: number;
  hidden: number;
  list: SheetRange;
  extract: SheetRange | null;
}

/** One sort level; `col` is the key row when sorting left to right. */
export interface SortKeySpec {
  col: number;
  descending?: boolean;
  caseSensitive?: boolean;
  by?: 'value' | 'cellColor' | 'fontColor' | 'icon';
  /** `RRGGBB` of a colour key. */
  color?: string;
  /** Icon of an icon key. */
  iconSet?: string;
  iconId?: number;
  /** Custom order of a value key (entries first, in this order). */
  customList?: string[];
}

export type PasteMode = 'all' | 'values' | 'formats' | 'formulas';

/** Aggregation of a pivot value field (ECMA-376 `ST_DataConsolidateFunction`). */
export type PivotFunction =
  | 'sum'
  | 'count'
  | 'average'
  | 'max'
  | 'min'
  | 'product'
  | 'countNums'
  | 'stdDev'
  | 'stdDevp'
  | 'var'
  | 'varp';

/** "Show values as" (ECMA-376 `ST_ShowDataAs` plus the x14 calculations). */
export type PivotShowAs =
  | 'normal'
  | 'difference'
  | 'percent'
  | 'percentDiff'
  | 'runTotal'
  | 'percentOfRow'
  | 'percentOfCol'
  | 'percentOfTotal'
  | 'index'
  | 'percentOfParentRow'
  | 'percentOfParentCol'
  | 'percentOfParent'
  | 'percentOfRunningTotal'
  | 'rankAscending'
  | 'rankDescending';

/** `baseItem` values meaning the previous / next item. */
export const PIVOT_BASE_PREVIOUS = 1048828;
export const PIVOT_BASE_NEXT = 1048829;

export interface PivotValueSpec {
  field: number;
  function?: PivotFunction;
  /** Caption; omitted = "<Function> of <field>". */
  name?: string;
  showAs?: PivotShowAs;
  baseField?: number;
  baseItem?: number;
  /** Number format code; omitted = from the source column. */
  numFmt?: string;
}

export type PivotLayout = 'compact' | 'outline' | 'tabular';
export type PivotSort = 'manual' | 'ascending' | 'descending';

/** Settings of a row / column field (`pivotField`). */
export interface PivotFieldOptions {
  subtotal: boolean;
  subtotalTop: boolean;
  blankRow: boolean;
  repeatLabels: boolean;
  sort: PivotSort;
  /** Sort by this value field (index) instead of by label. */
  sortBy: number | null;
  /** Hidden item indices. */
  hidden: number[];
  /** Collapsed item indices. */
  collapsed?: number[];
}

/** ECMA-376 `ST_PivotFilterType` values used by label, value and top-N filters. */
export type PivotFilterType =
  | 'count'
  | 'percent'
  | 'sum'
  | 'captionEqual'
  | 'captionNotEqual'
  | 'captionBeginsWith'
  | 'captionNotBeginsWith'
  | 'captionEndsWith'
  | 'captionNotEndsWith'
  | 'captionContains'
  | 'captionNotContains'
  | 'captionGreaterThan'
  | 'captionGreaterThanOrEqual'
  | 'captionLessThan'
  | 'captionLessThanOrEqual'
  | 'captionBetween'
  | 'captionNotBetween'
  | 'valueEqual'
  | 'valueNotEqual'
  | 'valueGreaterThan'
  | 'valueGreaterThanOrEqual'
  | 'valueLessThan'
  | 'valueLessThanOrEqual'
  | 'valueBetween'
  | 'valueNotBetween'
  | PivotDateFilterType;

/** Date filters of `ST_PivotFilterType`: fixed dates (ISO `yyyy-mm-dd` or serials) and periods. */
export const PIVOT_DATE_FILTERS = [
  'dateEqual',
  'dateNotEqual',
  'dateOlderThan',
  'dateOlderThanOrEqual',
  'dateNewerThan',
  'dateNewerThanOrEqual',
  'dateBetween',
  'dateNotBetween',
  'tomorrow',
  'today',
  'yesterday',
  'nextWeek',
  'thisWeek',
  'lastWeek',
  'nextMonth',
  'thisMonth',
  'lastMonth',
  'nextQuarter',
  'thisQuarter',
  'lastQuarter',
  'nextYear',
  'thisYear',
  'lastYear',
  'yearToDate',
  'Q1',
  'Q2',
  'Q3',
  'Q4',
  'M1',
  'M2',
  'M3',
  'M4',
  'M5',
  'M6',
  'M7',
  'M8',
  'M9',
  'M10',
  'M11',
  'M12',
] as const;
export type PivotDateFilterType = (typeof PIVOT_DATE_FILTERS)[number];

/** A label / value / top-N filter of a row or column field. */
export interface PivotFieldFilter {
  field: number;
  kind: PivotFilterType;
  /** Value field index (value and top-N filters). */
  measure: number;
  value1: string;
  value2: string;
  /** Top-N: top (true) or bottom. */
  top: boolean;
  count: number;
}

/** `pivotTableStyleInfo`. */
export interface PivotStyle {
  name: string;
  rowHeaders: boolean;
  colHeaders: boolean;
  rowStripes: boolean;
  colStripes: boolean;
  lastColumn: boolean;
}

/** Options of the whole report (`PivotOptions` of `bo-model`, §18.10.1.73). */
export type PivotOptions = {
  mergeItem: boolean;
  indent: number;
  pageOverThenDown: boolean;
  pageWrap: number;
  showError: boolean;
  errorCaption: string;
  showMissing: boolean;
  missingCaption: string;
  autofit: boolean;
  preserveFormatting: boolean;
  subtotalHiddenItems: boolean;
  multipleFieldFilters: boolean;
  customListSort: boolean;
  showDrill: boolean;
  showDataTips: boolean;
  showHeaders: boolean;
  gridDropZones: boolean;
  fieldListSortAscending: boolean;
  printDrill: boolean;
  itemPrintTitles: boolean;
  fieldPrintTitles: boolean;
  altText: string;
  altTextSummary: string;
};

/**
 * Report settings sent with `pivotUpdate` (omitted = unchanged, also inside `fieldOptions`;
 * `options` is sent whole).
 */
export type PivotSettings = {
  layout?: PivotLayout;
  rowGrandTotals?: boolean;
  colGrandTotals?: boolean;
  fieldOptions?: (Partial<PivotFieldOptions> & { field: number })[];
  fieldFilters?: PivotFieldFilter[];
  style?: PivotStyle;
  /** Several value fields listed down the rows (`dataOnRows`). */
  dataOnRows?: boolean;
  /** New name of the PivotTable. */
  name?: string;
  options?: PivotOptions;
};

/** Grouping of a field as listed by `pivots`. */
export type PivotGroupInfo =
  | {
      by: 'dates';
      years: boolean;
      quarters: boolean;
      months: boolean;
      days: boolean;
      start: number;
      end: number;
    }
  | { by: 'numbers'; start: number; end: number; interval: number }
  | { by: 'derived'; base: number | null }
  | { by: 'discrete' };

/** Report filter: shown item indices (empty = all). */
export interface PivotFilterSpec {
  field: number;
  items?: number[];
}

/** Captions written into pivot report cells (localized by the UI). */
export interface PivotLabels {
  grandTotal?: string;
  /** Header of the one value column in the classic layout. */
  total?: string;
  /** Grand total of one of several value fields; `{value}` is replaced by its name. */
  totalOf?: string;
  values?: string;
  all?: string;
  multiple?: string;
  blank?: string;
  column?: string;
  name?: string;
  /** Subtotal caption; `{item}` is replaced by the item. */
  subtotal?: string;
  rowLabels?: string;
  colLabels?: string;
  /** Short month names, January first (date grouping). */
  months?: string[];
  /** Quarter caption; `{n}` is replaced by 1–4. */
  quarter?: string;
  yearsField?: string;
  quartersField?: string;
  monthsField?: string;
  /** Caption of a manual group; `{n}` is replaced by its number. */
  group?: string;
}

/** A type alias (not an interface) so commands keep an implicit index signature. */
export type PivotAreas = {
  rows: number[];
  cols: number[];
  values: PivotValueSpec[];
  filters: PivotFilterSpec[];
};

/** A pivot table and its field list (`pivots` command). */
/** The active field of a pivot table: an axis or filter `field`, or a `value` field. */
export interface PivotActiveField {
  name: string;
  /** Cache field. */
  field?: number;
  /** Index into the value fields. */
  value?: number;
}

export interface PivotInfo {
  index: number;
  name: string;
  /** Other pivot tables on the same cache (shared groupings and calculated fields). */
  sharedWith?: { sheet: number; sheetName: string; name: string }[];
  /**
   * The + / − buttons in front of the outer items: row, column and the left edge of the button
   * in points from the edge of the cell where the text starts.
   */
  drill?: [number, number, number][];
  /** The value cells of the report (`null` without value fields). */
  dataArea?: SheetRange | null;
  location: SheetRange;
  /** Cells taken by the report, report filters included. */
  area: SheetRange;
  source: string | null;
  /** The source is the workbook data model (fields are `Table[Column]` or `[Measure]`). */
  model?: boolean;
  fields: {
    name: string;
    /** Data model: table of the field (`null` for a measure). */
    table?: string | null;
    /** Data model: column (or measure) name. */
    column?: string | null;
    /** Data model: a measure (value field only). */
    measure?: boolean;
    items: string[];
    /** Formula of a calculated field. */
    formula: string | null;
    /** Calculated or grouping field (no source column). */
    derived: boolean;
    /** Dates (date number format or date grouping). */
    date: boolean;
    /** Every item is a number (a date counts as one). */
    numbers?: boolean;
    group: PivotGroupInfo | null;
  }[];
  rows: number[];
  cols: number[];
  values: {
    field: number;
    function: PivotFunction;
    name: string | null;
    showAs: PivotShowAs;
    baseField: number;
    baseItem: number;
    numFmt: string | null;
  }[];
  filters: { field: number; items: number[] }[];
  layout: PivotLayout;
  rowGrandTotals: boolean;
  colGrandTotals: boolean;
  /** Settings of every cache field. */
  fieldOptions: PivotFieldOptions[];
  fieldFilters: PivotFieldFilter[];
  style: PivotStyle | null;
  dataOnRows: boolean;
  options?: PivotOptions;
  /** Calculated items (`calculatedItems`). */
  calcItems: { field: number; name: string; formula: string }[];
}

/**
 * Cells named by a text (`goTo`), or why it names none: `known` = a name nothing has yet,
 * `valid` = neither cells nor a name, `hidden` = on a hidden sheet, `cells` = a name of
 * something else.
 */
export type SheetTarget =
  | { sheet: number; ranges: SheetRange[]; not?: undefined }
  | { not: 'known' | 'valid' | 'hidden' | 'cells' };

export interface CellAt {
  sheet: number;
  row: number;
  col: number;
}

/** Solver constraint relation (`bo_sheet::solver::Relation`); `dif` = permutation of 1..n. */
export type SolverRelation = 'le' | 'ge' | 'eq' | 'int' | 'bin' | 'dif';
/** Solver method (`bo_sheet::solver::Method`). */
export type SolverMethod = 'simplex' | 'nonlinear' | 'evolutionary';
/** Solver report (`bo_sheet::solver_report::ReportKind`). */
export type SolverReportKind = 'answer' | 'sensitivity' | 'limits';
/** Solver options (`bo_sheet::solver::Options`); omitted fields use method defaults. */
export interface SolverOptions {
  maxTimeMs?: number;
  maxIterations?: number;
  precision?: number;
  convergence?: number;
  multistart?: boolean;
  starts?: number;
  seed?: number;
  population?: number;
  mutation?: number;
  maxSubproblems?: number;
}
/** Result of the `solve` command. */
export interface SolverResult {
  status:
    'optimal' | 'infeasible' | 'unbounded' | 'notLinear' | 'error' | 'missingBounds' | 'limit';
  objective: number;
  values: [[number, number], number][];
  /** Report sheets written (with `reports`). */
  reports?: { kind: SolverReportKind; sheet: number }[];
}

/** Kinds of objects over the cells. */
export type SheetDrawingKind = 'shapeGroup' | 'smartArt' | 'chart' | 'slicer' | 'timeline';

/** An object over the cells: its place in the list of its kind and its anchor cells. */
/** The hyperlink of an object: an address or a place of the workbook. */
export interface SheetObjectLink {
  target: string | null;
  location: string | null;
  tooltip: string | null;
}

export interface SheetDrawing {
  kind: SheetDrawingKind;
  index: number;
  from: [number, number];
  to: [number, number];
  /** Name of a picture, shape or group. */
  name?: string | null;
  /** Its alt text. */
  descr?: string | null;
  object?: 'shape' | 'picture' | 'line' | 'group';
  /** A hidden picture, shape or group. */
  hidden?: boolean;
  /** Degrees it is turned clockwise; `rect` is its box before that. */
  rotation?: number;
  /** A group of several objects. */
  group?: boolean;
  /** Whether it can be turned: not a chart, nor a group with one. */
  turns?: boolean;
  /** A shape that may have text. */
  takesText?: boolean;
  link?: SheetObjectLink | null;
  /** The macro assigned to it; it is never run. */
  macro?: string | null;
  /** A shape with an equation: a double click edits it. */
  equation?: boolean;
  /** Hand drawing. */
  ink?: boolean;
  /** Sizing from a corner keeps the proportions. */
  lockAspect?: boolean;
  /** Box on the drawn grid in points, when a view was given (`null`: not on it). */
  rect?: ScreenRect | null;
}

/** Objects of a sheet by their places in its lists (an alias: see `commandShape.test.ts`). */
export type SheetObjects = {
  /** Pictures, shapes and groups. */
  indexes: readonly number[];
  charts?: readonly number[];
};

/** Where `alignShapes` puts objects. */
export type SheetShapeAlign =
  'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' | 'distributeH' | 'distributeV';

/** Equations of a shape (`equation`): `null` is one the linear format cannot hold. */
/** The caret in an equation as the engine takes it back. */
export interface MathCaret {
  /** Which equation of the object. */
  index: number;
  path: [number, number][];
  offset: number;
  selected?: boolean;
  text?: boolean | null;
}

/** Answer of `shapeMath`. */
export interface SheetMathResult {
  /** Points of the sheet; `null` when the caret is in no equation. */
  math: SlideMathState | null;
  /** The object `[x, y, width, height]`, points of the sheet. */
  frame: [number, number, number, number];
  caret: MathCaret | null;
  changed: boolean;
  /** It typed or took back one character. */
  typed: boolean;
  /** The equation was empty and its object went. */
  gone: boolean;
  /** `mathUnsupported`: markup the caret cannot go into. */
  error?: string | null;
  structures?: MathSection[] | null;
}

export interface SheetEquations {
  items: (EquationInfo | null)[];
  templates: EquationTemplate[];
}

/** Text of a shape and how it is drawn (`shapeText`); points. */
export interface SheetShapeText {
  text: string;
  font: string;
  bold: boolean;
  italic: boolean;
  size: number;
  /** `#RRGGBB`. */
  color: string;
  align: 'left' | 'center' | 'right' | 'justify';
  anchor: 'top' | 'middle' | 'bottom';
  /** Left, top, right, bottom. */
  insets: [number, number, number, number];
  wrap: boolean;
  /** Degrees. */
  rotation: number;
}

/** Copied cells as they go to other windows (`data`) and programs (`html`). */
export interface SheetClipData {
  data?: string;
  html?: string;
  /** Too much of it for more than text, or without its pictures. */
  left: boolean;
}

/** A sheet editing command (`bo_engine::sheet::SheetCommand`). */
export type SheetCommand =
  | import('./security').SecurityCommand
  /** Macro source of the open file, read-only (CORE-VBA-002) → `VbaProjectInfo`. */
  | import('./vba').VbaCommand
  | DataToolsCommand
  /** Get & Transform data (SHEET-PQ-001). */
  | import('./sheetQuery').SheetQueryCommand
  /** Data model: tables, relationships, measures (SHEET-DM-001). */
  | import('./sheetModel').SheetModelCommand
  /** Formula auditing and calculation (SHEET-AUDIT-001). */
  | import('./audit').AuditCommand
  /** Spelling and grammar of text cells (CORE-SPELL-006). */
  | import('./spelling').SheetSpellCommand
  /** Show Changes: compare with another version (CORE-VERSION-001) → `SheetCompareResult`. */
  | import('./versions').CompareWorkbookCommand
  /** Workbook views (SHEET-VIEW-001). */
  | import('./sheetViews').SheetViewCommand
  | import('./sheetLooks').SheetLookCommand
  /** Hand drawing over the cells (CORE-INK-001). */
  | import('./sheetInk').SheetInkCommand
  | { cmd: 'presets' }
  /** File › Info document properties (CORE-UI-002) → `DocProperties`. */
  | import('./docProperties').DocPropertiesCommand
  /** Check document (CORE-INSPECT-001) → `InspectReport`. */
  | InspectCommand
  /** Sparklines (SHEET-SPARK-001). */
  | SparklineCommand
  /** Quick Analysis and recommended charts (CORE-DESIGN-001), read only. */
  | import('./designIdeas').QuickAnalysisCommand
  /** Checkboxes and pictures in cells, IMAGE pictures (SHEET-CELL-001). */
  | import('./cellMedia').CellMediaCommand
  /** Tables (SHEET-TABLE-001). */
  | TableCommand
  /**
   * Choices of the next `exportPdf` (CORE-FMT-002): PDF/A part, tagged PDF and
   * bookmarks (one per sheet). Returns the choices.
   */
  | {
      cmd: 'setPdfExport';
      pdfa?: import('./slideExport').PdfAPart | null;
      tagged?: boolean;
      bookmarks?: boolean;
    }
  /**
   * Language of the interface: names of new tables and of their unnamed columns, labels of
   * reports; `numbers`: the separators and date patterns are those of the region, or follow the
   * language where the host has none; `separators`: the person's own ones instead. Answer:
   * `{ ok, decimal, system: { decimal, thousands } }`, the decimal separator in use and the
   * region's separators.
   */
  | {
      cmd: 'setUiLanguage';
      language: string;
      numbers?: boolean;
      separators?: { decimal: string; thousands: string };
    }
  /** Draws the cells as after `edit` (their look), nothing is changed: `{ shown }`. */
  | { cmd: 'preview'; edit: SheetCommand | null }
  /** TCVN3 / VNI text → Unicode (legacy Vietnamese fonts); one undo step. */
  | { cmd: 'convertLegacyText' }
  /** Threaded comments of a sheet ([MS-XLSX] threaded comments) → `SheetThreadInfo[]`. */
  | { cmd: 'comments'; sheet: number }
  /** Notes of a sheet in cell order → `SheetNote[]`. */
  | { cmd: 'notes'; sheet: number; view?: Omit<SheetView, 'sheet'> }
  /** Writes the note of a cell, a new one where there is none. */
  | { cmd: 'setNote'; sheet: number; row: number; col: number; text: string; author?: string }
  | { cmd: 'deleteNotes'; sheet: number; ranges: SheetRange[] }
  /** Shows notes always, or only under the pointer: that of `at` (row, column), else all. */
  | { cmd: 'showNotes'; sheet: number; at?: [number, number]; visible: boolean }
  /** Moves (`by`) and resizes (`size`) the box of a note by points. */
  | {
      cmd: 'moveNote';
      sheet: number;
      row: number;
      col: number;
      by: [number, number];
      size: [number, number];
    }
  /** New thread on a cell, or a reply to thread `parent` → `{ id }`. */
  | {
      cmd: 'addComment';
      sheet: number;
      row?: number;
      col?: number;
      text: string;
      author?: string;
      date?: string;
      parent?: string;
      mentions?: import('./people').Mention[];
      task?: import('./people').CommentTask;
    }
  | { cmd: 'resolveComment'; sheet: number; id: string; done: boolean }
  | { cmd: 'deleteComment'; sheet: number; id: string }
  | { cmd: 'formatState'; sheet: number; row: number; col: number }
  | { cmd: 'format'; sheet: number; range: SheetRange; patch: StylePatch }
  | { cmd: 'borders'; sheet: number; range: SheetRange; spec: BorderSpec }
  | { cmd: 'cellStyle'; sheet: number; range: SheetRange; name: string }
  | { cmd: 'clearFormats'; sheet: number; range: SheetRange }
  | { cmd: 'paintFormat'; sheet: number; from: SheetRange; to: SheetRange }
  | {
      cmd: 'resize';
      sheet: number;
      rows: boolean;
      first: number;
      last: number;
      size: number;
      /** Columns: `size` in characters, as the column width dialog shows it. */
      chars?: boolean;
    }
  /** Row height in points or column width in characters → `{ size }`. */
  | { cmd: 'sizeOf'; sheet: number; rows: boolean; index: number }
  | {
      cmd: 'autofit';
      sheet: number;
      rows: boolean;
      first: number;
      last: number;
      /** Columns: only the cells of these rows (first, last) count. */
      within?: [number, number];
    }
  | { cmd: 'hide'; sheet: number; rows: boolean; first: number; last: number; hidden: boolean }
  | { cmd: 'freeze'; sheet: number; rows: number; cols: number }
  | { cmd: 'merge'; sheet: number; range: SheetRange; across?: boolean; center?: boolean }
  /** Would merging lose values (each merge keeps its upper-left one)? Returns `{ loses }`. */
  | { cmd: 'mergeCheck'; sheet: number; range: SheetRange; across?: boolean }
  | { cmd: 'unmerge'; sheet: number; range: SheetRange }
  /** Insert / Delete cells: the cells of `range` shift down / up (`down`) or right / left. */
  | { cmd: 'shiftCells'; sheet: number; range: SheetRange; down: boolean; insert: boolean }
  | {
      cmd: 'sort';
      sheet: number;
      range: SheetRange;
      keys: SortKeySpec[];
      hasHeader?: boolean;
      leftToRight?: boolean;
    }
  /** `exact`: only these cells, not the table around them. */
  | {
      cmd: 'sortColors';
      sheet: number;
      range: SheetRange;
      key: number;
      leftToRight?: boolean;
      exact?: boolean;
    }
  | { cmd: 'sortLists' }
  | {
      cmd: 'advancedFilter';
      sheet: number;
      list: SheetRange;
      criteriaSheet?: number;
      criteria: SheetRange;
      copyTo?: SheetRange | null;
      unique?: boolean;
    }
  | { cmd: 'showAllData'; sheet: number }
  | { cmd: 'region'; sheet: number; range: SheetRange }
  /** Whether a cell of `range` outside `except` holds data (answer `boolean`): asked before writing over cells. */
  | { cmd: 'occupied'; sheet: number; range: SheetRange; except?: SheetRange | null }
  /** Where Ctrl+arrow lands from a cell (answer `{ row, col }`). */
  | {
      cmd: 'dataEdge';
      sheet: number;
      row: number;
      col: number;
      dir: 'up' | 'down' | 'left' | 'right';
    }
  /** Text entries of the column's list around a cell (answer `string[]`): AutoComplete, Alt+Down. */
  | { cmd: 'columnEntries'; sheet: number; row: number; col: number }
  /** → {@link SortRegion}. */
  | { cmd: 'sortRegion'; sheet: number; range: SheetRange }
  /** Defined names → {@link DefinedNameInfo}[]. */
  | { cmd: 'nameList' }
  | {
      cmd: 'defineName';
      name: string;
      /** `=Sheet1!$A$1:$A$5`, `=0,1` (`;` / decimal commas accepted). */
      refersTo: string;
      /** Sheet index, or null for the workbook. */
      scope?: number | null;
      comment?: string;
      /** The name being edited (replaced). */
      old?: { name: string; scope: number | null };
    }
  | { cmd: 'deleteName'; name: string; scope?: number | null }
  /** Names from the labels on the chosen sides of `range` → `{ created }`. */
  | {
      cmd: 'createNames';
      sheet: number;
      range: SheetRange;
      top?: boolean;
      left?: boolean;
      bottom?: boolean;
      right?: boolean;
    }
  /** References of `range` (one cell: the sheet) become names → `{ changed }`. */
  | {
      cmd: 'applyNames';
      sheet: number;
      range?: SheetRange | null;
      names: { name: string; scope: number | null }[];
      ignoreAbsolute?: boolean;
      useRowColumn?: boolean;
      omitColumn?: boolean;
      omitRow?: boolean;
      columnFirst?: boolean;
    }
  | { cmd: 'toggleFilter'; sheet: number; range: SheetRange }
  /** `row`: a header or data row of a table with filter buttons filters that table (§18.5.1.2 table/autoFilter). */
  | { cmd: 'filterValues'; sheet: number; col: number; row?: number | null }
  | { cmd: 'setFilter'; sheet: number; col: number; filter: FilterSpec | null; row?: number | null }
  | {
      cmd: 'autofill';
      sheet: number;
      source: SheetRange;
      target: SheetRange;
      /** Auto Fill Options choice; `toggle`: the handle dragged with Ctrl held. */
      mode?: AutoFillMode;
    }
  | { cmd: 'fillDir'; sheet: number; range: SheetRange; dir: 'down' | 'right' }
  /** Home › Fill › Series → `{ filled }`. */
  | {
      cmd: 'fillSeries';
      sheet: number;
      range: SheetRange;
      /** Series in columns (down) rather than rows. */
      columns: boolean;
      kind: 'linear' | 'growth' | 'date' | 'autoFill';
      unit?: 'day' | 'weekday' | 'month' | 'year';
      step: number;
      stop?: number | null;
    }
  | {
      cmd: 'addCf';
      sheet: number;
      range: SheetRange;
      /** Further ranges of the same rule. */
      more?: SheetRange[];
      rule: CfRuleSpec;
      pivot?: boolean;
    }
  | { cmd: 'listCf'; sheet: number }
  | { cmd: 'editCf'; sheet: number; block: number; rule: number; op: CfOp }
  | { cmd: 'clearCf'; sheet: number; range: SheetRange }
  /** Go To Special → {@link SpecialCells}. One cell in `ranges` stands for the whole sheet. */
  | {
      cmd: 'specialCells';
      sheet: number;
      ranges: SheetRange[];
      row: number;
      col: number;
      kind: SpecialKind;
      values?: Partial<Record<ValueKind, boolean>>;
      /** Only the cells sharing the rule of the active cell; only direct links. */
      same?: boolean;
      /** Precedents and dependents: on the sheet the first link leads to. */
      first?: boolean;
    }
  /** Every cell a search finds → {@link FoundCells}. */
  | { cmd: 'findCells'; spec: FindSpec }
  /** Replace text and formatting in one step → `{ count }`; `at`: only this cell. */
  | { cmd: 'replaceCells'; spec: FindSpec; with: string; format?: StylePatch | null; at?: CellAt }
  | { cmd: 'clearComments'; sheet: number; ranges: SheetRange[] }
  | { cmd: 'clearLinks'; sheet: number; ranges: SheetRange[] }
  /** Fill › Up / Left → `{ ok }`. */
  | { cmd: 'fillBack'; sheet: number; range: SheetRange; up: boolean }
  /** Colours of the theme by `clrMap` name (`bg1`, `tx1`, … `accent6`) → `RRGGBB` each. */
  | { cmd: 'themeColors' }
  /** Standard column width in characters → `{ size }`; with `width` it is set first. */
  | { cmd: 'defaultWidth'; sheet: number; width?: number }
  /** Fill › Justify → `{ ok }`; `problem`: `notText`, or `longer` with `rows`. */
  | { cmd: 'justify'; sheet: number; range: SheetRange; extend?: boolean }
  /** Fill › Across Worksheets → `{ ok }`. */
  | {
      cmd: 'fillSheets';
      sheet: number;
      range: SheetRange;
      sheets: number[];
      contents: boolean;
      formats: boolean;
    }
  /** One side of the copied cells → `{ range }` or `null` when nothing is copied. */
  | {
      cmd: 'pasteAspect';
      sheet: number;
      row: number;
      col: number;
      aspect: PasteAspect;
      transpose?: boolean;
      range?: SheetRange;
    }
  /** Icons of the icon sets as SVG shapes in a 16 × 16 box → `Record<set, string[]>`. */
  | { cmd: 'iconPictures' }
  | { cmd: 'validation'; sheet: number; row: number; col: number }
  | { cmd: 'validationRules'; sheet: number; ranges: SheetRange[]; row: number; col: number }
  /** Formulas as seen from the active cell → `{ ok }` with a {@link ValidationProblem}. */
  | {
      cmd: 'setValidationRule';
      sheet: number;
      ranges: SheetRange[];
      row: number;
      col: number;
      spec: ValidationSpec;
      /** Change every cell with the same settings as the rule shown. */
      same?: boolean;
      /** Take a formula whose value is an error now. */
      confirmed?: boolean;
    }
  /** → {@link RangeFormat}. */
  | { cmd: 'rangeFormat'; sheet: number; ranges: SheetRange[] }
  /** → {@link NumberSample}[]; without `value` the cell's own value is shown. */
  | {
      cmd: 'numberSamples';
      sheet: number;
      row: number;
      col: number;
      items: { code: string; value?: number }[];
    }
  /** Format Cells in one step → `{ ok }`. */
  /** Own number formats leave the workbook, cells that had one show General. */
  | { cmd: 'dropNumberFormats'; sheet: number; codes: string[] }
  | {
      cmd: 'setRangeFormat';
      sheet: number;
      ranges: SheetRange[];
      patch?: StylePatch;
      edges?: ({ edge: EdgeName } & EdgeLine)[];
    }
  /** → `{ refused: Rejection | null }`. */
  | { cmd: 'checkInput'; sheet: number; row: number; col: number; input: string }
  /** The cell's hyperlink → `{ target, location, display, tooltip }` or `null`. */
  | { cmd: 'hyperlink'; sheet: number; row: number; col: number }
  /** Set (or with neither target nor location remove) the cell's hyperlink. */
  | {
      cmd: 'setHyperlink';
      sheet: number;
      row: number;
      col: number;
      target?: string | null;
      location?: string | null;
      display?: string | null;
      tooltip?: string | null;
    }
  | {
      cmd: 'setValidation';
      sheet: number;
      range: SheetRange;
      spec: ValidationSpec;
      /** More ranges given the same rule in the same undo step. */
      also?: SheetRange[];
    }
  /** `pasted`: text from elsewhere; its apostrophes are its own, not the sign of a text. */
  | {
      cmd: 'setInputs';
      sheet: number;
      cells: [number, number, string][];
      validate?: boolean;
      pasted?: boolean;
      /** The text of the cell was opened and changed (F2): its parts keep their fonts. */
      edited?: boolean;
    }
  /** Review › Workbook Statistics → `SheetStats`. */
  | { cmd: 'workbookStats'; sheet: number }
  /** Links to other workbooks → `{ links: [{ index, source, target, sheets, formulas, workbook }] }`. */
  | { cmd: 'externalLinks' }
  /** Values of link `index` read again from a file (base64) → `{ missing: [sheet] }`. */
  | {
      cmd: 'externalLinkUpdate';
      index: number;
      base64: string;
      name: string;
      changeSource?: boolean;
    }
  /** Formulas using link `index` become values; the link is removed → `{ converted }`. */
  | { cmd: 'externalLinkBreak'; index: number }
  /** Ctrl+Shift+Enter: a legacy array formula over `range` (one cell of an array: all of it). */
  | { cmd: 'setArrayFormula'; sheet: number; range: SheetRange; formula: string }
  /** Ctrl+Enter: one entry into every selected cell (formulas follow each cell), one step. */
  | {
      cmd: 'fillInputs';
      sheet: number;
      row: number;
      col: number;
      text: string;
      ranges: SheetRange[];
    }
  | {
      cmd: 'insertChart';
      sheet: number;
      range: SheetRange;
      kind: string;
      /** Chart template to format the new chart with (CORE-CHART-007). */
      template?: import('./chartDesign').ChartTemplate;
      texts?: import('./chartDesign').ChartLayoutTexts;
    }
  /** Chart Design gallery (answer: `ChartGallery`). */
  | { cmd: 'chartGallery'; sheet: number; index: number; width?: number; height?: number }
  /** Applies a chart template / style / colour variation / quick layout. */
  | ({ cmd: 'chartDesign'; sheet: number; index: number } & import('./chartDesign').ChartDesignSpec)
  /** A template as a `.crtx` package (answer: `{ base64, name }`). */
  | { cmd: 'chartTemplateExport'; template: import('./chartDesign').ChartTemplate }
  /** The template of a `.crtx` package (answer: `ChartTemplate`). */
  | { cmd: 'chartTemplateImport'; base64: string; name?: string }
  | { cmd: 'charts'; sheet: number }
  | {
      cmd: 'editChart';
      sheet: number;
      index: number;
      kind?: string;
      title?: string;
      legend?: string;
      xTitle?: string;
      yTitle?: string;
    }
  /** Options of a region map (CORE-CHART-006); "" clears an option (automatic / default). */
  | ({ cmd: 'setChartMap'; sheet: number; index: number } & Partial<ChartMapOptions>)
  /** Registers a map boundary dataset (answer: `{ id, regions }`). */
  | {
      cmd: 'registerMapDataset';
      manifest: string;
      boundaries: string;
      aliases?: string;
    }
  /** The registered map datasets (answer: `{ id, country, regions }[]`). */
  | { cmd: 'mapDatasets' }
  | { cmd: 'deleteChart'; sheet: number; index: number }
  /** Alternative text of a chart (`''`: none). */
  | { cmd: 'chartAltText'; sheet: number; index: number; descr: string }
  | SheetSmartArtCommand
  /** The objects over the cells, back to front (answer: `SheetDrawing[]`). */
  | { cmd: 'drawings'; sheet: number; view?: Omit<SheetView, 'sheet'> }
  /** Moves (`by`) and resizes (`size`) a picture, shape or group by points of the sheet. */
  | {
      cmd: 'moveShape';
      sheet: number;
      index: number;
      by: [number, number];
      size: [number, number];
    }
  /** The same for a chart. */
  | {
      cmd: 'moveChartBy';
      sheet: number;
      index: number;
      by: [number, number];
      size: [number, number];
    }
  | { cmd: 'deleteShape'; sheet: number; index: number }
  /** Pictures, shapes, groups and charts in one step. */
  | ({ cmd: 'deleteObjects'; sheet: number } & SheetObjects)
  /** Objects for a clipboard (answer: `{ data, text }`); `cut` takes them away. */
  | ({
      cmd: 'copyShapes';
      sheet: number;
      cut?: boolean;
      /** The file they are of: what charts need in another workbook goes along. */
      name?: string;
    } & SheetObjects)
  /** Copied objects at cell `at` or where they were (answer: `SheetObjects`). */
  | {
      cmd: 'pasteShapes';
      sheet: number;
      data: string;
      at?: [number, number];
      /** They are of another workbook: charts read that one as a link. */
      foreign?: boolean;
    }
  /** Copies beside the objects, or `by` points away (answer: `SheetObjects`). */
  | ({ cmd: 'duplicateShapes'; sheet: number; by?: [number, number] } & SheetObjects)
  /** Answer: `SheetEquations`; without `index` the ready-made ones only. */
  | { cmd: 'equation'; sheet: number; index?: number }
  /** A text box with an equation at the corner of a cell: `{ index }`. */
  | {
      cmd: 'insertEquation';
      sheet: number;
      cell: [number, number];
      text: string;
      latex?: boolean;
      /** An empty one, then typed in place. */
      blank?: boolean;
      /** Name without its number. */
      name: string;
    }
  /** A command of the caret in an equation of an object; answer: `SheetMathResult`. */
  | {
      cmd: 'shapeMath';
      sheet: number;
      index: number;
      /** `mathEnter` counts `at` from the corner of the object. */
      command: SlideCommand;
      caret?: MathCaret;
      latex?: boolean;
      /** One undo step with the command before it. */
      join?: boolean;
    }
  | {
      cmd: 'setEquation';
      sheet: number;
      index: number;
      /** Place among the equations of the shape. */
      item?: number;
      text: string;
      latex?: boolean;
    }
  /** Answer: `SheetShapeText`, `null` for an object without text. */
  | { cmd: 'shapeText'; sheet: number; index: number }
  | { cmd: 'setShapeText'; sheet: number; index: number; text: string }
  | ({ cmd: 'alignShapes'; sheet: number; to: SheetShapeAlign } & SheetObjects)
  /** Turns by or to degrees, mirrors left to right and top to bottom. */
  | {
      cmd: 'turnShapes';
      sheet: number;
      indexes: readonly number[];
      by?: number;
      to?: number;
      flip?: [boolean, boolean];
    }
  /** Answer: `SheetObjects`: the group, or what was in the groups. */
  | ({ cmd: 'groupShapes' | 'ungroupShapes'; sheet: number } & SheetObjects)
  | {
      cmd: 'setShapeProps';
      sheet: number;
      indexes: readonly number[];
      name?: string;
      descr?: string;
      hidden?: boolean;
    }
  /** The hyperlink of objects; without `target` and `location` it is taken away. */
  | {
      cmd: 'setShapeLink';
      sheet: number;
      indexes: readonly number[];
      target?: string | null;
      location?: string | null;
      tooltip?: string | null;
    }
  /** Names of the macros of the workbook that can be assigned: `string[]`. */
  | { cmd: 'macroNames' }
  /** Assigns a macro to objects (`name` empty: none). */
  | ({ cmd: 'assignMacro'; sheet: number; name: string } & SheetObjects)
  /** The look of an object becomes that of new ones of its kind. */
  | { cmd: 'setShapeDefault'; sheet: number; index: number }
  /** A command for the shapes of a slide (or `changeShape`) on objects: `{ result, changed }`. */
  | {
      cmd: 'formatShapes';
      sheet: number;
      indexes: readonly number[];
      command: SlideCommand | PictureCommand | { cmd: 'changeShape'; preset: string };
    }
  /** A new shape, text box, line or picture (base64) over the cells: `{ index }`. */
  | {
      cmd: 'putDrawing';
      sheet: number;
      /** Left, top, width, height in points of `view` (else of the sheet); no size: its own. */
      rect: [number, number, number, number];
      view?: Pick<SheetView, 'scrollX' | 'scrollY' | 'width' | 'height'>;
      /** The cell `rect` starts from. */
      cell?: [number, number];
      shape?: string;
      text?: string;
      /** WordArt style: `text` in it, in the middle of `rect`. */
      wordArt?: number;
      image?: string;
      /** Name without its number. */
      name: string;
    }
  /** The shape drawn without its text while an editor over it shows it. */
  | { cmd: 'typeInShape'; sheet: number; index?: number }
  /** Moves an object in the draw order (answer: `{ changed }`). */
  | {
      cmd: 'drawingOrder';
      sheet: number;
      kind: SheetDrawingKind;
      index: number;
      to: 'front' | 'forward' | 'backward' | 'back';
    }
  | {
      cmd: 'moveChart';
      sheet: number;
      index: number;
      from: [number, number];
      to: [number, number];
    }
  /**
   * The data a chart plots (answer: `{ range, byRow, series, categories }`); with `range`,
   * what it would plot over that range (the chart stays as it is).
   */
  | { cmd: 'chartData'; sheet: number; index: number; range?: string; byRow?: boolean }
  /** Replots a chart: a whole `range` (series by row / column) or the `series` list. */
  | {
      cmd: 'setChartData';
      sheet: number;
      index: number;
      range?: string;
      byRow?: boolean;
      series?: { name?: string; nameRef?: string; valRef?: string; catRef?: string }[];
      categories?: string;
    }
  /** Switch Row/Column: series become categories and back. */
  | { cmd: 'switchRowColumn'; sheet: number; index: number }
  /** Move Chart onto sheet `to` or a new sheet `newSheet` (answer: `{ sheet, index }`). */
  | { cmd: 'moveChartTo'; sheet: number; index: number; to?: number; newSheet?: string }
  | {
      cmd: 'find';
      query: string;
      matchCase?: boolean;
      wholeCell?: boolean;
      inFormulas?: boolean;
      sheet?: number | null;
    }
  | {
      cmd: 'replace';
      query: string;
      with: string;
      matchCase?: boolean;
      wholeCell?: boolean;
      sheet?: number | null;
      at?: CellAt | null;
    }
  | { cmd: 'names' }
  /** The fonts the lists offer → {@link FontChoice}s. */
  | { cmd: 'fontList' }
  | { cmd: 'resolve'; sheet: number; text: string }
  /** What a text of the name box or of Go To stands for (`SheetTarget`). */
  | { cmd: 'goTo'; sheet: number; text: string; row: number; col: number }
  /** `areas`: the other selected ranges, copied as one block with `range`. */
  | { cmd: 'copy'; sheet: number; range: SheetRange; cut?: boolean; areas?: SheetRange[] }
  /** The copied cells for other windows and programs, right after `copy`: {@link SheetClipData}. */
  | { cmd: 'clipData'; name: string; cut?: string }
  /** Cells another window (`data`) or program (`html`) copied, as the copied ones: `{ taken, cut? }`. */
  | { cmd: 'takeClip'; data?: string; html?: string; xml?: string; copy?: boolean }
  /** The cells cut here are in another workbook now: they leave this one, `{ removed }`. */
  | { cmd: 'cutTaken'; book: string; to: string; row: number; col: number }
  | {
      cmd: 'paste';
      sheet: number;
      row: number;
      col: number;
      mode?: PasteMode;
      transpose?: boolean;
      skipBlanks?: boolean;
      /** Selected target: a copy repeats to fill it. */
      range?: SheetRange;
      /** Give the destination columns the copied columns' widths. */
      colWidths?: boolean;
      /** Paste without cell borders. */
      noBorders?: boolean;
      /** The conditional formats of the target stay beside those of the copied cells. */
      mergeRules?: boolean;
      /** Pictures, charts and shapes over the copied cells stay behind. */
      cellsOnly?: boolean;
      /** Paste Special › Operation with the destination cells. */
      operation?: 'none' | 'add' | 'subtract' | 'multiply' | 'divide';
    }
  | {
      /** The copied cells as a picture: `{ index }`, `null` without copied cells. */
      cmd: 'pastePicture';
      sheet: number;
      row: number;
      col: number;
      /** The picture shows the cells as they are later too. */
      linked?: boolean;
      name?: string;
    }
  | { cmd: 'pageSetup'; sheet: number }
  | { cmd: 'pivotSource'; sheet: number; range: SheetRange }
  | ({
      cmd: 'pivotCreate';
      sheet: number;
      range: SheetRange;
      /** Top-left of the report on an existing sheet; omitted = new sheet. */
      dest?: CellAt | null;
      labels?: PivotLabels;
    } & Partial<PivotAreas>)
  /** Rows in whole pixels of a screen of `ppp` device pixels a point at 100 % zoom → `{ changed }`. */
  | { cmd: 'displayScale'; ppp?: number }
  | { cmd: 'pivots'; sheet: number }
  /** Styles of the PivotTable gallery with preview colours → `TableStyleEntry[]`. */
  | { cmd: 'pivotStyles' }
  /** The field a report cell belongs to → `PivotActiveField | null`. */
  | { cmd: 'pivotActiveField'; sheet: number; row: number; col: number }
  | ({
      cmd: 'pivotUpdate';
      sheet: number;
      index: number;
      labels?: PivotLabels;
    } & PivotAreas &
      PivotSettings)
  | { cmd: 'pivotRefresh'; sheet: number; index: number; labels?: PivotLabels }
  | {
      cmd: 'pivotGroup';
      sheet: number;
      index: number;
      field: number;
      by: 'none' | 'dates' | 'numbers';
      years?: boolean;
      quarters?: boolean;
      months?: boolean;
      days?: boolean;
      start?: number | null;
      end?: number | null;
      interval?: number;
      labels?: PivotLabels;
    }
  | {
      cmd: 'pivotCalcField';
      sheet: number;
      index: number;
      /** Existing calculated field; omitted = add one. */
      field?: number | null;
      name?: string;
      formula?: string;
      remove?: boolean;
      labels?: PivotLabels;
    }
  | {
      cmd: 'pivotCalcItem';
      sheet: number;
      index: number;
      field: number;
      old?: string;
      name?: string;
      formula?: string;
      remove?: boolean;
      labels?: PivotLabels;
    }
  | {
      cmd: 'pivotGroupItems';
      sheet: number;
      index: number;
      field: number;
      items: number[];
      ungroup?: boolean;
      labels?: PivotLabels;
    }
  | { cmd: 'pivotChart'; sheet: number; index: number; kind?: string }
  | { cmd: 'pivotDelete'; sheet: number; index: number }
  /** The report on a new sheet for every item of a report filter → `{ sheets }`. */
  | {
      cmd: 'pivotShowPages';
      sheet: number;
      index: number;
      field: number;
      labels?: PivotLabels;
    }
  | { cmd: 'pivotMove'; sheet: number; index: number; dest: CellAt; labels?: PivotLabels }
  | {
      cmd: 'pivotChangeSource';
      sheet: number;
      index: number;
      /** A1 range, optionally sheet-qualified. */
      source: string;
      labels?: PivotLabels;
    }
  | { cmd: 'pivotRefreshAll'; labels?: PivotLabels }
  | ({
      cmd: 'setPageSetup';
      sheet: number;
      orientation?: 'portrait' | 'landscape';
      paperSize?: number;
      scale?: number;
      fit?: [number, number] | null;
      margins?: [number, number, number, number];
      printArea?: SheetRange | null;
      titleRows?: [number, number] | null;
      gridLines?: boolean;
    } & PrintSetupExtra)
  | { cmd: 'pageBreak'; sheet: number; row?: number; col?: number; remove?: boolean }
  | { cmd: 'resetPageBreaks'; sheet: number }
  | { cmd: 'printPreview'; sheet: number; page?: number; layout?: boolean }
  | { cmd: 'setSavePassword'; password?: string }
  /** Package variant of the next `.xlsx` saves → `{ ok, variant }` / `{ ok: false, error }`. */
  | { cmd: 'saveFormat'; ext: string }
  /** Theme of a `.thmx` (or another file), base64 → `{ ok }` / `{ ok: false, error: 'noTheme' }`. */
  | { cmd: 'applyThemeFile'; file: string }
  /** The workbook's theme as a `.thmx` → `{ ok, file }` (base64). */
  | { cmd: 'saveThemeFile' }
  | { cmd: 'protection'; sheet: number }
  | { cmd: 'protectSheet'; sheet: number; password?: string; allow?: Partial<SheetPermissions> }
  | { cmd: 'unprotectSheet'; sheet: number; password?: string }
  | { cmd: 'protectWorkbook'; password?: string }
  | { cmd: 'unprotectWorkbook'; password?: string }
  | { cmd: 'unshareWorkbook' }
  | { cmd: 'moveSheet'; from: number; to: number }
  /** Copy of a sheet at `to` (the end when left out) → `{ sheet }`. */
  | { cmd: 'copySheet'; sheet: number; to?: number }
  /** Several sheets, or copies of them, before `before`; answer: `{ sheets }`, their places. */
  | { cmd: 'arrangeSheets'; sheets: number[]; before: number; copy?: boolean }
  | { cmd: 'setTabColor'; sheet: number; color?: string | null }
  | { cmd: 'setSheetHidden'; sheet: number; hidden: boolean }
  | { cmd: 'batch'; cmds: SheetCommand[] }
  /** Undo history length → `{ history }`; join the steps after `since` into one (BlueScript, CORE-SCRIPT-001). */
  /** A workbook of File › New in the language `lang`, made on day `today` (serial) → `{ file }` (base64). */
  | { cmd: 'template'; id: string; lang: string; today: number }
  | { cmd: 'historyLen' }
  | { cmd: 'mergeHistory'; since: number }
  | {
      cmd: 'rangeStats';
      sheet: number;
      ranges: SheetRange[];
      /** Row and column of the active cell: asks for `texts` in its number format. */
      active?: [number, number];
    }
  /**
   * Flash Fill: learn a pattern from the filled cells of column `col` (the other columns of
   * the block around the cell are the sources) and fill its empty cells below the examples; or
   * the same along the row (`across`; absent: chosen from the data).
   */
  | { cmd: 'flashFill'; sheet: number; row: number; col: number; across?: boolean }
  /**
   * Flash Fill suggestion while `text` is typed in a cell (read only) →
   * `{ cells: [row, text][], across: false }` or `{ cells: [col, text][], across: true }`.
   */
  | { cmd: 'flashFillPreview'; sheet: number; row: number; col: number; text: string }
  /** What-if data table over `range` (headers included); input cells as A1 addresses. */
  | {
      cmd: 'dataTable';
      sheet: number;
      range: SheetRange;
      rowInput?: string | null;
      colInput?: string | null;
    }
  /** Turn a range into a table (first row = column names). */
  | { cmd: 'createTable'; sheet: number; range: SheetRange }
  /** Timelines of a sheet. */
  | { cmd: 'timelines'; sheet: number }
  /** Filter a timeline to the days start..end (serials); without them, clear it. */
  | { cmd: 'timelineSelect'; sheet: number; index: number; start?: number; end?: number }
  /** Slicers of a sheet. */
  | { cmd: 'slicers'; sheet: number }
  /** Insert a slicer for the table column of a cell. */
  | { cmd: 'insertSlicer'; sheet: number; row: number; col: number }
  /** Choose a slicer's items (empty: clear its filter). */
  | { cmd: 'slicerSelect'; sheet: number; index: number; items: string[] }
  /** Delete a slicer (its filter is cleared first). */
  | { cmd: 'deleteSlicer'; sheet: number; index: number }
  /** Insert a slicer over a pivot table field (`pivotSheet` defaults to `sheet`). */
  | {
      cmd: 'insertPivotSlicer';
      sheet: number;
      pivotSheet?: number;
      pivot: number;
      field: number;
      labels?: PivotLabels;
    }
  /** Caption, column count and style of a slicer (absent: unchanged). */
  | {
      cmd: 'slicerOptions';
      sheet: number;
      index: number;
      caption?: string;
      columns?: number;
      style?: string;
    }
  /** The pivot tables a pivot slicer filters. */
  | { cmd: 'slicerConnect'; sheet: number; index: number; pivots: string[]; labels?: PivotLabels }
  /** Move / size a slicer: anchor cells `[row, col]`. */
  | {
      cmd: 'moveSlicer';
      sheet: number;
      index: number;
      from: [number, number];
      to: [number, number];
    }
  /** Insert a timeline over a date field of a pivot table. */
  | {
      cmd: 'insertTimeline';
      sheet: number;
      pivotSheet?: number;
      pivot: number;
      field: number;
      labels?: PivotLabels;
    }
  /** Time level (0 years … 3 days), caption and style of a timeline (absent: unchanged). */
  | {
      cmd: 'timelineOptions';
      sheet: number;
      index: number;
      level?: number;
      caption?: string;
      style?: string;
      /** Timeline Tools › Show: the parts drawn (absent: unchanged). */
      showHeader?: boolean;
      showSelectionLabel?: boolean;
      showTimeLevel?: boolean;
      showScrollbar?: boolean;
    }
  /** First day the strip of a timeline shows (serial; absent: from the start). Not an undo step. */
  | { cmd: 'timelineScroll'; sheet: number; index: number; day?: number }
  /**
   * New Slicer Style / New Timeline Style: a custom style of the workbook with a format per
   * element (absent: the default look); saved in the styles part. One undo step.
   */
  | {
      cmd: 'createFrameStyle';
      sheet: number;
      name: string;
      timeline?: boolean;
      whole?: FrameElementFormat;
      header?: FrameElementFormat;
      selected?: FrameElementFormat;
      unselected?: FrameElementFormat;
    }
  /**
   * New Table Style: a custom table style (ECMA-376 §18.8.40) with a format per element type
   * (`wholeTable`, `headerRow`, `firstRowStripe`, …); `setDefault` makes it the default table
   * style. One undo step.
   */
  | {
      cmd: 'createTableStyle';
      sheet: number;
      name: string;
      elements?: Record<string, FrameElementFormat>;
      setDefault?: boolean;
    }
  /** The pivot tables a timeline filters. */
  | {
      cmd: 'timelineConnect';
      sheet: number;
      index: number;
      pivots: string[];
      labels?: PivotLabels;
    }
  /** Move / size a timeline: anchor cells `[row, col]`. */
  | {
      cmd: 'moveTimeline';
      sheet: number;
      index: number;
      from: [number, number];
      to: [number, number];
    }
  /** Delete a timeline (its date filter is cleared first). */
  | { cmd: 'deleteTimeline'; sheet: number; index: number }
  /** Show the source records of a pivot table value cell on a new sheet (`{ sheet, name, rows }`). */
  | {
      cmd: 'pivotDrillDown';
      sheet: number;
      row: number;
      col: number;
      /** Base name of the new sheet. */
      name?: string;
      labels?: PivotLabels;
    }
  /** Expand or collapse the outer pivot item with its label in a cell, or a whole `field`. */
  | {
      cmd: 'pivotDrill';
      sheet: number;
      row: number;
      col: number;
      field?: number;
      state?: 'expand' | 'collapse' | 'toggle';
      labels?: PivotLabels;
    }
  /** Hide items of a pivot field (a report filter: show the others), by item index. */
  | {
      cmd: 'pivotFieldItems';
      sheet: number;
      index: number;
      field: number;
      hidden: number[];
      labels?: PivotLabels;
    }
  /** Form controls of a sheet ([MS-XLSX] control properties, legacy VML client data). */
  | { cmd: 'formControls'; sheet: number }
  /** Insert a form control with its top-left corner at a cell. */
  | {
      cmd: 'insertFormControl';
      sheet: number;
      kind: FormControlKind;
      row: number;
      col: number;
      text?: string;
      name?: string;
    }
  /** Click a control (check box, option button, button: reports its macro, not run). */
  | { cmd: 'formControlClick'; sheet: number; index: number }
  /**
   * Choose item `sel` (1-based, 0 none) of a combo / list box; a multi-select list box
   * combines the click with its selection (`ctrl` / `shift` for `extend`).
   */
  | {
      cmd: 'formControlSelect';
      sheet: number;
      index: number;
      sel: number;
      ctrl?: boolean;
      shift?: boolean;
    }
  /** Set (`value`) or step (`step` arrow steps, pages with `page`) a scroll bar / spin button. */
  | {
      cmd: 'formControlValue';
      sheet: number;
      index: number;
      value?: number;
      step?: number;
      page?: boolean;
    }
  /** Format Control dialog: absent fields stay, an empty reference / macro clears it. */
  | { cmd: 'formatFormControl'; sheet: number; index: number; spec: FormatControlSpec }
  /** Move a control (its size in cells is kept); `offset` in points. */
  | {
      cmd: 'moveFormControl';
      sheet: number;
      index: number;
      row: number;
      col: number;
      offset?: [number, number];
    }
  /** Resize a control: its bottom-right corner goes to a cell (+ `offset` in points). */
  | {
      cmd: 'resizeFormControl';
      sheet: number;
      index: number;
      row: number;
      col: number;
      offset?: [number, number];
    }
  /** Delete a form control (ActiveX controls are kept). */
  | { cmd: 'deleteFormControl'; sheet: number; index: number }
  /**
   * Put (base64 `image`) or remove (`image` absent) the picture of a header / footer
   * section, printed where the section has `&G` (`section`: `LH` `CH` `RH` `LF` `CF` `RF`,
   * optionally + `FIRST` / `EVEN`); `size` in points.
   */
  | {
      cmd: 'headerFooterPicture';
      sheet: number;
      section: string;
      image?: string;
      ext?: string;
      size?: [number, number];
      name?: string;
    }
  /**
   * Solver (`simplex` default, `nonlinear`, `evolutionary`; integer / binary / `dif` by branch
   * and bound or permutation genes); `apply` enters the solution and `reports` are written on
   * new sheets (one undo step). Returns `SolverResult`.
   */
  | {
      cmd: 'solve';
      sheet: number;
      objective: string;
      goal: 'max' | 'min' | { value: number };
      variables: string[];
      constraints?: {
        lhs: string;
        relation: SolverRelation;
        rhs?: string | null;
      }[];
      nonNegative?: boolean;
      method?: SolverMethod;
      options?: SolverOptions;
      reports?: SolverReportKind[];
      apply?: boolean;
    }
  /**
   * Analysis tool on the values of `input` (and `input2`: second sample, histogram bins or
   * regression x); writes the output table at `dest` or on a new sheet named `sheetName`.
   * Returns `{ sheet, range }`; errors carry `analysis: <code>` (see `AnalysisErrorCode`).
   */
  | {
      cmd: 'analysis';
      sheet: number;
      tool: AnalysisTool;
      input?: string | null;
      input2?: string | null;
      dest?: CellAt | null;
      sheetName?: string | null;
    }
  /** What-if Goal Seek (A1 addresses); `apply` enters the value found. */
  | {
      cmd: 'goalSeek';
      sheet: number;
      target: string;
      goal: number;
      changing: string;
      apply?: boolean;
    }
  /** What-if scenarios of a sheet → {@link ScenarioList}. */
  | { cmd: 'scenarios'; sheet: number }
  /** Add (no `index`) or replace a scenario → `{ index }`. `cells`: A1 cells / ranges
   *  separated by commas or spaces; `values`: one per cell (absent: current values). */
  | {
      cmd: 'scenarioSave';
      sheet: number;
      index?: number | null;
      name: string;
      cells: string;
      values?: string[] | null;
      comment?: string | null;
      user?: string | null;
      locked?: boolean;
      hidden?: boolean;
    }
  | { cmd: 'scenarioDelete'; sheet: number; index: number }
  /** Enter a scenario's values into its changing cells (one undo step). */
  | { cmd: 'scenarioShow'; sheet: number; index: number }
  /** Copy the scenarios of sheet `from` → `{ merged }`. */
  | { cmd: 'scenarioMerge'; sheet: number; from: number }
  /** Summary report on a new sheet → `{ sheet }`. */
  | {
      cmd: 'scenarioSummary';
      sheet: number;
      results?: string | null;
      labels?: ScenarioSummaryLabels;
    };

/** Distribution of the `random` analysis tool (`discrete` reads value / probability pairs). */
export type AnalysisRandomDist =
  | { kind: 'uniform'; lo: number; hi: number }
  | { kind: 'normal'; mean: number; sd: number }
  | { kind: 'bernoulli'; p: number }
  | { kind: 'binomial'; p: number; trials: number }
  | { kind: 'poisson'; lambda: number }
  | { kind: 'discrete' }
  /** `from`, `from + step`, … `to`: each number `each` times, the run `times` times. */
  | { kind: 'patterned'; from: number; to: number; step: number; each: number; times: number };

/** An analysis tool with its options (`bo_sheet::analysis::Tool`). */
export type AnalysisTool =
  | {
      tool: 'descriptive';
      byRows?: boolean;
      labels?: boolean;
      confidence?: number | null;
      kthLargest?: number | null;
      kthSmallest?: number | null;
    }
  | { tool: 'correlation' | 'covariance' | 'rankPercentile'; byRows?: boolean; labels?: boolean }
  | { tool: 'anovaSingle'; byRows?: boolean; labels?: boolean; alpha?: number }
  | { tool: 'anovaTwoFactor'; labels?: boolean; alpha?: number }
  | { tool: 'anovaTwoFactorRep'; rowsPerSample: number; alpha?: number }
  | { tool: 'fTest'; labels?: boolean; alpha?: number }
  | {
      tool: 'tTestPaired' | 'tTestEqual' | 'tTestUnequal';
      labels?: boolean;
      alpha?: number;
      hypothesized?: number;
    }
  | {
      tool: 'zTest';
      labels?: boolean;
      alpha?: number;
      hypothesized?: number;
      varA: number;
      varB: number;
    }
  | {
      tool: 'expSmoothing';
      labels?: boolean;
      damping?: number;
      stdErrors?: boolean;
      chart?: boolean;
    }
  | {
      tool: 'movingAverage';
      labels?: boolean;
      interval?: number;
      stdErrors?: boolean;
      chart?: boolean;
    }
  | { tool: 'histogram'; labels?: boolean; pareto?: boolean; cumulative?: boolean; chart?: boolean }
  | {
      tool: 'random';
      columns: number;
      count: number;
      seed?: number | null;
      dist: AnalysisRandomDist;
    }
  | {
      tool: 'sampling';
      labels?: boolean;
      method: { kind: 'periodic'; period: number } | { kind: 'random'; count: number };
      seed?: number | null;
    }
  | {
      tool: 'regression';
      labels?: boolean;
      constant?: boolean;
      confidence?: number;
      residuals?: boolean;
      stdResiduals?: boolean;
      residualPlots?: boolean;
      lineFitPlots?: boolean;
      normalPlot?: boolean;
    }
  | { tool: 'fourier'; labels?: boolean; inverse?: boolean };

/** Codes in `analysis: <code>` errors of the `analysis` command. */
export const ANALYSIS_ERROR_CODES = [
  'nonNumeric',
  'tooFew',
  'shape',
  'powerOfTwo',
  'param',
  'tooLarge',
  'badRange',
  'noInput',
  'overlap',
  'badName',
] as const;
export type AnalysisErrorCode = (typeof ANALYSIS_ERROR_CODES)[number];

/** A what-if scenario as the engine lists it. */
export interface ScenarioInfo {
  index: number;
  name: string;
  /** Changing cells (A1). */
  cells: string[];
  /** One value per changing cell, as text. */
  values: string[];
  comment: string | null;
  user: string | null;
  locked: boolean;
  hidden: boolean;
}

/** The scenarios of a sheet. */
export interface ScenarioList {
  items: ScenarioInfo[];
  current: number | null;
  show: number | null;
  /** Result cells chosen last for the summary (space-separated A1). */
  results: string;
  /** Scenarios are protected with the sheet. */
  protected: boolean;
}

/** Captions of the scenario summary sheet (`{sheet}` in `title` = source sheet name). */
export interface ScenarioSummaryLabels {
  sheet?: string;
  title?: string;
  current?: string;
  changing?: string;
  results?: string;
  comment?: string;
  note?: string;
}

/** Colours of a slicer or timeline style (`#RRGGBB`), resolved from the workbook theme. */
export interface FrameColors {
  selected: string;
  selectedText: string;
  header: string;
  headerText: string;
  border: string;
  /** Custom styles: frame fill, item fill and text when not selected. */
  background?: string;
  unselected?: string;
  unselectedText?: string;
}

/** The format of one element of a new slicer or timeline style (colours `#RRGGBB`). */
export interface FrameElementFormat {
  fill?: string;
  text?: string;
  bold?: boolean;
  italic?: boolean;
  /** A thin border all around in this colour. */
  border?: string;
}

/** A pivot table a slicer or timeline may filter (every pivot table on its cache). */
export interface FrameConnection {
  sheet: number;
  sheetName: string;
  index: number;
  name: string;
  connected: boolean;
}

/** A timeline as the engine lists it. */
export interface TimelineInfo {
  index: number;
  name: string;
  caption: string;
  /** The date field of the pivot cache. */
  field?: string;
  /** 0 years, 1 quarters, 2 months, 3 days. */
  level: number;
  style?: string | null;
  colors?: FrameColors;
  from: [number, number];
  to: [number, number];
  filtered: boolean;
  /** Timeline Tools › Show (absent: shown). */
  showHeader?: boolean;
  showSelectionLabel?: boolean;
  showTimeLevel?: boolean;
  showScrollbar?: boolean;
  /** First day (serial) the strip shows; absent / null: from the first period. */
  scrollDay?: number | null;
  /** The workbook's own timeline styles. */
  customStyles?: string[];
  periods: { label: string; start: number; end: number; selected: boolean }[];
  pivots?: FrameConnection[];
}

/** Kinds of form controls; `activeX` controls are kept as they are (fallback picture). */
export type FormControlKind =
  | 'button'
  | 'checkBox'
  | 'comboBox'
  | 'listBox'
  | 'optionButton'
  | 'scrollBar'
  | 'spinner'
  | 'groupBox'
  | 'label'
  | 'activeX';

export type CheckState = 'unchecked' | 'checked' | 'mixed';

/** How a control follows its cells ([MS-XLSX] `moveWithCells` / `sizeWithCells`). */
export type ControlPlacement = 'move' | 'moveAndSize' | 'fixed';

/** List box selection type ([MS-XLSX] `selType`). */
export type ListSelType = 'single' | 'multi' | 'extend';

/** Settings of the Format Control dialog. */
export interface FormatControlSpec {
  text?: string;
  name?: string;
  link?: string;
  inputRange?: string;
  checked?: CheckState;
  val?: number;
  min?: number;
  max?: number;
  inc?: number;
  page?: number;
  dropLines?: number;
  noThreeD?: boolean;
  horiz?: boolean;
  macroName?: string;
  placement?: ControlPlacement;
  /** Printed with the sheet. */
  print?: boolean;
  selType?: ListSelType;
}

/** A form control as the engine lists it (state read from its linked cell). */
export interface FormControlInfo {
  index: number;
  kind: FormControlKind;
  name: string;
  text: string;
  link: string | null;
  inputRange: string | null;
  /** Items of a combo / list box. */
  items: string[] | null;
  checked: CheckState;
  /** Chosen item, 1-based (0 none); the focused item of a multi-select list box. */
  sel: number;
  /** List box selection type. */
  selType: ListSelType;
  /** Items chosen in a multi-select list box (1-based). */
  multiSel: number[];
  /** How the control follows its cells. */
  placement: ControlPlacement;
  /** Printed with the sheet. */
  print: boolean;
  val: number;
  min: number;
  max: number;
  inc: number;
  page: number;
  dropLines: number;
  horiz: boolean;
  noThreeD: boolean;
  macro: string | null;
  /** Option-button group (index), `null` for other kinds. */
  group: number | null;
  /** Anchor cells [row, col] and offsets into them in points [x, y]. */
  from: [number, number];
  fromOff: [number, number];
  to: [number, number];
  toOff: [number, number];
  /** Fallback picture of an ActiveX control (data URL). */
  image: string | null;
  isNew: boolean;
}

/** A slicer as the engine lists it. */
export interface SlicerInfo {
  index: number;
  name: string;
  caption: string;
  /** `pivot`: filters a pivot table field; `table`: a table column. */
  kind?: 'pivot' | 'table';
  field?: string;
  style?: string | null;
  colors?: FrameColors;
  /** Pivot tables on the slicer's cache (pivot slicers). */
  pivots?: FrameConnection[];
  columns: number;
  /** The workbook's own slicer styles. */
  customStyles?: string[];
  /** Anchor cells [row, col]: top-left and bottom-right. */
  from: [number, number];
  to: [number, number];
  /** In the order shown; `noData`: no row has the item under the other filters. */
  items: { label: string; selected: boolean; noData?: boolean }[];
  /** The colours the page is drawn with (`bo_sheet::slicer::SlicerColors`). */
  look?: SlicerLook;
}

/** A slicer button in one state; `fillEnd`: the bottom of a shaded fill. */
export interface SlicerButtonColors {
  fill: string;
  fillEnd?: string;
  line?: string;
  text: string;
}

/** The colours of a slicer in every state of its buttons. */
export interface SlicerLook {
  back: string;
  header?: string;
  caption: string;
  border: string;
  rule: string;
  on: SlicerButtonColors;
  off: SlicerButtonColors;
  onEmpty: SlicerButtonColors;
  offEmpty: SlicerButtonColors;
}

/**
 * SmartArt in BlueSheet (CORE-SMART-005, `bo_engine::sheet::smartart_cmd`): the BlueOffice layout
 * library over a range of cells; anchors are `[row, col]`, `to` the cell holding the bottom-right
 * corner. `insertSmartArt` / `setSmartArt` return `{ index, smartArt }`.
 */
export type SheetSmartArtCommand =
  | {
      cmd: 'insertSmartArt';
      sheet: number;
      layout: SlideSmartArtLayout;
      items: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      from?: [number, number];
      to?: [number, number];
    }
  | {
      cmd: 'setSmartArt';
      sheet: number;
      index: number;
      layout?: SlideSmartArtLayout;
      items?: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      /** Lay out right to left (absent: unchanged). */
      rtl?: boolean;
    }
  | { cmd: 'smartArtInfo'; sheet: number; index: number }
  | {
      cmd: 'moveSmartArt';
      sheet: number;
      index: number;
      from: [number, number];
      to: [number, number];
    }
  | { cmd: 'deleteSmartArt'; sheet: number; index: number }
  /** Replace the diagram by a group of ordinary shapes in the same cells (one undo step). */
  | { cmd: 'smartArtToShapes'; sheet: number; index: number }
  /** The pictures `indexes` as a diagram with one captioned node each (one undo step). */
  | {
      cmd: 'picturesToSmartArt';
      sheet: number;
      indexes: number[];
      layout: 'picture' | 'pictureStrip';
      text: string;
    }
  /**
   * The shape of a diagram under a point (`x`, `y`: shares 0..1 of its frame), or node `node`'s
   * text box: the result is a `SmartArtFrameNode` or `null`. A query.
   */
  | { cmd: 'smartArtNodeAt'; sheet: number; index: number; x?: number; y?: number; node?: number }
  /** Thumbnails of every layout of the library: the result is `{ previews }`. */
  | {
      cmd: 'smartArtPreviews';
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      width?: number;
      height?: number;
      /** Draw this outline instead of sample nodes (live preview of a layout). */
      items?: SlideSmartArtItem[];
      rtl?: boolean;
      /** Only this layout. */
      layout?: SlideSmartArtLayout;
      /** This layout in every colouring or look: `layout` of an answer is its name then. */
      of?: 'colors' | 'styles';
    };

/** A SmartArt diagram of a sheet (result of `smartArtInfo`). */
export interface SheetSmartArtInfo {
  index: number;
  name: string;
  layout: SlideSmartArtLayout;
  items: SlideSmartArtItem[];
  colors: SlideSmartArtColors;
  style: SlideSmartArtStyle;
  /** Laid out right to left. */
  rtl?: boolean;
  from: [number, number];
  to: [number, number];
}

export interface ChartInfo {
  index: number;
  kind: string;
  title: string | null;
  legend: string | null;
  xTitle: string | null;
  yTitle: string | null;
  from: [number, number];
  /** Cell holding the bottom-right corner. */
  to: [number, number];
  series: number;
  /** Alternative text. */
  descr?: string | null;
  /** `c:pivotSource` name of a pivot chart (`Sheet!Pivot`). */
  pivot?: string | null;
  /** Sheet and index of the pivot table a pivot chart plots (`null` when it is gone). */
  pivotAt?: [number, number] | null;
  /** Region map options (`null` for other charts; CORE-CHART-006). */
  map?: ChartMapInfo | null;
  /** The chart's elements and their options (`null` for chartex charts; CORE-CHART-005). */
  elements?: import('./chartElements').ChartElementsInfo | null;
}

/** Editable options of a region map (chartex `regionMap`). */
export interface ChartMapOptions {
  /** `mercator` | `miller` | `robinson` | `albers`; `''` = automatic. */
  projection: string;
  /** Area level (`countryRegion`, `world`, `state` …); `''` = automatic. */
  level: string;
  /** Region labels: `none` | `bestFitOnly` | `showAll`. */
  labels: string;
  /** Colour scale. */
  scale: 'sequential' | 'diverging';
  /** `RRGGBB` colours; `''` = default. */
  minColor: string;
  midColor: string;
  maxColor: string;
}

/** A region map as `charts` lists it. */
export interface ChartMapInfo {
  projection: string | null;
  level: string | null;
  labels: string | null;
  scale: 'sequential' | 'diverging';
  categorical: boolean;
  minColor: string | null;
  midColor: string | null;
  maxColor: string | null;
  /** `needsDataset`: a map of provinces without a boundary dataset for its locations. */
  status: 'ok' | 'needsDataset';
}

export interface Rejection {
  title: string;
  message: string;
  style: string;
}

export interface PageSetupInfo {
  orientation: 'portrait' | 'landscape';
  paperSize: number;
  scale: number;
  fit: [number, number] | null;
  margins: [number, number, number, number];
  printArea: string | null;
  titleRows: [number, number] | null;
  gridLines: boolean;
  extra: PrintSetupInfo;
}

/** Header / footer texts with `&` codes (ECMA-376 Part 1, §18.3.1.46). */
export interface HeaderFooterSpec {
  oddHeader: string;
  oddFooter: string;
  evenHeader: string;
  evenFooter: string;
  firstHeader: string;
  firstFooter: string;
  differentOddEven: boolean;
  differentFirst: boolean;
  scaleWithDoc?: boolean;
  alignWithMargins?: boolean;
}

export type PrintErrors = 'displayed' | 'blank' | 'dash' | 'NA';
export type PrintComments = 'none' | 'atEnd' | 'asDisplayed';
export type PageOrder = 'downThenOver' | 'overThenDown';

/** Optional `setPageSetup` fields beyond the basics. */
// A type alias (not an interface) so `setPageSetup` stays assignable to `{ cmd: string; [k: string]: unknown }`.
export type PrintSetupExtra = {
  titleCols?: [number, number] | null;
  printAreas?: SheetRange[];
  headings?: boolean;
  centerH?: boolean;
  centerV?: boolean;
  pageOrder?: PageOrder;
  firstPageNumber?: number | null;
  blackAndWhite?: boolean;
  draft?: boolean;
  errors?: PrintErrors;
  comments?: PrintComments;
  /** Header and footer margins in inches. */
  hfMargins?: [number, number];
  headerFooter?: HeaderFooterSpec;
};

/** `pageSetup` query: the extra print settings. */
export interface PrintSetupInfo {
  titleCols: [number, number] | null;
  headings: boolean;
  centerH: boolean;
  centerV: boolean;
  pageOrder: PageOrder;
  firstPageNumber: number | null;
  blackAndWhite: boolean;
  draft: boolean;
  errors: PrintErrors;
  comments: PrintComments;
  hfMargins: [number, number];
  headerFooter: Required<HeaderFooterSpec>;
  /** Header / footer pictures (`&G`) by section id (`CH`, `LFFIRST`, …), size in points. */
  hfPictures?: { section: string; width: number; height: number; name: string }[];
  /** 1-based first row / column of each page after a manual break. */
  rowBreaks: number[];
  colBreaks: number[];
}

/** `printPreview` result. */
export interface PrintPreviewInfo {
  pages: number;
  page: PageDisplayList | null;
}

export interface SheetHost {
  init(): Promise<void>;
  /**
   * Opens a workbook; encrypted files ([MS-OFFCRYPTO]) need `password`: the
   * promise rejects with `password required` / `wrong password`.
   */
  open(bytes: Uint8Array, name: string, password?: string): Promise<WorkbookInfo>;
  newWorkbook(name: string): Promise<WorkbookInfo>;
  info(): Promise<WorkbookInfo>;
  render(view: SheetView): Promise<PageDisplayList>;
  hitTest(view: SheetView, x: number, y: number): Promise<SheetHit>;
  rangeRect(
    view: SheetView,
    r0: number,
    c0: number,
    r1: number,
    c1: number,
  ): Promise<ScreenRect | null>;
  /**
   * Width and height of the used area for the scroll bars. A third number other than 0: rows
   * below the window are not fitted to their text yet, each call does some more of them.
   */
  contentSize(sheet: number): Promise<[number, number, number?]>;
  cell(sheet: number, row: number, col: number): Promise<CellDetails>;
  /** Sets inputs as one undo step. */
  setInputs(sheet: number, cells: [number, number, string][]): Promise<void>;
  structural(
    sheet: number,
    rows: boolean,
    at: number,
    count: number,
    remove: boolean,
  ): Promise<void>;
  undo(): Promise<boolean>;
  redo(): Promise<boolean>;
  addSheet(name?: string): Promise<number>;
  renameSheet(sheet: number, name: string): Promise<void>;
  deleteSheet(sheet: number): Promise<void>;
  save(format: SheetSaveFormat, sheet: number): Promise<Uint8Array>;
  exportPdf(): Promise<Uint8Array>;
  /** PDF of a print job (CORE-PRINT-001). */
  printPdf?(options: import('./print').PrintOptions): Promise<Uint8Array>;
  /** Sheet `index` of a print job's PDF (print panel preview). */
  printPreview?(
    options: import('./print').PrintOptions,
    index: number,
  ): Promise<import('./print').PrintPreview>;
  getGlyphOutlines(face: number, glyphs: number[]): Promise<GlyphOutline[]>;
  /** Runs an editing command; the result shape depends on the command. */
  exec<T = unknown>(cmd: SheetCommand): Promise<T>;
  /**
   * Notifies about changes made outside this editor (collaborators); the UI
   * re-reads info and redraws. Hosts without collaboration omit it.
   */
  onExternalChange?(listener: () => void): () => void;
  /** Binds the workbook to a live session (`bo_engine::sheet::collab`); the seeder gets its change. */
  collabStart?(seed: boolean, clientId: number): Promise<SheetCollabChange>;
  /** Local changes to share since the last call. */
  collabLocal?(): Promise<SheetCollabChange>;
  /** Applies a replica change (`WasmCollab.takeRemote`). */
  collabApply?(change: string): Promise<WorkbookInfo>;
  /**
   * The mode shapes are shared in (`SheetEngine::collab_sync`): the change to publish, whether
   * this workbook changed, and how many sheet entries of older builds have come in.
   */
  collabSync?(
    old: boolean,
    leader: boolean,
    settled: boolean,
  ): Promise<{ change: SheetCollabChange; shown: boolean; foreign: number }>;
  collabStop?(): Promise<void>;
  /**
   * Live collaboration: publish this user's selection (sheet name + A1 range) as
   * presence. Hosts without collaboration omit it.
   */
  collabSelect?(sheet: string, range: string): void;
  /**
   * Live collaboration: whether the last undo / redo met a step it can no longer reach because
   * the shared workbook has changed under it. That step is dropped, the workbook is as before.
   */
  collabStepLost?(): boolean;
  /**
   * Whether this window may refresh queries on a timer: not while the file is only shown, and
   * one participant of a live session alone does it. Hosts that leave it out always may.
   */
  mayRefreshByItself?(): boolean;
  /** Collaborators' selected cells / ranges (presence), on every change. */
  onSheetPeers?(listener: (peers: SheetPeer[]) => void): () => void;
}

/** A `bo-collab` change envelope (cells, meta, texts …) as JSON. */
export type SheetCollabChange = Record<string, unknown>;

/** Method names understood by both transports (web worker and Tauri). */
export type SheetMethod =
  | 'open'
  | 'newWorkbook'
  | 'info'
  | 'render'
  | 'hitTest'
  | 'rangeRect'
  | 'contentSize'
  | 'cell'
  | 'setInputs'
  | 'structural'
  | 'undo'
  | 'redo'
  | 'addSheet'
  | 'renameSheet'
  | 'deleteSheet'
  | 'save'
  | 'exportPdf'
  | 'printPdf'
  | 'printPreview'
  | 'exec'
  | 'collabStart'
  | 'collabLocal'
  | 'collabApply'
  | 'collabSync'
  | 'collabStop'
  | 'glyphs';

/** One call to the engine; JSON results are already parsed by the transport. */
export type SheetRpc = (method: SheetMethod, args: unknown[]) => Promise<unknown>;

const v = (view: SheetView): number[] => [
  view.sheet,
  view.scrollX,
  view.scrollY,
  view.width,
  view.height,
];

/** {@link SheetHost} over any {@link SheetRpc} transport. */
export class RpcSheetHost implements SheetHost {
  constructor(
    private readonly rpc: SheetRpc,
    private readonly ready: () => Promise<void> = async () => {},
  ) {}

  private async call<T>(method: SheetMethod, ...args: unknown[]): Promise<T> {
    await this.ready();
    return (await this.rpc(method, args)) as T;
  }

  init(): Promise<void> {
    return this.ready();
  }
  open(bytes: Uint8Array, name: string, password?: string) {
    return this.call<WorkbookInfo>('open', bytes, name, password ?? null);
  }
  newWorkbook(name: string) {
    return this.call<WorkbookInfo>('newWorkbook', name);
  }
  info() {
    return this.call<WorkbookInfo>('info');
  }
  render(view: SheetView) {
    return this.call<PageDisplayList>('render', ...v(view));
  }
  hitTest(view: SheetView, x: number, y: number) {
    return this.call<SheetHit>('hitTest', ...v(view), x, y);
  }
  rangeRect(view: SheetView, r0: number, c0: number, r1: number, c1: number) {
    return this.call<ScreenRect | null>('rangeRect', ...v(view), r0, c0, r1, c1);
  }
  contentSize(sheet: number) {
    return this.call<[number, number, number?]>('contentSize', sheet);
  }
  cell(sheet: number, row: number, col: number) {
    return this.call<CellDetails>('cell', sheet, row, col);
  }
  setInputs(sheet: number, cells: [number, number, string][]) {
    return this.call<void>('setInputs', sheet, JSON.stringify(cells));
  }
  structural(sheet: number, rows: boolean, at: number, count: number, remove: boolean) {
    return this.call<void>('structural', sheet, rows, at, count, remove);
  }
  undo() {
    return this.call<boolean>('undo');
  }
  redo() {
    return this.call<boolean>('redo');
  }
  addSheet(name?: string) {
    return this.call<number>('addSheet', name ?? null);
  }
  renameSheet(sheet: number, name: string) {
    return this.call<void>('renameSheet', sheet, name);
  }
  deleteSheet(sheet: number) {
    return this.call<void>('deleteSheet', sheet);
  }
  save(format: SheetSaveFormat, sheet: number) {
    return this.call<Uint8Array>('save', format, sheet);
  }
  exportPdf() {
    return this.call<Uint8Array>('exportPdf');
  }
  printPdf(options: import('./print').PrintOptions) {
    return this.call<Uint8Array>('printPdf', JSON.stringify(options));
  }
  printPreview(options: import('./print').PrintOptions, index: number) {
    return this.call<import('./print').PrintPreview>(
      'printPreview',
      JSON.stringify(options),
      index,
    );
  }
  getGlyphOutlines(face: number, glyphs: number[]) {
    return this.call<GlyphOutline[]>('glyphs', face, glyphs);
  }
  exec<T = unknown>(cmd: SheetCommand) {
    return this.call<T>('exec', JSON.stringify(cmd));
  }
  collabStart(seed: boolean, clientId: number) {
    return this.call<SheetCollabChange>('collabStart', seed, clientId);
  }
  collabLocal() {
    return this.call<SheetCollabChange>('collabLocal');
  }
  collabApply(change: string) {
    return this.call<WorkbookInfo>('collabApply', change);
  }
  collabSync(old: boolean, leader: boolean, settled: boolean) {
    return this.call<{ change: SheetCollabChange; shown: boolean; foreign: number }>(
      'collabSync',
      old,
      leader,
      settled,
    );
  }
  collabStop() {
    return this.call<void>('collabStop');
  }
}
