import type { FormatState } from '@blueoffice/platform';

/**
 * Arrange › Align for several objects, and what a dragged object settles on: the alignment
 * guides (edges and centre of the page and of its margins) and the drawing grid. Distances are
 * points of a page.
 */

/** What the objects are aligned to; `null`: nothing chosen yet. */
export type AlignTo = 'page' | 'margin' | 'objects' | null;

export type AlignEdge = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom';
export type Axis = 'horizontal' | 'vertical';

/** Grid and Guides. */
export interface DrawGrid {
  /** Show the guides and stop at them while an object is dragged. */
  guides: boolean;
  pageGuides: boolean;
  marginGuides: boolean;
  /** Distance of the grid's lines. */
  dx: number;
  dy: number;
  /** The grid starts at the margins, else at `x`, `y` of the page. */
  fromMargins: boolean;
  x: number;
  y: number;
  /** Every how many lines one is shown. */
  everyX: number;
  everyY: number;
  /** Objects stay on the grid while it is not shown too. */
  snapHidden: boolean;
  /** A dragged object stops at the edges and centres of the others too. */
  snapObjects: boolean;
}

/** As the desktop starts (its object model says 9 pt from the margins, no snapping). */
export const GRID_DEFAULT: DrawGrid = {
  guides: true,
  pageGuides: true,
  marginGuides: true,
  dx: 9,
  dy: 9,
  fromMargins: true,
  x: 72,
  y: 72,
  everyX: 1,
  everyY: 1,
  snapHidden: false,
  snapObjects: false,
};

/** Screen pixels from a guide at which a dragged object stops. */
export const SNAP_PX = 5;

const KEY = 'bo.doc.drawGrid';

/** The settings kept in this browser. */
export function savedGrid(): DrawGrid {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Record<string, unknown>;
    const same = Object.entries(GRID_DEFAULT).map(([k, d]) => {
      const own = v[k];
      const ok = typeof own === typeof d && (typeof own !== 'number' || (own >= 0 && own <= 1584));
      return [k, ok ? own : d];
    });
    const g = Object.fromEntries(same) as unknown as DrawGrid;
    return { ...g, dx: Math.max(1, g.dx), dy: Math.max(1, g.dy) };
  } catch {
    return GRID_DEFAULT;
  }
}

export function keepGrid(g: DrawGrid): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(g));
  } catch {
    // Storage unavailable: the settings last for this session.
  }
}

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The page, or the part of it inside the margins. */
export function areaOf(
  to: 'page' | 'margin',
  page: { width: number; height: number },
  section: FormatState['section'] | null | undefined,
): Box {
  if (to === 'page' || !section) return { x: 0, y: 0, w: page.width, h: page.height };
  const [l, r, t, b] = [
    section.marginLeft,
    section.marginRight,
    section.marginTop,
    section.marginBottom,
  ].map((v) => v / 20) as [number, number, number, number];
  return { x: l, y: t, w: page.width - l - r, h: page.height - t - b };
}

/** The box around all of `boxes`. */
export function around(boxes: readonly Box[]): Box {
  const x = Math.min(...boxes.map((b) => b.x));
  const y = Math.min(...boxes.map((b) => b.y));
  return {
    x,
    y,
    w: Math.max(...boxes.map((b) => b.x + b.w)) - x,
    h: Math.max(...boxes.map((b) => b.y + b.h)) - y,
  };
}

export interface Move {
  dx: number;
  dy: number;
}

/** How far `b` goes to be aligned in `area`. */
export function alignMove(b: Box, edge: AlignEdge, area: Box): Move {
  switch (edge) {
    case 'left':
      return { dx: area.x - b.x, dy: 0 };
    case 'center':
      return { dx: area.x + (area.w - b.w) / 2 - b.x, dy: 0 };
    case 'right':
      return { dx: area.x + area.w - b.w - b.x, dy: 0 };
    case 'top':
      return { dx: 0, dy: area.y - b.y };
    case 'middle':
      return { dx: 0, dy: area.y + (area.h - b.h) / 2 - b.y };
    case 'bottom':
      return { dx: 0, dy: area.y + area.h - b.h - b.y };
  }
}

/**
 * How far each box goes for equal gaps along `axis`: between the outer two, which stay, or over
 * `area` with the same gap at both of its edges (as measured on the desktop).
 */
export function distributeMoves(boxes: readonly Box[], axis: Axis, area?: Box): Move[] {
  const [at, size] = axis === 'horizontal' ? (['x', 'w'] as const) : (['y', 'h'] as const);
  const span = area ?? around(boxes);
  const taken = boxes.reduce((sum, b) => sum + b[size], 0);
  const gap = (span[size] - taken) / (area ? boxes.length + 1 : Math.max(1, boxes.length - 1));
  const moves: Move[] = boxes.map(() => ({ dx: 0, dy: 0 }));
  let next = span[at] + (area ? gap : 0);
  const order = boxes.map((_, i) => i).sort((i, j) => boxes[i]![at] - boxes[j]![at]);
  for (const i of order) {
    const by = next - boxes[i]![at];
    moves[i] = axis === 'horizontal' ? { dx: by, dy: 0 } : { dx: 0, dy: by };
    next += boxes[i]![size] + gap;
  }
  return moves;
}

/** What the picked objects are aligned to: each other unless the page or margins were chosen. */
export const alignsTo = (to: AlignTo, picked: number): Exclude<AlignTo, null> =>
  picked > 1 ? (to ?? 'objects') : to === 'page' ? 'page' : 'margin';

/** Equal gaps need three objects, or one in a page or its margins. */
export const canDistribute = (to: AlignTo, objects: number): boolean =>
  alignsTo(to, objects) === 'objects' ? objects > 2 : objects > 0;

/** Lines shown over a page. */
export interface Guides {
  x: number[];
  y: number[];
}

export interface Snap {
  x: number;
  y: number;
  guides: Guides;
}

/** Where a box dragged to `b` stops: at a guide within `reach`, else on the grid. */
export function snapBox(
  b: Box,
  reach: number,
  o: {
    page: Box;
    margin: Box;
    settings: DrawGrid;
    /** The grid is shown. */
    gridShown: boolean;
    /** The other objects of the page. */
    others?: readonly Box[];
  },
): Snap {
  const s = o.settings;
  const areas = s.guides
    ? [...(s.marginGuides ? [o.margin] : []), ...(s.pageGuides ? [o.page] : [])]
    : [];
  if (s.snapObjects) areas.push(...(o.others ?? []));
  const one = (at: 'x' | 'y', size: 'w' | 'h', step: number): [number, number[]] => {
    let best: { by: number; line: number } | null = null;
    for (const a of areas) {
      const [lo, hi] = [a[at], a[at] + a[size]];
      const mid = (lo + hi) / 2;
      for (const [own, line] of [
        [b[at], lo],
        [b[at] + b[size], lo],
        [b[at], hi],
        [b[at] + b[size], hi],
        [b[at] + b[size] / 2, mid],
      ] as const) {
        const by = line - own;
        if (Math.abs(by) <= reach && (!best || Math.abs(by) < Math.abs(best.by)))
          best = { by, line };
      }
    }
    if (best) return [b[at] + best.by, [best.line]];
    if (!o.gridShown && !s.snapHidden) return [b[at], []];
    const from = s.fromMargins ? o.margin[at] : s[at];
    return [from + Math.round((b[at] - from) / step) * step, []];
  };
  const [x, gx] = one('x', 'w', s.dx);
  const [y, gy] = one('y', 'h', s.dy);
  return { x, y, guides: { x: gx, y: gy } };
}
