/**
 * Data ▸ Recent Sources and Existing Connections: the sources used on this device, and the
 * queries and linked workbooks of the open workbook.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { QueryListEntry, SheetHost } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import type { ExternalLinkInfo } from './links';
import { baseName } from './queryModel';
import { recentSources, type RecentSource } from './recentSources';
import styles from './SheetEditor.module.css';

interface Row {
  key: string;
  name: string;
  kind: string;
  where: string;
  open: () => void;
}

/** A list to pick one row from: a click selects, a double click or Open opens. */
function PickDialog({
  title,
  testId,
  rows,
  empty,
  onClose,
}: {
  title: string;
  testId: string;
  rows: Row[] | null;
  empty: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [picked, setPicked] = useState(0);
  const go = (r: Row | undefined) => {
    if (!r) return;
    onClose();
    r.open();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      width={560}
      testId={testId}
      footer={
        <>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid={`${testId}-open`}
            disabled={!rows?.[picked]}
            onClick={() => go(rows?.[picked])}
          >
            {t('sheetConnections.open')}
          </button>
        </>
      }
    >
      {rows?.length === 0 && <p className={styles.hint}>{empty}</p>}
      {rows && rows.length > 0 && (
        <table className={styles.nameTable}>
          <thead>
            <tr>
              <th>{t('sheetConnections.name')}</th>
              <th>{t('sheetConnections.kind')}</th>
              <th>{t('sheetConnections.where')}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => (
              <tr
                key={r.key}
                aria-selected={i === picked}
                className={i === picked ? styles.nameRowPicked : undefined}
                onClick={() => setPicked(i)}
                onDoubleClick={() => go(r)}
              >
                <td>
                  <button
                    type="button"
                    className={styles.linkButton}
                    onFocus={() => setPicked(i)}
                    onClick={() => setPicked(i)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        go(r);
                      }
                    }}
                  >
                    {r.name}
                  </button>
                </td>
                <td>{r.kind}</td>
                <td>{r.where}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Dialog>
  );
}

export function RecentSourcesDialog({
  onOpen,
  onClose,
}: {
  onOpen: (s: RecentSource) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [list] = useState(recentSources);
  return (
    <PickDialog
      title={t('sheetConnections.recentTitle')}
      testId="recent-sources"
      empty={t('sheetConnections.noRecent')}
      onClose={onClose}
      rows={list.map((s) => ({
        key: `${s.kind}:${s.key}`,
        name: baseName(s.key) || s.key,
        kind: t(`sheetConnections.kinds.${s.kind}`),
        where: s.key,
        open: () => onOpen(s),
      }))}
    />
  );
}

export function ConnectionsDialog({
  host,
  onQuery,
  onLinks,
  onClose,
}: {
  host: SheetHost;
  onQuery: (q: QueryListEntry) => void;
  onLinks: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<{ queries: QueryListEntry[]; links: ExternalLinkInfo[] } | null>(
    null,
  );
  useEffect(() => {
    let live = true;
    Promise.all([
      host.exec<{ queries: QueryListEntry[] }>({ cmd: 'queryList' }).catch(() => null),
      host.exec<{ links: ExternalLinkInfo[] }>({ cmd: 'externalLinks' }).catch(() => null),
    ])
      .then(([q, l]) => {
        if (live) setRows({ queries: q?.queries ?? [], links: l?.links ?? [] });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host]);
  return (
    <PickDialog
      title={t('sheetConnections.title')}
      testId="connections"
      empty={t('sheetConnections.none')}
      onClose={onClose}
      rows={
        rows && [
          ...rows.queries.map((q) => ({
            key: `q:${q.name}`,
            name: q.name,
            kind: t('sheetConnections.query'),
            where:
              q.sheetName && q.table ? `${q.sheetName} ▸ ${q.table}` : t('sheetConnections.only'),
            open: () => onQuery(q),
          })),
          ...rows.links.map((l) => ({
            key: `l:${l.index}`,
            name: l.source,
            kind: t('sheetConnections.link'),
            where: l.target,
            open: onLinks,
          })),
        ]
      }
    />
  );
}
