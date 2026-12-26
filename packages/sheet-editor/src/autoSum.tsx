/**
 * Auto total of BlueSheet (Σ, Alt+=). The engine works out where a total goes and what it adds
 * up (`autoSum`, read only: `bo_engine::sheet::autosum_cmd`); this module turns that plan into
 * the normal sheet commands — one `batch`, so one undo step that also travels through a
 * collaboration session.
 */
import type { AutoSumFunction, AutoSumPlan, SheetCommand } from '@blueoffice/platform';

/** The functions of the Σ menu, in its order. */
export const AUTO_SUM_FUNCTIONS: readonly AutoSumFunction[] = [
  'sum',
  'average',
  'count',
  'max',
  'min',
];

/** Command id of each function (`formula.autoSum` is the Σ button and Alt+=). */
export const AUTO_SUM_COMMANDS: Record<AutoSumFunction, string> = {
  sum: 'formula.autoSum',
  average: 'formula.autoAverage',
  count: 'formula.autoCount',
  max: 'formula.autoMax',
  min: 'formula.autoMin',
};

/**
 * What the auto total commands need from the editor at the time they run: the commands are
 * registered once, the editor attaches its latest values from an effect.
 */
export class AutoSumLink<S> {
  private pick: ((s: S) => void) | null = null;
  private edit: ProposeFormula | null = null;
  private busy = false;

  /**
   * The latest selection setter, the function opening the cell editor on a proposed formula,
   * and whether a cell is being edited (call from an effect).
   */
  attach(select: (s: S) => void, propose: ProposeFormula, editing: boolean): void {
    this.pick = select;
    this.edit = propose;
    this.busy = editing;
  }

  /** A cell is being edited (an auto total does not start then). */
  editing(): boolean {
    return this.busy;
  }

  select(s: S): void {
    this.pick?.(s);
  }

  propose(...args: Parameters<ProposeFormula>): void {
    this.edit?.(...args);
  }
}

/** Opens the cell editor on `pos` with `text`, `from..to` of it selected. */
export type ProposeFormula = (
  pos: { row: number; col: number },
  text: string,
  from: number,
  to: number,
  numFmt?: string,
) => void;

/**
 * The command that applies a `write` or `table` plan (`null`: nothing to run — the `edit`
 * plan opens the cell editor instead, `none` has nothing to add up).
 */
export function autoSumCommand(
  plan: AutoSumPlan,
  sheet: number,
  /** Label of a totals row shown for the first time. */
  totalLabel: string,
): SheetCommand | null {
  if (plan.mode === 'write') {
    if (!plan.cells.length) return null;
    const cmds: SheetCommand[] = [{ cmd: 'setInputs', sheet, cells: plan.cells }];
    for (const f of plan.formats)
      cmds.push({
        cmd: 'format',
        sheet,
        range: { r0: f.row, c0: f.col, r1: f.row, c1: f.col },
        patch: { numFmt: f.numFmt },
      });
    return { cmd: 'batch', cmds };
  }
  if (plan.mode === 'table') {
    const cmds: SheetCommand[] = [];
    if (plan.show)
      cmds.push({
        cmd: 'tableUpdate',
        sheet,
        table: plan.table,
        totalsRow: true,
        totalsLabel: totalLabel,
      });
    for (const column of plan.clear)
      cmds.push({ cmd: 'tableTotal', sheet, table: plan.table, column, function: 'none' });
    for (const column of plan.columns)
      cmds.push({ cmd: 'tableTotal', sheet, table: plan.table, column, function: plan.function });
    return cmds.length ? { cmd: 'batch', cmds } : null;
  }
  return null;
}

/** Names matching what was typed: those starting with it first, then those containing it. */
export function filterFunctions(names: readonly string[], typed: string): string[] {
  const q = typed.trim().toUpperCase();
  if (!q) return [...names];
  const starts = names.filter((n) => n.startsWith(q));
  const inside = names.filter((n) => !n.startsWith(q) && n.includes(q));
  return [...starts, ...inside];
}
