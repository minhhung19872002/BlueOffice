import type { NoteInfo, Pos } from '@blueoffice/platform';

export type NoteStep = 'nextFootnote' | 'previousFootnote' | 'nextEndnote' | 'previousEndnote';
/** The entries of References › Next Footnote ▾. */
export const NOTE_STEPS: NoteStep[] = [
  'nextFootnote',
  'previousFootnote',
  'nextEndnote',
  'previousEndnote',
];

/**
 * The reference mark of the next (or previous) footnote / endnote after (before) the caret,
 * in document order; null when there is none that way.
 */
export function noteTarget(notes: NoteInfo[], step: NoteStep, caret: Pos): Pos | null {
  const endnote = step.endsWith('Endnote');
  const forward = step.startsWith('next');
  const refs = notes
    .filter((n) => n.endnote === endnote && n.para !== null)
    .map((n) => ({ p: n.para as number, o: n.offset ?? 0 }))
    .sort((a, b) => a.p - b.p || a.o - b.o);
  const after = (a: Pos) => a.p > caret.p || (a.p === caret.p && a.o > caret.o);
  const before = (a: Pos) => a.p < caret.p || (a.p === caret.p && a.o < caret.o);
  return forward ? (refs.find(after) ?? null) : (refs.filter(before).pop() ?? null);
}
