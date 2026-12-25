import type { SheetHost } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { besideCell, boxChange, findNote, noteFontPx } from '../src/notes';

describe('notes', () => {
  it('have text of whole pixels of the screen', () => {
    expect(noteFontPx(10, 4 / 3, 1.25)).toBeCloseTo(17 / 1.25);
    expect(noteFontPx(10, 4 / 3, 1)).toBe(13);
    expect(noteFontPx(9, 4 / 3, 1)).toBe(12);
    expect(noteFontPx(1, 0.1, 1)).toBe(1);
  });

  it('an edge moves the side it is on', () => {
    expect(boxChange(null, 4, -3)).toEqual({ by: [4, -3], size: [0, 0] });
    expect(boxChange([1, 1], 4, -3)).toEqual({ by: [0, 0], size: [4, -3] });
    // The left side goes with the pointer, the right one stays.
    const left = boxChange([-1, 0], 4, -3);
    expect([left.by[0], left.size[0]]).toEqual([4, -4]);
    expect(left.size[1]).toBeCloseTo(0);
  });

  it('comes beside its cell with its own size, left of it at the edge', () => {
    const at = { x: 100, y: 60, w: 80, h: 20 };
    const size = { w: 150, h: 70 };
    expect(besideCell(at, 3, size, 1, 900)).toEqual({ x: 189, y: 53.25, ...size });
    expect(besideCell({ ...at, y: 0 }, 0, size, 1, 900).y).toBe(0.75);
    expect(besideCell({ ...at, x: 700 }, 3, size, 1, 900).x).toBe(541);
  });

  it('Next and Previous go over the sheets and round again', async () => {
    const cells = [
      [],
      [
        [1, 1],
        [4, 0],
      ],
      [[0, 3]],
    ].map((s) => s.map(([row, col]) => ({ row: row!, col: col! })));
    const host = {
      exec: async (c: { sheet: number }) => cells[c.sheet],
    } as unknown as SheetHost;
    const go = async (sheet: number, row: number, col: number, forward: boolean) => {
      const to = await findNote(host, 3, { sheet, row, col }, forward);
      return to && [to.sheet, to.row, to.col];
    };
    expect(await go(0, 0, 0, true)).toEqual([1, 1, 1]);
    expect(await go(1, 1, 1, true)).toEqual([1, 4, 0]);
    expect(await go(1, 4, 0, true)).toEqual([2, 0, 3]);
    expect(await go(2, 0, 3, true)).toEqual([1, 1, 1]);
    expect(await go(1, 1, 1, false)).toEqual([2, 0, 3]);
    // The only note of a book is found from itself.
    cells[1] = [];
    expect(await go(2, 0, 3, true)).toEqual([2, 0, 3]);
    cells[2] = [];
    expect(await go(2, 0, 3, false)).toBeNull();
  });
});
