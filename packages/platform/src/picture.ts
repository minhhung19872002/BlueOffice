/**
 * Picture tools shared by BlueDoc and BlueSlide (CORE-PIC-001): colour adjustments of a
 * picture's `a:blip` (ECMA-376 Part 1, §20.1.8), crop, compress, change, reset and SVG → shapes.
 * Mirrors `bo_model::picture::PictureFx` and `bo_engine::picture_tools`.
 */

/** §20.1.8.16 clrChange: pixels of `from` become `to` with opacity `alpha`. */
export interface ColorChange {
  /** `0xRRGGBB`. */
  from: number;
  /** `0xRRGGBB`. */
  to: number;
  /** Opacity of `to`, 1/1000 % (0 = transparent). */
  alpha: number;
}

/** Colour adjustments; percentages in 1/1000 % (100000 = 100 %). */
export interface PictureFx {
  /** §20.1.8.42 lum@bright. */
  bright?: number;
  /** §20.1.8.42 lum@contrast. */
  contrast?: number;
  /** Sharpen (> 0) or soften (< 0). */
  sharpen?: number;
  /** Saturation, 100000 = unchanged. */
  saturation?: number | null;
  /** [MS-ODRAWXML] a14:colorTemperature, kelvins; 6500 = unchanged. */
  temperature?: number | null;
  /** §20.1.8.34 grayscl. */
  grayscale?: boolean;
  /** §20.1.8.11 biLevel threshold. */
  bilevel?: number | null;
  /** §20.1.8.23 duotone: dark and light colour (`0xRRGGBB`). */
  duotone?: [number, number] | null;
  /** §20.1.8.16 clrChange. */
  colorChange?: ColorChange | null;
  /** §20.1.8.4 alphaModFix opacity. */
  alpha?: number | null;
}

/** "Compress pictures" settings. */
export interface CompressSpec {
  /** Target pixels per inch (absent keeps the resolution). */
  ppi?: number | null;
  /** Remove cropped areas. */
  dropCropped?: boolean;
  /** JPEG quality 1–100 for opaque pictures. */
  jpegQuality?: number | null;
  /** Every picture of the document instead of the selected ones. */
  all?: boolean;
}

/** What "Compress pictures" did. */
export interface CompressReport {
  pictures: number;
  before: number;
  after: number;
}

/** The selected picture (mirrors `bo_engine::picture_tools::PictureInfo`). */
export interface PictureInfo {
  fx: PictureFx;
  /** srcRect l, t, r, b (1/1000 %). */
  crop?: [number, number, number, number];
  /** Preset shape the picture is cropped to (`rect` = none). */
  shape: string;
  media: string;
  pixelWidth: number;
  pixelHeight: number;
  bytes: number;
  /** Displayed size (points). */
  width: number;
  height: number;
  /** Resolution as shown (pixels per inch). */
  ppi: number;
  /** Has an SVG version that can become shapes. */
  svg: boolean;
  /** Gallery previews (PNG base64), in request order. */
  previews?: string[];
  compressed?: CompressReport;
  /** The background can be removed (a raster picture, CORE-PIC-002). */
  removable?: boolean;
  /** Settings of the removed background, when it was removed. */
  removal?: RemovalSpec;
  /** Preview of the "Remove background" mode. */
  background?: BackgroundPreview;
}

/** A stroke of the background removal mode: points as fractions (0..1) of the picture. */
export interface BackgroundMark {
  /** "Mark areas to keep" (else "to remove"). */
  keep: boolean;
  points: [number, number][];
}

/**
 * Settings of a background removal (mirrors `bo_engine::picture_bg::RemovalSpec`); stored as
 * [MS-ODRAWXML] `a14:backgroundRemoval` next to the original picture (`a14:imgLayer`).
 */
