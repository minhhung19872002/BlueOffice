import { describe, expect, it } from 'vitest';
import { fitColumns, hideLines, linesAtEdge } from '../src/edgeLines';

const cols = (c0: number, c1: number) => ({ r0: 0, c0, r1: 999, c1 });

describe('the edge of a column', () => {
  it('moves all wholly selected columns when it is one of them', () => {
    expect(linesAtEdge([cols(0, 0), cols(2, 2)], false, 2)).toEqual([
      [0, 0],
      [2, 2],
    ]);
    expect(linesAtEdge([cols(2, 3), cols(0, 1)], false, 1)).toEqual([[0, 3]]);
  });

  it('moves alone when it is not selected, or only cells are', () => {
    expect(linesAtEdge([cols(0, 2), cols(4, 4)], false, 3)).toEqual([[3, 3]]);
    expect(linesAtEdge([{ r0: 0, c0: 0, r1: 2, c1: 2 }], false, 1)).toEqual([[1, 1]]);
    expect(linesAtEdge([cols(0, 0), { r0: 0, c0: 2, r1: 2, c1: 2 }], false, 0)).toEqual([[0, 0]]);
  });
});

it('fits selected cells to themselves', () => {
  expect(fitColumns(0, cols(1, 2))).not.toHaveProperty('within');
  expect(fitColumns(0, { r0: 3, c0: 1, r1: 5, c1: 2 })).toMatchObject({ within: [3, 5] });
});

it('shows what is hidden beside the selected columns', () => {
  expect(hideLines(0, cols(2, 3), false, true)).toMatchObject({ first: 2, last: 3 });
  expect(hideLines(0, cols(2, 3), false, false)).toMatchObject({ first: 1, last: 4 });
});
