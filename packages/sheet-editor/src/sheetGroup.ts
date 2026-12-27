/**
 * Several sheets selected together (their tabs): what is entered, formatted or resized on the
 * sheet shown happens on every sheet of the group, as one undo step. `groupedSheetHost` stands
 * around the workbook's host, so the grid, the ribbon and the dialogs need not know of it.
 */
import type { SheetCommand, SheetHost } from '@blueoffice/platform';

/** Commands that go to every sheet of the group; the others are for the sheet shown alone. */
const MIRRORED: ReadonlySet<SheetCommand['cmd']> = new Set([
  'autofill',
  'autofit',
  'borders',
  'cellStyle',
  'clearFormats',
  'defaultWidth',
  'fillBack',
  'fillDir',
  'fillInputs',
  'fillSeries',
  'format',
  'hide',
  'merge',
  'outlineGroup',
  'pageBreak',
  'paintFormat',
  'paste',
  'resetPageBreaks',
  'resize',
  'setArrayFormula',
  'setHyperlink',
  'setInputs',
  'setPageSetup',
  'setRangeFormat',
  'setSheetView',
  'setTabColor',
  'shiftCells',
  'unmerge',
]);

/**
 * Commands that are off while several sheets are selected together, as in the reference: objects,
 * tables, comments, sorting, the outline, conditional formatting and the like belong to one sheet
 * (measured black-box: which of 100 commands of the ribbon are off with two sheets selected).
 */
const ONE_SHEET =
  /^(insert\.(?!headerFooter$)|draw\.|equation\.|arrange\.|shape\.|edit\.selectObjects$|page\.(setPrintArea|clearPrintArea|printArea|background)$|formulas\.(trace\w+|errorCheck)$|data\.(sort\w*|filter|reapply|showAllData|advancedFilter|textToColumns|removeDuplicates|validation|circleInvalid|consolidate|whatIf|goalSeek|scenarios|dataTable|forecastSheet|group\w*|ungroup\w*|autoOutline|clearOutline|outlineSettings|subtotal)$|review\.(newComment|newNote|protectSheet)$|format\.(conditional\w*|clearConditional|quickAnalysis)$|view\.customViews$)/;

/** Whether command `id` is for one sheet alone. */
export const forOneSheet = (id: string): boolean => ONE_SHEET.test(id);

type OnSheet = SheetCommand & { sheet: number };

const goesToGroup = (cmd: SheetCommand, group: readonly number[]): cmd is OnSheet =>
  MIRRORED.has(cmd.cmd) &&
  'sheet' in cmd &&
  typeof cmd.sheet === 'number' &&
  group.includes(cmd.sheet) &&
  // Only read here: a query of the standard width.
  !(cmd.cmd === 'defaultWidth' && cmd.width === undefined);

/** `cmds` for every sheet of `group`, the sheet they are for first; `at`: the answers to give. */
function spread(cmds: readonly SheetCommand[], group: readonly number[]) {
  const all: SheetCommand[] = [];
  const at: number[] = [];
  for (const cmd of cmds) {
    at.push(all.length);
    all.push(cmd);
    if (!goesToGroup(cmd, group)) continue;
    for (const sheet of group) if (sheet !== cmd.sheet) all.push({ ...cmd, sheet } as SheetCommand);
  }
  return { all, at };
}

