import type { SlideAnimInfo, SlideEffectPlay, SlideEffectTrack } from '@blueoffice/platform';
import { filterMask } from './softEdge';
import { polygonsClip } from './transitionFx';

/**
 * Keyframes of an animation effect from its behaviours (ECMA-376 Part 1, §19.5, read by the engine
 * into tracks): visibility sets, fades and opacity, position (`ppt_x` / `ppt_y`), size (`ppt_w` /
 * `ppt_h`, animScale), rotation (`style.rotation`, animRot), motion paths and the §19.5.3 animEffect
 * filters as clip polygons inside the shape's box. The track values are sampled into one keyframe
 * list for the shape's layer (a full-slide layer, so translations are fractions of the slide).
 * Colour changes (§19.5.2 animClr) fade in a drawing of the shape in its new colours
 * ([`tintFrames`]); effects run word by word / letter by letter (§19.5 iterate) play on each
 * piece with the piece's own box ([`pieceOrder`]). Unit-tested.
 */

type Frames = Record<string, string | number>[];
type Rect = [number, number, number, number];

/** Progress 0..1 of a track at `ms` (repeats and reversals); `null` before it starts. */
export function trackProgress(t: SlideEffectTrack, ms: number): number | null {
  if (ms < t.beginMs) return null;
  if (t.durMs <= 0) return 1;
  const run = t.autoRev ? 2 * t.durMs : t.durMs;
  const total = run * t.repeat;
  const local = Math.min(ms - t.beginMs, total);
  let p = local >= total ? (t.autoRev ? 0 : 1) : (local % run) / t.durMs;
  if (t.autoRev && p > 1) p = 2 - p;
  return Math.min(1, Math.max(0, p));
}

function ended(t: SlideEffectTrack, ms: number): boolean {
  return ms >= t.beginMs + (t.autoRev ? 2 : 1) * t.durMs * t.repeat;
}

/** Value of keyframes at `p` (linear, or discrete steps). */
function keyValue(keys: [number, number][], p: number, discrete: boolean): number {
  if (keys.length === 0) return 0;
  const first = keys[0] ?? [0, 0];
  if (p <= first[0]) return first[1];
  for (let i = 1; i < keys.length; i++) {
    const [t1, v1] = keys[i] ?? [1, 0];
    const [t0, v0] = keys[i - 1] ?? [0, 0];
    if (p <= t1) {
      if (discrete) return v0;
      return t1 > t0 ? v0 + ((v1 - v0) * (p - t0)) / (t1 - t0) : v1;
    }
  }
  return (keys.at(-1) ?? first)[1];
}

/** Point along a polyline at `p` (by length). */
function along(points: [number, number][], p: number): [number, number] {
  if (points.length === 0) return [0, 0];
  if (points.length === 1) return points[0] ?? [0, 0];
  const seg: number[] = [];
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    const a: [number, number] = points[i - 1] ?? [0, 0];
    const b: [number, number] = points[i] ?? [0, 0];
    const d = Math.hypot(b[0] - a[0], b[1] - a[1]);
    seg.push(d);
    total += d;
  }
  let want = p * total;
  for (let i = 0; i < seg.length; i++) {
    const d = seg[i] ?? 0;
    if (want <= d || i === seg.length - 1) {
      const a: [number, number] = points[i] ?? [0, 0];
      const b: [number, number] = points[i + 1] ?? [0, 0];
      const k = d > 0 ? Math.min(1, want / d) : 1;
      return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    }
    want -= d;
  }
  return points.at(-1) ?? [0, 0];
}

const clamp = (v: number) => Math.min(1, Math.max(0, v));

type Point = [number, number];

const rect = (u0: number, v0: number, u1: number, v1: number): Point[] => [
  [clamp(u0), clamp(v0)],
  [clamp(u1), clamp(v0)],
  [clamp(u1), clamp(v1)],
  [clamp(u0), clamp(v1)],
];

/** The part of a convex polygon inside the unit box, always `points.length + 4` points long. */
function inBox(points: Point[]): Point[] {
  const count = points.length + 4;
  let out = points;
  for (const [axis, edge, sign] of [
    [0, 0, 1],
    [0, 1, -1],
    [1, 0, 1],
    [1, 1, -1],
  ] as const) {
    const next: Point[] = [];
    out.forEach((b, i) => {
      const a = out[(i || out.length) - 1] ?? b;
      const [da, db] = [(a[axis] - edge) * sign, (b[axis] - edge) * sign];
      if (da >= 0 !== db >= 0) {
        const k = da / (da - db);
        next.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
      }
      if (db >= 0) next.push(b);
    });
    out = next;
  }
  const last: Point = out.at(-1) ?? [0.5, 0.5];
  return Array.from({ length: count }, (_, i) => out[i] ?? last);
}

