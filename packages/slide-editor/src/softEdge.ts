import type { Frames } from './transitionFx';

/**
 * Transitions that uncover the new slide in place behind a soft edge (ECMA-376 Part 1, §19.7
 * wipe, split, strips, circle, diamond, plus, wedge, wheel; [MS-PPTX] §2.2 p14:wheelReverse).
 * Measured from exported videos of the reference application: the opacity of a point is
 * `smooth((k + 1) · p − k · d)`, with `p` the time (0..1), `d` how late the point's turn comes
 * (0..1) and `k` how sharp the edge is. The same rule as `bo_raster::soft_edge` (native show and
 * video export), here as CSS masks: one keyframe per screen refresh, since gradients do not
 * interpolate.
 */

/** Opacity at `d` when the front is at time `p`. */
export function softAlpha(p: number, d: number, k: number): number {
  const v = Math.min(1, Math.max(0, (k + 1) * p - k * d));
  return v * v * (3 - 2 * v);
}

type Stop = [at: number, alpha: number];

/** The opacities from `d` = 0 to 1, with more points where the edge is. */
function profile(p: number, k: number): Stop[] {
  const n = 12;
  const at = Array.from({ length: n + 1 }, (_, i) => ((k + 1) * p - 1 + i / n) / k);
  return [0, ...at.filter((d) => d > 0 && d < 1), 1].map((d) => [d, softAlpha(p, d, k)]);
}

const round = (v: number, n: number) => Math.round(v * n) / n;
const stop = (at: number, alpha: number, unit: '%' | 'deg') =>
  `rgba(0, 0, 0, ${round(alpha, 1000)}) ${round(at, 1000)}${unit}`;
const along = (stops: Stop[]) => stops.map(([d, a]) => stop(d * 100, a, '%')).join(', ');

/** From the middle line to both edges (`inwards`: the other way round), as a gradient. */
function mirrored(stops: Stop[], inwards: boolean): string {
  const from = inwards ? stops.map(([d, a]): Stop => [1 - d, a]).reverse() : stops;
  const left = [...from].reverse().map(([d, a]): Stop => [0.5 - d / 2, a]);
  const right = from.map(([d, a]): Stop => [0.5 + d / 2, a]);
  return along([...left, ...right]);
}

/** Angle on the slide (degrees from 12 o'clock) of turn `t` (0..1) on a square slide. */
function stretched(t: number, ratio: number): number {
  const a = t * 2 * Math.PI;
  const deg = (Math.atan2(Math.sin(a) * ratio, Math.cos(a)) * 180) / Math.PI;
  return t >= 1 ? 360 : deg < 0 ? deg + 360 : deg;
}

/** CSS `mask` of the new slide at time `p` (`null`: not a soft-edged transition). */
export function softMask(kind: string, dir: string, p: number, ratio = 16 / 9): string | null {
  const one = profile(p, 1);
  const three = profile(p, 3);
  switch (kind) {
    case 'wipe': {
      const to = { r: 'right', u: 'top', d: 'bottom' }[dir] ?? 'left';
      return `linear-gradient(to ${to}, ${along(one)})`;
    }
    case 'split':
      return `linear-gradient(to ${dir.startsWith('vert') ? 'right' : 'bottom'}, ${mirrored(
        one,
        dir.endsWith('In') || dir === 'in',
      )})`;
    case 'strips': {
      // Towards a corner a gradient runs evenly in x and y whatever the slide's shape.
      const [x, y] = [dir.startsWith('r') ? 'right' : 'left', dir.endsWith('d') ? 'bottom' : 'top'];
      return `linear-gradient(to ${x} ${y}, ${along(one)})`;
    }
    case 'circle':
      return `radial-gradient(circle farthest-corner at 50% 50%, ${along(three)})`;
    case 'diamond':
      // A quarter each, from the centre to its corner.
      return (
        [
          ['left top', '0% 0%'],
          ['right top', '100% 0%'],
          ['left bottom', '0% 100%'],
          ['right bottom', '100% 100%'],
        ] as const
      )
        .map(([to, at]) => `linear-gradient(to ${to}, ${along(three)}) ${at} / 50% 50% no-repeat`)
        .join(', ');
    case 'plus':
      // The upright and the crossing bar, one over the other.
      return ['right', 'bottom']
        .map((to) => `linear-gradient(to ${to}, ${mirrored(three, false)})`)
        .join(', ');
    case 'wedge': {
      const right = three.map(([d, a]): Stop => [d / 2, a]);
      const left = [...three].reverse().map(([d, a]): Stop => [1 - d / 2, a]);
      const all = [...right, ...left].map(([t, a]) => stop(stretched(t, ratio), a, 'deg'));
      return `conic-gradient(${all.join(', ')})`;
    }
    case 'wheel':
    case 'wheelReverse': {
      const spokes = Math.max(1, Number(dir) || 4);
      const hand = profile(p, 9);
      const turn = kind === 'wheel' ? hand : hand.map(([d, a]): Stop => [1 - d, a]).reverse();
      const all = Array.from({ length: spokes }, (_, i) =>
        turn.map(([d, a]) => stop(stretched((i + d) / spokes, ratio), a, 'deg')),
      );
      return `conic-gradient(${all.flat().join(', ')})`;
    }
    default:
      return null;
  }
}

/** Keyframes of a soft-edged transition of `durMs` (`null`: another kind of effect). */
export function softFrames(
  kind: string,
  dir: string,
  durMs: number,
  ratio?: number,
): Frames | null {
  if (softMask(kind, dir, 0) === null) return null;
  const steps = Math.min(240, Math.max(4, Math.ceil(durMs / 16)));
  return Array.from({ length: steps + 1 }, (_, i) => ({
    mask: softMask(kind, dir, i / steps, ratio) ?? 'none',
    offset: i / steps,
  }));
}
