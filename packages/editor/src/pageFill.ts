/**
 * Fill effects of the page (Design › Page Color › Fill Effects…): what the dialog chooses as a
 * `setPageFill` command (the VML page background, ECMA-376 Part 4, §19.1.2.5), and BlueOffice's
 * own preset gradients and textures. The same values as the native dialog (`bo_ui::doc_fill18`).
 */
import type { EditCommand, PageFill } from '@blueoffice/platform';

type FillCommand = Extract<EditCommand, { cmd: 'setPageFill' }>;
export type Rgb = [number, number, number];

export const hexRgb = (hex: string): Rgb => {
  const n = Number.parseInt(hex.replace('#', ''), 16) || 0;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
export const rgbHex = (c: Rgb): string =>
  c.map((v) => Math.round(v).toString(16).padStart(2, '0').toUpperCase()).join('');
const mix = (a: Rgb, b: Rgb, t: number): Rgb =>
  [0, 1, 2].map((i) => Math.round(a[i]! + (b[i]! - a[i]!) * t)) as Rgb;
const color = ([r, g, b]: Rgb) => ({ r, g, b });

export const SHADING_STYLES = [
  'horizontal',
  'vertical',
  'diagonalUp',
  'diagonalDown',
  'fromCorner',
  'fromCenter',
] as const;
export type ShadingStyle = (typeof SHADING_STYLES)[number];

/** Our own gradients: colours from the start to the end. */
export const PRESET_GRADIENTS: readonly (readonly [name: string, colors: readonly string[]])[] = [
  ['Dawn', ['FDE2C2', 'F7A8B8', '8FA7E0']],
  ['Sea', ['E3F4FB', '6CC3E0', '1D5D8C']],
  ['Meadow', ['F4FBE3', 'A7D676', '3D7A2B']],
  ['Sand', ['FFF7E6', 'E8CFA0', 'B08A52']],
  ['Dusk', ['2B1E4A', '8A3C78', 'F08A5D']],
  ['Steel', ['F2F4F7', 'AEB6C2', '5A6472']],
  ['Rose', ['FFF0F3', 'F4A3B8', 'B23A62']],
  ['Lagoon', ['E0FFF8', '41C9B0', '0E4D64']],
];

export interface GradientChoice {
  colors: 'one' | 'two' | 'preset';
  color1: string;
  color2: string;
  /** Second colour of one colour: 0 black … 50 the colour itself … 100 white. */
  light: number;
  /** Index into `PRESET_GRADIENTS`. */
  preset: number;
  style: ShadingStyle;
  /** 0 to 3. */
  variant: number;
}

/** The second colour of a one-colour gradient. */
const oneColor2 = (c: Rgb, light: number): Rgb =>
  light < 50 ? mix([0, 0, 0], c, light / 50) : mix(c, [255, 255, 255], (light - 50) / 50);

/** Colours of the gradient from its start to its end. */
export function gradientColors(g: GradientChoice): Rgb[] {
  if (g.colors === 'preset') return PRESET_GRADIENTS[g.preset]![1].map(hexRgb);
  const c1 = hexRgb(g.color1);
  return [c1, g.colors === 'one' ? oneColor2(c1, g.light) : hexRgb(g.color2)];
}

/** `v:fill` attributes of a shading style and variant. */
export function shadingOf(
  style: ShadingStyle,
  variant: number,
): { radial: boolean; angle: number; focus: number; at: [number, number] } {
  const v = Math.max(0, Math.min(3, variant));
  if (style === 'fromCorner')
    return { radial: true, angle: 0, focus: 100, at: [v % 2 ? 1000 : 0, v > 1 ? 1000 : 0] };
  if (style === 'fromCenter')
    return { radial: true, angle: 0, focus: v === 1 ? 0 : 100, at: [500, 500] };
  const angle = { horizontal: 0, vertical: -90, diagonalUp: -135, diagonalDown: -45 }[style];
  return { radial: false, angle, focus: [100, 0, 50, -50][v]!, at: [0, 0] };
}

/** How many variants a style has. */
export const variantsOf = (style: ShadingStyle): number => (style === 'fromCenter' ? 2 : 4);

/** The gradient as a CSS background, for the dialog's pictures. */
export function gradientCss(g: GradientChoice): string {
  const { radial, angle, focus, at } = shadingOf(g.style, g.variant);
  const c = gradientColors(g).map((x) => `#${rgbHex(x)}`);
  const back = [...c].reverse();
  const list =
    focus === 100
      ? c
      : focus === 0
        ? back
        : focus > 0
          ? [...c, ...back.slice(1)]
          : [...back, ...c.slice(1)];
  return radial
    ? `radial-gradient(farthest-side at ${at[0] / 10}% ${at[1] / 10}%, ${list.join(', ')})`
    : `linear-gradient(${180 + angle}deg, ${list.join(', ')})`;
}

export function gradientFill(g: GradientChoice): FillCommand {
  const { radial, angle, focus, at } = shadingOf(g.style, g.variant);
  const colors = gradientColors(g);
  const fill: PageFill = {
    kind: radial ? 'gradientRadial' : 'gradient',
    angle,
    focus,
    focusPosition: at,
  };
  if (g.colors === 'preset') {
    fill.stops = colors.map((c, i) => [Math.round((i * 1000) / (colors.length - 1)), color(c)]);
    fill.method = 'none';
    fill.title = PRESET_GRADIENTS[g.preset]![0];
  } else {
    fill.color2 = color(colors[1]!);
    if (g.colors === 'one') {
      // §19.1.2.5 color2: a formula on the first colour.
      const [name, k] =
        g.light < 50 ? ['darken', g.light / 50] : ['lighten', 1 - (g.light - 50) / 50];
      fill.color2Expr = `fill ${name}(${Math.round(k * 255)})`;
      fill.method = 'linear sigma';
    }
  }
  return { cmd: 'setPageFill', color: rgbHex(colors[0]!), fill };
}

/** What the page has now, as a choice of the Gradient tab (`null`: not a gradient). */
export function gradientOf(
  fill: PageFill | null | undefined,
  first: string,
): GradientChoice | null {
  if (fill?.kind !== 'gradient' && fill?.kind !== 'gradientRadial') return null;
  const at = fill.focusPosition ?? [0, 0];
  let style: ShadingStyle = 'horizontal';
  let variant = 0;
  for (const s of SHADING_STYLES)
    for (let v = 0; v < variantsOf(s); v++) {
      const o = shadingOf(s, v);
      if (
        o.radial === (fill.kind === 'gradientRadial') &&
        o.angle === (fill.angle ?? 0) &&
        o.focus === (fill.focus ?? 0) &&
        (!o.radial || (o.at[0] === at[0] && o.at[1] === at[1]))
      )
        [style, variant] = [s, v];
    }
  const preset = PRESET_GRADIENTS.findIndex(([n]) => n === fill.title);
  const c2 = fill.color2;
  const formula = /^fill (darken|lighten)\((\d+)\)/.exec(fill.color2Expr ?? '');
  const k = Number(formula?.[2] ?? 0) / 255;
  return {
    colors: fill.stops?.length && preset >= 0 ? 'preset' : formula ? 'one' : 'two',
    color1: first,
    color2: c2 ? rgbHex([c2.r, c2.g, c2.b]) : 'FFFFFF',
    light: formula ? Math.round(formula[1] === 'darken' ? k * 50 : 100 - k * 50) : 100,
    preset: Math.max(0, preset),
    style,
    variant,
  };
}

// ---------------------------------------------------------------------------- bytes of pictures

const base64 = (bytes: Uint8Array) => {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000)
    s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
};

