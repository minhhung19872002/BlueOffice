import { useTranslation } from '@blueoffice/i18n';
import {
  Dialog,
  DialogButtons,
  DialogField,
  DialogGroup,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useState } from 'react';
import own from './ZoomDialog.module.css';

/** What the Zoom dialog sets: a percentage, the width of the page or its text, or whole pages. */
export type ZoomChoice =
  | { kind: 'percent'; zoom: number }
  | { kind: 'pageWidth' }
  | { kind: 'textWidth' }
  | { kind: 'pages'; across: number; down: number };

const PRESETS = [200, 100, 75] as const;
const FITS = ['pageWidth', 'textWidth', 'onePage'] as const;
const PERCENT: SpinUnit = { suffix: '%', per: 1, step: 1 };
/** Most pages of Many pages: rows and pages in one. */
const [ROWS, COLUMNS] = [2, 4];

/** View › Zoom (and the status bar percentage). */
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
  const now = Math.round(zoom * 100);
  const [percent, setPercent] = useState(now);
  const [choice, setChoice] = useState<string>(
    PRESETS.some((p) => p === now) ? String(now) : 'custom',
  );
  const [many, setMany] = useState({ across: 2, down: 1 });
  const apply = () => {
    onClose();
    if (choice === 'pageWidth' || choice === 'textWidth') onApply({ kind: choice });
    else if (choice === 'onePage') onApply({ kind: 'pages', across: 1, down: 1 });
    else if (choice === 'manyPages') onApply({ kind: 'pages', ...many });
    else onApply({ kind: 'percent', zoom: percent / 100 });
  };
  const radio = (id: string, label: string) => (
    <DialogField key={id} text={label} reverse>
      <input
        type="radio"
        name="zoom-choice"
        data-testid={`zoom-${id}`}
        data-autofocus={choice === id || undefined}
        checked={choice === id}
        onChange={() => {
          setChoice(id);
          if (/^\d+$/.test(id)) setPercent(Number(id));
        }}
      />
    </DialogField>
  );
  return (
    <Dialog
      open
      dense
      width={400}
      onOpenChange={(o) => !o && onClose()}
      title={t('zoomDialog.title')}
      testId="zoom-dialog"
      footer={<DialogButtons testId="zoom-ok" onOk={apply} onCancel={onClose} />}
    >
      <DialogGroup title={t('zoomDialog.zoomTo')}>
        <div className={own.columns} role="radiogroup" aria-label={t('zoomDialog.zoomTo')}>
          <div className={own.rows}>{PRESETS.map((p) => radio(String(p), `${p}%`))}</div>
          <div className={own.rows}>{FITS.map((f) => radio(f, t(`zoomDialog.${f}`)))}</div>
          <div className={own.rows}>
            {radio('manyPages', t('zoomDialog.manyPages'))}
            <div className={own.pages} role="group" aria-label={t('zoomDialog.manyPages')}>
              {Array.from({ length: ROWS * COLUMNS }, (_, i) => {
                const [across, down] = [(i % COLUMNS) + 1, Math.floor(i / COLUMNS) + 1];
                const on = choice === 'manyPages' && across <= many.across && down <= many.down;
                const label = t('zoomDialog.pagesOf', { across, down });
                return (
                  <button
                    key={i}
                    type="button"
                    data-pages={`${across}x${down}`}
                    data-on={on || undefined}
                    aria-label={label}
                    title={label}
                    aria-pressed={
                      choice === 'manyPages' && across === many.across && down === many.down
                    }
                    onClick={() => {
                      setChoice('manyPages');
                      setMany({ across, down });
                    }}
                  />
                );
              })}
            </div>
          </div>
        </div>
        <DialogField text={t('zoomDialog.percent')}>
          <Spin
            value={percent}
            unit={PERCENT}
            min={10}
            max={500}
            testId="zoom-percent"
            onChange={(p) => {
              setPercent(p);
              setChoice('custom');
            }}
          />
        </DialogField>
      </DialogGroup>
      <DialogGroup title={t('zoomDialog.preview')}>
        <div className={own.paper} aria-hidden="true">
          {Array.from({ length: 5 }, (_, i) => (
            // The size of 12-point text at this percentage.
            <span key={i} style={{ fontSize: `${(16 * percent) / 100}px` }}>
              AaBbCcDdEeXxYyZz
            </span>
          ))}
        </div>
      </DialogGroup>
    </Dialog>
  );
}
