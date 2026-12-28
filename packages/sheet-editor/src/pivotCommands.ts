/**
 * Commands of the PivotTable Analyze and Design tabs that change the report as a whole:
 * totals, item labels, buttons and headers, what is cleared or selected, filter pages.
 */
import type {
  PivotAreas,
  PivotInfo,
  PivotLabels,
  PivotSettings,
  SheetCommand,
  SheetRange,
} from '@blueoffice/platform';
import { areasOf } from './pivot-dialogs';

interface PivotCommandState {
  sheet: number;
  pivot: number | null;
}

type Add<S> = (
  id: string,
  run: (s: S) => Promise<unknown>,
  extra?: { isEnabled?: (s: S) => boolean; isChecked?: (s: S) => boolean },
) => void;

export interface PivotCommandDeps<S> {
  /** The report of the active cell as last drawn. */
  active: PivotInfo | null;
  /** The same report as the engine has it now. */
  now: (s: S) => Promise<PivotInfo | null>;
  exec: <R>(cmd: SheetCommand) => Promise<R | null | undefined>;
  labels: PivotLabels;
  select: (range: SheetRange) => void;
  openPages: (pivot: PivotInfo) => void;
}

/** The row and column fields without the values field and, `outer`, without the innermost. */
export const axisFields = (p: PivotInfo, outer = false): number[] =>
  [p.rows, p.cols].flatMap((a) => {
    const own = a.filter((f) => f >= 0);
    return outer ? own.slice(0, -1) : own;
  });

/** The field around `field`: the next one out on its axis (null: none). */
export function fieldAround(p: PivotInfo | null, field: number | undefined): number | null {
  if (!p || field === undefined) return null;
  for (const axis of [p.rows, p.cols]) {
    const own = axis.filter((f) => f >= 0);
    if (own.includes(field)) return own[own.indexOf(field) - 1] ?? null;
  }
  return null;
}

/** The fields that can be grouped: columns of dates or numbers, not calculated ones. */
export const canGroupField = (p: PivotInfo, field: number): boolean => {
  const f = p.fields[field];
  if (!f || f.derived || f.formula !== null) return false;
  return f.group ? f.group.by !== 'discrete' : f.date || f.numbers === true;
};

/** The fields that can be added below the innermost one: the others of the source. */
export const detailFields = (p: PivotInfo): number[] =>
  p.fields.flatMap((f, i) => (f.formula === null && !axisFields(p).includes(i) ? [i] : []));

export const cleared: PivotAreas = { rows: [], cols: [], values: [], filters: [] };

/** Whether a filter of the report leaves something out. */
export const isFiltered = (p: PivotInfo): boolean =>
  p.fieldFilters.length > 0 ||
  p.filters.some((f) => f.items.length > 0) ||
  p.fieldOptions.some((o) => o.hidden.length > 0);

/** The parts of a report that can be selected; `null` when it has no such part. */
export function pivotPart(
  p: PivotInfo,
  part: 'all' | 'labels' | 'values' | 'labelsValues',
): SheetRange | null {
  const { location: l, dataArea: d } = p;
  if (part === 'all') return p.area;
  if (!d) return null;
  if (part === 'values') return d;
  if (part === 'labelsValues') return { ...l, r0: d.r0 };
  return d.c0 > l.c0 ? { r0: d.r0, r1: d.r1, c0: l.c0, c1: d.c0 - 1 } : null;
}

