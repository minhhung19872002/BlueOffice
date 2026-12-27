import type { TableFrame } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { columnLines, frameBox, gripAt, rowLines } from '../src/tableFrame';

// Two columns under a cell across both; the second row's last cell runs down to the third row.
const frame: TableFrame = {
  page: 0,
  para: 3,
  row: 1,
  text: [105, 145],
  margins: [5, 5],
  rtl: false,
  starts: true,
  ends: true,
  cells: [
    { row: 0, from: 0, to: 2, x: 100, y: 200, w: 100, h: 20 },
    { row: 1, from: 0, to: 1, x: 100, y: 220, w: 50, h: 30 },
    { row: 1, from: 1, to: 2, x: 150, y: 220, w: 50, h: 50 },
    { row: 2, from: 0, to: 1, x: 100, y: 250, w: 50, h: 20 },
  ],
};

describe('table frame', () => {
  it('gives the lines of the caret row and of every row', () => {
    expect(columnLines(frame)).toEqual([
      [0, 100],
      [1, 150],
      [2, 200],
    ]);
    // A line inside a cell across columns is none of its row.
    expect(columnLines({ ...frame, row: 0 }).map((l) => l[0])).toEqual([0, 2]);
    expect(rowLines(frame)).toEqual([
      { row: 0, top: 200, bottom: 220 },
      { row: 1, top: 220, bottom: 250 },
      { row: 2, top: 250, bottom: 270 },
    ]);
    expect(frameBox(frame)).toEqual({ x: 100, y: 200, w: 100, h: 70 });
  });

  it('takes the line under the pointer, not one inside a merged cell', () => {
    expect(gripAt(frame, 151, 230, 2.5)).toMatchObject({ kind: 'column', line: 1, from: 220 });
    expect(gripAt(frame, 150, 210, 2.5)).toBeNull();
    expect(gripAt(frame, 99, 210, 2.5)).toMatchObject({ kind: 'column', line: 0 });
    expect(gripAt(frame, 120, 249, 2.5)).toMatchObject({ kind: 'row', row: 1, top: 220 });
    expect(gripAt(frame, 175, 250, 2.5)).toBeNull();
    // The merged cell ends with the last row.
    expect(gripAt(frame, 175, 271, 2.5)).toMatchObject({ kind: 'row', row: 2, top: 250 });
    expect(gripAt(frame, 120, 235, 2.5)).toBeNull();
  });
});
