import { describe, expect, it } from 'vitest';
import { HeldKeys } from '../src/heldKeys';

const key = (k: string, mods = {}) => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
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
    expect(held.take()).toBe('');
    held.answered();
    expect(held.take()).toBe('hi ');
    expect(held.take()).toBe('');
  });

  it('leave shortcuts and named keys alone, and are dropped with the text', () => {
    const held = new HeldKeys();
    held.wait();
    expect(held.hold(key('b', { ctrlKey: true }))).toBe(false);
    expect(held.hold(key('End'))).toBe(false);
    held.hold(key('x'));
    held.clear();
    expect(held.take()).toBe('');
    expect(held.hold(key('x'))).toBe(false);
  });
});
