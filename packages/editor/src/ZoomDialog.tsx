import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

/** What the Zoom dialog sets: a percentage, the page width or whole pages across. */
export type ZoomChoice =
  | { kind: 'percent'; zoom: number }
  | { kind: 'pageWidth' }
  | { kind: 'pages'; across: number };

const PRESETS = [200, 100, 75] as const;

/** View › Zoom (and the status bar percentage): presets, page width, whole pages, a percentage. */
export function ZoomDialog({
  zoom,
  onApply,
  onClose,
}: {
  zoom: number;
  onApply: (choice: ZoomChoice) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [percent, setPercent] = useState(String(Math.round(zoom * 100)));
  const [choice, setChoice] = useState<string>(
    PRESETS.some((p) => p === Math.round(zoom * 100)) ? String(Math.round(zoom * 100)) : 'custom',
  );
  const pick = (c: string) => {
    setChoice(c);
    if (/^\d+$/.test(c)) setPercent(c);
  };
  const apply = () => {
    if (choice === 'pageWidth') onApply({ kind: 'pageWidth' });
    else if (choice === 'onePage') onApply({ kind: 'pages', across: 1 });
    else if (choice === 'twoPages') onApply({ kind: 'pages', across: 2 });
    else {
      const n = Number(percent.replace(',', '.'));
      if (Number.isFinite(n) && n > 0) onApply({ kind: 'percent', zoom: n / 100 });
    }
    onClose();
  };
  const options = [...PRESETS.map(String), 'pageWidth', 'onePage', 'twoPages'];
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('zoomDialog.title')}
      testId="zoom-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="zoom-ok"
            onClick={apply}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid} role="radiogroup" aria-label={t('zoomDialog.zoomTo')}>
        {options.map((o) => (
          <label key={o} className={styles.field}>
            <input
              type="radio"
              name="zoom-choice"
              data-testid={`zoom-${o}`}
              checked={choice === o}
              onChange={() => pick(o)}
            />
            {/^\d+$/.test(o) ? `${o}%` : t(`zoomDialog.${o}`)}
          </label>
        ))}
      </div>
      <label className={styles.field}>
        <span>{t('zoomDialog.percent')}</span>
        <input
          type="number"
          min={25}
          max={500}
          step={5}
          data-testid="zoom-percent"
          value={percent}
          onChange={(e) => {
            setPercent(e.target.value);
            setChoice('custom');
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') apply();
          }}
        />
        <span className={styles.unit}>%</span>
      </label>
    </Dialog>
  );
}
