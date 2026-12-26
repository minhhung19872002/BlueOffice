// @vitest-environment happy-dom
/// <reference types="vite/client" />
import type { BlockInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import src from '../../../crates/bo-engine/src/blocks/library.rs?raw';
import { setAutoTextTips, useAutoTextTip } from '../src/AutoTextTip';
import { ADMIN_CATEGORY, blockLabel, BUILTIN_BLOCK_KEYS } from '../src/builtinBlocks';

const ENTRY = { key: 'user:0', store: 'user', name: 'Lời chào' } as BlockInfo;

function setup() {
  const sent: string[] = [];
  const send = (c: EditCommand) => {
    sent.push(c.cmd);
    return Promise.resolve({ autoTextTip: ENTRY } as unknown as EditResult);
  };
  const hook = renderHook(() => useAutoTextTip(() => ({ run: send, query: send })));
  const input = (e: { type: string; text?: string; key?: string }) => {
    let used = false;
    act(() => {
      used = hook.result.current.onInput(e);
    });
    return used;
  };
  const pause = () => act(() => vi.advanceTimersByTimeAsync(500));
  return { sent, hook, input, pause };
}

beforeEach(() => {
  vi.useFakeTimers();
  setAutoTextTips(true);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('AutoText suggestions', () => {
  it('asks once typing pauses, and Enter inserts the entry', async () => {
    const { sent, hook, input, pause } = setup();
    for (const text of 'lời ') input({ type: 'insert', text });
    input({ type: 'insert', text: 'c' });
    expect(sent).toEqual([]);
    await pause();
    expect(sent).toEqual(['buildingBlocks']);
    expect(hook.result.current.tip).toBe(ENTRY);
    expect(input({ type: 'key', key: 'Enter' })).toBe(true);
    expect(sent).toEqual(['buildingBlocks', 'acceptAutoText']);
    expect(hook.result.current.tip).toBeNull();
  });

  it('leaves Enter to the document before the suggestion is shown', () => {
    const { sent, input } = setup();
    input({ type: 'insert', text: 'c' });
    expect(input({ type: 'key', key: 'Enter' })).toBe(false);
    expect(sent).toEqual([]);
  });

  it('is dropped by Esc and by typing on, and can be turned off', async () => {
    const { sent, hook, input, pause } = setup();
    input({ type: 'insert', text: 'c' });
    await pause();
    expect(input({ type: 'key', key: 'Escape' })).toBe(true);
    expect(hook.result.current.tip).toBeNull();
    input({ type: 'insert', text: 'c' });
    await pause();
    expect(input({ type: 'insert', text: 'x' })).toBe(false);
    expect(hook.result.current.tip).toBeNull();
    setAutoTextTips(false);
    sent.length = 0;
    input({ type: 'insert', text: 'c' });
    await pause();
    expect(sent).toEqual([]);
  });
});

describe('names of the shipped library', () => {
  it('have a translation for every block', () => {
    // `(name, description…` tuples of the library's builders.
    const names = [...src.matchAll(/\(\n\s+"([^"]+)",\n\s+"/g)].map((m) => m[1]);
    expect(new Set(names)).toEqual(new Set(Object.keys(BUILTIN_BLOCK_KEYS)));
    expect(src).toContain(ADMIN_CATEGORY);
  });

  it("leave the user's own names alone", () => {
    const t = (k: string) => k;
    expect(blockLabel({ store: 'user', name: 'Căn cứ' }, t)).toBe('Căn cứ');
    expect(blockLabel({ store: 'builtin', name: 'Căn cứ' }, t)).toBe(
      'blocks.builtin.adminBasis.name',
    );
  });
});
