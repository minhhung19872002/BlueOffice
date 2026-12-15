import { describe, expect, it } from 'vitest';
import { DATE_TIME_PICTURES, formatDatePicture } from '../src/DateTimeDialog';

describe('formatDatePicture', () => {
  const d = new Date(2026, 11, 5, 14, 7, 9); // Saturday 5 December 2026, 14:07:09

  it('formats the date pictures of the Date and Time dialog', () => {
    expect(formatDatePicture(d, 'M/d/yyyy')).toBe('12/5/2026');
    expect(formatDatePicture(d, 'dddd, MMMM d, yyyy')).toBe('Saturday, December 5, 2026');
    expect(formatDatePicture(d, 'd-MMM-yy')).toBe('5-Dec-26');
    expect(formatDatePicture(d, 'MMM. d, yy')).toBe('Dec. 5, 26');
    expect(formatDatePicture(d, 'dd/MM/yyyy')).toBe('05/12/2026');
  });

  it('formats times in 12 and 24 hours', () => {
    expect(formatDatePicture(d, 'h:mm am/pm')).toBe('2:07 PM');
    expect(formatDatePicture(d, 'HH:mm:ss')).toBe('14:07:09');
    expect(formatDatePicture(new Date(2026, 0, 1, 0, 5), 'h:mm am/pm')).toBe('12:05 AM');
  });

  it('formats every offered picture without leaving tokens behind', () => {
    for (const list of Object.values(DATE_TIME_PICTURES)) {
      for (const p of list) expect(formatDatePicture(d, p)).not.toMatch(/yy|MM|dd|HH/);
    }
  });
});
