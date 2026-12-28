/**
 * BlueSlide masters, layouts, themes and slide size (SLIDE-MASTER-001): the
 * commands of `bo_engine::slide_edit::master` and their results. Sizes are in
 * EMU (ECMA-376 Part 1, §20.1.10.16), placeholder boxes in slide points.
 */

import type { SlidePaintFill } from './slidePaint';

/** Placeholder kinds a layout can receive (§19.7.10 ST_PlaceholderType). */
export type SlidePlaceholderKind =
  'content' | 'text' | 'picture' | 'chart' | 'table' | 'diagram' | 'media' | 'onlineImage';

export const SLIDE_PLACEHOLDER_KINDS: SlidePlaceholderKind[] = [
  'content',
  'text',
  'picture',
  'chart',
  'table',
  'diagram',
  'media',
  'onlineImage',
];

/** `scale`: fill the new size (may extend past it) · `fit`: keep everything visible. */
export type SlideSizeMode = 'scale' | 'fit';

export type SlideMasterCommand =
  | { cmd: 'masterView'; on: boolean }
  | { cmd: 'insertLayout'; name: string }
  | { cmd: 'duplicateLayout'; name?: string }
  | { cmd: 'renameMasterItem'; name: string }
  | { cmd: 'deleteMasterItem' }
  | { cmd: 'preserveMaster'; on: boolean }
  | {
      cmd: 'insertPlaceholder';
      kind: SlidePlaceholderKind;
      rect?: { x: number; y: number; w: number; h: number };
    }
  | { cmd: 'layoutElements'; title?: boolean; footers?: boolean }
  /** The current master has exactly these placeholders. */
  | ({ cmd: 'masterElements' } & Partial<SlideMasterElements>)
  | { cmd: 'hideBackgroundGraphics'; hide: boolean }
  | { cmd: 'setBackground'; color?: string; all?: boolean }
  | {
      cmd: 'setBackgroundFill';
      kind: 'gradient' | 'pattern';
      colors?: string[];
      angle?: number;
      preset?: string;
      all?: boolean;
    }
  /** Gradient with explicit stops (`pos` / `transparency` in %); `path` for radial-like fills. */
  | {
      cmd: 'setBackgroundGradient';
      stops: { pos: number; color: string; transparency?: number }[];
      path?: 'linear' | 'circle' | 'rect' | 'shape';
      angle?: number;
      /** Fill-to rectangle l, t, r, b in %. */
      focus?: [number, number, number, number];
      rotate?: boolean;
      all?: boolean;
    }
  /** One of the theme's twelve background styles; left out `slides`: every slide of the master. */
  | { cmd: 'setBackgroundStyle'; style: number; slides?: number[] }
  /** Picture / texture background; `data` (base64) omitted keeps the current picture. */
  | {
      cmd: 'setBackgroundPicture';
      data?: string;
      tile?: {
        tx?: number;
        ty?: number;
        sx?: number;
        sy?: number;
        algn?: 'tl' | 't' | 'tr' | 'l' | 'ctr' | 'r' | 'bl' | 'b' | 'br';
        flip?: 'none' | 'x' | 'y' | 'xy';
      };
      /** Stretch insets l, t, r, b in %. */
      offsets?: [number, number, number, number];
      transparency?: number;
      rotate?: boolean;
      all?: boolean;
    }
  | {
      cmd: 'masterTextStyle';
      style: 'title' | 'body' | 'other';
      level?: number;
      font?: string;
      size?: number;
      bold?: boolean;
      italic?: boolean;
      color?: string;
    }
  | { cmd: 'addMaster'; name: string }
  /** `file`: a `.thmx` / `.pptx` in base64. */
  | { cmd: 'applyTheme'; builtin?: string; file?: string; all?: boolean }
  /** `ground`: which theme colours are background and text (`design.grounds`). */
  | { cmd: 'themeVariant'; colors?: string; fonts?: string; ground?: string; all?: boolean }
  /** Colours (twelve, `RRGGBB`) and / or fonts (heading, body) of one's own. */
  | {
      cmd: 'setThemeParts';
      colors?: string[];
      fonts?: [string, string];
      name: string;
      all?: boolean;
    }
  /** Takes a colour set out of the list the deck keeps. */
  | { cmd: 'forgetThemeColors'; name: string }
  /** The theme of another master of the deck. */
  | { cmd: 'applyDeckTheme'; master: number }
  | {
      cmd: 'setSlideSize';
      cx: number;
      cy: number;
      kind?: string;
      mode: SlideSizeMode;
      /** Number of the first slide, 0 – 9999. */
      firstNumber?: number;
      /** Notes, handouts and outline lie on their long side. */
      notesLandscape?: boolean;
    }
  | { cmd: 'applyLayout'; layout: number; slides?: number[] };

