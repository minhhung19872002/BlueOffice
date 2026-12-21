import { describe, expect, it } from 'vitest';
import { sortBookmarks, validBookmarkName } from '../src/BookmarkDialog';

describe('bookmark dialog helpers', () => {
  it('accepts names that start with a letter, up to 40 characters', () => {
    expect(validBookmarkName('Chapter_1')).toBe(true);
    expect(validBookmarkName('Mục_lục')).toBe(true);
    expect(validBookmarkName('1st')).toBe(false);
    expect(validBookmarkName('two words')).toBe(false);
    expect(validBookmarkName('a'.repeat(40))).toBe(true);
    expect(validBookmarkName('a'.repeat(41))).toBe(false);
  });

  it('sorts by name or by location', () => {
    const mk = (name: string, p: number) => ({
      name,
      start: { p, o: 0 },
      end: { p, o: 1 },
      hidden: false,
    });
    const list = [mk('Beta', 0), mk('Alpha', 3)];
    expect(sortBookmarks(list, 'name').map((b) => b.name)).toEqual(['Alpha', 'Beta']);
    expect(sortBookmarks(list, 'location').map((b) => b.name)).toEqual(['Beta', 'Alpha']);
  });
});
