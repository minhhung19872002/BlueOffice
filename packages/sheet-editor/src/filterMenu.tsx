/**
 * Menu of an AutoFilter button: sort, the filters that fit what the column holds (text, numbers
 * or dates), by colour or icon, and the list of values; with the dialogs for own conditions and
 * for the highest or lowest items.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  FilterSpec,
  SheetCommand,
  SheetHost,
  SheetIcon,
  SheetRange,
  SortKeySpec,
} from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogField, DialogGroup } from '@blueoffice/ui';
import { useEffect, useMemo, useState } from 'react';
import { Popover } from './dialogs';
import { FlyMenu, type FlyCommand, type FlyLine } from './flyMenu';
import css from './sheetDialogs.module.css';
import styles from './SheetEditor.module.css';
import { iconLabel, PERIOD_FILTERS } from './sortFilter';

type ColumnType = 'text' | 'number' | 'date';
type Dates = { year: number; checked: boolean; months: { month: number; checked: boolean }[] }[];
type Top = { top: boolean; percent: boolean; val: number };
interface Condition {
  operator: string;
  value: string;
}
interface Custom {
  and: boolean;
  conditions: Condition[];
}
interface ColumnInfo {
  values: { text: string; checked: boolean }[];
  dates?: Dates;
  type?: ColumnType;
  custom?: Custom | null;
  dynamic?: string | null;
  colors?: { cell: string[]; font: string[] };
  icons?: SheetIcon[];
  top10?: Top | null;
}

/** Conditions of the side menu. */
const MENU: Record<ColumnType, readonly string[]> = {
  text: ['equal', 'notEqual', '-', 'beginsWith', 'endsWith', '-', 'contains', 'notContains'],
  number: [
    'equal',
    'notEqual',
    '-',
    'greaterThan',
    'greaterThanOrEqual',
    'lessThan',
    'lessThanOrEqual',
    'between',
  ],
  date: ['equal', 'before', 'after', 'between'],
};
const DATES: readonly (readonly string[])[] = [
  ['tomorrow', 'today', 'yesterday'],
  ['nextWeek', 'thisWeek', 'lastWeek'],
  ['nextMonth', 'thisMonth', 'lastMonth'],
  ['nextQuarter', 'thisQuarter', 'lastQuarter'],
  ['nextYear', 'thisYear', 'lastYear', 'yearToDate'],
];
const OPERATORS = [
  'equal',
  'notEqual',
  'greaterThan',
  'greaterThanOrEqual',
  'lessThan',
  'lessThanOrEqual',
  'beginsWith',
  'endsWith',
  'contains',
  'notContains',
] as const;

/** The conditions a menu entry starts the dialog with. */
export function startConditions(entry: string): Custom {
  const first = { before: 'lessThan', after: 'greaterThan', between: 'greaterThanOrEqual' }[entry];
  return {
    and: true,
    conditions: [
      { operator: first ?? entry, value: '' },
      ...(entry === 'between' ? [{ operator: 'lessThanOrEqual', value: '' }] : []),
    ],
  };
}

