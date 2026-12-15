import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeState } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useMemo, useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
export type MergeBlockKind = 'address' | 'greeting';

/** Address parts in block order (Match Fields rows; i18n `matchFields.parts.*`). */
export const ADDRESS_PART_KEYS = [
  'title',
  'first',
  'last',
  'name',
  'company',
  'address1',
  'address2',
  'city',
  'state',
  'zip',
  'country',
] as const;
export type AddressPart = (typeof ADDRESS_PART_KEYS)[number];
/** Match Fields: the source column chosen for a part; '' = not matched. Absent = guessed. */
export type FieldMatch = Partial<Record<AddressPart, string>>;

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
/** Parts that share a line with the next one (title first last; city state zip). */
const SAME_LINE = new Set([0, 1, 7, 8]);

/** The fields of the source that make up an address block, in order, with line breaks. */
export function addressFields(
  fields: string[],
  match: FieldMatch = {},
): { field: string; newLine: boolean }[] {
  const out: { field: string; newLine: boolean }[] = [];
  let prevSameLine = false;
  const matched = matchFields(fields, match);
  ADDRESS_PARTS.forEach((_re, i) => {
    const f = matched[ADDRESS_PART_KEYS[i] as AddressPart];
    if (!f || out.some((o) => o.field === f)) return;
    // A full name only when there is no first / last name.
    if (i === 3 && (matched.first || matched.last)) return;
    out.push({ field: f, newLine: out.length > 0 && !prevSameLine });
    prevSameLine = SAME_LINE.has(i);
  });
  return out;
}

/** The name fields of a greeting: first name, else a full name, else the first field. */
export function greetingField(fields: string[], match: FieldMatch = {}): string | null {
  const matched = matchFields(fields, match);
  return matched.first || matched.name || fields[0] || null;
}

/** The column of each address part: the chosen one, else the one whose name fits. */
export function matchFields(fields: string[], match: FieldMatch = {}): Record<AddressPart, string> {
  const out = {} as Record<AddressPart, string>;
  ADDRESS_PART_KEYS.forEach((key, i) => {
    const chosen = match[key];
    if (chosen !== undefined && (chosen === '' || fields.includes(chosen))) {
      out[key] = chosen;
      return;
    }
    const re = ADDRESS_PARTS[i] as RegExp;
    out[key] = fields.find((x) => re.test(x.trim())) ?? '';
  });
  return out;
}

/** Match Fields choices are kept per set of source columns. */
const MATCH_KEY = 'bluedoc.mergeMatch';
const sourceKey = (fields: string[]) => fields.join('\u001f');

export function loadFieldMatch(fields: string[]): FieldMatch {
  try {
    const all = JSON.parse(localStorage.getItem(MATCH_KEY) ?? '{}') as Record<string, FieldMatch>;
    return all[sourceKey(fields)] ?? {};
  } catch {
    return {};
  }
}

export function saveFieldMatch(fields: string[], match: FieldMatch): void {
  try {
    const all = JSON.parse(localStorage.getItem(MATCH_KEY) ?? '{}') as Record<string, FieldMatch>;
    all[sourceKey(fields)] = match;
    localStorage.setItem(MATCH_KEY, JSON.stringify(all));
  } catch {
    // Storage full or unavailable: the choice lasts for this dialog only.
  }
}

/** Mailings › Match Fields: which source column holds each address part. */
export function MatchFieldsDialog({
  merge,
  onClose,
}: {
  merge: MergeState | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const fields = merge?.fields ?? [];
  const [match, setMatch] = useState(() => matchFields(fields, loadFieldMatch(fields)));
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('matchFields.title')}
      testId="match-fields-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="match-fields-ok"
            onClick={() => {
              saveFieldMatch(fields, match);
              onClose();
            }}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <p className={styles.hint}>{t('matchFields.hint')}</p>
      <div className={styles.formGrid}>
        {ADDRESS_PART_KEYS.map((key) => (
          <label key={key} className={styles.field}>
            <span>{t(`matchFields.parts.${key}`)}</span>
            <select
              data-match-part={key}
              value={match[key]}
              onChange={(e) => setMatch({ ...match, [key]: e.target.value })}
            >
              <option value="">{t('matchFields.notMatched')}</option>
              {fields.map((f) => (
                <option key={f} value={f}>
                  {f}
                </option>
              ))}
            </select>
          </label>
        ))}
      </div>
    </Dialog>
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
  const fields = useMemo(() => merge?.fields ?? [], [merge?.fields]);
  const match = useMemo(() => loadFieldMatch(fields), [fields]);
  const address = useMemo(() => addressFields(fields, match), [fields, match]);
  const [salutation, setSalutation] = useState(t('mergeBlock.dear'));
  const [nameField, setNameField] = useState(greetingField(fields, match) ?? '');
  const [punctuation, setPunctuation] = useState(',');
  const apply = async () => {
    if (kind === 'address') {
      for (const part of address) {
        // A line break inside the paragraph (§17.3.3.1 br) or a space between parts.
        if (part !== address[0])
          await run({ cmd: 'insertText', text: part.newLine ? '\u000b' : ' ' });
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
