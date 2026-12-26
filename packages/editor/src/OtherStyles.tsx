/**
 * Table styles and list styles of the document in the Styles pane (DOC-STYLE-001): each opens
 * its own Modify dialog; a list style can be given to the selected paragraphs.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, OrganizerStyle, TablePartSpec } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { ListFromCaret } from './ListFromCaret';
import styles from './StylesPane.module.css';
import { TableStyleDialog } from './TableStyleDialog';

type Send = (cmd: EditCommand) => Promise<EditResult | null>;
type Open =
  | { kind: 'table'; style: OrganizerStyle; parts: TablePartSpec[]; error: string | null }
  | { kind: 'list'; style: OrganizerStyle }
  | { kind: 'newList' };

export function OtherStyles({
  run,
  query,
  refreshKey,
}: {
  run: Send;
  query: Send;
  refreshKey: string;
}) {
  const { t } = useTranslation();
  const [list, setList] = useState<OrganizerStyle[]>([]);
  const [open, setOpen] = useState<Open | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'styleInspector' }).then((r) => {
      if (live) setList(r?.styleMgr?.others ?? []);
    });
    return () => {
      live = false;
    };
  }, [query, refreshKey, tick]);
  const close = () => {
    setOpen(null);
    setTick((n) => n + 1);
  };
  const modify = async (s: OrganizerStyle) => {
    if (s.type === 'numbering') return setOpen({ kind: 'list', style: s });
    const r = await query({ cmd: 'tableStyleParts', id: s.id });
    const parts = r?.styleMgr?.tableParts;
    if (parts) setOpen({ kind: 'table', style: s, parts, error: null });
  };
  return (
    <section aria-label={t('taskPane.styles.others')} data-testid="styles-others">
      <div className={styles.tools}>
        <strong>{t('taskPane.styles.others')}</strong>
        <button
          type="button"
          className={styles.action}
          data-testid="styles-new-list"
          onClick={() => setOpen({ kind: 'newList' })}
        >
          {t('taskPane.styles.newListStyle')}
        </button>
      </div>
      {list.length > 0 && (
        <ul className={styles.list} aria-label={t('taskPane.styles.others')}>
          {list.map((s) => (
            <li key={s.id} className={styles.row}>
              <button
                type="button"
                className={styles.item}
                data-testid="other-style"
                data-style-id={s.id}
                title={t(
                  s.type === 'numbering'
                    ? 'taskPane.styles.applyList'
                    : 'taskPane.styles.modifyTable',
                )}
                onClick={() =>
                  s.type === 'numbering'
                    ? void run({ cmd: 'applyListStyle', id: s.id })
                    : void modify(s)
                }
              >
                <span className={styles.name}>{s.name}</span>
                <span className={styles.kind}>
                  {t(
                    s.type === 'numbering'
                      ? 'taskPane.styles.listKind'
                      : 'taskPane.styles.tableKind',
                  )}
                </span>
              </button>
              <button
                type="button"
                className={styles.more}
                aria-label={t('taskPane.styles.modifyNamed', { name: s.name })}
                title={t('taskPane.styles.modifyNamed', { name: s.name })}
                data-testid="other-style-modify"
                data-style-id={s.id}
                onClick={() => void modify(s)}
              >
                ✎
              </button>
            </li>
          ))}
        </ul>
      )}
      {open?.kind === 'table' && (
        <TableStyleDialog
          name={open.style.name}
          initial={open.parts}
          error={open.error}
          onCancel={close}
          onOk={(parts) => {
            if (!parts.length) return close();
            void run({ cmd: 'tableStyleModify', id: open.style.id, parts }).then((r) =>
              r?.error ? setOpen({ ...open, error: r.error }) : close(),
            );
          }}
        />
      )}
      {open?.kind === 'list' && (
        <ListFromCaret query={query} run={run} style={open.style.id} onClose={close} />
      )}
      {open?.kind === 'newList' && (
        <ListFromCaret query={query} run={run} newStyle onClose={close} />
      )}
    </section>
  );
}
