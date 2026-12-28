/**
 * BlueSheet tables (SHEET-TABLE-001, ECMA-376 Part 1, §18.5): the Table Design contextual tab
 * shown while the active cell is in a table — name and resize, convert to range, remove
 * duplicates, slicer, style options (header / totals rows, banded rows / columns, first / last
 * column, filter buttons), the style gallery (BlueSheet's own palette names), totals functions,
 * and the automatic behaviour (expansion, calculated columns) with a bar offering to undo it.
 * Every change is one undo step through the command bridge (`table*` commands).
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SheetCommand,
  SheetHost,
  SheetRange,
  TableInfo,
  TableList,
  TableStyleEntry,
  TableTotalFunction,
} from '@blueoffice/platform';
import { Dialog, StyleStrip } from '@blueoffice/ui';
import { Columns3 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useCellPreview } from './cellPreview';
import { parseA1, rangeA1, rangeOf, type Range } from './grid';
import styles from './SheetEditor.module.css';
import tstyles from './tableDesign.module.css';

type T = ReturnType<typeof useTranslation>['t'];

/** Style families and accent numbers of the gallery (same order as the engine's `tableStyles`). */
export const TABLE_STYLE_FAMILIES = ['Light', 'Medium', 'Dark'] as const;
export const TABLE_STYLE_NAMES: string[] = TABLE_STYLE_FAMILIES.flatMap((f) =>
  [1, 2, 3, 4, 5, 6, 7].map((n) => `TableStyle${f}${n}`),
);

/** Totals functions offered for a column (§18.18.86). */
export const TOTAL_FUNCTIONS: TableTotalFunction[] = [
  'none',
  'sum',
  'average',
  'count',
  'countNums',
  'max',
  'min',
  'stdDev',
  'var',
  'custom',
];

/** The tables of `sheet`, reloaded after every edit (`revision`). */
export function useTables(
  host: SheetHost | undefined,
  sheet: number,
  revision: number,
): TableList | null {
  const [list, setList] = useState<TableList | null>(null);
  useEffect(() => {
    if (!host) return;
    let live = true;
    host
      .exec<TableList>({ cmd: 'tables', sheet })
      .then((l) => {
        if (live) setList(l && Array.isArray(l.tables) ? l : null);
      })
      .catch(() => {
        if (live) setList(null);
      });
    return () => {
      live = false;
    };
  }, [host, sheet, revision]);
  return list;
}

/** The table containing (`row`, `col`). */
export function tableAt(list: TableList | null, row: number, col: number): TableInfo | null {
  return (
    list?.tables.find(
      (t) => row >= t.range.r0 && row <= t.range.r1 && col >= t.range.c0 && col <= t.range.c1,
    ) ?? null
  );
}

/** Translated gallery name of a style, e.g. "Vừa · Lam" for `TableStyleMedium2`. */
export function styleLabel(t: T, name: string | null): string {
  if (!name) return t('tableDesign.styleNone');
  const m = /^TableStyle(Light|Medium|Dark)(\d+)$/.exec(name);
  if (!m) return name;
  const family = t(`tableDesign.family${m[1]}`);
  const accent = t(`tableDesign.accent${((Number(m[2]) - 1) % 7) + 1}`);
  return t('tableDesign.styleName', { family, accent });
}

/** A range `A1:B2` of the current sheet; `null` when invalid. */
export function parseTableRange(text: string): SheetRange | null {
  const sel = parseA1(text.trim().replace(/\$/g, ''));
  return sel ? rangeOf(sel) : null;
}

type Add<S> = (
  id: string,
  run: (s: S) => Promise<unknown>,
  extra?: Partial<{
    isEnabled: (s: S) => boolean;
    isChecked: (s: S) => boolean;
  }>,
) => void;

/** What the table commands read from the editor state. */
export interface TableState {
  sheet: number;
  hasWorkbook: boolean;
  /** Table of the active cell. */
  table: TableInfo | null;
  /** Automatic behaviour options (from `tables`). */
  tableAuto: { autoExpand: boolean; autoCalc: boolean } | null;
  selection: { active: { row: number; col: number } };
}

