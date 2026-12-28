/**
 * References tab dialogs of BlueDoc: index entries (ECMA-376 Part 1, §17.16.5.72 XE), citations
 * (§17.16.5.62 TA) and footnote ↔ endnote conversion (§17.11). Each dialog sends one engine
 * command (one undo step). The tables are in `ReferenceTableDialogs`.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, RefTarget } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import styles from './Editor.module.css';
import { categoryName } from './referenceFields';
import { AuthoritiesDialog, IndexDialog, TableOfFiguresDialog } from './ReferenceTableDialogs';
import { TocDialog, TocEntryDialog, UpdateTocDialog } from './TocDialogs';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** Dialogs of this file (values of the editor's `dialog` state). */
export const REFERENCE_DIALOGS = [
  'tableOfFigures',
  'markEntry',
  'insertIndex',
  'markCitation',
  'insertToa',
  'convertNotes',
  'toc',
  'updateToc',
  'tocEntry',
] as const;
export type ReferenceDialogId = (typeof REFERENCE_DIALOGS)[number];

export function isReferenceDialog(d: string | null): d is ReferenceDialogId {
  return (REFERENCE_DIALOGS as readonly string[]).includes(d ?? '');
}

/** The selected text (first line) to start a mark dialog with. */
function useSelectedText(run: Run, onText: (t: string) => void) {
  useEffect(() => {
    let alive = true;
    void run({ cmd: 'copy' }).then((r) => {
      const text = r?.clip?.text?.split(/\r?\n/)[0]?.trim() ?? '';
      if (alive && text) onText(text);
    });
    return () => {
      alive = false;
    };
    // Seeds the form once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [run]);
}

function Buttons({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.dialogButton} onClick={onClose}>
        {t('refDialogs.cancel')}
      </button>
      {children}
    </>
  );
}

function Ok({ testId, onClick, label }: { testId: string; onClick: () => void; label?: string }) {
  const { t } = useTranslation();
  return (
    <button type="button" className={styles.dialogPrimary} data-testid={testId} onClick={onClick}>
      {label ?? t('refDialogs.ok')}
    </button>
  );
}

function Check({
  label,
  checked,
  onChange,
  testId,
  disabled,
}: {
  label: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  testId: string;
  disabled?: boolean;
}) {
  return (
    <label className={styles.field}>
      <input
        type="checkbox"
        data-testid={testId}
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{label}</span>
    </label>
  );
}

type EntryKind = 'page' | 'crossRef' | 'range';

/** Mark the selection as an index entry (or every occurrence of it). */
export function MarkEntryDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [main, setMain] = useState('');
  const [sub, setSub] = useState('');
  const [kind, setKind] = useState<EntryKind>('page');
  const [see, setSee] = useState(t('refDialogs.seeDefault'));
  const [bookmark, setBookmark] = useState('');
  const [bookmarks, setBookmarks] = useState<RefTarget[]>([]);
  const [bold, setBold] = useState(false);
  const [italic, setItalic] = useState(false);
  useSelectedText(run, setMain);
  useEffect(() => {
    let alive = true;
    void run({ cmd: 'crossReferenceTargets' }).then((r) => {
      const list = (r?.targets ?? []).filter((x) => x.kind === 'bookmark');
      if (!alive) return;
      setBookmarks(list);
      if (list[0]) setBookmark(list[0].id);
    });
    return () => {
      alive = false;
    };
  }, [run]);
  const mark = async (all: boolean) => {
    if (!main.trim()) return;
    onClose();
    await run({
      cmd: 'markIndexEntry',
      mark: {
        main: main.trim(),
        sub: sub.trim(),
        crossRef: kind === 'crossRef' ? see.trim() : '',
        bookmark: kind === 'range' ? bookmark : '',
        bold,
        italic,
      },
      all,
    });
  };
  const radio = (k: EntryKind, label: string) => (
    <label className={styles.field}>
      <input
        type="radio"
        name="entry-kind"
        data-testid={`entry-kind-${k}`}
        checked={kind === k}
        disabled={k === 'range' && bookmarks.length === 0}
        onChange={() => setKind(k)}
      />
      <span>{label}</span>
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(v) => !v && onClose()}
      title={t('refDialogs.markEntryTitle')}
      width={480}
      testId="mark-entry-dialog"
      footer={
        <Buttons onClose={onClose}>
          <Ok
            testId="mark-entry-all"
            label={t('refDialogs.markAll')}
            onClick={() => void mark(true)}
          />
          <Ok
            testId="mark-entry-ok"
            label={t('refDialogs.mark')}
            onClick={() => void mark(false)}
          />
        </Buttons>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('refDialogs.main')}</span>
          <input data-testid="entry-main" value={main} onChange={(e) => setMain(e.target.value)} />
        </label>
        <label className={styles.field}>
          <span>{t('refDialogs.sub')}</span>
          <input data-testid="entry-sub" value={sub} onChange={(e) => setSub(e.target.value)} />
        </label>
        {radio('page', t('refDialogs.currentPage'))}
        {radio('crossRef', t('refDialogs.crossRef'))}
        <label className={styles.field}>
          <span>{t('refDialogs.crossRef')}</span>
          <input
            data-testid="entry-see"
            value={see}
            disabled={kind !== 'crossRef'}
            onChange={(e) => setSee(e.target.value)}
          />
        </label>
        {radio('range', t('refDialogs.pageRange'))}
        <label className={styles.field}>
          <span>{t('refDialogs.bookmark')}</span>
          <select
            data-testid="entry-bookmark"
            value={bookmark}
            disabled={kind !== 'range'}
            onChange={(e) => setBookmark(e.target.value)}
          >
            {bookmarks.map((b) => (
              <option key={b.id} value={b.id}>
                {b.id}
              </option>
            ))}
          </select>
        </label>
        <Check label={t('refDialogs.bold')} checked={bold} testId="entry-bold" onChange={setBold} />
        <Check
          label={t('refDialogs.italic')}
          checked={italic}
          testId="entry-italic"
          onChange={setItalic}
        />
      </div>
    </Dialog>
  );
}

