import { describe, expect, it } from 'vitest';
import { calendarWeeks, quickTableCommands, quickTableSpec } from '../src/QuickTables';
import { DEFAULT_LOOK_OPTIONS } from '../src/TableStyles';

describe('quick tables', () => {
  it('lays a month out in weeks starting on Monday', () => {
    // December 2026 starts on a Tuesday and has 31 days.
    const weeks = calendarWeeks(2026, 11);
    expect(weeks[0]).toEqual(['', '1', '2', '3', '4', '5', '6']);
    expect(weeks.at(-1)).toEqual(['28', '29', '30', '31', '', '', '']);
    expect(weeks.flat().filter(Boolean)).toHaveLength(31);
  });
  it('builds rows from the sample text; a subheading fills the first cell', () => {
    const text = (k: string) => (k === 'quickTables.data.subheads' ? 'A|B\n# Group\nx|1' : k);
    const spec = quickTableSpec('subheads', text, 'en-US');
    expect(spec.rows).toEqual([
      ['A', 'B'],
      ['Group', ''],
      ['x', '1'],
    ]);
  });
  it('titles the calendar with the month in the language', () => {
    const spec = quickTableSpec('calendar', (k) => k, 'en-US', new Date(2026, 11, 15));
    expect(spec.title).toBe('December 2026');
    expect(spec.rows[0]?.[0]).toBe('Mon');
  });
  it('types the cells with Tab between them, then applies the look', () => {
    const cmds = quickTableCommands(
      {
        rows: [
          ['A', 'B'],
          ['', '1'],
        ],
        look: 'listBlue',
      },
      DEFAULT_LOOK_OPTIONS,
    );
    expect(cmds.map((c) => c.cmd)).toEqual([
      'insertTable',
      'insertText',
      'tab',
      'insertText',
      'tab',
      'tab',
      'insertText',
      'tableEdit',
    ]);
  });
});
