/**
 * Platform Abstraction Layer (prompt §3.4).
 *
 * UI and editor code never call browser-only or Tauri-only APIs for
 * platform-dependent work: everything goes through {@link Platform}.
 * `apps/web` builds a `WebPlatform`, `apps/desktop` a `DesktopPlatform`;
 * the rest of the code base is shared 100%.
 */

import type { InspectFix, InspectReport, InspectCommand } from './inspect';
import type { ReplaceResult } from './saveTarget';
import type { FindResult, FormatMark, OutlineItem, ViewCommand } from './views';
import type { SignatureLineCommand, SignatureLineImages, SignatureLineInfo } from './sigline';
import type { CharAdvanced, CharAdvancedPatch, RubySpec } from './charfx';

// ---------------------------------------------------------------- engine data

/** Page size in points. */
export interface PageSize {
  width: number;
  height: number;
}

/** Summary of an open document (mirrors `bo_engine::DocInfo`). */
export interface DocInfo {
  name: string;
  pageCount: number;
  pages: PageSize[];
  wordCount: number;
  /** Words in text boxes, footnotes and endnotes, which `wordCount` leaves out (absent: none). */
  wordsBeside?: number;
  /** `slide` for presentations (pages are slides), `doc` otherwise. */
  kind?: 'doc' | 'slide';
  /** The file has macros: they are kept when saving but never run. */
  macros?: boolean;
  /** Runs converted from TCVN3 / VNI fonts to Unicode on open (undo restores them). */
  legacyConverted?: number;
  /** Saved with a password ([MS-OFFCRYPTO]). */
  protected?: boolean;
  /**
   * Package variant the next save produces (`docx`, `dotm`, `ppsx`, …): the opened
   * file's, by its main part's content type, unless `saveFormat` changed it.
   */
  variant?: string;
  /** The VBA project of the opened legacy file was signed: the signature is left out on save. */
  vbaSignatureDropped?: boolean;
  /** What the opened `.doc` has and is not read yet: keys of `legacy.lost`. */
  lost?: string[];
}

/** Error messages of `EngineHost.open` for protected files. */
export const PASSWORD_REQUIRED = 'password required';
export const WRONG_PASSWORD = 'wrong password';

export type Rgba = [number, number, number, number];
/** `[glyphId, x, y, cluster]` relative to the run origin. */
export type Glyph = [number, number, number, number];

/** Display list command (mirrors `bo_render::Command`). Units: points, y down. */
export type DisplayCommand =
  | { op: 'fillRect'; x: number; y: number; w: number; h: number; color: Rgba }
  | {
      op: 'line';
      x1: number;
      y1: number;
      x2: number;
      y2: number;
      width: number;
      color: Rgba;
      /** (on, off) dash lengths. */
      dash?: [number, number];
    }
  | {
      op: 'image';
      x: number;
      y: number;
      w: number;
      h: number;
      /** Image id (document media part or slide image), bytes via `EngineHost.getMedia`. */
      image: string;
      /** l, t, r, b fractions cut away. */
      crop?: [number, number, number, number];
      /** Degrees clockwise. */
      rotation?: number;
    }
  | {
      op: 'glyphs';
      face: number;
      size: number;
      x: number;
      y: number;
      color: Rgba;
      text: string;
      glyphs: Glyph[];
    }
  | { op: 'pushClip'; x: number; y: number; w: number; h: number }
  | { op: 'popClip' }
  | { op: 'path'; segs: PathSeg[]; fill: Paint | null; stroke: Stroke | null }
  /** Pre-multiply the transform `[a, b, c, d, e, f]` (canvas `transform()` order). */
  | { op: 'pushTransform'; m: [number, number, number, number, number, number] }
  | { op: 'popTransform' }
  /** Intersect the clip with a path (nonzero rule; paired with `popClip`). */
  | { op: 'pushClipPath'; segs: PathSeg[] }
  /** Multiply the opacity of what follows (paired with `popOpacity`). */
  | { op: 'pushOpacity'; alpha: number }
  | { op: 'popOpacity' }
  /** Filled path blurred by `radius` points (soft shadow). */
  /** Soft shadow / glow: the path grown by `spread` (glow, §20.1.8.32) and blurred by `radius`. */
  | { op: 'blurPath'; segs: PathSeg[]; color: Rgba; radius: number; spread?: number }
  /**
   * Transparency group (PDF pages, ISO 32000-1 §11.3.5 / §11.6.5): what follows up to the
   * matching `popGroup` is composited with `blend` and, when set, through `mask`.
   */
  | { op: 'pushGroup'; blend?: BlendMode; mask?: SoftMask; knockout?: boolean }
  | { op: 'popGroup' }
  /**
   * Shading pattern (ECMA-376 §17.18.78) over the preceding `fillRect` (which holds the
   * pattern's mixed colour): 8 × 8 device pixels from the page origin, bit 7 of a `tile` row
   * = left column, set bits `fg`, others `bg`. Backends without device tiles keep the mix.
   */
  | {
      op: 'fillPattern';
      x: number;
      y: number;
      w: number;
      h: number;
      tile: number[];
      fg: Rgba;
      bg: Rgba;
      /** Pattern fills of slides: tile pixels of 0.75 pt, drawn in print and exports too. */
      paper?: boolean;
    };

/** Blend modes of `bo_render::BlendMode` (ISO 32000-1 §11.3.5, Tables 136–137). */
export type BlendMode =
  | 'multiply'
  | 'screen'
  | 'overlay'
  | 'darken'
  | 'lighten'
  | 'colorDodge'
  | 'colorBurn'
  | 'hardLight'
  | 'softLight'
  | 'difference'
  | 'exclusion'
  | 'hue'
  | 'saturation'
  | 'color'
  | 'luminosity';

/** Soft mask of a group (`bo_render::SoftMask`, ISO 32000-1 §11.6.5.2). */
export interface SoftMask {
  /** Luminosity (`/S /Luminosity`) rather than alpha mask. */
  luminosity: boolean;
  /** Backdrop colour (`/BC`), the mask value outside its drawing. */
  backdrop: Rgba;
  commands: DisplayCommand[];
}

/** Path segment as serialised by serde (`bo_render::PathSeg`). */
export type PathSeg =
  | { M: [number, number] }
  | { L: [number, number] }
  | { Q: [number, number, number, number] }
  | { C: [number, number, number, number, number, number] }
  | 'Z';

export interface GradientStop {
  offset: number;
  color: Rgba;
}

export type Paint =
  | { type: 'solid'; color: Rgba }
  | { type: 'linear'; x1: number; y1: number; x2: number; y2: number; stops: GradientStop[] }
  | { type: 'radial'; cx: number; cy: number; r: number; stops: GradientStop[] };

export interface Stroke {
  width: number;
  color: Rgba;
  dash: number[];
  cap: string;
  join: string;
}

/** Display list of a page (mirrors `bo_render::PageList`). */
export interface PageDisplayList {
  width: number;
  height: number;
  commands: DisplayCommand[];
  /** Review markup drawn beside the page in the view only (BlueDoc). */
  markup?: PageMarkup;
  /** Formatting marks (¶ · →) when shown (view only, BlueDoc). */
  marks?: FormatMark[];
  /** Gridlines of borderless table cells, `[x1, y1, x2, y2]` (view only, BlueDoc). */
  grid?: [number, number, number, number][];
  /** Shaded merge fields, `[x, y, w, h]` (view only, BlueDoc). */
  fields?: [number, number, number, number][];
  /** Merge rules that show nothing in the text (view only, BlueDoc). */
  rules?: { x: number; y: number; h: number; p: number; o: number; kind: string; code: string }[];
}

/** Kind of a mark in the review markup (mirrors `bo_layout::MarkKind`). */
export type MarkKind = 'insert' | 'delete' | 'format' | 'comment';

/** Change bar in the left margin (points; mirrors `bo_layout::ChangeBar`). */
export interface ChangeBar {
  x: number;
  top: number;
  bottom: number;
  color: string;
}

/** Balloon (or collapsed icon) in the markup area (points; mirrors `bo_layout::Balloon`). */
export interface Balloon {
  id: number;
  kind: MarkKind;
  author: string;
  date: string | null;
  text: string;
  done: boolean;
  color: string;
  x: number;
  y: number;
  w: number;
  h: number;
  anchorX: number;
  anchorY: number;
  icon: boolean;
}

/** Markup of a page: the view's page grows by `width` (mirrors `bo_layout::PageMarkup`). */
export interface PageMarkup {
  width: number;
  bars: ChangeBar[];
  balloons: Balloon[];
}

/** Glyph outline: SVG path in font units with y pointing down. */
export interface GlyphOutline {
  face: number;
  glyph: number;
  unitsPerEm: number;
  path: string;
}

// ---------------------------------------------------------------- editing (mirrors bo_engine::edit)

/** Caret position: body paragraph id and byte offset in its text. */
export interface Pos {
  p: number;
  o: number;
}

/** A bookmark of the main text (`bookmarkList`). */
export interface BookmarkInfo {
  name: string;
  start: Pos;
  end: Pos;
  /** Hidden (`_Ref…`, `_Toc…`): shown only with "Hidden bookmarks". */
  hidden: boolean;
}

export interface Selection {
  anchor: Pos;
  focus: Pos;
}

export interface CaretRect {
  page: number;
  x: number;
  y: number;
  h: number;
}