/** An 8 × 8 two-colour bitmap: a set bit (7 is left) is the pattern colour. */
export function patternBmp(rows: readonly number[]): Uint8Array {
  const b = new Uint8Array(94);
  const v = new DataView(b.buffer);
  b.set([0x42, 0x4d]);
  v.setUint32(2, 94, true);
  v.setUint32(10, 62, true);
  v.setUint32(14, 40, true);
  v.setInt32(18, 8, true);
  v.setInt32(22, 8, true);
  v.setUint16(26, 1, true);
  v.setUint16(28, 1, true);
  // Palette: white, then black for the set bits.
  b.set([255, 255, 255], 54);
  for (let y = 0; y < 8; y++) b[62 + (7 - y) * 4] = rows[y] ?? 0;
  return b;
}

export const patternFill = (
  preset: string,
  tile: readonly number[],
  fg: string,
  bg: string,
): FillCommand => ({
  cmd: 'setPageFill',
  color: fg,
  fill: { kind: 'pattern', title: preset, color2: color(hexRgb(bg)) },
  picture: base64(patternBmp(tile)),
});

/** RGB pixels as a PNG without compression (ISO/IEC 15948; RFC 1950 stored blocks). */
export function pngOf(width: number, height: number, rgb: Uint8Array): Uint8Array {
  const crc = (bytes: Uint8Array) => {
    let c = 0xffffffff;
    for (const b of bytes) {
      c ^= b;
      for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
    }
    return (c ^ 0xffffffff) >>> 0;
  };
  const be = (n: number) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
  const chunk = (type: string, data: number[]) => {
    const body = [...[...type].map((c) => c.charCodeAt(0)), ...data];
    return [...be(data.length), ...body, ...be(crc(Uint8Array.from(body)))];
  };
  const raw: number[] = [];
  for (let y = 0; y < height; y++) raw.push(0, ...rgb.subarray(y * width * 3, (y + 1) * width * 3));
  let [a, b] = [1, 0];
  for (const x of raw) {
    a = (a + x) % 65521;
    b = (b + a) % 65521;
  }
  const z = [0x78, 0x01];
  for (let i = 0; i < raw.length; i += 65535) {
    const part = raw.slice(i, i + 65535);
    const n = part.length;
    z.push(i + n >= raw.length ? 1 : 0, n & 255, n >> 8, ~n & 255, (~n >> 8) & 255);
    for (const x of part) z.push(x);
  }
  z.push(...be(((b << 16) | a) >>> 0));
  return Uint8Array.from([
    0x89,
    0x50,
    0x4e,
    0x47,
    0x0d,
    0x0a,
    0x1a,
    0x0a,
    ...chunk('IHDR', [...be(width), ...be(height), 8, 2, 0, 0, 0]),
    ...chunk('IDAT', z),
    ...chunk('IEND', []),
  ]);
}

