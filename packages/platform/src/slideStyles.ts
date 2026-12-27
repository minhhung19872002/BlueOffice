/**
 * Ready-made looks of BlueSlide (`bo_engine::slide_edit::style_cmds`): Quick Styles of shapes,
 * WordArt, theme effects, Reset and text to SmartArt.
 */
import type { PageDisplayList } from './types';
import type {
  SlidePaintCommand,
  SlidePaintEffect,
  SlidePaintFill,
  SlidePaintLine,
  SlidePaintTextBox,
} from './slidePaint';
import type {
  SlideRect,
  SlideSmartArtColors,
  SlideSmartArtLayout,
  SlideSmartArtStyle,
} from './types';

export type SlideStyleCommand =
  | SlidePaintCommand
  /** The galleries in the current slide's theme → `styleGallery` (nothing changes). */
  | { cmd: 'styleGallery' }
  /** Shape style `style` of the gallery for the selected shapes. */
  | { cmd: 'quickStyle'; style: number }
  /** Another preset outline for the selected shapes and pictures. */
  | { cmd: 'changeShape'; preset: string }
  /** Effect set `id` for the theme of the current slide (`all`: of every master). */
  | { cmd: 'themeEffects'; id: string; all?: boolean }
  /** A new WordArt in the middle of the slide or in `rect`. */
  | { cmd: 'insertWordArt'; style: number; text: string; rect?: SlideRect }
  /** WordArt style for the text of the selected shapes; without `style` it is cleared. */
  | { cmd: 'wordArtStyle'; style?: number }
  /** Placeholders of `slides` (default: the current one) back to their layout. */
  | { cmd: 'resetSlide'; slides?: number[] }
  /** The selected shape's text as a SmartArt in its place. */
  | {
      cmd: 'textToSmartArt';
      layout: SlideSmartArtLayout;
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
    }
  /** The selected pictures as a SmartArt in their place, an entry for each. */
  | {
      cmd: 'picturesToSmartArt';
      layout: SlideSmartArtLayout;
      colors?: SlideSmartArtColors;
      style?: SlideSmartArtStyle;
    }
  /** The typefaces of the deck → `fontsUsed` (nothing changes). */
  | { cmd: 'fontsUsed' }
  /** One typeface for another in the whole deck. */
  | { cmd: 'replaceFont'; from: string; to: string }
  /** What the Format Shape pane shows of the first selected shape → `shapeFormat` (nothing changes). */
  | { cmd: 'shapeFormat' }
  | { cmd: 'setShapeBox'; box: SlideShapeBox }
  /** The selected objects, clockwise about their own centre. */
  | { cmd: 'turnShapes'; degrees: number }
  /** Left to right, else top to bottom. */
  | { cmd: 'flipShapes'; horizontal: boolean }
  /** Name, alternative text and visibility of any object of the slide. */
  | {
      cmd: 'setShapeProps';
      id: number;
      name?: string;
      descr?: string;
      hidden?: boolean;
      decorative?: boolean;
    };

/** Box of a shape before its rotation: points from the slide's corner, degrees clockwise. */
export interface SlideShapeBox {
  x: number;
  y: number;
  w: number;
  h: number;
  rot: number;
}

/** Answer of `shapeFormat`: what the Format Shape pane shows of the first selected shape. */
export interface SlideShapeFormat {
  id: number;
  box: SlideShapeBox;
  fill: SlidePaintFill;
  line: SlidePaintLine;
  effects: SlidePaintEffect[];
  /** Of its text; `null`: it has none. */
  text: { fill: SlidePaintFill; line: SlidePaintLine } | null;
  textBox: SlidePaintTextBox | null;
  /** ST_PresetCameraType. */
  rotation3d: string | null;
  threeD: import('./slidePaint').SlideThreeD;
  /** Effects, 3-D look and camera of its text. */
  textEffects: SlidePaintEffect[];
  textThreeD: import('./slidePaint').SlideThreeD;
  textRotation3d: string | null;
  /** A table: `text` is that of its cells. */
  table: boolean;
  fillable: boolean;
  lineable: boolean;
  lockAspect: boolean;
  /** Alternative text. */
  descr: string;
  /** It needs none. */
  decorative: boolean;
  /** Mirrored left to right, top to bottom. */
  flip: [boolean, boolean];
  /** A picture: width and height in its file, without the parts cropped away. */
  original?: [number, number];
}

/** How the prompt of an empty placeholder is written. Lengths are points. */
export interface SlidePromptLook {
  font: string | null;
  size: number;
  bold: boolean;
  italic: boolean;
  /** `RRGGBB`. */
  color: string | null;
  align: import('./types').SlideAlign;
  /** ST_TextAnchoringType: `t`, `ctr` or `b`. */
  anchor: string;
  bullet: boolean;
  /** Left, top, right, bottom. */
  insets: [number, number, number, number];
}

/** What a gallery tile looks like. Colours are `#rrggbbaa`, lengths points. */
export interface SlideLook {
  /** Nothing, one colour, or the ends of a gradient. */
  fill: string[];
  /** The gradient runs from left to right (else top to bottom). */
  across?: boolean;
  line?: string;
  lineWidth: number;
  text?: string;
  /** Right, down, blur, colour. */
  shadow?: [number, number, number, string];
  /** Radius, colour. */
  glow?: [number, string];
  /** The shadow falls inside. */
  inset?: boolean;
  reflection?: boolean;
}

/** Answer of `styleGallery` and `themeEffects`. */
export interface SlideStyleGallery {
  /** Shape styles, row by row; the rows after `themeRows` are presets. */
  quick: SlideLook[];
  columns: number;
  themeRows: number;
  wordArt: SlideLook[];
  /** Effect sets of the theme: their moderate and intense effect. */
  effects: { id: string; looks: [SlideLook, SlideLook] }[];
  /** The set the theme uses; `null`: effects of its own. */
  effect: string | null;
}

/** A layout as the Layout and New Slide galleries show it (answer of `layoutPreviews`). */
export interface SlideLayoutPreview {
  index: number;
  /** The current slide has it. */
  used?: boolean;
  /** An empty slide of the layout. */
  page: PageDisplayList;
  /** Its placeholders: ST_PlaceholderType, and left, top, width, height as parts of the slide. */
  boxes: { kind?: string; rect: [number, number, number, number] }[];
}