// A type alias (not an interface): intersected into commands that must fit an index signature.
export type RemovalSpec = {
  /** Rectangle holding the subject: left, top, right, bottom fractions. */
  rect?: [number, number, number, number];
  marks?: BackgroundMark[];
  /** Starting estimate of a host segmentation provider (one byte per pixel, base64). */
  prior?: { width: number; height: number; data: string };
  /** Previews also return the working picture (`BackgroundPreview.source`). */
  source?: boolean;
};

/** Preview of the background removal: the reduced picture with the removal tinted. */
export interface BackgroundPreview {
  /** PNG base64. */
  image: string;
  width: number;
  height: number;
  /** Share kept, 1/1000 %. */
  kept: number;
  /** Segmentation time (ms; 0 in the browser, where the host measures it). */
  ms: number;
  source?: string;
}

/** Picture tools command (BlueDoc `EditCommand`, BlueSlide `SlideCommand`). */
export type PictureCommand =
  | { cmd: 'pictureInfo' | 'pictureFill' | 'pictureFit' | 'pictureToShapes' }
  | { cmd: 'picturePreviews'; presets: PictureFx[]; size?: number }
  /** `picture.previews`: the picture as it is, then with each artistic effect. */
  | { cmd: 'pictureArtisticPreviews'; size?: number }
  | { cmd: 'pictureFx'; fx: PictureFx }
  /** `keepFrame`: the frame stays, the picture is scaled and moved behind it. */
  | { cmd: 'pictureCrop'; crop: [number, number, number, number]; keepFrame?: boolean }
  | { cmd: 'pictureCropAspect'; ratio: string }
  | { cmd: 'pictureCropShape'; preset: string }
  | ({ cmd: 'pictureCompress' } & CompressSpec)
  | { cmd: 'pictureChange'; data: string; name?: string }
  | { cmd: 'pictureReset'; size?: boolean }
  | { cmd: 'pictureInsertSvg'; data: string; name?: string }
  | ({ cmd: 'pictureBackgroundPreview' | 'pictureRemoveBackground' } & RemovalSpec)
  /** Text wrapping (§20.4.2.8 inline, §20.4.2.15–20.4.2.20). */
  | { cmd: 'pictureWrap'; wrap: PictureWrap }
  /** Position gallery: in line, or square-wrapped at one of nine places of the margins. */
  | { cmd: 'picturePosition'; position: 'inline' | `${'t' | 'm' | 'b'}${'l' | 'c' | 'r'}` }
  /** Size of the picture, shape or group in points. */
  | { cmd: 'pictureSize'; width: number; height: number }
  /** Align a floating picture to the margin or (`page`) the page (§20.4.2.1 / §20.4.2.2). */
  | {
      cmd: 'pictureAlign';
      align: 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom';
      page?: boolean;
    }
  /** Artistic Effects: an [MS-ODRAWXML] effect name with its default amount, or `none`. */
  | { cmd: 'pictureArtistic'; name: string }
  /** Turn the picture clockwise by `degrees` (§20.1.7.6 xfrm rot). */
  | { cmd: 'pictureRotate'; degrees: number }
  | { cmd: 'pictureOrder'; order: 'forward' | 'front' | 'backward' | 'back' }
  | { cmd: 'pictureFlip'; axis: 'horizontal' | 'vertical' }
  /** Shape Format › Shape Fill: `RRGGBB` (§20.1.8.54 solidFill) or `none` (BlueDoc). */
  | { cmd: 'pictureShapeFill'; color: string }
  /** Shape Format › Shape Outline (§20.1.2.2.24 ln); what is left out stays (BlueDoc). */
  | { cmd: 'pictureShapeOutline'; color?: string; weight?: number; dash?: string }
  /** Shape Format › Change Shape: preset geometry (§20.1.9.18 prstGeom) (BlueDoc). */
  | { cmd: 'pictureShapePreset'; preset: string }
  /** Picture Border: `RRGGBB` or `none`, weight in points, preset dash (BlueDoc). */
  | { cmd: 'pictureBorder'; color?: string; weight?: number; dash?: string }
  /** Picture Effects: one effect kind set to a preset, or `none` to remove it (BlueDoc). */
  | {
      cmd: 'pictureEffect';
      kind: 'shadow' | 'reflection' | 'glow' | 'softEdge' | 'bevel' | 'rotation' | 'preset';
      preset: string;
    }
  /** Artistic Effects (a14 imgEffect name, or `none`) (BlueDoc). */
  | { cmd: 'pictureArtistic'; name: string }
  /** Picture Quick Styles gallery item (BlueDoc). */
  | { cmd: 'pictureQuickStyle'; index: number }
  /**
   * Shape Fill › Gradient (round 20, BlueDoc): a gallery variation (`light` / `dark`, index
   * 0–8), `none`, or explicit stops (§20.1.8.33 gradFill).
   */
  | {
      cmd: 'shapeGradient';
      variation?: 'light' | 'dark' | 'none';
      index?: number;
      kind?: 'linear' | 'circle' | 'rect' | 'shape';
      angle?: number;
      focus?: [number, number, number, number];
      stops?: { pos: number; color: string; alpha?: number }[];
    }
  /** Shape Fill › Picture / Texture: base64 picture, tiled or stretched (§20.1.8.14 blipFill). */
  /** Pattern fill (§20.1.8.47 pattFill). */
  | { cmd: 'shapePattern'; preset: string; fg: string; bg: string }
  | { cmd: 'shapePictureFill'; data: string; tile?: boolean; scale?: number; alpha?: number }
  /** Transparency of the fill and the line in percent (§20.1.2.3.1 alpha). */
  | { cmd: 'shapeTransparency'; fill?: number; line?: number }
  /** Shape Effects: as `pictureEffect`, on a shape. */
  | {
      cmd: 'shapeEffect';
      kind: 'shadow' | 'reflection' | 'glow' | 'softEdge' | 'bevel' | 'rotation' | 'preset';
      preset: string;
    }
  /** WordArt Styles › Text Fill: colour, `none`, or a two-colour gradient [from, to, angle]. */
  | { cmd: 'shapeTextFill'; color?: string; gradient?: [string, string, number] }
  /** WordArt Styles › Text Outline: colour or `none`, weight in points ([MS-DOCX] w14). */
  | { cmd: 'shapeTextOutline'; color?: string; weight?: number }
  /** WordArt Styles › Text Effects: shadow / reflection / glow preset, or `none`. */
  | { cmd: 'shapeTextEffect'; kind: 'shadow' | 'reflection' | 'glow' | 'none'; preset?: string }
  /** WordArt Styles gallery item. */
  | { cmd: 'wordArtStyle'; index: number }
  /** Text › Align Text: top, middle or bottom (§21.1.2.1.1 bodyPr anchor). */
  | { cmd: 'shapeTextAnchor'; anchor: 't' | 'ctr' | 'b' }
  /**
   * Round 21, Format Shape › Text Box: text insets left, top, right, bottom in points
   * (§21.1.2.1.1 bodyPr lIns / tIns / rIns / bIns). Effect presets of `pictureEffect` /
   * `shapeEffect` may also be `custom:key=value;…` settings from the Format panes (shadow:
   * inner, color, transparency, size, blur, angle, distance; reflection: transparency, size,
   * blur, distance; glow: size, color, transparency; bevel: type, width, height).
   */
  | { cmd: 'shapeTextInsets'; insets: [number, number, number, number] }
  | { cmd: 'shapeRotateWithShape'; on: boolean }
  /** Gives a shape without text an empty text body. */
  | { cmd: 'shapeAddText' }
  | {
      cmd: 'shapeTextLayout';
      vert?: 'horz' | 'vert' | 'vert270';
      autoFit?: boolean;
      wrap?: boolean;
    }
  | { cmd: 'shapeTextWarp'; preset: string }
  /**
   * Format Shape › Line: arrow heads (`null`: none), cap, join, compound type, gradient; what is
   * left out stays (§20.1.8.57 tailEnd, §20.1.8.38 headEnd, §20.1.2.2.24 ln).
   */
  | {
      cmd: 'shapeLineFormat';
      head?: LineEnd | null;
      tail?: LineEnd | null;
      cap?: 'rnd' | 'sq' | 'flat';
      join?: 'round' | 'bevel' | 'miter';
      compound?: 'sng' | 'dbl' | 'thickThin' | 'thinThick' | 'tri';
    }
  /** Layout dialog: any part of the position, wrapping and size, one undo step. */
  | ({ cmd: 'setDrawingLayout' } & Partial<Omit<DrawingLayout, 'original' | 'areasH' | 'areasV'>>)
  /** Several commands on the object at the selection as one undo step. */
  | { cmd: 'drawingSteps'; steps: import('./types').EditCommand[] }
  /** Queries (`DRAWING_QUERY_COMMANDS`): `drawingLayout`, `drawingPreview`, `textWarps`. */
  | { cmd: 'drawingLayout' }
  | { cmd: 'drawingPreview'; steps: import('./types').EditCommand[] }
  /** Query: the page with the caret after a paste (answers `drawingPreview`). */
  | { cmd: 'pastePreview'; paste: import('./types').EditCommand }
  | { cmd: 'textWarpPreviews' }
  /** Query: what the Format Shape pane shows. */
  | { cmd: 'shapeSettings' }
  /** Query: the object at the selection as a picture file. */
  | { cmd: 'objectPicture' }
  /** Set as Default Shape. */
  | { cmd: 'setShapeDefault' }
  /** Query: the preset patterns, and the one that fills the shape at the selection. */
  | { cmd: 'patternFills' }
  /** Query: the points of the object; with an `edit`, as they are after it. */
  | { cmd: 'drawingPoints'; of: DrawingPart; edit?: PointEdit }
  /** Edit Points / Edit Wrap Points: one change, one undo step. */
  | { cmd: 'editDrawingPoint'; of: DrawingPart; edit: PointEdit };