/** Registers the Table Design commands (`tableDesign.*`). */
export function registerTableCommands<S extends TableState>(
  add: Add<S>,
  deps: {
    exec: (cmd: SheetCommand) => Promise<unknown>;
    /** Localized label of a new totals row. */
    totalLabel: () => string;
    openRename: () => void;
    openResize: () => void;
    openAltText: () => void;
    openTotals: () => void;
    /** Remove Duplicates over the table range. */
    openDedupe: (range: SheetRange) => void;
    /** The columns to make slicers for. */
    openSlicers: (table: TableInfo) => void;
    /** Asks before a step that takes the table (or its query) away. */
    confirm: (what: 'convert' | 'unlink', run: () => unknown) => void;
  },
): void {
  const on = (s: S) => s.hasWorkbook && s.table !== null;
  const update =
    (patch: (t: TableInfo) => Record<string, unknown>) =>
    async (s: S): Promise<unknown> => {
      const t = s.table;
      if (!t) return null;
      return deps.exec({
        cmd: 'tableUpdate',
        sheet: s.sheet,
        table: t.index,
        ...patch(t),
      } as SheetCommand);
    };
  add('tableDesign.rename', async () => deps.openRename(), { isEnabled: on });
  add('tableDesign.resize', async () => deps.openResize(), { isEnabled: on });
  add('tableDesign.altText', async () => deps.openAltText(), { isEnabled: on });
  add(
    'tableDesign.convert',
    async (s) => {
      const table = s.table?.index;
      if (table !== undefined)
        deps.confirm('convert', () => deps.exec({ cmd: 'tableConvert', sheet: s.sheet, table }));
    },
    { isEnabled: on },
  );
  add(
    'tableDesign.removeDuplicates',
    async (s) => {
      if (s.table) deps.openDedupe(s.table.range);
    },
    { isEnabled: on },
  );
  add(
    'tableDesign.slicer',
    async (s) => {
      if (s.table) deps.openSlicers(s.table);
    },
    { isEnabled: (s) => on(s) && !!s.table?.headerRow },
  );
  add('tableDesign.totals', async () => deps.openTotals(), {
    isEnabled: (s) => on(s) && !!s.table?.totalsRow,
  });
  const flags = [
    ['headerRow', 'headerRow'],
    ['totalsRow', 'totalsRow'],
    ['bandedRows', 'bandedRows'],
    ['bandedColumns', 'bandedColumns'],
    ['firstColumn', 'firstColumn'],
    ['lastColumn', 'lastColumn'],
    ['filterButton', 'filterButton'],
  ] as const;
  for (const [id, key] of flags) {
    add(
      `tableDesign.${id}`,
      update((t) => ({
        [key]: !t[key],
        ...(key === 'totalsRow' && !t.totalsRow ? { totalsLabel: deps.totalLabel() } : {}),
      })),
      {
        isEnabled: (s) => on(s) && (key !== 'filterButton' || !!s.table?.headerRow),
        isChecked: (s) => s.table?.[key] === true,
        ...(key === 'totalsRow' ? { shortcut: 'Ctrl+Shift+T' } : {}),
      },
    );
  }
  add(
    'tableDesign.styleNone',
    update(() => ({ style: '' })),
    {
      isEnabled: on,
      isChecked: (s) => s.table !== null && s.table.style === null,
    },
  );
  for (const name of TABLE_STYLE_NAMES) {
    add(
      `tableDesign.style.${name}`,
      update(() => ({ style: name })),
      {
        isEnabled: on,
        isChecked: (s) => s.table?.style === name,
      },
    );
  }
  add(
    'tableDesign.autoExpand',
    (s) => deps.exec({ cmd: 'tableOptions', autoExpand: !(s.tableAuto?.autoExpand ?? true) }),
    { isEnabled: (s) => s.hasWorkbook, isChecked: (s) => s.tableAuto?.autoExpand ?? true },
  );
  add(
    'tableDesign.autoCalc',
    (s) => deps.exec({ cmd: 'tableOptions', autoCalc: !(s.tableAuto?.autoCalc ?? true) }),
    { isEnabled: (s) => s.hasWorkbook, isChecked: (s) => s.tableAuto?.autoCalc ?? true },
  );
}

/** The command that gives the table a style (empty: none), for the live preview. */
export type StylePreview = (name: string) => SheetCommand | null;

