import { describe, expect, it } from 'vitest';
import { clipBetween } from '../src/ScreenClipDialog';

describe('screen clipping', () => {
  it('is the rectangle between the points, either way, inside the picture', () => {
    expect(clipBetween({ x: 10, y: 20 }, { x: 110, y: 70 }, 320, 200)).toEqual({
      x: 10,
      y: 20,
      w: 100,
      h: 50,
    });
    expect(clipBetween({ x: 110, y: 70 }, { x: 10, y: 20 }, 320, 200)).toEqual({
      x: 10,
      y: 20,
      w: 100,
      h: 50,
    });
    expect(clipBetween({ x: -5, y: 150 }, { x: 400, y: 260 }, 320, 200)).toEqual({
      x: 0,
      y: 150,
      w: 320,
      h: 50,
    });
  });
});
