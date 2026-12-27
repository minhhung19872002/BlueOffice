/**
 * References › Footnotes launcher: where footnotes or endnotes go and how they are numbered
 * (ECMA-376 Part 1, §17.11.11 footnotePr, §17.11.4 endnotePr), and inserting one.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  EditCommand,
  EditResult,
  NoteOptions,
  NotePos,
  NoteRestart,
} from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogField,
  DialogGroup,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { noteNumber, NOTE_FORMATS } from './noteFormats';
import { ConvertNotesDialog } from './ReferenceDialogs';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type Scope = 'section' | 'document' | 'forward';
type Choice = Required<{ [K in keyof NoteOptions]: NonNullable<NoteOptions[K]> }>;

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };

/** The choices in force: what the file leaves out has a default (§17.11.17, §17.11.21, §17.11.22). */
export function noteChoice(o: NoteOptions | undefined, endnote: boolean): Choice {
  return {
    pos: o?.pos ?? (endnote ? 'docEnd' : 'pageBottom'),
    fmt: o?.fmt ?? (endnote ? 'lowerRoman' : 'decimal'),
    start: o?.start ?? 1,
    restart: o?.restart ?? 'continuous',
  };
}

export function FootnoteDialog({
  run,
  sections,
  canInsert,
  onClose,
}: {
  run: Run;
  /** Number of sections in the document. */
  sections: number;
  /** The caret is where a note can be put (not in a header or a note). */
  canInsert: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [endnote, setEndnote] = useState(false);
  const [was, setWas] = useState([noteChoice(undefined, false), noteChoice(undefined, true)]);
  const [now, setNow] = useState(was);
  const [scope, setScope] = useState<Scope>(sections > 1 ? 'section' : 'document');
  const [convert, setConvert] = useState(false);

  useEffect(() => {
    let live = true;
    void run({ cmd: 'noteSetup' }).then((r) => {
      if (!live || !r?.noteSetup) return;
      const read = [
        noteChoice(r.noteSetup.footnotes, false),
        noteChoice(r.noteSetup.endnotes, true),
      ];
      setWas(read);
      setNow(read);
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const at = endnote ? 1 : 0;
  const o = now[at]!;
  const set = (patch: Partial<Choice>) =>
    setNow((all) => all.map((c, i) => (i === at ? { ...c, ...patch } : c)));
  const changed = JSON.stringify(o) !== JSON.stringify(was[at]);

  const apply = async () => {
    if (changed) await run({ cmd: 'setNoteOptions', endnote, options: o, scope });
  };
  const insert = async () => {
    onClose();
    await apply();
    await run({ cmd: 'insertNote', endnote, text: '' });
  };

  const place = (end: boolean, positions: readonly NotePos[]) => (
    <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
      <div style={{ width: 110 }}>
        <DialogField text={t(end ? 'noteDialog.endnotes' : 'noteDialog.footnotes')} reverse>
          <input
            type="radio"
            name="note-kind"
            data-testid={end ? 'note-kind-endnote' : 'note-kind-footnote'}
            data-autofocus={!end || undefined}
            checked={endnote === end}
            onChange={() => setEndnote(end)}
          />
        </DialogField>
      </div>
      <select
        data-testid={end ? 'endnote-position' : 'footnote-position'}
        aria-label={t(end ? 'noteDialog.endnotePlace' : 'noteDialog.footnotePlace')}
        style={{ flex: 1 }}
        disabled={endnote !== end}
        value={now[end ? 1 : 0]!.pos}
        onChange={(e) => set({ pos: e.target.value as NotePos })}
      >
        {positions.map((p) => (
          <option key={p} value={p}>
            {t(`noteDialog.places.${p}`)}
          </option>
        ))}
      </select>
    </div>
  );

  if (convert) return <ConvertNotesDialog run={run} onClose={onClose} />;
  return (
    <Dialog
      open
      dense
      onOpenChange={(v) => !v && onClose()}
      title={t('noteDialog.title')}
      width={400}
      testId="footnote-dialog"
      footer={
        <DialogButtons
          onOk={() => void (canInsert ? insert() : apply().then(onClose))}
          onCancel={onClose}
          ok={canInsert ? t('noteDialog.insert') : undefined}
          testId="footnote-insert"
        >
          <DialogButton
            text={t('noteDialog.apply')}
            testId="footnote-apply"
            disabled={!changed}
            onClick={() => {
              onClose();
              void apply();
            }}
          />
        </DialogButtons>
      }
    >
      <DialogGroup title={t('noteDialog.location')}>
        {place(false, ['pageBottom', 'beneathText'])}
        {place(true, ['sectEnd', 'docEnd'])}
        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <DialogButton
            text={t('noteDialog.convert')}
            testId="footnote-convert"
            onClick={() => setConvert(true)}
          />
        </div>
      </DialogGroup>
      <DialogGroup title={t('noteDialog.format')}>
        <DialogField text={t('noteDialog.numberFormat')} width={120}>
          <select
            data-testid="note-format"
            style={{ flex: 1 }}
            value={o.fmt}
            onChange={(e) => set({ fmt: e.target.value })}
          >
            {[...new Set([...NOTE_FORMATS, o.fmt])].map((f) => (
              <option key={f} value={f}>
                {[1, 2, 3].map((n) => noteNumber(n, f)).join(', ')}, …
              </option>
            ))}
          </select>
        </DialogField>
        <DialogField text={t('noteDialog.startAt')} width={120}>
          <Spin
            testId="note-start"
            unit={COUNT}
            min={1}
            max={16383}
            value={o.start}
            onChange={(start) => set({ start })}
          />
          <output data-testid="note-start-shown">{noteNumber(o.start, o.fmt)}</output>
        </DialogField>
        <DialogField text={t('noteDialog.numbering')} width={120}>
          <select
            data-testid="note-numbering"
            style={{ flex: 1 }}
            value={o.restart}
            onChange={(e) => set({ restart: e.target.value as NoteRestart })}
          >
            {(['continuous', 'eachSect', 'eachPage'] as const)
              // Endnotes have no page of their own.
              .filter((r) => r !== 'eachPage' || !endnote)
              .map((r) => (
                <option key={r} value={r}>
                  {t(`notes.restarts.${r}`)}
                </option>
              ))}
          </select>
        </DialogField>
      </DialogGroup>
      <DialogGroup title={t('noteDialog.applyGroup')}>
        <DialogField text={t('noteDialog.applyTo')} width={120}>
          <select
            data-testid="note-scope"
            style={{ flex: 1 }}
            value={scope}
            onChange={(e) => setScope(e.target.value as Scope)}
          >
            {(sections > 1
              ? (['section', 'forward', 'document'] as const)
              : (['document'] as const)
            ).map((s) => (
              <option key={s} value={s}>
                {t(`noteDialog.scopes.${s}`)}
              </option>
            ))}
          </select>
        </DialogField>
      </DialogGroup>
    </Dialog>
  );
}
