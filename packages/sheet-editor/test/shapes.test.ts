import { describe, expect, it } from 'vitest';
import { dragChange, dragChanges, keyChange } from '../src/shapes';

const box = { x: 10, y: 20, w: 100, h: 50 };

describe('the frame of a picture or shape', () => {
  it('moves whole, or by the edges of a handle', () => {
    expect(dragChange(box, null, 5, -3, false)).toEqual({ by: [5, -3], size: [0, 0] });
    // Shift: along the row or the column only.
    expect(dragChange(box, null, 5, -3, true)).toEqual({ by: [5, 0], size: [0, 0] });
    expect(dragChange(box, [1, 0], 5, 9, false)).toEqual({ by: [0, 0], size: [5, 0] });
    expect(dragChange(box, [-1, -1], 5, 9, false)).toEqual({ by: [5, 9], size: [-5, -9] });
  });

  it('keeps the proportions from a corner only', () => {
    expect(dragChange(box, [1, 1], 20, 1, true)).toEqual({ by: [0, 0], size: [20, 10] });
    expect(dragChange(box, [-1, -1], -20, 0, true)).toEqual({ by: [-20, -10], size: [20, 10] });
    expect(dragChange(box, [1, 0], 20, 0, true)).toEqual({ by: [0, 0], size: [20, 0] });
  });

  it('never turns inside out, and a flat line stays flat', () => {
    expect(dragChange(box, [1, 1], -500, -500, false).size).toEqual([-99, -49]);
    expect(dragChange({ ...box, h: 0 }, [1, 1], 10, 0, false).size).toEqual([10, 0]);
  });

  it('follows the arrow keys', () => {
    expect(keyChange('ArrowLeft', false, box, 0.75)).toEqual({ by: [-0.75, 0], size: [0, 0] });
    expect(keyChange('ArrowUp', true, box, 0.75)).toEqual({ by: [0, -2.5], size: [0, 5] });
    const back = keyChange('ArrowDown', true, { ...box, h: 55 }, 0.75)!;
    expect(back.by[1]).toBeCloseTo(2.5);
    expect(back.size[1]).toBeCloseTo(-5);
    expect(keyChange('Enter', false, box, 0.75)).toBeNull();
  });

  it('sizes the other selected objects by as much of their own size', () => {
    const objects = [
      { index: 4, rect: box, lockAspect: false },
      { index: 7, rect: { x: 300, y: 20, w: 200, h: 25 }, lockAspect: false },
    ];
    const drag = { index: 4, dx: 10, dy: 10, shift: false };
    expect(dragChanges(objects, { ...drag, handle: [1, 1] })).toEqual([
      { by: [0, 0], size: [10, 10] },
      { by: [0, 0], size: [20, 5] },
    ]);
    expect(dragChanges(objects, { ...drag, handle: null })).toEqual([
      { by: [10, 10], size: [0, 0] },
      { by: [10, 10], size: [0, 0] },
    ]);
  });
});
