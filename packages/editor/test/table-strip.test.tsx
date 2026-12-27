import { stripRun } from '@blueoffice/ui';
import { describe, expect, it } from 'vitest';
import { DEFAULT_LOOK_OPTIONS, TABLE_LOOKS } from '../src/TableStyles';
import { stripLooks } from '../src/TableSets';

const looks = TABLE_LOOKS.map((l) => ({ id: l.id, label: l.id, preview: null }));
const run = (current: string, own: typeof looks = []) =>
  stripRun(
    stripLooks((k: string) => k, DEFAULT_LOOK_OPTIONS, own, looks),
    current,
    6,
  ).map((c) => c.id);

describe('the table styles on the ribbon', () => {
  it('starts with a row in the accents of the theme', () => {
    expect(run('')).toEqual([1, 2, 3, 4, 5, 6].map((n) => `mesh-accent${n}`));
  });

  it('shows the row of the current style', () => {
    expect(run('ledger-accent3')).toEqual([1, 2, 3, 4, 5, 6].map((n) => `ledger-accent${n}`));
    expect(run('grid')).toContain('gridLight');
  });

  it('a style of the file comes first', () => {
    const own = [{ id: 'style:Mine', label: 'Mine', preview: null }];
    expect(run('style:Mine', own).slice(0, 2)).toEqual(['style:Mine', 'mesh-accent1']);
  });
});
