import type { CommentInfo, DocObject, OutlineItem } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { goToTarget } from '../src/goTo';

const para = (
  p: number,
  page: number,
  section: number,
  level: number | null = null,
): OutlineItem => ({
  para: p,
  level,
  text: '',
  section,
  page,
});
// Pages 0-2: page 1 has paragraphs 2-3, page 2 starts with paragraph 4; section 1 from paragraph 3.
const outline = [para(0, 0, 0, 0), para(1, 0, 0), para(2, 1, 0), para(3, 1, 1, 1), para(4, 2, 1)];
const comment = (id: number, p: number, parent: number | null = null) =>
  ({ id, parent, start: { p, o: 1 } }) as unknown as CommentInfo;

describe('go to', () => {
  const src = (p: number) => ({
    outline,
    comments: [comment(1, 4), comment(2, 1), comment(3, 1, 2)],
    para: p,
  });

  it('goes to a page or section by number', () => {
    expect(goToTarget('page', '2', 0, src(0))).toEqual({ p: 2, o: 0 });
    expect(goToTarget('page', '3', 0, src(0))).toEqual({ p: 4, o: 0 });
    expect(goToTarget('page', '4', 0, src(0))).toBeNull();
    expect(goToTarget('section', '2', 0, src(0))).toEqual({ p: 3, o: 0 });
  });

  it('moves relative to the caret', () => {
    expect(goToTarget('page', '+1', 0, src(2))).toEqual({ p: 4, o: 0 });
    expect(goToTarget('page', '-1', 0, src(4))).toEqual({ p: 2, o: 0 });
  });

  it('steps through headings and comments', () => {
    expect(goToTarget('heading', '', 1, src(0))).toEqual({ p: 3, o: 0 });
    expect(goToTarget('heading', '', -1, src(3))).toEqual({ p: 0, o: 0 });
    expect(goToTarget('heading', '', 1, src(3))).toBeNull();
    // Replies are not targets; comments in document order.
    expect(goToTarget('comment', '1', 0, src(0))).toEqual({ p: 1, o: 1 });
    expect(goToTarget('comment', '', 1, src(1))).toEqual({ p: 4, o: 1 });
    expect(goToTarget('page', 'x', 0, src(0))).toBeNull();
  });

  it('goes to a bookmark by name, to notes, pictures and objects by number', () => {
    const at = (p: number, o = 0) => ({ p, o });
    const more = {
      ...src(1),
      bookmarks: [
        { name: 'Total', start: at(4, 2), end: at(4, 3), hidden: false },
        { name: '_Toc1', start: at(0), end: at(0), hidden: true },
        { name: 'Intro', start: at(1), end: at(1), hidden: false },
      ],
      notes: [
        { id: 1, endnote: false, text: '', para: 3, offset: 5 },
        { id: 2, endnote: true, text: '', para: 2, offset: 1 },
      ],
      objects: (['picture', 'embedded'] as const).map(
        (kind, i) =>
          ({ kind, selection: { anchor: at(2 + i), focus: at(2 + i, 1) } }) as unknown as DocObject,
      ),
    };
    expect(goToTarget('bookmark', 'total', 0, more)).toEqual(at(4, 2));
    expect(goToTarget('bookmark', '1', 0, more)).toEqual(at(1));
    expect(goToTarget('footnote', '', 1, more)).toEqual(at(3, 5));
    expect(goToTarget('endnote', '1', 0, more)).toEqual(at(2, 1));
    expect(goToTarget('graphic', '1', 0, more)).toEqual(at(2));
    expect(goToTarget('object', '1', 0, more)).toEqual(at(3));
    expect(goToTarget('object', '2', 0, more)).toBeNull();
  });
});
