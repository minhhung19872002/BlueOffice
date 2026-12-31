/** Field instructions of the reference tables of BlueDoc (ECMA-376 Part 1, §17.16.5). */

/** Leader of right-aligned page numbers (§17.18.84 ST_TabTlc). */
export type Leader = 'dot' | 'hyphen' | 'underscore' | 'none';

/** Quotes cannot appear inside a field argument. */
const quoteFree = (s: string) => s.trim().replace(/"/g, "'");

export interface FiguresOptions {
  label: string;
  includeLabel: boolean;
  pageNumbers: boolean;
  rightAlign: boolean;
  hyperlinks: boolean;
  /** Built from the paragraphs of this style instead of the captions of a label. */
  style?: string;
  /** The marked entries of the table with this letter come too. */
  entries?: string;
}

/** `TOC \c "label"` (with label and number) or `\a` (caption text only); `\n` without page
 * numbers, `\p " "` page number right after the text, `\h` links; `\t` a style and `\f` marked entries,
 * then `\c` without a label. */
export function figuresInstr(o: FiguresOptions): string {
  const parts = ['TOC'];
  if (o.hyperlinks) parts.push('\\h', '\\z');
  const other = !!o.style || !!o.entries;
  if (o.style) parts.push(`\\t "${quoteFree(o.style)},1"`);
  if (o.entries) parts.push(`\\f ${o.entries}`);
  if (!other) parts.push(`${o.includeLabel ? '\\c' : '\\a'} "${quoteFree(o.label)}"`);
  if (!o.pageNumbers) parts.push('\\n');
  else if (!o.rightAlign) parts.push('\\p " "');
  if (other) parts.push('\\c');
  return parts.join(' ');
}

export interface IndexOptions {
  columns: number;
  runIn: boolean;
  rightAlign: boolean;
  headings: boolean;
  /** Sort language: Vietnamese (LCID 1066) or English (1033). */
  language: 'vi' | 'en';
}

/** `INDEX`: `\h "A"` letter headings, `\c` columns, `\r` run-in, `\e` tab (right-aligned page
 * numbers), `\z` language. */
export function indexInstr(o: IndexOptions): string {
  const parts = ['INDEX'];
  if (o.headings) parts.push('\\h "A"');
  const cols = Math.max(1, Math.min(4, Math.round(o.columns)));
  parts.push(`\\c "${cols}"`);
  if (o.runIn) parts.push('\\r');
  if (o.rightAlign && !o.runIn) parts.push('\\e "\t"');
  parts.push(`\\z "${o.language === 'vi' ? 1066 : 1033}"`);
  return parts.join(' ');
}

export interface ToaOptions {
  /** 0 = every category. */
  category: number;
  passim: boolean;
  headings: boolean;
  rightAlign: boolean;
  /** The citations look as in the text. */
  keepFormat: boolean;
}

/** `TOA`: `\h` category headings, `\c` category, `\p` passim, `\f` without the formatting of the
 * text, `\e` tab. */
export function toaInstr(o: ToaOptions): string {
  const parts = ['TOA'];
  if (o.headings) parts.push('\\h');
  parts.push(`\\c "${Math.max(0, Math.min(16, Math.round(o.category)))}"`);
  if (o.passim) parts.push('\\p');
  if (!o.keepFormat) parts.push('\\f');
  if (o.rightAlign) parts.push('\\e "\t"');
  return parts.join(' ');
}

/** Name of citation category `n` (1–16). */
export function categoryName(t: (k: string, o?: Record<string, string>) => string, n: number) {
  return n >= 1 && n <= 7 ? t(`refDialogs.cat${n}`) : t('refDialogs.catN', { n: String(n) });
}