/** Two conditions joined with And / Or. */
export function CustomFilterDialog({
  start,
  values,
  onClose,
  onOk,
}: {
  start: Custom;
  /** Offered while typing. */
  values: readonly string[];
  onClose: () => void;
  onOk: (f: FilterSpec) => void;
}) {
  const { t } = useTranslation();
  const [and, setAnd] = useState(start.and);
  const [rows, setRows] = useState<Condition[]>(
    [0, 1].map((i) => start.conditions[i] ?? { operator: '', value: '' }),
  );
  const set = (i: number, patch: Partial<Condition>) =>
    setRows((r) => r.map((c, k) => (k === i ? { ...c, ...patch } : c)));
  const used = rows.filter((c) => c.operator);
  return (
    <Dialog
      open
      dense
      width={440}
      title={t('sheetDlg.filter.customTitle')}
      testId="custom-filter"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="custom-filter-ok"
          okDisabled={!used.length}
          onOk={() => onOk({ conditions: used, and })}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <DialogGroup title={t('sheetDlg.filter.show')}>
        {rows.map((c, i) => (
          <div key={i}>
            {i === 1 && (
              <div
                className={css.filterRow}
                role="radiogroup"
                aria-label={t('sheetDlg.filter.join')}
              >
                {[true, false].map((a) => (
                  <DialogField
                    key={String(a)}
                    reverse
                    text={t(a ? 'sheetDlg.filter.and' : 'sheetDlg.filter.or')}
                  >
                    <input
                      type="radio"
                      name="filter-join"
                      data-testid={a ? 'custom-filter-and' : 'custom-filter-or'}
                      checked={and === a}
                      onChange={() => setAnd(a)}
                    />
                  </DialogField>
                ))}
              </div>
            )}
            <div className={css.filterRow}>
              <select
                aria-label={t('sheetDlg.filter.operator', { n: i + 1 })}
                data-testid={`custom-filter-op-${i}`}
                value={c.operator}
                onChange={(e) => set(i, { operator: e.target.value })}
              >
                <option value="" />
                {OPERATORS.map((o) => (
                  <option key={o} value={o}>
                    {t(`sheetEditor.op.${o}`)}
                  </option>
                ))}
              </select>
              <input
                type="text"
                list="custom-filter-values"
                autoComplete="off"
                aria-label={t('sheetDlg.filter.value', { n: i + 1 })}
                data-testid={`custom-filter-value-${i}`}
                data-autofocus={i === 0 || undefined}
                value={c.value}
                onChange={(e) => set(i, { value: e.target.value })}
              />
            </div>
          </div>
        ))}
      </DialogGroup>
      <datalist id="custom-filter-values">
        {values.slice(0, 200).map((v) => (
          <option key={v} value={v} />
        ))}
      </datalist>
      <p className={css.text}>{t('sheetDlg.filter.wildcards')}</p>
    </Dialog>
  );
}

/** The highest or lowest items, or a share of them. */
export function TopFilterDialog({
  start,
  onClose,
  onOk,
}: {
  start: Top | null;
  onClose: () => void;
  onOk: (f: FilterSpec) => void;
}) {
  const { t } = useTranslation();
  const [top, setTop] = useState(start?.top ?? true);
  const [val, setVal] = useState(String(start?.val ?? 10));
  const [percent, setPercent] = useState(start?.percent ?? false);
  const n = Number(val);
  const good = Number.isInteger(n) && n >= 1 && n <= (percent ? 100 : 500);
  return (
    <Dialog
      open
      dense
      width={360}
      title={t('sheetDlg.filter.topTitle')}
      testId="top-filter"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="filter-top-apply"
          okDisabled={!good}
          onOk={() => onOk({ top10: { top, percent, val: n } })}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <div className={css.row}>
        <select
          aria-label={t('sheetEditor.filter.topDir')}
          data-testid="filter-top-dir"
          data-autofocus
          value={top ? 'top' : 'bottom'}
          onChange={(e) => setTop(e.target.value === 'top')}
        >
          <option value="top">{t('sheetEditor.filter.top')}</option>
          <option value="bottom">{t('sheetEditor.filter.bottom')}</option>
        </select>
        <input
          type="number"
          min={1}
          max={percent ? 100 : 500}
          aria-label={t('sheetEditor.filter.topCount')}
          data-testid="filter-top-n"
          value={val}
          onChange={(e) => setVal(e.target.value)}
        />
        <select
          aria-label={t('sheetEditor.filter.topUnit')}
          data-testid="filter-top-unit"
          value={percent ? 'percent' : 'items'}
          onChange={(e) => setPercent(e.target.value === 'percent')}
        >
          <option value="items">{t('sheetEditor.filter.items')}</option>
          <option value="percent">{t('sheetEditor.filter.percent')}</option>
        </select>
      </div>
    </Dialog>
  );
}

