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

/** A bevel; `none`: there is none. Points. */
export interface SlideThreeDBevel {
  preset: string;
  width: number;
  height: number;
}

/** Depth or contour: points, and a colour unless it is automatic. */
export interface SlideThreeDEdge {
  color?: SlidePaintColor | null;
  size: number;
}

/** The 3-D look of a shape (ECMA-376 Part 1, §20.1.5). */
export interface SlideThreeD {
  top: SlideThreeDBevel;
  bottom: SlideThreeDBevel;
  depth: SlideThreeDEdge;
  contour: SlideThreeDEdge;
  /** ST_PresetMaterialType. */
  material: string;
  /** ST_LightRigType. */
  light: string;
  lightAngle: number;
  /** Degrees. */
  x: number;
  y: number;
  z: number;
  /** Field of view, degrees; `null` (0 in a command): parallel. */
  perspective: number | null;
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
      /** Leaning on the ground or behind: height in %, lean in degrees, where it stands. */
      perspective?: { height: number; skew: number; align: string };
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
  /** How the layouts look → `layoutPreviews` (nothing changes). */
  | { cmd: 'layoutPreviews' }
  | { cmd: 'setShapeFill'; fill: SlidePaintFill }
  /** Fields left out stay as they are. */
  | { cmd: 'setShapeLine'; line: Partial<SlidePaintLine> }
  | { cmd: 'setShapeEffect'; effect: SlidePaintEffect }
  | { cmd: 'clearShapeEffect'; effect: SlidePaintEffect['kind'] }
  | { cmd: 'setTextPaint'; fill?: SlidePaintFill; line?: Partial<SlidePaintLine> }
  /** Shadow, reflection or glow of the text: of the selected cells, or of the selected shapes. */
  | { cmd: 'setTextEffect'; effect: SlidePaintEffect }
  | { cmd: 'clearTextEffect'; effect: SlidePaintEffect['kind'] }
  /** 3-D look of the text of the selected shapes; what is left out stays. */
  | { cmd: 'setTextThreeD'; to: Partial<SlideThreeD> }
  | { cmd: 'resetTextThreeD'; rotation?: boolean }
  /** ST_PresetCameraType; without one the text is seen from the front. */
  | { cmd: 'setTextCamera'; preset?: string }
  /** Effects and 3-D look of the selected shapes, in place of those they have. */
  | {
      cmd: 'setShapeLook';
      effects?: SlidePaintEffect[];
      threeD?: Partial<SlideThreeD>;
      camera?: string;
    }
  | { cmd: 'setTextBox'; to: Partial<SlidePaintTextBox> }
  /** → `backgroundFormat` (nothing changes). */
  | { cmd: 'backgroundFormat' }
  | { cmd: 'setBackgroundPaint'; fill: SlidePaintFill; all?: boolean }
  /** → `textures` (nothing changes). */
  | { cmd: 'textures' }
  | { cmd: 'setLockAspect'; on: boolean }
  /** 3-D look of the selected shapes; what is left out stays. */
  | { cmd: 'setThreeD'; to: Partial<SlideThreeD> }
  /** Flat again; `rotation`: only the angles and the perspective. */
  | { cmd: 'resetThreeD'; rotation?: boolean }
  /** The selected object into the empty placeholder `id`. */
  | { cmd: 'fillPlaceholder'; id: number };
