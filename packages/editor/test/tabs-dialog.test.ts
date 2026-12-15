import { describe, expect, it } from 'vitest';
import { parseTabPos, setTab } from '../src/TabsDialog';

describe('tabs dialog', () => {
  it('sets a stop in order, replacing one at the same place', () => {
    const tabs = setTab([{ pos: 2880 }, { pos: 720 }], { pos: 1440, align: 'center' });
    expect(tabs.map((t) => t.pos)).toEqual([720, 1440, 2880]);
    expect(setTab(tabs, { pos: 1441, align: 'right' })).toEqual([
      { pos: 720 },
      { pos: 1441, align: 'right' },
      { pos: 2880 },
    ]);
  });

  it('reads positions in the display unit', () => {
    expect(parseTabPos('1.5', 1440)).toBe(2160);
    expect(parseTabPos('2,5', 567)).toBe(1418);
    expect(parseTabPos('1"', 1440)).toBe(1440);
    expect(parseTabPos('3 cm', 567)).toBe(1701);
    expect(parseTabPos('', 1440)).toBeNull();
    expect(parseTabPos('-1', 1440)).toBeNull();
  });
});