// ---------------------------------------------------------------------------- textures

/** Side of a texture (pixels); it repeats without a seam. */
const SIDE = 64;

/** Smooth noise 0…1 that repeats after `SIDE`, with cells of `cx` × `cy` pixels. */
function noise(seed: number, cx: number, cy: number): (x: number, y: number) => number {
  const [nx, ny] = [SIDE / cx, SIDE / cy];
  const at = (i: number, j: number) => {
    let h = (Math.imul((i + nx) % nx, 374761393) + Math.imul((j + ny) % ny, 668265263)) ^ seed;
    h = Math.imul(h ^ (h >>> 13), 1274126177);
    return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
  };
  const ease = (t: number) => t * t * (3 - 2 * t);
  return (x, y) => {
    const [i, j] = [Math.floor(x / cx), Math.floor(y / cy)];
    const [u, v] = [ease(x / cx - i), ease(y / cy - j)];
    const row = (k: number) => at(i, k) * (1 - u) + at(i + 1, k) * u;
    return row(j) * (1 - v) + row(j + 1) * v;
  };
}

const wave = (t: number) => 0.5 + 0.5 * Math.sin(2 * Math.PI * t);

/** Our own materials: two colours and where between them each pixel lies (0…1). */
const MATERIALS: readonly (readonly [
  name: string,
  from: string,
  to: string,
  at: (x: number, y: number) => number,
])[] = (() => {
  const [fine, grain, blotch, broad] = [
    noise(7, 1, 1),
    noise(3, 2, 2),
    noise(11, 8, 8),
    noise(5, 16, 16),
  ];
  const [fibre, plank, thread] = [noise(13, 1, 16), noise(17, 4, 64), noise(19, 16, 1)];
  const weave = (x: number, y: number, n: number) =>
    (Math.floor(x / n) + Math.floor(y / n)) % 2 ? wave(x / n / 2) : wave(y / n / 2);
  const veins = (x: number, y: number) =>
    Math.abs(2 * wave((x + y) / SIDE + 1.2 * broad(x, y) + 0.4 * blotch(x, y)) - 1);
  return [
    ['paper', 'F3EBDD', 'FFFBF2', (x, y) => 0.6 * grain(x, y) + 0.4 * broad(x, y)],
    ['recycled', 'D9D2C3', 'F1ECE1', (x, y) => (fine(x, y) > 0.94 ? 0 : 0.5 + 0.5 * blotch(x, y))],
    ['linen', 'DDD2BC', 'F6F0E2', (x, y) => 0.5 * fibre(x, y) + 0.5 * thread(x, y)],
    ['canvas', 'C9B793', 'EADFC6', (x, y) => 0.75 * weave(x, y, 4) + 0.25 * fine(x, y)],
    ['denim', '2F4A6D', '5E7FA8', (x, y) => 0.6 * wave((x + y) / 4) + 0.4 * fibre(x, y)],
    ['sand', 'D8B98A', 'F2DDB6', (x, y) => 0.7 * fine(x, y) + 0.3 * broad(x, y)],
    ['granite', '6B6F76', 'C9CDD3', (x, y) => 0.5 * fine(x, y) + 0.5 * grain(x, y)],
    ['whiteMarble', 'B9BEC7', 'FAFAF8', (x, y) => Math.min(1, 0.15 + 1.6 * veins(x, y))],
    ['greenMarble', '9CC4AC', '1F4D3A', (x, y) => Math.min(1, 0.1 + 1.8 * veins(x, y))],
    ['oak', 'B98A54', 'DDB680', (x, y) => 0.6 * plank(x, y) + 0.4 * fibre(x, y)],
    ['walnut', '4B2F1E', '7D5436', (x, y) => 0.6 * plank(x, y) + 0.4 * fibre(x, y)],
    ['cork', 'A6733F', 'DDB07A', (x, y) => 0.55 * grain(x, y) + 0.45 * blotch(x, y)],
    ['water', '3E9CC9', 'BFE7F5', (x, y) => veins(y, x) * 0.7 + 0.3 * blotch(x, y)],
    ['felt', '2F6B4F', '4B8D6C', (x, y) => 0.6 * grain(x, y) + 0.4 * fine(x, y)],
    ['dew', 'B9D3EA', 'F3F9FE', (x, y) => Math.round(blotch(x, y) * 4) / 4],
  ];
})();

export const TEXTURES: readonly string[] = MATERIALS.map((m) => m[0]);

const drawn = new Map<string, string>();

/** The texture `name` as a PNG in base64. */
export function texturePng(name: string): string {
  const known = drawn.get(name);
  if (known) return known;
  const [, from, to, at] = MATERIALS.find((m) => m[0] === name) ?? MATERIALS[0]!;
  const [a, b] = [hexRgb(from), hexRgb(to)];
  const rgb = new Uint8Array(SIDE * SIDE * 3);
  for (let y = 0; y < SIDE; y++)
    for (let x = 0; x < SIDE; x++)
      rgb.set(mix(a, b, Math.max(0, Math.min(1, at(x, y)))), (y * SIDE + x) * 3);
  const png = base64(pngOf(SIDE, SIDE, rgb));
  drawn.set(name, png);
  return png;
}

export const textureFill = (title: string, picture: string): FillCommand => ({
  cmd: 'setPageFill',
  color: 'FFFFFF',
  fill: { kind: 'tile', title },
  picture,
});

export const pictureFill = (title: string, picture: string, lockAspect: boolean): FillCommand => ({
  cmd: 'setPageFill',
  color: 'FFFFFF',
  fill: { kind: 'frame', title, lockAspect },
  picture,
});
