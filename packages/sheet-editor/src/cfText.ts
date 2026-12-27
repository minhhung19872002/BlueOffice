/** Conditional formatting in words: what a rule tests, and references for its boxes. */
import type { CfRuleInfo, CfRuleSpec, SheetCommand, SheetRange } from '@blueoffice/platform';
import { colName } from './grid';

type T = (key: string, values?: Record<string, unknown>) => string;

/** `A1:B2`, one cell as `A1`. */
export function rangeName(r: SheetRange): string {
  const a = `${colName(r.c0)}${r.r0 + 1}`;
  const b = `${colName(r.c1)}${r.r1 + 1}`;
  return a === b ? a : `${a}:${b}`;
}

/** The command that puts a finished rule on the selection. */
export function ruleOn(
  sheet: number,
  ranges: readonly SheetRange[],
  rule: CfRuleSpec,
): SheetCommand {
  const all = ranges.map(({ r0, c0, r1, c1 }) => ({ r0, c0, r1, c1 }));
  return { cmd: 'addCf', sheet, range: all[all.length - 1]!, more: all.slice(0, -1), rule };
}

const equals = (formula: string) => `=${formula.replace(/^=/, '')}`;

export function ruleText(t: T, s: CfRuleSpec): string {
  switch (s.kind) {
    case 'cellIs': {
      const second = s.formula2 ? ` ${t('sheetDlg.cf.and')} ${s.formula2}` : '';
      return `${t('sheetDlg.cf.what.value')} ${t(`sheetEditor.op.${s.operator}`)} ${s.formula1}${second}`;
    }
    case 'containsText':
      return `${t('sheetDlg.cf.what.text')} ${t(`sheetDlg.cf.match.${s.match ?? 'containsText'}`)} “${s.text}”`;
    case 'content':
      return t(`sheetDlg.cf.what.${s.content}`);
    case 'timePeriod':
      return `${t('sheetDlg.cf.what.date')}: ${t(`sheetDlg.cf.periods.${s.period}`)}`;
    case 'top10':
      return `${t(`sheetDlg.cf.${s.bottom ? 'bottom' : 'top'}`)} ${s.rank}${s.percent ? '%' : ''}`;
    case 'aboveAverage':
      return t(
        `sheetDlg.cf.${s.stdDev ? 'dev' : 'avg'}${s.below ? 'Below' : 'Above'}${s.equal && !s.stdDev ? 'Equal' : ''}`,
        { n: s.stdDev },
      );
    case 'duplicateValues':
      return t(`sheetDlg.cf.${s.unique ? 'unique' : 'duplicate'}Values`);
    case 'expression':
      return `${t('sheetDlg.cf.formulaRule')}: ${equals(s.formula)}`;
    case 'colorScale':
      return t(`sheetDlg.cf.forms.${s.midColor ? 'scale3' : 'scale2'}`);
    case 'dataBar':
      return t('sheetDlg.cf.forms.dataBar');
    case 'iconSet':
      return `${t('sheetDlg.cf.forms.iconSet')}: ${t(`sheetEditor.cf.icons.${s.set}`)}`;
  }
}

/** A rule of the manager's list; kinds without an editor are named by their type. */
export const infoText = (t: T, r: CfRuleInfo) => (r.spec ? ruleText(t, r.spec) : r.kind);

/** Ranges of an `sqref` (`A1:A10 C1`). */
export function parseRanges(sqref: string): SheetRange[] {
  const cell = (s: string) => {
    const m = /^\$?([A-Z]{1,3})\$?(\d+)$/i.exec(s.trim());
    if (!m) return null;
    const col = [...m[1]!.toUpperCase()].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;
    return { row: Number(m[2]) - 1, col };
  };
  return sqref
    .split(/[\s,;]+/)
    .map((part) => {
      const [a, b = a] = part.split(':');
      const [p, q] = [cell(a ?? ''), cell(b ?? '')];
      return p && q
        ? {
            r0: Math.min(p.row, q.row),
            c0: Math.min(p.col, q.col),
            r1: Math.max(p.row, q.row),
            c1: Math.max(p.col, q.col),
          }
        : null;
    })
    .filter((r) => r !== null);
}

export const overlaps = (a: SheetRange, b: SheetRange) =>
  a.r0 <= b.r1 && b.r0 <= a.r1 && a.c0 <= b.c1 && b.c0 <= a.c1;
