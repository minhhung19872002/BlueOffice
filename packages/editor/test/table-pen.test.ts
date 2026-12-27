import { expect, test } from 'vitest';
import { pointsText } from '../src/TableBorderPen';

test('line weights are written with fractions', () => {
  expect([0.25, 0.5, 0.75, 1, 1.5, 2.25, 6].map(pointsText)).toEqual([
    '¼',
    '½',
    '¾',
    '1',
    '1½',
    '2¼',
    '6',
  ]);
});
