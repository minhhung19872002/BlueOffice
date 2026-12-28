/**
 * Commands of the shortcut menus and keys that no ribbon tab shows: rows and columns of a table,
 * the item and the field of a PivotTable under the active cell, the link of a cell, what the
 * cell above holds, selected sheets, and the other open windows.
 */
import type {
  PivotActiveField,
  PivotAreas,
  PivotFunction,
  PivotInfo,
  PivotSettings,
  PivotShowAs,
  SheetCommand,
  SheetDrawing,
  SheetHost,
  SheetIcon,
  SheetRange,
  TableInfo,
} from '@blueoffice/platform';
import type { SheetEditorState } from './BlueSheetEditor';
import { editableInput } from './arrayFormula';
import type { CellLink } from './hyperlinks';
import { areasOf, NEEDS_BASE_FIELD, PIVOT_FUNCTIONS, SHOW_AS } from './pivot-dialogs';

type S = SheetEditorState;
type Add = (
  id: string,
  run: (s: S) => Promise<unknown>,
  extra?: {
    shortcut?: string;
    isEnabled?: (s: S) => boolean;
    isChecked?: (s: S) => boolean;
  },
) => unknown;

/** What the shortcut menu of cells was opened on; the commands are built once. */
export interface CellPlace {
  /** The active cell has a link. */
  link: boolean;
  /** The icon a rule shows in it. */
  icon: SheetIcon | null;
  /** Field and item of the PivotTable at the active cell. */
  pivot: PivotPlace | null;
}
export interface PivotPlace {
  info: PivotInfo;
  at: PivotActiveField | null;
  /** Index of the item whose label the cell shows. */
  item: number | null;
}

const activeRange = (s: S): SheetRange => {
  const { anchor, focus } = s.selection;
  return {
    r0: Math.min(anchor.row, focus.row),
    c0: Math.min(anchor.col, focus.col),
    r1: Math.max(anchor.row, focus.row),
    c1: Math.max(anchor.col, focus.col),
  };
};

/** The part of the selected cells inside the table; `data`: without headings and totals. */
export function inTable(t: TableInfo, sel: SheetRange, data = false): SheetRange | null {
  const top = t.range.r0 + (data && t.headerRow ? 1 : 0);
  const end = t.range.r1 - (data && t.totalsRow ? 1 : 0);
  const r = {
    r0: Math.max(sel.r0, top),
    c0: Math.max(sel.c0, t.range.c0),
    r1: Math.min(sel.r1, end),
    c1: Math.min(sel.c1, t.range.c1),
  };
  return r.r0 <= r.r1 && r.c0 <= r.c1 ? r : null;
}

/** Commands that put or take away rows or columns of a table, moving only what is beside it. */
export function tableShift(
  sheet: number,
  t: TableInfo,
  sel: SheetRange,
  what: 'left' | 'right' | 'above' | 'below' | 'deleteColumns' | 'deleteRows',
): SheetCommand[] {
  const whole = t.range;
  if (what === 'left' || what === 'right' || what === 'deleteColumns') {
    const at = inTable(t, sel);
    if (!at) return [];
    const n = at.c1 - at.c0;
    const c0 = what === 'right' ? at.c1 + 1 : at.c0;
    const range = { r0: whole.r0, r1: whole.r1, c0, c1: c0 + n };
    const shift: SheetCommand = {
      cmd: 'shiftCells',
      sheet,
      range,
      down: false,
      insert: what !== 'deleteColumns',
    };
    if (what === 'deleteColumns') return [shift];
    // Beside the first or the last column the table does not grow by itself.
    const outside = c0 === whole.c0 || c0 === whole.c1 + 1;
    return outside
      ? [
          shift,
          {
            cmd: 'tableResize',
            sheet,
            table: t.index,
            range: { ...whole, c1: whole.c1 + n + 1 },
          },
        ]
      : [shift];
  }
  const at = inTable(t, sel, true);
  if (!at) return [];
  const n = at.r1 - at.r0;
  const r0 = what === 'below' ? at.r1 + 1 : at.r0;
  const range = { c0: whole.c0, c1: whole.c1, r0, r1: r0 + n };
  const shift: SheetCommand = {
    cmd: 'shiftCells',
    sheet,
    range,
    down: true,
    insert: what !== 'deleteRows',
  };
  // Below the last row of a table without totals.
  return what === 'below' && r0 === whole.r1 + 1
    ? [
        shift,
        { cmd: 'tableResize', sheet, table: t.index, range: { ...whole, r1: whole.r1 + n + 1 } },
      ]
    : [shift];
}

