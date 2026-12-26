import type { RangeFormat } from '@blueoffice/platform';

const line = { style: '', color: '' };

/** What cells without a format share (`rangeFormat`). */
export const PLAIN_FORMAT: RangeFormat = {
  numFmt: 'General',
  fontName: 'Calibri',
  fontSize: 11,
  bold: false,
  italic: false,
  underline: 'none',
  strike: false,
  vertAlign: 'baseline',
  fontColor: '',
  fill: { pattern: 'none', color: '', patternColor: '', gradient: null },
  hAlign: '',
  vAlign: '',
  wrap: false,
  indent: 0,
  rotation: 0,
  shrink: false,
  readingOrder: 0,
  justifyLastLine: false,
  locked: true,
  formulaHidden: false,
  merged: false,
  hasRows: true,
  hasCols: true,
  edges: {
    top: line,
    innerHorizontal: line,
    bottom: line,
    left: line,
    innerVertical: line,
    right: line,
    diagonalUp: line,
    diagonalDown: line,
  },
  normalFont: ['Calibri', 11],
  customFormats: [],
};
