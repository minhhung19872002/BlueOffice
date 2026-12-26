/**
 * References › Insert Caption: label and number (SEQ field, ECMA-376 Part 1, §17.16.5.56), the
 * text after them, above or below the item; own labels (kept on this device) and the number
 * format of a label.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { CaptionFormat, CaptionSeq, EditCommand, EditResult } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
} from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { CAPTION_FORMATS, noteNumber } from './noteFormats';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const KEY = 'bluedoc.captionLabels';

function loadLabels(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]') as unknown;
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && !!x) : [];
  } catch {
    return [];
  }
}

function saveLabels(labels: string[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(labels));
  } catch {
    // Storage unavailable: the label is there until the dialog closes.
  }
}

/** The SEQ identifier of a label (as the engine makes it). */
const seqOf = (label: string) => label.trim().split(/\s+/).join('_').toLowerCase();

export function CaptionDialog({
  run,
  onTable,
  onClose,
}: {
  run: Run;
  /** The caret is in a table: its caption, above it. */
  onTable: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const builtIn = [t('references.figure'), t('references.table'), t('references.equation')];
  const [own, setOwn] = useState(loadLabels);
  const [label, setLabel] = useState(builtIn[onTable ? 1 : 0]!);
  const [seqs, setSeqs] = useState<CaptionSeq[]>([]);
  const [formats, setFormats] = useState<Record<string, CaptionFormat>>({});
  const [text, setText] = useState('');
  const [above, setAbove] = useState(onTable);
  const [excludeLabel, setExclude] = useState(false);
  const [open, setOpen] = useState<'label' | 'numbering' | null>(null);

  useEffect(() => {
    let live = true;
    void run({ cmd: 'captionState' }).then((r) => live && setSeqs(r?.captions ?? []));
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const seq = seqs.find((s) => s.seq.toLowerCase() === seqOf(label));
  const format = formats[label] ?? seq?.format ?? 'ARABIC';
  const number = noteNumber(seq?.next ?? 1, CAPTION_FORMATS[format]);
  const lead = excludeLabel ? number : `${label} ${number}`;

  const ok = async () => {
    onClose();
    await run({
      cmd: 'insertCaptionWith',
      label,
      text,
      above,
      excludeLabel,
      ...(formats[label] ? { format: formats[label] } : {}),
    });
  };
  const change = (labels: string[], pick: string) => {
    setOwn(labels);
    saveLabels(labels);
    setLabel(pick);
  };

  return (
    <>
      <Dialog
        open
        dense
        onOpenChange={(v) => !v && onClose()}
        title={t('captionDialog.title')}
        width={420}
        testId="caption-dialog"
        footer={<DialogButtons onOk={() => void ok()} onCancel={onClose} testId="caption-insert" />}
      >
        <DialogField text={t('captionDialog.caption')} above>
          <span style={{ display: 'flex', gap: 4, alignItems: 'center' }}>
            <output data-testid="caption-lead" style={{ whiteSpace: 'nowrap' }}>
              {lead}
            </output>
            <input
              data-testid="caption-text"
              data-autofocus
              aria-label={t('captionDialog.after', { lead })}
              style={{ flex: 1, minWidth: 0 }}
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
          </span>
        </DialogField>
        <DialogGroup title={t('captionDialog.options')}>
          <DialogField text={t('captionDialog.label')} width={80}>
            <select
              data-testid="caption-label"
              style={{ flex: 1 }}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
            >
              {[...builtIn, ...own].map((l) => (
                <option key={l} value={l}>
                  {l}
                </option>
              ))}
            </select>
          </DialogField>
          <DialogField text={t('captionDialog.position')} width={80}>
            <select
              data-testid="caption-position"
              style={{ flex: 1 }}
              value={above ? 'above' : 'below'}
              onChange={(e) => setAbove(e.target.value === 'above')}
            >
              <option value="above">{t('captionDialog.above')}</option>
              <option value="below">{t('captionDialog.below')}</option>
            </select>
          </DialogField>
          <DialogCheck
            text={t('captionDialog.exclude')}
            checked={excludeLabel}
            onChange={setExclude}
            testId="caption-exclude"
          />
        </DialogGroup>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <DialogButton
            text={t('captionDialog.newLabel')}
            testId="caption-new-label"
            onClick={() => setOpen('label')}
          />
          <DialogButton
            text={t('captionDialog.deleteLabel')}
            testId="caption-delete-label"
            disabled={!own.includes(label)}
            onClick={() =>
              change(
                own.filter((l) => l !== label),
                builtIn[0]!,
              )
            }
          />
          <DialogButton
            text={t('captionDialog.numbering')}
            testId="caption-numbering"
            onClick={() => setOpen('numbering')}
          />
        </div>
      </Dialog>
      {open === 'label' && (
        <NewLabelDialog
          onOk={(l) => {
            const known = [...builtIn, ...own].find((x) => x.toLowerCase() === l.toLowerCase());
            if (known) setLabel(known);
            else change([...own, l], l);
          }}
          onClose={() => setOpen(null)}
        />
      )}
      {open === 'numbering' && (
        <NumberingDialog
          format={format}
          onOk={(f) => setFormats((all) => ({ ...all, [label]: f }))}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  );
}

function NewLabelDialog({ onOk, onClose }: { onOk: (label: string) => void; onClose: () => void }) {
  const { t } = useTranslation();
  const [label, setLabel] = useState('');
  // Quotes and backslashes have a meaning in field codes (§17.16.4).
  const name = label.replace(/["\\]/g, '').trim();
  return (
    <Dialog
      open
      dense
      onOpenChange={(v) => !v && onClose()}
      title={t('captionDialog.newLabelTitle')}
      width={300}
      testId="caption-label-dialog"
      footer={
        <DialogButtons
          onOk={() => {
            if (name) onOk(name);
            onClose();
          }}
          onCancel={onClose}
          testId="caption-label-ok"
        />
      }
    >
      <DialogField text={t('captionDialog.label')} above>
        <input
          data-testid="caption-label-name"
          data-autofocus
          maxLength={40}
          value={label}
          onChange={(e) => setLabel(e.target.value)}
        />
      </DialogField>
    </Dialog>
  );
}

function NumberingDialog({
  format,
  onOk,
  onClose,
}: {
  format: CaptionFormat;
  onOk: (format: CaptionFormat) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [f, setF] = useState(format);
  return (
    <Dialog
      open
      dense
      onOpenChange={(v) => !v && onClose()}
      title={t('captionDialog.numberingTitle')}
      width={300}
      testId="caption-numbering-dialog"
      footer={
        <DialogButtons
          onOk={() => {
            onOk(f);
            onClose();
          }}
          onCancel={onClose}
          testId="caption-numbering-ok"
        />
      }
    >
      <DialogField text={t('captionDialog.format')} width={80}>
        <select
          data-testid="caption-format"
          data-autofocus
          style={{ flex: 1 }}
          value={f}
          onChange={(e) => setF(e.target.value as CaptionFormat)}
        >
          {Object.entries(CAPTION_FORMATS).map(([k, look]) => (
            <option key={k} value={k}>
              {[1, 2, 3].map((n) => noteNumber(n, look)).join(', ')}, …
            </option>
          ))}
        </select>
      </DialogField>
    </Dialog>
  );
}
