/**
 * BlueSlide translation (CORE-LANG-001).
 *
 * - While a text is edited, the selected text goes to the pane; Replace / Insert splice the
 *   translation into the shape's text (`setText`).
 * - Selected shapes (not editing): each shape's text is translated in place.
 * - Whole deck: every slide's shape texts and speaker notes are read and translated first, then
 *   written into a **copy** of the deck (the current state saved and opened as a new file).
 *
 * Shape text is translated paragraph by paragraph (`\n`) and line by line (`\v` line breaks
 * stay where they are); `setText` keeps the paragraph-level formatting of each paragraph.
 */
import {
  translateTexts,
  type SlideCommand,
  type SlideEditResult,
  type SlideShapeInfo,
  type TranslateTextsOptions,
  type TranslationProvider,
} from '@blueoffice/platform';

export type SlideRun = (cmd: SlideCommand) => Promise<SlideEditResult | null>;

/** Lines of a shape text with their separators (`\n` paragraph, `\v` line break). */
export function textLines(text: string): { lines: string[]; seps: string[] } {
  const lines: string[] = [];
  const seps: string[] = [];
  let cur = '';
  for (const ch of text) {
    if (ch === '\n' || ch === '\v') {
      lines.push(cur);
      seps.push(ch);
      cur = '';
    } else cur += ch;
  }
  lines.push(cur);
  return { lines, seps };
}

export function joinLines(lines: readonly string[], seps: readonly string[]): string {
  return lines.map((l, i) => l + (seps[i] ?? '')).join('');
}

/** Translates several shape texts (each kept line by line). */
export async function translateShapeTexts(
  provider: TranslationProvider,
  texts: readonly string[],
  from: string,
  to: string,
  options: TranslateTextsOptions = {},
): Promise<string[]> {
  const split = texts.map(textLines);
  const flat = split.flatMap((s) => s.lines);
  const out = await translateTexts(provider, flat, from, to, options);
  let k = 0;
  return split.map((s) => {
    const lines = s.lines.map(() => out[k++]!);
    return joinLines(lines, s.seps);
  });
}

const withText = (s: SlideShapeInfo) => s.editableText && s.kind !== 'table' && !!s.text?.trim();

/** The selected text while editing (UTF-16 range of the edited text). */
export function editedSelection(edit: SlideEditResult | null): string {
  const te = edit?.textEdit;
  if (!te) return '';
  const lo = Math.min(te.start, te.end);
  const hi = Math.max(te.start, te.end);
  return te.text.slice(lo, hi).replace(/\v/g, '\n');
}

/** Splices `text` into the edited text over the selection (`replace`) or after it. */
export async function spliceEdited(
  run: SlideRun,
  edit: SlideEditResult | null,
  text: string,
  replace: boolean,
): Promise<void> {
  const te = edit?.textEdit;
  if (!te) return;
  const lo = Math.min(te.start, te.end);
  const hi = Math.max(te.start, te.end);
  const piece = replace || /^\s/.test(text) ? text : ` ${text}`;
  const next = replace
    ? te.text.slice(0, lo) + piece + te.text.slice(hi)
    : te.text.slice(0, hi) + piece + te.text.slice(hi);
  const caret = (replace ? lo : hi) + piece.length;
  await run({ cmd: 'setText', id: te.id, text: next, sel: [caret, caret], cell: te.cell });
}

/** A new text for a shape that had the text `was` when it was read. */
export interface ShapeText {
  id: number;
  was: string;
  text: string;
}

/**
 * Writes texts into shapes of `slide`, wherever the user is by now (ids are only unique within
 * a slide), and goes back. A shape that is gone or has another text meanwhile stays as it is.
 * Returns how many were written.
 */
