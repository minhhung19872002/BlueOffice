import type { EditCommand, RevisionItem } from '@blueoffice/platform';

/**
 * Goes to a tracked change: one of a header, footer or note opens that story first
 * (`page`: the page its balloon is on).
 */
export async function goToRevision(
  r: RevisionItem,
  page: number,
  run: (c: EditCommand) => Promise<unknown> | undefined,
): Promise<void> {
  const s = r.story;
  if (s?.kind === 'footnote' || s?.kind === 'endnote') {
    await run({ cmd: 'editNote', endnote: s.kind === 'endnote', id: s.id });
  } else if (s) {
    await run({ cmd: 'editHeaderFooter', page, header: s.kind === 'header' });
  }
  await run({ cmd: 'setSelection', selection: { anchor: r.start, focus: r.end } });
}
