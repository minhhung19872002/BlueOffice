/** Places in the slide sorter: zoom, rows, gaps, and the commands that copy slides into one. */
import type { SlideCommand } from '@blueoffice/platform';

/** The zoom goes from 20 to 200 % and starts at 100 %, where a slide has a quarter of its size. */
export const SORTER_ZOOM = { min: 0.2, max: 2, start: 1 } as const;
/** Part of its full width a slide has at 100 %. */
export const AT_FULL = 0.25;

export const clampSorterZoom = (z: number) =>
  Math.min(SORTER_ZOOM.max, Math.max(SORTER_ZOOM.min, Math.round(z * 100) / 100));

export interface Box {
  index: number;
  left: number;
  top: number;
  width: number;
  height: number;
}

const middle = (b: Box) => b.left + b.width / 2;

/** The slide above (`by` −1) or below `from`: the nearest of the next row, over the headings. */
export function slideInRow(boxes: readonly Box[], from: number, by: 1 | -1): number | null {
  const own = boxes.find((b) => b.index === from);
  if (!own) return null;
  const beyond = boxes.filter((b) => (by > 0 ? b.top > own.top + 1 : b.top < own.top - 1));
  if (!beyond.length) return null;
  const tops = beyond.map((b) => b.top);
  const row = by > 0 ? Math.min(...tops) : Math.max(...tops);
  return beyond
    .filter((b) => Math.abs(b.top - row) <= 1)
    .reduce((a, b) =>
      Math.abs(middle(b) - middle(own)) < Math.abs(middle(a) - middle(own)) ? b : a,
    ).index;
}

/** A place between slides: before slide `to`, on that `side` of slide `at`. */
export interface Gap {
  to: number;
  at: number;
  side: 'before' | 'after';
  /** Its section, where the slide `at` does not tell it: over the heading of one. */
  section?: number;
}

/** The gap at a point: the slides from `to` on come after it; `after` is the slide it belongs to. */
export function gapAt(boxes: readonly Box[], x: number, y: number): Gap | null {
  if (!boxes.length) return null;
  const off = (b: Box) => (y < b.top ? b.top - y : Math.max(0, y - (b.top + b.height)));
  const near = Math.min(...boxes.map(off));
  const row = boxes.filter((b) => !(off(b) > near));
  const next = row.find((b) => x < middle(b));
  const b = next ?? row[row.length - 1]!;
  return next
    ? { to: b.index, at: b.index, side: 'before' }
    : { to: b.index + 1, at: b.index, side: 'after' };
}

/** The slides `sel` before slide `to`, as a block: the commands, and where they are then. */
export function moveInto(
  sel: readonly number[],
  to: number,
  count: number,
  section?: number,
): { cmds: SlideCommand[]; placed: number[] } {
  const order = Array.from({ length: count }, (_, i) => i);
  const cmds: SlideCommand[] = [];
  let at = to;
  for (const x of [...sel].sort((a, b) => a - b)) {
    const from = order.indexOf(x);
    const dest = Math.min(at > from ? at - 1 : at, count - 1);
    // The same place may still be the other side of a section boundary.
    if (from !== dest || section !== undefined) {
      order.splice(from, 1);
      order.splice(dest, 0, x);
      cmds.push({ cmd: 'moveSlide', from, to: dest, section });
    }
    at = dest + 1;
  }
  return { cmds, placed: [...sel].sort((a, b) => a - b).map((x) => order.indexOf(x)) };
}

/** After `added` new slides came behind slide `gap.at`: the commands that put them into the gap. */
export function settleGap(gap: Gap, added: number, section?: number): SlideCommand[] {
  if (gap.to === 0) return [{ cmd: 'moveSlide', from: 0, to: added }];
  if (section === undefined) return [];
  // From the last one on, so that the sections stay in order at every step.
  return Array.from({ length: added }, (_, i) => gap.to + added - 1 - i).map((x) => ({
    cmd: 'moveSlide',
    from: x,
    to: x,
    section,
  }));
}

/** Copies of the slides `sel` before slide `to`: the commands, and where the copies are then. */
export function copyInto(
  sel: readonly number[],
  to: number,
  count: number,
  section?: number,
): { cmds: SlideCommand[]; placed: number[] } {
  const order = Array.from({ length: count }, (_, i) => String(i));
  const before = order[to];
  const cmds: SlideCommand[] = [];
  const copies = [...sel]
    .sort((a, b) => a - b)
    .map((x) => {
      const index = order.indexOf(String(x));
      cmds.push({ cmd: 'duplicateSlide', index });
      const goal = before === undefined ? order.length : order.indexOf(before);
      // The copy arises behind its slide; taken out there, the places behind it close up.
      if (goal !== index + 1 || section !== undefined) {
        cmds.push({ cmd: 'moveSlide', from: index + 1, to: goal, section });
      }
      order.splice(goal, 0, `copy ${x}`);
      return `copy ${x}`;
    });
  return { cmds, placed: copies.map((c) => order.indexOf(c)) };
}
