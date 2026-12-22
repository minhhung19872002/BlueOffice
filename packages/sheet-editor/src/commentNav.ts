/** Review ▸ Previous / Next comment: row by row, on to the other sheets, round the workbook. */
import type { SheetHost, SheetThreadInfo } from '@blueoffice/platform';

export interface CommentAt {
  sheet: number;
  row: number;
  col: number;
}

type Cell = Pick<SheetThreadInfo, 'row' | 'col'>;
const order = (a: Cell, b: Cell) => a.row - b.row || a.col - b.col;

/** The comment before / after `at` (`null`: the first / last one of the sheet). */
export function stepComment<T extends Cell>(
  threads: readonly T[],
  at: Cell | null,
  forward: boolean,
): T | null {
  const sorted = [...threads].sort(order);
  if (forward) return sorted.find((x) => !at || order(x, at) > 0) ?? null;
  return sorted.reverse().find((x) => !at || order(x, at) < 0) ?? null;
}

/** `null` when the workbook has no comment. */
export async function findComment(
  host: Pick<SheetHost, 'exec'>,
  sheets: number,
  from: CommentAt,
  forward: boolean,
): Promise<CommentAt | null> {
  // The last step comes back to the first sheet, from its other end.
  for (let i = 0; i <= sheets; i++) {
    const sheet = (from.sheet + (forward ? i : sheets * 2 - i)) % sheets;
    const list = await host.exec<SheetThreadInfo[]>({ cmd: 'comments', sheet });
    const hit = stepComment(Array.isArray(list) ? list : [], i === 0 ? from : null, forward);
    if (hit) return { sheet, row: hit.row, col: hit.col };
  }
  return null;
}
