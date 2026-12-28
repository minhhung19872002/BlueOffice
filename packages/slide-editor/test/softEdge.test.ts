import { describe, expect, it } from 'vitest';
import { filterAlpha, filterMask, softAlpha, softFrames, softMask } from '../src/softEdge';
import { transitionPlan } from '../src/transitionFx';

/** The stops (place, opacity) of the gradients of a mask. */
const stops = (mask: string | null) =>
  [...(mask ?? '').matchAll(/rgba\(0, 0, 0, ([\d.]+)\) ([\d.]+)(?:%|deg)/g)].map((m) => [
    Number(m[2]),
    Number(m[1]),
  ]);

describe('soft-edged transitions', () => {
  // source: exported videos of the reference application, frame half way: the new slide's
  // opacity in the middle of the first 8 of 16 columns of a wipe to the left.
  it('is as soft as measured', () => {
    [0, 0.02, 0.07, 0.12, 0.2, 0.28, 0.37, 0.45].forEach((want, i) => {
      expect(Math.abs(softAlpha(0.5, 1 - (i + 0.5) / 16, 1) - want), `column ${i}`).toBeLessThan(
        0.03,
      );
    });
  });

  // source: the same videos: the edge or corner the new slide comes from is across from where
  // it goes to, so the opaque end of the gradient (its start) lies there.
  it('runs the way the effect moves', () => {
    for (const [kind, dir, to] of [
      ['wipe', 'l', 'to left,'],
      ['wipe', 'u', 'to top,'],
      ['wipe', 'r', 'to right,'],
      ['wipe', 'd', 'to bottom,'],
      ['strips', 'lu', 'to left top,'],
      ['strips', 'rd', 'to right bottom,'],
    ] as const) {
      const mask = softMask(kind, dir, 0.25);
      expect(mask, `${kind} ${dir}`).toContain(`linear-gradient(${to}`);
      const s = stops(mask);
      expect(s[0]?.[1], `${kind} ${dir}`).toBe(0.5);
      expect(s.at(-1)?.[1], `${kind} ${dir}`).toBe(0);
    }
  });

  it('orders the stops, from nothing to everything', () => {
    const variants: [string, string][] = [
      ['wipe', 'l'],
      ['split', 'vert'],
      ['split', 'horzIn'],
      ['strips', 'ld'],
      ['circle', ''],
      ['diamond', ''],
      ['plus', ''],
      ['wedge', ''],
      ['wheel', '1'],
      ['wheel', '8'],
      ['wheelReverse', '3'],
    ];
    for (const [kind, dir] of variants) {
      const frames = softFrames(kind, dir, 1000, 4 / 3) ?? [];
      expect(frames.length, kind).toBe(64);
      expect(
        stops(String(frames[0]?.mask)).every(([, a]) => a === 0),
        kind,
      ).toBe(true);
      expect(
        stops(String(frames.at(-1)?.mask)).every(([, a]) => a === 1),
        kind,
      ).toBe(true);
      for (const f of frames) {
        for (const g of String(f.mask).split('gradient(').slice(1)) {
          const at = stops(g).map(([v = 0]) => v);
          expect(
            at.every((v, i) => i === 0 || v >= (at[i - 1] ?? 0)),
            `${kind} ${dir} ${g}`,
          ).toBe(true);
        }
      }
    }
    expect(softFrames('push', 'l', 1000)).toBeNull();
  });

  it('plays at a steady pace, unlike the effects that move', () => {
    const t = (kind: string) => ({
      kind,
      known: true,
      dir: null,
      durMs: 500,
      advanceOnClick: true,
      advanceAfterMs: null,
    });
    expect(transitionPlan(t('wipe')).easing).toBe('linear');
    expect(transitionPlan(t('push')).easing).toBeUndefined();
  });
});

describe('animation filters with a soft edge', () => {
  const whole = [0, 0, 1, 1] as [number, number, number, number];

  // source: an exported video of the reference application, a 2 s wipe at 10 frames a second:
  // half way, the edge runs evenly from 3/7 to 4/7 of the box.
  it('has the measured edge', () => {
    expect(filterAlpha(0.5, 3 / 7)).toBeCloseTo(1);
    expect(filterAlpha(0.5, 0.5)).toBeCloseTo(0.5);
    expect(filterAlpha(0.5, 4 / 7)).toBeCloseTo(0);
    expect(stops(filterMask('wipe(left)', 0.5, whole, true))).toEqual([
      [0, 1],
      [42.857, 1],
      [57.143, 0],
      [100, 0],
    ]);
  });

  it('starts at the side the filter names', () => {
    for (const [filter, to] of [
      ['wipe(left)', 'right'],
      ['wipe(right)', 'left'],
      ['wipe(up)', 'bottom'],
      ['wipe(down)', 'top'],
    ] as const) {
      expect(filterMask(filter, 0.25, whole, true), filter).toContain(`linear-gradient(to ${to},`);
    }
  });

  it('goes from nothing to everything, an exit the other way', () => {
    for (const filter of [
      'wipe(up)',
      'barn(inVertical)',
      'barn(outHorizontal)',
      'strips(upLeft)',
      'blinds(horizontal)',
      'circle(in)',
      'diamond(out)',
      'plus(in)',
      'box(in)',
      'box(out)',
      'wedge',
      'wheel(3)',
    ]) {
      const every = (p: number, entering: boolean, a: number) =>
        stops(filterMask(filter, p, whole, entering)).every((s) => s[1] === a);
      expect(every(0, true, 0) && every(1, true, 1), filter).toBe(true);
      expect(every(0, false, 1) && every(1, false, 0), filter).toBe(true);
      for (const layer of (filterMask(filter, 0.4, whole, true) ?? '').split('no-repeat')) {
        const at = stops(layer).map((s) => s[0] ?? 0);
        expect(at, filter).toEqual([...at].sort((a, b) => a - b));
      }
    }
    for (const hard of ['checkerboard(across)', 'dissolve', 'slide(fromLeft)', 'fade']) {
      expect(filterMask(hard, 0.5, whole, true), hard).toBeNull();
    }
  });

  it('lies on the box of the shape only', () => {
    // A box of 20 % × 50 % whose left edge is at 40 % of the slide and its top at 25 %.
    const mask = filterMask('wipe(left)', 0.5, [0.4, 0.25, 0.2, 0.5], true);
    expect(mask).toContain(') 50% 50% / 20% 50% no-repeat');
  });
});
