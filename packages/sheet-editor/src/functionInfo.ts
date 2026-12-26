/** What the function dialogs know about a function: its category, arguments and help texts. */
import { FUNCTION_LINES } from './functionCatalog';

export type FunctionGroup = keyof typeof FUNCTION_LINES;

export interface FunctionInfo {
  name: string;
  group: FunctionGroup;
  /** The argument list as written (`[x]` optional, `…` repeats). */
  words: readonly string[];
  /** Arguments before a repeating list. */
  fixed: readonly Param[];
  /** The arguments that repeat, without their number. */
  repeat: readonly string[];
  /** Arguments behind the repeating ones (`LET`, `MAP`): always the last. */
  tail: readonly Param[];
}

export interface Param {
  name: string;
  optional: boolean;
}

/** Most arguments a function takes. */
export const MAX_ARGS = 255;

const param = (word: string): Param => ({
  name: word.replace(/[[\]]/g, ''),
  optional: word.startsWith('['),
});
const NUMBERED = /^(.*?)(\d+)$/;

function parse(group: FunctionGroup, line: string): FunctionInfo {
  const [name = '', ...words] = line.trim().split(/\s+/);
  const at = words.indexOf('…');
  const before = (at < 0 ? words : words.slice(0, at)).map(param);
  const tail = at < 0 ? [] : words.slice(at + 1).map(param);
  const last = at < 0 ? null : NUMBERED.exec(before[before.length - 1]?.name ?? '');
  if (!last) return { name, group, words, fixed: before, repeat: [], tail };
  // The group is what carries the last number; the numbers before it are the same group.
  const ending = last[2]!;
  const repeat = before
    .filter((p) => NUMBERED.exec(p.name)?.[2] === ending)
    .map((p) => NUMBERED.exec(p.name)![1]!);
  return { name, group, words, fixed: before, repeat, tail };
}

const ALL: ReadonlyMap<string, FunctionInfo> = new Map(
  (Object.keys(FUNCTION_LINES) as FunctionGroup[]).flatMap((group) =>
    FUNCTION_LINES[group]
      .trim()
      .split('\n')
      .map((line) => parse(group, line))
      .map((f) => [f.name, f] as const),
  ),
);

export const functionInfo = (name: string): FunctionInfo | undefined => ALL.get(name);
export const describedFunctions = (): IterableIterator<FunctionInfo> => ALL.values();

/** Argument `i` of a call with `typed` arguments (`undefined`: the function takes no more). */
export function paramAt(info: FunctionInfo, i: number, typed: number): Param | undefined {
  const { tail } = info;
  if (!tail.length) return leading(info, i);
  // The last argument typed is the one behind the list; before that it follows what must be there.
  const least = info.fixed.filter((p) => !p.optional).length + tail.length;
  const end = Math.max(typed, least);
  if (i >= end) return leading(info, i - tail.length);
  return i >= end - tail.length ? tail[i - (end - tail.length)] : leading(info, i);
}

/** Argument `i` counted without those behind the repeating list. */
function leading({ fixed, repeat }: FunctionInfo, i: number): Param | undefined {
  if (i < fixed.length) return fixed[i];
  if (!repeat.length || i >= MAX_ARGS) return undefined;
  // `fixed` ends with a whole group, whose number goes on from there.
  const past = i - fixed.length;
  const last = Number(NUMBERED.exec(fixed[fixed.length - 1]!.name)![2]);
  const number = last + 1 + Math.floor(past / repeat.length);
  return { name: `${repeat[past % repeat.length]!}${number}`, optional: true };
}

/** Boxes shown for a call: its arguments, one group more of a repeating list. */
export function boxCount(info: FunctionInfo | undefined, args: readonly string[]): number {
  let typed = args.length;
  while (typed > 0 && !args[typed - 1]!.trim()) typed--;
  // A function without a description: what it has and one more.
  if (!info) return Math.min(typed + 1, MAX_ARGS);
  const base = info.fixed.length + info.tail.length;
  if (!info.repeat.length) return Math.max(base, args.length);
  const groups = Math.ceil(Math.max(typed + 1 - base, 0) / info.repeat.length);
  return Math.min(base + groups * info.repeat.length, MAX_ARGS);
}

/** Key of the help text of an argument: its name without the number (`a1_style` keeps it). */
export const helpKey = (name: string): string =>
  name === 'a1_style' ? name : name.replace(/\d+$/, '');

/** Key of the description of a function (a dot separates the levels of a text key). */
export const descriptionKey = (name: string): string =>
  `sheetFnHelp.fn.${name.replaceAll('.', '_')}`;

export type ArgKind = 'number' | 'logical' | 'text' | 'reference' | 'any';

const LOGICAL = new Set(
  'test cumulative a1_style constant statistics approximate by_column exactly_once ignore_empty no_switch no_separator from_issue whole'.split(
    ' ',
  ),
);
const TEXT = new Set(
  'text find_text within_text old_text new_text date_text time_text roman_text ref_text delimiter column_delimiter row_delimiter decimal_separator group_separator format info_type unit from_unit to_unit suffix sheet link url xml xpath source alt_text pattern replacement program server topic data_field complex'.split(
    ' ',
  ),
);
const REFERENCE = new Set(
  'range ref reference database pivot_table criteria_range sum_range average_range min_range max_range'.split(
    ' ',
  ),
);
const ANY = new Set(
  'value name name_value calculation parameter function argument expression case result criteria lookup_value value_if_true value_if_false value_if_error value_if_na if_empty if_not_found pad_with initial field item friendly_name error array array_x array_y values dates known_xs known_ys new_xs table lookup_array lookup_vector result_vector return_array by_array data bins vector include filter holidays schedule coefficients timeline actual_range expected_range x_range probability_range row_fields column_fields subset all method'.split(
    ' ',
  ),
);

/** What an argument takes, shown beside its empty box. */
export function argKind(name: string): ArgKind {
  const key = helpKey(name);
  if (LOGICAL.has(key)) return 'logical';
  if (TEXT.has(key)) return 'text';
  if (REFERENCE.has(key)) return 'reference';
  return ANY.has(key) ? 'any' : 'number';
}
