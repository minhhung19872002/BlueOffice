import type { NoteInfo } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { noteTarget } from '../src/NextNoteMenu';

const note = (id: number, para: number, offset: number, endnote = false): NoteInfo => ({
  id,
  endnote,
  text: '',
  para,
  offset,
});
const notes = [
  note(1, 3, 5),
  note(2, 1, 4),
  note(3, 1, 9),
  note(4, 2, 0, true),
  { ...note(5, 0, 0), para: null },
];

describe('next footnote', () => {
  it('steps to the next / previous footnote reference in document order', () => {
    expect(noteTarget(notes, 'nextFootnote', { p: 0, o: 0 })).toEqual({ p: 1, o: 4 });
    expect(noteTarget(notes, 'nextFootnote', { p: 1, o: 4 })).toEqual({ p: 1, o: 9 });
    expect(noteTarget(notes, 'nextFootnote', { p: 3, o: 5 })).toBeNull();
    expect(noteTarget(notes, 'previousFootnote', { p: 3, o: 5 })).toEqual({ p: 1, o: 9 });
    expect(noteTarget(notes, 'previousFootnote', { p: 1, o: 4 })).toBeNull();
  });

  it('keeps endnotes apart', () => {
    expect(noteTarget(notes, 'nextEndnote', { p: 0, o: 0 })).toEqual({ p: 2, o: 0 });
    expect(noteTarget(notes, 'previousEndnote', { p: 2, o: 0 })).toBeNull();
  });
});
