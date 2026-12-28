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

/** From the middle line to both edges (`inwards`: the other way round), as stops. */
function mirrored(stops: Stop[], inwards: boolean): Stop[] {
  const from = inwards ? stops.map(([d, a]): Stop => [1 - d, a]).reverse() : stops;
  const left = [...from].reverse().map(([d, a]): Stop => [0.5 - d / 2, a]);
  const right = from.map(([d, a]): Stop => [0.5 + d / 2, a]);
  return [...left, ...right];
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
      return `linear-gradient(to ${dir.startsWith('vert') ? 'right' : 'bottom'}, ${along(
        mirrored(one, dir.endsWith('In') || dir === 'in'),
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
        .map((to) => `linear-gradient(to ${to}, ${along(mirrored(three, false))})`)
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

// ---- Animation filters (§19.5.3 animEffect@filter) ----

/** Sharpness of a filter's edge: the opacity is `8 · p − 7 · d`, cut at 0 and 1 (measured). */
const EDGE = 7;
type Box = [x: number, y: number, w: number, h: number];

/** Opacity of a filter at `d` when the front is at time `p`. */
export function filterAlpha(p: number, d: number): number {
  return Math.min(1, Math.max(0, (EDGE + 1) * p - EDGE * d));
}

/**
 * CSS `mask` of a shape's layer for filter `filter` at time `p` in the shape's box (slide
 * fractions): what is outside the box is hidden. `entering`: the shape comes in, else that much
 * of it is gone. `ratio` is the slide's width over its height. `null`: a filter with hard edges.
 */
export function filterMask(
  filter: string,
  p: number,
  box: Box,
  entering: boolean,
  ratio = 16 / 9,
): string | null {
  const [, name = filter, sub = ''] = /^(\w+)\(([^)]*)\)$/.exec(filter) ?? [];
  const inwards = sub === 'in';
  // The places where the opacity bends, in order.
  const bends = [((EDGE + 1) * p - 1) / EDGE, ((EDGE + 1) * p) / EDGE].map((d) =>
    inwards ? 1 - d : d,
  );
  if (inwards) bends.reverse();
  const alpha = (d: number) => {
    const a = filterAlpha(p, inwards ? 1 - d : d);
    return entering ? a : 1 - a;
  };
  const s = [0, ...bends.filter((d) => d > 0 && d < 1), 1].map((d): Stop => [d, alpha(d)]);
  const back = s.map(([d, a]): Stop => [1 - d, a]).reverse();
  const at = (v: number, size: number) => `${round(size < 1 ? (v / (1 - size)) * 100 : 0, 1000)}%`;
  /** An image in part `[x, y, w, h]` of the box. */
  const placed = (image: string, [x, y, w, h]: Box = [0, 0, 1, 1]) => {
    const [bw, bh] = [box[2] * w, box[3] * h];
    const pos = `${at(box[0] + box[2] * x, bw)} ${at(box[1] + box[3] * y, bh)}`;
    return `${image} ${pos} / ${round(bw * 100, 1000)}% ${round(bh * 100, 1000)}% no-repeat`;
  };
  const linear = (to: string, stops: Stop[]) => `linear-gradient(to ${to}, ${along(stops)})`;
  const turned = (stops: Stop[]) => {
    const r = (ratio * box[2]) / Math.max(box[3], 1e-6);
    return `conic-gradient(${stops.map(([t, a]) => stop(stretched(t, r), a, 'deg')).join(', ')})`;
  };
  /** Two bars over each other: what either shows, or what both show. */
  const bars = (either: boolean) => {
    const [x, y] = ['right', 'bottom'].map((to) => placed(linear(to, mirrored(s, false))));
    return `${x}${either ? '' : ' intersect'}, ${y}`;
  };
  switch (name) {
    case 'wipe': {
      // `wipe(down)` starts at the bottom edge, `wipe(left)` at the left one.
      const to = { left: 'right', right: 'left', up: 'bottom' }[sub] ?? 'top';
      return placed(linear(to, s));
    }
    case 'barn': {
      const to = sub.endsWith('Vertical') ? 'right' : 'bottom';
      return placed(linear(to, mirrored(s, sub.startsWith('in'))));
    }
    case 'strips': {
      // Whole cells of a grid of 16 by 16.
      const n = 16;
      const to = sub.endsWith('Left') ? 'left' : 'right';
      return Array.from({ length: n }, (_, j) => {
        const row = sub.startsWith('up') ? n - 1 - j : j;
        const stops: Stop[] = [];
        for (let i = 0; i < n; i++) {
          const a = alpha((i + row) / (2 * (n - 1)));
          const last = stops.at(-1);
          if (last && last[1] === a) last[0] = (i + 1) / n;
          else stops.push([i / n, a], [(i + 1) / n, a]);
        }
        // A hair over the next row, or a line shows between them.
        const hair = j < n - 1 ? 0.003 : 0;
        return placed(linear(to, stops), [0, j / n, 1, 1 / n + hair]);
      }).join(', ');
    }
    case 'blinds': {
      const all = Array.from({ length: 6 }, (_, i) => s.map(([d, a]): Stop => [(i + d) / 6, a]));
      return placed(linear(sub === 'vertical' ? 'right' : 'bottom', all.flat()));
    }
    case 'circle':
      return placed(`radial-gradient(ellipse farthest-corner at 50% 50%, ${along(s)})`);
    case 'diamond':
      return (
        [
          ['left top', 0, 0],
          ['right top', 0.5, 0],
          ['left bottom', 0, 0.5],
          ['right bottom', 0.5, 0.5],
        ] as const
      )
        .map(([to, x, y]) => placed(linear(to, s), [x, y, 0.5, 0.5]))
        .join(', ');
    case 'plus':
      return bars(entering !== inwards);
    case 'box':
      return bars(entering === inwards);
    case 'wedge': {
      const half = (stops: Stop[], from: number) => stops.map(([d, a]): Stop => [from + d / 2, a]);
      return placed(turned([...half(s, 0), ...half(back, 0.5)]));
    }
    case 'wheel': {
      const n = Math.min(8, Math.max(1, Number(sub) || 1));
      const all = Array.from({ length: n }, (_, i) => s.map(([d, a]): Stop => [(i + d) / n, a]));
      return placed(turned(all.flat()));
    }
    default:
      return null;
  }
}