/** The swatches of the style gallery, one per style (Table Styles, Format as Table ▾). */
export function TableStyleGrid({
  load,
  current,
  onPick,
  onNone,
  kind = 'table',
  nameOf,
  preview,
}: {
  /** Loads the gallery (`tableStyles`, `pivotStyles`). */
  load: () => Promise<TableStyleEntry[]>;
  /** The table's style (`null`: none, `undefined`: not in a table). */
  current?: string | null;
  onPick: (name: string) => void;
  /** Offers "None". */
  onNone?: () => void;
  /** Prefix of the test ids. */
  kind?: 'table' | 'pivot';
  /** Shown name of a style (default: the table style's). */
  nameOf?: (name: string) => string;
  preview?: StylePreview;
}) {
  const { t } = useTranslation();
  const live = useCellPreview();
  const [entries, setEntries] = useState<TableStyleEntry[] | null>(null);
  useEffect(() => {
    let live = true;
    load()
      .then((e) => {
        if (live) setEntries(Array.isArray(e) ? e : []);
      })
      .catch(() => {
        if (live) setEntries([]);
      });
    return () => {
      live = false;
    };
  }, [load]);
  const family = (f: string) => (entries ?? []).filter((e) => e.family === f.toLowerCase());
  const swatch = (e: TableStyleEntry) => {
    const label = nameOf ? nameOf(e.name) : styleLabel(t, e.name);
    return (
      <button
        key={e.name}
        type="button"
        className={current === e.name ? tstyles.swatchOn : tstyles.swatch}
        title={label}
        aria-label={label}
        data-testid={`${kind}-style-${e.name}`}
        // The grid keeps the keyboard.
        onMouseDown={(ev) => ev.preventDefault()}
        onClick={() => onPick(e.name)}
        {...live(preview?.(e.name))}
      >
        <Swatch entry={e} />
      </button>
    );
  };
  return (
    <div className={tstyles.galleryPane} data-testid={`${kind}-style-gallery`}>
      {entries === null && <p className={styles.hint}>{t('tableDesign.loading')}</p>}
      {TABLE_STYLE_FAMILIES.map((f) => {
        const list = family(f);
        if (list.length === 0) return null;
        return (
          <section key={f} aria-label={t(`tableDesign.family${f}`)}>
            <div className={tstyles.galleryHead} aria-hidden="true">
              {t(`tableDesign.family${f}`)}
            </div>
            <div className={tstyles.gallery}>{list.map(swatch)}</div>
          </section>
        );
      })}
      {onNone && (
        <button
          type="button"
          className={tstyles.galleryNone}
          aria-pressed={current === null}
          data-testid="table-style-none"
          onMouseDown={(e) => e.preventDefault()}
          onClick={onNone}
          {...live(preview?.(''))}
        >
          {t('tableDesign.styleNone')}
        </button>
      )}
    </div>
  );
}

/** Styles shown on the ribbon itself, as many as the desktop spreadsheet at 1600 px. */
const STRIP = 7;

