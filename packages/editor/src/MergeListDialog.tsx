/**
 * Mailings › Select Recipients › Type a New List, and the entries behind Edit Recipient List: a
 * table of records whose columns can be changed. The list is saved as a file, so that it can be
 * used again, and becomes the data source of the merge (ECMA-376 Part 1, §17.14).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeState } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import styles from './Editor.module.css';
import { Buttons } from './MergeDialogs';

/** `fields` and `rows` as a CSV file (RFC 4180, UTF-8 with a byte order mark). */
export function listCsv(fields: string[], rows: string[][]): Uint8Array {
  const cell = (v: string) => (/[",;\t\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  const text = [fields, ...rows].map((r) => r.map(cell).join(',')).join('\r\n');
  return new TextEncoder().encode(`\uFEFF${text}\r\n`);
}

/** The next cell after (`row`, `col`) that has `text`, round the end; `null` when none has. */
export function findCell(
  rows: string[][],
  text: string,
  [row, col]: [number, number],
): [number, number] | null {
  const want = text.trim().toLowerCase();
  const width = rows[0]?.length ?? 0;
  const count = rows.length * width;
  if (!want) return null;
  for (let i = 1; i <= count; i++) {
    const at = (row * width + col + i) % count;
    const [r, c] = [Math.floor(at / width), at % width];
    if (rows[r]?.[c]?.toLowerCase().includes(want)) return [r, c];
  }
  return null;
}

/** A field of the list and where it was before the columns were changed. */
type Column = { name: string; from: number | null };

function ColumnsDialog({
  fields,
  onOk,
  onClose,
}: {
  fields: string[];
  onOk: (columns: Column[]) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [cols, setCols] = useState<Column[]>(fields.map((name, from) => ({ name, from })));
  const [at, setAt] = useState(0);
  const [name, setName] = useState(fields[0] ?? '');
  const typed = name.trim();
  const taken = cols.some((c) => c.name.toLowerCase() === typed.toLowerCase());
  const pick = (i: number, list = cols) => {
    setAt(i);
    setName(list[i]?.name ?? '');
  };
  const move = (by: 1 | -1) => {
    const next = [...cols];
    const [c] = next.splice(at, 1);
    if (c) next.splice(at + by, 0, c);
    setCols(next);
    pick(at + by, next);
  };
  const button = (id: string, disabled: boolean, onClick: () => void) => (
    <button
      type="button"
      className={styles.dialogButton}
      data-testid={`merge-columns-${id}`}
      disabled={disabled}
      onClick={onClick}
    >
      {t(`mailMerge.list.${id}`)}
    </button>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('mailMerge.list.columnsTitle')}
      testId="merge-columns"
      width={420}
      footer={<Buttons onCancel={onClose} onOk={() => onOk(cols)} okTestId="merge-columns-ok" />}
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('mailMerge.list.fieldNames')}</span>
          <select
            size={10}
            data-testid="merge-columns-list"
            value={at}
            onChange={(e) => pick(Number(e.target.value))}
          >
            {cols.map((c, i) => (
              <option key={i} value={i}>
                {c.name}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('mailMerge.list.name')}</span>
          <input
            data-testid="merge-columns-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        {typed && taken && cols[at]?.name !== typed && <p>{t('mailMerge.list.duplicateName')}</p>}
        <div>
          {button('add', !typed || taken, () => {
            const next = [...cols];
            next.splice(at + 1, 0, { name: typed, from: null });
            setCols(next);
            pick(Math.min(at + 1, next.length - 1), next);
          })}
          {button('rename', !typed || taken, () =>
            setCols(cols.map((c, i) => (i === at ? { ...c, name: typed } : c))),
          )}
          {button('remove', cols.length < 2, () => {
            const next = cols.filter((_, i) => i !== at);
            setCols(next);
            pick(Math.min(at, next.length - 1), next);
          })}
          {button('up', at === 0, () => move(-1))}
          {button('down', at >= cols.length - 1, () => move(1))}
        </div>
      </div>
    </Dialog>
  );
}

export function MergeListDialog({
  merge,
  run,
  save,
  onLoaded,
  onClose,
}: {
  /** The list to edit; `null` starts a new one. */
  merge: MergeState | null;
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  /** Saves the list; resolves its name, `null` when cancelled. */
  save: (bytes: Uint8Array, name: string) => Promise<string | null>;
  onLoaded: (res: EditResult) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [fields, setFields] = useState<string[]>(
    () => merge?.fields ?? t('mailMerge.list.defaults').split('|'),
  );
  const [rows, setRows] = useState<string[][]>(() => (merge ? [] : [fields.map(() => '')]));
  const [at, setAt] = useState<[number, number]>([0, 0]);
  const [columns, setColumns] = useState(false);
  const [find, setFind] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const table = useRef<HTMLTableElement>(null);
  const wanted = useRef<[number, number] | null>(null);
  const count = merge?.count ?? 0;
  const editing = !!merge;
  useEffect(() => {
    if (!editing) return;
    void run({ cmd: 'mergeRecords', limit: count }).then((r) =>
      setRows(r?.mergeOut?.records?.rows.map((x) => x.values) ?? []),
    );
  }, [run, editing, count]);
  // The keyboard goes to a cell once it is there.
  useEffect(() => {
    if (!wanted.current) return;
    const [r, c] = wanted.current;
    wanted.current = null;
    table.current?.querySelector<HTMLInputElement>(`[data-cell="${r}-${c}"]`)?.focus();
  });
  const go = (cell: [number, number]) => {
    wanted.current = cell;
    setAt(cell);
  };
  const add = () => {
    setRows((x) => [...x, fields.map(() => '')]);
    go([rows.length, 0]);
  };
  const next = () => {
    const hit = findCell(rows, find ?? '', at);
    setMissing(!hit);
    if (hit) go(hit);
  };
  const ok = async () => {
    const kept = rows.filter((r) => r.some((v) => v.trim()));
    const suggested = merge?.name.replace(/\.[^.]+$/, '') ?? t('mailMerge.list.fileName');
    const saved = await save(listCsv(fields, kept), `${suggested}.csv`);
    // A new list lives in its file; the changes of a list are used even when they are not saved.
    if (saved === null && !merge) return;
    const name = saved?.split(/[\\/]/).pop() ?? merge?.name ?? suggested;
    let r = await run({ cmd: 'mergeTable', name, fields, rows: kept });
    if (r && !r.error && merge?.options) {
      const has = (k: { field: string }) => fields.includes(k.field);
      r = await run({
        cmd: 'mergeSetRecipients',
        options: {
          filter: merge.options.filter?.filter(has),
          sort: merge.options.sort?.filter(has),
          excluded: kept.length === count ? merge.options.excluded : [],
        },
      });
    }
    if (!r || r.error) {
      setError(r?.error ?? t('mailMerge.failed'));
      return;
    }
    onLoaded(r);
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t(merge ? 'mailMerge.list.titleEdit' : 'mailMerge.list.titleNew')}
      testId="merge-list"
      width={760}
      footer={
        <Buttons
          onCancel={onClose}
          onOk={() => void ok()}
          okTestId="merge-list-ok"
          okDisabled={!rows.some((r) => r.some((v) => v.trim()))}
        />
      }
    >
      <div className={styles.listForm}>
        <p>{t('mailMerge.list.hint')}</p>
        <div className={styles.listEntries}>
          <table ref={table} data-testid="merge-list-table">
            <thead>
              <tr>
                {fields.map((f) => (
                  <th key={f} scope="col">
                    {f}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row, r) => (
                <tr key={r} data-current={r === at[0]}>
                  {fields.map((f, c) => (
                    <td key={f}>
                      <input
                        aria-label={t('mailMerge.list.cell', { field: f, n: r + 1 })}
                        data-cell={`${r}-${c}`}
                        value={row[c] ?? ''}
                        onFocus={() => setAt([r, c])}
                        onChange={(e) => {
                          const v = e.target.value;
                          setRows((x) =>
                            x.map((o, i) =>
                              i === r ? fields.map((_, k) => (k === c ? v : (o[k] ?? ''))) : o,
                            ),
                          );
                        }}
                        onKeyDown={(e) => {
                          // Tab in the last cell starts the next entry.
                          const last = r === rows.length - 1 && c === fields.length - 1;
                          if (e.key === 'Tab' && !e.shiftKey && last && row.some((v) => v)) {
                            e.preventDefault();
                            add();
                          }
                        }}
                      />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className={styles.field}>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="merge-list-new"
            onClick={add}
          >
            {t('mailMerge.list.newEntry')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="merge-list-delete"
            disabled={rows.length === 0}
            onClick={() => {
              setRows((x) => x.filter((_, i) => i !== at[0]));
              setAt([Math.max(0, Math.min(at[0], rows.length - 2)), at[1]]);
            }}
          >
            {t('mailMerge.list.deleteEntry')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="merge-list-find"
            aria-expanded={find !== null}
            onClick={() => setFind(find === null ? '' : null)}
          >
            {t('mailMerge.list.find')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="merge-list-columns"
            onClick={() => setColumns(true)}
          >
            {t('mailMerge.list.columns')}
          </button>
        </div>
        {find !== null && (
          <div>
            <input
              aria-label={t('mailMerge.list.find')}
              data-testid="merge-list-find-text"
              value={find}
              onChange={(e) => setFind(e.target.value)}
            />
            <button
              type="button"
              className={styles.dialogButton}
              data-testid="merge-list-find-next"
              disabled={!find.trim()}
              onClick={next}
            >
              {t('mailMerge.list.findNext')}
            </button>
            {missing && <span role="status">{t('mailMerge.list.notFound')}</span>}
          </div>
        )}
        {error && <p role="alert">{error}</p>}
      </div>
      {columns && (
        <ColumnsDialog
          fields={fields}
          onClose={() => setColumns(false)}
          onOk={(cols) => {
            setRows(rows.map((r) => cols.map((c) => (c.from === null ? '' : (r[c.from] ?? '')))));
            setFields(cols.map((c) => c.name));
            setColumns(false);
          }}
        />
      )}
    </Dialog>
  );
}