export function registerPivotCommands<S extends PivotCommandState>(
  add: Add<S>,
  d: PivotCommandDeps<S>,
): void {
  const { active } = d;
  const here = (s: S) => s.pivot !== null && !!active;
  const set =
    (patch: (p: PivotInfo) => PivotSettings & Partial<PivotAreas>) =>
    async (s: S): Promise<unknown> => {
      const p = await d.now(s);
      if (!p) return undefined;
      return d.exec({
        cmd: 'pivotUpdate',
        sheet: s.sheet,
        index: p.index,
        labels: d.labels,
        ...areasOf(p),
        ...patch(p),
      });
    };

  const fields = (outer: boolean, options: object) => (p: PivotInfo) => ({
    fieldOptions: axisFields(p, outer && axisFields(p, true).length > 0).map((field) => ({
      field,
      ...options,
    })),
  });
  const every = (outer: boolean, test: (o: PivotInfo['fieldOptions'][number]) => boolean) => () =>
    !!active &&
    axisFields(active, outer).length > 0 &&
    axisFields(active, outer).every((f) => {
      const o = active.fieldOptions[f];
      return !!o && test(o);
    });
  const withOuter = { isEnabled: here };
  add('pivot.subtotalsHide', set(fields(true, { subtotal: false })), {
    ...withOuter,
    isChecked: every(true, (o) => !o.subtotal),
  });
  add('pivot.subtotalsBottom', set(fields(true, { subtotal: true, subtotalTop: false })), {
    ...withOuter,
    isChecked: every(true, (o) => o.subtotal && !o.subtotalTop),
  });
  add('pivot.subtotalsTop', set(fields(true, { subtotal: true, subtotalTop: true })), {
    ...withOuter,
    isChecked: every(true, (o) => o.subtotal && o.subtotalTop),
  });
  add('pivot.blankRowsInsert', set(fields(true, { blankRow: true })), withOuter);
  add('pivot.blankRowsRemove', set(fields(true, { blankRow: false })), withOuter);
  add('pivot.repeatLabels', set(fields(false, { repeatLabels: true })), {
    ...withOuter,
    isChecked: every(false, (o) => o.repeatLabels),
  });
  add('pivot.noRepeatLabels', set(fields(false, { repeatLabels: false })), {
    ...withOuter,
    isChecked: every(false, (o) => !o.repeatLabels),
  });

  // `rowGrandTotals` is the total of every row (the column at the right), §18.10.1.73.
  for (const [id, rowGrandTotals, colGrandTotals] of [
    ['grandOff', false, false],
    ['grandOn', true, true],
    ['grandRows', true, false],
    ['grandColumns', false, true],
  ] as const)
    add(
      `pivot.${id}`,
      set(() => ({ rowGrandTotals, colGrandTotals })),
      {
        isEnabled: here,
        isChecked: () =>
          active?.rowGrandTotals === rowGrandTotals && active.colGrandTotals === colGrandTotals,
      },
    );

  for (const [id, key] of [
    ['pivot.drillButtons', 'showDrill'],
    ['pivot.fieldHeaders', 'showHeaders'],
  ] as const)
    add(
      id,
      set((p) => (p.options ? { options: { ...p.options, [key]: !p.options[key] } } : {})),
      { isEnabled: here, isChecked: () => active?.options?.[key] !== false && !!active },
    );

  add(
    'pivot.clearAll',
    set(() => ({ ...cleared, fieldFilters: [] })),
    { isEnabled: (s) => here(s) && axisFields(active!).length + active!.values.length > 0 },
  );
  add(
    'pivot.clearFilters',
    set((p) => ({
      filters: p.filters.map((f) => ({ field: f.field })),
      fieldFilters: [],
      fieldOptions: p.fieldOptions.flatMap((o, field) =>
        o.hidden.length ? [{ field, hidden: [] }] : [],
      ),
    })),
    { isEnabled: (s) => here(s) && isFiltered(active!) },
  );
  for (const [id, part] of [
    ['selectAll', 'all'],
    ['selectLabels', 'labels'],
    ['selectValues', 'values'],
    ['selectLabelsValues', 'labelsValues'],
  ] as const)
    add(
      `pivot.${id}`,
      async (s) => {
        const p = await d.now(s);
        const range = p && pivotPart(p, part);
        if (range) d.select(range);
      },
      { isEnabled: (s) => here(s) && pivotPart(active!, part) !== null },
    );

  add(
    'pivot.showPages',
    async (s) => {
      const p = await d.now(s);
      if (p) d.openPages(p);
    },
    { isEnabled: (s) => here(s) && active!.filters.length > 0 },
  );
}
