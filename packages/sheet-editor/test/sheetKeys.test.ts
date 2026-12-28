import type { PivotInfo, TableInfo } from '@blueoffice/platform';
import { SHEET_MENUS, type MenuEntry } from '@blueoffice/ui';
import { describe, expect, it, vi } from 'vitest';
import { fieldPlace, inTable, moveField, removeField, tableShift } from '../src/gridCommands';
import {
  calculatedText,
  nextCorner,
  nextModes,
  NO_MODES,
  otherKeyCommand,
  tableStep,
  ROW_END,
  throughModes,
} from '../src/sheetKeys';
import { menuSpec, sheetMenuLookup, SIDE_MENUS } from '../src/sheetMenus';

const key = (text: string, code = '') => {
  const parts = text.split('+');
  const k = parts.pop()!;
  return {
    key: k,
    code,
    ctrlKey: parts.includes('Ctrl'),
    shiftKey: parts.includes('Shift'),
    altKey: parts.includes('Alt'),
    metaKey: false,
    preventDefault: () => undefined,
  };
};
const range = (r0: number, c0: number, r1: number, c1: number) => ({ r0, c0, r1, c1 });

describe('keys beside the shortcuts of the commands', () => {
  it('finds a command by the key or by its place on the keyboard', () => {
    expect(otherKeyCommand(key('F12'))).toBe('file.saveAs');
    expect(otherKeyCommand(key('Shift+Insert'))).toBe('edit.paste');
    // Shift+8 is `*` here and `(` elsewhere.
    expect(otherKeyCommand(key('Ctrl+Shift+(', 'Digit8'))).toBe('edit.goRegion');
    expect(otherKeyCommand(key('Ctrl+*', 'NumpadMultiply'))).toBe('edit.goRegion');
    expect(otherKeyCommand(key('Alt+ö', 'Semicolon'))).toBe('edit.goVisible');
    expect(otherKeyCommand(key('x', 'KeyX'))).toBeNull();
  });

  it('F8, Shift+F8 and End stay on until they are pressed again', () => {
    const extend = nextModes(key('F8'), NO_MODES);
    expect(extend.select).toBe('extend');
    expect(throughModes(key('ArrowDown'), extend).shiftKey).toBe(true);
    expect(nextModes(key('Shift+F8'), extend).select).toBe('add');
    expect(nextModes(key('F8'), extend).select).toBeNull();
    const end = nextModes(key('End'), NO_MODES);
    expect(throughModes(key('ArrowDown'), end).ctrlKey).toBe(true);
    expect(throughModes(key('Enter'), end).key).toBe(ROW_END);
    expect(throughModes(key('Enter'), NO_MODES).key).toBe('Enter');
    // Shift is held before the arrow; the arrow ends the mode.
    expect(nextModes(key('Shift'), end)).toBe(end);
    expect(nextModes(key('ArrowDown'), end).end).toBe(false);
    expect(nextModes(key('Escape'), extend)).toBe(NO_MODES);
    expect(nextModes(key('a'), NO_MODES)).toBe(NO_MODES);
  });

  it('Ctrl+. goes round the corners', () => {
    const r = range(1, 1, 3, 2);
    let at = { row: 1, col: 1 };
    const seen = [1, 2, 3, 4].map(() => {
      at = nextCorner(r, at);
      return `${at.row},${at.col}`;
    });
    expect(seen).toEqual(['1,2', '3,2', '3,1', '1,1']);
    expect(nextCorner(range(1, 1, 1, 1), { row: 1, col: 1 })).toEqual({ row: 1, col: 1 });
  });

  it('selects a table step by step', () => {
    const t = { range: range(0, 0, 5, 2), headerRow: true, totalsRow: true };
    const data = tableStep('all', t, range(2, 1, 2, 1));
    expect(data).toEqual(range(1, 0, 4, 2));
    expect(tableStep('all', t, data!)).toEqual(range(0, 0, 5, 2));
    expect(tableStep('all', t, range(0, 0, 5, 2))).toBeNull();
    expect(tableStep('columns', t, range(2, 1, 2, 1))).toEqual(range(1, 1, 4, 1));
    expect(tableStep('rows', t, range(2, 1, 2, 1))).toEqual(range(2, 0, 2, 2));
    expect(tableStep('rows', t, range(9, 1, 9, 1))).toBeNull();
  });

  it('F9 works out the selected part', async () => {
    const exec = vi.fn().mockResolvedValue({ ok: true, value: '7' });
    const host = { exec } as unknown as Parameters<typeof calculatedText>[0];
    const at = { sheet: 0, row: 0, col: 0 };
    expect(await calculatedText(host, at, '=A1+(3+4)', 4, 9)).toEqual({
      text: '=A1+7',
      from: 4,
      to: 5,
    });
    expect(await calculatedText(host, at, '=3+4', 2, 2)).toEqual({ text: '7', from: 0, to: 1 });
    expect(await calculatedText(host, at, 'text', 0, 0)).toBeNull();
  });
});

