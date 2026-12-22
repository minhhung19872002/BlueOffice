/** View › Show › Formula Bar and View › Zoom. */
import { useTranslation } from '@blueoffice/i18n';
import { Dialog, type SettingStore } from '@blueoffice/ui';
import { useCallback, useEffect, useState } from 'react';
import styles from './SheetEditor.module.css';
import cstyles from './chartData.module.css';

const FORMULA_BAR_KEY = 'blueoffice.sheet.formulaBar';

async function readSetting(store: SettingStore): Promise<string | null> {
  if (store.getSetting) return store.getSetting(FORMULA_BAR_KEY);
  try {
    return globalThis.localStorage?.getItem(FORMULA_BAR_KEY) ?? null;
  } catch {
    return null;
  }
}

async function writeSetting(store: SettingStore, value: string | null): Promise<void> {
  if (store.setSetting) return store.setSetting(FORMULA_BAR_KEY, value);
  try {
    if (value === null) globalThis.localStorage?.removeItem(FORMULA_BAR_KEY);
    else globalThis.localStorage?.setItem(FORMULA_BAR_KEY, value);
  } catch {
    // Storage unavailable: the choice holds for this window.
  }
}

/** Whether the name box and the formula bar show: the user's choice, for every workbook. */
export function useFormulaBar(store: SettingStore): [boolean, () => void] {
  const [shown, setShown] = useState(true);
  useEffect(() => {
    let live = true;
    readSetting(store)
      .then((v) => {
        if (live && v === 'off') setShown(false);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [store]);
  const toggle = useCallback(() => {
    setShown(!shown);
    void writeSetting(store, shown ? 'off' : null).catch(() => undefined);
  }, [store, shown]);
  return [shown, toggle];
}

/** Magnifications of the Zoom dialog, in percent. */
export const ZOOM_CHOICES = [200, 100, 75, 50, 25] as const;
/** Limits of a typed magnification (§18.3.1.87 sheetView `zoomScale`). */
export const ZOOM_LIMITS = [10, 400] as const;

export function ZoomDialog({
  zoom,
  onZoom,
  onFit,
  onClose,
}: {
  /** Magnification now (1 = 100 %). */
  zoom: number;
  onZoom: (zoom: number) => void;
  /** Fits the selection in the window. */
  onFit: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const now = Math.round(zoom * 100);
  const [choice, setChoice] = useState<string>(
    (ZOOM_CHOICES as readonly number[]).includes(now) ? String(now) : 'custom',
  );
  const [custom, setCustom] = useState(String(now));
  const [error, setError] = useState(false);
  const ok = () => {
    if (choice === 'fit') {
      onClose();
      onFit();
      return;
    }
    const percent = Number(choice === 'custom' ? custom.replace('%', '').trim() : choice);
    if (!(percent >= ZOOM_LIMITS[0] && percent <= ZOOM_LIMITS[1])) {
      setError(true);
      return;
    }
    onClose();
    onZoom(Math.round(percent) / 100);
  };
  const radio = (id: string, label: string) => (
    <label key={id} className={styles.check}>
      <input
        type="radio"
        name="zoom"
        data-testid={`zoom-${id}`}
        checked={choice === id}
        onChange={() => setChoice(id)}
      />
      {label}
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetZoom.title')}
      testId="zoom-dialog"
      width={280}
      footer={
        <>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button type="button" className={styles.btnPrimary} data-testid="zoom-ok" onClick={ok}>
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <fieldset className={cstyles.where}>
        <legend>{t('sheetZoom.magnification')}</legend>
        <div className={styles.form}>
          {ZOOM_CHOICES.map((z) => radio(String(z), `${z}%`))}
          {radio('fit', t('sheetZoom.fit'))}
          <div className={styles.row}>
            {radio('custom', t('sheetZoom.custom'))}
            <input
              aria-label={t('sheetZoom.custom')}
              data-testid="zoom-percent"
              size={5}
              value={custom}
              onFocus={(e) => {
                setChoice('custom');
                e.currentTarget.select();
              }}
              onChange={(e) => setCustom(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') ok();
              }}
            />
            %
          </div>
        </div>
      </fieldset>
      {error && (
        <p className={styles.error} role="alert">
          {t('sheetZoom.range', { min: ZOOM_LIMITS[0], max: ZOOM_LIMITS[1] })}
        </p>
      )}
    </Dialog>
  );
}
