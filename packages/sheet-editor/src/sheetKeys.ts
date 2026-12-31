/**
 * Keys of the grid beside the shortcuts of the commands: other keys for the same commands, the
 * modes that End, F8 and Shift+F8 switch on, and keys that move through the selected cells.
 */
import type { SheetHost, SheetRange, TableInfo } from '@blueoffice/platform';

export type Key = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'
>;

/** A key that moves in the grid, as the modes change it. */
export type MoveKey = Omit<Key, 'code'> & { preventDefault: () => void };

/** `modifiers+key` → command; the key by what it types or by its place. */
const OTHER_KEYS: Readonly<Record<string, string>> = {
  F1: 'help.training',
  F12: 'file.saveAs',
  'Shift+F12': 'file.save',
  'Ctrl+F12': 'file.open',
  'Ctrl+Shift+F12': 'file.print',
  'Ctrl+F2': 'page.preview',
  'Alt+F2': 'file.saveAs',
  'Alt+Shift+F2': 'file.save',
  'Ctrl+Alt+F2': 'file.open',
  'Ctrl+Insert': 'edit.copy',
  'Shift+Insert': 'edit.paste',
  'Shift+Delete': 'edit.cut',
  'Alt+Backspace': 'edit.undo',
  'Alt+Enter': 'edit.repeat',
  'Shift+F5': 'edit.find',
  'Alt+Shift+F1': 'sheet.insertBefore',
  'Alt+F8': 'script.viewMacros',
  'Alt+F11': 'script.editor',
  'Ctrl+Alt+Shift+F9': 'formulas.calcFull',
  'Ctrl+Q': 'format.quickAnalysis',
  "Alt+'": 'format.cellStyles',
  'Ctrl+Alt+=': 'view.zoomIn',
  'Ctrl+Alt+-': 'view.zoomOut',
  'Alt+;': 'edit.goVisible',
  'Ctrl+/': 'edit.goArray',
  'Ctrl+\\': 'edit.goRowDifferences',
  'Ctrl+Shift+\\': 'edit.goColumnDifferences',
  'Ctrl+Shift+O': 'edit.goNotes',
  'Ctrl+Shift+8': 'edit.goRegion',
  'Ctrl+*': 'edit.goRegion',
  'Ctrl+6': 'edit.toggleObjects',
  "Ctrl+'": 'edit.formulaAbove',
  "Ctrl+Shift+'": 'edit.valueAbove',
  'Ctrl+Shift+PageDown': 'sheet.selectNext',
  'Ctrl+Shift+PageUp': 'sheet.selectPrevious',
  F3: 'formulas.pasteName',
  'Ctrl+Tab': 'window.next',
  'Ctrl+F6': 'window.next',
  'Ctrl+Shift+Tab': 'window.previous',
  'Ctrl+Shift+F6': 'window.previous',
  'Ctrl+F4': 'file.close',
};

/** Keys that stand at the same place on every keyboard. */
const PLACES: Readonly<Record<string, string>> = {
  Equal: '=',
  Minus: '-',
  Semicolon: ';',
  Slash: '/',
  Backslash: '\\',
  Quote: "'",
  NumpadMultiply: '*',
};

/** The command another key than its own shortcut runs. */
export function otherKeyCommand(e: Key): string | null {
  const mods =
    (e.ctrlKey || e.metaKey ? 'Ctrl+' : '') +
    (e.altKey ? 'Alt+' : '') +
    (e.shiftKey ? 'Shift+' : '');
  const place = PLACES[e.code] ?? /^(?:Digit|Key)([0-9A-Z])$/.exec(e.code)?.[1];
  return OTHER_KEYS[mods + e.key] ?? (place ? OTHER_KEYS[mods + place] : undefined) ?? null;
}

/** What moving in the grid does to the selected cells. */
export type SelectMode = 'extend' | 'add' | null;

export interface GridModes {
  /** F8: the selection grows as with Shift; Shift+F8: other cells are added to it. */
  select: SelectMode;
  /** End: the next arrow goes to the edge of the data. */
  end: boolean;
}
export const NO_MODES: GridModes = { select: null, end: false };

const ARROWS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);
const MOVES = new Set([...ARROWS, 'Home', 'End', 'PageUp', 'PageDown']);

/** End, then Enter: the last cell with something in it in the row. */
export const ROW_END = 'RowEnd';

