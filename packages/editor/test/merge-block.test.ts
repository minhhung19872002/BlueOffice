import { describe, expect, it } from 'vitest';
import { addressFields, greetingField } from '../src/MergeBlockDialog';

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
