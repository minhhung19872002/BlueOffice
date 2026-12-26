import type { TableFrame, TableFrameCell } from '@blueoffice/platform';

/** Grid lines of the caret's row (or of the whole part on the page): line and position. */
export function columnLines(f: TableFrame, row: number | null = f.row): [number, number][] {
  const at = new Map<number, number>();
  for (const c of f.cells) {
    at.set(c.from, c.x);
    at.set(c.to, c.x + c.w);
  }
  // Cells merged from the rows above carry no text of their own: lines inside a wide cell of
  // the row are not its lines, all others are.
  const wide = row === null ? [] : f.cells.filter((c) => c.row === row && c.to - c.from > 1);
  return [...at]
    .filter(([line]) => !wide.some((c) => line > c.from && line < c.to))
    .sort((a, b) => a[0] - b[0]);
}

/** Rows on the page: number, top and bottom. */
export function rowLines(f: TableFrame): { row: number; top: number; bottom: number }[] {
  const tops = new Map<number, number>();
  let end = 0;
  for (const c of f.cells) {
    tops.set(c.row, Math.min(tops.get(c.row) ?? Infinity, c.y));
    end = Math.max(end, c.y + c.h);
  }
  const rows = [...tops].sort((a, b) => a[0] - b[0]);
  return rows.map(([row, top], i) => ({ row, top, bottom: rows[i + 1]?.[1] ?? end }));
}

/** Outer box of the table's part on the page. */
export function frameBox(f: TableFrame) {
  const x = Math.min(...f.cells.map((c) => c.x));
  const y = Math.min(...f.cells.map((c) => c.y));
  const right = Math.max(...f.cells.map((c) => c.x + c.w));
  const bottom = Math.max(...f.cells.map((c) => c.y + c.h));
  return { x, y, w: right - x, h: bottom - y };
}

/** A line under the pointer that can be dragged, with the stretch of it at the cell. */
export type Grip =
  | { kind: 'column'; line: number; at: number; from: number; length: number }
  | { kind: 'row'; row: number; at: number; from: number; length: number; top: number };

/** The line within `reach` points of a point; a column wins at a crossing. */
export function gripAt(f: TableFrame, x: number, y: number, reach: number): Grip | null {
  const column = (c: TableFrameCell, line: number, at: number): Grip => ({
    kind: 'column',
    line,
    at,
    from: c.y,
    length: c.h,
  });
  for (const c of f.cells) {
    if (y < c.y || y > c.y + c.h) continue;
    if (Math.abs(x - c.x - c.w) <= reach) return column(c, c.to, c.x + c.w);
    if (c.from === 0 && Math.abs(x - c.x) <= reach) return column(c, 0, c.x);
  }
  const rows = rowLines(f);
  for (const c of f.cells) {
    const bottom = c.y + c.h;
    if (x < c.x || x > c.x + c.w || Math.abs(y - bottom) > reach) continue;
    // A merged cell ends with its last row.
    const r = rows.find((v) => Math.abs(v.bottom - bottom) < 0.5);
    if (r) return { kind: 'row', row: r.row, at: bottom, from: c.x, length: c.w, top: r.top };
  }
  return null;
}
