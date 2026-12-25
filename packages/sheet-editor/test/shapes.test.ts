import { describe, expect, it } from 'vitest';
import { sizeCommands } from '../src/shapeTabs';
import { cursorOf, dragChange, dragChanges, keyChange, turnAt, turnedChange } from '../src/shapes';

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

  it('one side typed for several objects sizes each, charts too', () => {
    const of = [
      { kind: 'shapeGroup' as const, index: 2, rect: { x: 0, y: 0, w: 100, h: 50 } },
      { kind: 'shapeGroup' as const, index: 3, rect: box, lockAspect: true },
      { kind: 'chart' as const, index: 0, rect: { x: 9, y: 9, w: 260, h: 150 } },
    ];
    const done = { sheet: 1, by: [0, 0] };
    expect(sizeCommands(1, of, 'w', 150)).toEqual([
      { ...done, cmd: 'moveShape', index: 2, size: [50, 0] },
      { ...done, cmd: 'moveShape', index: 3, size: [50, 25] },
      { ...done, cmd: 'moveChartBy', index: 0, size: [-110, 0] },
    ]);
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
      { id: 4, rect: box, lockAspect: false },
      { id: 7, rect: { x: 300, y: 20, w: 200, h: 25 }, lockAspect: false },
    ];
    const drag = { id: 4, dx: 10, dy: 10, shift: false };
    expect(dragChanges(objects, { ...drag, handle: [1, 1] })).toEqual([
      { by: [0, 0], size: [10, 10] },
      { by: [0, 0], size: [20, 5] },
    ]);
    expect(dragChanges(objects, { ...drag, handle: null })).toEqual([
      { by: [10, 10], size: [0, 0] },
      { by: [10, 10], size: [0, 0] },
    ]);
  });

  it('keeps the corner opposite the handle of a turned object where it is', () => {
    const corner = (b: typeof box, deg: number) => {
      const a = (deg * Math.PI) / 180;
      const [cx, cy, x, y] = [b.x + b.w / 2, b.y + b.h / 2, -b.w / 2, -b.h / 2];
      return [
        cx + x * Math.cos(a) - y * Math.sin(a),
        cy + x * Math.sin(a) + y * Math.cos(a),
      ] as const;
    };
    const [c] = dragChanges([{ id: 0, rect: box, lockAspect: false, rotation: 30 }], {
      id: 0,
      handle: [1, 1],
      dx: 12,
      dy: 7,
      shift: false,
    });
    const now = {
      x: box.x + c!.by[0],
      y: box.y + c!.by[1],
      w: box.w + c!.size[0],
      h: box.h + c!.size[1],
    };
    expect(corner(now, 30)[0]).toBeCloseTo(corner(box, 30)[0]);
    expect(corner(now, 30)[1]).toBeCloseTo(corner(box, 30)[1]);
    // The corner held went where the mouse did.
    const far = (b: typeof box, deg: number) => {
      const [x, y] = corner(b, deg);
      return [2 * (b.x + b.w / 2) - x, 2 * (b.y + b.h / 2) - y] as const;
    };
    expect(far(now, 30)[0] - far(box, 30)[0]).toBeCloseTo(12);
    expect(far(now, 30)[1] - far(box, 30)[1]).toBeCloseTo(7);
    const flat = { by: [1, 2] as [number, number], size: [3, 4] as [number, number] };
    expect(turnedChange(flat, 0)).toBe(flat);
  });

  it('turns by whole degrees, with Shift by 15', () => {
    expect(turnAt(0, -10, false)).toBe(0);
    expect(turnAt(10, 0, false)).toBe(90);
    expect(turnAt(-10, 0, false)).toBe(270);
    expect(turnAt(5, -10, false)).toBe(27);
    expect(turnAt(5, -10, true)).toBe(30);
    expect(cursorOf([1, 0])).toBe('ew-resize');
    expect(cursorOf([1, 0], 90)).toBe('ns-resize');
    expect(cursorOf([-1, -1])).toBe('nwse-resize');
    expect(cursorOf([1, -1])).toBe('nesw-resize');
  });
});
