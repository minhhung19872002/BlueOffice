import { useTranslation } from '@blueoffice/i18n';
import type { NoteInfo, Pos } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, ListEnd } from 'lucide-react';
import styles from './Editor.module.css';

export type NoteStep = 'nextFootnote' | 'previousFootnote' | 'nextEndnote' | 'previousEndnote';
const STEPS: NoteStep[] = ['nextFootnote', 'previousFootnote', 'nextEndnote', 'previousEndnote'];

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

/** References › Footnotes › Next Footnote: next / previous footnote or endnote reference. */
export function NextNoteMenu({
  disabled,
  onStep,
}: {
  disabled: boolean;
  onStep: (step: NoteStep) => void;
}) {
  const { t } = useTranslation();
  const label = t('nextNote.nextFootnote');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="next-footnote"
      trigger={
        <>
          <ListEnd size={16} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          {STEPS.map((step) => (
            <button
              key={step}
              type="button"
              role="menuitem"
              data-note-step={step}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onStep(step);
              }}
            >
              {t(`nextNote.${step}`)}
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}
