import type { EditCommand, EditResult } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { DocController } from '../src/controller';
import { insertFieldBraces } from '../src/fieldBraces';
import { overtypeInsert } from '../src/overtype';

/** An engine that answers late, like the worker while keys are typed fast. */
function setup(text: string) {
  let line = text;
  let sel = { anchor: { p: 0, o: line.length }, focus: { p: 0, o: line.length } };
  const sent: string[] = [];
  const engine = {
    command: async (c: EditCommand) => {
      await new Promise((r) => setTimeout(r, 2));
      const cmd = c as { cmd: string; motion?: string; text?: string; selection?: typeof sel };
      sent.push(cmd.cmd);
      let count: number | undefined;
      const [a, b] = [sel.anchor.o, sel.focus.o].sort((x, y) => x - y) as [number, number];
      if (cmd.cmd === 'move') {
        const o = sel.focus.o + (cmd.motion === 'right' ? 1 : -1);
        sel = { anchor: sel.anchor, focus: { p: 0, o: Math.max(0, Math.min(line.length, o)) } };
      } else if (cmd.cmd === 'setSelection' && cmd.selection) sel = cmd.selection;
      else if (cmd.cmd === 'insertText') {
        line = line.slice(0, a) + cmd.text + line.slice(b);
        const o = a + (cmd.text?.length ?? 0);
        sel = { anchor: { p: 0, o }, focus: { p: 0, o } };
      } else if (cmd.cmd === 'insertFieldFromSelection')
        count = line.slice(a, b).trim() === '' ? 0 : 1;
      return { selection: sel, rects: [{ page: 0, x: 1, y: 1, w: 9, h: 9 }], dirty: [], count };
    },
  };
  const c = new DocController(
    engine as never,
    { refresh: () => {}, setSelection: () => {} },
    { readText: async () => '', writeText: async () => {} } as never,
    () => {},
    () => {},
  );
  return { c, sent, line: () => line };
}

const left = { cmd: 'move', motion: 'left', extend: true } as EditCommand;

describe('commands right after fast keys', () => {
  it('Ctrl+F9 wraps the text the keys still on their way select', async () => {
    const { c, sent } = setup('6*7');
    for (let i = 0; i < 3; i++) void c.run(left);
    expect(await insertFieldBraces(c)).toEqual({ kind: 'done' });
    expect(sent).not.toContain('insertEmptyField');
  });

  it('Ctrl+F9 opens empty braces at a caret and the dialog for selected blanks', async () => {
    expect((await insertFieldBraces(setup('a').c)).kind).toBe('type');
    const { c, sent } = setup('a ');
    void c.run(left);
    expect((await insertFieldBraces(c)).kind).toBe('dialog');
    expect(sent).not.toContain('insertEmptyField');
  });

  it('overtype replaces one letter per letter however fast they come', async () => {
    const { c, line } = setup('abcdef');
    const at = { p: 0, o: 0 };
    void c.run({ cmd: 'setSelection', selection: { anchor: at, focus: at } } as EditCommand);
    const typed: Promise<EditResult | null>[] = [];
    for (const ch of 'XYZ') {
      typed.push(c.atomic((s) => overtypeInsert(s.run, ch, c.selection)));
    }
    await Promise.all(typed);
    expect(line()).toBe('XYZdef');
  });
});
