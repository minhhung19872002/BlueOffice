import { describe, expect, it } from 'vitest';
import { regionOf } from '../src/web/region';

describe('regionOf', () => {
  it('leaves Vietnamese and American English to the engine', () => {
    expect(regionOf('vi')).toEqual({ language: 'vi' });
    expect(regionOf('vi-VN')).toEqual({ language: 'vi-VN' });
    expect(regionOf('en-US')).toEqual({ language: 'en-US' });
  });

  it('reads separators and patterns of other regions', () => {
    expect(regionOf('de-DE')).toEqual({
      language: 'de-DE',
      decimal: ',',
      thousands: '.',
      list: ';',
      shortDate: 'd.M.yyyy',
      longTime: 'HH:mm:ss',
    });
    const uk = regionOf('en-GB');
    expect([uk.decimal, uk.thousands, uk.shortDate]).toEqual(['.', ',', 'dd/MM/yyyy']);
    expect(regionOf('en-AU').longTime).toBe('h:mm:ss tt');
  });

  it('takes American English for a tag that is none', () => {
    expect(regionOf('no such tag')).toEqual({ language: 'en-US' });
  });
});