export interface SelRect {
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export type Alignment = 'Left' | 'Center' | 'Right' | 'Justify' | 'Distribute';

/** Formatting at the selection (ribbon toggle states). */
export interface FormatState {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  superscript: boolean;
  subscript: boolean;
  font: string | null;
  /** The theme font it comes from: `+Body` or `+Headings`. */
  themeFont?: string;
  sizeHalfPoints: number | null;
  color: string | null;
  /** Theme colour of `color`: `accent1`, `accent1+33` (w:themeTint), `text1-BF` (w:themeShade). */
  colorTheme?: string;
  highlight: string | null;
  align: Alignment;
  style: string | null;
  bullets: boolean;
  numbering: boolean;
  /** List level of the paragraph (zero-based), in a list. */
  listLevel?: number;
  canUndo: boolean;
  canRedo: boolean;
  /** Effective paragraph indents and spacing (twips); `firstLine` < 0 = hanging. */
  indentLeft?: number;
  indentRight?: number;
  firstLine?: number;
  spaceBefore?: number;
  spaceAfter?: number;
  lineSpacing?: { rule: LineRule; value: number };
  tabs?: TabSpec[];
  shading?: string | null;
  /** Theme colour of `shading`, as `colorTheme`. */
  shadingTheme?: string;
  section?: SectionState;
  table?: TableState | null;
  /** Floating picture at the selection (mirrors `bo_edit::picture::PictureState`). */
  picture?: PictureState | null;
  /** A picture the picture tools act on is at the selection (CORE-PIC-001). */
  pictureTools?: boolean;
  /** A shape or text box is at the selection. */
  shapeTools?: boolean;
  /** A group of shapes is at the selection. */
  groupTools?: boolean;
  /** The picture, shape or group the Arrange commands act on (points, degrees). */
  drawing?: {
    width: number;
    height: number;
    rotation: number;
    floating: boolean;
    /** Lock aspect ratio: one side follows the other. */
    lockAspect?: boolean;
  } | null;
  /** The generated table the caret is in. */
  reference?: 'TOC' | 'FIGURES' | 'INDEX' | 'TOA' | 'BIBLIOGRAPHY';
  /** The caret is in a drop cap. */
  dropCap?: boolean;
  /** The document has footnotes or endnotes. */
  notes?: boolean;
  /** A SmartArt is at the selection (CORE-SMART-005). */
  smartArt?: boolean;
  /** A chart is at the selection (CORE-CHART-007 in BlueDoc). */
  chart?: boolean;
  /** An embedded / linked object is at the selection (CORE-EMBED-001, CORE-UI-008). */
  ole?: boolean;
  /** Proofing language of the selection (§17.3.2.20 lang, BCP 47), null when not set. */
  lang?: string | null;
  /** Spelling and grammar are not checked (§17.3.2.21 noProof). */
  noProof?: boolean;
  /** Advanced character formatting (Font dialog, DOC-FMT-001). */
  advanced?: CharAdvanced;
  /** Target of the hyperlink at the caret (§17.16.22 hyperlink). */
  link?: string;
  /** Its screen tip and target frame. */
  linkExtra?: { tip?: string; frame?: string };
}

/** Position of a floating picture in points (§20.4.2.10 positionH / §20.4.2.11 positionV). */
export interface PictureState {
  x: number;
  y: number;
  hRelative: string;
  vRelative: string;
}

/** Line spacing rule (§17.18.48): `auto` in 240ths of a line, else twips. */
export type LineRule = 'auto' | 'exact' | 'atLeast';

export type TabKind = 'left' | 'center' | 'right' | 'decimal' | 'bar';

/** Tab stop (twips from the left margin, §17.3.1.37). */
export interface TabSpec {
  pos: number;
  align?: TabKind;
  leader?: 'none' | 'dot' | 'hyphen' | 'underscore';
}

/** Page setup of the caret's section (twips; mirrors `bo_edit::SectionState`). */
export interface SectionState {
  index: number;
  count: number;
  width: number;
  height: number;
  marginTop: number;
  marginBottom: number;
  marginLeft: number;
  marginRight: number;
  header: number;
  footer: number;
  columns: number;
  columnSpace: number;
  /** Widths of the first two columns when each has its own. */
  columnWidths?: [number, number];
  /** How lines are numbered (absent: they are not) and automatic hyphenation. */
  lineNumbers?: LineNumbering['restart'];
  autoHyphenation?: boolean;
  titlePage: boolean;
  evenAndOdd: boolean;
  /** §17.11.19 numRestart / §17.11.21 pos of the section's footnotes. */
  footnoteRestart?: NoteRestart;
  footnotePos?: NotePos;
}

/** Page setup sent with `setPageSetup` (twips). */
export type PageSetupSpec = Omit<
  SectionState,
  | 'index'
  | 'count'
  | 'titlePage'
  | 'evenAndOdd'
  | 'columnWidths'
  | 'lineNumbers'
  | 'autoHyphenation'
> & {
  /** §17.6.11 pgMar @w:gutter (unset = unchanged; round 13). */
  gutter?: number;
  /** §17.6.23 vAlign. */
  vAlign?: 'top' | 'center' | 'both' | 'bottom';
  /** §17.11.16 noEndnote: endnotes wait for the end of the next section. */
  noEndnote?: boolean;
  /** §17.6.22 type: how the section starts. */
  start?: 'continuous' | 'nextColumn' | 'nextPage' | 'evenPage' | 'oddPage';
  /** §17.10.6 titlePg. */
  titlePage?: boolean;
  /** §17.15.1.35 evenAndOddHeaders (document-wide). */
  evenAndOdd?: boolean;
  /** §17.15.1.57 mirrorMargins (document-wide). */
  mirrorMargins?: boolean;
  /** §17.15.1.49 gutterAtTop (document-wide). */
  gutterTop?: boolean;
  /** §17.15.1.65 printTwoOnOne (document-wide). */
  twoOnOne?: boolean;
  /** §17.15.1.13 bookFoldPrinting (document-wide). */
  bookFold?: boolean;
};

/** The table holding the caret (mirrors `bo_edit::TableState`). */
export interface TableState {
  /** Diagonals of the caret's cell (§17.4.80 tl2br, §17.4.79 tr2bl), when it has one. */
  cellDiagonals?: [object | null, object | null];
  rows: number;
  cols: number;
  row: number;
  col: number;
  headerRow: boolean;
  shading: string | null;
  /** Theme colour of `shading`, as `FormatState.colorTheme`. */
  shadingTheme?: string;
  align: Alignment;
  widthPct: number | null;
  width: number;
  multiCell: boolean;
  /** The selected cells are the whole table, whole rows or whole columns. */
  part?: 'table' | 'rows' | 'columns';
  merged: boolean;
  /** Text direction of the caret's cell (§17.4.72); null = horizontal. */
  direction: TextDirection | null;
  /** Text wraps around the table (§17.4.58 tblpPr). */
  wrap: boolean;
  /** Fixed column widths (§17.4.53 tblLayout). */
  fixedLayout: boolean;
  /** Vertical alignment of the caret's cell (§17.4.84); absent = top. */
  vAlign?: 'Top' | 'Center' | 'Bottom';
  /** Horizontal alignment of the caret's paragraph in its cell. */
  cellHAlign: Alignment;
  /** Height of the caret's row in twips (0 = automatic). */
  rowHeight: number;
  /** Width of the caret's column in twips. */
  colWidth: number;
  /** Default left / right cell margins in twips. */
  cellMargin: [number, number];
  /** Indent from the left margin in twips (§17.4.50 tblInd). */
  indent?: number;
  /** The caret's row may not break across pages (§17.4.6 cantSplit). */
  cantSplit?: boolean;
  /** The caret's row height is exact (§17.4.81 hRule="exact"). */
  rowExact?: boolean;
  /** Default top / bottom cell margins in twips. */
  cellMarginV?: [number, number];
  /** Space between cells in twips (0 = none). */
  cellSpacing?: number;
  /** The table's style (§17.4.62 tblStyle); absent: none. */
  style?: string;
  /** The quick look whose style the table has; absent: another style or none. */
  look?: string;
  /** The parts of its style the table shows (§17.4.56 tblLook). */
  lookOptions?: {
    headerRow: boolean;
    totalRow: boolean;
    firstColumn: boolean;
    lastColumn: boolean;
    bandedRows: boolean;
    bandedColumns: boolean;
  };
  /** Alternative text (§17.4.62 tblCaption, §17.4.47 tblDescription). */
  caption?: string;
  description?: string;
  /** §17.4.58 tblpPr of a table with text around it. */
  float?: TableFloat | null;
  overlap?: boolean;
}

/** §17.18.93 ST_TextDirection (transitional names). */
export type TextDirection = 'lrTb' | 'tbRl' | 'btLr' | 'lrTbV' | 'tbRlV' | 'tbLrV';

/** Sort Text (mirrors `bo_edit::sort_text::TextSort`). */
export interface TextSort {
  /** Up to three; `field` (0-based) of the paragraph, else all of it. */
  keys: { field?: number; by: 'text' | 'number' | 'date'; descending: boolean }[];
  /** Between the fields: a tab when empty. */
  separator?: string;
  /** The first paragraph stays. */
  header?: boolean;
  caseSensitive?: boolean;
  dayFirst?: boolean;
  /** Letters with marks count as their base letter (English order). */
  plainLetters?: boolean;
}

/** One level of a table sort (mirrors `bo_edit::table_tools::SortKey`). */
export interface TableSortKey {
  /** Grid column, 0-based. */
  column: number;
  kind: 'text' | 'textCase' | 'number' | 'date';
  descending: boolean;
}

/** A shading pattern (§17.18.78 ST_Shd value, pattern colour RRGGBB; round 13). */
export interface ShadingPatternSpec {
  val: string;
  color?: string | null;
}

/** A border line of the Borders and Shading dialog (mirrors `bo_edit::table::BorderPen`). */
export interface BorderPen {
  /** §17.18.2 ST_Border style. */
  style: string;
  /** Width in eighths of a point. */
  size: number;
  /** RRGGBB; null = automatic. */
  color?: string | null;
  /** §17.18.2 w:shadow (Shadow setting, round 13). */
  shadow?: boolean;
  /** §17.18.2 w:frame (3-D setting). */
  frame?: boolean;
}

/** Edges set exactly (null removes one; mirrors `bo_edit::table::BorderEdges`). */
export interface BorderEdges {
  top?: BorderPen | null;
  left?: BorderPen | null;
  bottom?: BorderPen | null;
  right?: BorderPen | null;
  /** Between rows (paragraphs: `between`). */
  insideH?: BorderPen | null;
  insideV?: BorderPen | null;
  /** §17.4.80 / §17.4.79 cell diagonals (cells only). */
  tl2br?: BorderPen | null;
  tr2bl?: BorderPen | null;
}

/** §17.4.58 tblpPr (mirrors `bo_model::TableFloat`, snake_case fields). */
export interface TableFloat {
  left_from_text: number;
  right_from_text: number;
  top_from_text: number;
  bottom_from_text: number;
  horz_anchor: 'margin' | 'page' | 'text' | null;
  vert_anchor: 'margin' | 'page' | 'text' | null;
  x: number;
  x_align: string | null;
  y: number;
  y_align: string | null;
}

/** One cell of a table on its page (points), between two lines of the grid. */
export interface TableFrameCell {
  row: number;
  /** Grid lines at its left and right edge (0: the table's left edge). */
  from: number;
  to: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The part of a table on one page (mirrors `bo_engine::table_frame::TableFrame`). */
export interface TableFrame {
  page: number;
  /** A paragraph of the table. */
  para: number;
  /** Row of the caret, or of the point asked for. */
  row: number;
  /** Left and right edge of the text of that cell. */
  text: [number, number];
  /** Default left and right cell margins. */
  margins: [number, number];
  /** A right-to-left table: it starts at its right edge. */
  rtl: boolean;
  /** The first / the last row is on this page. */
  starts: boolean;
  ends: boolean;
  /** Its place from its paragraph and the edge of the text; zero in the text or on the page. */
  place?: [number, number];
  cells: TableFrameCell[];
}

export type TableEdit =
  /** Drag a line between columns by `delta` twips (0: the table's left edge). */
  | { kind: 'columnLine'; line: number; delta: number }
  | { kind: 'rowLine'; row: number; height: number }
  /** Scale the table (twips). */
  | { kind: 'resize'; width: number | null; height: number | null }
  | {
      kind:
        'deleteRow' | 'deleteColumn' | 'deleteCell' | 'deleteTable' | 'mergeCells' | 'splitCell';
    }
  | { kind: 'insertRow'; below: boolean }
  | { kind: 'insertCell'; right: boolean }
  | { kind: 'insertCellDown' | 'deleteCellUp' }
  | { kind: 'insertColumn'; right: boolean }
  /** `whole`: every cell of the table (round 12). */
  | { kind: 'shading'; hex: string | null; whole?: boolean; pattern?: ShadingPatternSpec | null }
  /** Exact borders of the table or (cells) of the selected cells (round 12). */
  | ({ kind: 'setBorders'; cells?: boolean } & BorderEdges)
  /** One side of the selected cells without a line, or drawn with `pen`; the others stay. */
  | { kind: 'clearEdge'; edge: 'top' | 'left' | 'bottom' | 'right'; pen?: BorderPen }
  | { kind: 'cellDiagonal'; down?: boolean; pen?: BorderPen | null }
  /** §17.4.63 tblCaption / §17.4.58 tblDescription; empty removes. */
  | { kind: 'altText'; title: string; description: string }
  /** §17.4.58 tblpPr and §17.4.56 tblOverlap. */
  | { kind: 'position'; float: TableFloat; overlap?: boolean }
  | {
      kind: 'borders';
      preset:
        | 'all'
        | 'none'
        | 'outside'
        /** As `outside`, but lines that are there already stay (Border Painter). */
        | 'paint'
        | 'inside'
        | 'top'
        | 'bottom'
        | 'left'
        | 'right'
        | 'insideH'
        | 'insideV';
      /** §17.18.2 ST_Border style, width in eighths of a point, colour RRGGBB (½ pt single by default). */
      pen?: { style: string; size: number; color?: string | null };
    }
  | { kind: 'properties'; widthPct?: number | null; width?: number | null; align?: Alignment }
  | { kind: 'headerRow'; on: boolean }
  /** Heights are measured by the engine when omitted. */
  | { kind: 'distributeRows'; heights?: number[] }
  | { kind: 'distributeColumns' }
  /** Content widths are measured by the engine when omitted. */
  | { kind: 'autoFit'; mode: 'contents' | 'window' | 'fixed'; widths?: number[] }
  | { kind: 'sort'; keys: TableSortKey[]; header: boolean }
  | { kind: 'textDirection'; dir: TextDirection | null }
  | { kind: 'wrap'; around: boolean }
  | {
      kind: 'cellAlign';
      vertical: 'Top' | 'Center' | 'Bottom';
      horizontal: Alignment;
    }
  /** Bluestar's own quick looks: plain, grid, gridLight, listLight, gridBlue, listBlue, gridGreen, gridOrange. */
  | {
      kind: 'look';
      preset: string;
      options?: {
        headerRow?: boolean;
        totalRow?: boolean;
        firstColumn?: boolean;
        lastColumn?: boolean;
        bandedRows?: boolean;
        bandedColumns?: boolean;
      };
    }
  | {
      kind: 'select';
      part:
        'cell' | 'column' | 'row' | 'table' | 'prevRow' | 'nextRow' | 'prevColumn' | 'nextColumn';
    }
  | { kind: 'rowHeight'; twips: number | null }
  | { kind: 'columnWidth'; twips: number }
  | { kind: 'splitTable' }
  | { kind: 'cellMargins'; left: number; right: number }
  | { kind: 'cellMarginsVertical'; top: number; bottom: number }
  /** Space between cells in twips (0: none). */
  | { kind: 'cellSpacing'; twips: number }
  | { kind: 'indent'; twips: number }
  | { kind: 'allowRowBreak'; on: boolean }
  | { kind: 'rowHeightRule'; exact: boolean }
  /** Separator: "\t", ",", "\n" (one paragraph per cell) or any text. */
  | { kind: 'toText'; separator: string }
  | { kind: 'fromText'; separator: string; cols?: number | null };

/** §17.18.30 / §17.18.21 note placement. */
export type NotePos = 'pageBottom' | 'beneathText' | 'sectEnd' | 'docEnd';
/** §17.18.74 note numbering restart. */
export type NoteRestart = 'continuous' | 'eachSect' | 'eachPage';

/** Numbering and placement of footnotes or endnotes (§17.11.11, §17.11.4). */
export interface NoteOptions {
  pos?: NotePos | null;
  /** §17.18.59 ST_NumberFormat. */
  fmt?: string | null;
  start?: number | null;
  restart?: NoteRestart | null;
}

/** Number format of captions (§17.16.4.3.1). */
export type CaptionFormat = 'ARABIC' | 'alphabetic' | 'ALPHABETIC' | 'roman' | 'ROMAN';

/** A kind of caption: SEQ identifier, next number at the caret, format. */
export interface CaptionSeq {
  seq: string;
  next: number;
  format: CaptionFormat;
}

/**
 * Open header/footer or footnote/endnote editor, edited in place on the page
 * (mirrors `bo_engine::story::StoryState`).
 */
export interface StoryState {
  kind: 'header' | 'footer' | 'footnote' | 'endnote' | 'textBox';
  /** Id of the note being edited (`footnote` / `endnote`). */
  note?: number;
  section: number;
  variant: 'default' | 'first' | 'even';
  page: number;
  titlePage: boolean;
  evenAndOdd: boolean;
  /** Linked to the previous section's header/footer (§17.10.5). */
  linked: boolean;
  /** The section has a previous section to link to. */
  canLink: boolean;
  /** Heights of the header and footer areas of the page (points), when they are known. */
  areas?: [number, number];
  /** Objects of headers and footers beside the document text (points): never faded with it. */
  objects?: SelRect[];
  /** The text of a shape or text box in the open header or footer is being edited. */
  textBox?: boolean;
}

/** The text of a shape or text box is being edited, in the document or in a header. */
export const inTextBox = (story: StoryState | null | undefined): boolean =>
  story?.kind === 'textBox' || !!story?.textBox;

/** A footnote or endnote (mirrors `bo_edit::section::NoteInfo`). */
export interface NoteInfo {
  id: number;
  endnote: boolean;
  text: string;
  para: number | null;
  /** Byte offset of the reference in its paragraph's index text. */
  offset?: number;
}

/** Font picker entry (mirrors `bo_engine::fonts::FontChoice`). */
export interface FontChoice {
  name: string;
  /** Loaded family that displays it (metric-compatible substitute). */
  substitute: string | null;
  available: boolean;
}

/** Style gallery entry (mirrors `bo_engine::gallery::StyleEntry`, ECMA-376 Part 1, §17.7.4.17). */
export interface DocStyleEntry {
  /** `w:styleId`, passed to `applyStyle`. */
  id: string;
  name: string;
  kind: 'paragraph' | 'character';
  /** §17.7.4.14 qFormat. */
  quick: boolean;
  /** §17.7.4.19 uiPriority. */
  uiPriority?: number;
  /** Not hidden / semi-hidden (§17.7.4.16, §17.7.4.20 unhideWhenUsed once used). */
  recommended?: boolean;
  /** The content uses it. */
  inUse?: boolean;
  /** Linked character style shown with this paragraph style (§17.7.4.6 link). */
  linked?: string;
  basedOn?: string;
  /** Default of its type (cannot be deleted). */
  isDefault?: boolean;
  preview: {
    font: string;
    /** Points. */
    size: number;
    bold: boolean;
    italic: boolean;
    underline: boolean;
    /** `RRGGBB`. */
    color: string;
  };
}

/** Paste modes of BlueDoc: `styles` takes this document's definition of styles both have, `link` pastes a URL / e-mail address as a hyperlink. */
export type DocPasteMode = 'keep' | 'styles' | 'merge' | 'text' | 'link';

export interface FindOptions {
  matchCase?: boolean;
  wholeWord?: boolean;
  regex?: boolean;
  /** Wildcard pattern (`?`, `*`, `[a-z]`, `[!x]`, `{n,m}`, `@`, `<`, `>`, `( )`; `\1` in the replacement). */
  wildcards?: boolean;
  /** English words that sound like the query. */
  soundsLike?: boolean;
  /** English inflections of the query. */
  wordForms?: boolean;
  matchPrefix?: boolean;
  matchSuffix?: boolean;
  ignorePunctuation?: boolean;
  ignoreSpace?: boolean;
}

/** Formatting looked for or given by a replacement (mirrors `bo_edit::find::FindFormat`). */
export type FindFormat = Record<string, string | number | boolean>;

/** A match: paragraph `p`, byte offsets; `ep` is the end paragraph of a match spanning paragraph marks. */
export interface FindMatch {
  p: number;
  start: number;
  end: number;
  ep?: number;
}

/** Frame of an enclosed character. */
export type EncloseShape = 'circle' | 'square' | 'triangle' | 'diamond';

export type CharFormat =
  | {
      kind:
        | 'bold'
        | 'italic'
        | 'underline'
        | 'strike'
        | 'superscript'
        | 'subscript'
        | 'clear'
        | 'allCaps'
        | 'smallCaps'
        | 'doubleUnderline';
    }
  | { kind: 'font'; name: string }
  | { kind: 'size'; halfPoints: number }
  | { kind: 'color'; hex: string | null }
  | { kind: 'highlight'; hex: string | null }
  /** Proofing language (§17.3.2.20 lang); null removes the direct language. */
  | { kind: 'language'; lang: string | null }
  /** Do not check spelling or grammar (§17.3.2.21 noProof). */
  | { kind: 'noProof'; on: boolean }
  /** Font dialog: effects, spacing, position, scale, border, typography (DOC-FMT-001). */
  | { kind: 'advanced'; patch: CharAdvancedPatch };

export type ParaFormat =
  | { kind: 'align'; align: Alignment }
  | { kind: 'increaseIndent' | 'decreaseIndent' | 'bullets' | 'numbering' | 'clear' | 'reset' }
  /** §17.9.3 ilvl of the listed paragraphs (0–8); null takes them out of the list. */
  | { kind: 'listLevel'; level: number | null }
  | { kind: 'lineSpacing'; value: number }
  | { kind: 'lineSpacingRule'; rule: LineRule; value: number }
  | {
      kind: 'spaceBefore' | 'spaceAfter' | 'indentLeft' | 'indentRight' | 'indentFirstLine';
      twips: number;
    }
  | { kind: 'indents'; left: number; right: number; firstLine: number }
  | { kind: 'tabs'; tabs: TabSpec[] }
  /** §17.3.1.24 pBdr: an edge toggles; outside / all replace; none removes. */
  | {
      kind: 'borders';
      preset: 'none' | 'bottom' | 'top' | 'left' | 'right' | 'inside' | 'outside' | 'all';
    }
  | { kind: 'shading'; hex: string | null; pattern?: ShadingPatternSpec | null }
  /** Exact paragraph borders and their distances from the text in points (round 12). */
  | ({
      kind: 'setBorders';
      between?: BorderPen | null;
      space?: [number, number, number, number];
    } & BorderEdges)
  /** §17.3.1.35 suppressLineNumbers / §17.3.1.34 suppressAutoHyphens. */
  | { kind: 'suppressLineNumbers' | 'suppressAutoHyphens'; on: boolean }
  /** Several paragraph properties at once (Paragraph dialog, round 13; FindFormat fields). */
  | { kind: 'props'; format: Record<string, string | number | boolean> }
  | { kind: 'style'; id: string }
  /** §17.3.1.11 framePr of a floating text frame (Format Frame); null removes it. */
  | { kind: 'frame'; frame: FloatingFrameSpec | null };

/** Mirrors `bo_model::FloatingFrame` (twips; strings are the ECMA-376 values). */
export interface FloatingFrameSpec {
  width?: number | null;
  height?: number | null;
  heightRule?: string | null;
  x?: number | null;
  y?: number | null;
  xAlign?: string | null;
  yAlign?: string | null;
  hAnchor?: string | null;
  vAnchor?: string | null;
  hSpace?: number | null;
  vSpace?: number | null;
  wrap?: string | null;
}

export type Motion =
  | 'left'
  | 'right'
  | 'wordLeft'
  | 'wordRight'
  | 'up'
  | 'down'
  | 'lineStart'
  | 'lineEnd'
  | 'pageUp'
  | 'pageDown'
  | 'docStart'
  | 'docEnd'
  | 'paraUp'
  | 'paraDown'
  | 'rowStart'
  | 'rowEnd'
  | 'columnStart'
  | 'columnEnd';

/** How tracked changes are displayed (mirrors `bo_layout::RevisionView`). */
export type RevisionView = 'markup' | 'final' | 'original';

/** Review display mode (mirrors `bo_engine::markup::MarkupMode`). */
export type MarkupMode = 'simple' | 'all' | 'none' | 'original';

/** Review display settings (mirrors `bo_engine::markup::MarkupOptions`). */
export interface MarkupOptions {
  mode: MarkupMode;
  insertionsDeletions: boolean;
  formatting: boolean;
  comments: boolean;
  hiddenReviewers: string[];
  /** All markup: deletions and formatting changes in balloons instead of inline. */
  deletionBalloons: boolean;
  /** No balloons at all: every revision and comment marked in the text (native BlueDoc). */
  inline?: boolean;
  /** Advanced Track Changes Options (native BlueDoc). */
  insMark?:
    'underline' | 'none' | 'colorOnly' | 'doubleUnderline' | 'strikethrough' | 'bold' | 'italic';
  delMark?:
    | 'strikethrough'
    | 'colorOnly'
    | 'doubleStrikethrough'
    | 'hidden'
    | 'underline'
    | 'doubleUnderline'
    | 'bold'
    | 'italic'
    | 'caret'
    | 'hash';
  insColor?: string;
  delColor?: string;
  changedLines?: 'outside' | 'left' | 'right' | 'none';
  /** Formatting marks (layout round 8). */
  fmtMark?:
    | 'none'
    | 'bold'
    | 'italic'
    | 'underline'
    | 'doubleUnderline'
    | 'strikethrough'
    | 'doubleStrikethrough'
    | 'colorOnly';
  fmtColor?: string;
  /** Moves: tracked as moves, their marks and colours. */
  trackMoves?: boolean;
  moveFromMark?: string;
  moveToMark?: string;
  moveFromColor?: string;
  moveToColor?: string;
  /** Table cell highlighting (`RRGGBB`, empty = default) of inserted / deleted / merged / split cells. */
  cellInsColor?: string;
  cellDelColor?: string;
  cellMergeColor?: string;
  cellSplitColor?: string;
  balloonWidth?: number;
  connectors?: boolean;
  pictures?: boolean;
  commentColor?: string;
}

export type RevisionKind =
  | 'insert'
  | 'delete'
  | 'moveTo'
  | 'moveFrom'
  | 'format'
  | 'paragraphFormat'
  | 'paragraphInsert'
  | 'paragraphDelete'
  | 'rowInsert'
  | 'rowDelete'
  | 'cellFormat'
  | 'tableFormat'
  | 'sectionFormat'
  | 'cellInsert'
  | 'cellDelete'
  | 'cellMerge'
  | 'rowFormat'
  | 'tableGrid'
  /** An equation edited in place: its deleted original and inserted edit as one change. */
  | 'equation';

/** Header/footer or note holding a revision (mirrors `bo_edit::StoryRef`). */
export type StoryRef =
  | { kind: 'header' | 'footer'; section: number; variant: 'default' | 'first' | 'even' }
  | { kind: 'footnote' | 'endnote'; id: number };

/** A tracked change (mirrors `bo_edit::RevisionItem`); positions are in the story when `story` is set. */
export interface RevisionItem {
  id: number;
  kind: RevisionKind;
  author: string;
  date: string | null;
  start: Pos;
  end: Pos;
  text: string;
  story?: StoryRef;
  /** Formatting changes: keys of the changed properties (`bold`, `font`, `align`, …). */
  detail?: string[];
}

/** A comment (mirrors `bo_edit::CommentInfo`); threads are rebuilt from `parent`. */
export interface CommentInfo {
  id: number;
  author: string;
  initials: string | null;
  date: string | null;
  text: string;
  done: boolean;
  parent: number | null;
  start: Pos | null;
  end: Pos | null;
  quote: string;
  /** @mentions in `text` (CORE-COMMENT-001). */
  mentions?: import('./people').Mention[];
  /** Task assigned in the comment (complete when resolved). */
  task?: import('./people').CommentTask | null;
}

/** An index entry to mark (mirrors `bo_edit::IndexMark`, §17.16.5.72 XE). */
export interface IndexMark {
  main: string;
  sub?: string;
  /** Cross-reference text instead of a page number. */
  crossRef?: string;
  /** Page range of this bookmark. */
  bookmark?: string;
  bold?: boolean;
  italic?: boolean;
}

/** A citation to mark (mirrors `bo_edit::CitationMark`, §17.16.5.62 TA). */
export interface CitationMark {
  long: string;
  short?: string;
  /** 1–16. */
  category: number;
}

/** A cross-reference target (mirrors `bo_edit::RefTarget`). */
export interface RefTarget {
  /** Bookmark name, `caption:<paragraph id>`, `para:<paragraph id>`, `footnote:<id>`… */
  id: string;
  label: string;
  kind: 'bookmark' | 'heading' | 'numbered' | 'caption' | 'footnote' | 'endnote';
  /** The label of a caption ("Figure"). */
  seq?: string;
  /** Level of a heading or list item, from 0. */
  level?: number;
}

/** What a cross-reference shows of its target (mirrors `bo_edit::RefPart`). */
export type RefPart =
  | 'text'
  | 'labelNumber'
  | 'captionText'
  | 'page'
  | 'number'
  | 'numberNoContext'
  | 'numberFull'
  | 'position'
  | 'note'
  | 'noteFormatted';

/** Mail-merge state (mirrors `bo_engine::merge::MergeState`). */
export interface MergeState {
  name: string;
  fields: string[];
  count: number;
  /** Previewed record (0-based position in the recipient list) or null when field names are shown. */
  preview: number | null;
  /** Records in the recipient list after filter and exclusions. */
  active?: number;
  /** Filter, sort and exclusions of the recipient list. */
  options?: import('./mailMerge').RecipientOptions;
}

/** Review pane state (mirrors `bo_engine::review::ReviewState`). */
export interface ReviewState {
  trackChanges: boolean;
  /** Tracking is locked (§17.15.1.29 `w:edit="trackedChanges"`); absent from older engines. */
  trackingLocked?: boolean;
  /** Unlocking tracking needs a password. */
  lockPassword?: boolean;
  author: string;
  view: RevisionView;
  /** Display mode and markup options (absent from older engines). */
  markup?: MarkupOptions;
  revisions: RevisionItem[];
  comments: CommentInfo[];
}

/** Number format of a list level (ECMA-376 Part 1, §17.18.59 `ST_NumberFormat` subset). */
export type ListNumFormat =
  | 'decimal'
  | 'decimalZero'
  | 'lowerLetter'
  | 'upperLetter'
  | 'lowerRoman'
  | 'upperRoman'
  | 'bullet'
  | 'none';

/** One level of a new multilevel list (mirrors `bo_edit::ListLevelSpec`; §17.9.6 lvl). */
export interface ListLevelSpec {
  format: ListNumFormat;
  /** Level text (§17.9.11 lvlText): `%1`…`%9` stand for the levels' numbers. */
  text: string;
  /** Start value (§17.9.25 start). */
  start: number;
  /** Left indent of the text, twips. */
  indent: number;
  /** Hanging indent of the number, twips. */
  hanging: number;
  /** Paragraph style linked to the level (§17.9.23 pStyle), e.g. `Heading1`. */
  style?: string | null;
  /** Restart after this (one-based) level (§17.9.10 lvlRestart); 0 = never, absent = the level above. */
  restart?: number | null;
  /** Legal-style numbering (§17.9.4 isLgl): every number shown as a decimal. */
  legal?: boolean;
  /** Number alignment (§17.9.7 lvlJc); absent = left. */
  align?: 'left' | 'center' | 'right';
  /** Between the number and the text (§17.9.28 suff); absent = tab. */
  suffix?: 'space' | 'nothing';
  /** Font of the number; absent = the text's. */
  font?: string;
}

/** Set numbering value (mirrors `bo_edit::ListNumbering`). */
export type ListNumbering = { kind: 'restart'; value: number } | { kind: 'continue' };

/** What a comparison of two documents can leave alone. */
export type CompareIgnored =
  | 'moves'
  | 'comments'
  | 'formatting'
  | 'case'
  | 'whiteSpace'
  | 'tables'
  | 'headers'
  | 'notes'
  | 'textBoxes'
  | 'fields';

/** Editing command sent to the engine (JSON bridge, ADR-0008). */
export type EditCommand =
  | import('./security').SecurityCommand
  /** Macro source of the open file, read-only (CORE-VBA-002) → `VbaProjectInfo`. */
  | import('./vba').VbaCommand
  | import('./picture').PictureCommand
  | import('./customXml').CustomXmlCommand
  /** Citations and bibliography (CORE-CITE-001). */
  | import('./cite').CiteCommand
  /** Embedded / linked workbooks (CORE-EMBED-001). */
  | import('./ole').OleCommand
  | import('./speech').DocSpeechCommand
  | import('./translation').DocTranslateCommand
  /** Word count of the document and the selection → `wordCount` (CORE-UI-007). */
  | { cmd: 'wordCount'; notes?: boolean }
  | import('./docStyles').DocStyleCommand
  | import('./docLists').DocListCommand
  /** Building blocks / AutoText (DOC-BB-001). */
  | import('./buildingBlocks').BuildingBlockCommand
  | DocSmartArtCommand
  | DocChartCommand
  | { cmd: 'state' | 'selectAll' | 'deleteBackward' | 'deleteForward' | 'splitParagraph' }
  /** Language of the texts charts generate: drawn only, never stored in the file. */
  | { cmd: 'setUiLanguage'; language: string }
  | { cmd: 'insertStyleSeparator' | 'autoFormatDocument' }
  | { cmd: 'undo' | 'redo' | 'insertPageBreak' | 'insertColumnBreak' | 'copy' | 'cut' }
  /** Insert › Cover Page: the cover at the document's start (replaces the current one). */
  | { cmd: 'insertCoverPage'; html: string }
  | { cmd: 'removeCoverPage' }
  /** Insert › Links › Bookmark (§17.13.6.2 bookmarkStart): around the selection, delete, select. */
  | { cmd: 'bookmarkAdd'; name: string; hidden?: boolean }
  | { cmd: 'bookmarkDelete' | 'bookmarkGoTo'; name: string }
  | { cmd: 'bookmarkList' }
  /** Undo history length → `count`; join the steps after `since` into one (BlueScript, CORE-SCRIPT-001). */
  | { cmd: 'historyLen' }
  | { cmd: 'mergeHistory'; since: number }
  | { cmd: 'setSelection'; selection: Selection }
  | { cmd: 'click'; page: number; x: number; y: number; extend?: boolean; count?: number }
  | { cmd: 'dragTo'; page: number; x: number; y: number }
  /** PageUp / PageDown by one screen: to the line at height `y` of `page`, the column kept. */
  | { cmd: 'moveScreen'; page: number; y: number; down: boolean; extend?: boolean }
  | { cmd: 'selectSentence'; page: number; x: number; y: number }
  | { cmd: 'growSelection'; step: number }
  | { cmd: 'toggleCharCode' }
  /** Block (column) selection: Alt+drag (`extend` while dragging), Ctrl+Shift+F8 + arrows. */
  /** Select more text besides the selection (Ctrl+drag); `dragTo` extends the new range. */
  | { cmd: 'addRange'; page: number; x: number; y: number }
  /** Several ranges of the main text; typing goes to the last one. */
  | { cmd: 'selectRanges'; ranges: Selection[] }
  /** Select all text formatted like the text at the selection. */
  | { cmd: 'selectSimilar' }
  | { cmd: 'blockSelect'; page: number; x: number; y: number; extend?: boolean }
  | { cmd: 'blockMove'; motion: Motion }
  | { cmd: 'blockClear' }
  /** Drag-and-drop of the selected text (Ctrl held: copy). */
  | { cmd: 'moveText'; to: Pos; copy?: boolean }
  | { cmd: 'deleteWordBackward' }
  | { cmd: 'deleteWordForward' }
  | { cmd: 'setLink'; target: string; display?: string }
  /** Link dialog: to `target` or to the heading in paragraph `heading` (mirrors `LinkSpec`). */
  | {
      cmd: 'setLinkWith';
      target?: string;
      heading?: number;
      display?: string;
      /** Shown when nothing is selected and `display` is empty. */
      name?: string;
      tip?: string;
      frame?: string;
    }
  | {
      cmd: 'changeCase';
      mode: 'sentence' | 'lower' | 'upper' | 'title' | 'toggle' | 'cycle';
    }
  /** Sort the selected paragraphs by their text (Vietnamese dictionary order). */
  | { cmd: 'sortParagraphs'; descending?: boolean }
  | {
      cmd: 'sortParagraphsBy';
      descending?: boolean;
      by?: 'text' | 'number' | 'date';
      dayFirst?: boolean;
    }
  | ({ cmd: 'sortText' } & TextSort)
  | { cmd: 'move'; motion: Motion; extend?: boolean }
  | { cmd: 'insertText'; text: string }
  | { cmd: 'formatText'; format: CharFormat }
  | { cmd: 'formatParagraph'; format: ParaFormat }
  | { cmd: 'applyStyle'; id: string }
  | { cmd: 'defineList'; levels: ListLevelSpec[]; apply?: boolean }
  | { cmd: 'setListNumbering'; numbering: ListNumbering }
  | { cmd: 'insertTable'; rows: number; cols: number }
  | { cmd: 'insertSectionBreak'; kind: 'nextPage' | 'continuous' | 'evenPage' | 'oddPage' }
  | {
      cmd: 'find';
      query: string;
      options?: FindOptions;
      format?: FindFormat;
      highlight?: boolean;
    }
  | { cmd: 'selectMatch'; match: FindMatch }
  | {
      cmd: 'replace';
      match: FindMatch;
      with: string;
      query?: string;
      options?: FindOptions;
      replaceFormat?: FindFormat;
    }
  | {
      cmd: 'replaceAll';
      query: string;
      options?: FindOptions;
      with: string;
      format?: FindFormat;
      replaceFormat?: FindFormat;
    }
  | { cmd: 'paste'; internal?: string; html?: string; text?: string; mode?: DocPasteMode }
  /** Query → `clip`: `internal` as RTF, or RTF (base64) of another program as `internal`, or
   * `html` of the same copy with the pictures it only names filled in; the `document` (base64)
   * of a copy as `internal`, whose `html` says where it ends; the `drawing` (base64) office
   * programs share as `internal`. */
  | {
      cmd: 'clipForms';
      internal?: string;
      rtf?: string;
      html?: string;
      document?: string;
      drawing?: string;
    }
  | { cmd: 'tab'; back?: boolean }
  | { cmd: 'tableEdit'; edit: TableEdit }
  /** Move the floating picture at the selection (points from its position references). */
  | { cmd: 'setPicturePosition'; x: number; y: number }
  | { cmd: 'setPageSetup'; setup: PageSetupSpec; scope?: 'section' | 'document' | 'forward' }
  /** Manage Styles › Set Defaults: §17.7.5.1 docDefaults from FindFormat fields (round 13). */
  | { cmd: 'setDocDefaults'; format: Record<string, string | number | boolean> }
  /** Remove Header / Remove Footer: what `page` shows there, on every page that has the same. */
  | { cmd: 'removeHeaderFooter'; page: number; header: boolean }
  | { cmd: 'setHeaderOptions'; titlePage?: boolean; evenAndOdd?: boolean }
  | { cmd: 'setHeaderLink'; linked: boolean }
  | { cmd: 'editNote'; endnote?: boolean; id: number }
  | {
      cmd: 'setNoteOptions';
      endnote?: boolean;
      options: NoteOptions;
      scope?: 'section' | 'document' | 'forward';
    }
  | { cmd: 'editHeaderFooter'; page: number; header: boolean }
  /** Spelling as you type (CORE-SPELL-004): marks, word at a point, ignore / add, on-off. */
  | { cmd: 'spelling'; pages?: number[] }
  | { cmd: 'spellAt'; page: number; x: number; y: number }
  | { cmd: 'spellIgnore' | 'spellAddWord'; word: string }
  | { cmd: 'setSpelling'; on: boolean }
  /** Whole-document spelling and grammar check (CORE-SPELL-005): report, corrections, options. */
  | { cmd: 'proofCheck' }
  | { cmd: 'proofEdit'; edits: ProofEdit[] }
  | { cmd: 'proofOptions'; ignoreCaps?: boolean; ignoreDigits?: boolean; autoLanguage?: boolean }
  /** AutoCorrect as you type (CORE-AUTOCORR-001): set (`options`), restore defaults (`reset`) or query. */
  | { cmd: 'autoCorrect'; options?: AutoCorrectOptions; reset?: boolean }
  /** Equations (CORE-MATH-007): insert from UnicodeMath / LaTeX, query, linear ↔ built-up. */
  | {
      cmd: 'insertEquation';
      text: string;
      latex?: boolean;
      display?: boolean;
      replace?: boolean;
      /** A numbered equation paragraph with this SEQ label. */
      numbered?: string;
    }
  /** Enclosed characters (§17.16.5.17 EQ): `text` in a frame, `none` without it → `enclosed`. */
  | { cmd: 'enclose'; text: string; shape: EncloseShape; style: 'none' | 'shrink' | 'enlarge' }
  | { cmd: 'encloseInfo' }
  /** Phonetic guide (§17.3.3.25 ruby); `replace` replaces the selected one. */
  | { cmd: 'insertRuby'; ruby: RubySpec; replace?: boolean }
  | { cmd: 'equationTemplates' }
  | { cmd: 'equation' }
  | { cmd: 'equationFormat'; linear: boolean; all?: boolean }
  /** Edit an equation in place (CORE-MATH-010): enter it, move / type / delete inside it, build up. */
  | { cmd: 'mathEnter'; end?: boolean }
  | { cmd: 'mathMove'; motion: MathMotion }
  | { cmd: 'mathInsert'; text: string }
  /** The selected equation on a line of its own, or in the text. */
  | { cmd: 'equationDisplay'; display: boolean; justify?: EquationJustify }
  /** A gallery of the Equation tab, in `structures`. */
  | { cmd: 'mathStructures'; gallery: string }
  /** Insert a structure (`MathStructureItem.id`) into the equation, or as a new one. */
  | { cmd: 'mathStructure'; id: string }
  /** The equation settings of the document, in `mathOptions`. */
  | { cmd: 'mathOptions' }
  | { cmd: 'setMathOptions'; settings: MathSettings; autoBuild: boolean }
  /** A new equation that shows `prompt` until something is typed; in an equation: leave it. */
  | { cmd: 'mathNew'; prompt: string }
  /** Select the whole equation the caret is in. */
  | { cmd: 'mathSelect' }
  /** What is typed next in the equation is ordinary text. */
  | { cmd: 'mathText'; on: boolean }
  /** The linear form is LaTeX rather than UnicodeMath. */
  | { cmd: 'mathLatex'; on: boolean }
  | { cmd: 'mathDelete'; back?: boolean }
  | { cmd: 'mathAutobuild' }
  /** Grammar and style as you type (CORE-GRAM-001). */
  | { cmd: 'setGrammar'; on: boolean }
  | { cmd: 'grammarIgnore'; rule: string; text: string }
  /** End the editing of a shape's text; the shape stays selected. */
  | { cmd: 'closeTextBox' }
  /** Opens the text of the shape at this anchor, the caret at its end. */
  | { cmd: 'editTextBox'; para: number; at: number }
  | { cmd: 'closeHeaderFooter' | 'notes' | 'clearFormatting' | 'fontList' | 'styleList' }
  | { cmd: 'pickFormat' | 'applyFormat' | 'cancelFormat' }
  | { cmd: 'insertField'; instr: string }
  | { cmd: 'insertNote'; endnote?: boolean; text?: string }
  | { cmd: 'setNoteText'; endnote?: boolean; id: number; text: string }
  /**
   * A shape (`preset`, §20.1.10.56 ST_ShapeType; default `rect`) or a text box anchored at the
   * caret, `width` × `height` points; a text box opens for typing.
   */
  | { cmd: 'insertShape'; preset?: string; textBox?: boolean; width: number; height: number }
  /** Move the drawing at (`para`, `at`) by (`dx`, `dy`) points and / or resize it (§20.4.2.3, §20.4.2.7). */
  /** Selection pane: select a drawing object; an open text box, header or note closes. */
  | { cmd: 'selectDrawing'; selection: import('./picture').DocObject['selection'] }
  /** Selection pane: name, hide or show the drawing object at (`para`, `at`). */
  | { cmd: 'setDrawingLabel'; para: number; at: number; name?: string; hidden?: boolean }
  /** Arrange › Group: floating shapes, text boxes and groups at [paragraph, offset]. */
  | { cmd: 'groupDrawings'; at: [number, number][] }
  /** Arrange › Ungroup: the group at the selection comes apart. */
  | { cmd: 'ungroupDrawing' }
  | {
      cmd: 'setDrawingFrame';
      para: number;
      at: number;
      dx?: number;
      dy?: number;
      width?: number;
      height?: number;
    }
  | { cmd: 'newFromTemplate'; id: string; name: string }
  | { cmd: 'checkAdminFormat' }
  /** Correct the fixable Nghị định 30/2020 deviations (issue ids; all when omitted), one undoable edit. */
  | { cmd: 'fixAdminFormat'; ids?: string[] }
  | { cmd: 'review' | 'acceptAllRevisions' | 'rejectAllRevisions' }
  /** Compare with an original (.docx / .odt / .doc): the differences become tracked changes. */
  | {
      cmd: 'compareWith';
      name: string;
      base64: string;
      author?: string;
      /** Differences left alone. */
      ignore?: CompareIgnored[];
      /** Marks changed characters instead of whole words. */
      characters?: boolean;
      /** The other document is the later version, the open one the original. */
      revised?: boolean;
    }
  /** A page of the text before (or, `revised`, after) all tracked changes. */
  | { cmd: 'sourceDocument'; revised: boolean; page: number }
  /** Combine with another reviewer's copy: both reviewers' changes as tracked changes. */
  | {
      cmd: 'combineWith';
      name: string;
      base64: string;
      /** Author of the unmarked changes in the open document, and of those in the other copy. */
      author?: string;
      otherAuthor?: string;
    }
  | { cmd: 'setTrackChanges'; on: boolean }
  /** TCVN3 / VNI text → Unicode (legacy Vietnamese fonts); one undo step. */
  | { cmd: 'convertLegacyText' }
  | { cmd: 'setAuthor'; name: string }
  /**
   * Document-open set-up in one call (CORE-MISC-003): `setAuthor`, `setIdentity`,
   * `autoCorrect` (`autoCorrect` options or `resetAutoCorrect`), `state` and, with `fonts`,
   * `fontList`; the answer is the state with `security`, `autocorrect` and `fonts`.
   */
  | {
      cmd: 'openSetup';
      author?: string;
      names?: string[];
      autoCorrect?: AutoCorrectOptions;
      resetAutoCorrect?: boolean;
      fonts?: boolean;
    }
  | { cmd: 'setRevisionView'; view: RevisionView }
  /** Review display mode / markup options; absent fields are kept. */
  | ({ cmd: 'setMarkup' } & Partial<MarkupOptions>)
  | { cmd: 'acceptRevision' | 'rejectRevision'; id?: number }
  /** Move the selected paragraphs up/down (a tracked move while tracking, §17.13.5.22/25). */
  | { cmd: 'moveParagraphs'; up: boolean }
  | { cmd: 'nextRevision'; forward: boolean }
  | {
      cmd: 'addComment';
      text: string;
      mentions?: import('./people').Mention[];
      task?: import('./people').CommentTask;
    }
  | {
      cmd: 'replyComment';
      id: number;
      text: string;
      mentions?: import('./people').Mention[];
      task?: import('./people').CommentTask;
    }
  | {
      cmd: 'editComment';
      id: number;
      text: string;
      mentions?: import('./people').Mention[];
    }
  | { cmd: 'resolveComment'; id: number; done: boolean }
  | { cmd: 'deleteComment' | 'selectComment'; id: number }
  | { cmd: 'deleteComments'; ids: number[] }
  | { cmd: 'mergeUpdateLabels' }
  | { cmd: 'nextComment'; forward: boolean }
  | { cmd: 'crossReferenceTargets' }
  /**
   * References › Table of Contents (TOC, §17.16.5.68): the usual one without choices. `control`:
   * a table of the gallery, in its content control; `replace`: in place of the one there is;
   * `manual`: entries typed by hand instead of a field, the text of each level.
   */
  | {
      cmd: 'insertToc';
      spec?: Partial<TocSpec> & { format?: string };
      title?: string;
      control?: boolean;
      replace?: boolean;
      manual?: string[];
    }
  /** The document's table of contents for the dialogs (`toc`). */
  | { cmd: 'tocState' }
  /** Update the table of contents: only its page numbers (`pages`) or all of it. */
  | { cmd: 'updateToc'; pages?: boolean }
  /** Mark an entry of the table of contents after the selection (TC, §17.16.5.66). */
  /** `table`: the letter of the table it goes to (default C: the table of contents). */
  | { cmd: 'markTocEntry'; text: string; level: number; table?: string }
  /** References › Table of Contents › Remove Table of Contents. */
  | { cmd: 'removeToc' }
  /**
   * Update the fields; `answers`: typed answers of the ASK / FILLIN questions by prompt key;
   * `selection`: only the fields in the selection (F9; the field at the caret); `print`: only
   * what a print / PDF export updates (SEQ, REF, PAGEREF…, not tables of contents).
   */
  | { cmd: 'updateFields'; answers?: Record<string, string>; selection?: boolean; print?: boolean }
  /** The ASK / FILLIN questions an update asks (`fieldPrompts`; `selection` as `updateFields`). */
  | { cmd: 'fieldPrompts'; selection?: boolean }
  /** Shift+F9: the fields in the selection show their codes, or their results again. */
  | { cmd: 'toggleFieldCodes' }
  /** Ctrl+F9 with nothing selected: empty field braces, selected, showing their code. */
  | { cmd: 'insertEmptyField' }
  /** The code of the field the selection covers or the caret touches. */
  | { cmd: 'setFieldCode'; instr: string }
  /** Ctrl+F9 over a selection: the selected text becomes a field's code (`count` 0: none). */
  | { cmd: 'insertFieldFromSelection' }
  /** Select the next (F11) or previous (Shift+F11) field, wrapping around. */
  | { cmd: 'nextField'; forward: boolean }
  /** Lock / unlock the fields in the selection (§17.16.18 fldLock). */
  | { cmd: 'lockFields'; lock: boolean }
  /** Fields in the selection become their results as plain text. */
  | { cmd: 'unlinkFields' }
  /** Field codes instead of results (Alt+F9). */
  | { cmd: 'showFieldCodes'; on: boolean }
  /** Dashed gridlines of borderless table cells in the view. */
  | { cmd: 'showTableGridlines'; on: boolean }
  /** Shade the merge fields in the view. */
  | { cmd: 'highlightMergeFields'; on: boolean }
  /** Query: the table line near a point (`rects`: a box without width or height). */
  | { cmd: 'tableLineAt'; page: number; x: number; y: number; reach: number }
  /** Query: the table at or near a point of a page, without a point the caret's. */
  | { cmd: 'tableFrame'; page: number; x?: number; y?: number }
  /** Query: laid-out height of the caret's table row (`count`, twips). */
  | { cmd: 'tableRowHeight' }
  /** Alignment tab (§17.3.3.23 ptab) at the caret. */
  | {
      cmd: 'insertAlignTab';
      align: 'Left' | 'Center' | 'Right';
      /** Relative to the indents instead of the margins. */
      indent?: boolean;
      leader?: 'None' | 'Dot' | 'Hyphen' | 'Underscore';
    }
  /** Create Link: the text of the first box continues in the empty second one. */
  | { cmd: 'linkTextBoxes'; para: number; at: number; toPara: number; toAt: number }
  | { cmd: 'breakTextLink'; para: number; at: number }
  /** Insert an inline content control (§17.5.2 sdt) at the caret. */
  | { cmd: 'insertControl'; kind: ControlKind; placeholder?: string; items?: string[] }
  /** Fill the control around the caret: toggle a checkbox, pick an item, set a date (ISO) or text. */
  | { cmd: 'setControlValue'; value?: string }
  /** Add an item after the repeating-section item around the caret (its "+"). */
  | { cmd: 'addRepeatingItem' }
  /** Delete the repeating-section item around the caret (not the last one). */
  | { cmd: 'deleteRepeatingItem' }
  /** Title, tag and locks of the control around the caret (§17.5.2.1, §17.5.2.42, §17.5.2.23). */
  | { cmd: 'setControlProps'; props: ControlProps }
  /** Select the content of the inline control around the caret. */
  | { cmd: 'selectControlContent' }
  /** Insert a legacy form field (§17.16.17 ffData) at the caret. */
  | { cmd: 'insertFormField'; kind: FormFieldKind }
  /** Change the properties of the form field at the caret (its kind stays). */
  | { cmd: 'setFormField'; field: FormFieldData }
  /** Fill in the form field at the caret: text, a check box (`''` toggles, `'1'` / `'0'`), an entry. */
  | { cmd: 'setFormFieldValue'; value?: string }
  /** Shade the results of form fields (§17.15.1 doNotShadeFormData off) or not. */
  | { cmd: 'setFormShading'; on: boolean }
  /** Select the next (`back`: previous) form field that can be filled in. */
  | { cmd: 'nextFormField'; back?: boolean }
  /**
   * INCLUDETEXT / INCLUDEPICTURE with the content of a file the user picked (`data`: base64);
   * replaces the included content at the caret. Files are never opened by name.
   */
  | {
      cmd: 'includeFile';
      kind: 'text' | 'picture';
      name: string;
      data: string;
      bookmark?: string;
    }
  /** Restrict editing (§17.15.1.29 documentProtection); `edit` defaults to `forms`. */
  | {
      cmd: 'protectDocument';
      edit?: string;
      password?: string | null;
      /** Sections left editable while filling in forms (§17.6.6 formProt). */
      unprotectedSections?: number[];
    }
  /** Stop the editing restriction (the password must match). */
  | { cmd: 'unprotectDocument'; password?: string | null }
  | { cmd: 'insertCaption'; label: string; text: string }
  /** The Caption dialog: `text` follows the number as typed; `format` for all of the label. */
  | {
      cmd: 'insertCaptionWith';
      label: string;
      text?: string;
      above?: boolean;
      excludeLabel?: boolean;
      format?: CaptionFormat;
    }
  /** The kinds of captions in the document (`captions`). */
  | { cmd: 'captionState' }
  /** Numbering and placement of the notes at the caret (`noteSetup`). */
  | { cmd: 'noteSetup' }
  /** Shift+F5: the caret goes to the place of the edit before. */
  | { cmd: 'goToLastEdit' }
  /** Where Go To can move (`places`). */
  | { cmd: 'goToPlaces'; kind: 'line' | 'table' | 'field' | 'equation' }
  /** Insert a table of figures (`TOC \c`), an index (`INDEX`) or a table of authorities (`TOA`). */
  | {
      cmd: 'insertReferenceTable';
      instr: string;
      leader?: 'dot' | 'hyphen' | 'underscore' | 'none';
      /** More than one: the table gets a continuous section with that many columns. */
      columns?: number;
      /** Look put on its styles (`bo_edit::toc::FORMATS`); absent: they stay as they are. */
      format?: string;
    }
  /** Mark index entries by a list: a document with a table of texts and their entries. */
  | { cmd: 'autoMarkIndex'; name: string; base64: string }
  /** Mark the selection as an index entry (XE); `all`: every paragraph's first occurrence too. */
  | { cmd: 'markIndexEntry'; mark: IndexMark; all?: boolean }
  /** Mark the selection as a citation (TA); `all`: later mentions too. */
  | { cmd: 'markCitation'; mark: CitationMark; all?: boolean }
  /** Convert footnotes ↔ endnotes (all, or those referenced in the selection). */
  | { cmd: 'convertNotes'; mode: 'toEndnotes' | 'toFootnotes' | 'swap'; selection?: boolean }
  | {
      cmd: 'insertCrossReference';
      target: string;
      part: RefPart;
      link: boolean;
      /** Add "above" or "below" to a number. */
      position: boolean;
    }
  | { cmd: 'mergeData'; name: string; base64: string }
  | { cmd: 'mergeInsertField'; name: string }
  | { cmd: 'mergePreview'; record: number | null }
  | { cmd: 'mergeToDocument' }
  /** Extended mail merge (recipients, rules, prompts, outputs, envelopes, labels). */
  | import('./mailMerge').MailMergeCommand
  | { cmd: 'setSavePassword'; password?: string }
  /** Package variant of the next saves (`docx`, `docm`, `dotx`, `dotm`); error `saveFormat`. */
  | { cmd: 'saveFormat'; ext: string }
  /**
   * The open document in another format → `file` (base64): one HTML file, a single-file
   * web page (MHTML) or Flat OPC (CORE-FMT-003), or an EPUB 3 publication with one
   * chapter per top-level heading (CORE-FMT-004). Nothing changes in the document.
   */
  | { cmd: 'exportFile'; format: 'html' | 'mht' | 'xml' | 'epub' | 'odt' }
  /** Theme of a `.thmx` (or another document / workbook / deck), base64; error `noTheme`. */
  | { cmd: 'applyThemeFile'; file: string }
  /** The document's theme as a `.thmx` → `design.themeFile` (base64); error `noTheme`. */
  | { cmd: 'saveThemeFile' }
  /** Design tab state (page colour, borders, watermark, themes, style sets). */
  | { cmd: 'design' }
  /** Page colour (§17.2.1 background), `RRGGBB`; absent removes it. */
  | { cmd: 'setPageColor'; color?: string | null }
  | { cmd: 'setPageFill'; color?: string | null; fill?: PageFill | null; picture?: string | null }
  /** Page borders (§17.6.10 pgBorders); absent removes them. */
  | { cmd: 'setPageBorders'; borders?: PageBordersSpec | null; scope?: 'section' | 'document' }
  /** Text or picture watermark of every page; absent removes it. */
  | { cmd: 'setWatermark'; watermark?: WatermarkSpec | null }
  | { cmd: 'applyTheme' | 'applyStyleSet' | 'applyDocumentStyleSet'; id: string }
  /** Round 22: style shortcut key saved in the document ([MS-DOCX] keymap code; `null` removes it). */
  | { cmd: 'setStyleKey'; key: number; style: string | null }
  /** Design › Effects: BlueOffice's theme effect sets (`flat`, `soft`, `lifted`, `glow`, `inset`, `gloss`, `outline`, `deep`). */
  | { cmd: 'applyThemeEffects'; id: string }
  /** Design › Customize Colors / Fonts: twelve clrScheme colours (RRGGBB) and / or major / minor Latin fonts, named. */
  | { cmd: 'applyThemeParts'; colors?: string[]; major?: string; minor?: string; name?: string }
  /** An own document style set: the looks of Title, Heading 1 and Heading 2. */
  | { cmd: 'applyHeadLooks'; heads: HeadLook[] }
  /** Spacing of the default paragraph style (twips, lines in 240ths); none: the defaults. */
  | { cmd: 'setDefaultSpacing'; before?: number; after?: number; line?: number }
  /** File › Info document properties (CORE-UI-002) → `docProperties`. */
  | import('./docProperties').DocPropertiesCommand
  /** Check document (CORE-INSPECT-001): `inspect`, `inspectRemove`, `inspectKeep` → `inspection`. */
  | InspectCommand
  | { cmd: 'inspectFix'; fix: InspectFix }
  /** Drawing objects of the document → `objects` (Selection pane). */
  | { cmd: 'docObjects' }
  /** Draw tab: ink of the document → `ink`. */
  | import('./docInk').DocInkCommand
  /** View layouts, formatting marks, outline, navigation-pane results. */
  | ViewCommand
  /** Layout tab state (columns, line numbers, hyphenation, text direction, drop cap). */
  | { cmd: 'pageLayout' }
  /** Text columns (§17.6.4 cols); `forward` starts a continuous section at the caret. */
  | { cmd: 'setColumns'; columns: ColumnsSpec; scope?: 'section' | 'document' | 'forward' }
  /** Line numbering (§17.6.8 lnNumType); null turns it off. */
  | {
      cmd: 'setLineNumbering';
      numbering: LineNumbering | null;
      scope?: 'section' | 'document';
    }
  /** Format and first number of the pages of the caret's section (§17.6.12); null: go on. */
  | { cmd: 'setPageNumbers'; format: PageNumberFormat; start: number | null }
  /** Take the page numbers out of the headers and footers of the caret's section. */
  | { cmd: 'removePageNumbers' }
  /** Text direction of sections (§17.6.20); null = horizontal. */
  | {
      cmd: 'setSectionTextDirection';
      dir: 'tbRl' | 'btLr' | null;
      scope?: 'section' | 'document';
    }
  /** Hyphenation settings (§17.15.1.10 autoHyphenation, …). */
  | { cmd: 'setHyphenation'; hyphenation: HyphenationSettings }
  /** Query: the next word that would be broken at the end of its line (`hyphenCandidate`). */
  | { cmd: 'hyphenCandidate'; from: Pos }
  /** Default tab stop interval in twips (§17.15.1.25 defaultTabStop; Tabs dialog). */
  | { cmd: 'setDefaultTabStop'; twips: number }
  /** Drop cap of the caret's paragraph (§17.3.1.11 framePr); null removes it. */
  | { cmd: 'setDropCap'; dropCap: DropCapSpec | null }
  /** Signature lines (CORE-SIGLINE-001). */
  | SignatureLineCommand;

/** One column of unequal columns (twips). */
export interface ColumnWidth {
  width: number;
  /** Space after the column. */
  space: number;
}

/** Text columns (mirrors `bo_edit::page_layout::ColumnsSpec`). */
export interface ColumnsSpec {
  count: number;
  /** Gap between equal columns (twips). */
  space: number;
  separator: boolean;
  /** One per column for unequal columns; empty = equal. */
  widths: ColumnWidth[];
}

/** §17.6.8 lnNumType (mirrors `bo_model::LineNumbering`). */
export interface LineNumbering {
  countBy: number;
  /** Stored less one: 0 starts at 1. */
  start: number;
  /** Twips; null = automatic. */
  distance: number | null;
  restart: 'newPage' | 'newSection' | 'continuous';
}

/** A word at the end of a line and where it may be broken (byte offsets in it). */
export interface HyphenCandidate {
  start: Pos;
  word: string;
  points: number[];
  /** Where automatic hyphenation would break it. */
  point: number;
}

/** Hyphenation settings (mirrors `bo_model::Hyphenation`). */
export interface HyphenationSettings {
  auto: boolean;
  /** Twips; null = 0.25 inch. */
  zone: number | null;
  /** Null or 0 = no limit. */
  consecutiveLimit: number | null;
  noCaps: boolean;
}

/** A drop cap (mirrors `bo_edit::page_layout::DropCapSpec`). */
export interface DropCapSpec {
  position: 'drop' | 'margin';
  font?: string | null;
  lines: number;
  /** Distance from the text (twips). */
  distance: number;
}

/** Format of page numbers (§17.6.12 pgNumType). */
export type PageNumberFormat =
  'decimal' | 'numberInDash' | 'lowerLetter' | 'upperLetter' | 'lowerRoman' | 'upperRoman';

/** Layout tab state (mirrors `bo_edit::page_layout::PageLayoutState`). */
export interface PageLayoutState {
  columns: ColumnsSpec;
  /** Text width of the caret's section (twips). */
  textWidth: number;
  lineNumbers?: LineNumbering;
  textDirection?: 'tbRl' | 'btLr';
  hyphenation: HyphenationSettings;
  dropCap?: DropCapSpec;
  pageNumberFormat?: PageNumberFormat;
  /** Absent: the numbers go on from the section before. */
  pageNumberStart?: number;
  suppressLineNumbers: boolean;
  suppressAutoHyphens: boolean;
  /** Page Setup values that `SectionState` does not hold (absent: an older engine). */
  setup?: Required<
    Pick<
      PageSetupSpec,
      | 'gutter'
      | 'vAlign'
      | 'start'
      | 'titlePage'
      | 'evenAndOdd'
      | 'mirrorMargins'
      | 'gutterTop'
      | 'twoOnOne'
      | 'bookFold'
    >
  > & {
    /** Absent: the endnotes are not printed at the end of sections. */
    noEndnote?: boolean;
  };
}

/** Pages showing the page borders (§17.18.63 ST_PageBorderDisplay). */
export type PageBorderDisplay = 'allPages' | 'firstPage' | 'notFirstPage';

/** Page borders (mirrors `bo_edit::design::PageBordersSpec`). */
export interface PageBordersSpec {
  /** §17.18.2 ST_Border: a line style (`single`, `double`…) or an art style. */
  style: string;
  /** Eighths of a point for lines, points (1–31) for art borders. */
  size: number;
  /** `RRGGBB`; null = automatic. */
  color?: string | null;
  /** Distance in points (0–31). */
  space?: number;
  /** The distance of each edge (top, left, bottom, right) when they differ. */
  spaces?: [number, number, number, number];
  /** Top, left, bottom, right. */
  sides?: [boolean, boolean, boolean, boolean];
  offsetFromPage?: boolean;
  display?: PageBorderDisplay;
  behind?: boolean;
  shadow?: boolean;
  /** Borders measured from the text go around the header (§17.15.1.18); absent = keep. */
  surroundHeader?: boolean;
  /** … around the footer (§17.15.1.19). */
  surroundFooter?: boolean;
}

/** A watermark request (mirrors `bo_engine::design::WatermarkSpec`). */
export interface WatermarkSpec {
  text?: string;
  font?: string;
  /** Points; absent = automatic. */
  size?: number | null;
  color?: string | null;
  semitransparent?: boolean;
  diagonal?: boolean;
  bold?: boolean;
  italic?: boolean;
  /** Picture bytes in base64. */
  picture?: string;
  /** Percent; absent = automatic. */
  scale?: number | null;
  washout?: boolean;
}

/** Leader before the right-aligned page numbers of a table (§17.18.85 ST_TabTlc). */
export type TocLeader = 'none' | 'dot' | 'hyphen' | 'underscore';

/** The choices of the Table of Contents dialog (mirrors `bo_edit::toc::TocSpec`). */
export interface TocSpec {
  /** Heading levels shown, 1 to this one. */
  levels: number;
  /** Built from the headings (`\o`), from other styles (`\t`), outline levels (`\u`), TC fields. */
  headings: boolean;
  styles: { style: string; level: number }[];
  outline: boolean;
  entries: boolean;
  pageNumbers: boolean;
  rightAlign: boolean;
  leader: TocLeader;
  links: boolean;
}

/** The document's table of contents (mirrors `bo_edit::toc::TocState`). */
export interface TocState {
  exists: boolean;
  atCaret: boolean;
  /** The choices of the one at the caret, else of the first, else the usual ones. */
  spec: TocSpec;
  /** Paragraph styles by name; `level`: that of a heading. */
  styles: { name: string; level?: number }[];
}

/** Design tab state (mirrors `bo_engine::design::DesignState`). */
/** Look of a title or heading style: half-points and twips. */
export interface HeadLook {
  size: number;
  bold: boolean;
  caps: boolean;
  spacing: number;
}

export interface DesignState {
  /** Title, Heading 1 and Heading 2 as they look now. */
  headLooks?: HeadLook[];
  pageColor: string | null;
  /** Theme colour of `pageColor`, as `FormatState.colorTheme`. */
  pageColorTheme?: string;
  /** Fill effect of the page over `pageColor`. */
  pageFill?: PageFill | null;
  /**
   * Colours of the document's theme by `ST_ThemeColor` value (§17.18.97): background 1, text 1,
   * background 2, text 2, accents 1 to 6. A colour in a command is `RRGGBB` or, for a theme
   * colour, `RRGGBB@accent1` with `+TT` (tint) or `-SS` (shade).
   */
  themeColors?: [name: string, hex: string][];
  /** Families of the theme fonts `+Headings` and `+Body`. */
  headingFont?: string;
  bodyFont?: string;
  borders:
    | (Required<Omit<PageBordersSpec, 'spaces'>> &
        Pick<PageBordersSpec, 'spaces'> & { art: boolean })
    | null;
  watermark: {
    text?: string;
    font?: string;
    color?: string;
    picture: boolean;
    washout: boolean;
    semitransparent: boolean;
    diagonal: boolean;
  } | null;
  theme: string | null;
  styleSet: string | null;
  themes: { id: string; colors: string[]; major: string; minor: string }[];
  styleSets: string[];
  /** Art border styles drawn with BlueOffice motifs. */
  artStyles: string[];
  /** `saveThemeFile`: the theme as a `.thmx` file, base64. */
  themeFile?: string;
}

/** A command plus the host clock (Unix ms) used to date new revisions and comments. */
export type TimedCommand = EditCommand & { now?: number };

export interface ClipPayload {
  text: string;
  html: string;
  internal: string;
  /** Picture of the copied content as laid out (PNG, base64; paste as picture). */
  png?: string;
  /** Rich Text Format, base64 (`clipForms`). */
  rtf?: string;
  /** The drawing office programs share, base64 (`clipForms`): of a copy that is only pictures,
   * charts and diagrams. */
  drawing?: string;
  /** The copy is one embedded object, and the RTF has it as such (`clipForms`). */
  object?: boolean;
}

/**
 * SmartArt in BlueDoc (CORE-SMART-005, `bo_engine::doc_smartart`): insert from the BlueOffice
 * layout library at the selection, read / change the selected one (text pane, layout, look).
 */
export type DocSmartArtCommand =
  | {
      cmd: 'insertSmartArt';
      layout: SlideSmartArtLayout;
      items: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      /** Points (default: the text width, 9:16). */
      width?: number;
      height?: number;
      /** Float with square wrapping instead of inline. */
      floating?: boolean;
    }
  | {
      cmd: 'setSmartArt';
      layout?: SlideSmartArtLayout;
      items?: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      /** Lay out right to left (absent: unchanged). */
      rtl?: boolean;
    }
  | { cmd: 'smartArtInfo' }
  /**
   * The shape of the diagram at the selection under a point of a page (points), or node
   * `node`'s text box: answers `{ smartArtNode }` (a query).
   */
  | { cmd: 'smartArtNodeAt'; page?: number; x?: number; y?: number; node?: number }
  /** Replace the diagram at the selection by a group of ordinary shapes (one undo step). */
  | { cmd: 'smartArtToShapes' }
  /** Thumbnails of every layout of the library: answers `{ previews }`. */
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

/** The SmartArt at the selection of a document (mirrors `bo_engine::doc_smartart::DocSmartArt`). */
export interface DocSmartArtInfo {
  layout: SlideSmartArtLayout;
  items: SlideSmartArtItem[];
  colors: SlideSmartArtColors;
  style: SlideSmartArtStyle;
  /** Laid out right to left. */
  rtl?: boolean;
  /** Frame size in points. */
  width: number;
  height: number;
  floating: boolean;
  /** Where the frame is drawn (page, points from its top-left); null while not laid out. */
  frame?: SelRect | null;
}

/** A shape of a diagram picked in its frame: its node, text and box (shares 0..1 of the frame). */
export interface SmartArtFrameNode {
  node: number;
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** How text wraps around a document chart (mirrors `bo_engine::doc_chart::WRAPS`). */
export type DocChartWrap = 'inline' | 'square' | 'tight' | 'topAndBottom' | 'behind' | 'inFront';

/**
 * Charts in BlueDoc (CORE-CHART-007 / CORE-CHART-004, `bo_engine::doc_chart`): insert a chart of
 * any BlueSlide type at the selection, read / change the selected one (data, type, title, legend,
 * chart design, size, wrapping).
 */
export type DocChartCommand =
  | {
      cmd: 'insertChart';
      kind: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      title?: string;
      data?: SlideChartData;
      legend?: SlideLegend;
      /** Chart template to format the new chart with (CORE-CHART-007). */
      template?: import('./chartDesign').ChartTemplate;
      texts?: import('./chartDesign').ChartLayoutTexts;
      /** Points (default 15 × 9 cm). */
      width?: number;
      height?: number;
      /** Default `inline`. */
      wrap?: DocChartWrap;
    }
  | ({
      cmd: 'setChart';
      kind?: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      /** Empty = no title. */
      title?: string;
      /** `none` = no legend. */
      legend?: SlideLegend;
      data?: SlideChartData;
      wrap?: DocChartWrap;
      width?: number;
      height?: number;
    } & import('./chartDesign').ChartDesignSpec)
  | { cmd: 'chartInfo' }
  /** Picture of the chart `insertChart` would insert (answer in `chartPreview`). */
  | {
      cmd: 'chartPreview';
      kind: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      title?: string;
      data?: SlideChartData;
      template?: import('./chartDesign').ChartTemplate;
      texts?: import('./chartDesign').ChartLayoutTexts;
      width: number;
      height: number;
    }
  /** Chart Design gallery of the selected chart (answer in `chartGallery`). */
  | { cmd: 'chartGallery'; width?: number; height?: number };

/** The chart at the selection of a document (mirrors `bo_engine::doc_chart::DocChart`). */
export interface DocChartInfo {
  kind: SlideChartKind | 'other';
  /** Types and axes of the series of a combination. */
  combo?: SlideComboSeries[] | null;
  title: string | null;
  legend: Exclude<SlideLegend, 'none'> | null;
  data: SlideChartData;
  embedded: boolean;
  /** Its workbook cannot be changed (encrypted, another format): the data is read only. */
  locked?: boolean;
  /** Frame size in points. */
  width: number;
  height: number;
  wrap: DocChartWrap;
  /** Chart part name. */
  part: string;
  /** The chart's elements and their options (`null` for chartex charts; CORE-CHART-005). */
  elements?: import('./chartElements').ChartElementsInfo | null;
}

/** Result of an editing command. */
/** A drawing object (shape, text box) under the last click or just changed (points). */
export interface DrawingInfo {
  /** Body paragraph id and index-text offset of the object (command address). */
  para: number;
  at: number;
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
  textBox: boolean;
  /** Its text continues in another box (Create Link). */
  linked?: boolean;
  /** Floating: it can be moved; inline objects only resize. */
  anchored: boolean;
  /** Turn in degrees clockwise: the frame is the box before the turn. Absent for a group. */
  rotation?: number;
  /** Lock aspect ratio (pictures, unless unlocked): the corners keep the proportions. */
  picture?: boolean;
}

/** A ready-made equation (`equationTemplates`). */
export interface EquationTemplate {
  id: string;
  /** UnicodeMath. */
  linear: string;
  picture?: EquationPicture;
}

/** An equation built up, for menus: points around a baseline at y = 0. */
export interface EquationPicture {
  w: number;
  asc: number;
  desc: number;
  /** x, y, scale and the outline in font units. */
  glyphs: [number, number, number, string][];
  /** x1, y1, x2, y2, width. */
  rules: [number, number, number, number, number][];
  /** Empty arguments: left, top, width, height. */
  empty?: [number, number, number, number][];
}

type LimitsAt = 'subSup' | 'undOvr';

/** Document-wide equation settings (ECMA-376 Part 1, §22.1.2.62 mathPr); lengths in twips. */
export interface MathSettings {
  font: string;
  breakBin: 'before' | 'after' | 'repeat';
  breakBinSub: '--' | '+-' | '-+';
  /** Fractions in fractions of display equations are smaller. */
  smallFrac: boolean;
  /** Margins and justification below apply. */
  displayDefaults: boolean;
  leftMargin: number;
  rightMargin: number;
  justify: EquationJustify;
  wrapIndent: number;
  wrapRight: boolean;
  intLimits: LimitsAt;
  naryLimits: LimitsAt;
}

export interface MathOptions {
  settings: MathSettings;
  /** Typed equations are built up at a space. */
  autoBuild: boolean;
  /** Math fonts to choose from. */
  fonts: string[];
}

/** A titled part of a gallery of the Equation tab (`mathStructures`). */
export interface MathSection {
  id: string;
  items: MathStructureItem[];
}

export interface MathStructureItem {
  id: string;
  /** Key of its name; `what` the operator, function or brackets it is about. */
  name: string;
  what: string;
  picture?: EquationPicture;
}

export interface EditResult {
  /** Drawing object under the last click or just changed. */
  drawing?: DrawingInfo;
  /** The SmartArt at the selection after a SmartArt command (`null`: none). */
  smartArt?: DocSmartArtInfo | null;
  /** Answer of `smartArtPreviews`: thumbnails of the layout library. */
  previews?: SmartArtPreview[];
  /** Answer of `drawingLayout`: the object at the selection (`null`: none). */
  drawingLayout?: import('./picture').DrawingLayout | null;
  /** Answer of `drawingPoints` (`null`: none, `error` says why). */
  drawingPoints?: import('./picture').DrawingPoints | null;
  /** Answer of `drawingPreview` (`null`: nothing to show). */
  drawingPreview?: import('./picture').DrawingPreview | null;
  /** Answer of `shapeSettings`. */
  shapeSettings?: import('./picture').ShapeSettings | null;
  /** Answer of `hyphenCandidate` (null: no more words). */
  hyphenCandidate?: HyphenCandidate | null;
  /** Answer of `objectPicture`: base64 and the file extension. */
  objectPicture?: { data: string; ext: string } | null;
  /** Answer of `textWarpPreviews`: drawings of the Transform gallery (120 × 72 units). */
  textWarps?: { name: string; d: string }[];
  /** Answer of `sourceDocument`: a page as a PNG (base64), its size in points. */
  sourceDocument?: { pages: number; width: number; height: number; picture: string } | null;
  /** Answer of `patternFills`. */
  patternFills?: import('./picture').PatternFills;
  /** Answer of `smartArtNodeAt`: the shape and its box on its page (points). */
  smartArtNode?: (SelRect & { node: number; text: string }) | null;
  /** The chart at the selection after a chart command (`null`: none). */
  chart?: DocChartInfo | null;
  /** Chart Design gallery (`chartGallery`). */
  chartGallery?: import('./chartDesign').ChartGallery;
  /** SVG picture (`chartPreview`). */
  chartPreview?: string;
  info: DocInfo;
  selection: Selection;
  /** Every selected range in document order, when there are several. */
  textRanges?: Selection[];
  caret: CaretRect | null;
  /** The line `tableLineAt` found, as a pen (absent: a gridline). */
  borderPen?: BorderPen;
  /** Answer of `tableFrame`. */
  tableFrame?: TableFrame;
  rects: SelRect[];
  /** Pages whose display list changed. */
  dirty: number[];
  format: FormatState;
  modified: boolean;
  matches?: FindMatch[];
  /** Highlight rectangles of every match (`find` with `highlight`). */
  highlights?: SelRect[];
  count?: number;
  clip?: ClipPayload;
  /** `paste` brought content copied in another document. */
  pastedOther?: boolean;
  /** Objects `paste` left out, because what they show did not come along. */
  leftOut?: number;
  error?: string;
  /** `exportFile`: the file, base64. */
  file?: string;
  /** Present after document changes and review commands. */
  review?: ReviewState;
  /** Cross-reference targets (`crossReferenceTargets`). */
  targets?: RefTarget[];
  /** Mail-merge state (after merge commands and `state`). */
  merge?: MergeState;
  /** What the document is in a mail merge; absent for a normal document. */
  mergeKind?: import('./mailMerge').MergeKind;
  /** Extended mail-merge results (records, prompts, files, e-mails, presets). */
  mergeOut?: import('./mailMerge').MergeOut;
  /** While collaborating: the change to share and the selection as UTF-16 offsets. */
  collab?: { change: CollabChange; selection: [number, number] };
  /** Open header/footer editor (the selection is in it). */
  story?: StoryState;
  /** Footnotes and endnotes (`notes` and note commands). */
  notes?: NoteInfo[];
  /** Font picker entries (`fontList`). */
  fonts?: FontChoice[];
  /** Style gallery (`styleList`). */
  styles?: DocStyleEntry[];
  /** The Format Painter holds picked formatting. */
  painter?: boolean;
  /** Check document report (`inspect` and the inspector commands). */
  inspection?: InspectReport;
  /** Document properties (`docProperties`, `setDocProperties`). */
  docProperties?: import('./docProperties').DocProperties;
  /** Misspelt words to underline (`spelling`, `spellIgnore`, `spellAddWord`, `setSpelling`). */
  spelling?: SpellMark[];
  /** The word being typed has no mark yet: ask again once the caret left it. */
  spellingHeld?: boolean;
  /** The misspelt word at a point (`spellAt`). */
  spell?: SpellInfo;
  /** The point is in the header or footer area of its page (`spellAt`, body open). */
  zone?: 'header' | 'footer';
  /** Whole-document spelling and grammar check (`proofCheck`). */
  proof?: ProofReport;
  /** Proofing options (`proofOptions`). */
  proofOptions?: ProofOptions;
  /** The equation the selection covers or the caret follows. */
  equation?: EquationInfo;
  /** The caret inside an equation being edited in place (`caret` / `rects` show it). */
  math?: MathState;
  /** Answer of `encloseInfo`: the text to enclose, or the enclosed character at the selection. */
  enclosed?: { text: string; shape: EncloseShape | null; enlarge: boolean };
  /** The phonetic guide the selection covers or the caret follows. */
  ruby?: RubySpec;
  /** The content control around the caret. */
  control?: ControlInfo;
  /** ASK / FILLIN questions of `fieldPrompts`. */
  fieldPrompts?: import('./mailMerge').MergePrompt[];
  /** Kinds of captions in the document (`captionState`). */
  captions?: CaptionSeq[];
  /** Footnote and endnote options at the caret (`noteSetup`). */
  noteSetup?: { footnotes: NoteOptions; endnotes: NoteOptions };
  /** Places Go To can move to (`goToPlaces`). */
  places?: Pos[];
  /** The table of contents (`tocState`). */
  toc?: TocState;
  /** The field the selection covers or the caret touches. */
  field?: FieldAtCaret;
  /** The legacy form field at the caret. */
  formField?: FormFieldInfo;
  /** Form field results are not shaded; absent: they are. */
  formShadingOff?: boolean;
  /** Answer of `buildingBlocks` with `tip`: the entry suggested at the caret. */
  autoTextTip?: import('./buildingBlocks').BlockInfo | null;
  /** The document's editing restriction, when it has one. */
  protection?: ProtectionInfo;
  /** The gallery of `mathStructures`. */
  structures?: MathSection[];
  /** The equation settings of the document (`mathOptions`). */
  mathOptions?: MathOptions;
  /** Equation templates (`equationTemplates`). */
  templates?: EquationTemplate[];
  /** Current AutoCorrect options (`autoCorrect`). */
  autocorrect?: AutoCorrectOptions;
  /** The AutoCorrect rule applied after the typed character (undo reverts only it). */
  corrected?: AutoCorrectRule;
  /** Design tab state (design commands). */
  design?: DesignState;
  /** Protection state (security commands; after edits while regions are shown). */
  security?: import('./security').SecurityInfo;
  /** Drawing objects of the document (`docObjects`). */
  objects?: import('./picture').DocObject[];
  /** Ink of the document (Draw tab commands). */
  ink?: import('./docInk').DocInkInfo;
  /** The picture at the selection (picture tools commands, CORE-PIC-001). */
  picture?: import('./picture').PictureInfo;
  /** Custom XML parts (`customXml*` commands, §15.2.4). */
  customXml?: import('./customXml').CustomXmlPartInfo[];
  /** Sources, reference style and the citation at the caret (`cite*` commands). */
  cite?: import('./cite').CiteInfo;
  /** The embedded / linked object at the selection (`ole*` commands, CORE-EMBED-001). */
  ole?: import('./ole').OleInfo;
  /** Linked files (`oleLinks`). */
  links?: import('./ole').OleLink[];
  /** Document outline (`outline` and outline commands). */
  outline?: OutlineItem[];
  /** Bookmarks of the main text (`bookmarkList`, §17.13.6.2). */
  bookmarks?: BookmarkInfo[];
  /** Find results with context (`findResults`). */
  results?: FindResult[];
  /** Layout tab state (page layout commands). */
  pageLayout?: PageLayoutState;
  /** Nghị định 30/2020 format check (`checkAdminFormat`). */
  adminFormat?: AdminFormatReport;
  /** Signature lines of the document (signature line commands). */
  signatureLines?: SignatureLineInfo[];
  /** Read-aloud text and rectangles (`speechText`, `speechRects`, CORE-LANG-003). */
  speech?: import('./speech').DocSpeechInfo;
  /** Text segments of the body paragraphs (`translationSegments`, CORE-LANG-001). */
  translation?: import('./translation').DocTextSegment[];
  /** Style management answer (style commands, DOC-STYLE-001). */
  styleMgr?: import('./docStyles').StyleMgrOut;
  /** `setViewLayout`: page of the new layout where `anchorPage` starts. */
  anchorPage?: number;
  /** Answer of the list commands (`listDefinition`, …). */
  listDef?: import('./docLists').ListDef;
  /** Word count of the document and the selection (`wordCount`, CORE-UI-007). */
  wordCount?: WordCountInfo;
  /** Building blocks answer (building block commands, DOC-BB-001). */
  blocks?: import('./buildingBlocks').BlocksOut;
  /** Pictures for signing a line (`signatureLineImages`). */
  signatureLineImages?: SignatureLineImages;
}

/** One deviation from Nghị định 30/2020 (mirrors `bo_engine::templates::check::FormatIssue`). */
export interface AdminFormatIssue {
  /** `<component>.<property>`, e.g. `quocHieu.size`. */
  id: string;
  component: string;
  property: string;
  severity: 'error' | 'warning';
  /** A number with its unit ("12–13 pt") or a token (`yes`, `center`, `headerRight`, …). */
  expected: string;
  actual: string;
  /** Body paragraph id of the first occurrence. */
  para?: number;
  section?: number;
  /** Start of the paragraph's text. */
  text?: string;
  count: number;
  /** `fixAdminFormat` can correct it (every occurrence). */
  fixable: boolean;
}

/** Result of `checkAdminFormat` / `fixAdminFormat`. */
export interface AdminFormatReport {
  issues: AdminFormatIssue[];
  /** Components recognised. */
  found: string[];
}

/** A replacement-list entry (mirrors `bo_edit::autocorrect::Replacement`). */
export interface AutoCorrectEntry {
  from: string;
  to: string;
}

/** AutoCorrect options (mirrors `bo_edit::AutoCorrectOptions`). */
export interface AutoCorrectOptions {
  enabled: boolean;
  replaceText: boolean;
  capitalizeSentences: boolean;
  capitalizeCells: boolean;
  twoInitialCaps: boolean;
  smartQuotes: boolean;
  dashes: boolean;
  ordinals: boolean;
  fractions: boolean;
  autoLists: boolean;
  autoLinks: boolean;
  entries: AutoCorrectEntry[];
  /** Abbreviations after which no capital is forced. */
  exceptions: string[];
  /** Words that keep two initial capitals. */
  capsExceptions: string[];
  /** English day names get their capital. */
  capitalizeDays?: boolean;
  /** "tHE" → "The" (caps lock on by accident). */
  capsLock?: boolean;
  /** A misspelt word with one spelling suggestion is replaced by it. */
  spellingSuggestions?: boolean;
  /** Show the AutoCorrect Options mark under a corrected word. */
  showButtons?: boolean;
  /** Math AutoCorrect: replace `mathEntries` in equations. */
  mathReplace?: boolean;
  /** … and in ordinary text. */
  mathOutside?: boolean;
  /** What is replaced in equations (`\alpha` → α). */
  mathEntries?: AutoCorrectEntry[];
  /** Recognized Functions: names set upright in equations. */
  mathFunctions?: string[];
}

/** AutoCorrect rules (mirrors `bo_edit::autocorrect::Rule`). */
export type AutoCorrectRule =
  | 'replace'
  | 'capitalize'
  | 'capitalizeCell'
  | 'twoCaps'
  | 'smartQuote'
  | 'dash'
  | 'ordinal'
  | 'fraction'
  | 'list'
  | 'link'
  | 'capitalizeDay'
  | 'capsLock'
  | 'spelling';

/** Kinds of content control the editor inserts. */
export type ControlKind =
  | 'text'
  | 'richText'
  | 'checkbox'
  | 'dropDown'
  | 'comboBox'
  | 'date'
  | 'picture'
  | 'buildingBlockGallery'
  | 'repeatingSection';

/** How a content control is shown ([MS-DOCX] w15:appearance). */
export type ControlAppearance = 'boundingBox' | 'tags' | 'hidden';

/** An item of a list control (display text and value). */
export interface ControlListItem {
  displayText: string;
  value: string;
}

/** Properties of a content control set in its properties dialog. */
export interface ControlProps {
  title: string;
  tag: string;
  /** The control cannot be deleted (`sdtLocked`). */
  deleteLocked: boolean;
  /** Its contents cannot be edited (`contentLocked`). */
  contentLocked: boolean;
  /** How it is shown (default: bounding box). */
  appearance?: ControlAppearance;
  /** Frame colour `RRGGBB` (empty: none). */
  color?: string;
  /** Remove the control when its contents are edited. */
  temporary?: boolean;
  /** Items of a list control (omitted: unchanged). */
  items?: ControlListItem[];
  /** A date control's display format and language (omitted: unchanged). */
  dateFormat?: string;
  dateLid?: string;
}

/** A content control (§17.5.2 sdt) as the engine reports it. */
export interface ControlInfo {
  kind: ControlKind | 'repeatingSectionItem' | 'group' | 'other';
  title: string | null;
  tag: string | null;
  /** Display texts of a list control. */
  items: string[];
  checked: boolean | null;
  /** A date control's date (ISO 8601). */
  date: string | null;
  format: string | null;
  /** The content shows the placeholder. */
  placeholder: boolean;
  /** The contents cannot be edited. */
  locked: boolean;
  /** Bound node (§17.5.2.6 dataBinding `w:xpath`). */
  binding?: string;
  /** The bound node exists (`false`: unbound, the cached content stays). */
  bound?: boolean;
  /** The control cannot be deleted. */
  deleteLocked: boolean;
  /** A block-level control (around paragraphs). */
  block: boolean;
  /** The caret is in an item of a repeating section (one can be added after it). */
  repeating: boolean;
  /** Rectangles of the control's extent, for its frame. */
  frame: SelRect[];
  /** Values of the items of a list control (same order as `items`). */
  values?: string[];
  /** How it is shown (`null`: bounding box). */
  appearance?: ControlAppearance | null;
  /** Frame colour `RRGGBB`. */
  color?: string | null;
  /** Removed once its contents are edited. */
  temporary?: boolean;
  /** A date control's display language. */
  lid?: string | null;
  /** Gallery and category of a building block gallery control. */
  gallery?: string | null;
  category?: string | null;
}

/** The field the selection covers or the caret touches. */
export interface FieldAtCaret {
  code: string;
  /** It shows its code instead of its result. */
  codes: boolean;
}

/** Kind of a legacy form field (`FORMTEXT`, `FORMCHECKBOX`, `FORMDROPDOWN`). */
export type FormFieldKind = 'text' | 'checkBox' | 'dropDown';

/** §17.18 `ST_FFTextType`. */
export type FormTextType =
  'regular' | 'number' | 'date' | 'currentDate' | 'currentTime' | 'calculated';

/** Help / status text of a form field (`autoText`: names an AutoText entry). */
export interface FormHelpText {
  autoText: boolean;
  text: string;
}

interface FormFieldCommon {
  /** Field (and bookmark) name. */
  name?: string | null;
  enabled: boolean;
  /** Fields are recalculated when the user leaves this one. */
  calcOnExit: boolean;
  /** Macros are kept, never run. */
  entryMacro?: string | null;
  exitMacro?: string | null;
  helpText?: FormHelpText | null;
  statusText?: FormHelpText | null;
}

/** The data of a legacy form field (ECMA-376 Part 1, §17.16.17 ffData). */
export type FormFieldData = FormFieldCommon &
  (
    | {
        kind: 'text';
        type: FormTextType;
        /** Default text, or the `=` expression of a calculated field. */
        default: string;
        /** 0 = no limit. */
        maxLength: number;
        /** Case, numeric picture or date picture. */
        format: string;
      }
    | {
        kind: 'checkBox';
        /** Half-points; `null` = the size of the text. */
        size: number | null;
        default: boolean;
        checked: boolean | null;
      }
    | {
        kind: 'dropDown';
        result: number | null;
        default: number | null;
        entries: string[];
      }
  );

/** The form field at the caret. */
export interface FormFieldInfo {
  field: FormFieldData;
  /** Result text, the selected entry or ☒ / ☐. */
  value: string;
  /** Enabled and not computed. */
  fillable: boolean;
}

/** The document's editing restriction (§17.15.1.29). */
export interface ProtectionInfo {
  /** `forms`, `readOnly`, `comments`, `trackedChanges` or `none`. */
  edit: string;
  enforced: boolean;
  hasPassword: boolean;
  /** Sections left editable while filling in forms. */
  unprotectedSections: number[];
  sections: number;
}

/** An equation of the document as the equation editor shows it. */
/** Caret motions inside an equation (`mathMove`). */
export type MathMotion = 'left' | 'right' | 'home' | 'end' | 'next' | 'prev' | 'exit';

/** The caret inside an equation (CORE-MATH-010). */
export interface MathState {
  /** Slot path: [structure index, slot index] per level. */
  path: [number, number][];
  /** Offset in the slot. */
  offset: number;
  /** A structure is selected (the next Backspace / Delete removes it). */
  selected: boolean;
  /** What is typed is ordinary text. */
  text?: boolean;
  /** Box of the whole equation. */
  zone: SelRect;
  /** Empty slots (drawn as placeholders). */
  placeholders: SelRect[];
}

/** Where a display equation stands on its line. */
export type EquationJustify = 'left' | 'right' | 'center' | 'centerGroup';

export interface EquationInfo {
  /** UnicodeMath linear form. */
  linear: string;
  /** Display equation on its own line (m:oMathPara). */
  display: boolean;
  /** Currently shown in the linear form. */
  isLinear: boolean;
  /** The linear form that is typed and written is LaTeX. */
  latex?: boolean;
  /** Where a display equation stands, when it says so (default `centerGroup`). */
  justify?: EquationJustify;
}

/** A misspelt word: wavy line on `page` from `x` to `x + w` at `y` (points). */
export interface SpellMark {
  page: number;
  x: number;
  y: number;
  w: number;
  /** A grammar / style issue (blue) rather than a misspelt word (red). */
  grammar?: boolean;
}

/** A misspelt word with corrections (select `start..end` of paragraph `para` to replace it). */
export interface SpellInfo {
  word: string;
  para: number;
  start: number;
  end: number;
  suggestions: string[];
  /** Grammar rule id (`extraSpace`, `capitalize`, `toneStyle` …) when this is a grammar issue. */
  rule?: string;
}

/** A story of a document (mirrors `bo_edit::proofing::Story`). */
export type ProofStory =
  | { kind: 'body' }
  | { kind: 'header' | 'footer'; section: number; variant: 'default' | 'first' | 'even' }
  | { kind: 'footnote' | 'endnote'; id: number }
  | { kind: 'comment'; index: number };

/** One issue of the whole-document check (mirrors `bo_engine::proof::ProofIssue`). */
export interface ProofIssue {
  story: ProofStory;
  /** Position of the story in checking order. */
  order: number;
  /** Paragraph in the story (body paragraph id for the main text). */
  para: number;
  /** Byte offsets in the paragraph index text. */
  start: number;
  end: number;
  word: string;
  grammar?: boolean;
  /** Grammar rule id. */
  rule?: string;
  suggestions: string[];
  /** Language the word was checked in. */
  lang?: string;
  /** Sentence text around the word. */
  before: string;
  after: string;
}

/** Readability statistics of the main text. */
export interface ProofStats {
  words: number;
  characters: number;
  sentences: number;
  paragraphs: number;
  wordsPerSentence: number;
  sentencesPerParagraph: number;
  charactersPerWord: number;
}

/** Result of `proofCheck`. */
export interface ProofReport {
  issues: ProofIssue[];
  /** Languages in the text without a dictionary (not checked). */
  unchecked: string[];
  /** Primary subtags of the languages with a dictionary (`vi`, `en`). */
  languages: string[];
  stats: ProofStats;
}

/** A correction of the check: replace the range and/or set its language. */
export interface ProofEdit {
  story: ProofStory;
  para: number;
  start: number;
  end: number;
  text?: string;
  lang?: string;
}

/** Proofing options. */
export interface ProofOptions {
  ignoreCaps: boolean;
  ignoreDigits: boolean;
  autoLanguage: boolean;
}

// ---------------------------------------------------------------- live collaboration (bo_engine::collab)

/** A change of the shared state (`bo_collab::Change`), exchanged as JSON with the replica. */
export interface CollabChange {
  /** Quill-style deltas over the body text, applied in order. */
  body?: unknown[][];
  slides?: Record<string, string | null>;
  shapes?: Record<string, string | null>;
  blobs?: Record<string, string | null>;
}

/** Geometry of a collaborator's caret / selection. */
export interface PeerRects {
  caret: CaretRect | null;
  rects: SelRect[];
  /** The paragraph the caret is in, on the caret's page (margin bar). */
  para?: CaretRect | null;
}

/** A collaborator shown in the document. */
export interface PeerCursor extends PeerRects {
  clientId: number;
  name: string;
  color: string;
}

/** A collaborator's selected slide object. */
export interface SlidePeer {
  clientId: number;
  name: string;
  color: string;
  slide: number;
  rect: SlideBox;
  /** On the slide without a selected object (`rect` is empty). */
  slideOnly?: boolean;
}

/** A collaborator's selected BlueSheet cell / range (awareness `cell`). */
export interface SheetPeer {
  clientId: number;
  name: string;
  color: string;
  /** Sheet name. */
  sheet: string;
  /** A1 range on that sheet, e.g. `B2:C4` or `B2`. */
  range: string;
}

// ---------------------------------------------------------------- slide editing (mirrors bo_engine::slide_edit)

/** Box in slide points: centre, size, rotation (degrees clockwise). */
export interface SlideBox {
  cx: number;
  cy: number;
  w: number;
  h: number;
  rot: number;
}

export interface SlideRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type HandleKind = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w' | 'rot';

export interface SlideHandle {
  kind: HandleKind;
  x: number;
  y: number;
}

export interface SlideGuide {
  /** `v`: vertical line at x = pos; `h`: horizontal line at y = pos. */
  axis: 'v' | 'h';
  pos: number;
  from: number;
  to: number;
}

export interface SlideShapeInfo {
  id: number;
  name: string;
  kind:
    | 'shape'
    | 'picture'
    | 'group'
    | 'connector'
    | 'table'
    | 'chart'
    | 'smartart'
    | 'model3d'
    | 'zoom'
    | 'object'
    | 'graphic';
  rect: SlideBox;
  /** Text in the editing format: `\n` paragraphs, `\u000b` line breaks. */
  text: string | null;
  placeholder: string | null;
  lockAspect: boolean;
  editableText: boolean;
  /** It holds an equation (`a14:m`), CORE-UI-008. */
  equation?: boolean;
  /** A line with two ends: arrow heads can be drawn on it. */
  openLine?: boolean;
}

export type SlideAlign = 'left' | 'center' | 'right' | 'justify' | 'distribute';

export type SlideTabAlign = 'left' | 'center' | 'right' | 'decimal';
export interface SlideTabStop {
  /** Points from the left edge of the text. */
  pos: number;
  align: SlideTabAlign;
}
/** Tab stops of a paragraph and the distance of the default ones (points). */
export interface SlideTabs {
  stops: SlideTabStop[];
  every: number;
}

export interface SlideFormatState {
  hasText: boolean;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  size: number | null;
  color: string | null;
  highlight: string | null;
  font: string | null;
  align: SlideAlign | null;
  bullets: boolean;
  numbering: boolean;
  /** The bullet of the first selected paragraph. */
  bullet?: import('./slideTable').SlideBulletFormat;
  /** List level, 0-based. */
  level: number;
  /** Line spacing multiple (`null` = single / exact points). */
  lineSpacing: number | null;
  /** Baseline shift in 1/1000 % (positive superscript, negative subscript, 0 on the line). */
  baseline?: number;
  /** Capitalisation (`small` / `all`; `null` = as typed). */
  caps?: 'small' | 'all' | null;
  /** Character spacing in points (`null` = normal). */
  spacing?: number | null;
  doubleStrike?: boolean;
  /** Text shadow (sent only when on). */
  shadow?: boolean;
  /** Indents and spacing in points (`null`: given in percent; `lineExact`: not exact). */
  paragraph?: {
    beforeText: number;
    firstLine: number;
    spaceBefore: number | null;
    spaceAfter: number | null;
    lineExact: number | null;
  };
  tabs?: SlideTabs;
}

/** Text being edited inside a shape (offsets in UTF-16 code units). */
export interface SlideTextEdit {
  id: number;
  start: number;
  end: number;
  /** Caret line `[x1, y1, x2, y2]` in slide points (collapsed selection). */
  caret: [number, number, number, number] | null;
  /** Selection highlight boxes, one per line. */
  rects: SlideBox[];
  rect: SlideBox;
  /** Text in the editing format. */
  text: string;
  /** Table cell `[row, col]` being edited (`rect` is the cell's box). */
  cell?: [number, number];
  /** The lines as drawn (none for very long text). */
  lines?: SlideTextLine[];
  /** Number of AutoCorrect corrections made so far. */
  rev?: number;
}

/** The caret inside an equation of a slide (slide points). */
export interface SlideMathState {
  /** Shape id of the box. */
  id: number;
  /** The table cell `[row, col]` it stands in. */
  cell?: [number, number];
  /** Which equation of the box. */
  index: number;
  /** Slot path: `[structure, slot]` per level. */
  path: [number, number][];
  offset: number;
  /** A structure is selected: the next Backspace removes it. */
  selected: boolean;
  /** What is typed is ordinary text. */
  text: boolean;
  /** The equation is shown in the linear form. */
  linear: boolean;
  /** Caret line `[x1, y1, x2, y2]`. */
  caret: [number, number, number, number];
  rects: SlideBox[];
  zone: SlideBox;
  /** Empty slots. */
  placeholders: SlideBox[];
}

/** A line of the edited text as drawn (UTF-16 offsets). */
export interface SlideTextLine {
  start: number;
  /** Last caret offset; the start of the next line when the text only wraps there. */
  end: number;
  /** Caret x of every offset `start..=end`, points. */
  xs: number[];
}

export type SlideTransform =
  | { kind: 'move'; dx: number; dy: number }
  /** `resizeCenter`: the centre stays in place. */
  | {
      kind: 'resize' | 'resizeCenter';
      handle: HandleKind;
      dx: number;
      dy: number;
      keepAspect?: boolean;
    }
  | { kind: 'rotate'; x: number; y: number; step?: boolean };

export type SlideTextFormat =
  | {
      kind: 'bold' | 'italic' | 'underline' | 'strike' | 'bullets' | 'numbering';
      value?: boolean;
    }
  | { kind: 'size' | 'sizeBy'; points: number }
  | { kind: 'color' | 'highlight'; hex: string | null }
  | { kind: 'themeColor'; highlight?: boolean; color: import('./slidePaint').SlidePaintColor }
  | { kind: 'font'; typeface: string }
  | { kind: 'align'; align: SlideAlign }
  | { kind: 'level'; delta: number }
  | { kind: 'lineSpacing'; value: number }
  /** Superscript (30000) / subscript (-25000) in 1/1000 % of the size; 0 removes it. */
  | { kind: 'baseline'; value: number }
  | { kind: 'caps'; value: 'small' | 'all' | null }
  /** Character spacing in points (0 = normal). */
  | { kind: 'spacing'; points: number }
  | { kind: 'doubleStrike'; value?: boolean }
  /** Reset the character formatting to what the placeholder gives (Ctrl+Space). */
  | { kind: 'clearChar' }
  /** Increase / Decrease Font Size along the reference's size list. */
  | { kind: 'sizeStep'; up: boolean }
  /** Paragraph dialog values in points (`firstLine` negative = hanging). */
  | {
      kind: 'paragraph';
      values: {
        beforeText: number;
        firstLine: number;
        spaceBefore: number | null;
        spaceAfter: number | null;
        lineExact: number | null;
      };
    }
  /** Bullet or number: its look, size, colour, first number. */
  | { kind: 'bullet'; bullet: import('./slideTable').SlideBulletFormat }
  /** The tab stops, replacing those there are. */
  | { kind: 'tabs'; values: SlideTabs }
  /** Proofing language (BCP 47); `null` = do not check spelling. */
  | { kind: 'lang'; lang: string | null }
  /** Text Shadow (outer shadow in the run's effects); toggles without `value`. */
  | { kind: 'shadow'; value?: boolean }
  /** Text box options: Align Text (`t` | `ctr` | `b`), Text Direction, Columns (1–16). */
  | {
      kind: 'body';
      anchor?: 't' | 'ctr' | 'b' | null;
      vert?: 'horz' | 'vert' | 'vert270' | 'wordArtVert' | 'eaVert' | null;
      columns?: number | null;
    };

/** Header and footer of slides (Insert › Header & Footer). */
export interface SlideHfSpec {
  /** Date: the text shown, updated when the deck opens (`auto`) or fixed. */
  date?: { text: string; auto: boolean };
  slideNumber: boolean;
  footer?: string;
  /** Leave the slides of the title slide layout without them. */
  notOnTitle: boolean;
}

/** Top-level shapes of the current slide as a click hits them (`shapeBoxes`), bottom to top. */
export interface SlideShapeBoxes {
  tolerance: number;
  /**
   * Each shape's selection box and the boxes a click hits (a group: its shapes); `upright`:
   * it cannot be turned (tables, charts); `text`: a click there goes into its text; `hollow`:
   * nothing is painted inside, only its edge and its text are hit.
   */
  shapes: {
    id: number;
    rect: SlideBox;
    boxes: SlideBox[];
    upright?: boolean;
    text?: SlideBox;
    hollow?: boolean;
  }[];
}

/** Type of a freeform anchor point (how its control points move together). */
export type SlidePointType = 'corner' | 'smooth' | 'symmetric';

/** Shape merge operations (CORE-SHAPE-001). */
export type SlideMergeOp = 'union' | 'combine' | 'fragment' | 'intersect' | 'subtract';

/** Text fill of WordArt (CORE-SHAPE-002); colours `RRGGBB`, angle in degrees. */
export type SlideTextFill =
  | { type: 'auto' }
  | { type: 'none' }
  | { type: 'solid'; color: string }
  | { type: 'gradient'; from: string; to: string; angle?: number };

/** Shape effect / WordArt edit of the selected shapes (CORE-SHAPE-002). */
export type SlideEffectOp =
  /** Reflection: fade length (fraction, absent removes it) and gap in points. */
  | { kind: 'reflection'; size?: number; distance?: number }
  /** Soft edges in points (absent or 0 removes them). */
  | { kind: 'softEdge'; radius?: number }
  /** 3-D rotation: ST_PresetCameraType (absent removes the scene). */
  | { kind: 'rotation3d'; preset?: string }
  /** Text warp: ST_TextShapeType (absent removes it). */
  | { kind: 'textWarp'; preset?: string }
  /** Text outline colour (absent removes it), width in points. */
  | { kind: 'textOutline'; color?: string; width?: number }
  | { kind: 'textFill'; fill: SlideTextFill }
  /** Warp gallery thumbnails (answer in `warpPreviews`). */
  | { kind: 'warpPreviews' };

/** One edit of a freeform outline; coordinates in slide points. */
export type SlidePointEdit =
  | { kind: 'move'; path: number; point: number; x: number; y: number }
  /** Control point: `side` 0 = incoming, 1 = outgoing. */
  | { kind: 'handle'; path: number; point: number; side: 0 | 1; x: number; y: number }
  | { kind: 'add'; x: number; y: number; tolerance?: number }
  | { kind: 'delete'; path: number; point: number }
  | { kind: 'segment'; path: number; segment: number; curved: boolean }
  | { kind: 'pointType'; path: number; point: number; pointType: SlidePointType };

/** Editable outline of the selected freeform (slide points). */
export interface SlideFreeformInfo {
  id: number;
  paths: {
    points: {
      x: number;
      y: number;
      kind: SlidePointType;
      /** Incoming and outgoing control points (`null` beside straight segments). */
      handles: [[number, number] | null, [number, number] | null];
    }[];
    segments: { curved: boolean; mid: [number, number] }[];
    /** Outline as an SVG path in slide points. */
    d: string;
  }[];
}

/** Slide editing command (JSON bridge, ADR-0008). */
/** A shape of a slide for screen readers (`slideOutline`), in reading order. */
export interface SlideA11yShape {
  id: number;
  name: string;
  kind: SlideShapeInfo['kind'];
  /** Placeholder type (`title`, `ctrTitle`, `body`, …). */
  placeholder?: string;
  /** Text (`\n` paragraphs, `\u000b` line breaks). */
  text?: string;
  /** Alternative text (`cNvPr@descr`). */
  alt?: string;
}

/** Answer of `slideOutline`. */
export interface SlideOutline {
  slides: { index: number; shapes: SlideA11yShape[] }[];
}

export type SlideCommand =
  | import('./security').SecurityCommand
  /**
   * Shapes of slides `from..=to` in reading order (title first) with their text and
   * alternative text → `SlideOutline` (screen-reader mirror; changes nothing).
   */
  | { cmd: 'slideOutline'; from: number; to: number }
  /** Macro source of the open file, read-only (CORE-VBA-002) → `VbaProjectInfo`. */
  | import('./vba').VbaCommand
  /** Playback options of video / audio clips (SLIDE-MEDIA-001). */
  | import('./slideMedia').SlideMediaCommand
  /** Slide masters, layouts, themes, slide size (SLIDE-MASTER-001). */
  | import('./slideMaster').SlideMasterCommand
  | import('./picture').PictureCommand
  /** Embedded / linked workbooks (CORE-EMBED-001). */
  | import('./ole').OleCommand
  /** Outline, notes page, notes / handout master views, sections (SLIDE-VIEW-001). */
  | import('./slideViews').SlideViewCommand
  /** Custom shows, show setup, timings, show links, kept ink (SLIDE-SHOW-001). */
  | import('./slideShow').SlidePresentCommand
  /** Hyperlinks and actions of shapes and text (SLIDE-ACTION-001). */
  | import('./slideShow').SlideActionCommand
  /** Draw tab ink: add, erase, read (CORE-INK-001). */
  | import('./slideInk').SlideInkCommand
  /** Recorded slide shows: save / clear / read (SLIDE-REC-001). */
  | import('./slideShow').SlideRecordCommand
  /** 3D models: view, presets, pan / zoom, alt text (CORE-3DMODEL-001). */
  | import('./slideModel3d').SlideModel3dCommand
  /** Slide, section and summary zooms (SLIDE-ZOOM-001). */
  | import('./slideZoom').SlideZoomCommand
  /** Design suggestions of the current slide (CORE-DESIGN-001). */
  | import('./designIdeas').SlideDesignCommand
  /** Quick styles, WordArt, theme effects, reset, text to SmartArt. */
  | import('./slideStyles').SlideStyleCommand
  /** Spelling and grammar of the deck (CORE-SPELL-006). */
  | import('./spelling').SlideSpellCommand
  /** Compare with another version of the deck (CORE-VERSION-001) → `DeckCompareResult`. */
  | import('./versions').CompareDeckCommand
  /** Reuse slides of another deck (SLIDE-ALBUM-001) → `reuse`. */
  | import('./slideReuse').SlideReuseCommand
  | { cmd: 'state' | 'selectAll' | 'delete' | 'duplicate' | 'group' | 'ungroup' }
  /** Language of the texts charts generate: drawn only, never stored in the file. */
  | { cmd: 'setUiLanguage'; language: string }
  /** File › Info document properties (CORE-UI-002) → `docProperties`. */
  | import('./docProperties').DocPropertiesCommand
  /** Check document (CORE-INSPECT-001) → `inspection`. */
  | InspectCommand
  | { cmd: 'inspectFix'; fix: InspectFix }
  /** Password for the next saves ([MS-OFFCRYPTO]); empty removes it. */
  | { cmd: 'setSavePassword'; password?: string }
  /** Package variant of the next saves (`pptx`, `pptm`, `potx`, `potm`, `ppsx`, `ppsm`). */
  | { cmd: 'saveFormat'; ext: string }
  /** The open presentation as Flat OPC (one XML file) → `file` (base64; CORE-FMT-003). */
  | { cmd: 'exportFile'; format: 'xml' | 'odp' }
  /** The first master's theme as a `.thmx` → `design.themeFile` (base64). */
  | { cmd: 'saveThemeFile' }
  | { cmd: 'undo' | 'redo' }
  /** Undo history length → `history`; join the steps after `since` into one (BlueScript, CORE-SCRIPT-001). */
  | { cmd: 'historyLen' }
  | { cmd: 'mergeHistory'; since: number }
  /** New comment thread on the current slide, or a reply to thread `parent`. */
  | {
      cmd: 'addComment';
      text: string;
      author?: string;
      date?: string;
      parent?: string;
      mentions?: import('./people').Mention[];
      task?: import('./people').CommentTask;
    }
  | { cmd: 'resolveComment'; id: string; done: boolean }
  | { cmd: 'deleteComment'; id: string }
  | { cmd: 'goTo'; slide: number }
  | { cmd: 'select'; ids: number[] }
  | { cmd: 'selectRect'; rect: SlideRect; extend?: boolean }
  | { cmd: 'selectNext'; back?: boolean }
  | { cmd: 'click'; x: number; y: number; extend?: boolean; deep?: boolean }
  | { cmd: 'hitTest'; x: number; y: number; deep?: boolean }
  /** Boxes of the current slide's shapes for a hit test in the editor (changes nothing). */
  | { cmd: 'shapeBoxes' }
  /** Format painter: take the formatting of the selection / apply it to the selection. */
  | { cmd: 'copyFormat' | 'pasteFormat' }
  | { cmd: 'headerFooterInfo' }
  /** Every thread of the current slide, or of the deck. */
  | { cmd: 'deleteComments'; deck?: boolean }
  /** Query: the threads of all slides → `commentList`. */
  | { cmd: 'commentList' }
  /** A line or connector from one point to another; ends near a connection site are glued. */
  | {
      cmd: 'insertLine';
      preset: string;
      from: [number, number];
      to: [number, number];
      head?: boolean;
      tail?: boolean;
      tolerance?: number;
    }
  /** An outline drawn point by point. */
  | { cmd: 'insertFreeform'; points: [number, number][]; closed?: boolean; smooth?: boolean }
  /** The selected object's look is the default of new ones of its kind in this theme. */
  | { cmd: 'setShapeDefault' }
  /** Query: the selected objects as a PNG → `clipboard.png`. */
  | { cmd: 'selectionPicture' }
  | { cmd: 'headerFooter'; spec: SlideHfSpec; slides?: number[]; all?: boolean }
  | {
      cmd: 'transform';
      transform: SlideTransform;
      snap?: boolean;
      tolerance?: number;
      preview?: boolean;
    }
  | { cmd: 'zOrder'; to: 'front' | 'back' | 'forward' | 'backward' }
  | { cmd: 'align'; to: 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' }
  | { cmd: 'distribute'; axis: 'horizontal' | 'vertical' }
  /** The same by the slide, for several shapes too. */
  | { cmd: 'alignOnSlide'; to: 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' }
  | { cmd: 'distributeOnSlide'; axis: 'horizontal' | 'vertical' }
  /** Groups the shapes of the group taken apart last again (`canRegroup` of the answer). */
  | { cmd: 'regroup' }
  /** The selected connectors take the shortest way between their shapes. */
  | { cmd: 'rerouteConnectors' }
  | { cmd: 'insertShape'; preset: string; rect?: SlideRect }
  | { cmd: 'insertTextBox'; text?: string; rect?: SlideRect }
  | { cmd: 'insertTable'; rows: number; cols: number; rect?: SlideRect }
  | {
      cmd: 'setText';
      id?: number;
      text: string;
      merge?: boolean;
      sel?: [number, number];
      /** Text of table cell `[row, col]` of table `id`. */
      cell?: [number, number];
      /** Input language of the keyboard, when known; else the text decides. */
      lang?: string;
      /** The character just typed (`\n`: Enter): AutoCorrect looks at it. */
      typed?: string;
      /** The last correction (`textEdit.rev`) this text has. */
      rev?: number;
    }
  /** AutoCorrect as you type: set (`options`), restore defaults (`reset`) or query. */
  | { cmd: 'autoCorrect'; options?: AutoCorrectOptions; reset?: boolean }
  | { cmd: 'formatText'; format: SlideTextFormat; range?: [number, number] }
  /** The paragraphs of the text selection one place up or down. */
  | { cmd: 'moveParagraphs'; up: boolean }
  | { cmd: 'textSelect'; id?: number; start: number; end: number; cell?: [number, number] }
  | { cmd: 'textHit'; x: number; y: number; extend?: boolean }
  | { cmd: 'cellTextHit'; x: number; y: number }
  | { cmd: 'cellNext'; back?: boolean }
  | { cmd: 'textExit' | 'copy' | 'cut' }
  /** Paste the internal clipboard; `keepSource`: shapes keep the source slide's theme colours and fonts. */
  | { cmd: 'paste'; keepSource?: boolean }
  /** Take the shapes of another program's drawing (base64) onto the internal clipboard for
   * `paste`; `noClip` when it holds none. */
  | { cmd: 'takeDrawing'; drawing: string }
  /** The copied slides as the presentation other programs take (answer: `clipboard.slides`). */
  | { cmd: 'clipSlides' }
  /** Take the slides another program copied (base64) onto the internal clipboard for `paste`;
   * `noClip` when there are none. */
  | { cmd: 'takeSlides'; slides: string }
  | { cmd: 'copySlides' | 'cutSlides'; indices?: number[] }
  | { cmd: 'adjust'; index: number; x: number; y: number; merge?: boolean }
  | {
      cmd: 'connectorEnd';
      end: 0 | 1;
      x: number;
      y: number;
      merge?: boolean;
      tolerance?: number;
    }
  | { cmd: 'insertConnector'; preset?: string }
  /** Edit points: the selected shape's outline becomes a freeform (custGeom). */
  | { cmd: 'convertToFreeform' }
  /** Edit a point or segment of the selected freeform (`merge`: same drag). */
  | { cmd: 'editPoint'; edit: SlidePointEdit; merge?: boolean }
  /** Merge the selected shapes (selection order: the first gives formatting). */
  | { cmd: 'mergeShapes'; op: SlideMergeOp }
  /** Shape effects and WordArt of the selected shapes. */
  | { cmd: 'shapeEffects'; op: SlideEffectOp }
  | { cmd: 'tableSelect'; id?: number; r0: number; c0: number; r1?: number; c1?: number }
  | { cmd: 'tableHit'; x: number; y: number; extend?: boolean }
  | { cmd: 'setCellText'; row?: number; col?: number; text: string; merge?: boolean }
  | { cmd: 'tableInsertRow'; below?: boolean }
  | { cmd: 'tableInsertCol'; right?: boolean }
  | {
      cmd: 'tableDeleteRows' | 'tableDeleteCols' | 'tableMerge' | 'tableSplit' | 'tableExit';
    }
  | { cmd: 'tableFill'; color: string | null }
  | import('./slideTable').SlideTableCommand
  /** Grid and guides of the file (`viewProps` of the answer). */
  | ({ cmd: 'setViewProps' } & import('./slideView').SetSlideViewProps)
  | { cmd: 'setFill'; color: string | null }
  | { cmd: 'setLine'; color: string | null; width?: number }
  | { cmd: 'addSlide'; after?: number; layout?: number }
  | { cmd: 'deleteSlide' | 'duplicateSlide'; index?: number }
  | { cmd: 'moveSlide'; from: number; to: number }
  | { cmd: 'setNotes'; slide?: number; text: string }
  | { cmd: 'setTransition'; slides?: number[]; all?: boolean; transition: SlideTransitionSpec }
  | ({ cmd: 'addAnimation' } & SlideAnimSpec)
  | ({ cmd: 'setAnimation'; index: number } & SlideAnimSpec)
  | { cmd: 'removeAnimation'; index: number }
  | { cmd: 'moveAnimation'; from: number; to: number }
  /** Animation painter: the selected shapes get the effects of shape `from` (of `slide`). */
  | { cmd: 'copyAnimations'; from: number; slide?: number }
  | { cmd: 'show'; slide: number }
  | {
      cmd: 'insertChart';
      kind: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      title?: string;
      data?: SlideChartData;
      legend?: SlideLegend;
      rect?: SlideRect;
      /** Chart template to format the new chart with (CORE-CHART-007). */
      template?: import('./chartDesign').ChartTemplate;
      texts?: import('./chartDesign').ChartLayoutTexts;
    }
  /** Picture of the chart `insertChart` would insert (answer in `chartPreview`). */
  | {
      cmd: 'chartPreview';
      kind: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      title?: string;
      data?: SlideChartData;
      template?: import('./chartDesign').ChartTemplate;
      texts?: import('./chartDesign').ChartLayoutTexts;
      width: number;
      height: number;
    }
  /** Chart Design gallery of the selected chart (answer in `chartGallery`). */
  | { cmd: 'chartGallery'; id?: number; width?: number; height?: number }
  /** The equations of a box in the linear format and the templates of new ones (`equation`). */
  | { cmd: 'equation'; id?: number }
  /** A box with an equation typed as UnicodeMath or LaTeX. */
  | {
      cmd: 'insertEquation';
      text: string;
      latex?: boolean;
      rect?: { x: number; y: number; w: number; h: number };
    }
  /** New content of equation `index` of a box; its size and colour stay. */
  | { cmd: 'setEquation'; id?: number; index?: number; text: string; latex?: boolean }
  /**
   * The caret into an equation (`math`): the one at the point, else equation `index` of the box
   * (default: the box being edited or selected). At a point without an equation nothing happens.
   */
  | { cmd: 'mathEnter'; id?: number; index?: number; end?: boolean; at?: [number, number] }
  /** An empty equation with the caret in it. */
  | { cmd: 'mathNew' }
  | { cmd: 'mathMove'; motion: MathMotion }
  | { cmd: 'mathInsert'; text: string }
  | { cmd: 'mathDelete'; back?: boolean }
  | { cmd: 'mathAutobuild' }
  | { cmd: 'mathStructure'; id: string }
  | { cmd: 'mathStructures'; gallery: string }
  | { cmd: 'mathText'; on: boolean }
  | { cmd: 'mathLatex'; on: boolean }
  /** Linear or built-up form of the equation, or of all on the slide. */
  | { cmd: 'mathFormat'; linear: boolean; all?: boolean }
  /** Cells of the embedded workbook the chart plots, or would plot over `range` (`chartSource`). */
  | { cmd: 'chartSource'; id?: number; range?: string; byRow?: boolean }
  /** Plot other cells; nothing given = read the present ones again (Refresh Data). */
  | {
      cmd: 'setChartSource';
      id?: number;
      range?: string;
      byRow?: boolean;
      series?: { nameRef?: string; name?: string; valRef: string; catRef?: string }[];
      categories?: string;
    }
  /** SmartArt (CORE-SMART-003/004): insert from the layout library, edit outline/layout, to shapes. */
  | {
      cmd: 'insertSmartArt';
      layout: SlideSmartArtLayout;
      items: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      rect?: SlideRect;
    }
  | {
      cmd: 'setSmartArt';
      id?: number;
      layout?: SlideSmartArtLayout;
      items?: SlideSmartArtItem[];
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
      /** Lay out right to left (absent: unchanged). */
      rtl?: boolean;
    }
  | { cmd: 'smartArtToShapes'; id?: number }
  /** Replace the SmartArt by a text box with its outline as a bulleted list (one undo step). */
  | { cmd: 'smartArtToText'; id?: number }
  /** Change the text of one node (the edit of a node on the canvas, one undo step). */
  | { cmd: 'setSmartArtNodeText'; id?: number; node: number; text: string }
  /**
   * The node at slide point (`x`, `y`), or node `node`: answers `smartartNode` (nothing when the
   * point is on no node).
   */
  | { cmd: 'smartArtNodeAt'; id?: number; x?: number; y?: number; node?: number }
  /** Thumbnails of every layout of the library: answers `smartartPreviews`. */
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
    }
  | ({
      cmd: 'setChart';
      id?: number;
      kind?: SlideChartKind;
      /** Types of the series, for `comboCustom`. */
      combo?: SlideComboSeries[];
      /** Empty = no title. */
      title?: string;
      /** `none` = no legend. */
      legend?: SlideLegend;
      data?: SlideChartData;
      /** Where the rows and columns of `data` were. */
      from?: SlideChartFrom;
    } & import('./chartDesign').ChartDesignSpec);

/** Slide transition effects (ECMA-376 Part 1, §19.3.1.50 transition children). */
/**
 * Slide transitions: ECMA-376 Part 1, §19.3.1.50 transition children, [MS-PPTX] p14 effects and the
 * p15:prstTrans presets (ids of `bo_pptx::transitions::CATALOG`).
 */
export type SlideTransitionKind =
  | 'none'
  | 'cut'
  | 'fade'
  | 'push'
  | 'wipe'
  | 'split'
  | 'cover'
  | 'pull'
  | 'random'
  | 'randomBar'
  | 'blinds'
  | 'checker'
  | 'comb'
  | 'circle'
  | 'diamond'
  | 'plus'
  | 'wedge'
  | 'dissolve'
  | 'newsflash'
  | 'strips'
  | 'wheel'
  | 'zoom'
  | 'reveal'
  | 'flash'
  | 'vortex'
  | 'switch'
  | 'flip'
  | 'ripple'
  | 'honeycomb'
  | 'glitter'
  | 'shred'
  | 'gallery'
  | 'cube'
  | 'box'
  | 'rotate'
  | 'orbit'
  | 'doors'
  | 'window'
  | 'ferris'
  | 'conveyor'
  | 'pan'
  | 'warp'
  | 'flythrough'
  | 'wheelReverse'
  | 'fallOver'
  | 'drape'
  | 'curtains'
  | 'wind'
  | 'prestige'
  | 'fracture'
  | 'crush'
  | 'peelOff'
  | 'pageCurlDouble'
  | 'pageCurlSingle'
  | 'airplane'
  | 'origami'
  | 'morph';

export interface SlideTransitionSpec {
  /** `keep` keeps the effect and changes the timing only. */
  kind: SlideTransitionKind | 'keep';
  /** Variant of the effect (see `SlideTransitionInfo.dirs`): `l`/`u`/`r`/`d`, corners, `horz`/`vert`, `horzIn`, `black`, spokes, … */
  dir?: string;
  durMs?: number;
  advanceOnClick?: boolean;
  /** 0 = no automatic advance. */
  advanceAfterMs?: number;
  /** `none` removes the sound, `stop` stops the sound playing (§19.3.1.42 sndAc). */
  sound?: 'none' | 'stop';
  /** A new sound: WAV bytes in base64. */
  soundData?: string;
  soundName?: string;
  /** Play the sound until the next one. */
  soundLoop?: boolean;
}

/** Sound of a transition. */
export interface SlideTransitionSound {
  /** Stops the sound playing instead of starting one. */
  stop: boolean;
  /** Embedded WAV part (`EngineHost.getMedia`). */
  part: string | null;
  name: string;
  loop: boolean;
}

export interface SlideTransitionInfo {
  /** Modelled kind, or the element name of an effect BlueSlide does not model. */
  kind: string;
  known: boolean;
  dir: string | null;
  /** Variants of the effect (first: the default). */
  dirs?: string[];
  sound?: SlideTransitionSound | null;
  durMs: number;
  advanceOnClick: boolean;
  advanceAfterMs: number | null;
}

/** Animation effects BlueSlide creates (`bo_pptx::anim_catalog`, ECMA-376 Part 1, §19.5). */
export type SlideAnimEffect =
  | 'appear'
  | 'fade'
  | 'flyIn'
  | 'wipe'
  | 'blinds'
  | 'box'
  | 'checkerboard'
  | 'circle'
  | 'crawl'
  | 'diamond'
  | 'dissolve'
  | 'peek'
  | 'plus'
  | 'randomBars'
  | 'split'
  | 'strips'
  | 'swivel'
  | 'wedge'
  | 'wheel'
  | 'zoom'
  | 'bounce'
  | 'float'
  | 'growTurn'
  | 'spinner'
  | 'expand'
  | 'growShrink'
  | 'spin'
  | 'transparency'
  | 'pulse'
  | 'teeter'
  | 'blink'
  | 'fillColor'
  | 'colorPulse'
  | 'desaturate'
  | 'darken'
  | 'lighten'
  | 'objectColor'
  | 'complementary'
  | 'lineColor'
  | 'brushColor'
  | 'fontColor'
  | 'underline'
  | 'boldFlash'
  | 'boldReveal'
  | 'waveText'
  | 'lineDown'
  | 'lineUp'
  | 'lineLeft'
  | 'lineRight'
  | 'arcDown'
  | 'arcUp'
  | 'turnDown'
  | 'circlePath'
  | 'squarePath'
  | 'diamondPath'
  | 'triangle'
  | 'loop'
  | 'wave'
  /** A motion path drawn by the author (`SlideAnimSpec.path`). */
  | 'customPath';
export type SlideAnimTrigger = 'onClick' | 'withPrevious' | 'afterPrevious';

export interface SlideAnimSpec {
  effect?: SlideAnimEffect;
  /** Entrance effects run backwards as exits; emphasis and motion paths have their own class. */
  class?: 'entr' | 'exit';
  /** Variant of the effect (see `SlideAnimInfo.dirs`). */
  direction?: string;
  trigger?: SlideAnimTrigger;
  durMs?: number;
  delayMs?: number;
  /** Runs: 1 = once, 0 = until the next click. */
  repeat?: number;
  /** Shape whose click starts the effect (0 = the slide's sequence). */
  triggerShape?: number;
  /**
   * Motion path drawn by the author (§19.5.4 path syntax, offsets in slide widths / heights from
   * the shape's position): with effect `customPath` for a new effect, or new points (Edit Points).
   */
  path?: string;
  /** Run the motion path the other way. */
  reversePath?: boolean;
  /** Lock the motion path on the slide (§19.5.4 pathEditMode `fixed`) or let it follow the shape. */
  lockPath?: boolean;
  /** Animate text as one object, word by word or letter by letter (§19.5 iterate). */
  textBy?: 'all' | 'word' | 'letter';
  /** Delay between words / letters, % of the effect's duration. */
  textDelayPct?: number;
  /**
   * Build the shape (§19.5 bldP / bldGraphic): text `whole` | `allAtOnce` | `p1` … `p5`; chart
   * `whole` | `allAtOnce` | `series` | `category` | `seriesEl` | `categoryEl`; SmartArt `whole` |
   * `allAtOnce` | `one` | `lvlAtOnce` | `lvlOne`.
   */
  build?: string;
  /** Build in reverse order (text, SmartArt). */
  buildReverse?: boolean;
  /** Animate the shape / the chart background as the build's first step. */
  buildBg?: boolean;
  /** After the effect. */
  after?: 'none' | SlideAnimAfter;
  /** Dim colour `RRGGBB`. */
  dimColor?: string;
  /** Rewind when done playing. */
  rewind?: boolean;
  /** `none` removes the effect's sound. */
  sound?: 'none';
  /** A new sound: WAV bytes in base64. */
  soundData?: string;
  soundName?: string;
}

/** What happens to a shape once its effect is done. */
export type SlideAnimAfter = 'dim' | 'hide' | 'hideOnClick';

/** How a shape builds (`SlideAnimSpec.build`). */
export interface SlideAnimBuild {
  kind: 'text' | 'chart' | 'diagram';
  value: string;
  reverse: boolean;
  bg: boolean;
  /** The first effect of its build. */
  head: boolean;
  /** Deepest outline level of the text (1-based). */
  levels: number;
}

/** The part of a shape an effect animates. */
export interface SlideAnimTarget {
  kind: 'paragraphs' | 'background' | 'chart' | 'diagram';
  start?: number;
  end?: number;
  series?: number;
  category?: number;
  step?: string;
  /** SmartArt node, 1-based in reading order. */
  node?: number;
}

/** A slide show layer cut into its body (index 0) and pieces. */
export interface SlideLayerParts {
  pages: PageDisplayList[];
  rects: ([number, number, number, number] | null)[];
}

/** A letter of a slide show layer (effects run word by word / letter by letter). */
export interface SlideTextPiece {
  page: PageDisplayList;
  /** Box `[x, y, w, h]` on the slide, points. */
  rect: [number, number, number, number];
  word: number;
  letter: number;
  text: string;
}

/** A layer cut into its drawing without text and its letters. */
export interface SlideTextSplit {
  body: PageDisplayList;
  pieces: SlideTextPiece[];
  words: number;
}

/** One effect of the main animation sequence (§19.5). */
export interface SlideAnimInfo {
  index: number;
  shapeId: number;
  shapeName: string;
  effect: SlideAnimEffect | 'other';
  class: 'entr' | 'exit' | 'emph' | 'path' | 'other';
  direction: string | null;
  trigger: SlideAnimTrigger;
  delayMs: number;
  durMs: number;
  /** Click step (0 = with the slide) and times relative to it. */
  click: number;
  startMs: number;
  endMs: number;
  /** Bounds `[x, y, w, h]` (points) of the animated top-level shape. */
  rect: [number, number, number, number] | null;
  /** Layer of the slide show holding the shape. */
  layer?: number | null;
  /** Runs of the effect; 0 = until the next click. */
  repeat?: number;
  /** Shape whose click starts the effect (interactive sequence). */
  triggerShape?: number | null;
  /** Bookmark of the trigger shape's media that starts the effect ([MS-PPTX] bmkTgt). */
  triggerBookmark?: string | null;
  /** §19.5 cmd of a media call effect: the show plays the clip, the shape does not move. */
  mediaCmd?: string | null;
  /** Variants the effect offers (first: the default). */
  dirs?: string[];
  /** What the effect does, read from its behaviours (§19.5). */
  play?: SlideEffectPlay;
  /** §19.5.4 motion path of a path effect (offsets in slide widths / heights). */
  path?: string;
  /** The motion path stays where it is on the slide when the shape moves. */
  pathLocked?: boolean;
  /** §19.5 iterate: `wd` (by word), `lt` (by letter); absent = as one object. */
  textBy?: 'wd' | 'lt' | 'el';
  /** Time between the starts of two words / letters, ms. */
  textStepMs?: number;
  /** The last word / letter first. */
  textBackwards?: boolean;
  /** Slide show: the layer drawn in the colours the effect's colour changes end on. */
  tint?: PageDisplayList;
  /** The part of the shape the effect animates; absent = the shape as a whole. */
  target?: SlideAnimTarget;
  /** How the shape builds, when it can (paragraphs, chart or SmartArt elements). */
  build?: SlideAnimBuild;
  /** After the effect. */
  after?: SlideAnimAfter;
  /** Dim colour `RRGGBB`. */
  dimColor?: string;
  /** The shape goes back to how it was once the effect is done. */
  rewind?: boolean;
  /** Sound played as the effect starts. */
  sound?: SlideTransitionSound;
  /** Slide show: pieces of the layer's `parts` the effect plays on (0 = the body). */
  parts?: number[];
}

/** One behaviour of an effect on the effect's timeline (`bo_pptx::anim_play::Track`). */
export type SlideEffectTrack = {
  beginMs: number;
  durMs: number;
  repeat: number;
  autoRev: boolean;
  hold: boolean;
} & (
  | { kind: 'set'; attr: string; value: string }
  | { kind: 'anim'; attr: string; keys: [number, number][]; discrete: boolean }
  | { kind: 'filter'; filter: string; entering: boolean }
  | { kind: 'motion'; points: [number, number][] }
  | { kind: 'rotate'; by: number }
  | { kind: 'scale'; from: [number, number]; to: [number, number] }
  | { kind: 'color'; attr: string; to: number | null }
);

export interface SlideEffectPlay {
  durMs: number;
  tracks: SlideEffectTrack[];
}

/** A video or audio clip on a slide. */
export interface SlideMediaInfo {
  id: number;
  name: string;
  kind: 'video' | 'audio';
  rect: [number, number, number, number];
  /** Embedded part (bytes from `EngineHost.getMedia`). */
  part: string | null;
  mime: string | null;
  link: string | null;
  /** How the clip plays (SLIDE-MEDIA-001). */
  playback?: import('./slideMedia').SlideMediaPlayback;
  /** Narration / camera of a recorded show (SLIDE-REC-001). */
  recorded?: 'narration' | 'camera';
}

/** What the slide show needs to play one slide. */
/** Recorded strokes of a show layer; `times`: ms from the start of the layer's effect. */
export interface SlideLayerInk {
  durationMs: number;
  strokes: import('./slideInk').SlideInkStrokeOut[];
}

export interface SlideShowInfo {
  slide: number;
  width: number;
  height: number;
  transition: SlideTransitionInfo | null;
  /** Bottom to top; animated shapes have a layer of their own. */
  layers: {
    ids: number[];
    backdrop: boolean;
    page: PageDisplayList;
    text?: SlideTextSplit;
    /** Cut into pieces for effects on parts of its shape. */
    parts?: SlideLayerParts;
    /** Recorded ink, drawn again point by point when its effect plays (SLIDE-REC-001). */
    ink?: SlideLayerInk;
  }[];
  animations: SlideAnimInfo[];
  clicks: number;
  /** Shapes that start effects when clicked, with their boxes `[x, y, w, h]`. */
  triggers?: { shapeId: number; rect: [number, number, number, number] }[];
  /** Shapes whose hyperlink the show follows (custom shows, jumps). */
  links?: import('./slideShow').SlideShowLink[];
  media: SlideMediaInfo[];
  /** Morph from the previous slide ([MS-PPTX] p159:morph), when that is the transition. */
  morph?: SlideMorphInfo;
}

/** A shape found on two consecutive slides: boxes `[cx, cy, w, h, rot]` (points, degrees). */
export interface SlideMorphPair {
  from: [number, number, number, number, number];
  to: [number, number, number, number, number];
  fromPage: PageDisplayList;
  toPage: PageDisplayList;
  /** A word / letter (morph by word / by character): its boxes `[x, y, w, h]` (from, to). */
  clip?: [[number, number, number, number], [number, number, number, number]];
  /** The shape's outlines change point by point (the pages then hold its text only). */
  outline?: SlideMorphOutline;
}

/** One path of a morphing outline: rings of the same number of points on both slides. */
export interface SlideOutlinePath {
  rings: [number, number][][];
  closed: boolean[];
  fill?: [number, number, number, number];
  stroke?: [[number, number, number, number], number];
}

/** The outlines of a matched shape on the previous slide and on this one, path for path. */
export interface SlideMorphOutline {
  from: SlideOutlinePath[];
  to: SlideOutlinePath[];
}

/** A word / letter fading out or in during a morph. */
export interface SlideMorphPiece {
  page: PageDisplayList;
  rect: [number, number, number, number];
}

/** What the slide show needs to morph into a slide. */
export interface SlideMorphInfo {
  fromBackdrop: PageDisplayList;
  toBackdrop: PageDisplayList;
  pairs: SlideMorphPair[];
  /** Shapes of the previous slide only (they fade out). */
  gone: PageDisplayList[];
  /** Shapes of this slide only (they fade in). */
  new: PageDisplayList[];
  /** Words / letters not found again (morph by word / by character). */
  goneText?: SlideMorphPiece[];
  /** Words / letters new on this slide. */
  newText?: SlideMorphPiece[];
  /** `byObject` | `byWord` | `byChar`. */
  option: string;
}

export type SlideChartKind =
  | 'column'
  | 'bar'
  | 'line'
  | 'area'
  | 'pie'
  | 'doughnut'
  | 'stackedColumn'
  | 'percentColumn'
  | 'stackedBar'
  | 'percentBar'
  | 'stackedLine'
  | 'percentLine'
  | 'stackedArea'
  | 'percentArea'
  | 'explodedPie'
  | 'pieOfPie'
  | 'barOfPie'
  | 'radar'
  | 'radarMarker'
  | 'radarFilled'
  | 'stock'
  | 'stockUpDown'
  | 'stockVolume'
  | 'stockVolumeUpDown'
  | 'surface'
  | 'column3D'
  | 'clusteredColumn3D'
  | 'stackedColumn3D'
  | 'percentColumn3D'
  | 'cylinder3D'
  | 'cone3D'
  | 'pyramid3D'
  | 'bar3D'
  | 'stackedBar3D'
  | 'percentBar3D'
  | 'line3D'
  | 'area3D'
  | 'stackedArea3D'
  | 'percentArea3D'
  | 'pie3D'
  | 'explodedPie3D'
  | 'surface3D'
  | 'waterfall'
  | 'treemap'
  | 'sunburst'
  | 'histogram'
  | 'pareto'
  | 'boxWhisker'
  | 'funnel'
  | 'surfaceWireframe3D'
  | 'lineMarker'
  | 'stackedLineMarker'
  | 'percentLineMarker'
  | 'scatter'
  | 'scatterSmoothMarker'
  | 'scatterSmooth'
  | 'scatterLinesMarker'
  | 'scatterLines'
  | 'bubble'
  | 'combo'
  | 'comboSecondary'
  | 'comboAreaColumn'
  | 'comboCustom';

/** The types a series of a combination can have. */
export type SlideComboKind =
  'column' | 'stackedColumn' | 'line' | 'lineMarker' | 'area' | 'stackedArea';

/** Type and axis of one series of a combination (mirrors `chart_kinds::ComboSeries`). */
export interface SlideComboSeries {
  kind: SlideComboKind;
  /** On the secondary value axis. */
  secondary: boolean;
}
export type SlideLegend = 'none' | 'r' | 'l' | 't' | 'b' | 'tr';

/** Data grid of a chart: categories down, series across. */
export interface SlideChartData {
  categories: string[];
  series: { name: string; values: (number | null)[] }[];
}

/** Where the rows and columns of a chart grid were in the grid it was typed into (`GridFrom`). */
export interface SlideChartFrom {
  /** For each category its old row; `null` = it is new. */
  rows: (number | null)[];
  /** For each series its old column. */
  cols: (number | null)[];
  /** The grid as it was shown: only what differs from it was typed. */
  was?: SlideChartData;
}

/** Layout categories of the BlueOffice SmartArt library (ECMA-376 Part 1, §21.4.2.3 cat). */
export type SlideSmartArtCategory =
  'list' | 'process' | 'cycle' | 'hierarchy' | 'matrix' | 'pyramid' | 'relationship' | 'picture';

/**
 * Layouts of the BlueOffice SmartArt library (`bo_pptx::diagram_layout::Layout`); the first layout
 * of a category has the category's name.
 */
export type SlideSmartArtLayout =
  | SlideSmartArtCategory
  | 'listVertical'
  | 'processChevron'
  | 'processVertical'
  | 'cycleRadial'
  | 'hierarchyHorizontal'
  | 'matrixCentered'
  | 'pyramidInverted'
  | 'relationshipTarget'
  | 'pictureStrip'
  | 'listColumns'
  | 'processSteps'
  | 'processTimeline'
  | 'cycleBlocks'
  | 'hierarchyTable'
  | 'matrixTitled'
  | 'pyramidList'
  | 'relationshipResult'
  | 'pictureCaption'
  | 'pictureCircles';

/**
 * SmartArt colours and look: BlueOffice palettes, or `file` — the colour / quick style definition
 * part another application wrote into the file (kept and used until a BlueOffice one is chosen).
 */
export type SlideSmartArtColors =
  'colorful' | 'blue' | 'green' | 'orange' | 'purple' | 'gray' | 'file' | SmartArtThemeColors;
type SmartArtAccent = `accent${1 | 2 | 3 | 4 | 5 | 6}`;
/** Colourings in the colours of the theme (`bo_pptx::diagram_layout::ThemePalette`). */
export type SmartArtThemeColors =
  | 'dark1Lines'
  | 'dark2Lines'
  | 'dark2'
  | `accents${'' | '23' | '34' | '45' | '56'}`
  | `${SmartArtAccent}${'' | 'Lines' | 'Range' | 'Cycle' | 'Clear'}`;
export type SlideSmartArtStyle =
  | 'fill'
  | 'outline'
  | 'flat'
  | 'soft'
  | 'gradient'
  | 'deep'
  | 'bevel'
  | 'sunken'
  | 'ridge'
  | 'matte'
  | 'block'
  | 'slab'
  | 'metal'
  | 'well'
  | 'tilt'
  | 'file';

/** A thumbnail of a layout of the library (`smartArtPreviews`): an SVG document. */
export interface SmartArtPreview {
  layout: SlideSmartArtLayout;
  svg: string;
}

/** A node of a diagram under a point of the slide (`smartArtNodeAt`), box in slide points. */
export interface SlideSmartArtNode {
  /** Shape id of the diagram's frame. */
  id: number;
  /** Index of the node in the text outline. */
  node: number;
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** One line of the SmartArt text pane (level 0 = top). */
export interface SlideSmartArtItem {
  text: string;
  level: number;
  /**
   * The node's picture (shown by the picture layouts). Read: the id of the picture the node has.
   * In a command: that id (kept), a `data:image/…;base64,…` URL of a PNG / JPEG (a new picture),
   * or nothing (no picture).
   */
  picture?: string;
  /** An assistant of its parent (organisation charts; ignored on a top-level node). */
  assistant?: boolean;
  /** How the children of a node of an organisation chart hang (absent: side by side). */
  branch?: SmartArtBranch;
  /** What is cut off the picture: left, top, right, bottom in 1000ths of a percent of it. */
  crop?: number[];
}

/** Children below each other: both sides of the line down from their parent, left or right. */
export type SmartArtBranch = 'both' | 'left' | 'right';

/** The selected SmartArt. */
export interface SlideSmartArtInfo {
  id: number;
  layout: SlideSmartArtLayout;
  items: SlideSmartArtItem[];
  colors: SlideSmartArtColors;
  style: SlideSmartArtStyle;
  /** Laid out right to left. */
  rtl?: boolean;
}

export interface SlideChartInfo {
  id: number;
  kind: SlideChartKind | 'other';
  /** Types and axes of the series of a combination. */
  combo?: SlideComboSeries[] | null;
  /** Its chart style; none when it was changed by hand. */
  style?: string | null;
  title: string | null;
  legend: Exclude<SlideLegend, 'none'> | null;
  data: SlideChartData;
  embedded: boolean;
  /** Its workbook cannot be changed (encrypted, another format): the data is read only. */
  locked?: boolean;
  /** The chart's elements and their options (`null` for chartex charts; CORE-CHART-005). */
  elements?: import('./chartElements').ChartElementsInfo | null;
}

export interface SlidePreview {
  boxes: SlideBox[];
  bounds: SlideBox | null;
  guides: SlideGuide[];
  dx: number;
  dy: number;
  angle: number | null;
}

/** Result of a slide command. */
/** A comment thread of a slide ([MS-PPTX] modern comments). */
export interface SlideThreadInfo {
  id: string;
  done: boolean;
  /** First comment, then the replies. */
  comments: import('./people').ThreadCommentInfo[];
  /** Where its marker sits on the slide (points), when the file says. */
  pos?: [number, number];
  /** Shape the thread is anchored to. */
  shape?: number;
  /** A comment of an older file format: shown, not edited. */
  legacy?: boolean;
}

export interface SlideEditResult {
  info: DocInfo;
  slide: number;
  /** Top-level shapes of the current slide (what can trigger an effect). */
  objects?: { id: number; name: string; hidden?: boolean }[];
  selection: SlideShapeInfo[];
  bounds: SlideBox | null;
  handles: SlideHandle[];
  /** Empty placeholders of the slide. */
  placeholders: SlideBox[];
  /** Type of each of them (ST_PlaceholderType; `filled` on a master page). */
  placeholderKinds?: string[];
  /** The layout's own prompt of each, empty for the standard one; absent when none has one. */
  placeholderPrompts?: string[];
  /** How the prompt of each is written. */
  placeholderLooks?: import('./slideStyles').SlidePromptLook[];
  /** Shape id of each of them; `null`: another object lies over its middle. */
  placeholderIds?: (number | null)[];
  /** Shape id of each of them, covered or not. */
  placeholderShapes?: number[];
  dirty: number[];
  slidesChanged: boolean;
  modified: boolean;
  canUndo: boolean;
  canRedo: boolean;
  format: SlideFormatState;
  notes: string;
  layouts: { index: number; name: string; kind: string | null }[];
  preview?: SlidePreview;
  hits?: number[];
  /** Answer of `shapeBoxes`. */
  /** Current AutoCorrect options (`autoCorrect`). */
  autocorrect?: AutoCorrectOptions;
  /** The AutoCorrect rule applied after the typed character (undo reverts only it). */
  corrected?: AutoCorrectRule;
  shapeBoxes?: SlideShapeBoxes;
  /** Answer of `headerFooterInfo`. */
  headerFooter?: SlideHfSpec;
  /** Undo history length (`historyLen`, `mergeHistory`). */
  history?: number;
  error?: string;
  /** `exportFile`: the file, base64. */
  file?: string;
  /** While collaborating: the change to share and the selected object key. */
  collab?: { change: CollabChange; shape?: string; slide?: string };
  /** Comment threads of the current slide. */
  comments?: SlideThreadInfo[];
  /** Any slide has a comment. */
  deckComments?: boolean;
  /** Slide and id of every comment thread (`commentList`). */
  commentList?: { slide: number; id: string }[];
  /** Check document report (`inspect` and the inspector commands). */
  inspection?: InspectReport;
  /** Document properties (`docProperties`, `setDocProperties`). */
  docProperties?: import('./docProperties').DocProperties;
  /** Text editing inside a shape. */
  textEdit?: SlideTextEdit;
  /** The caret inside an equation typed in place. */
  math?: SlideMathState;
  /** The gallery of `mathStructures`. */
  structures?: MathSection[];
  /** Table being edited: anchor cells (merged cells once) and the selection. */
  table?: {
    id: number;
    rows: number;
    cols: number;
    /** `[r0, c0, r1, c1]`, inclusive. */
    sel: [number, number, number, number];
    cells: {
      row: number;
      col: number;
      rowSpan: number;
      colSpan: number;
      rect: SlideBox;
      text: string;
    }[];
    firstRow: boolean;
    bandRow: boolean;
    /** Text of the first selected cell. */
    text: string;
  };
  /** The selected table (its frame or cells of it). */
  tableFormat?: import('./slideTable').SlideTableFormat;
  /** Grid and guides of the file; left out while it has none. */
  viewProps?: import('./slideView').SlideViewProps;
  canRegroup?: boolean;
  /** Answer of `tableStyles`. */
  tableStyles?: import('./slideTable').SlideTableStyle[];
  /** Lines of the tables of the slide. */
  tableGrids?: import('./slideTable').SlideTableGrid[];
  /** Adjust handles of the selected preset shape (§20.1.9.5 avLst). */
  adjust: { index: number; x: number; y: number }[];
  /** The selected connector: ends and whether each is attached to a shape. */
  connector?: {
    id: number;
    ends: [[number, number], [number, number]];
    attached: [boolean, boolean];
  };
  /** Connection sites of the other shapes while a connector is selected. */
  sites?: [number, number][];
  /** The selected freeform's anchor points and segments (edit points). */
  freeform?: SlideFreeformInfo;
  /** What the internal clipboard holds. */
  clip?: 'shapes' | 'slides';
  /** After copy / cut: content for the system clipboard (`png` and `drawing` in base64). */
  clipboard?: { text: string; png?: string; drawing?: string; slides?: string };
  /** Transition of the current slide. */
  transition?: SlideTransitionInfo | null;
  /** Main animation sequence of the current slide. */
  animations?: SlideAnimInfo[];
  /** Video and audio clips of the current slide. */
  media?: SlideMediaInfo[];
  /** The selected chart. */
  chart?: SlideChartInfo;
  /** Answer of `chartGallery`. */
  chartGallery?: import('./chartDesign').ChartGallery;
  /** SVG picture (`chartPreview`). */
  chartPreview?: string;
  /** Answer of `equation`: `null` items are equations the linear format cannot hold. */
  equation?: { id: number | null; items: (EquationInfo | null)[]; templates: EquationTemplate[] };
  /** Answer of `chartSource`. */
  chartSource?: {
    range: string | null;
    byRow: boolean;
    series: {
      name: string | null;
      nameRef: string | null;
      valRef: string | null;
      catRef: string | null;
      categories: string[];
    }[];
    categories: string | null;
  };
  /** Answer of `shapeEffects` / `warpPreviews`: SVG paths in a 120 × 72 box. */
  warpPreviews?: { name: string; d: string }[];
  /** The selected SmartArt. */
  smartart?: SlideSmartArtInfo;
  /** Answer of `smartArtNodeAt`. */
  smartartNode?: SlideSmartArtNode;
  /** Answer of `smartArtPreviews`. */
  smartartPreviews?: SmartArtPreview[];
  /** Answer of the `show` command. */
  show?: SlideShowInfo;
  /** Custom shows, show setup, hidden slides and timings (Slide Show tab). */
  presenting?: import('./slideShow').SlidePresentInfo;
  /** Protection state (security commands, CORE-SEC-001). */
  security?: import('./security').SecurityInfo;
  /** Slide size, theme and masters (Design tab). */
  design?: import('./slideMaster').SlideDesignInfo;
  /** The master view's pane, while it is open. */
  masterView?: import('./slideMaster').SlideMasterViewInfo;
  /** The selected picture (picture tools commands, CORE-PIC-001). */
  picture?: import('./picture').PictureInfo;
  /** The selected embedded / linked object (`ole*` commands, CORE-EMBED-001). */
  ole?: import('./ole').OleInfo;
  /** Linked files (`oleLinks`). */
  links?: import('./ole').OleLink[];
  /** Sections of the deck (absent without sections). */
  sections?: import('./slideViews').SlideSection[];
  /** The notes / handout master view's pane, while it is open. */
  pageMaster?: import('./slideViews').SlidePageMasterInfo;
  /** Answer of `outline` / `applyOutline`. */
  outline?: import('./slideViews').SlideOutlineSlide[];
  /** Answer of `reuseOpen`: the slides of the deck to reuse (SLIDE-ALBUM-001). */
  reuse?: import('./slideReuse').SlideReuseSource | null;
  /** Answer of `notesPages`. */
  notesPages?: import('./slideViews').SlideNotesPage[];
  /** Ink of the current slide (`inkInfo` / `addInk` / `eraseInk`, CORE-INK-001). */
  ink?: import('./slideInk').SlideInkInfo;
  /** Recordings of the deck (answer of the recording commands, SLIDE-REC-001). */
  recording?: { slides: import('./slideShow').SlideRecordingInfo[] };
  /** The selected 3D model (CORE-3DMODEL-001). */
  model3d?: import('./slideModel3d').SlideModel3dInfo;
  /** Answer of `model3dMesh`. */
  model3dMesh?: import('./slideModel3d').SlideModel3dMesh;
  /** Hyperlinks and actions of the selection (answer of the `action*` commands). */
  action?: import('./slideShow').SlideActionInfo;
  /** The selected zoom (SLIDE-ZOOM-001). */
  zoom?: import('./slideZoom').SlideZoomInfo;
  /** Answer of `designIdeas` (CORE-DESIGN-001). */
  designIdeas?: import('./designIdeas').SlideDesignIdeas;
  /** Answer of `styleGallery` and `themeEffects`. */
  styleGallery?: import('./slideStyles').SlideStyleGallery;
  /** Answer of `fontsUsed`. */
  fontsUsed?: string[];
  /** Answer of `shapeFormat`; absent unless one shape is selected. */
  shapeFormat?: import('./slideStyles').SlideShapeFormat;
  /** Answer of `paintPalette`. */
  paintPalette?: import('./slidePaint').SlidePaintPalette;
  /** The presentation has ink; it is left out of the slides (`hideInk`). */
  hasInk?: boolean;
  hideInk?: boolean;
  /** Answer of `layoutPreviews`. */
  layoutPreviews?: import('./slideStyles').SlideLayoutPreview[];
  /** Answer of `backgroundFormat`. */
  backgroundFormat?: import('./slidePaint').SlideBackgroundFormat;
  /** Answer of `textures`. */
  textures?: import('./slidePaint').SlideTexture[];
}

// ---------------------------------------------------------------- services

/**
 * Native (Direct2D + DirectWrite) page image: opaque RGBA pixels, row-major. `width` and
 * `height` are the whole page; when `band` is set the pixels cover only that rectangle (the
 * part that changed since the render `id` passed as `base`), an empty band meaning no change.
 */
export interface NativePageRaster {
  width: number;
  height: number;
  /** Render id to pass as `base` next time this page is drawn over the same canvas. */
  id?: number;
  band?: { left: number; top: number; width: number; height: number };
  pixels: Uint8Array;
}

/** The core engine. Same API whether it runs as WASM (web) or natively (desktop). */
export interface EngineHost {
  readonly backend: 'wasm' | 'native';
  /** Load fonts and get ready. Idempotent. */
  init(): Promise<void>;
  /**
   * Open a file (`.docx`/`.docm`, `.doc`, `.odt`, `.pptx`, text). Protected files need
   * `password`: the promise rejects with {@link PASSWORD_REQUIRED} / {@link WRONG_PASSWORD}.
   */
  open(bytes: Uint8Array, name: string, password?: string): Promise<DocInfo>;
  getPage(index: number): Promise<PageDisplayList>;
  /** Optional experimental renderer; null means the caller should use its normal renderer. */
  getNativePageRaster?(
    page: PageDisplayList,
    scale: number,
    base?: number,
  ): Promise<NativePageRaster | null>;
  getGlyphOutlines(face: number, glyphs: number[]): Promise<GlyphOutline[]>;
  exportPdf(): Promise<Uint8Array>;
  /** Start a blank document. */
  newDocument(name: string): Promise<DocInfo>;
  /** Run an editing command. */
  command(cmd: TimedCommand): Promise<EditResult>;
  /** Insert a PNG/JPEG picture at the selection. */
  insertImage(bytes: Uint8Array, name: string): Promise<EditResult>;
  /** Bytes of a media part referenced by an `image` display command. */
  getMedia(name: string): Promise<Uint8Array>;
  /** Serialize the open document as .docx. */
  saveDocx(): Promise<Uint8Array>;
  /**
   * The current state goes into a file now. Call it before taking the bytes and pass the number
   * to {@link markSaved} once they are stored: edits made in between stay unsaved.
   */
  beginSave(): Promise<number>;
  /** Mark the state of that `beginSave` as saved; without it, the current state. */
  markSaved(save?: number): Promise<void>;
  /** Speaker notes of a slide (presentations; empty for documents). */
  getSlideNotes(index: number): Promise<string>;
  /** Saves the open presentation as `.pptx`. */
  savePptx(): Promise<Uint8Array>;
  /** Handout / notes PDF, slide pictures or presentation package (presentations). */
  exportSlides?(options: import('./slideExport').SlideExportOptions): Promise<Uint8Array>;
  /** PDF of a print job (CORE-PRINT-001): pages, pages per sheet, copies, markup, slides layout. */
  printPdf?(options: import('./print').PrintOptions): Promise<Uint8Array>;
  /** Sheet `index` of a print job's PDF, for the print panel's preview. */
  printPreview?(
    options: import('./print').PrintOptions,
    index: number,
  ): Promise<import('./print').PrintPreview>;
  /** Run a slide editing command (presentations). */
  slideCommand(cmd: SlideCommand): Promise<SlideEditResult>;
  /**
   * Insert a PNG/JPEG picture on the current slide, a video / audio clip when
   * `name` has a media extension (`.mp4`, `.webm`, `.mp3`, `.wav`, …), or a 3D model
   * (`.glb`, `.gltf`, `.obj`, `.stl`, stored as GLB).
   */
  slideInsertPicture(bytes: Uint8Array, name: string): Promise<SlideEditResult>;
  /**
   * Live collaboration (`bo_engine::collab`): bind the open document to a session.
   * `seed` = first editor of the room; returns the change to publish.
   */
  collabStart?(seed: boolean, clientId?: number): Promise<CollabChange>;
  /** Apply a change from the replica (JSON `CollabChange`). */
  collabApply?(change: string): Promise<EditResult>;
  /** Geometry of collaborators' selections (UTF-16 `[anchor, head]`). */
  collabPeers?(selections: [number, number][]): Promise<PeerRects[]>;
  collabStop?(): Promise<void>;
  /** Bind the open presentation; `clientId` numbers slides created in the session. */
  slideCollabStart?(seed: boolean, clientId: number): Promise<CollabChange>;
  slideCollabApply?(change: string): Promise<SlideEditResult>;
  /** Boxes of collaborators' selected objects (keys `slide/shape`). */
  slideCollabPeers?(keys: string[]): Promise<({ slide: number; rect: SlideBox } | null)[]>;
  /** Collaborators changed the document (set by collaboration wrappers). */
  onExternalChange?(listener: (r: EditResult) => void): () => void;
  onSlideExternalChange?(listener: (r: SlideEditResult) => void): () => void;
  /** Collaborators' carets / selected objects changed. */
  onPeers?(listener: (peers: PeerCursor[]) => void): () => void;
  onSlidePeers?(listener: (peers: SlidePeer[]) => void): () => void;
  /**
   * Slide show export (`bo_engine::slide_edit::video`): lay the show out on a timeline;
   * then frames by index, as straight RGBA (or PNG), or added to an animated GIF.
   */
  videoBegin?(opts: ShowVideoOptions): Promise<ShowVideoInfo>;
  videoFrame?(index: number, png?: boolean): Promise<Uint8Array>;
  videoGifAdd?(index: number): Promise<void>;
  videoGifFinish?(): Promise<Uint8Array>;
  videoEnd?(): Promise<void>;
  dispose(): void;
}

/** Options of a slide show export (`bo_engine::slide_edit::video::VideoOptions`). */
export interface ShowVideoOptions {
  /** Frame width in pixels (height from the slide ratio). */
  width: number;
  fps: number;
  /** Time on a slide without its own timing. */
  secondsPerSlide: number;
  /** Use the slides' "advance after" times. */
  useTimings: boolean;
  /** GIF: loop forever. */
  loop?: boolean;
  /** GIF: error-diffusion dithering. */
  dither?: boolean;
}

/** Size and timeline of a slide show export. */
export interface ShowVideoInfo {
  width: number;
  height: number;
  fps: number;
  frameCount: number;
  durationMs: number;
  /** Slides in the video (hidden slides left out): 0-based `slide`, its place on the timeline. */
  slides: { slide: number; startMs: number; transitionMs: number; lengthMs: number }[];
}

/** Container and codec string of a video encoding (WebCodecs). */
export interface VideoCodecChoice {
  container: 'mp4' | 'webm';
  /** WebCodecs codec string (`avc1.…`, `vp09.…`, `vp8`). */
  codec: string;
}

/** One encoded video frame. */
export interface EncodedVideoChunkData {
  data: Uint8Array;
  timestampUs: number;
  durationUs: number;
  key: boolean;
}

/** An open video encoder. */
export interface VideoEncoderSession {
  encode(rgba: Uint8Array, timestampUs: number, durationUs: number, key: boolean): Promise<void>;
  /** Waits for every frame; `description` = decoder configuration (H.264 `avcC`), if any. */
  flush(): Promise<{ chunks: EncodedVideoChunkData[]; description: Uint8Array | null }>;
  close(): void;
}

/** PCM audio read in blocks (a narration track of the video export). */
export interface AudioSource {
  sampleRate: number;
  channels: number;
  /** Length in sample frames. */
  frames: number;
  /** Frames `start..start + count` (one array per channel). */
  read(start: number, count: number): Float32Array[];
}

/** One encoded audio frame. */
export interface EncodedAudioChunkData {
  data: Uint8Array;
  timestampUs: number;
  durationUs: number;
}

/** An encoded audio track: AAC-LC (MP4) or Opus (WebM). */
export interface EncodedAudioTrack {
  codec: 'aac' | 'opus';
  sampleRate: number;
  channels: number;
  /** AAC `AudioSpecificConfig` / Opus `OpusHead`, when the encoder gives one. */
  description: Uint8Array | null;
  chunks: EncodedAudioChunkData[];
}

/** Video encoding of the platform (absent or `probe` → `null` where not available). */
export interface VideoEncoding {
  /**
   * Encodes `source` for `container` (AAC for MP4, Opus for WebM); `null` when the platform
   * has no such audio encoder (the video is then made without sound).
   */
  encodeAudio?(
    container: 'mp4' | 'webm',
    source: AudioSource,
    signal?: AbortSignal,
  ): Promise<EncodedAudioTrack | null>;
  /**
   * The first usable codec; with `sound`, one whose container can carry it encoded, if there is
   * any.
   */
  probe(
    width: number,
    height: number,
    fps: number,
    sound?: { sampleRate: number; channels: number },
  ): Promise<VideoCodecChoice | null>;
  open(
    choice: VideoCodecChoice,
    width: number,
    height: number,
    fps: number,
  ): Promise<VideoEncoderSession>;
}

/** A file picked by the user. */
export interface OpenedFile {
  name: string;
  /** Absolute path on desktop; undefined on the web. */
  path?: string;
  bytes: Uint8Array;
}

/** Opening and saving files. */
export interface FileAccess {
  /** Ask the user for a file; resolves `null` when cancelled. */
  openFile(accept: string[]): Promise<OpenedFile | null>;
  /**
   * Ask the user for several files at once (photo album); resolves `[]` when
   * cancelled. Absent where the host has no multi-file picker: callers add
   * files one by one with `openFile`.
   */
  openFiles?(accept: string[]): Promise<OpenedFile[]>;
  /** Save bytes; returns the saved path/name or `null` when cancelled. */
  saveFile(bytes: Uint8Array, suggestedName: string, mime: string): Promise<string | null>;
  /**
   * Desktop: write over a file this window opened or saved, without asking. Absent where
   * the host cannot write to a known place (web downloads).
   */
  replaceFile?(path: string, bytes: Uint8Array): Promise<ReplaceResult>;
  /** Desktop: read a file by its absolute path (recent files). */
  openPath?(path: string): Promise<OpenedFile>;
}

/** Where a document comes from and goes back to. */
export interface DocumentRef {
  provider: string;
  id: string;
  name: string;
}

export interface StoredDocument {
  ref: DocumentRef;
  bytes: Uint8Array;
  /** Opaque version for optimistic concurrency (If-Match). */
  version?: string;
  permissions: { edit: boolean; download: boolean; share: boolean };
  /** The last save could not replace the file as a whole (see `ReplaceResult`). */
  inPlace?: true;
}

/** Document source: LocalStorageProvider | BlueOfficeServerProvider | BlueDriveProvider | WopiProvider. */
export interface DocumentStorage {
  readonly id: string;
  open(ref?: DocumentRef): Promise<StoredDocument | null>;
  /** The stored document of a file handed over by the system (double click, recent files). */
  adopt?(file: OpenedFile): StoredDocument | null;
  /** Saves to the document's place; `FileSaveError` when that did not happen. */
  save(doc: StoredDocument, bytes: Uint8Array): Promise<StoredDocument>;
  saveAs(name: string, bytes: Uint8Array): Promise<StoredDocument | null>;
}

/** A format of the apps' own on the clipboard, named by its media type. */
export interface ClipboardOwn {
  mime: string;
  data: string;
}

/** What the system clipboard holds (each format when present). Any program may have put it there. */
export interface ClipboardContent {
  text?: string;
  /** Desktop: the whole page with the styles in its head; web: what the browser hands out. */
  html?: string;
  /** PNG picture. */
  image?: Uint8Array;
  /** Rich Text Format (desktop). */
  rtf?: Uint8Array;
  /** A workbook as XML, "XML Spreadsheet" (desktop). */
  xml?: Uint8Array;
  /** The document a word processor puts there with its copy, in a compound file (desktop). */
  document?: Uint8Array;
  /** Shapes, pictures, charts and tables as office programs share them (desktop). */
  drawing?: Uint8Array;
  /** Whole slides as presentation programs share them (desktop). */
  slides?: Uint8Array;
  /** Formats of the apps' own ({@link CLIP_MIME}). */
  own?: ClipboardOwn[];
}

/** A copy in all its forms. */
export interface ClipboardItems {
  text: string;
  html?: string;
  png?: Uint8Array;
  /** Rich Text Format; only the desktop can write it. */
  rtf?: Uint8Array;
  /** The same as a drawing other office programs can edit; only the desktop can write it. */
  drawing?: Uint8Array;
  /** Whole slides as presentation programs share them; only the desktop can write it. */
  slides?: Uint8Array;
  /** Formats of the apps' own ({@link CLIP_MIME}); left out where the browser has none. */
  own?: ClipboardOwn[];
}

export interface ClipboardAccess {
  /** `read` never asks the user and gives more than a `paste` event does (desktop). */
  readonly direct?: boolean;
  readText(): Promise<string>;
  writeText(text: string): Promise<void>;
  /** Write rich content (HTML + plain-text fallback). */
  writeHtml(html: string, text: string): Promise<void>;
  /** Write several formats at once; rejects when nothing was written. */
  writeItems?(items: ClipboardItems): Promise<void>;
  /** Read all formats (may ask the user for permission). */
  read?(): Promise<ClipboardContent>;
  /** HTML on the clipboard ('' when none or not readable; Paste Special). */
  readHtml?(): Promise<string>;
}

export interface FontDescriptor {
  family: string;
  file: string;
}

export interface FontSource {
  /** Fonts the engine loads, in face-id order. */
  list(): Promise<FontDescriptor[]>;
  load(file: string): Promise<Uint8Array>;
}

export interface PrintService {
  /** Print a PDF produced by the engine. */
  printPdf(pdf: Uint8Array, title: string): Promise<void>;
  /** Printers a job can be sent to without the system's dialog; none: only through it. */
  printers?(): Promise<PrinterInfo[]>;
  /** The printer's own settings; `false` when they were left as they are. */
  printerProperties?(printer: string): Promise<boolean>;
  /** Prints a job of the open document on one of {@link printers}. */
  printTo?(
    app: 'doc' | 'slide' | 'sheet',
    options: import('./print').PrintOptions,
    to: PrintTarget,
  ): Promise<void>;
}

/** A printer of this computer. */
export interface PrinterInfo {
  name: string;
  default: boolean;
  offline: boolean;
  /** Prints on both sides of the paper by itself. */
  bothSides: boolean;
}

/** Where a job goes. */
export interface PrintTarget {
  printer: string;
  /** Name of the job. */
  title: string;
  /** Absent: as the printer is set. */
  sides?: 'one' | 'longEdge' | 'shortEdge';
}

/** Figures of a piece of text (`wordCount`). */
export interface WordCounts {
  words: number;
  /** Characters without spaces. */
  chars: number;
  charsWithSpaces: number;
  /** Paragraphs with text. */
  paragraphs: number;
}

/** Answer of the `wordCount` query. */
export interface WordCountInfo {
  pages: number;
  document: WordCounts;
  /** Present when text is selected. */
  selection?: WordCounts;
  /** Text boxes, footnotes and endnotes were counted. */
  notes: boolean;
}

export interface UserInfo {
  id: string;
  name: string;
  avatarUrl?: string;
}

/**
 * The organization's BlueOffice policy, as the server serves it at `GET /api/org/policy` (set by
 * the organization's administrators in BlueAdmin, `docs/deploy/blueadmin.md`).
 */
export interface OrganizationPolicy {
  addins: 'ALL' | 'TRUSTED_ONLY' | 'NONE';
  vbaMacros: 'KEEP' | 'BLOCK_UPLOAD';
  blueScript: 'ALLOWED' | 'NO_SCHEDULES' | 'DISABLED';
  digitalSignatures: 'ALLOWED' | 'DISABLED';
  signatureTimestampUrl: string | null;
  externalSharing: 'ANYONE' | 'ORG_ONLY' | 'DISABLED';
  linkMaxDays: number;
  defaultFormats: { doc: 'docx' | 'odt'; sheet: 'xlsx' | 'ods'; slide: 'pptx' | 'odp' };
}

/** Whether the organization's policy turns a command off (BlueScript, signing). */
export function policyBlocksCommand(policy: OrganizationPolicy | undefined, id: string): boolean {
  if (!policy) return false;
  // Viewing a document's VBA code stays: it never runs.
  if (policy.blueScript === 'DISABLED' && id.startsWith('script.') && id !== 'script.viewMacros')
    return true;
  // Signing is off; checking signatures others made stays.
  if (
    policy.digitalSignatures === 'DISABLED' &&
    ['file.sign', 'file.signLine', 'file.exportSignedPdf'].includes(id)
  )
    return true;
  return false;
}

export interface AuthSession {
  readonly user: UserInfo | null;
  getAccessToken(): Promise<string | null>;
  signIn(): Promise<void>;
  signOut(): Promise<void>;
  /**
   * Extra headers of requests to the BlueOffice server: a cookie session of the server (BFF) has no
   * token for the page and needs its anti-forgery header on writes instead.
   */
  requestHeaders?(): Promise<Record<string, string>>;
}

/** Messages between windows of the app (presenter ↔ audience screen). */
export interface MessageBus {
  /** Send to the other windows on this channel (not to this one). */
  post(msg: unknown): void;
  onMessage(handler: (msg: unknown) => void): () => void;
  close(): void;
}

export interface WindowManager {
  setTitle(title: string): void;
  openNew(url: string): Promise<void>;
  /**
   * Tiles the app's document windows (View › Arrange All); resolves how many were placed.
   * Absent where the platform cannot move windows (browser tabs).
   */
  arrangeAll?(): Promise<number>;
  /** The same windows one over the other, a step apart (View › Cascade). */
  cascade?(): Promise<number>;
  /** Brings this window to the front (View › Switch Windows); best effort in browsers. */
  focus?(): Promise<void>;
  /** Hides or shows this window (View › Hide); absent where a page cannot (browser tabs). */
  setVisible?(visible: boolean): Promise<void>;
  /**
   * File › Close, after the question about unsaved changes: the window goes when others are
   * open, else it stays without a document. Set by the shell; absent where a host decides.
   */
  closeDocument?(): Promise<void>;
  /** Asks before unsaved work is lost; one per window (absent: the editor keeps its own). */
  readonly leave?: import('./unsaved').LeaveGuard;
  /**
   * The window's own caption (desktop, ADR-0016): present where the app title bar is the window
   * caption and draws the window buttons (Windows); absent on the web and on native frames.
   */
  chrome?: WindowChrome;
}

/** Backdrop material behind the title bar and ribbon (`none`: solid colours). */
export type WindowBackdrop = 'mica' | 'none';

/** Maximised / focused state of the window, for the caption buttons. */
export interface WindowChromeState {
  maximized: boolean;
  focused: boolean;
}

/** Hover / press state of the native maximise button (snap layouts overlay). */
export interface MaximizeButtonState {
  hover: boolean;
  pressed: boolean;
}

/**
 * Caption of a frameless desktop window (ADR-0016). Coordinates are CSS pixels of the page.
 * The desktop shell also tags `<html>` with `data-os` (font stack) and `data-backdrop`.
 */
export interface WindowChrome {
  readonly os: 'windows' | 'macos' | 'linux';
  minimize(): void;
  toggleMaximize(): void;
  close(): void;
  /** Starts moving the window with the pressed mouse button (caption drag). */
  startDragging(): void;
  /** The system menu (Restore, Move, Size, Minimise, Maximise, Close) at a page point. */
  showSystemMenu(x: number, y: number): void;
  getState(): Promise<WindowChromeState>;
  onStateChange(handler: (state: WindowChromeState) => void): () => void;
  /**
   * Where the maximise button is drawn (`null`: nowhere); the shell puts the snap-layouts hit
   * area there. Its hover / press arrive through {@link onMaximizeButton}.
   */
  setMaximizeButton(rect: { x: number; y: number; width: number; height: number } | null): void;
  onMaximizeButton(handler: (state: MaximizeButtonState) => void): () => void;
  /**
   * The backdrop the title bar asks for (follows the app theme; `solid` for high contrast or
   * reduced transparency); resolves the backdrop now in effect.
   */
  setAppearance(appearance: { dark: boolean; solid: boolean }): Promise<WindowBackdrop>;
}

export interface OfflineCache {
  get(key: string): Promise<Uint8Array | null>;
  put(key: string, value: Uint8Array): Promise<void>;
  delete(key: string): Promise<void>;
  /**
   * Takes the file open in this window as it is now, to be stored without its bytes going
   * through the page (desktop: the shell writes it). Absent where the page has the engine.
   */
  take?(kind: 'docx' | 'xlsx' | 'pptx'): Promise<TakenCopy>;
}

/** The open file as it was when it was taken; stored or forgotten once. */
export interface TakenCopy {
  store(key: string): Promise<void>;
  forget(): Promise<void>;
}

export interface RecentFile {
  name: string;
  path: string;
  openedAt: number;
}

/**
 * A `bluedoc://open?host=…&file=…&token=…` deep link (prompt §6A.3); the
 * same fields as the web embed URL `/edit?file=…&host=…`.
 */
export interface HostFileLink {
  app: 'doc' | 'sheet' | 'slide';
  host: string;
  fileId: string;
  token?: string;
}

/** What {@link ShellIntegration.listFolder} answers. */
export interface FolderContents {
  path: string;
  /** The folder it lies in; null at the top. */
  up: string | null;
  folders: { name: string; path: string }[];
  files: { name: string; path: string; modified: number | null }[];
}

/** What {@link ShellIntegration.fileTimes} answers. */
export interface FileTimes {
  modified: number | null;
  created: number | null;
}

/** How a {@link ShellIntegration.shareFile} ended. */
export type ShareOutcome = 'shared' | 'cancelled' | 'unsupported';

/** A screen being recorded ({@link ShellIntegration.recordScreen}). */
export interface ScreenRecorder {
  /** Ends the recording; `done` resolves with it. */
  stop(): void;
  /** Ends it and drops what was recorded; `done` resolves with null. */
  cancel(): void;
  readonly done: Promise<{ bytes: Uint8Array; mime: string } | null>;
}

export interface ShellIntegration {
  recentFiles(): Promise<RecentFile[]>;
  addRecentFile(file: RecentFile): Promise<void>;
  /** Shows a file in the file manager (desktop). */
  revealFile?(path: string): Promise<void>;
  /** When the file was made and last written (ms since 1970), as the file system says. */
  fileTimes?(path: string): Promise<FileTimes>;
  /** Folders and files in a folder (desktop); `''`: the user's documents. */
  listFolder?(path: string, extensions: readonly string[]): Promise<FolderContents>;
  /** Register a handler for local files opened by the OS (file association, second instance). */
  onOpenRequest(handler: (file: OpenedFile) => void): () => void;
  /** Register a handler for host-file deep links (desktop only; web: never fires). */
  onOpenLink?(handler: (link: HostFileLink) => void): () => void;
  /**
   * BlueOffice server that opens host files from deep links (desktop:
   * `BLUEOFFICE_SERVER`, else the stored setting); null when not configured.
   */
  serverUrl?(): Promise<string | null>;
  /** Stores the server setting (null clears it). */
  setServerUrl?(url: string | null): Promise<void>;
  /** The server comes from the environment (`BLUEOFFICE_SERVER`), overriding the setting. */
  serverFromEnvironment?(): Promise<boolean>;
  /** Desktop: the process was started for a file or a deep link (else the Start screen shows). */
  hasLaunchRequest?(): Promise<boolean>;
  /** A small persisted user setting (JSON text), e.g. the BlueDrive sync folders. */
  getSetting?(key: string): Promise<string | null>;
  setSetting?(key: string, value: string | null): Promise<void>;
  /**
   * Opens a web page (host sign-in, a link followed in a slide show) outside the
   * app: the system browser on desktop, a new tab without an opener on the web.
   * Only `http`, `https` and — where the host can — `mailto` URLs; rejects the rest.
   */
  openExternal?(url: string): Promise<void>;
  /**
   * Hands a file to the system share sheet (mail, chat…) — File › Share › Send a copy.
   * `unsupported` where the platform cannot share files (the caller saves it instead).
   */
  shareFile?(file: { name: string; bytes: Uint8Array; type: string }): Promise<ShareOutcome>;
  /**
   * Insert › Screenshot: a PNG of a window or screen the person picks (the browser's or
   * webview's own picker); null when cancelled. Absent where screens cannot be captured.
   */
  captureScreen?(): Promise<Uint8Array | null>;
  /**
   * Record › Screen Recording: a video of a window or screen the person picks, until
   * `stop` or until they end the sharing; null when cancelled. Absent where it cannot be done.
   */
  recordScreen?(): Promise<ScreenRecorder | null>;
  /**
   * The eyedropper of the colour menus: a colour (`RRGGBB`) picked anywhere on the screen; null
   * when cancelled. Absent where the browser has none.
   */
  pickScreenColor?(): Promise<string | null>;
  /** Language of the keyboard typed with (`en-US`); null or absent: not known. */
  inputLanguage?(): Promise<string | null>;
  /** Sign-in redirects to the app (`bluedoc://auth?code=…&state=…`). */
  onAuthCallback?(handler: (url: string) => void): () => void;
}

/** Signer kinds of the "Ký số" dialog (ADR-0007). Web: `remote` only. */
export type SignerKind = 'file' | 'token' | 'remote';

/** Remote signing service of the generic JSON protocol (`docs/deploy/remote-signing.md`). */
export interface RemoteSignerConfig {
  url: string;
  credentialId?: string;
  accessToken?: string;
}

/** The signer chosen in the dialog. Secrets (PIN, password, token) are never stored. */
export type SignerChoice =
  | { kind: 'file'; fileName: string; fileBase64: string; password?: string }
  | { kind: 'token'; module: string; slot?: number; id?: string; pin: string }
  | ({ kind: 'remote' } & RemoteSignerConfig);

export interface SignRequest {
  signer: SignerChoice;
  /** RFC 3161 time-stamp authority (PAdES B-T / XAdES-T); empty = no time-stamp. */
  tsaUrl?: string;
  /** PDF only: `/Name`, `/Reason`, `/Location`. */
  name?: string;
  reason?: string;
  location?: string;
  documentName: string;
  /** OOXML: the signature signs this signature line (CORE-SIGLINE-001). */
  signatureLine?: SignatureLineSignRequest;
}

/** What signing a signature line adds (`bo_sign::ooxml::SignatureLineRequest`). */
export interface SignatureLineSignRequest {
  /** The line's GUID (`o:signatureline/@id`). */
  id: string;
  /** Typed name. */
  text?: string;
  /** Signer's picture (PNG / JPEG, base64). */
  imageBase64?: string;
  comments?: string;
  /** Pictures of the line as signed and as invalid (PNG, base64). */
  validImageBase64?: string;
  invalidImageBase64?: string;
}

/** A certificate on a USB token (PKCS#11). */
export interface TokenCertificate {
  slot: number;
  tokenLabel: string;
  tokenSerial: string;
  label: string;
  id: string;
  subject: string;
  issuer: string;
  notAfter: string;
}

/** `bo_sign::report` structures (JSON). */
export interface ChainProblemReport {
  code: string;
  subject: string | null;
  message: string;
}
export interface ChainSummary {
  trusted: boolean;
  path: string[];
  anchor: string | null;
  problems: ChainProblemReport[];
}
export interface SignatureSummary {
  signer: string;
  signingTime: string | null;
  coversWholeDocument: boolean;
  timestamp: { time: string; tsa: string; chain: ChainSummary } | null;
  chain: ChainSummary;
  validatedAt: string;
  /** OOXML: id of the signature line this signature signs. */
  signatureLine?: string;
}
/** One signed signature line, verified on its own (`bo_sign::report::SignatureLineStatus`). */
export interface SignatureLineStatus {
  id: string;
  valid: boolean;
  signer: string | null;
  text: string | null;
  error: string | null;
}
export interface SignatureReport {
  kind: 'pdf' | 'ooxml';
  signatures: SignatureSummary[];
  /** PDF document time-stamps (PAdES B-LTA); absent when there are none. */
  documentTimestamps?: {
    timestamp: { time: string; tsa: string; chain: ChainSummary };
    coversWholeDocument: boolean;
  }[];
  /** A signature is broken (document changed) or unreadable. */
  error: string | null;
  /** OOXML: the signatures of signature lines; absent when there are none. */
  signatureLines?: SignatureLineStatus[];
}

/** Defaults configured by the deployment. */
export interface SigningDefaults {
  remoteUrl?: string | null;
  tsaUrl?: string | null;
  pkcs11Module?: string | null;
}

/**
 * Digital signatures (desktop: native `bo-sign` via Tauri; web: WASM
 * two-phase signing + the remote service through `fetch`).
 */
export interface SigningService {
  readonly kinds: SignerKind[];
  defaults(): Promise<SigningDefaults>;
  /** Desktop only: certificates on the tokens of a PKCS#11 module. */
  listTokenCertificates?(module: string): Promise<TokenCertificate[]>;
  /** Signs a PDF or OOXML file; returns the signed file. */
  sign(bytes: Uint8Array, request: SignRequest): Promise<Uint8Array>;
  /** Verifies every signature against the configured trust anchors. */
  verify(bytes: Uint8Array): Promise<SignatureReport>;
}

/** Result of an update check (desktop auto-update, Tauri updater). */
export type UpdateStatus =
  /** This build has no updater (dev builds, web). */
  | { state: 'disabled' }
  /** No signing key / endpoint configured in the release config. */
  | { state: 'notConfigured' }
  | { state: 'upToDate'; current: string }
  | { state: 'available'; current: string; version: string; notes?: string; date?: string }
  | { state: 'failed'; message: string };

/** Application updates (desktop only). */
export interface UpdateService {
  check(): Promise<UpdateStatus>;
  /**
   * Downloads and verifies the announced update, asks every window about unsaved changes,
   * installs and restarts the app. `false`: a window stays open, nothing was installed.
   */
  install(): Promise<boolean>;
}

/**
 * Small per-user UI preferences (task pane layout and the panes left open, …): synchronous
 * key / value strings. A write that fails (storage full or blocked) is dropped silently.
 */
export interface PreferenceStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Everything platform-specific, in one object. */
export interface Platform {
  readonly kind: 'web' | 'desktop';
  files: FileAccess;
  storage: DocumentStorage;
  clipboard: ClipboardAccess;
  fonts: FontSource;
  print: PrintService;
  engine: EngineHost;
  auth: AuthSession;
  window: WindowManager;
  offline: OfflineCache;
  shell: ShellIntegration;
  /** Channel between windows (web: BroadcastChannel, desktop: Tauri events). */
  channel?(name: string): MessageBus;
  /** Per-user UI preferences (absent: the editors fall back to the browser's local storage). */
  preferences?: PreferenceStore;
  /** BlueSheet engine (absent in hosts that only embed BlueDoc). */
  sheet?: import('./sheet').SheetHost;
  /** Digital signatures (absent where not available). */
  signing?: SigningService;
  /** The organization's policy (signed in to a BlueOffice server); absent = no restriction. */
  policy?: OrganizationPolicy;
  /** "Check for updates" (desktop). */
  updates?: UpdateService;
  /** Video encoding (WebCodecs where the browser / webview has it). */
  video?: VideoEncoding;
  /** Other monitors for the audience screen (absent: a plain second window). */
  displays?: import('./slideShow').DisplayService;
  /** Mail-merge recipients from the host (SQL through the server); absent where none. */
  mergeData?: import('./mailMerge').MergeDataProvider;
  /** Sends merged e-mails (server or desktop); absent where none. */
  mail?: import('./mailMerge').MailProvider;
  /** Pictures from the web for the sheet `IMAGE` function (absent: not allowed). */
  images?: import('./remoteImages').RemoteImages;
  /** Version history of the open file (hosted sessions; CORE-VERSION-001). */
  versions?: import('./versions').VersionHistory;
  /** People to @mention in comments + their notifications (hosted sessions; CORE-COMMENT-001). */
  people?: import('./people').PeopleDirectory;
  /** Scheduled BlueScript runs of the open file (hosted sessions; CORE-SCRIPT-002). */
  scriptSchedules?: import('./scriptSchedules').ScriptSchedules;
  /** Text to speech for read aloud (absent where the platform cannot speak). */
  speech?: import('./speech').SpeechProvider;
  /** Translation (absent where none is configured; CORE-LANG-001). */
  translation?: import('./translation').TranslationProvider;
  /** Thesaurus, data loaded on first use (absent: none on this platform; CORE-THES-001). */
  thesaurus?: import('./thesaurus').ThesaurusProvider;
  /** Boundary datasets of map charts (absent: the bundled world only; CORE-CHART-006). */
  mapDatasets?: import('./mapDatasets').MapDatasetSource;
  /** BlueAI assistant (absent: none on this platform; off unless an administrator enabled it; CORE-AI-001). */
  ai?: import('./ai').AiProvider;
  /** Organisation add-in catalogue (absent or `list` → null: no add-ins; CORE-ADDIN-001). */
  addins?: import('./addins').AddinCatalog;
  /** Folders and web pages for Get & Transform data (SHEET-PQ-001; absent: files only). */
  dataSources?: import('./sheetQuery').QueryDataSources;
  /** Speech to text for dictation (absent where the platform cannot listen; CORE-LANG-002). */
  dictation?: import('./dictation').DictationProvider;
  /** Handwriting recognition for ink → text / math (absent: none here; CORE-INK-002). */
  handwriting?: import('./handwriting').HandwritingProvider;
  /** Holds the edits of a hosted file (absent: only this window has them). */
  edits?: import('./unsaved').EditKeeper;
  /** Microphone / camera recording (absent where the platform has none; SLIDE-REC-001). */
  media?: import('./mediaCapture').MediaCaptureService;
  /**
   * Phone remote and online presentation through the BlueOffice server (absent: no server;
   * SLIDE-REMOTE-001). Off unless the server has it turned on (`available()`).
   */
  remoteShow?: import('./remoteShow').ServerRemoteShow;
}

/** Page background fill effect (Fill Effects; VML `v:fill` of the page background, ECMA-376 Part 4 §19.1.2.5). */
export interface PageFill {
  kind: 'gradient' | 'gradientRadial' | 'tile' | 'pattern' | 'frame';
  color2?: { r: number; g: number; b: number } | null;
  color2Expr?: string | null;
  angle?: number;
  focus?: number;
  focusPosition?: [number, number];
  focusSize?: [number, number];
  stops?: [number, { r: number; g: number; b: number }][];
  method?: string | null;
  image?: string | null;
  title?: string | null;
  lockAspect?: boolean;
}
