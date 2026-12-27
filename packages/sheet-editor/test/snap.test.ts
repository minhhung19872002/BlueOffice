import { describe, expect, it } from 'vitest';
import { snapDrag } from '../src/snap';

const box = { x: 10, y: 10, w: 40, h: 20 };
const grid = { xs: [0, 48, 96], ys: [0, 15, 30, 45] };

describe('snapDrag', () => {
  it('puts the corner of a moved object on the nearest cell corner', () => {
    expect(snapDrag(box, null, [30, 9], grid, [])).toEqual([38, 5]);
  });
  it('sizes with the held edge only', () => {
    expect(snapDrag(box, [1, 0], [20, 7], grid, [])).toEqual([-2, 7]);
    expect(snapDrag(box, [1, 1], [44, 1], grid, [])).toEqual([46, 0]);
  });
  it('meets another object close by, from either side', () => {
    const other = { x: 100, y: 200, w: 50, h: 50 };
    expect(snapDrag(box, null, [47, 40], null, [other])).toEqual([50, 40]);
    expect(snapDrag(box, null, [20, 40], null, [other])).toEqual([20, 40]);
  });
});