/** Pie sectors around the centre from `from` over `sweep` degrees, clockwise from 12 o'clock. */
function sector(from: number, sweep: number): Point[][] {
  const at = (deg: number): Point => {
    const a = (deg * Math.PI) / 180;
    return [0.5 + 2 * Math.sin(a), 0.5 - 2 * Math.cos(a)];
  };
  // Pieces of at most 90° are convex and reach the corners.
  return Array.from({ length: 4 }, (_, i) => {
    const [a, b] = [from + (sweep * i) / 4, from + (sweep * (i + 1)) / 4];
    return inBox([[0.5, 0.5], at(a), at((a + b) / 2), at(b)]);
  });
}

/**
 * What §19.5.3 filter `filter` has brought in at progress `p` of an entrance, as polygons that do
 * not overlap in fractions of the shape box; their number and points stay the same from frame to
 * frame so the clip interpolates. Which side or corner a filter starts from was measured in the
 * frames of an exported show: `wipe(down)` begins at the bottom edge, the `in` filters close from
 * the edges to the centre.
 */
export function filterShape(filter: string, p: number): Point[][] {
  const [name, sub = ''] = filter.replace(')', '').split('(');
  const inward = sub.startsWith('in');
  switch (name) {
    case 'wipe':
      return [
        sub === 'up'
          ? rect(0, 0, 1, p)
          : sub === 'left'
            ? rect(0, 0, p, 1)
            : sub === 'right'
              ? rect(1 - p, 0, 1, 1)
              : rect(0, 1 - p, 1, 1),
      ];
    case 'slide':
      // The part that has slid into the box from that side.
      return [
        sub === 'fromTop'
          ? rect(0, 0, 1, p)
          : sub === 'fromLeft'
            ? rect(0, 0, p, 1)
            : sub === 'fromRight'
              ? rect(1 - p, 0, 1, 1)
              : rect(0, 1 - p, 1, 1),
      ];
    case 'blinds': {
      const n = 6;
      return Array.from({ length: n }, (_, i) =>
        sub === 'vertical' ? rect(i / n, 0, (i + p) / n, 1) : rect(0, i / n, 1, (i + p) / n),
      );
    }
    case 'randombar': {
      const n = 36;
      return Array.from({ length: n }, (_, i) => {
        const end = (i + ((i * 23) % n < p * n ? 1 : 0)) / n;
        return sub === 'vertical' ? rect(i / n, 0, end, 1) : rect(0, i / n, 1, end);
      });
    }
    case 'checkerboard': {
      // Every other row (column) of squares is half a square on.
      const n = 6;
      const out: Point[][] = [];
      for (let j = 0; j < n; j++) {
        for (let i = -1; i < n; i++) {
          const a = i + (j % 2) / 2;
          out.push(
            sub === 'down'
              ? rect(j / n, a / n, (j + 1) / n, (a + p) / n)
              : rect(a / n, j / n, (a + p) / n, (j + 1) / n),
          );
        }
      }
      return out;
    }
    case 'barn': {
      // In: from both edges inwards; out: from the middle outwards.
      const [a, b] = inward ? [0, p / 2] : [0.5 - p / 2, 0.5];
      return sub.endsWith('Vertical')
        ? [rect(a, 0, b, 1), rect(1 - b, 0, 1 - a, 1)]
        : [rect(0, a, 1, b), rect(0, 1 - b, 1, 1 - a)];
    }
    case 'box': {
      const a = inward ? p / 2 : 0.5 - p / 2;
      return inward
        ? [rect(0, 0, 1, a), rect(0, 1 - a, 1, 1), rect(0, a, a, 1 - a), rect(1 - a, a, 1, 1 - a)]
        : [rect(a, a, 1 - a, 1 - a)];
    }
    case 'plus': {
      // A cross that widens, or four squares growing from the corners.
      const a = inward ? p / 2 : 0.5 - p / 2;
      return inward
        ? [rect(0, 0, a, a), rect(1 - a, 0, 1, a), rect(0, 1 - a, a, 1), rect(1 - a, 1 - a, 1, 1)]
        : [rect(a, 0, 1 - a, 1), rect(0, a, a, 1 - a), rect(1 - a, a, 1, 1 - a)];
    }
    case 'circle':
    case 'diamond': {
      // Its edge passes through the corners when all of the box is inside.
      const corners = name === 'circle' ? 48 : 4;
      const r = (inward ? 1 - p : p) * (name === 'circle' ? Math.SQRT1_2 : 1);
      const round = inBox(
        Array.from({ length: corners }, (_, i): Point => {
          const a = (i * 2 * Math.PI) / corners;
          return [0.5 + r * Math.sin(a), 0.5 - r * Math.cos(a)];
        }),
      );
      return inward ? [rect(0, 0, 1, 1), round.reverse()] : [round];
    }
    case 'strips': {
      // A diagonal edge moving away from the corner the shape comes in from.
      const x = (u: number) => (sub.endsWith('Left') ? 1 - u : u);
      const y = (v: number) => (sub.startsWith('up') ? 1 - v : v);
      return [
        inBox([
          [x(0), y(0)],
          [x(2 * p), y(0)],
          [x(0), y(2 * p)],
        ]),
      ];
    }
    case 'wedge':
      return [...sector(0, 180 * p), ...sector(-180 * p, 180 * p)];
    case 'wheel': {
      const n = Math.min(8, Math.max(1, Number(sub) || 1));
      return Array.from({ length: n }, (_, i) => sector((360 * i) / n, (360 * p) / n)).flat();
    }
    case 'dissolve':
    default: {
      // Pieces in a fixed scattered order.
      const [c, r] = [16, 12];
      const n = c * r;
      return Array.from({ length: n }, (_, k) => {
        const [i, j] = [k % c, Math.floor(k / c)];
        const on = (k * 83 + j * 37) % n < p * n ? 1 : 0;
        return rect(i / c, j / r, (i + on) / c, (j + 1) / r);
      });
    }
  }
}

