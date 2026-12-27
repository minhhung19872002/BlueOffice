/** Columns and rows the size commands work on, as measured on the reference. */
import type { SheetCommand, SheetRange } from '@blueoffice/platform';

/** A whole column (row) of the selection ends at least here (`wholeSpan` of `grid.ts`). */
const LAST_ROW = 999;
const LAST_COL = 25;

/**
 * The columns (rows) that follow when the edge of `index` is dragged or pressed twice: all
 * wholly selected ones when it is one of them, else that one alone. First and last of every run.
 */
export function linesAtEdge(
  ranges: readonly SheetRange[],
  rows: boolean,
  index: number,
): [number, number][] {
  const whole = ranges
    .filter((r) => (rows ? r.c0 === 0 && r.c1 >= LAST_COL : r.r0 === 0 && r.r1 >= LAST_ROW))
    .map((r): [number, number] => (rows ? [r.r0, r.r1] : [r.c0, r.c1]))
    .sort((a, b) => a[0] - b[0]);
  if (!whole.some(([a, b]) => index >= a && index <= b)) return [[index, index]];
  const runs: [number, number][] = [];
  for (const [a, b] of whole) {
    const last = runs.at(-1);
    if (last && a <= last[1] + 1) last[1] = Math.max(last[1], b);
    else runs.push([a, b]);
  }
  return runs;
}

/** AutoFit Column Width: whole columns fit all their cells, selected cells only themselves. */
export function fitColumns(sheet: number, r: SheetRange): SheetCommand {
  const whole = r.r0 === 0 && r.r1 >= LAST_ROW;
  return {
    cmd: 'autofit',
    sheet,
    rows: false,
    first: r.c0,
    last: r.c1,
    ...(whole ? {} : { within: [r.r0, r.r1] }),
  };
}

/** Hides the columns (rows) of `r`, or shows them and what is hidden right beside them. */
export function hideLines(
  sheet: number,
  r: SheetRange,
  rows: boolean,
  hidden: boolean,
): SheetCommand {
  const [a, b] = rows ? [r.r0, r.r1] : [r.c0, r.c1];
  const first = hidden ? a : Math.max(0, a - 1);
  return { cmd: 'hide', sheet, rows, first, last: hidden ? b : b + 1, hidden };
}
