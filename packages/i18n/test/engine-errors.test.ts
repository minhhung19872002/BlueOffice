import { describe, expect, it } from 'vitest';
import { createI18n, engineErrorText } from '../src';

describe('engine errors in the language of the interface', () => {
  const en = createI18n('en-US');
  const vi = createI18n('vi-VN');
  const both = (e: unknown) => [
    engineErrorText((k) => en.t(k), e),
    engineErrorText((k) => vi.t(k), e),
  ];

  it('turns codes and phrases into sentences', () => {
    expect(both('noTable')).toEqual(['Select a table first.', 'Hãy chọn một bảng trước.']);
    expect(both(new Error('unsupported: the caret is not in a table'))[0]).toBe(
      'Place the cursor in a table first.',
    );
    expect(both('invalid command: badRange')[1]).toBe('Vùng không hợp lệ.');
    expect(both('cannot read document: zip: bad header')[1]).toBe(
      'Tệp bị hỏng hoặc không đúng loại.',
    );
  });

  it('says that a selection is too large to copy', () => {
    expect(both('spreadsheet error: selection too large to copy')).toEqual([
      'The range has too many cells.',
      'Vùng có quá nhiều ô.',
    ]);
  });

  it('never shows an unknown code', () => {
    expect(both('badGradient')).toEqual([
      'A value is not valid here.',
      'Có giá trị không hợp lệ ở đây.',
    ]);
    expect(both('noSegment')[0]).toBe('This action is not available here.');
  });

  it('leaves the messages of the system to the caller', () => {
    expect(both('Failed to fetch')).toEqual([null, null]);
    expect(both('')).toEqual([null, null]);
  });
});
