import type { DrawingInfo } from '@blueoffice/platform';

/** How near (points) a press must be to the edge or a sizing handle of an object. */
export const GRIP = 5;
/** Distance (points) of the turning handle from the edge of the object. */
export const KNOB_GAP = 18;
/** Smallest side an object is dragged to, points. */
const LEAST = 8;

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
/** The edges a sizing handle moves: -1 left / top, 1 right / bottom, 0 neither. */
export interface Handle {
  ex: -1 | 0 | 1;
  ey: -1 | 0 | 1;
}

/** (`x`, `y`) turned about (`cx`, `cy`) by `degrees` clockwise. */
export function turned(
  x: number,
  y: number,
  cx: number,
  cy: number,
  degrees: number,
): { x: number; y: number } {
  if (!degrees) return { x, y };
  const a = (degrees * Math.PI) / 180;
  const [sin, cos] = [Math.sin(a), Math.cos(a)];
  const [dx, dy] = [x - cx, y - cy];
  return { x: cx + dx * cos - dy * sin, y: cy + dx * sin + dy * cos };
}

/** A point of the page in the frame of `d` before its turn. */
export function inFrame(d: Box & { rotation?: number }, x: number, y: number) {
  return turned(x, y, d.x + d.w / 2, d.y + d.h / 2, -(d.rotation ?? 0));
}

/**
 * The sizing handle of `d` at (`x`, `y`): which edges it moves (-1 left / top, 1 right / bottom,
 * 0 neither); `null` off the handles.
 */
export function handleAt(d: Box, x: number, y: number): Handle | null {
  const on = (v: number, from: number, size: number): -1 | 0 | 1 | null =>
    Math.abs(v - from) <= GRIP
      ? -1
      : Math.abs(v - from - size) <= GRIP
        ? 1
        : Math.abs(v - from - size / 2) <= GRIP
          ? 0
          : null;
  const ex = on(x, d.x, d.w);
  const ey = on(y, d.y, d.h);
  return ex === null || ey === null || (ex === 0 && ey === 0) ? null : { ex, ey };
}

/** The frame of an object after its handle was dragged by (`dx`, `dy`). */
export function resized(d: Box, { ex, ey }: Handle, dx: number, dy: number): Box {
  const w = Math.max(LEAST, d.w + ex * dx);
  const h = Math.max(LEAST, d.h + ey * dy);
  return { x: ex < 0 ? d.x + d.w - w : d.x, y: ey < 0 ? d.y + d.h - h : d.y, w, h };
}

/**
 * The frame (before the turn) of an object, turned or not, after its handle was dragged by
 * (`dx`, `dy`) on the page: the edge or corner across stays where it is seen. `keep`: a corner
 * keeps the proportions.
 */
export function dragged(
  d: Box & { rotation?: number },
  handle: Handle,
  dx: number,
  dy: number,
  keep: boolean,
): Box {
  const degrees = d.rotation ?? 0;
  const by = turned(dx, dy, 0, 0, -degrees);
  let to = resized(d, handle, by.x, by.y);
  if (keep && handle.ex !== 0 && handle.ey !== 0 && d.w > 0 && d.h > 0) {
    // The side dragged further, for its length, leads.
    const kx = to.w / d.w;
    const ky = to.h / d.h;
    const k = Math.max(Math.abs(kx - 1) > Math.abs(ky - 1) ? kx : ky, LEAST / Math.min(d.w, d.h));
    to = resized(d, handle, handle.ex * d.w * (k - 1), handle.ey * d.h * (k - 1));
  }
  if (!degrees) return to;
  // The box turns about its own centre: bring the new centre to where the old frame has it.
  const c = turned(to.x + to.w / 2, to.y + to.h / 2, d.x + d.w / 2, d.y + d.h / 2, degrees);
  return { x: c.x - to.w / 2, y: c.y - to.h / 2, w: to.w, h: to.h };
}

/** Side of the object the turning handle is on: above it, or below when the page ends there. */
export function knobSide(d: Box & { rotation?: number }): 'top' | 'bottom' {
  return knobPoint(d, 'top').y >= 2 ? 'top' : 'bottom';
}

function knobPoint(d: Box & { rotation?: number }, side: 'top' | 'bottom') {
  const y = side === 'top' ? d.y - KNOB_GAP : d.y + d.h + KNOB_GAP;
  return turned(d.x + d.w / 2, y, d.x + d.w / 2, d.y + d.h / 2, d.rotation ?? 0);
}

/** (`x`, `y`) is on the turning handle of `d`; a group has none. */
export function onKnob(d: DrawingInfo, x: number, y: number): boolean {
  if (d.rotation === undefined) return false;
  const p = knobPoint(d, knobSide(d));
  return Math.hypot(x - p.x, y - p.y) <= GRIP + 1;
}

/** Turn (0 ≤ degrees < 360) that puts the handle on `side` at (`x`, `y`); `snap`: steps of 15°. */
export function turnTo(
  d: Box,
  side: 'top' | 'bottom',
  x: number,
  y: number,
  snap: boolean,
): number {
  const a = (Math.atan2(y - (d.y + d.h / 2), x - (d.x + d.w / 2)) * 180) / Math.PI;
  const step = snap ? 15 : 1;
  const degrees = Math.round((a + (side === 'top' ? 90 : -90)) / step) * step;
  return ((degrees % 360) + 360) % 360;
}
