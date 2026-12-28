import { useTranslation } from '@blueoffice/i18n';
import type { CiteInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { type ReactNode, useEffect, useState } from 'react';
import { BIBLIOGRAPHY_HEADINGS } from './CitationDialogs';
import { lcidOf, sourceLine } from './citations';
import styles from './PictureStyles.module.css';

/** Contents of Insert Citation ▾ and Bibliography ▾ on the References tab. */

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

function Entry({
  id,
  label,
  disabled,
  onPick,
}: {
  id: string;
  label: string;
  disabled?: boolean;
  onPick: () => void;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      data-testid={id}
      disabled={disabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
    >
      {label}
    </button>
  );
}

/**
 * The sources of the document, one click each; a source picked while the caret is in a citation
 * joins that citation. New sources and page numbers are left to the dialogs.
 */
export function CitationPanel({
  query,
  run,
  language,
  exec,
  close,
}: {
  /** Reads the sources; the document keeps no undo step. */
  query: Run;
  run: Run;
  language: string;
  exec: (id: string) => void;
  close: () => void;
}) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<CiteInfo | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'citeState' }).then((r) => {
      if (live && r?.cite) setInfo(r.cite);
    });
    return () => {
      live = false;
    };
    // Read once, when the menu opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const pick = (tag: string) => {
    close();
    const at = info?.citation;
    if (at?.items.some((i) => i.tag === tag)) return;
    void run(
      at
        ? { cmd: 'citeEdit', citation: { ...at, items: [...at.items, { tag }] } }
        : { cmd: 'citeInsert', citation: { items: [{ tag }], lcid: lcidOf(language) } },
    );
  };
  const go = (id: string) => () => {
    close();
    exec(id);
  };
  return (
    <div className={styles.rows} role="menu" aria-label={t('docRibbon.insertCitation')}>
      {info?.sources.length === 0 && <p className={styles.note}>{t('cite.noSources')}</p>}
      {!!info?.sources.length && (
        <div className={styles.sources}>
          {info.sources.map((s) => (
            <Entry
              key={s.tag}
              id="citation-source"
              label={s.placeholder ? t('cite.placeholderLine', { tag: s.tag }) : sourceLine(s)}
              onPick={() => pick(s.tag)}
            />
          ))}
        </div>
      )}
      <Entry
        id="citation-new-source"
        label={t('docRibbon.newSource')}
        onPick={go('references.newSource')}
      />
      <Entry
        id="citation-new-placeholder"
        label={t('docRibbon.newPlaceholder')}
        onPick={go('references.newPlaceholder')}
      />
      <Entry
        id="citation-more"
        label={t('docRibbon.moreCitations')}
        onPick={go('references.insertCitation')}
      />
    </div>
  );
}

/** The bibliography under one of the usual headings, without one, or under one's own. */
export function BibliographyPanel({
  run,
  language,
  exec,
  close,
  saved,
  canSave = false,
}: {
  run: Run;
  language: string;
  exec: (id: string) => void;
  close: () => void;
  /** One's own bibliographies. */
  saved?: ReactNode;
  /** Something is selected that can be saved. */
  canSave?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.rows} role="menu" aria-label={t('docRibbon.bibliography')}>
      {BIBLIOGRAPHY_HEADINGS.map((h) => (
        <Entry
          key={h}
          id={`bibliography-${h}`}
          label={h === 'none' ? t('docRibbon.bibliographyPlain') : t(`cite.headings.${h}`)}
          onPick={() => {
            close();
            void run({
              cmd: 'citeBibliography',
              heading: h === 'none' ? undefined : t(`cite.headings.${h}`),
              lcid: lcidOf(language),
            });
          }}
        />
      ))}
      {saved}
      <Entry
        id="bibliography-more"
        label={t('docRibbon.bibliographyMore')}
        onPick={() => {
          close();
          exec('references.insertBibliography');
        }}
      />
      <Entry
        id="bibliography-save"
        label={t('commands.references.saveBibliography')}
        disabled={!canSave}
        onPick={() => {
          close();
          exec('references.saveBibliography');
        }}
      />
    </div>
  );
}
