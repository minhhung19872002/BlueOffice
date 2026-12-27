// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import { HeldKeys, pressKey } from '../src/heldKeys';

const text = (held: HeldKeys) =>
  held
    .take()
    .map((k) => k.key)
    .join('');
const key = (k: string, mods = {}) => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe('keys typed right after a click in a text', () => {
  it('wait for every click still with the engine, then go in together', () => {
    const held = new HeldKeys();
    // Nothing is awaited: typed as always.
    expect(held.hold(key('a'))).toBe(false);
    held.wait();
    held.wait();
    expect(['h', 'i', ' '].map((k) => held.hold(key(k)))).toEqual([true, true, true]);
    held.answered();
    expect(text(held)).toBe('');
    held.answered();
    expect(text(held)).toBe('hi ');
    expect(text(held)).toBe('');
  });

  it('leave shortcuts and named keys alone, and are dropped with the text', () => {
    const held = new HeldKeys();
    held.wait();
    expect(held.hold(key('b', { ctrlKey: true }))).toBe(false);
    expect(held.hold(key('End'))).toBe(false);
    held.hold(key('x'));
    held.clear();
    expect(text(held)).toBe('');
    expect(held.hold(key('x'))).toBe(false);
  });

  it('go in one after the other, Backspace and the arrows too', () => {
    const held = new HeldKeys();
    held.wait();
    const typed = ['a', 'b', 'Backspace', 'Enter', 'ArrowLeft', 'Delete', 'c'];
    expect(typed.map((k) => held.hold(key(k)))).not.toContain(false);
    held.hold(key('ArrowLeft', { shiftKey: true }));
    held.answered();
    const ta = document.createElement('textarea');
    ta.value = 'one two';
    ta.setSelectionRange(4, 7);
    for (const k of held.take()) pressKey(ta, k);
    // The word goes, `b` and the line break too.
    expect(ta.value).toBe('one ac');
    expect(ta.value.slice(ta.selectionStart, ta.selectionEnd)).toBe('c');
    expect(ta.selectionDirection).toBe('backward');
    // A character of two places goes as a whole.
    ta.value = 'a😀';
    ta.setSelectionRange(3, 3);
    expect(pressKey(ta, { key: 'Backspace', shift: false })).toBe(true);
    expect(ta.value).toBe('a');
  });

  it('wait again behind a key the engine has to place', () => {
    const held = new HeldKeys();
    held.wait();
    for (const k of ['ArrowUp', 'x']) held.hold(key(k));
    held.answered();
    const [, ...rest] = held.take();
    held.giveBack(rest);
    held.hold(key('y'));
    expect(text(held)).toBe('');
    held.answered();
    expect(text(held)).toBe('xy');
  });
});
