import { describe, expect, it } from 'vitest';
import { softAlpha, softFrames, softMask } from '../src/softEdge';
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
