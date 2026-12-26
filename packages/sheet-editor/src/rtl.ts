/**
 * Sheets whose columns run from the right (§18.3.1.87 `rightToLeft`): the row headers and the
 * frozen columns are at the right, and the sheet scrolls to the left. Positions along the
 * columns ("logical" ones) count from the edge the sheet starts at.
 */
import type { Direction } from './grid';

type Box = { x: number; y: number; w: number; h: number };

/** How far a grid is scrolled along its columns (the browser counts below zero to the left). */
export const scrolledX = (el: { scrollLeft: number }) => Math.abs(el.scrollLeft);

/** Scrolls a grid `x` pixels along its columns. */
export function scrollAlong(el: { scrollLeft: number }, x: number, rtl: boolean | undefined) {
  el.scrollLeft = rtl ? -Math.max(0, x) || 0 : Math.max(0, x);
}

/** Scrolls a grid to `x` pixels along its columns and `y` along its rows. */
export function scrollGrid(
  el: { scrollTo(x: number, y: number): void },
  x: number,
  y: number,
  rtl: boolean | undefined,
) {
  el.scrollTo(rtl ? -Math.max(0, x) || 0 : Math.max(0, x), Math.max(0, y));
}

/** `box` in a view `width` wide seen from the edge its sheet starts at (and back). */
export function along<T extends Box>(box: T, width: number, rtl: boolean | undefined): T {
  return rtl ? { ...box, x: width - box.x - box.w } : box;
}

/** The way an arrow key goes on the sheet: Left is where it points, also on a mirrored one. */
export function arrowWay(dir: Direction, rtl: boolean | undefined): Direction {
  if (!rtl) return dir;
  return dir === 'left' ? 'right' : dir === 'right' ? 'left' : dir;
}
