/**
 * Colours of the shared colour picker: theme colours with their lighter and darker variants,
 * standard colours, names, and the ways the file formats write a variant.
 */

/** The ten theme colours a picker offers, in the order of its columns (DrawingML clrMap names). */
export const THEME_SLOTS = [
  'bg1',
  'tx1',
  'bg2',
  'tx2',
  'accent1',
  'accent2',
  'accent3',
  'accent4',
  'accent5',
  'accent6',
] as const;
export type ThemeSlot = (typeof THEME_SLOTS)[number];

/** The present colours (`RRGGBB`) of a document's theme. */
export type ThemeColors = Readonly<Record<ThemeSlot, string>>;

/** A colour chosen in the picker. */
export interface PickedColor {
  /** `RRGGBB`, as drawn. */
  rgb: string;
  /** The theme colour it comes from; absent for a fixed colour. */
  slot?: ThemeSlot;
  /** Percent lighter (above 0) or darker (below 0) than the theme colour. */
  lum?: number;
}

export type Rgb = readonly [number, number, number];
/** Hue, saturation and lightness, each 0 to 1. */
export type Hsl = readonly [number, number, number];

export const toRgb = (hex: string): Rgb => {
  const v = Number.parseInt(hex.slice(0, 6), 16) || 0;
  return [v >> 16, (v >> 8) & 255, v & 255];
};

