import { describe, expect, it } from 'vitest';
import type { Platform, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { SlideController } from '../src/controller';
import { nudgeCommand } from '../src/editing';
import { insertsTab, moveByLine, typedChar } from '../src/textKeys';

// "abcd " wraps before "ef", then the paragraph "gh".
const lines = [
  { start: 0, end: 5, xs: [0, 10, 20, 30, 40, 50] },
  { start: 5, end: 7, xs: [0, 10, 20] },
  { start: 8, end: 10, xs: [30, 40, 50] },
];

describe('Up and Down follow the drawn lines', () => {
  it('goes to the nearest character and keeps the column', () => {
    const down = moveByLine(lines, 4, 1, null);
    expect(down).toEqual({ at: 7, x: 40 });
    expect(moveByLine(lines, 7, 1, 40)).toEqual({ at: 9, x: 40 });
    expect(moveByLine(lines, 7, -1, 40)).toEqual({ at: 4, x: 40 });
  });
  it('a wrapped line is entered before its wrap', () => {
    // The offset of the wrap is drawn at the start of the next line.
    expect(moveByLine(lines, 7, -1, 90)).toEqual({ at: 4, x: 90 });
    expect(moveByLine(lines, 5, 1, null)).toEqual({ at: 8, x: 0 });
  });
  it('ends at the ends of the text', () => {
    expect(moveByLine(lines, 2, -1, null)?.at).toBe(0);
    expect(moveByLine(lines, 8, 1, null)?.at).toBe(10);
    expect(moveByLine([], 0, 1, null)).toBeNull();
  });
});

describe('Tab in slide text', () => {
  const at = (value: string, a: number, z = a) => ({ value, selectionStart: a, selectionEnd: z });
  it('types a tab inside a paragraph, changes the level at its start', () => {
    expect(insertsTab(at('ab\ncd', 1), false, false, false)).toBe(true);
    expect(insertsTab(at('ab\ncd', 0), false, false, false)).toBe(false);
    expect(insertsTab(at('ab\ncd', 3), false, false, false)).toBe(false);
    expect(insertsTab(at('ab\ncd', 1, 4), false, false, false)).toBe(false);
    expect(insertsTab(at('ab', 1), false, true, false)).toBe(false);
  });
  it('needs Ctrl in a table cell', () => {
    expect(insertsTab(at('ab', 1), false, false, true)).toBe(false);
    expect(insertsTab(at('ab', 0), true, false, true)).toBe(true);
    expect(insertsTab(at('ab', 1), true, false, false)).toBe(false);
  });
});

describe('typedChar', () => {
  const ev = (inputType: string, data: string | null = null) =>
    ({ inputType, data }) as unknown as Event;
  it('names one typed character only', () => {
    expect(typedChar(ev('insertText', '"'))).toBe('"');
    expect(typedChar(ev('insertLineBreak'))).toBe('\n');
    expect(typedChar(ev('insertText', 'ab'))).toBeUndefined();
    expect(typedChar(ev('insertFromPaste', 'a'))).toBeUndefined();
    expect(typedChar(ev('insertCompositionText', 'ế'))).toBeUndefined();
    expect(typedChar(ev('deleteContentBackward'))).toBeUndefined();
  });
});

describe('Ctrl+Y', () => {
  const setup = () => {
    const seen: SlideCommand['cmd'][] = [];
    let canRedo = false;
    const engine = {
      slideCommand: async (c: SlideCommand) => {
        seen.push(c.cmd);
        canRedo = c.cmd === 'undo';
        return { slide: 0, canRedo } as SlideEditResult;
      },
    };
    const ctrl = new SlideController(
      engine as unknown as Platform['engine'],
      () => {},
      (e) => {
        throw e;
      },
    );
    return { ctrl, seen };
  };
  it('repeats the last action, and redoes when an undo is on its way', async () => {
    const { ctrl, seen } = setup();
    void ctrl.run({ cmd: 'align', to: 'left' } as SlideCommand);
    await ctrl.redoOrRepeat();
    void ctrl.run({ cmd: 'undo' });
    await ctrl.redoOrRepeat();
    expect(seen).toEqual(['align', 'align', 'undo', 'redo']);
  });
});

describe('keys pressed while the engine works', () => {
  it('turn an object from the angle the key before leaves', async () => {
    let rot = 30;
    const selected = () => ({ selection: [{ rect: { cx: 100, cy: 100, rot } }] });
    const engine = {
      slideCommand: (c: SlideCommand) => {
        if (c.cmd === 'transform' && c.transform.kind === 'rotate') {
          const { x, y } = c.transform;
          rot = Math.round((Math.atan2(x - 100, 100 - y) * 180) / Math.PI);
        }
        return Promise.resolve(selected());
      },
    };
    const ctrl = new SlideController(
      engine as unknown as Platform['engine'],
      () => {},
      (e) => {
        throw e;
      },
    );
    await ctrl.run({ cmd: 'state' });
    const left = () =>
      ctrl.runLate((r) => nudgeCommand('ArrowLeft', { alt: true }, r?.selection[0]?.rect));
    void left();
    await left();
    expect(rot).toBe(0);
  });
});
