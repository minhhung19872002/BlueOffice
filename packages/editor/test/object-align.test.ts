import { describe, expect, it } from 'vitest';
import { alignMove, around, distributeMoves, GRID_DEFAULT, snapBox } from '../src/objectAlign';

const page = { x: 0, y: 0, w: 612, h: 792 };
const margin = { x: 72, y: 72, w: 468, h: 648 };
const box = (x: number, w: number, y = 100, h = 40) => ({ x, y, w, h });
const three = [box(50, 60), box(150, 70), box(320, 80)];

describe('aligning several objects', () => {
  it('takes the box around them, or the page', () => {
    const area = around(three);
    expect(three.map((b) => b.x + alignMove(b, 'right', area).dx)).toEqual([340, 330, 320]);
    expect(three.map((b) => b.x + alignMove(b, 'center', page).dx)).toEqual([276, 271, 266]);
  });

  it('spreads them as the desktop does', () => {
    const at = (area?: typeof page) =>
      distributeMoves(three, 'horizontal', area).map((m, i) => three[i]!.x + m.dx);
    expect(at()).toEqual([50, 180, 320]);
    expect(at(page)).toEqual([100.5, 261, 431.5]);
  });
});

describe('a dragged object', () => {
  it('stops at other objects when that is on', () => {
    const others = [box(200, 300, 50, 40)];
    const at = (snapObjects: boolean) =>
      snapBox(box(252, 400, 30, 30), 4, {
        page,
        margin,
        settings: { ...GRID_DEFAULT, snapObjects },
        gridShown: false,
        others,
      });
    expect(at(true)).toMatchObject({ x: 250, guides: { x: [250] } });
    expect(at(false).x).toBe(252);
  });

  const snap = (b: ReturnType<typeof box>, more = {}, gridShown = false) =>
    snapBox(b, 4, { page, margin, settings: { ...GRID_DEFAULT, ...more }, gridShown });

  it('stops at the margins and at the middle of the page', () => {
    expect(snap(box(69, 100, 300))).toEqual({ x: 72, y: 300, guides: { x: [72], y: [] } });
    expect(snap(box(438, 100, 300)).x).toBe(440);
    expect(snap(box(258, 100, 300))).toMatchObject({ x: 256, guides: { x: [306] } });
    expect(snap(box(69, 100, 300), { guides: false }).x).toBe(69);
  });

  it('stays on the grid when it is shown', () => {
    expect(snap(box(100, 50, 300), {}, true)).toMatchObject({ x: 99, y: 297 });
    expect(snap(box(100, 50, 300), { snapHidden: true }).x).toBe(99);
  });
});
