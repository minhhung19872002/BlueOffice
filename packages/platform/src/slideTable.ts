/**
 * Table Design and Table Layout (`bo_engine::slide_edit::table_cmds`), bullets and numbering
 * (`bo_engine::slide_edit::bullets`) of BlueSlide. Lengths are points.
 */
import type {
  SlidePaintColor,
  SlidePaintEffect,
  SlidePaintFill,
  SlidePaintLine,
} from './slidePaint';

/** Pen of the table borders. */
export interface SlideTablePen {
  color: SlidePaintColor;
  width: number;
  /** ST_PresetLineDashVal; left out: solid. */
  dash?: string;
}

export type SlideTableBorder =
  | 'all'
  | 'outside'
  | 'inside'
  | 'insideH'
  | 'insideV'
  | 'top'
  | 'bottom'
  | 'left'
  | 'right'
  | 'diagDown'
  | 'diagUp'
  | 'none';

/** ST_TextVerticalType of a table cell. */
export type SlideCellVert = 'horz' | 'vert' | 'vert270' | 'wordArtVert';

/** The selected table; a value is left out when the selected cells differ. */
export interface SlideTableFormat {
  id: number;
  /** Rows and columns. */
  size: [number, number];
  /** GUID of its style. */
  style?: string;
  firstRow: boolean;
  lastRow: boolean;
  firstCol: boolean;
  lastCol: boolean;
  bandRow: boolean;
  bandCol: boolean;
  rowHeight?: number;
  colWidth?: number;
  height: number;
  width: number;
  lockAspect: boolean;
  anchor?: 't' | 'ctr' | 'b';
  vert?: string;
  /** Left, top, right, bottom. */
  margins?: [number, number, number, number];
  canMerge: boolean;
  /** Rows and columns of the selected cells, merged ones counted once. */
  picked: [number, number];
  effects: SlidePaintEffect[];
  /** Bevel of the first selected cell. */
  bevel?: string;
}

/** Lines of a table of the slide. */
export interface SlideTableGrid {
  id: number;
  /** Left and top, slide points. */
  at: [number, number];
  cols: number[];
  rows: number[];
  /** Edges without a border, from the corner of the table. */
  plain: [number, number, number, number][];
}

export interface SlideTableStyle {
  id: string;
  /** `custom`: defined by the deck. */
  group: 'custom' | 'document' | 'light' | 'medium' | 'dark';
  /** `plain`, `grid`, `themed1`, …, `dark2`; empty for a style of the deck. */
  look: string;
  /** 1 to 6; 0: the text colour. */
  accent: number;
  /** Name the deck gives it. */
  name: string;
  /** Drawing, 71 × 51. */
  svg: string;
}

export type SlideTableCommand =
  /** → `tableStyles` (nothing changes). */
  | { cmd: 'tableStyles' }
  /** Without `id` the table is cleared; `keep`: shading and borders of cells stay. */
  | { cmd: 'setTableStyleId'; id?: string; keep?: boolean }
  | {
      cmd: 'tableOptions';
      firstRow?: boolean;
      lastRow?: boolean;
      firstCol?: boolean;
      lastCol?: boolean;
      bandRow?: boolean;
      bandCol?: boolean;
    }
  /** Without `fill`: the style's. */
  | { cmd: 'tableCellFill' | 'tableBackground'; fill?: SlidePaintFill }
  /** Without `pen` the borders are taken away. */
  | { cmd: 'tableBorders'; which: SlideTableBorder; pen?: SlideTablePen }
  | {
      cmd: 'tableCells';
      anchor?: 't' | 'ctr' | 'b';
      vert?: SlideCellVert;
      margins?: [number, number, number, number];
    }
  | { cmd: 'tableCellSize' | 'tableSize'; height?: number; width?: number }
  | { cmd: 'tableDistribute'; rows: boolean }
  /** The line after column (row) `index`. */
  /** `outer`: the left or upper border (`index` 0); the opposite one stays. */
  | {
      cmd: 'tableMoveLine';
      id: number;
      column: boolean;
      index: number;
      by: number;
      outer?: boolean;
    }
  | { cmd: 'tableFitColumn'; id: number; index: number }
  | { cmd: 'tableSplitCells'; rows: number; cols: number }
  | { cmd: 'tableEraseLine'; id: number; column: boolean; index: number; at: number }
  /** A stroke of the pen between two points of the slide. */
  | {
      cmd: 'tableDraw';
      id: number;
      from: [number, number];
      to: [number, number];
      pen: SlideTablePen;
    }
  /** ST_BevelPresetType of the selected cells; without one it is taken away. */
  | { cmd: 'tableCellBevel'; preset?: string }
  | { cmd: 'tableEffect'; effect?: SlidePaintEffect; clear?: 'shadow' | 'reflection' }
  /** Without `style` the WordArt look is cleared. */
  | { cmd: 'tableWordArt'; style?: number }
  | { cmd: 'tableTextPaint'; fill?: SlidePaintFill; line?: Partial<SlidePaintLine> }
  | { cmd: 'tableSelectPart'; what: 'table' | 'column' | 'row' };

/** Bullet of paragraphs; in a command what is left out stays. */
export interface SlideBulletFormat {
  kind?: 'none' | 'char' | 'number' | 'picture';
  char?: string;
  /** Typeface of the character; empty: that of the text. */
  font?: string;
  /** ST_TextAutonumberScheme. */
  scheme?: string;
  startAt?: number;
  /** Base64 (commands only). */
  picture?: string;
  /** % of the text. */
  size?: number;
  color?: SlidePaintColor;
  /** The colour of the text. */
  textColor?: boolean;
}
