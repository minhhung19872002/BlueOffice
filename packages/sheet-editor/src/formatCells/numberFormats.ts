/**
 * The Number page of Format Cells: categories of number format codes (ECMA-376 Part 1,
 * §18.8.31) and the code each category's settings stand for.
 */

export const CATEGORIES = [
  'general',
  'number',
  'currency',
  'accounting',
  'date',
  'time',
  'percentage',
  'fraction',
  'scientific',
  'text',
  'special',
  'custom',
] as const;
export type Category = (typeof CATEGORIES)[number];

export const SYMBOLS = ['', '₫', '$', '€', '£', '¥'] as const;

export interface NumberSettings {
  category: Category;
  decimals: number;
  /** Thousands separator (Number). */
  separator: boolean;
  /** 0 minus, 1 red, 2 parentheses, 3 red parentheses. */
  negative: number;
  symbol: string;
  /** The code of a list (dates, times, fractions, special) or typed (custom). */
  type: string;
}

/** Date and time codes offered for a language; the first two follow the system's settings. */
export const DATE_TYPES: Record<'en-US' | 'vi-VN', readonly string[]> = {
  'en-US': [
    'm/d/yyyy',
    '[$-F800]dddd, mmmm dd, yyyy',
    'yyyy-mm-dd;@',
    'm/d;@',
    'm/d/yy;@',
    'mm/dd/yy;@',
    '[$-409]d-mmm;@',
    '[$-409]d-mmm-yy;@',
    '[$-409]dd-mmm-yy;@',
    '[$-409]mmm-yy;@',
    '[$-409]mmmm-yy;@',
    '[$-409]mmmm d, yyyy;@',
    '[$-409]m/d/yy h:mm AM/PM;@',
    'm/d/yy h:mm;@',
  ],
  'vi-VN': [
    'dd/mm/yyyy',
    '[$-F800]dddd, mmmm dd, yyyy',
    'd/m/yyyy;@',
    'dd/mm/yy;@',
    'dd-mm-yyyy;@',
    'd-mmm-yy;@',
    'mm/yyyy;@',
    '[$-42A]mmmm yyyy;@',
    '[$-42A]dd mmmm yyyy;@',
    '[$-42A]dddd, dd mmmm yyyy;@',
    'dd/mm/yyyy h:mm;@',
    'yyyy-mm-dd;@',
  ],
};
export const TIME_TYPES: Record<'en-US' | 'vi-VN', readonly string[]> = {
  'en-US': [
    '[$-F400]h:mm:ss AM/PM',
    'h:mm;@',
    '[$-409]h:mm AM/PM;@',
    'h:mm:ss;@',
    '[$-409]h:mm:ss AM/PM;@',
    'mm:ss.0;@',
    '[h]:mm:ss;@',
    '[$-409]m/d/yy h:mm AM/PM;@',
    'm/d/yy h:mm;@',
  ],
  'vi-VN': [
    '[$-F400]h:mm:ss AM/PM',
    'hh:mm;@',
    'hh:mm:ss;@',
    '[$-42A]h:mm AM/PM;@',
    '[$-42A]h:mm:ss AM/PM;@',
    'mm:ss.0;@',
    '[h]:mm:ss;@',
    'dd/mm/yyyy hh:mm;@',
  ],
};
export type FormatLanguage = keyof typeof DATE_TYPES;

export const FRACTION_TYPES: readonly { id: string; code: string }[] = [
  { id: 'digit1', code: '# ?/?' },
  { id: 'digit2', code: '# ??/??' },
  { id: 'digit3', code: '# ???/???' },
  { id: 'halves', code: '# ?/2' },
  { id: 'quarters', code: '# ?/4' },
  { id: 'eighths', code: '# ?/8' },
  { id: 'sixteenths', code: '# ??/16' },
  { id: 'tenths', code: '# ?/10' },
  { id: 'hundredths', code: '# ??/100' },
];

export const SPECIAL_TYPES: readonly { id: string; code: string }[] = [
  { id: 'zip', code: '00000' },
  { id: 'zip4', code: '00000-0000' },
  { id: 'phoneUs', code: '[<=9999999]###-####;(###) ###-####' },
  { id: 'ssn', code: '000-00-0000' },
  { id: 'phoneVn', code: '0000 000 000' },
  { id: 'taxVn', code: '0000000000' },
];

