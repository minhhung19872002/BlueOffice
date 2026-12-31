/** Font… of a chart's menu: typeface, size and colour of all its text, in one undo step. */
import { useTranslation } from '@blueoffice/i18n';
import type { ChartElementsInfo, ChartElementsPatch } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './officeFeel.module.css';

type ChartText = NonNullable<ChartElementsInfo['text']>;

/** The change from what the dialog opened with; null: nothing was changed. */
export function chartFontPatch(
  was: ChartText | undefined,
  now: { font: string; size: number | null; color: string | null },
): ChartElementsPatch | null {
  const text = {
    ...(now.font !== (was?.font ?? '') && { font: now.font || null }),
    ...(now.size !== null && now.size !== (was?.size ?? null) && { size: now.size }),
    ...(now.color !== null && { color: now.color }),
  };
  return Object.keys(text).length ? { text } : null;
}

export function ChartFontDialog({
  text,
  fonts,
  onApply,
  onClose,
}: {
  text: ChartText | undefined;
  fonts: readonly string[];
  onApply: (patch: ChartElementsPatch) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [font, setFont] = useState(text?.font ?? '');
  const [size, setSize] = useState(text?.size ?? null);
  const [color, setColor] = useState<string | null>(null);
  const known = text?.color?.startsWith('#') ? text.color.toLowerCase() : '#000000';
  const good = size === null || (size >= 1 && size <= 4000);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideFeel.font.title')}
      testId="chart-font-dialog"
      width={420}
      footer={
        <>
          <button
            type="button"
            data-testid="chart-font-ok"
            disabled={!good}
            onClick={() => {
              const patch = chartFontPatch(text, { font, size, color });
              onClose();
              if (patch) onApply(patch);
            }}
          >
            {t('slideFeel.ok')}
          </button>
          <button type="button" onClick={onClose}>
            {t('slideFeel.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <label>
          {t('slideFeel.font.face')}
          <select
            data-testid="chart-font-face"
            value={font}
            onChange={(e) => setFont(e.target.value)}
          >
            <option value="">{t('slideFeel.font.theme')}</option>
            {[...new Set([font, ...fonts])].filter(Boolean).map((f) => (
              <option key={f} value={f}>
                {f}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t('slideFeel.font.size')}
          <input
            type="number"
            min={1}
            max={4000}
            step={0.5}
            data-testid="chart-font-size"
            value={size ?? ''}
            onChange={(e) => setSize(Number(e.target.value) || null)}
          />
        </label>
        <label>
          {t('slideFeel.font.color')}
          <input
            type="color"
            data-testid="chart-font-color"
            value={color ?? known}
            onChange={(e) => setColor(e.target.value)}
          />
        </label>
      </div>
    </Dialog>
  );
}
