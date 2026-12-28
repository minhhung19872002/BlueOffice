/**
 * Review › Compare: two documents (either may be the open one) whose differences become tracked
 * changes, or two reviewers' copies whose changes are combined; and the pane that shows the two
 * source documents beside the result.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { CompareIgnored, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogField, DialogGroup } from '@blueoffice/ui';
import { useEffect, useId, useRef, useState } from 'react';
import own from './CompareDialog.module.css';

export type CompareMode = 'compare' | 'combine';

export interface CompareFile {
  name: string;
  bytes: Uint8Array;
}

/** One of the two documents: the open one or a file. */
export type CompareSide = 'open' | CompareFile;

export interface CompareRequest {
  mode: CompareMode;
  original: CompareSide;
  revised: CompareSide;
  /** Author of the changes a comparison finds. */
  author: string;
  /** Differences a comparison leaves alone. */
  ignore: CompareIgnored[];
  /** Marks changed characters instead of whole words. */
  characters: boolean;
  /** The result replaces the text of the open document; else it is a new document. */
  inPlace: boolean;
}

const KINDS: CompareIgnored[] = ['formatting', 'case', 'whiteSpace', 'tables'];

/** The document the result starts from: the revised one of a comparison, the first of a merge. */
export const baseOf = (r: Pick<CompareRequest, 'mode' | 'original' | 'revised'>): CompareSide =>
  r.mode === 'compare' ? r.revised : r.original;

export function CompareDialog({
  mode,
  openName,
  author,
  pickFile,
  recent = [],
  onApply,
  onClose,
}: {
  mode: CompareMode;
  /** Name of the open document. */
  openName: string;
  author: string;
  pickFile: () => Promise<CompareFile | null>;
  /** Documents opened before, read when one is chosen. */
  recent?: { name: string; read: () => Promise<CompareFile | null> }[];
  onApply: (r: CompareRequest) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [files, setFiles] = useState<CompareFile[]>([]);
  // The open document is the later one of a comparison, the first of a merge.
  const [original, setOriginal] = useState<CompareSide | null>(mode === 'combine' ? 'open' : null);
  const [revised, setRevised] = useState<CompareSide | null>(mode === 'compare' ? 'open' : null);
  const [label, setLabel] = useState(author);
  const [inPlace, setInPlace] = useState(true);
  const [ignore, setIgnore] = useState<CompareIgnored[]>([]);
  const [characters, setCharacters] = useState(false);
  const base = mode === 'compare' ? revised : original;
  const canReplace = base === 'open';
  const take = (f: CompareFile, set: (s: CompareSide) => void) => {
    setFiles((all) => [...all, f]);
    set(f);
  };
  const side = (
    id: 'original' | 'revised',
    value: CompareSide | null,
    set: (s: CompareSide | null) => void,
  ) => {
    const at = value === null ? '' : value === 'open' ? 'open' : String(files.indexOf(value));
    return (
      <div className={own.side}>
        <DialogField text={t(`compareDocs.${id}`)} above>
          <select
            data-testid={`compare-${id}`}
            data-autofocus={value === null || undefined}
            value={at}
            onChange={(e) => {
              const v = e.target.value;
              if (v.startsWith('recent')) {
                void recent[Number(v.slice(6))]?.read().then((f) => f && take(f, set));
              } else set(v === '' ? null : v === 'open' ? 'open' : files[Number(v)]!);
            }}
          >
            <option value="">{t('compareDocs.choose')}</option>
            <option value="open">{t('compareDocs.open', { name: openName })}</option>
            {files.map((f, i) => (
              <option key={i} value={i}>
                {f.name}
              </option>
            ))}
            {recent.map((r, i) => (
              <option key={`recent${i}`} value={`recent${i}`}>
                {r.name}
              </option>
            ))}
          </select>
        </DialogField>
        <DialogButton
          text={t(id === 'original' ? 'compareDocs.browseOriginal' : 'compareDocs.browseRevised')}
          testId={`compare-${id}-browse`}
          onClick={() => void pickFile().then((f) => f && take(f, set))}
        />
      </div>
    );
  };
  const ready = original !== null && revised !== null && original !== revised;
  return (
    <Dialog
      open
      dense
      width={520}
      title={t(`compareDocs.${mode}`)}
      testId="compare-dialog"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="compare-ok"
          okDisabled={!ready}
          onCancel={onClose}
          onOk={() => {
            if (!ready) return;
            onClose();
            onApply({
              mode,
              original,
              revised,
              author: label.trim(),
              ignore,
              characters,
              inPlace: inPlace && canReplace,
            });
          }}
        />
      }
    >
      <div className={own.sides}>
        {side('original', original, setOriginal)}
        <button
          type="button"
          className={own.swap}
          data-testid="compare-swap"
          aria-label={t('compareDocs.swap')}
          title={t('compareDocs.swap')}
          onClick={() => {
            setOriginal(revised);
            setRevised(original);
          }}
        >
          <span aria-hidden="true">⇄</span>
        </button>
        {side('revised', revised, setRevised)}
      </div>
      {mode === 'compare' && (
        <DialogField text={t('compareDocs.label')} width={150}>
          <input
            data-testid="compare-author"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
          />
        </DialogField>
      )}
      {mode === 'compare' && (
        <DialogGroup title={t('compareDocs.settings')}>
          <div className={own.kinds}>
            {KINDS.map((k) => (
              <DialogField key={k} text={t(`compareDocs.${k}`)} reverse>
                <input
                  type="checkbox"
                  data-testid={`compare-${k}`}
                  checked={!ignore.includes(k)}
                  onChange={(e) =>
                    setIgnore(e.target.checked ? ignore.filter((x) => x !== k) : [...ignore, k])
                  }
                />
              </DialogField>
            ))}
          </div>
        </DialogGroup>
      )}
      {mode === 'compare' && (
        <DialogGroup title={t('compareDocs.level')}>
          <div className={own.kinds}>
            {([true, false] as const).map((c) => (
              <DialogField
                key={String(c)}
                text={t(c ? 'compareDocs.characters' : 'compareDocs.words')}
                reverse
              >
                <input
                  type="radio"
                  name="compare-level"
                  data-testid={c ? 'compare-characters' : 'compare-words'}
                  checked={characters === c}
                  onChange={() => setCharacters(c)}
                />
              </DialogField>
            ))}
          </div>
        </DialogGroup>
      )}
      <DialogGroup title={t('compareDocs.showIn')}>
        <DialogField text={t('compareDocs.inOpen')} reverse>
          <input
            type="radio"
            name="compare-in"
            data-testid="compare-in-open"
            disabled={!canReplace}
            checked={inPlace && canReplace}
            onChange={() => setInPlace(true)}
          />
        </DialogField>
        <DialogField text={t('compareDocs.inNew')} reverse>
          <input
            type="radio"
            name="compare-in"
            data-testid="compare-in-new"
            checked={!(inPlace && canReplace)}
            onChange={() => setInPlace(false)}
          />
        </DialogField>
      </DialogGroup>
    </Dialog>
  );
}

