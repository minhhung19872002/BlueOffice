import { describe, expect, it } from 'vitest';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { DocController, type DocSteps } from '../src/controller';

/**
 * A save waits for `idle()`. An operation of several queued commands (insert a picture,
 * swap its data, merge the history) leaves the queue empty between its steps, so without
 * `atomic` a save could slip in between them (the icon insertion saved a placeholder and the
 * document was modified again right after the save).
 */
describe('DocController.atomic', () => {
  function controller() {
    const sent: string[] = [];
    const engine = {
      command: async (c: EditCommand) => {
        sent.push(c.cmd);
        await new Promise((r) => setTimeout(r, 2));
        return { cmd: c.cmd } as unknown as EditResult;
      },
    };
    const view = { refresh: () => {}, setSelection: () => {} };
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
      () => {},
    );
    return { c, sent };
  }

  async function steps(c: DocSteps) {
    await c.run({ cmd: 'insertText', text: 'a' } as EditCommand);
    // A pause between steps, like rendering a PNG between two engine calls.
    await new Promise((r) => setTimeout(r, 15));
    await c.run({ cmd: 'insertText', text: 'b' } as EditCommand);
  }

  it('idle waits for an atomic operation as a whole', async () => {
    const { c, sent } = controller();
    void c.atomic(steps);
    await new Promise((r) => setTimeout(r, 5));
    await c.idle();
    sent.push('save');
    expect(sent).toEqual(['insertText', 'insertText', 'save']);
  });

  it('without it a save can come between the steps (the race this prevents)', async () => {
    const { c, sent } = controller();
    void steps(c);
    await new Promise((r) => setTimeout(r, 5));
    await c.idle();
    sent.push('save');
    expect(sent).toEqual(['insertText', 'save']);
  });

  it('a failed atomic operation does not block idle', async () => {
    const { c } = controller();
    const op = c.atomic(() => Promise.reject(new Error('boom')));
    await expect(op).rejects.toThrow('boom');
    let done = false;
    await c.idle().then(() => (done = true));
    expect(done).toBe(true);
  });

  it('a key pressed during an atomic operation waits for its end', async () => {
    const { c, sent } = controller();
    const done = c.atomic(async (s) => {
      await s.run({ cmd: 'insertText', text: 'a' });
      await new Promise((r) => setTimeout(r, 15));
      await s.run({ cmd: 'mergeHistory', since: 0 });
    });
    await new Promise((r) => setTimeout(r, 5));
    expect(c.inAtomic).toBe(true);
    await c.run({ cmd: 'undo' });
    expect(sent).toEqual(['insertText', 'mergeHistory', 'undo']);
    await done;
    expect(c.inAtomic).toBe(false);
  });

  it('text typed while an operation asks the engine lands after its caret move', async () => {
    const { c, sent } = controller();
    const done = c.atomic(async (s) => {
      await s.query({ cmd: 'notes' });
      await new Promise((r) => setTimeout(r, 5));
      const at = { p: 0, o: 3 };
      await s.run({ cmd: 'setSelection', selection: { anchor: at, focus: at } });
    });
    await Promise.all([done, c.run({ cmd: 'insertText', text: 'Z' })]);
    expect(sent).toEqual(['notes', 'setSelection', 'insertText']);
  });

  it('a failed atomic operation does not block the commands after it', async () => {
    const { c, sent } = controller();
    await expect(c.atomic(() => Promise.reject(new Error('no')))).rejects.toThrow('no');
    await c.run({ cmd: 'undo' });
    expect(sent).toEqual(['undo']);
  });
});
