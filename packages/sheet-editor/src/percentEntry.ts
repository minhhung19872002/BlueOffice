/**
 * Typing over a cell with a percent format: the first digit brings the percent sign with it,
 * the caret stays before the sign, so 5 is entered as 5%.
 */

/** Whether a number format code (ECMA-376 Part 1, §18.8.31) shows a percentage. */
export function isPercentFormat(code: string): boolean {
  const bare = code.replace(/"[^"]*"|\\.|\[[^\]]*\]|[_*]./g, '');
  return (bare.split(';')[0] ?? '').includes('%');
}

/** Text whose number is still without its percent sign: `5`, `-5`, not `,5` or `=5`. */
export const startsPercent = (text: string) => /^[-+]?\d+$/.test(text);

/** The text to enter once the cell is known to be a percentage: numbers get their sign. */
export const asPercent = (text: string) =>
  /^\s*[-+]?\d[\d.,]*\s*$/.test(text) ? `${text.trim()}%` : text;

/** A percent sign typed before the one that is there already takes its place. */
export const overtypedPercent = (text: string, caret: number) =>
  text.endsWith('%%') && caret === text.length - 1 ? text.slice(0, -1) : null;
