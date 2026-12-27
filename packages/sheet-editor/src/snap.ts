/**
 * Align › Snap to Grid / Snap to Shape: while objects are dragged or sized, their edges go to
 * the nearest cell borders, or to the edges of another object close by. Alt does the opposite
 * of Snap to Grid for one drag.
 */
import type { GridGeometry } from './gridView';
import type { Box, Handle } from './shapes';

export interface Snap {
  grid: boolean;
  shape: boolean;
}

const KEY = 'bo.sheet.snap';

/** The choice kept for this browser. */
export function loadSnap(): Snap {
  try {
    const v = JSON.parse(globalThis.localStorage?.getItem(KEY) ?? '{}') as Partial<Snap>;
    return { grid: v.grid === true, shape: v.shape === true };
  } catch {
    return { grid: false, shape: false };
  }
}

export function saveSnap(snap: Snap) {
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(snap));
  } catch {
    // Not persisted; applied for this session.
  }
}

/** Lines an edge can go to, in points on the screen. */
export interface SnapLines {
  xs: number[];
  ys: number[];
}

/** The borders of the cells on screen. */
export function gridLines(g: GridGeometry): SnapLines {
  const ends = (panes: GridGeometry['cols']) => [
    ...new Set(panes.flatMap((p) => p.segs.flatMap((s) => [s.start, s.end]))),
  ];
  const xs = ends(g.cols);
  return { xs: g.rtl ? xs.map((x) => g.width - x) : xs, ys: ends(g.rows) };
}

/** Another object draws an edge to it from this far (points). */
const NEAR = 6;

/** How far to go so that one of `edges` meets the nearest of `lines`; `null`: none within `most`. */
function toLine(edges: number[], lines: readonly number[], most = Infinity): number | null {
  let best: number | null = null;
  for (const e of edges)
    for (const l of lines) {
      const by = l - e;
      if (Math.abs(by) <= most && (best === null || Math.abs(by) < Math.abs(best))) best = by;
    }
  return best;
}

/** The drag (`dx`, `dy`) of box `b` by `handle` (`null`: moved) with its edges snapped. */
export function snapDrag(
  b: Box,
  handle: Handle | null,
  [dx, dy]: [number, number],
  grid: SnapLines | null,
  others: readonly Box[],
): [number, number] {
  const axis = (
    start: number,
    length: number,
    by: number,
    way: number,
    lines: number[],
    at: number[],
  ) => {
    // A move leads with the near edge; a handle with the edge it holds.
    if (handle && way === 0) return by;
    const near = way > 0 ? start + length + by : start + by;
    const both = handle ? [near] : [near, near + length];
    return by + (toLine(both, at, NEAR) ?? toLine([near], lines) ?? 0);
  };
  return [
    axis(
      b.x,
      b.w,
      dx,
      handle?.[0] ?? 0,
      grid?.xs ?? [],
      others.flatMap((o) => [o.x, o.x + o.w]),
    ),
    axis(
      b.y,
      b.h,
      dy,
      handle?.[1] ?? 0,
      grid?.ys ?? [],
      others.flatMap((o) => [o.y, o.y + o.h]),
    ),
  ];
}