/** A gradient of a shape: positions and opacity in 1/1000 %, the angle in 1/60000 degree. */
export interface ShapeGradient {
  kind: string;
  angle: number;
  focus: [number, number, number, number];
  stops: { pos: number; color: number; alpha: number }[];
}

/** Fill, line, effects and text box of a shape (mirrors `bo_model::shape_style`). */
export interface ShapeSettings {
  /** `RRGGBB`; `null`: no fill. */
  fill: string | null;
  line: { color: string; weight: number; dash: string } | null;
  /** A line: neither fill nor text. */
  open: boolean;
  text: boolean;
  /** Left, top, right, bottom in points. */
  insets: [number, number, number, number];
  anchor: 't' | 'ctr' | 'b';
  /** Opacities in 1/1000 %, lengths in EMU, angles in 1/60000 degree. */
  style: {
    gradient?: ShapeGradient;
    picture?: { tile: boolean; alpha: number };
    pattern?: { preset: string; fg: number; bg: number };
    fillAlpha?: number;
    lineAlpha?: number;
    rotWithShape?: boolean;
    vert?: 'vert' | 'vert270';
    autoFit?: boolean;
    noWrap?: boolean;
    lineFormat?: {
      head?: LineEnd;
      tail?: LineEnd;
      cap: string;
      join: string;
      compound: string;
      gradient?: ShapeGradient;
    };
    effects?: {
      shadow?: {
        inner: boolean;
        blur: number;
        dist: number;
        dir: number;
        color: number;
        alpha: number;
        sx: number;
      };
      glow?: { rad: number; color: number; alpha: number };
      reflection?: { blur: number; stA: number; endPos: number; dist: number };
      softEdge?: number;
    };
  };
}

