import { describe, expect, it } from 'vitest';
import type { SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { SlideController } from '../src/controller';

/** Chart texts the engine generates are drawn again when the language of the interface changes. */
describe('SlideController.setUiLanguage', () => {
  it('reports the slides the engine drew again, and only those', async () => {
    const sent: SlideCommand[] = [];
    const shown: number[][] = [];
    const answers: (number[] | null)[] = [[], [0, 1], null];
    const engine = {
      slideCommand: async (c: SlideCommand) => {
        sent.push(c);
        const dirty = answers.shift();
        if (!dirty) throw new Error('no document');
        return { dirty } as SlideEditResult;
      },
    };
    const errors: unknown[] = [];
    const c = new SlideController(
      engine as never,
      (r) => shown.push(r.dirty),
      (e) => errors.push(e),
    );
    await c.setUiLanguage('vi-VN');
    await c.setUiLanguage('en-US');
    await c.setUiLanguage('vi-VN');
    expect(sent.map((s) => (s as { language: string }).language)).toEqual([
      'vi-VN',
      'en-US',
      'vi-VN',
    ]);
    expect(shown).toEqual([[0, 1]]);
    expect(errors).toEqual([]);
  });
});
