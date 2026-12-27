import { describe, expect, it } from 'vitest';
import { CopyTimes } from '../src/copyTimes';

const S = 1000;
const TEN = 600 * S;

/** The seconds at which copies are made while `typing` says when something is changed. */
function copies(cost: number, seconds: number, typing: (s: number) => boolean) {
  const times = new CopyTimes(TEN);
  times.clean(0);
  const out: number[] = [];
  let version = 0;
  for (let s = 0; s <= seconds; s++) {
    if (typing(s)) version += 1;
    if (version === 0 || !times.due(version, s * S)) continue;
    out.push(s);
    times.wrote(version, cost, s * S);
  }
  return out;
}

describe('when recovery copies are made', () => {
  it('one change: 15 s later, once', () => {
    expect(copies(5, 2000, (s) => s === 10)).toEqual([25]);
    expect(copies(2500, 2000, (s) => s === 10)).toEqual([25]);
  });

  it('typing without a pause: a small document every 15 s after the first copy', () => {
    expect(copies(40, 170, () => true)).toEqual([60, 76, 92, 108, 124, 140, 156]);
  });

  it('typing without a pause: a large document seldom, but not later than the longest wait', () => {
    expect(copies(2500, 1200, () => true)).toEqual([60, 561, 1062]);
    expect(copies(60_000, 2000, () => true)).toEqual([60, 661, 1262, 1863]);
  });

  it('typing without a pause: every minute where a copy costs 0.3 s (3 s beside the window)', () => {
    expect(copies(300, 300, () => true)).toEqual([60, 121, 182, 243]);
  });

  it('a large document in the pauses, at most one part in a hundred of the time', () => {
    // 20 s of typing, 20 s of thought.
    const at = copies(2500, 1200, (s) => s % 40 < 20);
    expect(at[0]).toBe(34);
    at.slice(1).forEach((s, i) => {
      expect(s - at[i]!).toBeGreaterThanOrEqual(250);
      expect(s - at[i]!).toBeLessThanOrEqual(290);
      expect(s % 40).toBeGreaterThanOrEqual(34);
    });
  });

  it('nothing unsaved, nothing to copy', () => {
    const times = new CopyTimes(TEN);
    expect(times.due(1, 0)).toBe(false);
    times.clean(1);
    expect(times.due(1, TEN)).toBe(false);
  });
});
