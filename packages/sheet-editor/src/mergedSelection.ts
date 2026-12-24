/**
 * The selection and merged cells. Only the top-left cell of a merged range shows, so the
 * active cell is never one it covers. The editor keeps the *position* the user moved to
 * (the column they came down, the row they came along) and shows / edits the cell derived
 * from it: leaving a merged range goes on from its far side in that same column or row.
 */
import {
  cellsOf,
  move,
  rangeOf,
  single,
  type CellPos,
  type Direction,
  type HiddenSpans,
  type Range,
  type Selection,
} from './grid';
import { expandMerges, type Merge } from './gridView';

/** The merged range holding `p`. */
export const mergeAt = (p: CellPos, merges: Merge[]): Merge | undefined =>
  merges.find(([r0, c0, r1, c1]) => p.row >= r0 && p.row <= r1 && p.col >= c0 && p.col <= c1);

/** The cell that shows at `p`: the top-left one of its merged range, else `p`. */
export function shownCell(p: CellPos, merges: Merge[]): CellPos {
  const m = mergeAt(p, merges);
  return !m || (m[0] === p.row && m[1] === p.col) ? p : { row: m[0], col: m[1] };
}

/** Is `r` one cell, or exactly one merged cell? */
export const isOneCell = (r: Range, merges: Merge[]): boolean =>
  cellsOf(r) === 1 ||
  merges.some(([a, b, c, d]) => a === r.r0 && b === r.c0 && c === r.r1 && d === r.c1);

/** Whole columns / rows picked on the headers stay as picked. */
const isWhole = (r: Range) => (r.r0 === 0 && r.r1 >= 999) || (r.c0 === 0 && r.c1 >= 25);

/**
 * What is selected at the position `s`: merged ranges it touches are in it whole, and the
 * active cell is one that shows. The same object when nothing changes.
 */
export function shownSelection(s: Selection, merges: Merge[]): Selection {
  if (!merges.length) return s;
  const active = shownCell(s.active, merges);
  const r = rangeOf(s);
  const e = isWhole(r) ? r : expandMerges(r, merges);
  const same = e.r0 === r.r0 && e.c0 === r.c0 && e.r1 === r.r1 && e.c1 === r.c1;
  if (same && active === s.active) return s;
  if (same) return { ...s, active };
  const down = s.anchor.row <= s.focus.row;
  const right = s.anchor.col <= s.focus.col;
  return {
    anchor: { row: down ? e.r0 : e.r1, col: right ? e.c0 : e.c1 },
    focus: { row: down ? e.r1 : e.r0, col: right ? e.c1 : e.c0 },
    active,
  };
}

/** `p`, or the edge of its merged range on the side `dir` leaves it. */
function exitFrom(p: CellPos, dir: Direction, merges: Merge[]): CellPos {
  const m = mergeAt(p, merges);
  if (!m) return p;
  if (dir === 'down') return { row: m[2], col: p.col };
  if (dir === 'up') return { row: m[0], col: p.col };
  return { row: p.row, col: dir === 'right' ? m[3] : m[1] };
}

const sameRange = (a: Range, b: Range) =>
  a.r0 === b.r0 && a.c0 === b.c0 && a.r1 === b.r1 && a.c1 === b.c1;

/** {@link move} from the position `s`: a merged range counts as one cell. */
export function moveOver(
  s: Selection,
  dir: Direction,
  extend: boolean,
  step: number,
  hidden: HiddenSpans | undefined,
  merges: Merge[],
): Selection {
  if (!merges.length) return move(s, dir, extend, step, hidden);
  if (!extend)
    return move({ ...s, active: exitFrom(s.active, dir, merges) }, dir, false, step, hidden);
  const before = expandMerges(rangeOf(s), merges);
  let next = s;
  // Moves that change nothing seen (inside what merged ranges already take in) go on.
  for (;;) {
    const from = { ...next, focus: exitFrom(next.focus, dir, merges) };
    const to = move(from, dir, true, step, hidden);
    const stuck = to.focus.row === next.focus.row && to.focus.col === next.focus.col;
    next = to;
    if (stuck || !sameRange(before, expandMerges(rangeOf(next), merges))) return next;
  }
}

/**
 * Enter / Tab: through a selection of several cells, each merged cell once; from a single
 * (merged) cell to the next one.
 */
export function advanceOver(
  s: Selection,
  dir: Direction,
  hidden: HiddenSpans | undefined,
  merges: Merge[],
): Selection {
  const shown = shownSelection(s, merges);
  const r = rangeOf(shown);
  if (isOneCell(r, merges)) return moveOver(s, dir, false, 1, hidden, merges);
  const rows = r.r1 - r.r0 + 1;
  const cols = r.c1 - r.c0 + 1;
  const down = dir === 'down' || dir === 'up';
  const sign = dir === 'down' || dir === 'right' ? 1 : -1;
  const total = rows * cols;
  const at = shown.active;
  let i = down
    ? (at.col - r.c0) * rows + (at.row - r.r0)
    : (at.row - r.r0) * cols + (at.col - r.c0);
  for (let n = 0; n < total; n++) {
    i = (i + sign + total) % total;
    const p = down
      ? { row: r.r0 + (i % rows), col: r.c0 + Math.floor(i / rows) }
      : { row: r.r0 + Math.floor(i / cols), col: r.c0 + (i % cols) };
    if (shownCell(p, merges) === p) return { ...s, active: p };
  }
  return s;
}

/**
 * Enter after a run of Tabs: back in the run's first column, one row down. When a merged
 * range covers that cell from the left or above, the reference application goes on below
 * the range, at its last column.
 */
export function runReturn(row: number, startCol: number, merges: Merge[]): Selection {
  const p = { row, col: startCol };
  const m = mergeAt(p, merges);
  return single(m && shownCell(p, merges) !== p ? { row: m[2] + 1, col: m[3] } : p);
}
