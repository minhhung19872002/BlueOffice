import type { PivotInfo } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { drillButton, onDrillButton } from '../src/pivot';

const report = (r0: number, drill: PivotInfo['drill']) =>
  ({ area: { r0, c0: 0, r1: r0 + 5, c1: 3 }, drill }) as PivotInfo;

describe('the + / − buttons of pivot items', () => {
  const list = [report(2, [[3, 0, 4.2]]), report(20, [[22, 1, 15]]), report(40, undefined)];

  it('are found by their cell', () => {
    expect(drillButton(list, 3, 0)).toBe(4.2);
    expect(drillButton(list, 22, 1)).toBe(15);
    expect(drillButton(list, 4, 0)).toBeNull();
    expect(drillButton(list, 41, 0)).toBeNull();
    expect(drillButton(list, 100, 0)).toBeNull();
  });

  it('take a click a little beside the box, not on the label', () => {
    expect([2, 3, 8, 12, 14].map((x) => onDrillButton(4.2, x))).toEqual([
      false,
      true,
      true,
      true,
      false,
    ]);
    expect(onDrillButton(null, 5)).toBe(false);
  });
});