/** The outline of a shape, or the polygon the text wraps around (§20.4.2.16). */
export type DrawingPart = 'outline' | 'wrap';
/** One change of the points of an outline, page points (`bo_engine::point_edit`, as on slides). */
export type PointEdit = import('./types').SlidePointEdit;
export type PointKind = import('./types').SlidePointType;
/** Points of the object at the selection on its page. */
export interface DrawingPoints {
  page: number;
  paths: import('./types').SlideFreeformInfo['paths'];
}

/** An arrow head of a line; width and length `sm`, `med` (default) or `lg`. */
export interface LineEnd {
  kind: 'triangle' | 'arrow' | 'stealth' | 'oval' | 'diamond';
  w?: 'sm' | 'med' | 'lg';
  len?: 'sm' | 'med' | 'lg';
}

/** Answer of `patternFills` (mirrors `bo_engine::doc_shapestyle`). */
export interface PatternFills {
  /** Presets (§20.1.10.51) with their 8 × 8 pixels: rows, bit 7 the left pixel. */
  patterns: { preset: string; tile: number[] }[];
  /** The pattern of the shape, `RRGGBB` colours. */
  fill: { preset: string; fg: string; bg: string } | null;
}

/** One axis of an object's position (§20.4.2.10 positionH, §20.4.2.11 positionV). */
export interface DrawingAxis {
  relative: string;
  /** An alignment; without one the offset (points) counts. */
  align?: string;
  offset: number;
  /** Percent of the page or margin `relative` names, instead of the offset. */
  percent?: number;
}