export async function writeShapeTexts(
  run: SlideRun,
  slide: number,
  items: readonly ShapeText[],
): Promise<number> {
  const here = await run({ cmd: 'state' });
  if (!here || !items.length) return 0;
  const away = here.slide !== slide;
  if (away) await run({ cmd: 'goTo', slide });
  const shapes = (await run({ cmd: 'selectAll' }))?.selection ?? [];
  const now = new Map(shapes.map((s) => [s.id, s.text ?? '']));
  let n = 0;
  for (const { id, was, text } of items) {
    if (now.get(id) !== was) continue;
    await run({ cmd: 'setText', id, text });
    n++;
  }
  if (away) await run({ cmd: 'goTo', slide: here.slide });
  await run({ cmd: 'select', ids: here.selection.map((s) => s.id) });
  return n;
}

/**
 * Translates the selected shapes of `at.slide` in place; returns how many changed and tells
 * `at.onLeft` how many could not be written because they changed meanwhile.
 */
export async function translateSelectedShapes(
  run: SlideRun,
  shapes: readonly SlideShapeInfo[],
  provider: TranslationProvider,
  from: string,
  to: string,
  options: TranslateTextsOptions,
  at: { slide: number; onLeft?: (count: number) => void },
): Promise<number> {
  const chosen = shapes.filter(withText);
  if (!chosen.length) return 0;
  const out = await translateShapeTexts(
    provider,
    chosen.map((s) => s.text ?? ''),
    from,
    to,
    options,
  );
  if (options.signal?.aborted) return 0;
  const items = chosen
    .map((s, i) => ({ id: s.id, was: s.text ?? '', text: out[i]! }))
    .filter((x) => x.text !== x.was);
  const n = await writeShapeTexts(run, at.slide, items);
  if (n < items.length) at.onLeft?.(items.length - n);
  return n;
}

/** Texts of a deck: per slide, shapes with text and the notes. */
export interface DeckTexts {
  slides: { shapes: { id: number; text: string }[]; notes: string }[];
}

/** Reads every slide's texts, then goes back to slide `current` with `selected` shapes. */
export async function readDeckTexts(
  run: SlideRun,
  count: number,
  current: number,
  selected: number[],
): Promise<DeckTexts> {
  const slides: DeckTexts['slides'] = [];
  try {
    for (let i = 0; i < count; i++) {
      await run({ cmd: 'goTo', slide: i });
      const all = await run({ cmd: 'selectAll' });
      slides.push({
        shapes: (all?.selection ?? [])
          .filter(withText)
          .map((s) => ({ id: s.id, text: s.text ?? '' })),
        notes: all?.notes ?? '',
      });
    }
  } finally {
    await run({ cmd: 'goTo', slide: current });
    await run({ cmd: 'select', ids: selected });
  }
  return { slides };
}

/** Translates the deck's texts (shapes and notes); only changed texts stay in the result. */
export async function translateDeckTexts(
  deck: DeckTexts,
  provider: TranslationProvider,
  from: string,
  to: string,
  options: TranslateTextsOptions = {},
): Promise<{ deck: DeckTexts; count: number }> {
  const texts = deck.slides.flatMap((s) => [...s.shapes.map((x) => x.text), s.notes]);
  const out = await translateShapeTexts(provider, texts, from, to, options);
  let k = 0;
  let count = 0;
  const slides = deck.slides.map((s) => {
    const shapes = s.shapes.flatMap((x) => {
      const t = out[k++]!;
      if (t === x.text) return [];
      count++;
      return [{ id: x.id, text: t }];
    });
    const notesOut = out[k++]!;
    const notes = notesOut !== s.notes ? notesOut : '';
    if (notes) count++;
    return { shapes, notes };
  });
  return { deck: { slides }, count };
}

/** Writes translated texts into the open deck (the copy). */
export async function applyDeckTexts(run: SlideRun, deck: DeckTexts): Promise<void> {
  for (const [i, s] of deck.slides.entries()) {
    if (!s.shapes.length && !s.notes) continue;
    await run({ cmd: 'goTo', slide: i });
    for (const x of s.shapes) await run({ cmd: 'setText', id: x.id, text: x.text });
    if (s.notes) await run({ cmd: 'setNotes', slide: i, text: s.notes });
  }
  await run({ cmd: 'goTo', slide: 0 });
  await run({ cmd: 'select', ids: [] });
}