export type ShownSources = 'original' | 'revised' | 'both';

interface SourcePage {
  pages: number;
  width: number;
  height: number;
  picture: string;
}

type Query = (cmd: EditCommand) => Promise<EditResult | null>;

/** Compare › Show Source Documents: the text before and after the changes. */
export function SourceDocumentsPane({
  shown,
  query,
  version,
}: {
  shown: ShownSources;
  query: Query;
  /** Changes when the document does: the pages are read again. */
  version: unknown;
}) {
  const { t } = useTranslation();
  const list = shown === 'both' ? (['original', 'revised'] as const) : ([shown] as const);
  return (
    <div className={own.sources} data-testid="source-documents">
      {list.map((id) => (
        <section key={id} aria-label={t(`compareDocs.${id}Title`)}>
          <h3>{t(`compareDocs.${id}Title`)}</h3>
          <SourcePages revised={id === 'revised'} query={query} version={version} />
        </section>
      ))}
    </div>
  );
}

function SourcePages({
  revised,
  query,
  version,
}: {
  revised: boolean;
  query: Query;
  version: unknown;
}) {
  const { t } = useTranslation();
  const [first, setFirst] = useState<SourcePage | null>(null);
  const read = useRef(query);
  useEffect(() => {
    read.current = query;
  });
  useEffect(() => {
    let live = true;
    // After a pause: the pages are laid out again for every change.
    const wait = setTimeout(() => {
      void read.current({ cmd: 'sourceDocument', revised, page: 0 }).then((r) => {
        if (live) setFirst(r?.sourceDocument ?? null);
      });
    }, 300);
    return () => {
      live = false;
      clearTimeout(wait);
    };
  }, [revised, version]);
  if (!first) return <p>{t('compareDocs.loading')}</p>;
  return (
    // A scrolled region is reached with the keyboard.
    <div className={own.pages} tabIndex={0} role="group" aria-label={t('compareDocs.pages')}>
      {Array.from({ length: first.pages }, (_, page) => (
        <SourcePageView
          key={page}
          page={page}
          size={first}
          revised={revised}
          query={query}
          version={first}
        />
      ))}
    </div>
  );
}

/** One page, read when it comes into view. */
function SourcePageView({
  page,
  size,
  revised,
  query,
  version,
}: {
  page: number;
  size: SourcePage;
  revised: boolean;
  query: Query;
  version: unknown;
}) {
  const { t } = useTranslation();
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const read = useRef(query);
  const [picture, setPicture] = useState<string | null>(page === 0 ? size.picture : null);
  useEffect(() => {
    read.current = query;
  });
  useEffect(() => {
    const el = box.current;
    if (!el || page === 0) return;
    let live = true;
    const load = () =>
      void read.current({ cmd: 'sourceDocument', revised, page }).then((r) => {
        if (live && r?.sourceDocument) setPicture(r.sourceDocument.picture);
      });
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      load();
    });
    seen.observe(el);
    return () => {
      live = false;
      seen.disconnect();
    };
  }, [page, revised, version]);
  const shown = page === 0 ? size.picture : picture;
  return (
    <div ref={box} className={own.page} style={{ aspectRatio: `${size.width} / ${size.height}` }}>
      {shown && (
        <img
          id={id}
          alt={t('compareDocs.page', { n: page + 1 })}
          src={`data:image/png;base64,${shown}`}
        />
      )}
    </div>
  );
}
