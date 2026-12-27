/**
 * Settings of the outline (the corner button of Data ▸ Outline): on which side of their detail
 * the summaries are, and the styles of summary rows and columns.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { OutlineOptions, SheetHost, SheetRange } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import css from './audit.module.css';
import styles from './SheetEditor.module.css';

export function OutlineSettingsDialog({
  host,
  sheet,
  range,
  onClose,
  onDone,
  onCreate,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  /** The selection, or nothing when it is one cell: all of the sheet. */
  range: SheetRange | null;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  /** Makes the outline from the formulas. */
  onCreate: () => void | Promise<void>;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const [options, setOptions] = useState<OutlineOptions | null>(null);
  useEffect(() => {
    let live = true;
    host.exec<OutlineOptions>({ cmd: 'outlineOptions', sheet }).then((o) => {
      if (live) setOptions(o);
    }, fail);
    return () => {
      live = false;
    };
  }, [host, sheet, fail]);

  const save = async (then: 'close' | 'create' | 'apply') => {
    if (!options) return;
    try {
      await host.exec({
        cmd: 'setOutlineOptions',
        sheet,
        ...options,
        ...(then === 'apply' ? { apply: true, range } : {}),
      });
      if (then === 'create') await onCreate();
      await onDone();
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  const box = (key: keyof OutlineOptions) => (
    <label className={styles.check}>
      <input
        type="checkbox"
        data-testid={`outline-${key}`}
        checked={options?.[key] ?? false}
        onChange={(e) => options && setOptions({ ...options, [key]: e.target.checked })}
      />
      {t(`sheetOutline.${key}`)}
    </label>
  );
  const button = (id: 'create' | 'apply') => (
    <button
      type="button"
      className={styles.btn}
      data-testid={`outline-${id}`}
      onClick={() => void save(id)}
    >
      {t(`sheetOutline.${id}`)}
    </button>
  );
  // Opened with its values, so that the keyboard starts on the first of them.
  if (!options) return null;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetOutline.title')}
      testId="outline-settings"
      footer={
        <>
          {button('create')}
          {button('apply')}
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="outline-ok"
            onClick={() => void save('close')}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <fieldset className={css.group}>
          <legend>{t('sheetOutline.direction')}</legend>
          {box('below')}
          {box('right')}
        </fieldset>
        {box('styles')}
      </div>
    </Dialog>
  );
}
