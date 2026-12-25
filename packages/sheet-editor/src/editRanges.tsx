/**
 * Review › Allow Edit Ranges: cells that stay editable once the sheet is protected, each with a
 * title and an optional password (ECMA-376 Part 1, §18.3.1.71 `protectedRange`). They are set
 * while the sheet is not protected.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { ProtectedRangeInfo, SecurityCommand } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './SheetEditor.module.css';

export interface EditRangesDialogProps {
  sheet: number;
  /** The selected cells as references, the first proposal for a new range. */
  selectionRef: string;
  run: (cmd: SecurityCommand) => Promise<{ ranges?: ProtectedRangeInfo[]; error?: string } | null>;
  /** Text of an error of the engine. */
  message: (error: string) => string;
  /** Goes on to Protect Sheet. */
  onProtect: () => void;
  onClose: () => void;
}

export function EditRangesDialog({
  sheet,
  selectionRef,
  run,
  message,
  onProtect,
  onClose,
}: EditRangesDialogProps) {
  const { t } = useTranslation();
  const [ranges, setRanges] = useState<readonly ProtectedRangeInfo[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState<{ name: string; ref: string; password: string } | null>(
    null,
  );
  useEffect(() => {
    let live = true;
    void run({ cmd: 'protectedRanges', sheet }).then((r) => live && setRanges(r?.ranges ?? []));
    return () => {
      live = false;
    };
  }, [run, sheet]);
  const send = async (cmd: SecurityCommand): Promise<boolean> => {
    const r = await run(cmd);
    if (r?.ranges) setRanges(r.ranges);
    setError(r?.error ? message(r.error) : null);
    return !!r && !r.error;
  };
  const start = () => {
    let n = 1;
    while (ranges.some((r) => r.name === t('editRanges.newName', { n }))) n++;
    setAdding({ name: t('editRanges.newName', { n }), ref: selectionRef, password: '' });
  };
  const add = async () => {
    if (!adding) return;
    const { name, ref, password } = adding;
    const sqref = ref.trim().replace(/^=/, '').replace(/\$/g, '');
    if (await send({ cmd: 'addProtectedRange', sheet, name: name.trim(), sqref, password })) {
      setChosen(name.trim());
      setAdding(null);
    }
  };
  const field = (key: 'name' | 'ref' | 'password', label: string) => (
    <label>
      {label}
      <input
        type={key === 'password' ? 'password' : 'text'}
        autoFocus={key === 'name'}
        data-testid={`edit-range-${key}`}
        value={adding?.[key] ?? ''}
        onChange={(e) => setAdding((a) => a && { ...a, [key]: e.target.value })}
        onKeyDown={(e) => e.key === 'Enter' && void add()}
      />
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('editRanges.title')}
      testId="edit-ranges-dialog"
      width={460}
      footer={
        <>
          <button
            type="button"
            className={styles.btn}
            data-testid="edit-ranges-protect"
            onClick={onProtect}
          >
            {t('editRanges.protect')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="edit-ranges-ok"
            onClick={onClose}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <div>{t('editRanges.hint')}</div>
        <select
          size={6}
          aria-label={t('editRanges.list')}
          data-testid="edit-ranges-list"
          value={chosen ?? ''}
          onChange={(e) => setChosen(e.target.value)}
        >
          {ranges.map((r) => (
            <option key={r.name} value={r.name}>
              {`${r.name}: ${r.sqref}`}
            </option>
          ))}
        </select>
        {adding ? (
          <>
            {field('name', t('editRanges.name'))}
            {field('ref', t('editRanges.cells'))}
            {field('password', t('editRanges.password'))}
            <div>
              <button
                type="button"
                className={styles.btnPrimary}
                data-testid="edit-range-add"
                disabled={!adding.name.trim() || !adding.ref.trim()}
                onClick={() => void add()}
              >
                {t('editRanges.add')}
              </button>{' '}
              <button type="button" className={styles.btn} onClick={() => setAdding(null)}>
                {t('sheetEditor.dlg.cancel')}
              </button>
            </div>
          </>
        ) : (
          <div>
            <button
              type="button"
              className={styles.btn}
              data-testid="edit-ranges-new"
              onClick={start}
            >
              {t('editRanges.new')}
            </button>{' '}
            <button
              type="button"
              className={styles.btn}
              data-testid="edit-ranges-delete"
              disabled={!ranges.some((r) => r.name === chosen)}
              onClick={() =>
                chosen && void send({ cmd: 'removeProtectedRange', sheet, name: chosen })
              }
            >
              {t('editRanges.delete')}
            </button>
          </div>
        )}
        {error && <div role="alert">{error}</div>}
      </div>
    </Dialog>
  );
}
