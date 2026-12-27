/**
 * Dialogs of the sheet tabs: "Move or Copy" (the engine commands `moveSheet` and `copySheet`)
 * and "Unhide" (`setSheetHidden`).
 */
import { useState } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import styles from './SheetEditor.module.css';

interface SheetTab {
  name: string;
  hidden?: boolean;
}

function Footer({ onClose, onOk, testId }: { onClose(): void; onOk(): void; testId: string }) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.btn} onClick={onClose}>
        {t('sheetEditor.dlg.cancel')}
      </button>
      <button type="button" className={styles.btnPrimary} data-testid={testId} onClick={onOk}>
        {t('sheetEditor.dlg.ok')}
      </button>
    </>
  );
}

/**
 * Where a sheet goes: before the chosen one or, with `sheets.length`, to the end. `onPick` gets
 * the index it is put before and whether a copy is made.
 */
export function MoveCopySheetDialog({
  sheets,
  sheet,
  onClose,
  onPick,
}: {
  sheets: SheetTab[];
  sheet: number;
  onClose(): void;
  onPick(before: number, copy: boolean): void;
}) {
  const { t } = useTranslation();
  const [before, setBefore] = useState(sheet);
  const [copy, setCopy] = useState(false);
  const ok = () => {
    onClose();
    onPick(before, copy);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetEditor.sheets.moveCopyTitle')}
      testId="sheet-move-dialog"
      footer={<Footer onClose={onClose} onOk={ok} testId="sheet-move-ok" />}
    >
      <div className={styles.form}>
        <label className={styles.stacked}>
          {t('sheetEditor.sheets.before')}
          <select
            size={8}
            data-testid="sheet-move-before"
            value={before}
            onChange={(e) => setBefore(Number(e.target.value))}
            onDoubleClick={ok}
          >
            {sheets.map((s, i) =>
              s.hidden ? null : (
                <option key={i} value={i}>
                  {s.name}
                </option>
              ),
            )}
            <option value={sheets.length}>{t('sheetEditor.sheets.toEnd')}</option>
          </select>
        </label>
        <label className={styles.check}>
          <input
            type="checkbox"
            data-testid="sheet-move-copy"
            checked={copy}
            onChange={(e) => setCopy(e.target.checked)}
          />
          {t('sheetEditor.sheets.createCopy')}
        </label>
      </div>
    </Dialog>
  );
}

/** The hidden sheets, one of which is shown again. */
export function UnhideSheetDialog({
  sheets,
  onClose,
  onPick,
}: {
  sheets: SheetTab[];
  onClose(): void;
  onPick(sheet: number): void;
}) {
  const { t } = useTranslation();
  const hidden = sheets.flatMap((s, i) => (s.hidden ? [{ i, name: s.name }] : []));
  const [pick, setPick] = useState(hidden[0]?.i ?? 0);
  const ok = () => {
    onClose();
    if (hidden.length) onPick(pick);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetNative.unhideTitle')}
      testId="sheet-unhide-dialog"
      footer={<Footer onClose={onClose} onOk={ok} testId="sheet-unhide-ok" />}
    >
      <div className={styles.form}>
        <label>
          {t('sheetNative.unhideSheet')}
          <select
            size={8}
            data-testid="sheet-unhide-list"
            value={pick}
            onChange={(e) => setPick(Number(e.target.value))}
            onDoubleClick={ok}
          >
            {hidden.map((s) => (
              <option key={s.i} value={s.i}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
      </div>
    </Dialog>
  );
}
