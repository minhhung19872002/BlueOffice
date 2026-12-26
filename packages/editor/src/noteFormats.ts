/** Numbers of notes and captions as text (ECMA-376 Part 1, §17.18.59 ST_NumberFormat). */
import type { CaptionFormat } from '@blueoffice/platform';

export const NOTE_FORMATS = [
  'decimal',
  'lowerLetter',
  'upperLetter',
  'lowerRoman',
  'upperRoman',
  'chicago',
] as const;

const ROMAN: readonly [number, string][] = [
  [1000, 'M'],
  [900, 'CM'],
  [500, 'D'],
  [400, 'CD'],
  [100, 'C'],
  [90, 'XC'],
  [50, 'L'],
  [40, 'XL'],
  [10, 'X'],
  [9, 'IX'],
  [5, 'V'],
  [4, 'IV'],
  [1, 'I'],
];

function roman(n: number): string {
  let out = '';
  for (const [v, s] of ROMAN) {
    for (; n >= v; n -= v) out += s;
  }
  return out;
}

/** After the last one of `signs`, each is written twice, then three times. */
const repeated = (signs: string, n: number) =>
  signs[(n - 1) % signs.length]!.repeat(Math.floor((n - 1) / signs.length) + 1);

/** `n` (from 1) in the format `fmt`; an unknown format counts in digits. */
export function noteNumber(n: number, fmt: string): string {
  if (n < 1) return String(n);
  switch (fmt) {
    case 'lowerLetter':
      return repeated('abcdefghijklmnopqrstuvwxyz', n);
    case 'upperLetter':
      return repeated('ABCDEFGHIJKLMNOPQRSTUVWXYZ', n);
    case 'lowerRoman':
      return roman(n).toLowerCase();
    case 'upperRoman':
      return roman(n);
    case 'chicago':
      return repeated('*†‡§', n);
    case 'decimalZero':
      return String(n).padStart(2, '0');
    default:
      return String(n);
  }
}

/** The formats of captions and the note formats they look like. */
export const CAPTION_FORMATS: Record<CaptionFormat, string> = {
  ARABIC: 'decimal',
  alphabetic: 'lowerLetter',
  ALPHABETIC: 'upperLetter',
  roman: 'lowerRoman',
  ROMAN: 'upperRoman',
};
