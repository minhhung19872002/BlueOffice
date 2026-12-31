/**
 * A comment thread opened from its balloon (DOC-REVIEW-002): read, reply, resolve or delete
 * beside the text, without the Comments pane.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, PeopleDirectory, ReviewState } from '@blueoffice/platform';
import { useEffect, useRef } from 'react';
import { CommentThread } from './ReviewPanel';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** The balloon clicked: the comment and where the balloon is on the screen. */
export interface BalloonAt {
  id: number;
  left: number;
  top: number;
  /** The text of the comment is being changed, instead of a reply. */
  edit?: boolean;
}

const WIDTH = 300;

export function BalloonThread({
  at,
  review,
  run,
  language,
  people,
  onClose,
}: {
  at: BalloonAt;
  review: ReviewState | null;
  run: Run;
  language: string;
  people?: PeopleDirectory | undefined;
  /** `focus`: the keyboard goes back to the document. */
  onClose: (focus: boolean) => void;
}) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const gone = !review?.comments.some((c) => c.id === at.id);
  useEffect(() => {
    if (gone) onClose(true);
  }, [gone, onClose]);
  useEffect(() => {
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) onClose(false);
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  }, [onClose]);
  if (gone) return null;
  return (
    <div
      ref={box}
      role="dialog"
      aria-label={t('comments.title')}
      className={styles.balloonThread}
      data-testid="balloon-thread"
      style={{
        left: Math.max(8, Math.min(at.left, window.innerWidth - WIDTH - 8)),
        top: Math.max(8, Math.min(at.top, window.innerHeight - 260)),
        width: WIDTH,
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Escape' && !e.defaultPrevented) onClose(true);
      }}
    >
      <button
        type="button"
        className={styles.balloonClose}
        aria-label={t('common.close')}
        data-testid="balloon-thread-close"
        onClick={() => onClose(true)}
      >
        ✕
      </button>
      <ul className={styles.reviewList}>
        <CommentThread
          id={at.id}
          review={review}
          run={run}
          language={language}
          people={people}
          replying={!at.edit}
          editing={!!at.edit}
        />
      </ul>
    </div>
  );
}