/** Where a field stands in the report. */
export function fieldPlace(
  p: PivotInfo,
  field: number,
): { axis: 'rows' | 'cols'; index: number; count: number } | null {
  for (const axis of ['rows', 'cols'] as const) {
    const index = p[axis].indexOf(field);
    if (index >= 0) return { axis, index, count: p[axis].length };
  }
  return null;
}

export type FieldMove = 'first' | 'before' | 'after' | 'last' | 'rows' | 'cols';

/** The areas with a row or column field moved; `null` when it is there already. */
export function moveField(p: PivotInfo, field: number, to: FieldMove): PivotAreas | null {
  const from = fieldPlace(p, field);
  if (!from) return null;
  const areas = areasOf(p);
  areas[from.axis] = areas[from.axis].filter((f) => f !== field);
  if (to === 'rows' || to === 'cols') {
    if (to === from.axis) return null;
    areas[to] = [...areas[to], field];
    return areas;
  }
  const last = from.count - 1;
  const index = to === 'first' ? 0 : to === 'last' ? last : from.index + (to === 'before' ? -1 : 1);
  if (index === from.index || index < 0 || index > last) return null;
  areas[from.axis].splice(index, 0, field);
  return areas;
}

/** The areas without the field, or without one value. */
export function removeField(p: PivotInfo, at: PivotActiveField): PivotAreas {
  const areas = areasOf(p);
  if (at.value !== undefined) areas.values = areas.values.filter((_, i) => i !== at.value);
  else {
    areas.rows = areas.rows.filter((f) => f !== at.field);
    areas.cols = areas.cols.filter((f) => f !== at.field);
    areas.filters = areas.filters.filter((f) => f.field !== at.field);
  }
  return areas;
}

/** What the menus know about a cell: asked when a menu opens. */
export async function cellPlace(
  host: SheetHost,
  sheet: number,
  { row, col }: { row: number; col: number },
  info: PivotInfo | null,
): Promise<CellPlace> {
  const cell = { r0: row, c0: col, r1: row, c1: col };
  const [link, shown, at, content] = await Promise.all([
    host.exec<CellLink | null>({ cmd: 'hyperlink', sheet, row, col }),
    host.exec<{ icons: SheetIcon[] }>({
      cmd: 'sortColors',
      sheet,
      range: cell,
      key: col,
      exact: true,
    }),
    info ? host.exec<PivotActiveField | null>({ cmd: 'pivotActiveField', sheet, row, col }) : null,
    info ? host.cell(sheet, row, col) : null,
  ]);
  const icon = shown?.icons?.[0] ?? null;
  if (!info || !content) return { link: !!link, icon, pivot: null };
  const items =
    at?.field !== undefined && fieldPlace(info, at.field) ? info.fields[at.field]?.items : null;
  const item = items?.indexOf(content.display.trim()) ?? -1;
  return { link: !!link, icon, pivot: { info, at, item: item < 0 ? null : item } };
}

