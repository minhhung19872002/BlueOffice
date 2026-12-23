import { useTranslation } from '@blueoffice/i18n';
import { useState } from 'react';
import styles from './Editor.module.css';
import type { BackstageCommandAccess } from './FileBackstage';

/**
 * Help › Show Training: short lessons, each step with a "Try it" button that runs the
 * command it describes (texts: i18n `training.lessons.<lesson>.<step>`).
 */
export const LESSONS: Record<string, readonly string[]> = {
  write: [
    'view.stylesPane',
    'format.fontDialog',
    'format.paragraphDialog',
    'review.spellingDialog',
  ],
  layout: ['insert.table', 'insert.image', 'insert.header', 'insert.pageNumber'],
  long: ['view.navigationPane', 'references.insertToc', 'edit.goTo', 'edit.replace'],
  together: ['review.newComment', 'review.trackChanges', 'review.comments', 'file.exportPdf'],
  merge: ['mailings.wizard'],
};

export function TrainingPane({
  commands,
  lessons = LESSONS,
}: {
  commands: BackstageCommandAccess;
  /** The app's lessons: commands by lesson. */
  lessons?: Record<string, readonly string[]>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState<string | null>(() => Object.keys(lessons)[0] ?? null);
  return (
    <div className={styles.mergeWizard} data-testid="training-pane">
      <p className={styles.hint}>{t('training.intro')}</p>
      {Object.entries(lessons).map(([lesson, steps]) => (
        <section key={lesson} data-lesson={lesson}>
          <h3>
            <button
              type="button"
              className={styles.trainingLesson}
              aria-expanded={open === lesson}
              onClick={() => setOpen(open === lesson ? null : lesson)}
            >
              {t(`training.lessons.${lesson}.title`)}
            </button>
          </h3>
          {open === lesson && (
            <ol className={styles.trainingSteps}>
              {steps
                .filter((id) => commands.has(id))
                .map((id) => (
                  <li key={id}>
                    <span>{t(`training.lessons.${lesson}.${id.replaceAll('.', '_')}`)}</span>
                    <button
                      type="button"
                      className={styles.dialogButton}
                      data-training-command={id}
                      disabled={!commands.enabled(id)}
                      onClick={() => commands.run(id)}
                    >
                      {t('training.tryIt')}
                    </button>
                  </li>
                ))}
            </ol>
          )}
        </section>
      ))}
    </div>
  );
}
