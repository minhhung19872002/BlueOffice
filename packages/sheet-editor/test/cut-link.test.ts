import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MessageBus } from '@blueoffice/platform';
import { CutLink, type CutPlace, type CutSource } from '../src/cutLink';

/** Buses of windows that hear each other, not themselves. */
function windows() {
  const all = new Set<{ hear: ((m: unknown) => void) | null }>();
  return (): MessageBus => {
    const own: { hear: ((m: unknown) => void) | null } = { hear: null };
    all.add(own);
    return {
      post: (m) => {
        const text = JSON.stringify(m);
        for (const w of all)
          if (w !== own) queueMicrotask(() => w.hear?.(JSON.parse(text) as unknown));
      },
      onMessage: (h) => {
        own.hear = h;
        return () => (own.hear = null);
      },
      close: () => void all.delete(own),
    };
  };
}

const PLACE: CutPlace = { book: 'b.xlsx', to: 'Dst', row: 4, col: 2 };
const none: CutSource = { held: () => false, leave: async () => false };

describe('cut cells between windows', () => {
  afterEach(() => vi.useRealTimers());

  it('leave the window that has them once they are pasted', async () => {
    const bus = windows();
    const leave = vi.fn(async () => true);
    const a = new CutLink(bus(), { held: (n) => n === 'x', leave });
    const b = new CutLink(bus(), none);
    const c = new CutLink(bus(), none);
    expect(await b.held('x')).toBe(true);
    expect(leave).not.toHaveBeenCalled();
    expect(await b.taken('x', PLACE)).toBe(true);
    expect(leave).toHaveBeenCalledExactlyOnceWith('x', PLACE);
    for (const l of [a, b, c]) l.close();
  });

  it('stay when the window is gone, has let them go or fails', async () => {
    vi.useFakeTimers();
    const bus = windows();
    const b = new CutLink(bus(), none);
    const asked = b.held('x');
    await vi.advanceTimersByTimeAsync(1_000);
    expect(await asked).toBe(false);
    const a = new CutLink(bus(), {
      held: () => true,
      leave: async () => {
        throw new Error('protected');
      },
    });
    expect(await b.taken('x', PLACE)).toBe(false);
    a.close();
    const closed = b.held('x');
    b.close();
    expect(await closed).toBe(false);
  });

  it('ignores messages of another shape', async () => {
    const bus = windows();
    const leave = vi.fn(async () => true);
    const a = new CutLink(bus(), { held: () => true, leave });
    const raw = bus();
    for (const m of [
      null,
      1,
      {},
      { n: 'a', ask: 'taken', name: 'x', place: { ...PLACE, row: -1 } },
    ])
      raw.post(m);
    await new Promise((r) => setTimeout(r, 5));
    expect(leave).not.toHaveBeenCalled();
    a.close();
  });
});
