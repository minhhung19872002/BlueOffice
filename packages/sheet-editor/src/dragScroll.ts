/**
 * A drag that leaves the grid scrolls it: while the pointer rests past an edge the rows or
 * columns beyond it come into view one step at a time, faster the further the pointer is
 * (selecting, picking a reference, filling, moving cells, selecting headers).
 */
import { wheelScrollPt } from './gridFeel';
import type { GridGeometry } from './gridView';

/** Time between two steps, in milliseconds. */
export const DRAG_SCROLL_MS = 60;

/** Axes a drag may scroll. */
export interface DragAxes {
  rows: boolean;
  cols: boolean;
}

/** Whole rows / columns to scroll in one step (negative: up, left); 0 inside the grid. */
export interface DragStep {
  rows: number;
  cols: number;
}

/** Steps for a distance past an edge: one, plus one for each `per` more, at most `max`. */
function steps(over: number, per: number, max: number): number {
  if (over === 0) return 0;
  return Math.sign(over) * Math.min(max, 1 + Math.floor(Math.abs(over) / per));
}

/**
 * The step for a pointer at `x`, `y` (points of the drawn grid). Columns count along the sheet:
 * on one that runs from the right, past the left edge is forward.
 */
export function dragStep(g: GridGeometry, x: number, y: number, axes: DragAxes): DragStep {
  const over = (v: number, lo: number, hi: number) => (v < lo ? v - lo : v > hi ? v - hi : 0);
  return {
    rows: axes.rows ? steps(over(y, g.headerH, g.height), 15, 20) : 0,
    cols: axes.cols ? steps(over(g.rtl ? g.width - x : x, g.headerW, g.width), 45, 6) : 0,
  };
}

/** Scroll distance (points, along the columns and rows) of a step; none past the last row / column of the sheet. */
export function dragScrollPt(g: GridGeometry, step: DragStep): { x: number; y: number } {
  const last = (panes: GridGeometry['rows']) => {
    const p = panes[panes.length - 1];
    const s = p?.segs[p.segs.length - 1];
    return !!p && !!s && s.index >= p.max && s.end <= p.end + 1e-3;
  };
  const cols = step.cols > 0 && last(g.cols) ? 0 : step.cols;
  const rows = step.rows > 0 && last(g.rows) ? 0 : step.rows;
  return {
    x: cols === 0 ? 0 : wheelScrollPt({ ...g, rows: g.cols }, cols),
    y: rows === 0 ? 0 : wheelScrollPt(g, rows),
  };
}