/** Key `e` in these modes. */
export function throughModes(e: MoveKey, modes: GridModes): MoveKey {
  const rowEnd = modes.end && e.key === 'Enter' && !e.ctrlKey && !e.metaKey && !e.altKey;
  if (!MOVES.has(e.key) && !rowEnd) return e;
  const jump = modes.end && (ARROWS.has(e.key) || e.key === 'Home');
  return {
    key: rowEnd ? ROW_END : modes.end && e.key === 'Home' ? 'End' : e.key,
    ctrlKey: e.ctrlKey || jump,
    metaKey: e.metaKey,
    altKey: e.altKey,
    shiftKey: e.shiftKey || modes.select === 'extend',
    preventDefault: () => e.preventDefault(),
  };
}

/** The modes after key `e`; the same object when it changes none. */
export function nextModes(e: Key, modes: GridModes): GridModes {
  const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
  if (plain && e.key === 'F8') {
    const to = e.shiftKey ? 'add' : 'extend';
    return { select: modes.select === to ? null : to, end: false };
  }
  if (plain && e.key === 'End') return { ...modes, end: !modes.end };
  if (e.key === 'Escape') return modes.end || modes.select ? NO_MODES : modes;
  // A key that only changes others is still held.
  if (['Shift', 'Control', 'Alt', 'Meta'].includes(e.key)) return modes;
  return modes.end ? { ...modes, end: false } : modes;
}

/** Ctrl+.: the next corner of the selected cells, clockwise. */
export function nextCorner(
  r: SheetRange,
  at: { row: number; col: number },
): { row: number; col: number } {
  const corners = [
    [r.r0, r.c0],
    [r.r0, r.c1],
    [r.r1, r.c1],
    [r.r1, r.c0],
  ].map(([row, col]) => ({ row: row!, col: col! }));
  const now = corners.findIndex((c) => c.row === at.row && c.col === at.col);
  const from = now < 0 ? 3 : now;
  for (let i = 1; i <= 4; i++) {
    const c = corners[(from + i) % 4]!;
    if (c.row !== at.row || c.col !== at.col) return c;
  }
  return at;
}

const same = (a: SheetRange, b: SheetRange) =>
  a.r0 === b.r0 && a.c0 === b.c0 && a.r1 === b.r1 && a.c1 === b.c1;

/**
 * Inside a table Ctrl+A, Ctrl+Space and Shift+Space select its rows of data first, then those
 * with the headings and totals, and only then the sheet, whole columns or whole rows (`null`).
 */
export function tableStep(
  what: 'all' | 'columns' | 'rows',
  table: Pick<TableInfo, 'range' | 'headerRow' | 'totalsRow'> | null,
  now: SheetRange,
): SheetRange | null {
  if (!table) return null;
  const t = table.range;
  if (now.r0 < t.r0 || now.r1 > t.r1 || now.c0 < t.c0 || now.c1 > t.c1) return null;
  if (what === 'rows') {
    const row = { r0: now.r0, r1: now.r1, c0: t.c0, c1: t.c1 };
    return same(row, now) ? null : row;
  }
  const cols = what === 'all' ? { c0: t.c0, c1: t.c1 } : { c0: now.c0, c1: now.c1 };
  const all = { ...cols, r0: t.r0, r1: t.r1 };
  const data = {
    ...cols,
    r0: t.r0 + (table.headerRow ? 1 : 0),
    r1: t.r1 - (table.totalsRow ? 1 : 0),
  };
  // From a heading the whole table column is meant.
  const inside = now.r0 >= data.r0 && now.r1 <= data.r1;
  if (inside && !same(now, data)) return data;
  return same(now, all) ? null : all;
}

/** F9 in a formula: the selected part (or all of it) becomes its value. */
export async function calculatedText(
  host: SheetHost,
  at: { sheet: number; row: number; col: number },
  text: string,
  from: number,
  to: number,
): Promise<{ text: string; from: number; to: number } | null> {
  if (!text.startsWith('=')) return null;
  const whole = from === to;
  const part = whole ? text.slice(1) : text.slice(from, to);
  const start = whole ? 0 : from;
  const formula = part.replace(/^=/, '');
  const got = await host.exec<{ ok: boolean; value: string | null }>({
    cmd: 'evaluateText',
    ...at,
    formula,
  });
  if (!got.ok || got.value === null) return null;
  // A part with the sign at the start is all of the formula.
  const keep = !whole && part.startsWith('=') ? '=' : '';
  const value = keep + got.value;
  return {
    text: text.slice(0, start) + value + (whole ? '' : text.slice(to)),
    from: start,
    to: start + value.length,
  };
}