export const toHex = (c: Rgb): string =>
  c
    .map((v) =>
      Math.min(255, Math.max(0, Math.round(v)))
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')
    .toUpperCase();

/** `RRGGBB` of a typed code (`#1d4f91`, `1D4F91`, `#abc`); null when it is not one. */
export function parseHex(text: string): string | null {
  const m = /^\s*#?([0-9a-f]{6}|[0-9a-f]{3})\s*$/i.exec(text)?.[1];
  if (!m) return null;
  return (m.length === 3 ? [...m].map((c) => c + c).join('') : m).toUpperCase();
}

export function rgbToHsl([r8, g8, b8]: Rgb): Hsl {
  const [r, g, b] = [r8 / 255, g8 / 255, b8 / 255];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return [0, 0, l];
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h =
    max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}

/** Channels 0 to 255, not rounded. */
export function hslToRgb([h, s, l]: Hsl): Rgb {
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue = (t0: number) => {
    const t = t0 < 0 ? t0 + 1 : t0 > 1 ? t0 - 1 : t0;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [hue(h + 1 / 3) * 255, hue(h) * 255, hue(h - 1 / 3) * 255];
}

/** The byte of a tint or shade (§17.18.38 ST_UcharHexNumber) `lum` percent from the colour. */
export const lumByte = (lum: number) => Math.round((255 * (100 - Math.abs(lum))) / 100);

/**
 * `rgb` made `lum` percent lighter or darker, computed as the engine does for the theme colours
 * of a document (`bo_model::ThemeColorRef::apply`): lightness scaled by the byte of the file, the
 * channels cut.
 */
export function shade(rgb: string, lum = 0): string {
  if (!lum) return rgb;
  const [h, s, l] = rgbToHsl(toRgb(rgb));
  const k = lumByte(lum) / 255;
  const to = hslToRgb([h, s, lum > 0 ? l * k + (1 - k) : l * k]);
  return toHex(to.map((v) => Math.floor(v + 1e-6)) as unknown as Rgb);
}

/**
 * Steps of the variants under a theme colour, percent. How far they go depends on how light the
 * colour is (observed on the reference applications; the same rule as `slide_edit::shape_paint`).
 */
export function lumSteps(rgb: string): readonly number[] {
  const l = rgbToHsl(toRgb(rgb))[2];
  if (l <= 0) return [50, 35, 25, 15, 5];
  if (l < 0.2) return [90, 75, 50, 25, 10];
  if (l >= 1) return [-5, -15, -25, -35, -50];
  if (l > 0.8) return [-10, -25, -50, -75, -90];
  return [80, 60, 40, -25, -50];
}

/** Rows of the theme part: the ten colours, then their five variants. */
export function themeRows(theme: ThemeColors): PickedColor[][] {
  const columns = THEME_SLOTS.map((slot) => [
    { rgb: theme[slot], slot },
    ...lumSteps(theme[slot]).map((lum) => ({ rgb: shade(theme[slot], lum), slot, lum })),
  ]);
  return Array.from({ length: 6 }, (_, r) => columns.map((c) => c[r]!));
}

export const sameColor = (a: PickedColor, b: PickedColor): boolean =>
  a.slot || b.slot
    ? a.slot === b.slot && (a.lum ?? 0) === (b.lum ?? 0)
    : a.rgb.toUpperCase() === b.rgb.toUpperCase();

/** Id of a swatch: `accent1`, `accent1+80`, `tx1-50`, or `RRGGBB`. */
export const colorId = (c: PickedColor): string =>
  c.slot ? `${c.slot}${c.lum ? (c.lum > 0 ? `+${c.lum}` : c.lum) : ''}` : c.rgb.toUpperCase();

/** The ten standard colours, dark red to purple. */
export const STANDARD_COLORS = [
  'C00000',
  'FF0000',
  'FFC000',
  'FFFF00',
  '92D050',
  '00B050',
  '00B0F0',
  '0070C0',
  '002060',
  '7030A0',
] as const;

/** Highlight colours (ECMA-376 Part 1, §17.18.40 ST_HighlightColor), in rows of five. */
export const HIGHLIGHT_COLORS = [
  'FFFF00',
  '00FF00',
  '00FFFF',
  'FF00FF',
  '0000FF',
  'FF0000',
  '000080',
  '008080',
  '008000',
  '800080',
  '800000',
  '808000',
  '808080',
  'C0C0C0',
  '000000',
] as const;

export type HueName =
  | 'white'
  | 'black'
  | 'gray'
  | 'red'
  | 'brown'
  | 'orange'
  | 'gold'
  | 'yellow'
  | 'lime'
  | 'green'
  | 'teal'
  | 'aqua'
  | 'blue'
  | 'indigo'
  | 'purple'
  | 'magenta'
  | 'pink';

const HUES: readonly (readonly [number, HueName])[] = [
  [14, 'red'],
  [36, 'orange'],
  [50, 'gold'],
  [68, 'yellow'],
  [94, 'lime'],
  [158, 'green'],
  [178, 'teal'],
  [194, 'aqua'],
  [236, 'blue'],
  [254, 'indigo'],
  [285, 'purple'],
  [318, 'magenta'],
  [346, 'pink'],
  [361, 'red'],
];

/** What a colour is called: its hue and whether it is a dark or a light one. */
export function describe(rgb: string): { hue: HueName; tone: 'dark' | 'light' | null } {
  const [h, s, l] = rgbToHsl(toRgb(rgb));
  if (l >= 0.985) return { hue: 'white', tone: null };
  if (l <= 0.03) return { hue: 'black', tone: null };
  const tone = l < 0.3 ? 'dark' : l > 0.72 ? 'light' : null;
  if (s < 0.12) return { hue: 'gray', tone };
  const hue = HUES.find(([to]) => h * 360 < to)?.[1] ?? 'red';
  if (hue === 'orange' && l < 0.38) return { hue: 'brown', tone: l < 0.2 ? 'dark' : null };
  return { hue, tone };
}

/** Translator of an editor (`useTranslation().t`). */
export type Translate = (key: string, values?: Record<string, string | number>) => string;

/** The name shown in tooltips and read out: `Blue, Accent 1, Lighter 40%`, `Dark red`. */
export function colorName(c: PickedColor, t: Translate): string {
  const { hue, tone } = describe(c.rgb);
  const plain = t(`colorPicker.names.${hue}`);
  if (!c.slot) return tone ? t(`colorPicker.${tone}`, { name: plain }) : plain;
  // The hue is that of the theme colour itself: its variants say how far they are from it.
  const name = t('colorPicker.themeName', { hue: plain, slot: t(`colorPicker.slots.${c.slot}`) });
  if (!c.lum) return name;
  return t(c.lum > 0 ? 'colorPicker.lighter' : 'colorPicker.darker', {
    name,
    pct: Math.abs(c.lum),
  });
}

// ---- how the formats write it --------------------------------------------------------

/** WordprocessingML `ST_ThemeColor` values (ECMA-376 Part 1, §17.18.97). */
const WORD_NAMES: Readonly<Record<ThemeSlot, string>> = {
  bg1: 'background1',
  tx1: 'text1',
  bg2: 'background2',
  tx2: 'text2',
  accent1: 'accent1',
  accent2: 'accent2',
  accent3: 'accent3',
  accent4: 'accent4',
  accent5: 'accent5',
  accent6: 'accent6',
};
const WORD_SLOTS: Readonly<Record<string, ThemeSlot>> = {
  ...(Object.fromEntries(THEME_SLOTS.map((s) => [WORD_NAMES[s], s])) as Record<string, ThemeSlot>),
  light1: 'bg1',
  dark1: 'tx1',
  light2: 'bg2',
  dark2: 'tx2',
};

const byteHex = (v: number) => v.toString(16).padStart(2, '0').toUpperCase();

/**
 * The text of a colour in a word-processing command (`bo_model::theme_color::ColorSpec`):
 * `RRGGBB`, `RRGGBB@accent1`, `…+TT` with a `w:themeTint`, `…-SS` with a `w:themeShade`.
 */
export function wordColor(c: PickedColor): string {
  if (!c.slot) return c.rgb;
  const by = c.lum ? `${c.lum > 0 ? '+' : '-'}${byteHex(lumByte(c.lum))}` : '';
  return `${c.rgb}@${WORD_NAMES[c.slot]}${by}`;
}

/** The colour of such a text; an unknown theme colour (a hyperlink's) is a fixed one. */
export function parseWordColor(text: string | null | undefined): PickedColor | null {
  const m = /^([0-9a-f]{6})(?:@(\w+)(?:([+-])([0-9a-f]{2}))?)?$/i.exec(text ?? '');
  if (!m) return null;
  const rgb = m[1]!.toUpperCase();
  const slot = m[2] ? WORD_SLOTS[m[2]] : undefined;
  if (!slot) return { rgb };
  if (!m[4]) return { rgb, slot };
  const pct = Math.round(100 - (Number.parseInt(m[4], 16) * 100) / 255);
  return { rgb, slot, lum: m[3] === '+' ? pct : -pct };
}

/** SpreadsheetML theme index (§18.8.3 color `theme`: lt1, dk1, lt2, dk2, accents) and tint. */
export function sheetColor(c: PickedColor): { theme: number; tint: number } | { rgb: string } {
  if (!c.slot) return { rgb: c.rgb };
  return { theme: THEME_SLOTS.indexOf(c.slot), tint: (c.lum ?? 0) / 100 };
}

/** DrawingML `lumMod` / `lumOff` percents (§20.1.2.3.20, §20.1.2.3.21) of a variant. */
export function drawingLum(c: PickedColor): { lumMod?: number; lumOff?: number } {
  if (!c.lum) return {};
  return c.lum > 0 ? { lumMod: 100 - c.lum, lumOff: c.lum } : { lumMod: 100 + c.lum };
}
