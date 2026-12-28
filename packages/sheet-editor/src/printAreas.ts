/** Add to Print Area: a further range of cells to print. */
import type { SheetRange } from '@blueoffice/platform';

const meet = (a: SheetRange, b: SheetRange): boolean =>
  a.r0 <= b.r1 && b.r0 <= a.r1 && a.c0 <= b.c1 && b.c0 <= a.c1;

/** `a` and `b` as one range when they lie side by side and are as long there, or nothing. */
function joined(a: SheetRange, b: SheetRange): SheetRange | null {
  const columns = a.c0 === b.c0 && a.c1 === b.c1 && (a.r1 + 1 === b.r0 || b.r1 + 1 === a.r0);
  const rows = a.r0 === b.r0 && a.r1 === b.r1 && (a.c1 + 1 === b.c0 || b.c1 + 1 === a.c0);
  return columns || rows
    ? {
        r0: Math.min(a.r0, b.r0),
        c0: Math.min(a.c0, b.c0),
        r1: Math.max(a.r1, b.r1),
        c1: Math.max(a.c1, b.c1),
      }
    : null;
}

/** `areas` with `range` as the last one, joined with the area beside it; nothing when it lies
 * on cells already printed. */
export function withArea(areas: readonly SheetRange[], range: SheetRange): SheetRange[] | null {
  if (areas.some((a) => meet(a, range))) return null;
  const beside = areas.find((a) => joined(a, range));
  return [...areas.filter((a) => a !== beside), (beside && joined(beside, range)) ?? range];
}
