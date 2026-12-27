import { expect, it } from 'vitest';
import { asPercent, isPercentFormat, overtypedPercent, startsPercent } from '../src/percentEntry';

it('knows the formats of percentages', () => {
  for (const code of ['0%', '0.00%', '0.0%;[Red]-0.0%', '"x "0%'])
    expect(isPercentFormat(code)).toBe(true);
  for (const code of ['General', '0"%"', '0\\%', '0;0%', 'm/d/yyyy', ''])
    expect(isPercentFormat(code)).toBe(false);
});

it('adds the sign to numbers only, once', () => {
  expect(['5', '-5', '+5'].every(startsPercent)).toBe(true);
  expect(['', '-', ',5', '.5', '=5', '$5', 'a1', '5%'].some(startsPercent)).toBe(false);
  expect(asPercent('12,5')).toBe('12,5%');
  for (const t of ['=5', 'abc', ',5', '5%', '']) expect(asPercent(t)).toBe(t);
  expect(overtypedPercent('5%%', 2)).toBe('5%');
  expect(overtypedPercent('5%%', 3)).toBeNull();
});
