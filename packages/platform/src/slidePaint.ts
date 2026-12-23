/**
 * Fill, outline, effects and text box of shapes (`bo_engine::slide_edit::shape_paint`): what the
 * Format Shape pane reads and sets. Lengths are points, angles degrees, transparency %.
 */

/** `RRGGBB`, or a theme colour (`accent1`, …) made lighter or darker. */
export interface SlidePaintColor {
  /** In an answer always the colour as drawn. */
  rgb: string;
  scheme?: string;
  /** Luminance kept and added, %. */
  lumMod?: number;
  lumOff?: number;
  transparency: number;
}

export interface SlidePaintStop {
  /** %. */
  pos: number;
  color: SlidePaintColor;
}

export interface SlidePaintTile {
  tx: number;
  ty: number;
  /** %. */
  sx: number;
  sy: number;
  algn: 'tl' | 't' | 'tr' | 'l' | 'ctr' | 'r' | 'bl' | 'b' | 'br';
  flip: 'none' | 'x' | 'y' | 'xy';
}

export type SlidePaintFill =
  | { kind: 'none' }
  | { kind: 'solid'; color: SlidePaintColor }
  | {
      kind: 'gradient';
      /** 2 to 10. */
      stops: SlidePaintStop[];
      /** Left out: linear. */
      path?: 'circle' | 'rect' | 'shape';
      angle: number;
      rotate: boolean;
    }
  | { kind: 'pattern'; preset: string; fg: SlidePaintColor; bg: SlidePaintColor }
  | {
      kind: 'picture';
      /** Base64; left out in an answer, and to keep the shape's picture. */
      data?: string;
      tile?: SlidePaintTile;
      /** Left, top, right, bottom, %. */
      offsets: [number, number, number, number];
      transparency: number;
      rotate: boolean;
    }
  /** The group's fill (answers only). */
  | { kind: 'group' };

export interface SlidePaintArrow {
  kind: 'none' | 'triangle' | 'arrow' | 'stealth' | 'diamond' | 'oval';
  w: 'sm' | 'med' | 'lg';
  len: 'sm' | 'med' | 'lg';
}

export interface SlidePaintLine {
  /** None, solid or gradient. */
  fill: SlidePaintFill;
  width: number;
  /** ST_CompoundLine. */
  compound: 'sng' | 'dbl' | 'thickThin' | 'thinThick' | 'tri';
  /** ST_PresetLineDashVal. */
  dash: string;
  cap: 'flat' | 'sq' | 'rnd';
  join: 'round' | 'bevel' | 'miter';
  head: SlidePaintArrow;
  tail: SlidePaintArrow;
}

export type SlidePaintEffect =
  | {
      kind: 'shadow';
      /** Inside the shape; `size` means nothing then. */
      inner?: boolean;
      color: SlidePaintColor;
      /** % of the shape. */
      size: number;
      blur: number;
      angle: number;
      distance: number;
    }
  | { kind: 'reflection'; transparency: number; size: number; blur: number; distance: number }
  | { kind: 'glow'; color: SlidePaintColor; size: number }
  | { kind: 'softEdge'; size: number };

export interface SlidePaintTextBox {
  anchor: 't' | 'ctr' | 'b';
  vert: string;
  autofit: 'none' | 'shrink' | 'resize';
  /** Left, top, right, bottom. */
  insets: [number, number, number, number];
  wrap: boolean;
  columns: number;
  columnGap: number;
}

/** Answer of `paintPalette`. */
export interface SlidePaintPalette {
  /** The theme's ten colours, each followed by its five variants. */
  theme: { colors: SlidePaintColor[] }[];
  /** Preset patterns: 8 × 8 pixels, bit 7 of a row on the left. */
  patterns: { preset: string; tile: number[] }[];
}

/** Answer of `backgroundFormat`. */
export interface SlideBackgroundFormat {
  fill: SlidePaintFill;
  /** The slide's own, not its layout's or master's. */
  own: boolean;
}

/** A texture of the fill pickers. */
export interface SlideTexture {
  id: string;
  /** Base64. */
  png: string;
}

export type SlidePaintCommand =
  /** Colours and patterns of the pickers → `paintPalette` (nothing changes). */
  | { cmd: 'paintPalette' }
  | { cmd: 'setShapeFill'; fill: SlidePaintFill }
  /** Fields left out stay as they are. */
  | { cmd: 'setShapeLine'; line: Partial<SlidePaintLine> }
  | { cmd: 'setShapeEffect'; effect: SlidePaintEffect }
  | { cmd: 'clearShapeEffect'; effect: SlidePaintEffect['kind'] }
  | { cmd: 'setTextPaint'; fill?: SlidePaintFill; line?: Partial<SlidePaintLine> }
  | { cmd: 'setTextBox'; to: Partial<SlidePaintTextBox> }
  /** → `backgroundFormat` (nothing changes). */
  | { cmd: 'backgroundFormat' }
  | { cmd: 'setBackgroundPaint'; fill: SlidePaintFill; all?: boolean }
  /** → `textures` (nothing changes). */
  | { cmd: 'textures' }
  | { cmd: 'setLockAspect'; on: boolean }
  /** The selected object into the empty placeholder `id`. */
  | { cmd: 'fillPlaceholder'; id: number };
