/** The margins set last in Page Setup, for "Last Custom Setting" of the Margins menu. */

export interface CustomMargins {
  /** Left, right, top, bottom in inches (ECMA-376 Part 1, §18.3.1.62 pageMargins). */
  margins: [number, number, number, number];
  /** Header and footer. */
  hfMargins: [number, number];
}

const KEY = 'blueoffice.sheet.lastMargins';

const widths = (v: unknown, n: number): v is number[] =>
  Array.isArray(v) && v.length === n && v.every((x) => typeof x === 'number' && x >= 0 && x < 100);

export function lastMargins(): CustomMargins | null {
  try {
    const m = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<CustomMargins> | null;
    return m && widths(m.margins, 4) && widths(m.hfMargins, 2) ? (m as CustomMargins) : null;
  } catch {
    return null;
  }
}

export function keepMargins(m: CustomMargins): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(m));
  } catch {
    // No storage: not remembered.
  }
}