/** Codes every workbook has (§18.8.30 numFmtId below 164). */
export const BUILT_IN_CODES: readonly string[] = [
  'General',
  '0',
  '0.00',
  '#,##0',
  '#,##0.00',
  '#,##0_);(#,##0)',
  '#,##0_);[Red](#,##0)',
  '#,##0.00_);(#,##0.00)',
  '#,##0.00_);[Red](#,##0.00)',
  '0%',
  '0.00%',
  '0.00E+00',
  '##0.0E+0',
  '# ?/?',
  '# ??/??',
  'm/d/yyyy',
  'd-mmm-yy',
  'd-mmm',
  'mmm-yy',
  'h:mm AM/PM',
  'h:mm:ss AM/PM',
  'h:mm',
  'h:mm:ss',
  'm/d/yyyy h:mm',
  'mm:ss',
  'mm:ss.0',
  '[h]:mm:ss',
  '@',
];

/** A symbol in a code, with the language it belongs to where the file format has one. */
const symbolCode = (s: string): string =>
  s === '₫' ? '[$₫-42A]' : s === '$' ? '[$$-409]' : s ? `[$${s}]` : '';

/** The code of the settings. */
export function codeOf(s: NumberSettings): string {
  const zeros = s.decimals > 0 ? `.${'0'.repeat(s.decimals)}` : '';
  const signed = (plain: string): string =>
    [plain, `${plain};[Red]${plain}`, `${plain}_);(${plain})`, `${plain}_);[Red](${plain})`][
      s.negative
    ] ?? plain;
  const symbol = symbolCode(s.symbol);
  // The đồng sign follows the number, the others come first.
  const after = s.symbol === '₫';
  switch (s.category) {
    case 'general':
      return 'General';
    case 'number':
      return signed(`${s.separator ? '#,##' : ''}0${zeros}`);
    case 'currency':
      return signed(after ? `#,##0${zeros} ${symbol}` : `${symbol}#,##0${zeros}`);
    case 'accounting': {
      const lead = symbol && !after ? symbol : '';
      const tail = after ? ` ${symbol}` : '';
      const dash = `"-"${'?'.repeat(s.decimals)}`;
      const n = `#,##0${zeros}`;
      return `_(${lead}* ${n}${tail}_);_(${lead}* (${n})${tail};_(${lead}* ${dash}${tail}_);_(@_)`;
    }
    case 'percentage':
      return `0${zeros}%`;
    case 'scientific':
      return `0${zeros}E+00`;
    case 'text':
      return '@';
    default:
      return s.type;
  }
}

/** The four ways to show a negative number. */
export const negativeCodes = (s: NumberSettings): string[] =>
  [0, 1, 2, 3].map((negative) => codeOf({ ...s, negative }));

export const startSettings = (category: Category): NumberSettings => ({
  category,
  decimals: 2,
  separator: category !== 'number',
  negative: 0,
  symbol: '',
  type: '',
});

/** Codes of a category's list. */
export function typesOf(category: Category, language: FormatLanguage): readonly string[] {
  switch (category) {
    case 'date':
      return DATE_TYPES[language];
    case 'time':
      return TIME_TYPES[language];
    case 'fraction':
      return FRACTION_TYPES.map((x) => x.code);
    case 'special':
      return SPECIAL_TYPES.map((x) => x.code);
    default:
      return [];
  }
}

const SETTINGS_CATEGORIES: readonly Category[] = [
  'number',
  'currency',
  'accounting',
  'percentage',
  'scientific',
];

/**
 * The settings a code stands for: a code no category can write exactly is a custom one, so
 * that opening and closing the dialog never rewrites it.
 */
export function settingsOf(code: string, language: FormatLanguage): NumberSettings {
  const c = code.trim();
  if (!c || c.toLowerCase() === 'general') return startSettings('general');
  if (c === '@') return startSettings('text');
  for (const category of ['date', 'time', 'fraction', 'special'] as const) {
    const languages: readonly FormatLanguage[] =
      language === 'vi-VN' ? ['vi-VN', 'en-US'] : ['en-US', 'vi-VN'];
    const own = category === 'date' || category === 'time' ? languages : [language];
    if (own.some((l) => typesOf(category, l).includes(c)))
      return { ...startSettings(category), type: c };
  }
  const decimals = /\.(0+)/.exec(c)?.[1]?.length ?? 0;
  for (const category of SETTINGS_CATEGORIES) {
    for (const symbol of category === 'currency' || category === 'accounting' ? SYMBOLS : ['']) {
      for (const separator of category === 'number' ? [false, true] : [true]) {
        for (const negative of category === 'number' || category === 'currency'
          ? [0, 1, 2, 3]
          : [0]) {
          const s = { category, decimals, separator, negative, symbol, type: '' };
          if (codeOf(s) === c) return s;
        }
      }
    }
  }
  return { ...startSettings('custom'), type: c };
}
