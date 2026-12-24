import { describe, expect, it } from 'vitest';
import { a1, parseA1, rangeA1, rangeOf, single, type Direction, type Selection } from '../src/grid';
import type { Merge } from '../src/gridView';
import {
  advanceOver,
  isOneCell,
  moveOver,
  runReturn,
  shownCell,
  shownSelection,
} from '../src/mergedSelection';

/** A17:C18; the expectations were read off desktop Excel. */
const MERGES: Merge[] = [[16, 0, 17, 2]];
const at = (ref: string): Selection => parseA1(ref)!;
const shown = (s: Selection) => {
  const x = shownSelection(s, MERGES);
  return `${a1(x.active)} ${rangeA1(rangeOf(x))}`;
};
const walk = (from: string, keys: [Direction, boolean?][]) => {
  let s = at(from);
  return keys.map(([dir, extend]) => {
    s = moveOver(s, dir, !!extend, 1, undefined, MERGES);
    return shown(s);
  });
};

describe('selection and merged cells', () => {
  it('shows the top-left cell, the merged range selected whole', () => {
    expect(shown(at('B17'))).toBe('A17 A17:C18');
    expect(shown(at('C18:E19'))).toBe('A17 A17:E19');
    expect(shown(at('E19:B18'))).toBe('E19 A17:E19');
    expect(shown(at('D5'))).toBe('D5 D5');
    const s = at('D5');
    expect(shownSelection(s, MERGES)).toBe(s);
    // A column picked on its header stays that column.
    expect(shown(at('B1:B1000'))).toBe('B1 B1:B1000');
  });

  it('goes on from the far side in the same column or row', () => {
    expect(walk('B16', [['down'], ['down'], ['up'], ['up']])).toEqual([
      'A17 A17:C18',
      'B19 B19',
      'A17 A17:C18',
      'B16 B16',
    ]);
    expect(walk('D18', [['left'], ['right']])).toEqual(['A17 A17:C18', 'D18 D18']);
    expect(walk('D18', [['left'], ['down']])).toEqual(['A17 A17:C18', 'C19 C19']);
    expect(walk('B16', [['down'], ['right']])).toEqual(['A17 A17:C18', 'D17 D17']);
  });

  it('extends over a merged range as over one cell', () => {
    expect(
      walk('B16', [
        ['down', true],
        ['down', true],
        ['up', true],
      ]),
    ).toEqual(['B16 A16:C18', 'B16 A16:C19', 'B16 A16:C18']);
    expect(
      walk('A17', [
        ['up', true],
        ['down', true],
        ['down', true],
      ]),
    ).toEqual(['A17 A16:C18', 'A17 A17:C18', 'A17 A17:C19']);
    // Every press changes what is selected.
    expect(
      walk('B16:D16', [
        ['down', true],
        ['down', true],
      ]),
    ).toEqual(['B16 A16:D18', 'B16 A16:D19']);
  });

  it('visits a merged cell once inside a selection', () => {
    const visit = (from: string, dir: Direction, n: number) => {
      let s = at(from);
      return Array.from({ length: n }, () => {
        s = advanceOver(s, dir, undefined, MERGES);
        return a1(shownSelection(s, MERGES).active);
      });
    };
    expect(visit('B15:D20', 'down', 8)).toEqual([
      'B16',
      'B19',
      'B20',
      'C15',
      'C16',
      'C19',
      'C20',
      'D15',
    ]);
    expect(visit('A16:D19', 'right', 8)).toEqual([
      'B16',
      'C16',
      'D16',
      'A17',
      'D17',
      'D18',
      'A19',
      'B19',
    ]);
    expect(visit('A16:D19', 'left', 6)).toEqual(['D19', 'C19', 'B19', 'A19', 'D18', 'D17']);
    // One merged cell selected is a single cell.
    expect(visit('A17:C18', 'down', 1)).toEqual(['A19']);
  });

  it('knows one cell from several, and where a run of tabs returns to', () => {
    expect(isOneCell(rangeOf(at('A17:C18')), MERGES)).toBe(true);
    expect(isOneCell(rangeOf(at('A17:C19')), MERGES)).toBe(false);
    expect(shownCell({ row: 17, col: 2 }, MERGES)).toEqual({ row: 16, col: 0 });
    expect(runReturn(16, 0, MERGES)).toEqual(single({ row: 16, col: 0 }));
    expect(runReturn(16, 1, MERGES)).toEqual(single({ row: 18, col: 2 }));
  });
});
