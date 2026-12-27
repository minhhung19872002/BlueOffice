import { describe, expect, it } from 'vitest';
import type { DocObject, EditCommand, EditResult, SelRect } from '@blueoffice/platform';
import { DocController, handleAt, resized } from '../src/controller';
import { objectsIn } from '../src/DocSelectionPane';

const box = { x: 100, y: 200, w: 80, h: 40 };

function setup() {
  const sent: Record<string, unknown>[] = [];
  const frames: (SelRect | null)[] = [];
  const selection = { anchor: { p: 0, o: 4 }, focus: { p: 0, o: 7 } };
  const engine = {
    command: async ({ now: _now, ...c }: EditCommand & { now?: number }) => {
      sent.push(c);
      const shape = c.cmd === 'insertShape' || c.cmd === 'click' || c.cmd === 'setDrawingFrame';
      return {
        dirty: [],
        rects: [],
        caret: null,
        selection,
        ...(c.cmd === 'historyLen' ? { count: 3 } : {}),
        ...(shape
          ? { drawing: { para: 0, at: 4, page: 0, ...box, textBox: false, anchored: true } }
          : {}),
      } as unknown as EditResult;
    },
  };
  const c = new DocController(
    engine as never,
    {
      refresh: () => {},
      setSelection: () => {},
      setObjectHandles: (f) => void frames.push(f),
    },
    { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} } as never,
    () => {},
    (e) => {
      throw e;
    },
  );
  const mouse = (type: 'down' | 'drag' | 'up', x: number, y: number) =>
    c.pointer({ type, page: 0, x, y, count: 1, shift: false } as never);
  return { c, sent, frames, mouse };
}

describe('drawing objects on the page', () => {
  it('finds the eight handles and resizes from the edge they are on', () => {
    expect(handleAt(box, 100, 200)).toEqual({ ex: -1, ey: -1 });
    expect(handleAt(box, 181, 221)).toEqual({ ex: 1, ey: 0 });
    expect(handleAt(box, 140, 220)).toBeNull();
    expect(handleAt(box, 120, 200)).toBeNull();
    expect(resized(box, { ex: -1, ey: 0 }, -20, 99)).toEqual({ x: 80, y: 200, w: 100, h: 40 });
    // Not turned inside out.
    expect(resized(box, { ex: -1, ey: 1 }, 500, 10)).toEqual({ x: 172, y: 200, w: 8, h: 50 });
  });

  it('reports a drawn shape, frames it and drags it from a handle', async () => {
    const { c, sent, frames, mouse } = setup();
    let drawn = 0;
    c.onObjectDrawn = () => (drawn += 1);
    await c.run({ cmd: 'insertShape', preset: 'rect', width: 80, height: 40 } as EditCommand);
    expect(drawn).toBe(1);
    expect(frames.at(-1)).toEqual({ page: 0, ...box });
    mouse('down', 100, 200);
    mouse('drag', 90, 190);
    expect(frames.at(-1)).toEqual({ page: 0, x: 90, y: 190, w: 90, h: 50 });
    mouse('up', 90, 190);
    await c.idle();
    expect(sent.at(-1)).toEqual({
      cmd: 'setDrawingFrame',
      para: 0,
      at: 4,
      dx: -10,
      dy: -10,
      width: 90,
      height: 50,
    });
  });

  it('moves all picked objects as one undo step; a click without a move is a click', async () => {
    const { c, sent, mouse } = setup();
    const pick = (o: number, x: number) =>
      ({
        selection: { anchor: { p: 0, o }, focus: { p: 0, o: o + 3 } },
        frame: { page: 0, x, y: 10, w: 20, h: 20 },
      }) as unknown as DocObject;
    c.picked = () => [pick(4, 10), pick(7, 60)];
    mouse('down', 65, 15);
    mouse('drag', 70, 25);
    mouse('up', 75, 35);
    await c.idle();
    // The other objects of the page are asked for as the drag begins.
    expect(sent.shift()).toEqual({ cmd: 'docObjects' });
    expect(sent).toEqual([
      { cmd: 'historyLen' },
      { cmd: 'setDrawingFrame', para: 0, at: 4, dx: 10, dy: 20 },
      { cmd: 'setDrawingFrame', para: 0, at: 7, dx: 10, dy: 20 },
      { cmd: 'mergeHistory', since: 3 },
    ]);
    sent.length = 0;
    mouse('down', 65, 15);
    mouse('up', 65, 15);
    await c.idle();
    expect(sent.map((s) => s.cmd)).toEqual(['click']);
  });

  it('Select Objects reports a click and the frame dragged, until Esc', async () => {
    const { c, frames, mouse } = setup();
    const areas: unknown[] = [];
    c.onSelectArea = (area, add) => areas.push([area, add]);
    c.armDraw('select', () => {});
    mouse('down', 90, 90);
    mouse('drag', 60, 120);
    expect(frames.at(-1)).toEqual({ page: 0, x: 60, y: 90, w: 30, h: 30 });
    mouse('up', 50, 130);
    expect(frames.at(-1)).toBeNull();
    mouse('down', 20, 20);
    mouse('up', 20, 20);
    expect(areas).toEqual([
      [{ page: 0, x: 50, y: 90, w: 40, h: 40 }, false],
      [{ page: 0, x: 20, y: 20, w: 0, h: 0 }, false],
    ]);
    expect(c.drawTool).toBe('select');
    c.cancelDraw();
    expect(c.drawTool).toBeNull();
  });

  it('a frame takes the visible floating objects wholly inside it', () => {
    const at = (name: string, frame: SelRect, more = {}) =>
      ({ name, frame, floating: true, hidden: false, ...more }) as unknown as DocObject;
    const objects = [
      at('in', { page: 0, x: 10, y: 10, w: 20, h: 20 }),
      at('part', { page: 0, x: 90, y: 10, w: 20, h: 20 }),
      at('page', { page: 1, x: 10, y: 10, w: 20, h: 20 }),
      at('hidden', { page: 0, x: 10, y: 10, w: 20, h: 20 }, { hidden: true }),
      at('inline', { page: 0, x: 10, y: 10, w: 20, h: 20 }, { floating: false }),
    ];
    const found = objectsIn(objects, { page: 0, x: 0, y: 0, w: 100, h: 100 });
    expect(found.map((o) => o.name)).toEqual(['in']);
  });
});