/**
 * The `clip-path` of filter `filter` at progress `p` in the shape box `[x, y, w, h]` (slide
 * fractions). An exit takes away what the entrance brings in: the rest of the box stays.
 */
export function filterClip(filter: string, p: number, box: Rect, entering: boolean): string {
  const shape = filterShape(filter, p);
  const list = (entering ? shape : [rect(0, 0, 1, 1), ...shape]).map((poly) =>
    poly.map(([u, v]): Point => [box[0] + box[2] * u, box[1] + box[3] * v]),
  );
  return polygonsClip(list, !entering);
}

/**
 * Keyframes of effect `a` for its layer on a `width` × `height` slide, sampled from its tracks
 * (`null` when the effect carries none).
 */
export function playFrames(
  a: SlideAnimInfo,
  width: number,
  height: number,
  steps = 24,
  piece?: Rect,
): Frames | null {
  const play: SlideEffectPlay | undefined = a.play;
  if (!play || play.tracks.length === 0) return null;
  const W = width || 1;
  const H = height || 1;
  const [rx, ry, rw, rh] = a.rect ?? [0, 0, W, H];
  const shape: Rect = [rx / W, ry / H, rw / W, rh / H];
  // Moves are the shape's (`#ppt_x` … were evaluated for it); a word / letter turns, scales and
  // is clipped in its own box.
  const box: Rect = piece ? [piece[0] / W, piece[1] / H, piece[2] / W, piece[3] / H] : shape;
  const base = { x: shape[0] + shape[2] / 2, y: shape[1] + shape[3] / 2, w: shape[2], h: shape[3] };
  const own = { x: box[0] + box[2] / 2, y: box[1] + box[3] / 2 };
  // One run of the effect (an iterated effect's piece lasts the effect's own duration).
  const dur = Math.max(1, play.durMs, piece || a.textBy ? 0 : a.endMs - a.startMs);
  const sets = play.tracks.filter((t) => t.kind === 'set' && t.attr === 'style.visibility');
  // An entrance starts hidden until its first visibility set; anything else starts shown.
  const startVisible = a.class !== 'entr' || sets.length === 0;
  const filter = play.tracks.find(
    (t): t is Extract<SlideEffectTrack, { kind: 'filter' }> =>
      t.kind === 'filter' && !t.filter.startsWith('fade'),
  );
  // A soft edge is a gradient, which does not interpolate: a frame per screen refresh.
  const soft = filter !== undefined && filterMask(filter.filter, 0, box, true) !== null;
  if (soft) steps = Math.max(steps, Math.min(240, Math.ceil(dur / 16)));
  const edge = (f: string, p: number, entering: boolean) =>
    (soft && filterMask(f, p, box, entering, W / H)) || filterClip(f, p, box, entering);
  const cut = soft ? 'mask' : 'clipPath';
  const frames: Frames = [];
  for (let k = 0; k <= steps; k++) {
    const ms = (dur * k) / steps;
    let visible = startVisible;
    for (const t of sets) {
      if (t.kind === 'set' && ms >= t.beginMs) visible = t.value !== 'hidden';
    }
    let opacity = visible ? 1 : 0;
    let [dx, dy, sx, sy, rot] = [0, 0, 1, 1, 0];
    let clip: string | null = null;
    for (const t of play.tracks) {
      const p = trackProgress(t, ms);
      const active = p !== null && (!ended(t, ms) || t.hold);
      switch (t.kind) {
        case 'filter': {
          // Before an entering filter starts the shape is not shown yet.
          const q = p ?? 0;
          const shown = t.entering ? q : 1 - q;
          if (t.filter.startsWith('fade')) {
            if (p !== null || t.entering) opacity *= shown;
          } else if (t === filter) {
            clip = edge(t.filter, q, t.entering);
          }
          break;
        }
        case 'anim': {
          if (!active || p === null) break;
          const v = keyValue(t.keys, p, t.discrete);
          if (t.attr === 'ppt_x') dx += v - base.x;
          else if (t.attr === 'ppt_y') dy += v - base.y;
          else if (t.attr === 'ppt_w') sx *= base.w > 0 ? v / base.w : 1;
          else if (t.attr === 'ppt_h') sy *= base.h > 0 ? v / base.h : 1;
          else if (t.attr === 'style.rotation' || t.attr === 'r') rot += v;
          else if (t.attr === 'style.opacity') opacity *= clamp(v);
          break;
        }
        case 'set':
          if (t.attr === 'style.opacity' && p !== null) opacity *= clamp(Number(t.value) || 0);
          break;
        case 'motion': {
          if (!active || p === null) break;
          const [mx, my] = along(t.points, p);
          dx += mx;
          dy += my;
          break;
        }
        case 'rotate':
          if (active && p !== null) rot += t.by * p;
          break;
        case 'scale':
          if (active && p !== null) {
            sx *= t.from[0] + (t.to[0] - t.from[0]) * p;
            sy *= t.from[1] + (t.to[1] - t.from[1]) * p;
          }
          break;
        default:
          break;
      }
    }
    const pct = (v: number) => `${Math.round(v * 100000) / 1000}%`;
    const frame: Record<string, string | number> = {
      offset: k / steps,
      opacity: Math.round(opacity * 1000) / 1000,
      transform: `translate(${pct(dx)}, ${pct(dy)}) rotate(${Math.round(rot * 100) / 100}deg) scale(${Math.round(sx * 10000) / 10000}, ${Math.round(sy * 10000) / 10000})`,
      transformOrigin: `${pct(own.x)} ${pct(own.y)}`,
    };
    if (clip) frame[cut] = clip;
    frames.push(frame);
  }
  // A filter that starts late still needs a clip on every frame (same polygon shape).
  if (filter && frames.some((f) => !f[cut])) {
    const full = edge(filter.filter, 1, filter.entering);
    for (const f of frames) if (!f[cut]) f[cut] = full;
  }
  return frames;
}

