import { useTranslation } from '@blueoffice/i18n';
import type { CommentInfo, OutlineItem, Pos } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

export type GoToKind = 'page' | 'section' | 'heading' | 'comment';
export const GO_TO_KINDS: GoToKind[] = ['page', 'section', 'heading', 'comment'];

/** What a Go To moves to: the paragraph's start or a comment's anchor. */
export interface GoToSources {
  outline: OutlineItem[];
  comments: CommentInfo[];
  /** Paragraph of the caret. */
  para: number;
}

/** Top-level comments anchored in the body, in document order. */
function anchoredComments(comments: CommentInfo[]): { pos: Pos }[] {
  return comments
    .filter((c) => c.parent === null && c.start)
    .map((c) => ({ pos: c.start as Pos }))
    .sort((a, b) => a.pos.p - b.pos.p || a.pos.o - b.pos.o);
}

/**
 * The position a Go To reaches: `input` is a number (1-based), `+n` / `-n` (relative to the
 * caret), or empty with `step` (Next = 1, Previous = -1). Null when there is no such target.
 */
export function goToTarget(
  kind: GoToKind,
  input: string,
  step: 1 | -1 | 0,
  src: GoToSources,
): Pos | null {
  const at = (p: number): Pos => ({ p, o: 0 });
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
  } else if (kind === 'heading') {
    list = src.outline.filter((i) => i.level !== null).map((i) => at(i.para));
  } else {
    list = anchoredComments(src.comments).map((c) => c.pos);
  }
  if (list.length === 0) return null;
  let current = -1;
  list.forEach((pos, i) => {
    if (pos.p <= src.para) current = i;
  });
  const text = input.trim();
  let index: number;
  if (/^[+-]\d+$/.test(text)) index = Math.max(0, current) + Number(text);
  else if (/^\d+$/.test(text)) index = Number(text) - 1;
  else if (text === '' && step !== 0) {
    // Next from before the first target is the first one.
    index = step > 0 ? current + 1 : current - (list[current]?.p === src.para ? 1 : 0);
    if (step < 0 && current < 0) index = -1;
  } else return null;
  return list[index] ?? null;
}

/** Home › Find › Go To (Ctrl+G): a page, section, heading or comment by number or step. */
export function GoToDialog({
  sources,
  onGo,
  onClose,
}: {
  sources: () => Promise<GoToSources>;
  onGo: (pos: Pos) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<GoToKind>('page');
  const [input, setInput] = useState('');
  const [missing, setMissing] = useState(false);
  const go = async (step: 1 | -1 | 0) => {
    const pos = goToTarget(kind, input, step, await sources());
    setMissing(pos === null);
    if (pos) onGo(pos);
  };
  const empty = input.trim() === '';
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('goTo.title')}
      testId="go-to-dialog"
      footer={
        <>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="go-to-previous"
            onClick={() => void go(-1)}
          >
            {t('goTo.previous')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="go-to-next"
            onClick={() => void go(empty ? 1 : 0)}
          >
            {empty ? t('goTo.next') : t('goTo.goTo')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('goTo.close')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('goTo.what')}</span>
          <select
            data-testid="go-to-kind"
            size={GO_TO_KINDS.length}
            value={kind}
            onChange={(e) => {
              setKind(e.target.value as GoToKind);
              setMissing(false);
            }}
          >
            {GO_TO_KINDS.map((k) => (
              <option key={k} value={k}>
                {t(`goTo.kinds.${k}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('goTo.enter', { kind: t(`goTo.kinds.${kind}`).toLocaleLowerCase() })}</span>
          <input
            data-testid="go-to-input"
            value={input}
            onChange={(e) => {
              setInput(e.target.value);
              setMissing(false);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void go(empty ? 1 : 0);
              }
            }}
          />
        </label>
      </div>
      <p className={styles.hint}>{t('goTo.hint')}</p>
      {missing && (
        <p className={styles.hint} role="status" data-testid="go-to-missing">
          {t('goTo.none')}
        </p>
      )}
    </Dialog>
  );
}