export function registerGridCommands(
  add: Add,
  c: {
    exec: (cmd: SheetCommand) => Promise<unknown>;
    place: () => CellPlace | null;
    selectRanges: (ranges: SheetRange[]) => void;
    /** Starts typing in the active cell. */
    type: (s: S, text: string) => void;
    removeLinks: (s: S) => Promise<unknown>;
    openLink: (row: number, col: number) => Promise<unknown>;
    pivotLabels: Extract<SheetCommand, { cmd: 'pivotUpdate' }>['labels'];
    drill: (s: S, state: 'expand' | 'collapse') => Promise<unknown>;
    openField: (p: PivotInfo, field: number) => void;
    openValue: (p: PivotInfo, value: number, showAs?: PivotShowAs) => void;
    /** Selects the sheet beside those selected, too. */
    selectSheet: (by: 1 | -1) => void;
    switchWindow: (by: 1 | -1) => void;
    hasWindows: () => boolean;
    pasteName: () => void;
    hasNames: () => boolean;
  },
): void {
  const has = { isEnabled: (s: S) => s.hasWorkbook };

  // The cell above: its formula as it stands, or its value.
  const above = (value: boolean) => async (s: S) => {
    const { row, col } = s.selection.active;
    if (row === 0) return;
    const cell = await s.host.cell(s.sheet, row - 1, col);
    c.type(s, value && cell.input.startsWith('=') ? cell.display : editableInput(cell));
  };
  add('edit.formulaAbove', above(false), has);
  add('edit.valueAbove', above(true), has);

  // Hides every object of the sheet, or shows those hidden.
  add(
    'edit.toggleObjects',
    async (s) => {
      const all = await s.host.exec<SheetDrawing[]>({ cmd: 'drawings', sheet: s.sheet });
      const shapes = all.filter((d) => d.kind === 'shapeGroup');
      if (!shapes.length) return;
      const hidden = shapes.some((d) => !d.hidden);
      await c.exec({
        cmd: 'setShapeProps',
        sheet: s.sheet,
        indexes: shapes.filter((d) => !!d.hidden !== hidden).map((d) => d.index),
        hidden,
      });
    },
    has,
  );
  add('formulas.pasteName', async () => c.pasteName(), {
    isEnabled: (s) => s.hasWorkbook && c.hasNames(),
  });
  add('sheet.selectNext', async () => c.selectSheet(1), has);
  add('sheet.selectPrevious', async () => c.selectSheet(-1), has);
  add('window.next', async () => c.switchWindow(1), { isEnabled: c.hasWindows });
  add('window.previous', async () => c.switchWindow(-1), { isEnabled: c.hasWindows });

  const linked = { isEnabled: (s: S) => s.hasWorkbook && !!c.place()?.link };
  add('link.remove', c.removeLinks, linked);
  add('link.open', (s) => c.openLink(s.selection.active.row, s.selection.active.col), linked);

  // Rows and columns of a table.
  const table = (id: string, what: Parameters<typeof tableShift>[3], on?: (s: S) => boolean) =>
    add(
      id,
      async (s) => {
        if (!s.table) return;
        const cmds = tableShift(s.sheet, s.table, activeRange(s), what);
        if (cmds.length) await c.exec(cmds.length > 1 ? { cmd: 'batch', cmds } : cmds[0]!);
      },
      { isEnabled: (s) => s.table !== null && (on?.(s) ?? true) },
    );
  const onData = (s: S) => !!s.table && inTable(s.table, activeRange(s), true) !== null;
  table('table.insertLeft', 'left');
  // As in the desktop spreadsheet only beside the last column, below the last row.
  table('table.insertRight', 'right', (s) => s.table?.range.c1 === activeRange(s).c1);
  table('table.insertAbove', 'above', onData);
  table(
    'table.insertBelow',
    'below',
    (s) => onData(s) && !s.table?.totalsRow && s.table?.range.r1 === activeRange(s).r1,
  );
  table(
    'table.deleteColumns',
    'deleteColumns',
    // One column stays.
    (s) => {
      const r = s.table && inTable(s.table, activeRange(s));
      return !!r && !!s.table && r.c1 - r.c0 < s.table.range.c1 - s.table.range.c0;
    },
  );
  table('table.deleteRows', 'deleteRows', (s) => {
    const t = s.table;
    const r = t && inTable(t, activeRange(s), true);
    const rows = t ? t.range.r1 - t.range.r0 + 1 - Number(t.headerRow) - Number(t.totalsRow) : 0;
    return !!r && r.r1 - r.r0 + 1 < rows;
  });
  const pick = (id: string, make: (t: TableInfo, r: SheetRange) => SheetRange | null) =>
    add(
      id,
      async (s) => {
        const r = s.table && make(s.table, activeRange(s));
        if (r) c.selectRanges([r]);
      },
      { isEnabled: (s) => s.table !== null },
    );
  const wholeColumn = (t: TableInfo, r: SheetRange) => {
    const at = inTable(t, r);
    return at && { ...at, r0: t.range.r0, r1: t.range.r1 };
  };
  pick('table.selectColumn', wholeColumn);
  pick('table.selectColumnData', (t, r) => {
    const all = wholeColumn(t, r);
    return all && inTable(t, all, true);
  });
  pick('table.selectRow', (t, r) => {
    const at = inTable(t, r);
    return at && { ...at, c0: t.range.c0, c1: t.range.c1 };
  });

  // The field and the item of a PivotTable.
  const update = (s: S, p: PivotInfo, areas: PivotAreas, more: PivotSettings = {}) =>
    c.exec({
      cmd: 'pivotUpdate',
      sheet: s.sheet,
      index: p.index,
      labels: c.pivotLabels,
      ...areas,
      ...more,
    });
  const pivot = (
    id: string,
    run: (s: S, p: PivotPlace) => Promise<unknown> | void,
    on: (p: PivotPlace) => boolean,
    checked?: (p: PivotPlace) => boolean,
  ) => {
    const now = (s: S) => (s.pivot === null ? null : (c.place()?.pivot ?? null));
    add(
      id,
      async (s) => {
        const p = now(s);
        if (p && on(p)) await run(s, p);
      },
      {
        isEnabled: (s) => {
          const p = now(s);
          return !!p && on(p);
        },
        ...(checked
          ? {
              isChecked: (s: S) => {
                const p = now(s);
                return !!p && checked(p);
              },
            }
          : {}),
      },
    );
  };
  const field = (p: PivotPlace) =>
    p.at?.field !== undefined && fieldPlace(p.info, p.at.field) ? p.at.field : null;
  const onField = (p: PivotPlace) => field(p) !== null;
  const onValue = (p: PivotPlace) => p.at?.value !== undefined;
  const onItem = (p: PivotPlace) => p.item !== null;
  for (const [id, sort] of [
    ['pivot.sortAsc', 'ascending'],
    ['pivot.sortDesc', 'descending'],
  ] as const)
    pivot(
      id,
      (s, { info, at }) => {
        // On a value: the innermost row field by that value.
        const by = at?.value ?? null;
        const f = by === null ? at!.field! : (info.rows.at(-1) ?? info.cols.at(-1)!);
        return update(s, info, areasOf(info), { fieldOptions: [{ field: f, sort, sortBy: by }] });
      },
      (p) => onField(p) || (onValue(p) && p.info.rows.length + p.info.cols.length > 0),
      (p) => onField(p) && p.info.fieldOptions[field(p)!]?.sort === sort,
    );
  const openField = (_: S, { info, at }: PivotPlace) => c.openField(info, at!.field!);
  pivot('pivot.moreSort', openField, onField);
  pivot('pivot.moreFilters', openField, onField);
  const items = (p: PivotPlace) => p.info.fields[field(p)!]?.items.map((_, i) => i) ?? [];
  const hidden = (p: PivotPlace) => p.info.fieldOptions[field(p)!]?.hidden ?? [];
  const setHidden = (s: S, p: PivotPlace, list: number[]) =>
    c.exec({
      cmd: 'pivotFieldItems',
      sheet: s.sheet,
      index: p.info.index,
      field: field(p)!,
      hidden: list,
      labels: c.pivotLabels,
    });
  pivot(
    'pivot.clearFilter',
    (s, p) =>
      p.info.fieldFilters.some((f) => f.field === field(p))
        ? update(s, p.info, areasOf(p.info), {
            fieldFilters: p.info.fieldFilters.filter((f) => f.field !== field(p)),
            fieldOptions: [{ field: field(p)!, hidden: [] }],
          })
        : setHidden(s, p, []),
    (p) =>
      onField(p) && (hidden(p).length > 0 || p.info.fieldFilters.some((f) => f.field === field(p))),
  );
  pivot(
    'pivot.keepItem',
    (s, p) =>
      setHidden(
        s,
        p,
        items(p).filter((i) => i !== p.item),
      ),
    (p) => onItem(p) && items(p).length - hidden(p).length > 1,
  );
  pivot(
    'pivot.hideItem',
    (s, p) => setHidden(s, p, [...hidden(p), p.item!]),
    (p) => onItem(p) && items(p).length - hidden(p).length > 1,
  );
  const outer = (p: PivotPlace) => {
    const at = onItem(p) ? fieldPlace(p.info, field(p)!) : null;
    return !!at && at.index < at.count - 1;
  };
  for (const state of ['expand', 'collapse'] as const)
    pivot(`pivot.${state}`, (s) => c.drill(s, state), outer);
  pivot(
    'pivot.subtotalField',
    (s, p) =>
      update(s, p.info, areasOf(p.info), {
        fieldOptions: [{ field: field(p)!, subtotal: !p.info.fieldOptions[field(p)!]?.subtotal }],
      }),
    (p) => {
      const at = onField(p) ? fieldPlace(p.info, field(p)!) : null;
      return !!at && at.index < at.count - 1;
    },
    (p) => onField(p) && !!p.info.fieldOptions[field(p)!]?.subtotal,
  );
  const moves: [string, FieldMove][] = [
    ['pivot.moveFirst', 'first'],
    ['pivot.moveBefore', 'before'],
    ['pivot.moveAfter', 'after'],
    ['pivot.moveLast', 'last'],
    ['pivot.moveToRows', 'rows'],
    ['pivot.moveToColumns', 'cols'],
  ];
  for (const [id, to] of moves)
    pivot(
      id,
      (s, p) => {
        const areas = moveField(p.info, field(p)!, to);
        return areas ? update(s, p.info, areas) : undefined;
      },
      (p) => onField(p) && moveField(p.info, field(p)!, to) !== null,
    );
  pivot(
    'pivot.removeField',
    (s, p) => update(s, p.info, removeField(p.info, p.at!)),
    (p) => p.at !== null,
  );
  const setValue = (
    s: S,
    p: PivotPlace,
    patch: { function: PivotFunction; name: undefined } | { showAs: PivotShowAs },
  ) => {
    const areas = areasOf(p.info);
    areas.values = areas.values.map((v, i) => (i === p.at!.value ? { ...v, ...patch } : v));
    return update(s, p.info, areas);
  };
  const value = (p: PivotPlace) => p.info.values[p.at!.value!];
  for (const fn of PIVOT_FUNCTIONS)
    pivot(
      `pivot.sumBy.${fn}`,
      (s, p) => setValue(s, p, { function: fn, name: undefined }),
      onValue,
      (p) => onValue(p) && value(p)?.function === fn,
    );
  for (const as of SHOW_AS)
    pivot(
      `pivot.showAs.${as}`,
      // Those that compare with a field ask for it.
      (s, p) =>
        NEEDS_BASE_FIELD.includes(as)
          ? c.openValue(p.info, p.at!.value!, as)
          : setValue(s, p, { showAs: as }),
      onValue,
      (p) => onValue(p) && value(p)?.showAs === as,
    );
  pivot('pivot.valueFormat', (_, p) => c.openValue(p.info, p.at!.value!), onValue);
}