/**
 * Opacity keyframes of the drawing of the shape in the colours its §19.5.2 animClr behaviours
 * end on, over the plain layer: it fades in while a colour change runs (blending the two
 * drawings is the RGB interpolation of the change) and stays when the behaviour holds. `null`
 * when the effect changes no colour.
 */
export function tintFrames(a: SlideAnimInfo, steps = 24): Frames | null {
  const play = a.play;
  const tracks = (play?.tracks ?? []).filter((t) => t.kind === 'color' && t.to !== null);
  if (!play || tracks.length === 0 || !a.tint) return null;
  const dur = Math.max(1, play.durMs);
  const frames: Frames = [];
  for (let k = 0; k <= steps; k++) {
    frames.push({
      offset: k / steps,
      opacity: Math.round(tintAt(tracks, (dur * k) / steps) * 1000) / 1000,
    });
  }
  return frames;
}

function tintAt(tracks: SlideEffectTrack[], ms: number): number {
  let o = 0;
  for (const t of tracks) {
    const p = trackProgress(t, ms);
    if (p === null || (ended(t, ms) && !t.hold)) continue;
    o = Math.max(o, p);
  }
  return o;
}

/** Opacity of the colour drawing once the effect is done (1: the new colours stay). */
export function tintAfter(a: SlideAnimInfo): number {
  const tracks = (a.play?.tracks ?? []).filter((t) => t.kind === 'color' && t.to !== null);
  return tracks.length && a.tint ? tintAt(tracks, Number.MAX_SAFE_INTEGER) : 0;
}

/**
 * When each piece of an effect run word by word / letter by letter starts (ms after the
 * effect): its word's or letter's place in the order (§19.5 iterate type, backwards) times the
 * step. `pieces` are the layer's letters with their word.
 */
export function pieceOrder(a: SlideAnimInfo, pieces: { word: number; letter: number }[]): number[] {
  const byWord = a.textBy === 'wd';
  const key = (p: { word: number; letter: number }) => (byWord ? p.word : p.letter);
  const last = pieces.reduce((m, p) => Math.max(m, key(p)), 0);
  const step = a.textStepMs ?? 0;
  return pieces.map((p) => (a.textBackwards ? last - key(p) : key(p)) * step);
}
