import type { DrawingInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { DocController } from '../src/controller';
import { dragged, inFrame, knobSide, onKnob, turnTo } from '../src/objectHandles';
import { shapeTool } from '../src/shapeFormat/catalog';

const box = { x: 100, y: 200, w: 80, h: 40 };

function setup(more: Partial<DrawingInfo> = {}, story?: string) {
  const sent: Record<string, unknown>[] = [];
  const turns: unknown[] = [];
  const drawing = { para: 0, at: 4, page: 0, ...box, textBox: false, anchored: true, ...more };
  const engine = {
    command: async ({ now: _now, ...c }: EditCommand & { now?: number }) => {
      sent.push(c);
      return {
        dirty: [],
        rects: [],
        caret: null,
        selection: { anchor: { p: 0, o: 4 }, focus: { p: 0, o: 7 } },
        ...(c.cmd === 'historyLen' ? { count: 3 } : {}),
        drawing,
        ...(story ? { story: { kind: story } } : {}),
      } as unknown as EditResult;
    },
  };
  const c = new DocController(
    engine as never,
    {
      refresh: () => {},
      setSelection: () => {},
      setObjectHandles: (_f, _s, turn) => void turns.push(turn),
    },
    { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} } as never,
    () => {},
    (e) => {
      throw e;
    },
  );
  const mouse = (type: 'down' | 'drag' | 'up', x: number, y: number, shift = false) =>
    c.pointer({ type, page: 0, x, y, count: 1, shift } as never);
  return { c, sent, turns, mouse };
}

describe('turning and sizing handles', () => {
  it('puts the turning handle above the object, or below at the top of the page', () => {
    const d = { ...box, rotation: 0 } as DrawingInfo;
    expect(knobSide(d)).toBe('top');
    expect(onKnob(d, 140, 182)).toBe(true);
    expect(onKnob(d, 140, 150)).toBe(false);
    expect(knobSide({ ...box, y: 5, rotation: 0 })).toBe('bottom');
    // A group does not turn.
    expect(onKnob({ ...box } as DrawingInfo, 140, 182)).toBe(false);
  });

  it('turns to where the handle is dragged, by 15° with Shift', () => {
    expect(turnTo(box, 'top', 140, 100, false)).toBe(0);
    expect(turnTo(box, 'top', 300, 220, false)).toBe(90);
    expect(turnTo(box, 'bottom', 140, 400, false)).toBe(0);
    expect(turnTo(box, 'top', 190, 100, false)).toBe(23);
    expect(turnTo(box, 'top', 190, 100, true)).toBe(30);
  });

  it('sizes a turned object along its own axes, the side across staying in place', () => {
    const d = { ...box, rotation: 90 };
    // Turned a quarter, its right edge is at the bottom: dragged down it gets wider.
    const to = dragged(d, { ex: 1, ey: 0 }, 0, 20, false);
    expect([to.w, to.h]).toEqual([100, 40]);
    const left = (b: typeof box) => {
      // The middle of the left edge, as seen.
      const c = { x: b.x + b.w / 2, y: b.y + b.h / 2 };
      return [c.x, c.y - b.w / 2];
    };
    expect(left(to)[0]).toBeCloseTo(left(box)[0]!);
    expect(left(to)[1]).toBeCloseTo(left(box)[1]!);
    expect(inFrame(d, 140, 260).x).toBeCloseTo(180);
  });

  it('keeps the proportions of a corner drag when asked', () => {
    const to = dragged(box, { ex: 1, ey: 1 }, 40, 0, true);
    expect(to).toEqual({ x: 100, y: 200, w: 120, h: 60 });
  });

  it('sends the turn once, when the drag ends', async () => {
    const { c, sent, turns, mouse } = setup({ rotation: 0 });
    await c.run({ cmd: 'selectDrawing' } as unknown as EditCommand);
    sent.length = 0;
    mouse('down', 140, 182);
    mouse('drag', 200, 220);
    expect(turns.at(-1)).toMatchObject({ degrees: 90 });
    mouse('up', 200, 220);
    await c.idle();
    expect(sent).toEqual([{ cmd: 'setDrawingLayout', rotation: 90 }]);
  });
});

describe('drawing the shapes of the gallery', () => {
  it('draws an arrow in the direction of the drag, one undo step', async () => {
    const { c, sent, mouse } = setup();
    c.armDraw(shapeTool('lineArrow'), () => {});
    // To the left and level: a line has no least height.
    mouse('down', 180, 200);
    mouse('up', 100, 200);
    await c.idle();
    expect(sent.map((s) => s.cmd)).toEqual([
      'historyLen',
      'click',
      'insertShape',
      'selectDrawing',
      'shapeLineFormat',
      'pictureFlip',
      'mergeHistory',
    ]);
    expect(sent[2]).toEqual({
      cmd: 'insertShape',
      preset: 'straightConnector1',
      width: 80,
      height: 1,
    });
    expect(sent[4]).toEqual({ cmd: 'shapeLineFormat', head: null, tail: { kind: 'triangle' } });
    expect(sent[5]).toEqual({ cmd: 'pictureFlip', axis: 'horizontal' });
  });

  it('draws a plain shape without follow-up commands', async () => {
    const { c, sent, mouse } = setup();
    c.armDraw(shapeTool('heart'), () => {});
    mouse('down', 100, 200);
    mouse('up', 180, 240);
    await c.idle();
    expect(sent.map((s) => s.cmd)).not.toContain('pictureFlip');
    expect(sent.find((s) => s.cmd === 'insertShape')).toMatchObject({
      preset: 'heart',
      width: 80,
      height: 40,
    });
  });

  // A click in the text would close the header: what is drawn belongs to the header.
  it('draws into the header that is open, wherever it is drawn', async () => {
    const { c, sent, mouse } = setup({}, 'header');
    await c.run({ cmd: 'state' });
    sent.length = 0;
    c.armDraw(shapeTool('heart'), () => {});
    mouse('down', 100, 300);
    mouse('up', 180, 340);
    await c.idle();
    const names = sent.map((s) => s.cmd);
    expect(names).toContain('insertShape');
    expect(names).not.toContain('click');
    expect(sent.find((s) => s.cmd === 'setDrawingFrame')).toMatchObject({ dx: 0, dy: 100 });
  });
});
