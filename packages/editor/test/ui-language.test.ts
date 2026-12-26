import { describe, expect, it } from 'vitest';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { DocController } from '../src/controller';

/** Chart texts the engine generates are drawn again when the language of the interface changes. */
describe('DocController.setUiLanguage', () => {
  function controller(answer: () => Partial<EditResult>) {
    const sent: EditCommand[] = [];
    const pages: number[][] = [];
    const engine = {
      command: async (c: EditCommand) => {
        sent.push(c);
        return answer();
      },
    };
    const view = {
      refresh: (_: unknown, dirty: number[]) => pages.push(dirty),
      setSelection: () => {},
    };
    const errors: unknown[] = [];
    const c = new DocController(
      engine as never,
      view as never,
      {} as never,
      () => {},
      (e) => errors.push(e),
    );
    return { c, sent, pages, errors };
  }

  it('shows the pages the engine drew again', async () => {
    const { c, sent, pages } = controller(() => ({ dirty: [0, 2], selection: {} as never }));
    await c.setUiLanguage('en-US');
    expect(sent).toEqual([{ cmd: 'setUiLanguage', language: 'en-US' }]);
    expect(pages).toEqual([[0, 2]]);
  });

  it('says nothing without a document', async () => {
    const { c, pages, errors } = controller(() => {
      throw new Error('no document');
    });
    await c.setUiLanguage('en-US');
    expect(pages).toEqual([]);
    expect(errors).toEqual([]);
  });
});