describe('rows and columns of a table', () => {
  const t = {
    index: 3,
    range: range(1, 1, 5, 3),
    headerRow: true,
    totalsRow: false,
  } as TableInfo;
  it('moves only what is beside the table', () => {
    expect(tableShift(0, t, range(2, 2, 2, 2), 'left')).toEqual([
      { cmd: 'shiftCells', sheet: 0, range: range(1, 2, 5, 2), down: false, insert: true },
    ]);
    // Before the first column the table grows afterwards.
    expect(tableShift(0, t, range(2, 1, 2, 1), 'left')[1]).toEqual({
      cmd: 'tableResize',
      sheet: 0,
      table: 3,
      range: range(1, 1, 5, 4),
    });
    expect(tableShift(0, t, range(4, 1, 5, 1), 'below')).toEqual([
      { cmd: 'shiftCells', sheet: 0, range: range(6, 1, 7, 3), down: true, insert: true },
      { cmd: 'tableResize', sheet: 0, table: 3, range: range(1, 1, 7, 3) },
    ]);
    expect(tableShift(0, t, range(3, 2, 4, 2), 'deleteRows')).toEqual([
      { cmd: 'shiftCells', sheet: 0, range: range(3, 1, 4, 3), down: true, insert: false },
    ]);
    // The headings are no row of data.
    expect(inTable(t, range(1, 1, 1, 1), true)).toBeNull();
  });
});

describe('fields of a PivotTable', () => {
  const p = {
    rows: [0, 1, 2],
    cols: [3],
    values: [
      { field: 4, function: 'sum', name: null, showAs: 'normal', baseField: 0, baseItem: 0 },
    ],
    filters: [{ field: 5, items: [] }],
  } as unknown as PivotInfo;
  it('move along their axis or to the other one', () => {
    expect(fieldPlace(p, 1)).toEqual({ axis: 'rows', index: 1, count: 3 });
    expect(moveField(p, 1, 'first')?.rows).toEqual([1, 0, 2]);
    expect(moveField(p, 1, 'after')?.rows).toEqual([0, 2, 1]);
    expect(moveField(p, 0, 'before')).toBeNull();
    expect(moveField(p, 1, 'cols')).toMatchObject({ rows: [0, 2], cols: [3, 1] });
    expect(moveField(p, 3, 'cols')).toBeNull();
    expect(moveField(p, 9, 'first')).toBeNull();
  });
  it('leave the report', () => {
    expect(removeField(p, { name: '', field: 5 }).filters).toEqual([]);
    expect(removeField(p, { name: '', value: 0 }).values).toEqual([]);
  });
});

describe('shortcut menus', () => {
  const entry = (id: string, enabled = true): MenuEntry => ({
    id,
    label: id,
    enabled,
    onSelect: () => undefined,
  });
  it('have side menus and leave out what has nothing to work on', () => {
    const look = sheetMenuLookup(
      (id) => entry(id, !/^(sparkline|link)\./.test(id)),
      (id) => id,
    );
    expect(look('menu.sparklines')).toBeUndefined();
    expect(look('link.open')).toBeUndefined();
    expect(look('edit.copy')?.enabled).toBe(true);
    expect(look('menu.tableInsert')?.submenu).toHaveLength(4);
  });
  it('have the page lines only where pages show', () => {
    const cell = SHEET_MENUS.cell;
    expect(menuSpec(cell, 'cell', false)).toBe(cell);
    const paged = menuSpec(cell, 'cell', true);
    expect(paged).toContain('page.setPrintArea');
    expect(paged).not.toContain('menu.filter');
    expect(menuSpec(SHEET_MENUS.chart, 'chart', true)).toBe(SHEET_MENUS.chart);
  });
  it('know every side menu they name', () => {
    const named = Object.values(SHEET_MENUS)
      .flat()
      .filter((id) => id.startsWith('menu.'));
    for (const id of named) expect(SIDE_MENUS[id], id).toBeDefined();
  });
});
