import { expect, it } from 'vitest';
import { nameOf, type NamedRange } from '../src/rangeNames';

const at = (sheet: number, r0: number, c0: number, r1: number, c1: number) => ({
  sheet,
  range: { r0, c0, r1, c1 },
});
const names: NamedRange[] = [
  { name: 'Tổng', at: at(0, 1, 1, 3, 1) },
  { name: 'Doanh_thu', at: at(0, 1, 1, 3, 1) },
  { name: 'Lãi', at: at(1, 0, 0, 0, 0) },
  { name: 'Thuế', at: null },
];

it('names exactly the selected cells of the shown sheet', () => {
  expect(nameOf(names, 0, { r0: 1, c0: 1, r1: 3, c1: 1 })).toBe('Doanh_thu');
  expect(nameOf(names, 0, { r0: 1, c0: 1, r1: 2, c1: 1 })).toBeNull();
  expect(nameOf(names, 1, { r0: 1, c0: 1, r1: 3, c1: 1 })).toBeNull();
  expect(nameOf(names, 1, { r0: 0, c0: 0, r1: 0, c1: 0 })).toBe('Lãi');
  expect(nameOf(names, 0, { r0: 0, c0: 0, r1: 0, c1: 0 })).toBeNull();
});