/** A built-in theme or variant (preview colours `RRGGBB`, heading / body typefaces). */
export interface SlideDesignChoice {
  id: string;
  colors: string[];
  fonts: [string, string] | null;
  /** The colour set a variant brings. */
  colorSet?: string;
  /** Background of a theme's slides, from top to bottom (`RRGGBB`). */
  background?: [string, string];
  /** Shapes on a theme's title slide; boxes in percent of the slide, `to`: a gradient's end. */
  decor?: {
    round: boolean;
    /** The preset of any other shape. */
    shape?: string;
    rect: [number, number, number, number];
    color: string;
    to?: string;
    opacity: number;
  }[];
}

/** A colour set by name: twelve colours in schema order. */
export interface SlideNamedColors {
  name: string;
  colors: string[];
}

/** A theme of the deck, as the gallery shows it. */
export interface SlideDeckTheme extends Pick<
  SlideDesignChoice,
  'colors' | 'fonts' | 'background' | 'decor'
> {
  /** The first master that has it. */
  master: number;
  name: string;
}

/** A tile of the Background Styles gallery. */
export interface SlideBackgroundStyle {
  /** 1 to 12. */
  id: number;
  /** Colour of the sample text, `RRGGBB`. */
  text: string;
  fill: SlidePaintFill;
}

export interface SlideDesignInfo {
  cx: number;
  cy: number;
  sizeKind: string | null;
  /** Number of the first slide. */
  firstNumber?: number;
  notesLandscape?: boolean;
  theme: string | null;
  colors: string;
  fonts: string;
  /** Masters and their layouts (normal view). */
  masters: {
    index: number;
    name: string;
    theme: string | null;
    layouts: { index: number; name: string }[];
  }[];
  themes: SlideDesignChoice[];
  colorVariants: SlideDesignChoice[];
  fontVariants: SlideDesignChoice[];
  /** Variants of the theme: background, text, four accents. */
  grounds?: SlideDesignChoice[];
  /** The one shown. */
  ground?: string;
  /** The themes of the masters. */
  deckThemes?: SlideDeckTheme[];
  /** The twelve colours of the current theme. */
  scheme?: string[];
  /** Its heading and body typefaces. */
  fontPair?: [string, string];
  /** Colour sets kept in the deck. */
  customColors?: SlideNamedColors[];
  /** The background styles of the theme, row by row. */
  backgroundStyles?: SlideBackgroundStyle[];
  /** The one the current slide shows. */
  backgroundStyle?: number;
  /** `saveThemeFile`: the theme as a `.thmx` file, base64. */
  themeFile?: string;
}

/** Which placeholders a slide master has. */
export interface SlideMasterElements {
  title: boolean;
  body: boolean;
  date: boolean;
  footer: boolean;
  number: boolean;
}

/** One entry of the master view's slide pane. */
export interface SlideMasterItem {
  kind: 'master' | 'layout';
  name: string;
  master: number;
  uses: number;
  preserved: boolean;
  hideGraphics: boolean;
  title: boolean;
  footers: boolean;
  /** Of a master. */
  elements?: SlideMasterElements;
}

export interface SlideMasterViewInfo {
  items: SlideMasterItem[];
}

/** Slide sizes in EMU (§19.2.1.39 sldSz; 914 400 EMU = 1 inch). */
export const SLIDE_SIZES = {
  standard: { cx: 9_144_000, cy: 6_858_000, kind: 'screen4x3' },
  widescreen: { cx: 12_192_000, cy: 6_858_000, kind: undefined },
} as const;

/** ST_SlideSizeCoordinate range (§19.2.1.39), EMU. */
export const SLIDE_SIZE_MIN = 914_400;
export const SLIDE_SIZE_MAX = 51_206_400;
