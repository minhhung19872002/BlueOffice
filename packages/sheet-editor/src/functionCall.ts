/**
 * The function calls of a formula text (pure): where one starts and ends, its arguments, the
 * calls around it, and the text with other arguments. Strings, quoted sheet names, array
 * constants and structured references are skipped (ECMA-376 Part 1, §18.17.2).
 */

export interface Call {
  name: string;
  /** Offset of the name. */
  from: number;
  /** Offset of the opening parenthesis. */
  open: number;
  /** Offset of the closing parenthesis (the length of the text when it is missing). */
  close: number;
  args: string[];
}

/** Marks the characters that are not part of a string, sheet name or `[…]`. */
function plain(text: string): boolean[] {
  const out: boolean[] = [];
  let quote = '';
  let brackets = 0;
  for (const ch of text) {
    const inside = quote !== '' || brackets > 0;
    if (quote) {
      if (ch === quote) quote = '';
    } else if (brackets > 0) {
      if (ch === '[') brackets++;
      else if (ch === ']') brackets--;
    } else if (ch === '"' || ch === "'") quote = ch;
    else if (ch === '[') brackets++;
    // `for…of` walks code points; offsets are UTF-16.
    for (let i = 0; i < ch.length; i++) out.push(!inside && quote === '' && brackets === 0);
  }
  return out;
}

const NAME_BEFORE = /([\p{L}_][\p{L}\p{N}_.]*)$/u;

/** Every call of a formula, outer calls before the ones inside them. */
export function callsOf(text: string): Call[] {
  if (!/^[=+-]/.test(text)) return [];
  const free = plain(text);
  // `;` separates arguments when the formula has one outside `{…}`.
  let braces = 0;
  let semicolon = false;
  for (let i = 0; i < text.length; i++) {
    if (!free[i]) continue;
    if (text[i] === '{') braces++;
    else if (text[i] === '}') braces--;
    else if (text[i] === ';' && braces === 0) semicolon = true;
  }
  const isSeparator = (ch: string) => ch === ';' || (ch === ',' && !semicolon);
  const found: Call[] = [];
  const open: { call: Call | null; start: number }[] = [];
  braces = 0;
  const end = (i: number) => {
    const top = open.pop();
    if (!top?.call) return;
    top.call.close = i;
    top.call.args.push(text.slice(top.start, i));
    if (top.call.args.length === 1 && !top.call.args[0]!.trim()) top.call.args = [];
  };
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]!;
    if (!free[i]) continue;
    if (ch === '{') braces++;
    else if (ch === '}') braces--;
    else if (braces > 0) continue;
    else if (ch === '(') {
      const m = NAME_BEFORE.exec(text.slice(0, i));
      const call = m
        ? {
            name: m[1]!.toUpperCase(),
            from: i - m[1]!.length,
            open: i,
            close: text.length,
            args: [],
          }
        : null;
      if (call) found.push(call);
      open.push({ call, start: i + 1 });
    } else if (ch === ')') end(i);
    else if (isSeparator(ch)) {
      const top = open[open.length - 1];
      if (!top) continue;
      top.call?.args.push(text.slice(top.start, i));
      top.start = i + 1;
    }
  }
  while (open.length) end(text.length);
  return found;
}

/** The innermost call around `caret` (its name counts), else the first one. */
export function callFor(text: string, caret: number): Call | null {
  const all = callsOf(text);
  const around = all.filter((c) => c.from <= caret && caret <= c.close);
  return around[around.length - 1] ?? all[0] ?? null;
}

/** The calls `at` stands in, the outermost first, itself last. */
export function pathTo(text: string, at: number): Call[] {
  return callsOf(text).filter((c) => c.from === at || (c.open < at && at < c.close));
}

/** The arguments without the empty ones at the end. */
export function trimmedArgs(args: readonly string[]): string[] {
  let n = args.length;
  while (n > 0 && !args[n - 1]!.trim()) n--;
  return args.slice(0, n);
}

/** The formula with other arguments in the call that starts at `from`. */
export function withArgs(text: string, from: number, args: readonly string[]): string {
  const calls = callsOf(text);
  const call = calls.find((c) => c.from === from);
  if (!call) return text;
  const others = calls.filter((c) => c !== call && !(c.from > call.open && c.from < call.close));
  const separator = usesSemicolon(text, call, others) ? ';' : ',';
  const inner = trimmedArgs(args).join(separator);
  return `${text.slice(0, call.open + 1)}${inner})${text.slice(call.close + 1)}`;
}

/** The rest of the formula writes `;`, so this call does as well. */
function usesSemicolon(text: string, call: Call, others: readonly Call[]): boolean {
  const between = (c: Call) => {
    if (c.args.length < 2) return false;
    return text[c.open + 1 + c.args[0]!.length] === ';';
  };
  return between(call) || others.some(between);
}

/** An argument as typed in its box: a decimal comma outside parentheses becomes a point. */
export function plainArgument(text: string, decimal: string): string {
  if (decimal !== ',') return text;
  const free = plain(text);
  let depth = 0;
  let out = '';
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]!;
    if (free[i] && (ch === '(' || ch === '{')) depth++;
    else if (free[i] && (ch === ')' || ch === '}')) depth--;
    const digits = /\d/.test(text[i - 1] ?? '') && /\d/.test(text[i + 1] ?? '');
    out += ch === ',' && free[i] && depth === 0 && digits ? '.' : ch;
  }
  return out;
}

/** Words without quotation marks, which a box puts around them when it is left. */
export function needsQuotes(text: string): boolean {
  const s = text.trim();
  return s !== '' && !/^[=+-]/.test(s) && !/["'(){}[\]!;,*/^&<>=:#%@$]/.test(s) && /\p{L}/u.test(s);
}

/** A picked reference as a formula writes it: no `=`, no `$`. */
export function relativeRef(text: string): string {
  const s = text.replace(/^=/, '');
  const at = s.lastIndexOf('!') + 1;
  return s.slice(0, at) + s.slice(at).replaceAll('$', '');
}
