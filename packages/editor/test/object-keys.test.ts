import { describe, expect, it } from 'vitest';
import type { DrawingInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { DocController } from '../src/controller';
import { nearest } from '../src/shapeFormat/gridKeys';
import { keySize, objectKey } from '../src/shapeFormat/objectKeys';

const key = (key: string, mods: Partial<{ ctrl: boolean; shift: boolean; alt: boolean }> = {}) => ({
  key,
  ctrl: false,
  shift: false,
  alt: false,
  ...mods,
});

/** A floating shape of 80 × 40 pt the fake engine moves, sizes and turns. */
function setup(over: Partial<DrawingInfo> = {}) {
  const sent: Record<string, unknown>[] = [];
  const d = {
    para: 0,
    at: 4,
    page: 0,
    x: 100,
    y: 200,
    w: 80,
    h: 40,
    rotation: 0,
    textBox: false,
    anchored: true,
    ...over,
  };
  let on = true;
  const engine = {
    command: async ({ now: _now, ...c }: EditCommand & { now?: number }) => {
      sent.push(c);
      if (c.cmd === 'setDrawingFrame') {
        d.x += c.dx ?? 0;
        d.y += c.dy ?? 0;
        d.w = c.width ?? d.w;
        d.h = c.height ?? d.h;
      }
      if (c.cmd === 'setDrawingLayout') d.rotation = c.rotation ?? d.rotation;
      if (c.cmd === 'insertShape' || c.cmd === 'click') on = true;
      if (c.cmd === 'move') on = false;
      const o = on ? 7 : 9;
      return {
        dirty: [],
        rects: [],
        caret: null,
        selection: { anchor: { p: 0, o: on ? 4 : o }, focus: { p: 0, o } },
        ...(c.cmd === 'historyLen' ? { count: 3 } : {}),
        ...(on && c.cmd !== 'historyLen' ? { drawing: { ...d } } : {}),
      } as unknown as EditResult;
    },
  };
  const c = new DocController(
    engine as never,
    { refresh: () => {}, setSelection: () => {}, setObjectHandles: () => {} },
    { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} } as never,
    () => {},
    (e) => {
      throw e;
    },
  );
  const press = (...k: Parameters<typeof key>) => c.input({ type: 'key', ...key(...k) });
  return { c, d, sent, press };
}

const select = { cmd: 'click', page: 0, x: 110, y: 210, extend: false, count: 1 } as const;

describe('keys of a selected object', () => {
  it('tells what each key does', () => {
    expect(objectKey(key('ArrowUp'))).toEqual({ do: 'move', dx: 0, dy: -6 });
    expect(objectKey(key('ArrowRight', { ctrl: true }))).toEqual({ do: 'move', dx: 0.75, dy: 0 });
    expect(objectKey(key('ArrowUp', { shift: true }))).toEqual({ do: 'size', dw: 0, dh: 6 });
    expect(objectKey(key('ArrowLeft', { alt: true }))).toEqual({ do: 'turn', by: -15 });
    // Not taken from other commands.
    expect(objectKey(key('ArrowDown', { alt: true }))).toBeNull();
    expect(objectKey(key('ArrowLeft', { alt: true, shift: true }))).toBeNull();
    expect(objectKey(key('Delete'))).toBeNull();
    expect(objectKey(key('Enter', { ctrl: true }))).toBeNull();
  });

  it('keeps the proportions of a picture and a least size', () => {
    const d = { w: 80, h: 40 } as DrawingInfo;
    expect(keySize(d, 20, 0)).toEqual({ width: 100, height: 40 });
    expect(keySize({ ...d, picture: true } as never, 20, 0)).toEqual({ width: 100, height: 50 });
    expect(keySize(d, 0, -500)).toEqual({ width: 80, height: 8 });
    // A level line has no height: it stays so.
    expect(keySize({ ...d, h: 0 }, 6, 0)).toEqual({ width: 86, height: 0 });
  });

  it('moves, sizes and turns; keys pressed quickly add up', async () => {
    const { c, d, sent, press } = setup();
    await c.run(select);
    press('ArrowRight');
    press('ArrowRight');
    press('ArrowDown', { ctrl: true });
    press('ArrowRight', { shift: true });
    press('ArrowRight', { shift: true });
    press('ArrowLeft', { alt: true });
    press('ArrowLeft', { alt: true });
    await c.idle();
    expect(d).toMatchObject({ x: 112, y: 200.75, w: 92, h: 40, rotation: -30 });
    // Esc: back to the text; then the arrows are the caret's again.
    press('Escape');
    await c.idle();
    expect(sent.at(-1)).toEqual({ cmd: 'move', motion: 'right' });
    press('ArrowLeft');
    await c.idle();
    expect(sent.at(-1)?.cmd).toBe('move');
    expect(d.x).toBe(112);
  });

  it('an object in line with the text leaves the keys to the text', async () => {
    const { c, sent, press } = setup({ anchored: false });
    await c.run(select);
    press('ArrowRight');
    await c.idle();
    expect(sent.at(-1)?.cmd).toBe('move');
  });

  it('Enter opens the text of a text box and never replaces a shape', async () => {
    const box = setup({ textBox: true });
    await box.c.run(select);
    box.press('Enter');
    await box.c.idle();
    expect(box.sent.at(-1)).toMatchObject({ cmd: 'click', x: 140, y: 220 });
    const shape = setup();
    await shape.c.run(select);
    const before = shape.sent.length;
    shape.press('Enter');
    await shape.c.idle();
    expect(shape.sent).toHaveLength(before);
  });

  it('Enter inserts the shape to draw at its default size, one undo step', async () => {
    const { c, sent, press } = setup();
    let ended = 0;
    c.armDraw(
      { cmd: 'insertShape', preset: 'rect', width: 72, height: 72 } as never,
      () => (ended += 1),
    );
    press('Enter');
    await c.idle();
    expect(sent.map((s) => s.cmd)).toEqual(['historyLen', 'insertShape', 'mergeHistory']);
    expect(sent[1]).toMatchObject({ width: 72, height: 72 });
    expect(c.drawArming).toBe(false);
    expect(ended).toBe(1);
  });
});

describe('arrows in a panel of tiles', () => {
  // Two rows of three tiles; the second row has two.
  const tiles = [0, 1, 2, 3, 4].map((i) => ({
    left: (i % 3) * 30,
    top: Math.floor(i / 3) * 24,
    width: 28,
    height: 22,
  }));
  it('go to the tile on that side', () => {
    expect(nearest(tiles[0]!, tiles, 1, 0)).toBe(1);
    expect(nearest(tiles[4]!, tiles, -1, 0)).toBe(3);
    expect(nearest(tiles[1]!, tiles, 0, 1)).toBe(4);
    expect(nearest(tiles[3]!, tiles, 0, -1)).toBe(0);
    expect(nearest(tiles[0]!, tiles, -1, 0)).toBe(-1);
  });
});
