/** Review ▸ Workbook Statistics: what the current sheet and the workbook hold. */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetStats } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import styles from './SheetEditor.module.css';

/** The lines of both lists in the order they are shown, with their text keys. */
const LINES = [
  ['sheets', 'sheetRev.sheets'],
  ['cells', 'sheetRev.cellsData'],
  ['tables', 'sheetRev.tables'],
  ['pivots', 'sheetRev.pivots'],
  ['formulas', 'sheetRev.formulas'],
  ['charts', 'sheetRev.charts'],
  ['objects', 'sheetRev.objects'],
  ['comments', 'sheetRev.comments'],
  ['notes', 'sheetRev.notes'],
] as const;

export function WorkbookStatsDialog({
  stats,
  onClose,
}: {
  stats: SheetStats;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const list = (id: string, title: string, of: SheetStats['workbook'], end?: string | null) => (
    <>
      <div>{title}</div>
      <dl className={styles.stats} data-testid={`stats-${id}`}>
        {end && (
          <div>
            <dt>{t('sheetRev.endOfSheet')}</dt>
            <dd>{end}</dd>
          </div>
        )}
        {LINES.filter(([k]) => of[k] !== undefined).map(([k, label]) => (
          <div key={k}>
            <dt>{t(label)}</dt>
            <dd>{of[k]}</dd>
          </div>
        ))}
      </dl>
    </>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetRev.statsTitle')}
      testId="workbook-stats"
      footer={
        <button type="button" className={styles.btn} onClick={onClose}>
          {t('common.ok')}
        </button>
      }
    >
      {list('sheet', t('sheetRev.currentSheet'), stats.sheet, stats.end)}
      {list('workbook', t('sheetRev.workbookList'), stats.workbook)}
    </Dialog>
  );
}
