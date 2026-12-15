import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeState } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useMemo, useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
export type MergeBlockKind = 'address' | 'greeting';

/** Field name patterns of an address, in block order (case-insensitive, first match wins). */
const ADDRESS_PARTS: RegExp[] = [
  /^(title|honorific|danh ?xưng)$/i,
  /^(first ?name|given ?name|tên)$/i,
  /^(last ?name|surname|family ?name|họ)$/i,
  /^(name|full ?name|họ ?tên|họ và tên)$/i,
  /^(company|organi[sz]ation|công ?ty|đơn ?vị)$/i,
  /^(address|address ?1|street|địa ?chỉ)$/i,
  /^(address ?2)$/i,
  /^(city|town|thành ?phố|tỉnh)$/i,
  /^(state|province|region)$/i,
  /^(zip|postal ?code|postcode)$/i,
  /^(country|quốc ?gia)$/i,
];
const FIRST_LAST = [ADDRESS_PARTS[1] as RegExp, ADDRESS_PARTS[2] as RegExp];
/** Parts that share a line with the next one (title first last; city state zip). */
const SAME_LINE = new Set([0, 1, 7, 8]);

/** The fields of the source that make up an address block, in order, with line breaks. */
export function addressFields(fields: string[]): { field: string; newLine: boolean }[] {
  const out: { field: string; newLine: boolean }[] = [];
  let prevSameLine = false;
  ADDRESS_PARTS.forEach((re, i) => {
    const f = fields.find((x) => re.test(x.trim()));
    if (!f || out.some((o) => o.field === f)) return;
    // A full name only when there is no first / last name.
    if (i === 3 && out.some((o) => FIRST_LAST.some((r) => r.test(o.field.trim())))) return;
    out.push({ field: f, newLine: out.length > 0 && !prevSameLine });
    prevSameLine = SAME_LINE.has(i);
  });
  return out;
}

/** The name fields of a greeting: first name, else a full name, else the first field. */
export function greetingField(fields: string[]): string | null {
  return (
    fields.find((f) => /^(first ?name|given ?name|tên)$/i.test(f.trim())) ??
    fields.find((f) => /^(name|full ?name|họ ?tên|họ và tên)$/i.test(f.trim())) ??
    fields[0] ??
    null
  );
}

/**
 * Mailings › Address Block / Greeting Line: merge fields of the source composed into an
 * address (one part per line) or a greeting ("Dear «FirstName»,").
 */
export function MergeBlockDialog({
  kind,
  merge,
  run,
  onClose,
}: {
  kind: MergeBlockKind;
  merge: MergeState | null;
  run: Run;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const fields = merge?.fields ?? [];
  const address = useMemo(() => addressFields(fields), [fields]);
  const [salutation, setSalutation] = useState(t('mergeBlock.dear'));
  const [nameField, setNameField] = useState(greetingField(fields) ?? '');
  const [punctuation, setPunctuation] = useState(',');
  const apply = async () => {
    if (kind === 'address') {
      for (const part of address) {
        // A line break inside the paragraph (§17.3.3.1 br) or a space between parts.
        if (part !== address[0]) await run({ cmd: 'insertText', text: part.newLine ? '\u000b' : ' ' });
        await run({ cmd: 'mergeInsertField', name: part.field });
      }
    } else if (nameField) {
      if (salutation) await run({ cmd: 'insertText', text: `${salutation} ` });
      await run({ cmd: 'mergeInsertField', name: nameField });
      if (punctuation) await run({ cmd: 'insertText', text: punctuation });
    }
    onClose();
  };
  const preview =
    kind === 'address'
      ? address.map((p, i) => `${i && p.newLine ? '\n' : i ? ' ' : ''}«${p.field}»`).join('')
      : `${salutation ? `${salutation} ` : ''}«${nameField}»${punctuation}`;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t(`mergeBlock.${kind}Title`)}
      testId="merge-block-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="merge-block-ok"
            disabled={kind === 'address' ? address.length === 0 : !nameField}
            onClick={() => void apply()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      {fields.length === 0 ? (
        <p className={styles.hint}>{t('merge.noData')}</p>
      ) : kind === 'greeting' ? (
        <div className={styles.formGrid}>
          <label className={styles.field}>
            <span>{t('mergeBlock.salutation')}</span>
            <input
              data-testid="merge-block-salutation"
              value={salutation}
              onChange={(e) => setSalutation(e.target.value)}
            />
          </label>
          <label className={styles.field}>
            <span>{t('mergeBlock.name')}</span>
            <select
              data-testid="merge-block-name"
              value={nameField}
              onChange={(e) => setNameField(e.target.value)}
            >
              {fields.map((f) => (
                <option key={f} value={f}>
                  {f}
                </option>
              ))}
            </select>
          </label>
          <label className={styles.field}>
            <span>{t('mergeBlock.punctuation')}</span>
            <select
              data-testid="merge-block-punctuation"
              value={punctuation}
              onChange={(e) => setPunctuation(e.target.value)}
            >
              {[',', ':', '!', ''].map((p) => (
                <option key={p} value={p}>
                  {p || t('mergeBlock.noPunctuation')}
                </option>
              ))}
            </select>
          </label>
        </div>
      ) : address.length === 0 ? (
        <p className={styles.hint}>{t('mergeBlock.noAddress')}</p>
      ) : null}
      {fields.length > 0 && (
        <pre className={styles.mergePreview} data-testid="merge-block-preview">
          {preview}
        </pre>
      )}
    </Dialog>
  );
}
