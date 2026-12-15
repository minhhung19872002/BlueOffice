import type { RevealItem } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { paragraphCurrent } from '../src/ParagraphDialog';

const item = (key: string, value: string, group: RevealItem['group'] = 'paragraph') =>
  ({ group, key, value, source: 'direct' }) as RevealItem;

describe('paragraph dialog current values', () => {
  it('reads the break flags and the outline level', () => {
    const c = paragraphCurrent(
      [
        item('keepNext', 'true'),
        item('widowControl', 'false'),
        item('outlineLevel', '2'),
        item('keepNext', 'x', 'font'),
      ],
      { suppressLineNumbers: true, suppressAutoHyphens: false },
    );
    expect(c.outline).toBe('2');
    expect(c.flags).toEqual({
      keepNext: true,
      widowControl: false,
      suppressLineNumbers: true,
      suppressAutoHyphens: false,
    });
  });

  it('is body text without an outline level', () => {
    expect(paragraphCurrent([], null)).toEqual({ outline: '10', flags: {} });
  });
});
