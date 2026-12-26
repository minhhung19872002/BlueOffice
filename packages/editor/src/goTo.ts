import type {
  BookmarkInfo,
  CommentInfo,
  DocObject,
  NoteInfo,
  OutlineItem,
  Pos,
} from '@blueoffice/platform';
import type { DocSteps } from './controller';

export const GO_TO_KINDS = [
  'page',
  'section',
  'line',
  'bookmark',
  'comment',
  'footnote',
  'endnote',
  'field',
  'table',
  'graphic',
  'equation',
  'object',
  'heading',
] as const;
export type GoToKind = (typeof GO_TO_KINDS)[number];

/** What a Go To moves to: the paragraph's start or a comment's anchor. */
export interface GoToSources {
  outline: OutlineItem[];
  comments: CommentInfo[];
  bookmarks?: BookmarkInfo[];
  notes?: NoteInfo[];
  objects?: DocObject[];
  /** Lines, tables, fields or equations: the places of the kind gone to. */
  places?: Pos[];
  /** Paragraph of the caret. */
  para: number;
  /** The caret in that paragraph (several lines or fields of one paragraph). */
  offset?: number;
}

/** Go To of the dialog: moves the caret to the place found; false when there is none. */
export type GoTo = (kind: GoToKind, target: (src: GoToSources) => Pos | null) => Promise<boolean>;

/** Kinds the engine lists on request (`goToPlaces`). */
export const PLACE_KINDS = ['line', 'field', 'table', 'equation'] as const;
export const isPlaceKind = (k: GoToKind): k is (typeof PLACE_KINDS)[number] =>
  (PLACE_KINDS as readonly string[]).includes(k);

/**
 * Go To as one operation of the editor's queue: what is typed right after it (the window closed
 * with Esc) goes to the new place. `state`: the document as the commands before left it.
 */
export async function goToPlace(
  steps: DocSteps,
  target: (src: GoToSources) => Pos | null,
  state: () => {
    review: { comments: CommentInfo[] } | null;
    edit: { selection: { focus: Pos } } | null;
  },
  kind?: GoToKind,
): Promise<boolean> {
  const outline = (await steps.query({ cmd: 'outline' }))?.outline ?? [];
  const review = (await steps.query({ cmd: 'review' }))?.review;
  const bookmarks = (await steps.query({ cmd: 'bookmarkList' }))?.bookmarks;
  const notes = (await steps.query({ cmd: 'notes' }))?.notes;
  const objects = (await steps.query({ cmd: 'docObjects' }))?.objects;
  const places =
    kind && isPlaceKind(kind)
      ? (await steps.query({ cmd: 'goToPlaces', kind }))?.places
      : undefined;
  const now = state();
  const pos = target({
    outline,
    comments: review?.comments ?? now.review?.comments ?? [],
    bookmarks,
    notes,
    objects,
    places,
    para: now.edit?.selection.focus.p ?? 0,
    offset: now.edit?.selection.focus.o,
  });
  if (!pos) return false;
  await steps.run({ cmd: 'setSelection', selection: { anchor: pos, focus: pos } });
  return true;
}

const byPlace = (list: Pos[]) => list.sort((a, b) => a.p - b.p || a.o - b.o);

/** Top-level comments anchored in the body, in document order. */
function anchoredComments(comments: CommentInfo[]): { pos: Pos }[] {
  return comments
    .filter((c) => c.parent === null && c.start)
    .map((c) => ({ pos: c.start as Pos }))
    .sort((a, b) => a.pos.p - b.pos.p || a.pos.o - b.pos.o);
}

/**
 * The position a Go To reaches: `input` is a number (1-based), `+n` / `-n` (relative to the
 * caret), a bookmark's name, or empty with `step` (Next = 1, Previous = -1). Null when there is no such target.
 */
export function goToTarget(
  kind: GoToKind,
  input: string,
  step: 1 | -1 | 0,
  src: GoToSources,
): Pos | null {
  const at = (p: number): Pos => ({ p, o: 0 });
  const named =
    kind === 'bookmark' &&
    src.bookmarks?.find((b) => b.name.toLowerCase() === input.trim().toLowerCase());
  if (named) return named.start;
  // The ordered targets and the index of the one at (or before) the caret.
  let list: Pos[];
  if (kind === 'page' || kind === 'section') {
    const key = (i: OutlineItem) => (kind === 'page' ? i.page : i.section);
    const firsts = new Map<number, number>();
    for (const i of src.outline) if (!firsts.has(key(i))) firsts.set(key(i), i.para);
    const n = Math.max(-1, ...firsts.keys()) + 1;
    // Pages / sections with no paragraph start (a table across a page) go to the one before.
    list = [];
    let last = 0;
    for (let k = 0; k < n; k += 1) {
      last = firsts.get(k) ?? last;
      list.push(at(last));
    }
  } else if (isPlaceKind(kind)) {
    list = src.places ?? [];
  } else if (kind === 'heading') {
    list = src.outline.filter((i) => i.level !== null).map((i) => at(i.para));
  } else if (kind === 'bookmark') {
    list = byPlace((src.bookmarks ?? []).filter((b) => !b.hidden).map((b) => b.start));
  } else if (kind === 'footnote' || kind === 'endnote') {
    list = byPlace(
      (src.notes ?? [])
        .filter((n) => n.endnote === (kind === 'endnote'))
        .flatMap((n) => (n.para === null ? [] : [{ p: n.para, o: n.offset ?? 0 }])),
    );
  } else if (kind === 'graphic' || kind === 'object') {
    list = byPlace(
      (src.objects ?? [])
        .filter((x) => (x.kind === 'embedded') === (kind === 'object'))
        .map((x) => ({ ...x.selection.anchor })),
    );
  } else {
    list = anchoredComments(src.comments).map((c) => c.pos);
  }
  if (list.length === 0) return null;
  const offset = isPlaceKind(kind) ? (src.offset ?? 0) : Infinity;
  let current = -1;
  list.forEach((pos, i) => {
    if (pos.p < src.para || (pos.p === src.para && pos.o <= offset)) current = i;
  });
  const text = input.trim();
  let index: number;
  if (/^[+-]\d+$/.test(text)) index = Math.max(0, current) + Number(text);
  else if (/^\d+$/.test(text)) index = Number(text) - 1;
  else if (text === '' && step !== 0) {
    // Next from before the first target is the first one.
    index =
      step > 0
        ? current + 1
        : current -
          (list[current]?.p === src.para && (offset === Infinity || list[current]?.o === offset)
            ? 1
            : 0);
    if (step < 0 && current < 0) index = -1;
  } else return null;
  return list[index] ?? null;
}
