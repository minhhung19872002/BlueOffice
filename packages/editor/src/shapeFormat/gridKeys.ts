import type { KeyboardEvent } from 'react';

export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const DIRECTIONS: Record<string, readonly [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** Index of the nearest rectangle beyond `from` in direction (`dx`, `dy`); -1: none. */
export function nearest(from: Rect, all: readonly Rect[], dx: number, dy: number): number {
  const middle = (r: Rect) => [r.left + r.width / 2, r.top + r.height / 2] as const;
  const [x, y] = middle(from);
  let best = -1;
  let least = Infinity;
  all.forEach((r, i) => {
    const [cx, cy] = middle(r);
    const ahead = (cx - x) * dx + (cy - y) * dy;
    if (ahead < 1) return;
    // Across counts more: a row is walked to its end before the next one.
    const cost = ahead + 4 * Math.abs((cx - x) * dy + (cy - y) * dx);
    if (cost < least) {
      least = cost;
      best = i;
    }
  });
  return best;
}

/** `onKeyDown` of a panel of tiles: the arrows go to the tile on that side. */
export function gridKeys(e: KeyboardEvent<HTMLElement>): void {
  const to = DIRECTIONS[e.key];
  const at = e.target;
  if (!to || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
  if (!(at instanceof HTMLButtonElement)) return;
  const tiles = [...e.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
  const i = nearest(
    at.getBoundingClientRect(),
    tiles.map((b) => b.getBoundingClientRect()),
    ...to,
  );
  if (i < 0) return;
  e.preventDefault();
  // Neither the menu's own arrows nor the document's.
  e.stopPropagation();
  tiles[i]!.focus();
}
