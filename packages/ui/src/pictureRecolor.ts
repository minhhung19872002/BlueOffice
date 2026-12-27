/** The recolour rows of the picture colour gallery made of the colours of a theme. */
import { RECOLOR_PRESETS, RECOLOR_RESET, type PicturePreset } from './PictureTools';

/** A colour of the theme: `RRGGBB` and how it is called. */
export interface RecolorTint {
  id: string;
  rgb: string;
  name: string;
}

const linear = (v: number) => {
  const s = v / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
const gamma = (v: number) =>
  Math.round(255 * (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055));
const channels = (rgb: string) => [0, 2, 4].map((i) => parseInt(rgb.slice(i, i + 2), 16));
const pack = (c: readonly number[]) => c.reduce((n, v) => n * 256 + v, 0);

/** Saturation times `by` (HSL), hue and lightness kept. */
function saturated(c: readonly number[], by: number): number[] {
  const high = Math.max(...c);
  const low = Math.min(...c);
  const mid = (high + low) / 2;
  if (high === low) return [...c];
  // As far as the lightness allows.
  const most = Math.min(mid, 255 - mid) / ((high - low) / 2);
  const k = Math.min(by, most);
  return c.map((v) => Math.round(mid + (v - mid) * k));
}

/** Black to a bright tint of the colour (ECMA-376 Part 1, §20.1.8.23 duotone; §20.1.2.3.34 tint). */
export function darkRecolor(rgb: string): [number, number] {
  const tint = channels(rgb).map((v) => gamma(linear(v) * 0.45 + 0.55));
  return [0, pack(saturated(tint, 4))];
}

/** A shade of the colour to white (§20.1.2.3.31 shade). */
export function lightRecolor(rgb: string): [number, number] {
  const shade = channels(rgb).map((v) => gamma(linear(v) * 0.45));
  return [pack(saturated(shade, 1.35)), 0xffffff];
}

/** The first row; the others are made of the theme. */
const PLAIN = ['none', 'grayscale', 'sepia', 'washout', 'bw25', 'bw50', 'bw75'];

/** Three rows of seven: without the theme, its colours dark, its colours light. */
export function themeRecolors(
  dark: readonly RecolorTint[],
  light: readonly RecolorTint[],
): PicturePreset[] {
  const row = (
    list: readonly RecolorTint[],
    kind: 'dark' | 'light',
    of: (rgb: string) => [number, number],
  ) =>
    list.map((c) => ({
      id: `recolor.${kind}.${c.id}`,
      name: c.name,
      fx: { ...RECOLOR_RESET, duotone: of(c.rgb) },
    }));
  return [
    ...PLAIN.flatMap((id) => RECOLOR_PRESETS.filter((p) => p.id === `recolor.${id}`)),
    ...row(dark, 'dark', darkRecolor),
    ...row(light, 'light', lightRecolor),
  ];
}
