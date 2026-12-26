import type { EditCommand, EditResult } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { DocController } from '../src/controller';

/** A view whose next screen depends on where the caret was last shown. */
function setup(withStep: boolean) {
  const sent: EditCommand[] = [];
  const log: string[] = [];
  let caretY = 0;
  const engine = {
    command: async (c: EditCommand) => {
      sent.push(c);
      await new Promise((r) => setTimeout(r, 2));
      const y = c.cmd === 'moveScreen' ? c.y : 50;
      return {
        dirty: [],
        rects: [],
        selection: { anchor: { p: 0, o: 0 }, focus: { p: 0, o: 0 } },
        caret: { page: 0, x: 0, y, h: 10 },
        format: {},
      } as unknown as EditResult;
    },
  };
  const view = {
    refresh: () => {},
    setSelection: (c: EditResult['caret']) => {
      caretY = c?.y ?? 0;
      log.push(`caret ${caretY}`);
    },
    ...(withStep && {
      screenStep: (down: boolean) => ({
        page: 1,
        y: caretY + (down ? 700 : -700),
        scrollTop: 650,
      }),
      scrollToY: (top: number) => void log.push(`scroll ${top}`),
    }),
  };
  const clipboard = {
    readText: async () => '',
    writeText: async () => {},
    writeHtml: async () => {},
  };
  const c = new DocController(
    engine as never,
    view,
    clipboard,
    () => {},
    (e) => {
      throw e;
    },
  );
  const key = (k: string, shift = false) =>
    c.input({ type: 'key', key: k, ctrl: false, shift, alt: false } as never);
  return { c, key, sent, log };
}

describe('PageUp / PageDown', () => {
  it('go by one screen from the caret the keys before them left', async () => {
    const { c, key, sent, log } = setup(true);
    key('ArrowDown');
    key('PageDown');
    key('PageDown', true);
    await c.idle();
    expect(sent.map(({ cmd, ...r }) => [cmd, (r as { y?: number }).y])).toEqual([
      ['move', undefined],
      ['moveScreen', 750],
      ['moveScreen', 1450],
    ]);
    expect(sent[2]).toMatchObject({ page: 1, down: true, extend: true });
    // The window moves with the caret, before it is brought into view.
    expect(log).toEqual(['caret 50', 'scroll 650', 'caret 750', 'scroll 650', 'caret 1450']);
  });

  it('without a window to go by they move by a page', async () => {
    const { c, key, sent } = setup(false);
    key('PageUp');
    await c.idle();
    expect(sent[0]).toMatchObject({ cmd: 'move', motion: 'pageUp', extend: false });
  });
});
