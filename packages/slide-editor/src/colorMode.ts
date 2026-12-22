import type { DisplayCommand, PageDisplayList, Paint, Rgba } from '@blueoffice/platform';

/**
 * View › Color / Grayscale / Black and White: how the slides are drawn in the editing area, to
 * see a deck as a monochrome printer prints it. The presentation never changes.
 *
 * - Grayscale: every colour becomes its luminance (ITU-R BT.601 weights).
 * - Black and White: text and lines black, fills white with a thin outline, no shadows.
 *
 * Pictures are greyed by the canvas ({@link canvasFilter}).
 */
export type ColorMode = 'color' | 'grayscale' | 'blackWhite';

export const COLOR_MODES: ColorMode[] = ['color', 'grayscale', 'blackWhite'];

const BLACK: Rgba = [0, 0, 0, 255];
const WHITE: Rgba = [255, 255, 255, 255];
/** A filled rectangle thinner than this (points) is a line. */
const THIN = 2;

const grey = ([r, g, b, a]: Rgba): Rgba => {
  const l = Math.round(0.299 * r + 0.587 * g + 0.114 * b);
  return [l, l, l, a];
};
const ink = (c: Rgba): Rgba => [0, 0, 0, c[3]];
const paper = (c: Rgba): Rgba => [255, 255, 255, c[3]];

function paint(p: Paint, bw: boolean): Paint {
  if (p.type === 'solid') return { ...p, color: bw ? paper(p.color) : grey(p.color) };
  if (bw) return { type: 'solid', color: WHITE };
  return { ...p, stops: p.stops.map((s) => ({ ...s, color: grey(s.color) })) };
}

function command(c: DisplayCommand, bw: boolean, first = false): DisplayCommand {
  const line = bw ? ink : grey;
  switch (c.op) {
    case 'fillRect': {
      const thin = Math.min(c.w, c.h) < THIN;
      return { ...c, color: bw ? (thin ? ink(c.color) : paper(c.color)) : grey(c.color) };
    }
    case 'line':
    case 'glyphs':
      return { ...c, color: line(c.color) };
    case 'blurPath':
      return { ...c, color: bw ? [0, 0, 0, 0] : grey(c.color) };
    case 'fillPattern':
      return { ...c, fg: line(c.fg), bg: bw ? WHITE : grey(c.bg) };
    case 'path': {
      const fill = c.fill && paint(c.fill, bw);
      const stroke = c.stroke && { ...c.stroke, color: line(c.stroke.color) };
      // White on white: a filled shape without an outline gets one (not the slide's background).
      const edge =
        bw && fill && !stroke && !first
          ? { width: 0.75, color: BLACK, dash: [], cap: 'butt', join: 'miter' }
          : stroke;
      return { ...c, fill, stroke: edge };
    }
    case 'pushGroup':
      return c.mask
        ? { ...c, mask: { ...c.mask, commands: c.mask.commands.map((x) => command(x, bw)) } }
        : c;
    default:
      return c;
  }
}

/** `page` drawn in `mode`. */
export function recolor(page: PageDisplayList, mode: ColorMode): PageDisplayList {
  if (mode === 'color') return page;
  return {
    ...page,
    commands: page.commands.map((c, i) => command(c, mode === 'blackWhite', i === 0)),
  };
}

/** CSS filter of the canvas: pictures lose their colours too. */
export const canvasFilter = (mode: ColorMode) => (mode === 'color' ? undefined : 'grayscale(1)');