const Swatch = ({ color, font }: { color: string; font?: boolean }) => (
  <svg viewBox="0 0 16 16" width="16" height="16">
    {font ? (
      <text x="8" y="13" textAnchor="middle" fontSize="14" fontWeight="700" fill={`#${color}`}>
        A
      </text>
    ) : (
      <rect x="1" y="3" width="14" height="10" fill={`#${color}`} stroke="#8a8a8a" />
    )}
  </svg>
);

export function FilterMenu({
  host,
  sheet,
  col,
  x,
  y,
  range,
  onClose,
  onDone,
  fail,
  onNotice,
}: {
  host: SheetHost;
  sheet: number;
  col: number;
  x: number;
  y: number;
  /** The AutoFilter range (header row included): what the menu's sort orders. */
  range: SheetRange;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
  /** "x of y records found" after a filter is applied. */
  onNotice?: (text: string) => void;
}) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<ColumnInfo>({ values: [] });
  const [values, setValues] = useState<ColumnInfo['values']>([]);
  const [dates, setDates] = useState<Dates>([]);
  const [search, setSearch] = useState('');
  const [dialog, setDialog] = useState<{ custom: Custom } | 'top' | null>(null);

  useEffect(() => {
    void host
      .exec<ColumnInfo>({ cmd: 'filterValues', sheet, col })
      .then((r) => {
        setInfo(r);
        setValues(r.values);
        setDates(r.dates ?? []);
      })
      .catch(fail);
  }, [host, sheet, col, fail]);

  const shown = useMemo(
    () => values.filter((v) => v.text.toLowerCase().includes(search.toLowerCase())),
    [values, search],
  );
  const run = async (cmd: SheetCommand) => {
    try {
      const r = await host.exec<{ hidden?: number; total?: number } | null>(cmd);
      await onDone();
      if (cmd.cmd === 'setFilter' && typeof r?.total === 'number')
        onNotice?.(
          t('sheetEditor.filter.found', { shown: r.total - (r.hidden ?? 0), total: r.total }),
        );
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  const filter = (f: FilterSpec | null) => void run({ cmd: 'setFilter', sheet, col, filter: f });
  const sort = (key: Partial<SortKeySpec>) =>
    void run({ cmd: 'sort', sheet, range, keys: [{ col, ...key }], hasHeader: true });

  const type = info.type ?? 'text';
  const colors = info.colors ?? { cell: [], font: [] };
  const icons = info.icons ?? [];
  const period = (p: string) =>
    /^Q\d/.test(p)
      ? t('sheetEditor.filter.quarter', { n: p.slice(1) })
      : /^M\d/.test(p)
        ? t('sheetEditor.filter.monthAny', { n: p.slice(1) })
        : t(`sheetEditor.filter.dyn.${p}`);
  const dynamic = (p: string): FlyCommand => ({
    id: `filter-dyn-${p}`,
    label: `${info.dynamic === p ? '✓ ' : ''}${period(p)}`,
    run: () => filter({ dynamic: p }),
  });
  const conditions = MENU[type].map((id): FlyLine =>
    id === '-'
      ? 'separator'
      : {
          id: `filter-op-${id}`,
          label: `${t(
            id === 'between' || id === 'before' || id === 'after'
              ? `sheetDlg.filter.${id}`
              : `sheetEditor.op.${id}`,
          )}…`,
          run: () => setDialog({ custom: startConditions(id) }),
        },
  );
  const own: FlyCommand = {
    id: 'filter-custom',
    label: `${info.custom ? '✓ ' : ''}${t('sheetDlg.filter.custom')}`,
    run: () => setDialog({ custom: info.custom ?? { and: true, conditions: [] } }),
  };
  const typed: FlyLine[] =
    type === 'text'
      ? [...conditions, 'separator', own]
      : type === 'number'
        ? [
            ...conditions,
            'separator',
            {
              id: 'filter-top',
              label: `${info.top10 ? '✓ ' : ''}${t('sheetDlg.filter.topMenu')}`,
              run: () => setDialog('top'),
            },
            dynamic('aboveAverage'),
            dynamic('belowAverage'),
            'separator',
            own,
          ]
        : [
            ...conditions,
            ...DATES.flatMap((g): FlyLine[] => ['separator', ...g.map(dynamic)]),
            'separator',
            {
              id: 'filter-period',
              label: t('sheetEditor.filter.period'),
              items: PERIOD_FILTERS.filter((p) => /^[QM]\d/.test(p)).map(dynamic),
            },
            'separator',
            own,
          ];
  /** Cell colours, text colours and icons of the column, to sort or filter by. */
  const looks = (
    prefix: string,
    pick: {
      cell: (c: string) => void;
      font: (c: string) => void;
      icon: (i: SheetIcon) => void;
    },
  ): FlyLine[] => {
    const parts: FlyLine[][] = [
      colors.cell.map((c) => ({
        id: `${prefix}-cell-${c}`,
        label: t('sheetEditor.filter.cellColor', { color: `#${c}` }),
        icon: <Swatch color={c} />,
        run: () => pick.cell(c),
      })),
      (colors.font.length > 1 ? colors.font : []).map((c) => ({
        id: `${prefix}-font-${c}`,
        label: t('sheetEditor.filter.fontColor', { color: `#${c}` }),
        icon: <Swatch color={c} font />,
        run: () => pick.font(c),
      })),
      icons.map((i) => ({
        id: `${prefix}-icon-${i.set}-${i.id}`,
        label: iconLabel(t, i),
        run: () => pick.icon(i),
      })),
    ];
    return parts
      .filter((p) => p.length)
      .flatMap((p, i): FlyLine[] => (i ? ['separator', ...p] : p));
  };
  const byLook = looks('filter', {
    cell: (cellColor) => filter({ cellColor }),
    font: (fontColor) => filter({ fontColor }),
    icon: ({ set, id }) => filter({ icon: { set, id } }),
  });
  for (const set of new Set(icons.map((i) => i.set)))
    byLook.push({
      id: `filter-icon-${set}-none`,
      label: t('sheetEditor.filter.noIcon'),
      run: () => filter({ icon: { set } }),
    });
  const sortLook = looks('sort', {
    cell: (color) => sort({ by: 'cellColor', color }),
    font: (color) => sort({ by: 'fontColor', color }),
    icon: ({ set, id }) => sort({ by: 'icon', iconSet: set, iconId: id }),
  });
  const filtered =
    !!info.custom ||
    !!info.top10 ||
    !!info.dynamic ||
    values.some((v) => !v.checked) ||
    dates.some((d) => !d.checked);
  const lines: FlyLine[] = [
    { id: 'filter-asc', label: t('sheetEditor.sortAsc'), run: () => sort({}) },
    { id: 'filter-desc', label: t('sheetEditor.sortDesc'), run: () => sort({ descending: true }) },
    ...(sortLook.length
      ? [{ id: 'filter-sort-look', label: t('sheetDlg.filter.sortLook'), items: sortLook }]
      : []),
    'separator',
    { id: 'filter-clear', label: t('sheetEditor.filter.clear'), run: () => filter(null) },
    ...(byLook.length
      ? [{ id: 'filter-look', label: t('sheetDlg.filter.byLook'), items: byLook }]
      : []),
    { id: 'filter-typed', label: t(`sheetDlg.filter.types.${type}`), items: typed },
  ];

  const apply = () => {
    const datesAll = dates.every((d) => d.checked && d.months.every((m) => m.checked));
    if (dates.length > 0 && !datesAll) {
      const picked = dates.flatMap((d) =>
        d.months.every((m) => m.checked)
          ? [{ year: d.year }]
          : d.months.filter((m) => m.checked).map((m) => ({ year: d.year, month: m.month })),
      );
      filter({ dates: picked });
      return;
    }
    // Values left as they were: a filter of another kind stays.
    if (!search && filtered && values.every((v, i) => v.checked === info.values[i]?.checked)) {
      onClose();
      return;
    }
    // With a search, only the matching items that are ticked stay shown (the search
    // result replaces the filter); without one, every ticked item.
    const kept = (search ? shown : values).filter((v) => v.checked);
    filter(kept.length === values.length ? null : { values: kept.map((v) => v.text) });
  };
  const tickYear = (yi: number, on: boolean, mi?: number) =>
    setDates((all) =>
      all.map((d, j) => {
        if (j !== yi) return d;
        const months = d.months.map((m, k) =>
          mi === undefined || k === mi ? { ...m, checked: on } : m,
        );
        return { ...d, months, checked: months.some((m) => m.checked) };
      }),
    );
  const nothing = dates.length
    ? !dates.some((d) => d.months.some((m) => m.checked))
    : !shown.some((v) => v.checked);

  if (dialog === 'top')
    return <TopFilterDialog start={info.top10 ?? null} onClose={onClose} onOk={filter} />;
  if (dialog)
    return (
      <CustomFilterDialog
        start={dialog.custom}
        values={values.map((v) => v.text).filter(Boolean)}
        onClose={onClose}
        onOk={filter}
      />
    );
  return (
    <Popover x={x} y={y} onClose={onClose} testId="filter-menu" dialog={t('sheetDlg.filter.menu')}>
      <div className={styles.filterMenu}>
        <FlyMenu
          lines={lines}
          close={() => undefined}
          label={t('sheetDlg.filter.menu')}
          testId="filter-lines"
        />
        {dates.length > 0 ? (
          <div className={styles.valueList} data-testid="filter-dates">
            {dates.map((d, yi) => (
              <div key={d.year}>
                <label className={styles.check}>
                  <input
                    type="checkbox"
                    checked={d.months.every((m) => m.checked)}
                    onChange={(e) => tickYear(yi, e.target.checked)}
                  />
                  {d.year}
                </label>
                {d.months.map((m, mi) => (
                  <label key={m.month} className={styles.check} style={{ paddingInlineStart: 18 }}>
                    <input
                      type="checkbox"
                      checked={m.checked}
                      onChange={(e) => tickYear(yi, e.target.checked, mi)}
                    />
                    {t('sheetEditor.filter.month', { n: m.month })}
                  </label>
                ))}
              </div>
            ))}
          </div>
        ) : (
          <>
            <input
              placeholder={t('sheetEditor.filter.search')}
              aria-label={t('sheetEditor.filter.search')}
              data-testid="filter-search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !nothing) apply();
              }}
            />
            <label className={styles.check}>
              <input
                type="checkbox"
                checked={shown.every((v) => v.checked)}
                onChange={(e) => {
                  const on = e.target.checked;
                  setValues(values.map((v) => (shown.includes(v) ? { ...v, checked: on } : v)));
                }}
              />
              {t('sheetEditor.filter.selectAll')}
            </label>
            <div className={styles.valueList}>
              {shown.map((v) => (
                <label key={v.text} className={styles.check}>
                  <input
                    type="checkbox"
                    checked={v.checked}
                    onChange={(e) =>
                      setValues(
                        values.map((o) => (o === v ? { ...o, checked: e.target.checked } : o)),
                      )
                    }
                  />
                  {v.text || t('sheetEditor.filter.blank')}
                </label>
              ))}
            </div>
          </>
        )}
        <div className={styles.row}>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="filter-ok"
            disabled={nothing}
            onClick={apply}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </div>
      </div>
    </Popover>
  );
}