/** `host` with the edits of one sheet of `group()` made on all of them. */
export function groupedSheetHost(host: SheetHost, group: () => readonly number[]): SheetHost {
  // Cut cells are moved to one place only.
  let cut = false;
  const several = () => {
    const g = group();
    return g.length > 1 ? g : null;
  };
  const exec = async <T>(cmd: SheetCommand): Promise<T> => {
    if (cmd.cmd === 'copy') cut = !!cmd.cut;
    const g = several();
    if (!g || (cut && cmd.cmd === 'paste')) return host.exec<T>(cmd);
    const list = cmd.cmd === 'batch' ? cmd.cmds : [cmd];
    const { all, at } = spread(list, g);
    if (all.length === list.length) return host.exec<T>(cmd);
    const answers = await host.exec<unknown[]>({ cmd: 'batch', cmds: all });
    const own = at.map((i) => answers[i]);
    return (cmd.cmd === 'batch' ? own : own[0]) as T;
  };
  /** Runs `each` for the sheets of the group, one undo step in all. */
  const forAll = async (sheet: number, each: (sheet: number) => Promise<void>) => {
    const g = several();
    if (!g?.includes(sheet)) return each(sheet);
    const { history } = await host.exec<{ history: number }>({ cmd: 'historyLen' });
    try {
      for (const i of [sheet, ...g.filter((x) => x !== sheet)]) await each(i);
    } finally {
      await host.exec({ cmd: 'mergeHistory', since: history });
    }
  };
  const own: Pick<SheetHost, 'exec' | 'setInputs' | 'structural'> = {
    exec,
    setInputs: (sheet, cells) =>
      several()?.includes(sheet)
        ? exec<void>({ cmd: 'setInputs', sheet, cells })
        : host.setInputs(sheet, cells),
    structural: (sheet, rows, at, count, remove) =>
      forAll(sheet, (i) => host.structural(i, rows, at, count, remove)),
  };
  const bound = new Map<PropertyKey, unknown>();
  return new Proxy(host, {
    get(target, key) {
      if (key in own) return own[key as keyof typeof own];
      const value: unknown = Reflect.get(target, key, target);
      if (typeof value !== 'function') return value;
      if (!bound.has(key)) bound.set(key, value.bind(target));
      return bound.get(key);
    },
  });
}

/** Sheets that may be in a group: those with a tab. */
export const groupable = (sheets: readonly { hidden?: boolean }[]) =>
  sheets.flatMap((s, i) => (s.hidden ? [] : [i]));

/** The group after a click on tab `at` while sheet `shown` is on view, and the sheet to show. */
export function clickTab(
  group: readonly number[],
  shown: number,
  at: number,
  keys: { toggle: boolean; extend: boolean },
  tabs: readonly number[],
): { group: number[]; show: number } {
  const now = group.length > 1 ? group : [shown];
  if (keys.extend) {
    const [a, b] = [Math.min(shown, at), Math.max(shown, at)];
    return { group: tabs.filter((i) => i >= a && i <= b), show: shown };
  }
  if (keys.toggle) {
    if (!now.includes(at)) return { group: [...now, at].sort((a, b) => a - b), show: at };
    const left = now.filter((i) => i !== at);
    // The last sheet stays.
    if (!left.length) return { group: [at], show: at };
    return { group: left, show: at === shown ? left[0]! : shown };
  }
  // A tab of the group is shown, the group stays unless it is every sheet.
  const stays = now.length > 1 && now.includes(at) && now.length < tabs.length;
  return { group: stays ? [...now] : [at], show: at };
}

/** The sheets selected together, held outside React: the host reads them when a command runs. */
export class SheetGroup {
  private sheets: readonly number[] = [];
  private opened: readonly number[] = [];
  private readonly listeners = new Set<() => void>();

  /** The sheets of the group; empty when one sheet is selected. */
  readonly get = (): readonly number[] => this.sheets;

  readonly set = (sheets: readonly number[]): void => {
    const next = sheets.length > 1 ? sheets : [];
    if (next.length === 0 && this.sheets.length === 0) return;
    this.sheets = next;
    for (const l of this.listeners) l();
  };

  /** The sheets a file being opened was left with. */
  readonly open = (sheets: readonly number[]): void => {
    this.opened = sheets;
  };

  /** The workbook has other sheets: the group is over, or it is the one of the file opened. */
  readonly restart = (): void => {
    this.set(this.opened);
    this.opened = [];
  };

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };
}
