/** What the keys of the text editor on a slide do to its text and caret. */
import type { SlideTextLine } from '@blueoffice/platform';

/** The one character an input event typed (`\n`: Enter); undefined for a paste, an IME, …. */
export function typedChar(e: Event): string | undefined {
  const { inputType, data } = e as InputEvent;
  if (inputType === 'insertLineBreak' || inputType === 'insertParagraph') return '\n';
  if (inputType !== 'insertText' || !data) return undefined;
  return Array.from(data).length === 1 ? data : undefined;
}

/**
 * Does Tab type a tab character here? At the start of a paragraph, or with several paragraphs
 * selected, it changes the list level; in a table it goes to the next cell, Ctrl+Tab types.
 */
export function insertsTab(
  ta: Pick<HTMLTextAreaElement, 'value' | 'selectionStart' | 'selectionEnd'>,
  ctrl: boolean,
  shift: boolean,
  cell: boolean,
): boolean {
  if (shift || ctrl !== cell) return false;
  if (cell) return true;
  const { value, selectionStart: a, selectionEnd: z } = ta;
  return a > 0 && value[a - 1] !== '\n' && !value.slice(a, z).includes('\n');
}

/**
 * The caret one drawn line up or down from offset `at`, nearest to `x` (null: where the caret
 * is). Past the first and the last line it goes to the start and the end of the text.
 */
export function moveByLine(
  lines: readonly SlideTextLine[],
  at: number,
  by: 1 | -1,
  x: number | null,
): { at: number; x: number } | null {
  // The caret at a soft wrap stands on the next line, as it is drawn.
  let i = -1;
  for (const [k, l] of lines.entries()) if (at >= l.start && at <= l.end) i = k;
  const line = lines[i];
  if (!line) return null;
  const goal = x ?? line.xs[at - line.start] ?? 0;
  const to = lines[i + by];
  if (!to) return { at: by < 0 ? 0 : line.end, x: goal };
  // The end of a line that only wraps is the start of the next one.
  const wraps = lines[i + by + 1]?.start === to.end && to.end > to.start;
  const xs = wraps ? to.xs.slice(0, -1) : to.xs;
  let best = 0;
  for (const [k, v] of xs.entries()) {
    if (Math.abs(v - goal) < Math.abs((xs[best] ?? 0) - goal)) best = k;
  }
  return { at: to.start + best, x: goal };
}
