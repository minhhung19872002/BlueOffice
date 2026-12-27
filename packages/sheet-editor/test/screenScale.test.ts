import { afterEach, expect, it, vi } from 'vitest';
import { watchPixelRatio } from '../src/screenScale';

afterEach(() => vi.unstubAllGlobals());

it('tells the pixel ratio at once and again when the window moves to another screen', () => {
  const heard: number[] = [];
  const queries: { query: string; run: (() => void) | null }[] = [];
  vi.stubGlobal('window', globalThis);
  vi.stubGlobal('devicePixelRatio', 1);
  vi.stubGlobal('matchMedia', (query: string) => {
    const q = { query, run: null as (() => void) | null };
    queries.push(q);
    return {
      addEventListener: (_: string, f: () => void) => (q.run = f),
      removeEventListener: () => (q.run = null),
    };
  });
  const stop = watchPixelRatio((r) => heard.push(r));
  vi.stubGlobal('devicePixelRatio', 1.25);
  queries[0]!.run!();
  expect(heard).toEqual([1, 1.25]);
  expect(queries.map((q) => q.query)).toEqual(['(resolution: 1dppx)', '(resolution: 1.25dppx)']);
  // One query listens at a time, and none afterwards.
  expect(queries[0]!.run).toBeNull();
  stop();
  expect(queries[1]!.run).toBeNull();
});