/** A side in percent of the page, the text area or a margin ([MS-DOCX] `wp14:sizeRelH`). */
export interface DrawingShare {
  relative: string;
  percent: number;
}

/** Layout of the object at the selection (mirrors `bo_engine::doc_drawing_layout`). */
export interface DrawingLayout {
  wrap: PictureWrap;
  wrapText: 'bothSides' | 'left' | 'right' | 'largest';
  /** Distance from the text in points: top, bottom, left, right. */
  dist: [number, number, number, number];
  /** Absent in line with the text. */
  horizontal?: DrawingAxis;
  vertical?: DrawingAxis;
  moveWithText: boolean;
  locked: boolean;
  overlap: boolean;
  inCell: boolean;
  width: number;
  height: number;
  /** The side in percent, when it follows the page. */
  relativeWidth?: DrawingShare;
  relativeHeight?: DrawingShare;
  lockAspect: boolean;
  /** Start and size (points) of the areas of the page a percentage can be of. */
  areasH: Record<string, [number, number]>;
  areasV: Record<string, [number, number]>;
  /** Degrees clockwise; absent for a group. */
  rotation?: number;
  /** A picture's own size, points. */
  original?: [number, number];
}

/** The page around the object after the previewed commands: a box in points and its picture. */
export interface DrawingPreview {
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
  svg: string;
}

/** A drawing object of a document (mirrors `bo_engine::doc_objects::DocObject`). */
export interface DocObject {
  kind: 'picture' | 'shape' | 'textBox' | 'embedded' | 'group' | 'ink' | 'canvas';
  /** Number among the objects of its kind (from 1). */
  number: number;
  /** Name given to it; empty without one. */
  name: string;
  /** Hidden: not drawn, and text does not wrap around it. */
  hidden: boolean;
  /** Alternative text. */
  alt: string;
  /** Floating, so its layer can change. */
  floating: boolean;
  /** The selection that covers it. */
  selection: { anchor: { p: number; o: number }; focus: { p: number; o: number } };
  selected: boolean;
  /** Where it is shown (points of its page); absent when it is not drawn. */
  frame?: { page: number; x: number; y: number; w: number; h: number };
  /** Drawing order: a higher one lies on top; negative behind the text. */
  layer?: number;
}

/** Text wrapping of a picture (Wrap Text menu). */
export type PictureWrap =
  'inline' | 'square' | 'tight' | 'through' | 'topAndBottom' | 'behind' | 'inFront';
