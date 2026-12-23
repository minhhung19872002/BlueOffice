import type { DisplayCommand, PageDisplayList } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { canvasFilter, recolor } from '../src/colorMode';

const page = (...commands: DisplayCommand[]): PageDisplayList => ({
  width: 100,
  height: 100,
  commands,
});
const rect: DisplayCommand = {
  op: 'fillRect',
  x: 0,
  y: 0,
  w: 50,
  h: 50,
  color: [0x44, 0x72, 0xc4, 200],
};
const path: DisplayCommand = {
  op: 'path',
  segs: ['Z'],
  fill: { type: 'solid', color: [200, 30, 30, 255] },
  stroke: null,
};
const text: DisplayCommand = {
  op: 'glyphs',
  face: 0,
  size: 12,
  x: 0,
  y: 0,
  color: [255, 255, 255, 255],
  text: 'a',
  glyphs: [],
};

describe('colour modes of the slide view', () => {
  it('Color leaves the page alone', () => {
    const p = page(rect);
    expect(recolor(p, 'color')).toBe(p);
    expect(canvasFilter('color')).toBeUndefined();
  });

  it('Grayscale: the luminance of each colour, opacity kept', () => {
    const p = page(rect);
    expect(recolor(p, 'grayscale').commands[0]).toMatchObject({ color: [110, 110, 110, 200] });
    // The display list of the engine is not touched.
    expect(p.commands[0]).toEqual(rect);
  });

  it('Black and White: white fills with an outline, black text', () => {
    const [r, s, g] = recolor(page(rect, path, text), 'blackWhite').commands;
    expect(r).toMatchObject({ color: [255, 255, 255, 200] });
    expect(s).toMatchObject({
      fill: { color: [255, 255, 255, 255] },
      stroke: { color: [0, 0, 0, 255] },
    });
    expect(g).toMatchObject({ color: [0, 0, 0, 255] });
  });
});
