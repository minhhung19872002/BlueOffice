/**
 * References › Cross-reference: a reference to a heading, numbered item, bookmark, note or
 * caption: its text, number, page or place (REF, PAGEREF, NOTEREF; ECMA-376 Part 1,
 * §17.16.5.51, §17.16.5.45, §17.16.5.41). Stays open for the next one, as in word processors.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, RefPart, RefTarget } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogCheck, DialogField } from '@blueoffice/ui';
import { useEffect, useMemo, useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const NUMBERS: RefPart[] = ['number', 'numberNoContext', 'numberFull'];

/** What can be shown of each kind of target, in the order of the list. */
const PARTS: Record<RefTarget['kind'], RefPart[]> = {
  numbered: ['page', ...NUMBERS, 'text', 'position'],
  heading: ['text', 'page', ...NUMBERS, 'position'],
  bookmark: ['text', 'page', ...NUMBERS, 'position'],
  footnote: ['note', 'page', 'position', 'noteFormatted'],
  endnote: ['note', 'page', 'position', 'noteFormatted'],
  caption: ['text', 'labelNumber', 'captionText', 'page', 'position'],
};

const KINDS = ['numbered', 'heading', 'bookmark', 'footnote', 'endnote'] as const;

/** Numbers and pages can say where the target is as well. */
const placeable = (p: RefPart) => p === 'page' || p.startsWith('n');

export function CrossReferenceDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [targets, setTargets] = useState<RefTarget[]>([]);
  // A kind, or `caption:` and the label.
  const [type, setType] = useState('numbered');
  const [parts, setParts] = useState<Record<string, RefPart>>({});
  const [picked, setPicked] = useState<Record<string, string>>({});
  const [link, setLink] = useState(true);
  const [position, setPosition] = useState(false);
  const [inserted, setInserted] = useState(false);

  useEffect(() => {
    let live = true;
    void run({ cmd: 'crossReferenceTargets' }).then((r) => live && setTargets(r?.targets ?? []));
    return () => {
      live = false;
    };
  }, [run, inserted]);

  const labels = useMemo(() => {
    const builtIn = [t('references.equation'), t('references.figure'), t('references.table')];
    const own = targets.flatMap((x) => (x.seq ? [x.seq] : []));
    return [...new Set([...builtIn, ...own])];
  }, [targets, t]);

  const kind = type.startsWith('caption:') ? 'caption' : (type as RefTarget['kind']);
  const rows = targets.filter((x) =>
    kind === 'caption' ? x.seq === type.slice('caption:'.length) : x.kind === kind,
  );
  const part = parts[kind] ?? PARTS[kind][0]!;
  const target = rows.find((x) => x.id === picked[type])?.id ?? rows[0]?.id;

  const insert = async () => {
    if (!target) return;
    const r = await run({
      cmd: 'insertCrossReference',
      target,
      part,
      link,
      position: position && placeable(part),
    });
    if (r && !r.error) setInserted(true);
  };

  return (
    <Dialog
      open
      dense
      onOpenChange={(v) => !v && onClose()}
      title={t('crossRef.title')}
      width={420}
      testId="crossref-dialog"
      footer={
        <>
          <DialogButton
            text={t('references.insert')}
            testId="crossref-insert"
            disabled={!target}
            onClick={() => void insert()}
          />
          <DialogButton
            text={t(inserted ? 'crossRef.close' : 'references.cancel')}
            testId="crossref-close"
            onClick={onClose}
          />
        </>
      }
    >
      <div style={{ display: 'flex', gap: 12 }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <DialogField text={t('crossRef.type')} above>
            <select
              data-testid="crossref-type"
              data-autofocus
              value={type}
              onChange={(e) => setType(e.target.value)}
            >
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {t(`crossRef.kinds.${k}`)}
                </option>
              ))}
              {labels.map((l) => (
                <option key={l} value={`caption:${l}`}>
                  {l}
                </option>
              ))}
            </select>
          </DialogField>
        </div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <DialogField text={t('crossRef.to')} above>
            <select
              data-testid="crossref-part"
              value={part}
              onChange={(e) => setParts({ ...parts, [kind]: e.target.value as RefPart })}
            >
              {PARTS[kind].map((p) => (
                <option key={p} value={p}>
                  {t(`crossRef.parts.${partKey(kind, p)}`)}
                </option>
              ))}
            </select>
          </DialogField>
        </div>
      </div>
      <div style={{ display: 'flex', gap: 12 }}>
        <div style={{ flex: 1 }}>
          <DialogCheck
            text={t('crossRef.link')}
            checked={link}
            onChange={setLink}
            testId="crossref-link"
          />
        </div>
        <div style={{ flex: 1 }}>
          <DialogCheck
            text={t('crossRef.position')}
            checked={position && placeable(part)}
            disabled={!placeable(part)}
            onChange={setPosition}
            testId="crossref-position"
          />
        </div>
      </div>
      <DialogField text={t(`crossRef.which.${kind}`)} above>
        <select
          size={11}
          className={styles.crossRefList}
          data-testid="crossref-target"
          value={target ?? ''}
          onChange={(e) => setPicked({ ...picked, [type]: e.target.value })}
          onDoubleClick={() => void insert()}
        >
          {rows.map((x) => (
            <option key={x.id} value={x.id}>
              {'\u2003'.repeat(x.level ?? 0) + x.label}
            </option>
          ))}
        </select>
      </DialogField>
    </Dialog>
  );
}

/** The name of `part` for a kind of target. */
function partKey(kind: RefTarget['kind'], part: RefPart): string {
  if (part === 'text') return kind === 'caption' ? 'entireCaption' : `${kind}Text`;
  if (kind === 'heading' && NUMBERS.includes(part)) return `heading_${part}`;
  if (kind === 'endnote' && part.startsWith('note')) return `endnote_${part}`;
  return part;
}
