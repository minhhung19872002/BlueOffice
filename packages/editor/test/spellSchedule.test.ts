import type { SpellMark } from '@blueoffice/platform';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BATCH, NEAR_MS, REST_MS, SpellSchedule } from '../src/spellSchedule';

const mark = (page: number, x = 0): SpellMark => ({ page, x, y: 0, w: 5, grammar: false });

const setup = () => {
  const asked: number[][] = [];
  const shown: number[] = [];
  const engine = { marks: [] as SpellMark[], held: false };
  const s = new SpellSchedule(
    async (pages) => {
      asked.push(pages);
      return { marks: engine.marks.filter((m) => pages.includes(m.page)), held: engine.held };
    },
    (marks) => shown.push(marks.length),
  );
  return { s, asked, shown, engine };
};

describe('SpellSchedule', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('checks the page typed in while the typing goes on', async () => {
    const { s, asked, engine, shown } = setup();
    engine.marks = [mark(5)];
    for (let i = 0; i < 20; i++) {
      s.edited(5, 100);
      await vi.advanceTimersByTimeAsync(90);
    }
    expect(asked.length).toBeGreaterThan(4);
    expect(asked.every((p) => p.join() === '4,5,6')).toBe(true);
    // The same marks are not drawn again.
    expect(shown).toEqual([1]);
  });

  it('checks the other pages in batches after a pause and stops at the next edit', async () => {
    const { s, asked, engine, shown } = setup();
    engine.marks = [mark(0), mark(20), mark(39)];
    s.edited(0, 40);
    await vi.advanceTimersByTimeAsync(REST_MS + 50);
    expect(asked[0]).toEqual([0, 1]);
    expect(asked.slice(1).flat()).toHaveLength(38);
    expect(Math.max(...asked.map((p) => p.length))).toBe(BATCH);
    expect(shown.at(-1)).toBe(3);
    asked.length = 0;
    s.edited(0, 40);
    await vi.advanceTimersByTimeAsync(REST_MS);
    s.edited(0, 40);
    await vi.advanceTimersByTimeAsync(NEAR_MS);
    expect(asked.length).toBeLessThan(5);
  });

  it('asks again when the caret left the word being typed, and only then', async () => {
    const { s, asked, engine, shown } = setup();
    s.edited(0, 1);
    engine.held = true;
    await vi.advanceTimersByTimeAsync(REST_MS + 10);
    expect(asked).toEqual([[0]]);
    expect(shown).toEqual([0]);
    engine.held = false;
    engine.marks = [mark(0)];
    s.moved(0);
    await vi.advanceTimersByTimeAsync(NEAR_MS);
    expect(shown).toEqual([0, 1]);
    s.moved(0);
    await vi.advanceTimersByTimeAsync(REST_MS);
    expect(asked).toHaveLength(2);
  });

  it('forgets everything for another document', async () => {
    const { s, asked, shown } = setup();
    s.edited(0, 1);
    s.reset();
    await vi.advanceTimersByTimeAsync(REST_MS * 2);
    expect(asked).toEqual([]);
    expect(shown).toEqual([]);
    s.edited(0, 1);
    await vi.advanceTimersByTimeAsync(NEAR_MS);
    // No mark is an answer too: the status bar leaves "checking".
    expect(shown).toEqual([0]);
  });
});
