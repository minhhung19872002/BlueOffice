import { describe, expect, it } from 'vitest';
import { dragScrollPt, dragStep } from '../src/dragScroll';
import type { AxisPane, GridGeometry } from '../src/gridView';

/** Panes of `n` drawn segments of `size` points from index `first`. */
function pane(start: number, end: number, first: number, size: number, max: number): AxisPane {
  const segs = [];
  for (let i = first, at = start; at < end && i <= max; i++, at += size)
    segs.push({ index: i, start: at, end: at + size });
  return { start, end, min: 0, max, segs } as unknown as AxisPane;
}

const grid = (firstRow: number, firstCol: number): GridGeometry => ({
  width: 390,
  height: 215,
  headerW: 30,
  headerH: 15,
  cols: [pane(30, 390, firstCol, 48, 16_383)],
  rows: [pane(15, 215, firstRow, 15, 1_048_575)],
});
const both = { rows: true, cols: true };

describe('a drag past an edge of the grid', () => {
  const g = grid(10, 2);

  it('does not scroll while the pointer is over the cells', () => {
    expect(dragStep(g, 200, 100, both)).toEqual({ rows: 0, cols: 0 });
    expect(dragScrollPt(g, { rows: 0, cols: 0 })).toEqual({ x: 0, y: 0 });
  });

  it('goes faster the further the pointer is, up to a limit', () => {
    expect(dragStep(g, 200, 220, both)).toEqual({ rows: 1, cols: 0 });
    expect(dragStep(g, 200, 250, both).rows).toBe(3);
    expect(dragStep(g, 200, 9000, both).rows).toBe(20);
    expect(dragStep(g, 20, 5, both)).toEqual({ rows: -1, cols: -1 });
    expect(dragStep(g, 9000, 100, both)).toEqual({ rows: 0, cols: 6 });
  });

  it('goes forward past the left edge of a sheet that runs from the right', () => {
    const r = { ...g, rtl: true };
    expect(dragStep(r, 200, 100, both)).toEqual({ rows: 0, cols: 0 });
    expect(dragStep(r, -10, 100, both).cols).toBe(1);
    expect(dragStep(r, -9000, 100, both).cols).toBe(6);
    // Over the row headers at the right: back.
    expect(dragStep(r, 370, 100, both).cols).toBe(-1);
  });

  it('keeps a header drag on its own axis', () => {
    expect(dragStep(g, 9000, 9000, { rows: true, cols: false }).cols).toBe(0);
    expect(dragStep(g, 9000, 9000, { rows: false, cols: true }).rows).toBe(0);
  });

  it('scrolls whole rows and columns', () => {
    expect(dragScrollPt(g, { rows: 2, cols: 1 })).toEqual({ x: 48, y: 30 });
    expect(dragScrollPt(g, { rows: -2, cols: -1 })).toEqual({ x: -48, y: -30 });
  });

  it('stops at the last row and column of the sheet', () => {
    const end = grid(1_048_575 - 5, 16_383 - 3);
    expect(dragScrollPt(end, { rows: 3, cols: 3 })).toEqual({ x: 0, y: 0 });
  });
});
