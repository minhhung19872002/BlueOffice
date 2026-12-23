import { describe, expect, it } from 'vitest';
import { clipHoles, frameLayers } from '../src/arrange';

const box = (x: number, y: number, w = 100, h = 80) => ({ x, y, w, h });

describe('frameLayers', () => {
  it('stacks the frames and opens them where a canvas object is above', () => {
    const layers = frameLayers([
      { kind: 'chart', index: 0, box: box(0, 0) },
      { kind: 'slicer', index: 0, box: box(50, 40) },
      { kind: 'timeline', index: 0, box: box(60, 40) },
      { kind: 'chart', index: 1, box: box(100, 60) },
      { kind: 'smartArt', index: 0, box: box(500, 500) },
      { kind: 'shapeGroup', index: 0, box: null },
    ]);
    // Not for the chart below it, the timeline (an element too) or one elsewhere.
    expect(layers.get('slicer0')).toEqual({ z: 2, holes: [{ x: 50, y: 20, w: 100, h: 80 }] });
    expect(layers.get('timeline0')?.z).toBe(3);
    expect(layers.size).toBe(2);
  });

  it('clips nothing without holes', () => {
    expect(clipHoles(10, 10, [])).toBeUndefined();
    expect(clipHoles(100, 80, [{ x: 50, y: 20, w: 100, h: 80 }])).toBe(
      'path(nonzero, "M-24 -24H124V104H-24ZM50 20V100H150V20Z")',
    );
  });
});
