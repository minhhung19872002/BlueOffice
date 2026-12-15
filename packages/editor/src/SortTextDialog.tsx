import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

type SortType = 'text' | 'number' | 'date';

/** Home › Paragraph › Sort: sort the selected paragraphs by text, number or date, either way. */
export function SortTextDialog({
  onSort,
  onClose,
}: {
  onSort: (cmd: EditCommand) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [by, setBy] = useState<SortType>('text');
  const [descending, setDescending] = useState(false);
  const [dayFirst, setDayFirst] = useState(true);
  const apply = () => {
    onSort({ cmd: 'sortParagraphsBy', by, descending, ...(by === 'date' ? { dayFirst } : {}) });
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sortText.title')}
      testId="sort-text-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="sort-text-ok"
            onClick={apply}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('sortText.sortBy')}</span>
          <input readOnly value={t('sortText.paragraphs')} data-testid="sort-text-by" />
        </label>
        <label className={styles.field}>
          <span>{t('sortText.type')}</span>
          <select
            data-testid="sort-text-type"
            value={by}
            onChange={(e) => setBy(e.target.value as SortType)}
          >
            {(['text', 'number', 'date'] as const).map((k) => (
              <option key={k} value={k}>
                {t(`sortText.${k}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className={styles.formGrid} role="radiogroup" aria-label={t('sortText.order')}>
        <label className={styles.field}>
          <input
            type="radio"
            name="sort-order"
            data-testid="sort-text-ascending"
            checked={!descending}
            onChange={() => setDescending(false)}
          />
          {t('sortText.ascending')}
        </label>
        <label className={styles.field}>
          <input
            type="radio"
            name="sort-order"
            data-testid="sort-text-descending"
            checked={descending}
            onChange={() => setDescending(true)}
          />
          {t('sortText.descending')}
        </label>
      </div>
      {by === 'date' && (
        <label className={styles.field}>
          <input
            type="checkbox"
            data-testid="sort-text-day-first"
            checked={dayFirst}
            onChange={(e) => setDayFirst(e.target.checked)}
          />
          {t('sortText.dayFirst')}
        </label>
      )}
    </Dialog>
  );
}
