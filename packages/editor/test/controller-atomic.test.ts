import { describe, expect, it } from 'vitest';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { DocController, type DocSteps } from '../src/controller';
import { goToPlace } from '../src/goTo';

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

  it('a picture put in by hand stays selected', async () => {
    const sent: EditCommand[] = [];
    const focus = { p: 2, o: 5 };
    const done = { dirty: [], rects: [], selection: { anchor: focus, focus } };
    const engine = {
      insertImage: async () => done,
      command: async (c: EditCommand) => {
        sent.push(c);
        return done;
      },
    };
    const c = new DocController(
      engine as never,
      { refresh: () => {}, setSelection: () => {} },
      {} as never,
      () => {},
      () => {},
    );
    await c.insertPicture(new Uint8Array(), 'a.png');
    const anchor = { p: 2, o: 2 };
    expect(sent[0]).toMatchObject({ cmd: 'selectDrawing', selection: { anchor, focus } });
  });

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

  it('a command made from the document sees what the commands before it did', async () => {
    const { c } = controller();
    let size = 14;
    const seen: number[] = [];
    void c.run({ cmd: 'selectAll' }).then(() => (size = 16));
    await c.runWith(() => {
      seen.push(size);
      return { cmd: 'formatText', format: { kind: 'size', halfPoints: size * 2 } };
    });
    expect(seen).toEqual([16]);
  });

  it('text typed right after Go To lands at the new place', async () => {
    const { c, sent } = controller();
    const state = () => ({ review: null, edit: null });
    const gone = c.atomic((s) => goToPlace(s, () => ({ p: 4, o: 0 }), state));
    const typed = c.run({ cmd: 'insertText', text: 'X' });
    expect(await gone).toBe(true);
    await typed;
    expect(sent.slice(-2)).toEqual(['setSelection', 'insertText']);
    // No such place: the caret stays.
    sent.length = 0;
    expect(await c.atomic((s) => goToPlace(s, () => null, state))).toBe(false);
    expect(sent).not.toContain('setSelection');
  });

  it('a failed atomic operation does not block the commands after it', async () => {
    const { c, sent } = controller();
    await expect(c.atomic(() => Promise.reject(new Error('no')))).rejects.toThrow('no');
    await c.run({ cmd: 'undo' });
    expect(sent).toEqual(['undo']);
  });
});

describe('DocController.run', () => {
  it('a question of a palette or dialog leaves the caret where it is', async () => {
    const shown: string[] = [];
    const c = new DocController(
      { command: async (q: EditCommand) => ({ cmd: q.cmd, dirty: [] }) } as never,
      { refresh: () => {}, setSelection: () => {} },
      { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} },
      (r) => shown.push((r as unknown as { cmd: string }).cmd),
      () => {},
    );
    for (const cmd of ['design', 'tocState', 'captionState', 'noteSetup'] as const)
      expect(await c.run({ cmd } as EditCommand)).toMatchObject({ cmd });
    expect(shown).toEqual([]);
    await c.run({ cmd: 'insertText', text: 'a' });
    expect(shown).toEqual(['insertText']);
  });

  it('Backspace asks what to delete of a block of cells, not of whole rows', async () => {
    const sent: string[] = [];
    let table: unknown = null;
    const c = new DocController(
      {
        command: async (q: EditCommand) => {
          sent.push(q.cmd);
          return { dirty: [], rects: [], format: { table } };
        },
      } as never,
      { refresh: () => {}, setSelection: () => {} },
      { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} },
      () => {},
      () => {},
    );
    let asked = 0;
    c.onDeleteCells = () => (asked += 1);
    const back = async (t: unknown) => {
      table = t;
      await c.run({ cmd: 'move', motion: 'right', extend: true });
      c.input({ type: 'key', key: 'Backspace', ctrl: false, shift: false, alt: false } as never);
      await c.run({ cmd: 'state' });
    };
    await back({ multiCell: true });
    expect([asked, sent.includes('deleteBackward')]).toEqual([1, false]);
    await back({ multiCell: true, part: 'rows' });
    await back(null);
    expect(asked).toBe(1);
    expect(sent.filter((x) => x === 'deleteBackward')).toHaveLength(2);
  });
});
