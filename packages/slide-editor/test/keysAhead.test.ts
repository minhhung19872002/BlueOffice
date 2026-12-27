// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import { actsOnSelection, pressAgain, typeKey } from '../src/keysAhead';

const key = (k: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init });

describe('keys pressed before the engine has answered a click', () => {
  it('wait when they are for what the click selects', () => {
    for (const k of ['Delete', 'Tab', ' ', 'Escape', 'F2', 'ArrowUp', 'End']) {
      expect(actsOnSelection({ key: k }, false), k).toBe(true);
    }
    expect(actsOnSelection({ key: 'a' }, true)).toBe(true);
    for (const k of ['Control', 'Shift', 'F6', 'a']) {
      expect(actsOnSelection({ key: k }, false), k).toBe(false);
    }
  });

  it('are pressed again with their modifiers', () => {
    const seen: KeyboardEvent[] = [];
    const on = (e: Event) => {
      seen.push(e as KeyboardEvent);
      e.preventDefault();
    };
    document.body.addEventListener('keydown', on);
    expect(pressAgain(key('a', { ctrlKey: true, code: 'KeyA' }), document.body)).toBe(false);
    document.body.removeEventListener('keydown', on);
    expect([seen[0]!.key, seen[0]!.code, seen[0]!.ctrlKey]).toEqual(['a', 'KeyA', true]);
  });

  it('do in a text what real ones do', () => {
    const ta = document.createElement('textarea');
    ta.value = 'one\ntwo';
    ta.setSelectionRange(7, 7);
    let inputs = 0;
    ta.addEventListener('input', () => (inputs += 1));
    for (const k of ['Home', 'x', 'End', 'Backspace', 'Enter', 'y']) {
      expect(typeKey(ta, key(k)), k).toBe(true);
    }
    expect(ta.value).toBe('one\nxtw\ny');
    expect(inputs).toBe(4);
    typeKey(ta, key('Home', { shiftKey: true }));
    expect(ta.value.slice(ta.selectionStart, ta.selectionEnd)).toBe('y');
    expect(typeKey(ta, key('a', { ctrlKey: true }))).toBe(true);
    expect(ta.selectionEnd - ta.selectionStart).toBe(9);
    expect(typeKey(ta, key('v', { ctrlKey: true }))).toBe(false);
  });
});
