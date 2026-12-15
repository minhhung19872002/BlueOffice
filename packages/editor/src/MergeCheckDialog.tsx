import { useTranslation } from '@blueoffice/i18n';
import { unzipEntries, type MergeState } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './Editor.module.css';

/** Field name of a MERGEFIELD instruction (ECMA-376 Part 1, §17.16.5.35), or null. */
export function mergeFieldOf(instr: string): string | null {
  const m = /^\s*MERGEFIELD\s+(?:"([^"]+)"|(\S+))/i.exec(instr);
  return m ? (m[1] ?? m[2] ?? null) : null;
}

const decode = (s: string) =>
  s
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');

/**
 * Instructions of the fields of a WordprocessingML part: simple fields (§17.16.19
 * fldSimple `w:instr`) and complex ones (§17.16.18 fldChar begin, instrText runs, then
 * separate / end), nested fields kept apart.
 */
export function fieldInstructions(xml: string): string[] {
  const out: string[] = [];
  // Open complex fields; `done` once their instruction ended (at `separate`).
  const open: { instr: string; done: boolean }[] = [];
  const re =
    /<w:fldSimple\b[^>]*\bw:instr="([^"]*)"|<w:fldChar\b[^>]*\bw:fldCharType="(begin|separate|end)"|<w:instrText\b[^>]*>([^<]*)<\/w:instrText>/g;
  for (let m = re.exec(xml); m; m = re.exec(xml)) {
    const top = open[open.length - 1];
    if (m[1] !== undefined) out.push(decode(m[1]));
    else if (m[2] === 'begin') open.push({ instr: '', done: false });
    else if (m[2] === 'separate' && top && !top.done) {
      top.done = true;
      out.push(top.instr);
    } else if (m[2] === 'end') {
      const f = open.pop();
      if (f && !f.done) out.push(f.instr);
    } else if (m[3] !== undefined && top && !top.done) top.instr += decode(m[3]);
  }
  return out;
}

/** Merge fields of the document that the recipient list has no column for. */
export function missingMergeFields(instructions: string[], columns: string[]): string[] {
  const have = new Set(columns.map((c) => c.toLowerCase()));
  const missing = new Set<string>();
  for (const i of instructions) {
    const f = mergeFieldOf(i);
    if (f && !have.has(f.toLowerCase())) missing.add(f);
  }
  return [...missing];
}

/** The parts that hold text with fields: body, headers, footers, notes. */
const PARTS = [
  'word/document.xml',
  'word/footnotes.xml',
  'word/endnotes.xml',
  ...Array.from({ length: 6 }, (_, i) => `word/header${i + 1}.xml`),
  ...Array.from({ length: 6 }, (_, i) => `word/footer${i + 1}.xml`),
];

/** Instructions of every field of a .docx package. */
export async function docxFieldInstructions(docx: Uint8Array): Promise<string[]> {
  const parts = await unzipEntries(docx, PARTS);
  const dec = new TextDecoder();
  return [...parts.values()].flatMap((b) => fieldInstructions(dec.decode(b)));
}

/**
 * Mailings › Check for Errors: the merge fields of the document whose column the
 * recipient list does not have (they would merge empty).
 */
export function MergeCheckDialog({
  merge,
  saveDocx,
  onMatchFields,
  onClose,
}: {
  merge: MergeState | null;
  saveDocx: () => Promise<Uint8Array>;
  onMatchFields: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [missing, setMissing] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void saveDocx()
      .then(docxFieldInstructions)
      .then((ins) => live && setMissing(missingMergeFields(ins, merge?.fields ?? [])))
      .catch((e: unknown) => live && setError(e instanceof Error ? e.message : String(e)));
    return () => {
      live = false;
    };
  }, [saveDocx, merge?.fields]);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('mergeCheck.title')}
      testId="merge-check-dialog"
      footer={
        <>
          {missing && missing.length > 0 && (
            <button type="button" className={styles.dialogButton} onClick={onMatchFields}>
              {t('commands.mailings.matchFields')}
            </button>
          )}
          <button type="button" className={styles.dialogPrimary} onClick={onClose}>
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div role="status" data-testid="merge-check-result">
        {error ? (
          <p>{error}</p>
        ) : missing === null ? (
          <p>{t('mergeCheck.checking')}</p>
        ) : missing.length === 0 ? (
          <p>{t('mergeCheck.none', { count: merge?.active ?? merge?.count ?? 0 })}</p>
        ) : (
          <>
            <p>{t('mergeCheck.missing', { source: merge?.name ?? '' })}</p>
            <ul data-testid="merge-check-missing">
              {missing.map((f) => (
                <li key={f}>«{f}»</li>
              ))}
            </ul>
          </>
        )}
      </div>
    </Dialog>
  );
}
