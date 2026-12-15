import { describe, expect, it } from 'vitest';
import { findRecipient } from '../src/FindRecipientDialog';
import { addressFields, greetingField, matchFields } from '../src/MergeBlockDialog';

describe('address block and greeting line fields', () => {
  it('orders an address with names on one line and city / state / zip together', () => {
    const fields = ['Zip', 'City', 'FirstName', 'Address', 'LastName', 'State', 'Email'];
    expect(addressFields(fields)).toEqual([
      { field: 'FirstName', newLine: false },
      { field: 'LastName', newLine: false },
      { field: 'Address', newLine: true },
      { field: 'City', newLine: true },
      { field: 'State', newLine: false },
      { field: 'Zip', newLine: false },
    ]);
  });

  it('uses a full name only without first / last names', () => {
    expect(addressFields(['Name', 'Address']).map((p) => p.field)).toEqual(['Name', 'Address']);
    expect(addressFields(['First Name', 'Name']).map((p) => p.field)).toEqual(['First Name']);
    expect(addressFields(['Họ tên', 'Địa chỉ']).map((p) => p.field)).toEqual(['Họ tên', 'Địa chỉ']);
  });

  it('greets by first name, else the full name, else the first column', () => {
    expect(greetingField(['Name', 'FirstName'])).toBe('FirstName');
    expect(greetingField(['Email', 'Name'])).toBe('Name');
    expect(greetingField(['Email'])).toBe('Email');
    expect(greetingField([])).toBeNull();
  });
});

describe('find recipient', () => {
  const rows = [
    { index: 0, values: ['Alice', 'Hue'], included: true, position: 0 },
    { index: 1, values: ['Bob', 'Hanoi'], included: false },
    { index: 2, values: ['Carol', 'Hanoi'], included: true, position: 1 },
    { index: 3, values: ['Dan', 'Hue'], included: true, position: 2 },
  ];

  it('finds the next listed record after the one shown, wrapping', () => {
    expect(findRecipient(rows, 'hue', -1, null)).toBe(0);
    expect(findRecipient(rows, 'hue', -1, 0)).toBe(2);
    expect(findRecipient(rows, 'hue', -1, 2)).toBe(0);
  });

  it('skips excluded records and can look in one column', () => {
    expect(findRecipient(rows, 'hanoi', -1, null)).toBe(1);
    expect(findRecipient(rows, 'hanoi', 0, null)).toBeNull();
    expect(findRecipient(rows, 'dan', 0, null)).toBe(2);
    expect(findRecipient(rows, '  ', -1, null)).toBeNull();
  });
});

describe('match fields', () => {
  const cols = ['Ten', 'Ho', 'DiaChi', 'City'];
  it('guesses by name and keeps the chosen columns', () => {
    expect(matchFields(cols).city).toBe('City');
    expect(matchFields(cols).first).toBe('');
    const match = { first: 'Ten', last: 'Ho', address1: 'DiaChi', city: '' };
    expect(addressFields(cols, match).map((p) => p.field)).toEqual(['Ten', 'Ho', 'DiaChi']);
    expect(greetingField(cols, match)).toBe('Ten');
  });
  it('drops a chosen column the source no longer has', () => {
    expect(matchFields(cols, { city: 'Town' }).city).toBe('City');
  });
});
