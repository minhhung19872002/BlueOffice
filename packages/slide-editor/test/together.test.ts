import type { EngineHost, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { expect, it } from 'vitest';
import { SlideController } from '../src/controller';

function deck() {
  const log: string[] = [];
  const seen: SlideEditResult[] = [];
  const errors: unknown[] = [];
  const engine = {
    slideCommand: (c: SlideCommand) => {
      log.push(c.cmd);
      if (c.cmd === 'slideOutline') return Promise.resolve({ slides: [] });
      if (c.cmd === 'undo') return Promise.reject(new Error('no'));
      const slide = c.cmd === 'goTo' ? c.slide : 0;
      const dirty = c.cmd === 'setText' ? [c.id] : [];
      return Promise.resolve({ info: {}, slide, dirty, slidesChanged: false });
    },
  } as unknown as EngineHost;
  const ctrl = new SlideController(
    engine,
    (r) => seen.push(r),
    (e) => errors.push(e),
  );
  return { ctrl, log, seen, errors };
}

it('many commands are reported once, with all they changed', async () => {
  const d = deck();
  const n = d.ctrl.together(async (run) => {
    await run({ cmd: 'setText', id: 3, text: 'a' });
    await run({ cmd: 'setText', id: 7, text: 'b' });
    await run({ cmd: 'goTo', slide: 5 });
    await run({ cmd: 'slideOutline', from: 0, to: 1 });
    return 2;
  });
  // What is asked for meanwhile waits for all of them.
  const later = d.ctrl.run({ cmd: 'redo' });
  expect(await n).toBe(2);
  await later;
  expect(d.log).toEqual(['setText', 'setText', 'goTo', 'slideOutline', 'redo']);
  expect(d.seen).toHaveLength(2);
  expect(d.seen[0]).toMatchObject({ slide: 5, dirty: [3, 7] });
});

it('what was done before a failure is reported, and the next command runs', async () => {
  const d = deck();
  const n = await d.ctrl.together(async (run) => {
    await run({ cmd: 'setText', id: 3, text: 'a' });
    await run({ cmd: 'undo' });
    return 1;
  });
  expect(n).toBeNull();
  expect(d.errors).toHaveLength(1);
  expect(d.seen.map((r) => r.dirty)).toEqual([[3]]);
  await d.ctrl.run({ cmd: 'redo' });
  expect(d.seen).toHaveLength(2);
});
