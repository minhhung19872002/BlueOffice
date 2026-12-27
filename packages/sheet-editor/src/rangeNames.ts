/** The Name Box shows the name of the selected cells instead of their address. */
import type { SheetHost, SheetRange } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import type { Range } from './grid';

/** A name of the `names` command; `at`: the cells it stands for, when it is a fixed range. */
export interface NamedRange {
  name: string;
  at?: { sheet: number; range: SheetRange } | null;
}

/** The name of exactly these cells; of several the first in alphabetical order. */
export function nameOf(names: readonly NamedRange[], sheet: number, r: Range): string | null {
  const found = names.filter(
    ({ at }) =>
      at?.sheet === sheet &&
      at.range.r0 === r.r0 &&
      at.range.c0 === r.c0 &&
      at.range.r1 === r.r1 &&
      at.range.c1 === r.c1,
  );
  return found.map((n) => n.name).sort((a, b) => a.localeCompare(b))[0] ?? null;
}

const NONE: readonly NamedRange[] = [];

/** The names of the workbook that stand for cells, read again after each change. */
export function useRangeNames(host: SheetHost | undefined, revision: number) {
  const [names, setNames] = useState(NONE);
  useEffect(() => {
    if (!host) return;
    let live = true;
    host.exec<NamedRange[]>({ cmd: 'names' }).then(
      (l) => {
        if (!live) return;
        const next = Array.isArray(l) ? l.filter((n) => n.at) : NONE;
        // Most changes touch no name: nothing is drawn again for them.
        setNames((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
      },
      () => live && setNames(NONE),
    );
    return () => {
      live = false;
    };
  }, [host, revision]);
  return names;
}