/** The style gallery of a contextual tab: a strip of previews, the arrow opening them all. */
export function TableStyleGallery({
  load,
  current,
  onPick,
  onNone,
  kind = 'table',
  nameOf,
  preview,
  label,
}: {
  load: () => Promise<TableStyleEntry[]>;
  current: string | null;
  onPick: (name: string) => void;
  onNone?: () => void;
  kind?: 'table' | 'pivot';
  /** Shown name of a style (default: the table style's). */
  nameOf?: (name: string) => string;
  preview?: StylePreview;
  /** Name of the gallery. */
  label: string;
}) {
  const { t } = useTranslation();
  const live = useCellPreview();
  const [entries, setEntries] = useState<TableStyleEntry[]>([]);
  useEffect(() => {
    let live = true;
    load()
      .then((e) => {
        if (live && Array.isArray(e)) setEntries(e);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [load]);
  return (
    <StyleStrip
      label={label}
      choices={entries.map((e) => ({
        id: e.name,
        label: nameOf ? nameOf(e.name) : styleLabel(t, e.name),
        preview: <Swatch entry={e} />,
      }))}
      current={current}
      count={STRIP}
      lead={1}
      onPick={onPick}
      hover={(name) => live(preview?.(name))}
      testId={`${kind}-styles`}
    >
      {(close) => (
        <TableStyleGrid
          load={load}
          current={current}
          kind={kind}
          nameOf={nameOf}
          preview={preview}
          onPick={(name) => {
            close();
            onPick(name);
          }}
          onNone={
            onNone &&
            (() => {
              close();
              onNone();
            })
          }
        />
      )}
    </StyleStrip>
  );
}

/** A small picture of a style: header row, two banded rows, totals row. */
function Swatch({ entry }: { entry: TableStyleEntry }) {
  const hex = (c: string | null) => (c ? `#${c}` : 'transparent');
  if (entry.rows)
    return (
      <span className={`${tstyles.preview} ${tstyles.lined}`} aria-hidden="true">
        {entry.rows.map((r, i) => (
          <span
            key={i}
            style={{
              background: hex(r.fill),
              color: r.font ? `#${r.font}` : undefined,
              borderTopColor: hex(r.top),
              borderBottomColor: hex(r.bottom),
            }}
          />
        ))}
      </span>
    );
  return (
    <span className={tstyles.preview} aria-hidden="true">
      <span
        style={{
          background: hex(entry.header),
          color: entry.headerFont ? `#${entry.headerFont}` : undefined,
        }}
      />
      <span style={{ background: hex(entry.stripe) }} />
      <span />
      <span style={{ background: hex(entry.stripe) }} />
      <span style={{ background: hex(entry.totals) }} />
    </span>
  );
}

/** Table Design › Rename. */
export function TableNameDialog({
  sheet,
  table,
  exec,
  onClose,
}: {
  sheet: number;
  table: TableInfo;
  /** Runs a command; resolves to `null` when it failed. */
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(table.name);
  const [error, setError] = useState<string | null>(null);
  const ok = async () => {
    if (!/^[\p{L}_\\][\p{L}\p{N}_.]*$/u.test(name.trim())) {
      setError(t('tableDesign.invalidName'));
      return;
    }
    const r = await exec({ cmd: 'tableUpdate', sheet, table: table.index, name: name.trim() });
    if (r !== null) onClose();
    else setError(t('tableDesign.invalidName'));
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tableDesign.renameTitle')}
      testId="table-rename"
      width={360}
      footer={<Footer t={t} onCancel={onClose} onOk={() => void ok()} testId="table-rename-ok" />}
    >
      <div className={styles.form}>
        <label>
          {t('tableDesign.name')}
          <input
            data-testid="table-rename-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <p className={styles.hint}>{t('tableDesign.nameHint')}</p>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** Table › Alternative Text ([MS-XLSX] `x14:table`): what the table is about. */
export function TableAltTextDialog({
  sheet,
  table,
  exec,
  onClose,
}: {
  sheet: number;
  table: TableInfo;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [altTitle, setTitle] = useState(table.altTitle ?? '');
  const [altText, setText] = useState(table.altText ?? '');
  const ok = async () => {
    const r = await exec({ cmd: 'tableUpdate', sheet, table: table.index, altTitle, altText });
    if (r !== null) onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tableDesign.altTitle')}
      testId="table-alt"
      width={380}
      footer={<Footer t={t} onCancel={onClose} onOk={() => void ok()} testId="table-alt-ok" />}
    >
      <div className={styles.form}>
        <label>
          {t('tableDesign.altName')}
          <input
            data-testid="table-alt-title"
            value={altTitle}
            onChange={(e) => setTitle(e.target.value)}
          />
        </label>
        <label>
          {t('tableDesign.altText')}
          <textarea
            rows={4}
            data-testid="table-alt-text"
            value={altText}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <p className={styles.hint}>{t('tableDesign.altHint')}</p>
      </div>
    </Dialog>
  );
}

/** Table Design › Resize. */
export function TableResizeDialog({
  sheet,
  table,
  exec,
  onClose,
}: {
  sheet: number;
  table: TableInfo;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(rangeA1(table.range as Range));
  const [error, setError] = useState<string | null>(null);
  const ok = async () => {
    const r = parseTableRange(text);
    if (!r || r.r0 !== table.range.r0) {
      setError(t('tableDesign.resizeInvalid'));
      return;
    }
    const res = await exec({ cmd: 'tableResize', sheet, table: table.index, range: r });
    if (res !== null) onClose();
    else setError(t('tableDesign.resizeInvalid'));
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tableDesign.resizeTitle')}
      testId="table-resize"
      width={360}
      footer={<Footer t={t} onCancel={onClose} onOk={() => void ok()} testId="table-resize-ok" />}
    >
      <div className={styles.form}>
        <label>
          {t('tableDesign.resizeRange')}
          <input
            data-testid="table-resize-input"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <p className={styles.hint}>{t('tableDesign.resizeHint')}</p>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** The commands that apply the totals chosen in the dialog (unchanged columns left out). */
export function totalsCommands(
  sheet: number,
  table: TableInfo,
  choice: { function: TableTotalFunction; formula: string }[],
): SheetCommand[] {
  const out: SheetCommand[] = [];
  table.columns.forEach((c, i) => {
    const ch = choice[i];
    if (!ch) return;
    const formula = ch.formula.trim().replace(/^=/, '');
    const same =
      ch.function === c.totalsFunction &&
      (ch.function !== 'custom' || formula === (c.totalsFormula ?? ''));
    if (same) return;
    out.push({
      cmd: 'tableTotal',
      sheet,
      table: table.index,
      column: i,
      function: ch.function,
      ...(ch.function === 'custom' ? { formula } : {}),
    });
  });
  return out;
}

/** Table Design › Totals: the function of each column's total. */
export function TableTotalsDialog({
  sheet,
  table,
  exec,
  onClose,
}: {
  sheet: number;
  table: TableInfo;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [choice, setChoice] = useState(
    table.columns.map((c) => ({ function: c.totalsFunction, formula: c.totalsFormula ?? '' })),
  );
  const [error, setError] = useState<string | null>(null);
  const ok = async () => {
    if (choice.some((c) => c.function === 'custom' && !c.formula.trim())) {
      setError(t('tableDesign.formulaMissing'));
      return;
    }
    const cmds = totalsCommands(sheet, table, choice);
    if (cmds.length === 0) {
      onClose();
      return;
    }
    const r = await exec(cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds });
    if (r !== null) onClose();
    else setError(t('tableDesign.formulaInvalid'));
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tableDesign.totalsTitle')}
      testId="table-totals"
      width={460}
      footer={<Footer t={t} onCancel={onClose} onOk={() => void ok()} testId="table-totals-ok" />}
    >
      <div className={tstyles.totals}>
        {table.columns.map((c, i) => (
          <div key={c.name} className={tstyles.totalRow}>
            <span className={tstyles.colName}>{c.name}</span>
            <select
              aria-label={t('tableDesign.totalFor', { name: c.name })}
              data-testid={`table-total-${i}`}
              value={choice[i]?.function ?? 'none'}
              onChange={(e) => {
                const f = e.target.value as TableTotalFunction;
                setChoice((p) => p.map((x, j) => (j === i ? { ...x, function: f } : x)));
              }}
            >
              {TOTAL_FUNCTIONS.map((f) => (
                <option key={f} value={f}>
                  {t(`tableDesign.fn.${f}`)}
                </option>
              ))}
            </select>
            {choice[i]?.function === 'custom' && (
              <input
                aria-label={t('tableDesign.customFormula')}
                data-testid={`table-total-formula-${i}`}
                value={choice[i]?.formula ?? ''}
                placeholder="=SUM(…)"
                onChange={(e) => {
                  const v = e.target.value;
                  setChoice((p) => p.map((x, j) => (j === i ? { ...x, formula: v } : x)));
                }}
              />
            )}
          </div>
        ))}
        <p className={styles.hint}>{t('tableDesign.totalsHint')}</p>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

function Footer({
  t,
  onCancel,
  onOk,
  testId,
}: {
  t: T;
  onCancel: () => void;
  onOk: () => void;
  testId: string;
}) {
  return (
    <>
      <button type="button" className={styles.btn} onClick={onCancel}>
        {t('tableDesign.cancel')}
      </button>
      <button type="button" className={styles.btnPrimary} data-testid={testId} onClick={onOk}>
        {t('tableDesign.ok')}
      </button>
    </>
  );
}

/**
 * The bar shown after typing expanded a table or filled a calculated column: undo just that
 * (it is its own undo step) or stop doing it automatically.
 */
export function TableAutoBar({
  last,
  run,
}: {
  last: TableList['lastAuto'];
  /** Runs a command id (`edit.undo`, `tableDesign.autoExpand`, `tableDesign.autoCalc`). */
  run: (id: string) => void;
}) {
  const { t } = useTranslation();
  const [hidden, setHidden] = useState<number | null>(null);
  if (!last || hidden === last.seq) return null;
  const expand = last.kind === 'expand';
  return (
    <div className={tstyles.autoBar} role="status" data-testid="table-auto-bar">
      <Columns3 size={14} aria-hidden="true" />
      <span>{t(expand ? 'tableDesign.autoExpanded' : 'tableDesign.autoFilled')}</span>
      <button
        type="button"
        className={styles.btn}
        data-testid="table-auto-undo"
        onClick={() => {
          setHidden(last.seq);
          run('edit.undo');
        }}
      >
        {t(expand ? 'tableDesign.undoExpand' : 'tableDesign.undoFill')}
      </button>
      <button
        type="button"
        className={styles.btn}
        data-testid="table-auto-stop"
        onClick={() => {
          setHidden(last.seq);
          run(expand ? 'tableDesign.autoExpand' : 'tableDesign.autoCalc');
        }}
      >
        {t(expand ? 'tableDesign.stopExpand' : 'tableDesign.stopFill')}
      </button>
      <button
        type="button"
        className={tstyles.close}
        aria-label={t('tableDesign.dismiss')}
        onClick={() => setHidden(last.seq)}
      >
        ×
      </button>
    </div>
  );
}