function CategorySelect({
  value,
  onChange,
  testId,
}: {
  value: number;
  onChange: (n: number) => void;
  testId: string;
}) {
  const { t } = useTranslation();
  const cats = Array.from({ length: 16 }, (_, i) => i + 1);
  return (
    <label className={styles.field}>
      <span>{t('refDialogs.category')}</span>
      <select data-testid={testId} value={value} onChange={(e) => onChange(Number(e.target.value))}>
        {cats.map((n) => (
          <option key={n} value={n}>
            {categoryName(t, n)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Mark the selection as a citation (or every mention of it). */
export function MarkCitationDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [long, setLong] = useState('');
  const [short, setShort] = useState('');
  const [category, setCategory] = useState(1);
  useSelectedText(run, (text) => {
    setLong(text);
    setShort(text);
  });
  const mark = async (all: boolean) => {
    if (!long.trim()) return;
    onClose();
    await run({
      cmd: 'markCitation',
      mark: { long: long.trim(), short: short.trim(), category },
      all,
    });
  };
  return (
    <Dialog
      open
      onOpenChange={(v) => !v && onClose()}
      title={t('refDialogs.markCitationTitle')}
      width={480}
      testId="mark-citation-dialog"
      footer={
        <Buttons onClose={onClose}>
          <Ok
            testId="mark-citation-all"
            label={t('refDialogs.markAll')}
            onClick={() => void mark(true)}
          />
          <Ok
            testId="mark-citation-ok"
            label={t('refDialogs.mark')}
            onClick={() => void mark(false)}
          />
        </Buttons>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('refDialogs.long')}</span>
          <input
            data-testid="citation-long"
            value={long}
            onChange={(e) => setLong(e.target.value)}
          />
        </label>
        <label className={styles.field}>
          <span>{t('refDialogs.short')}</span>
          <input
            data-testid="citation-short"
            value={short}
            onChange={(e) => setShort(e.target.value)}
          />
        </label>
        <CategorySelect value={category} onChange={setCategory} testId="citation-category" />
      </div>
    </Dialog>
  );
}

type Conversion = 'toEndnotes' | 'toFootnotes' | 'swap';

/** Convert footnotes ↔ endnotes, all or those in the selection. */
export function ConvertNotesDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<Conversion>('toEndnotes');
  const [selection, setSelection] = useState(false);
  const apply = async () => {
    onClose();
    await run({ cmd: 'convertNotes', mode, selection });
  };
  const radio = (m: Conversion, label: string) => (
    <label className={styles.field}>
      <input
        type="radio"
        name="convert-mode"
        data-testid={`convert-${m}`}
        checked={mode === m}
        onChange={() => setMode(m)}
      />
      <span>{label}</span>
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(v) => !v && onClose()}
      title={t('refDialogs.convertTitle')}
      width={460}
      testId="convert-notes-dialog"
      footer={
        <Buttons onClose={onClose}>
          <Ok testId="convert-ok" onClick={() => void apply()} />
        </Buttons>
      }
    >
      <div className={styles.formGrid}>
        {radio('toEndnotes', t('refDialogs.toEndnotes'))}
        {radio('toFootnotes', t('refDialogs.toFootnotes'))}
        {radio('swap', t('refDialogs.swap'))}
        <label className={styles.field}>
          <span>{t('refDialogs.scope')}</span>
          <select
            data-testid="convert-scope"
            value={selection ? 'selection' : 'all'}
            onChange={(e) => setSelection(e.target.value === 'selection')}
          >
            <option value="all">{t('refDialogs.scopeAll')}</option>
            <option value="selection">{t('refDialogs.scopeSelection')}</option>
          </select>
        </label>
      </div>
    </Dialog>
  );
}

/** The dialog `which` of this file. */
export function ReferenceDialog({
  which,
  run,
  language,
  onClose,
  onOpen,
  pickFile,
}: {
  which: ReferenceDialogId;
  run: Run;
  language: string;
  onClose: () => void;
  /** Go on to another of these dialogs. */
  onOpen: (which: ReferenceDialogId) => void;
  /** Choose a document for AutoMark…. */
  pickFile: () => Promise<{ name: string; base64: string } | null>;
}) {
  switch (which) {
    case 'tableOfFigures':
      return <TableOfFiguresDialog run={run} onClose={onClose} />;
    case 'markEntry':
      return <MarkEntryDialog run={run} onClose={onClose} />;
    case 'insertIndex':
      return (
        <IndexDialog
          run={run}
          language={language}
          onClose={onClose}
          onMark={() => onOpen('markEntry')}
          pickFile={pickFile}
        />
      );
    case 'markCitation':
      return <MarkCitationDialog run={run} onClose={onClose} />;
    case 'insertToa':
      return (
        <AuthoritiesDialog run={run} onClose={onClose} onMark={() => onOpen('markCitation')} />
      );
    case 'convertNotes':
      return <ConvertNotesDialog run={run} onClose={onClose} />;
    case 'toc':
      return <TocDialog run={run} onClose={onClose} />;
    case 'updateToc':
      return <UpdateTocDialog run={run} onClose={onClose} />;
    case 'tocEntry':
      return <TocEntryDialog run={run} onClose={onClose} />;
  }
}
