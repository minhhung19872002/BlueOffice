import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeState, RecordRow } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/**
 * The next recipient-list position after `from` (wrapping) whose value contains `text`
 * (case-insensitive), in one column (`field` index) or any (-1); null when none matches.
 */
export function findRecipient(
  rows: RecordRow[],
  text: string,
  field: number,
  from: number | null,
): number | null {
  const needle = text.trim().toLocaleLowerCase();
  if (!needle) return null;
  const listed = rows
    .filter((r) => r.position !== undefined)
    .sort((a, b) => (a.position ?? 0) - (b.position ?? 0));
  if (listed.length === 0) return null;
  const start = from === null ? 0 : listed.findIndex((r) => r.position === from) + 1;
  for (let k = 0; k < listed.length; k += 1) {
    const row = listed[(start + k) % listed.length];
    if (!row) continue;
    const values = field < 0 ? row.values : [row.values[field] ?? ''];
    if (values.some((v) => v.toLocaleLowerCase().includes(needle))) return row.position ?? null;
  }
  return null;
}

/** Mailings › Preview Results › Find Recipient: previews the next record that matches. */
export function FindRecipientDialog({
  merge,
  run,
  onClose,
}: {
  merge: MergeState | null;
  run: Run;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState('');
  const [field, setField] = useState(-1);
  const [missing, setMissing] = useState(false);
  const next = async () => {
    const res = await run({ cmd: 'mergeRecords' });
    const rows = res?.mergeOut?.records?.rows ?? [];
    const at = findRecipient(rows, text, field, merge?.preview ?? null);
    setMissing(at === null);
    if (at !== null) await run({ cmd: 'mergePreview', record: at });
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('findRecipient.title')}
      testId="find-recipient-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('findRecipient.close')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="find-recipient-next"
            disabled={!text.trim()}
            onClick={() => void next()}
          >
            {t('findRecipient.findNext')}
          </button>
        </>
      }
    >
      <label className={styles.field}>
        <span>{t('findRecipient.find')}</span>
        <input
          data-testid="find-recipient-text"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setMissing(false);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && text.trim()) void next();
          }}
        />
      </label>
      <label className={styles.field}>
        <span>{t('findRecipient.lookIn')}</span>
        <select
          data-testid="find-recipient-field"
          value={String(field)}
          onChange={(e) => setField(Number(e.target.value))}
        >
          <option value="-1">{t('findRecipient.allFields')}</option>
          {(merge?.fields ?? []).map((f, i) => (
            <option key={f} value={String(i)}>
              {f}
            </option>
          ))}
        </select>
      </label>
      {missing && (
        <p className={styles.hint} role="status" data-testid="find-recipient-missing">
          {t('findRecipient.none')}
        </p>
      )}
    </Dialog>
  );
}
