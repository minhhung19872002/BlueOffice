/** Ready-made conditional formats: what the menus of Home › Conditional Formatting offer. */
import type { CfRuleSpec, CfStyle } from '@blueoffice/platform';
import { defaultBarOptions } from './cfRules';

/** Formats of the quick dialogs, by the id of their name. */
export const QUICK_FORMATS: Readonly<Record<string, CfStyle>> = {
  redFillText: { fill: 'FADBD8', fontColor: '9B1C1C' },
  yellowFillText: { fill: 'FDF0C4', fontColor: '7A5200' },
  greenFillText: { fill: 'D8F3E3', fontColor: '11603A' },
  redFill: { fill: 'FADBD8' },
  redText: { fontColor: '9B1C1C' },
  redBorder: { border: '9B1C1C' },
};

/** Rules asked for with one or two boxes, before anything is typed. */
export const QUICK_RULES = {
  greater: { kind: 'cellIs', operator: 'greaterThan', formula1: '' },
  less: { kind: 'cellIs', operator: 'lessThan', formula1: '' },
  between: { kind: 'cellIs', operator: 'between', formula1: '', formula2: '' },
  equal: { kind: 'cellIs', operator: 'equal', formula1: '' },
  text: { kind: 'containsText', text: '', match: 'containsText' },
  date: { kind: 'timePeriod', period: 'yesterday' },
  duplicate: { kind: 'duplicateValues', unique: false },
  top: { kind: 'top10', rank: 10 },
  topPercent: { kind: 'top10', rank: 10, percent: true },
  bottom: { kind: 'top10', rank: 10, bottom: true },
  bottomPercent: { kind: 'top10', rank: 10, bottom: true, percent: true },
  above: { kind: 'aboveAverage', below: false },
  below: { kind: 'aboveAverage', below: true },
} as const;
export type QuickRule = keyof typeof QUICK_RULES;

export const HIGHLIGHT_RULES = [
  'greater',
  'less',
  'between',
  'equal',
  'text',
  'date',
  'duplicate',
] as const satisfies readonly QuickRule[];
export const RANK_RULES = [
  'top',
  'topPercent',
  'bottom',
  'bottomPercent',
  'above',
  'below',
] as const satisfies readonly QuickRule[];

/** Periods of the dates rule (§18.18.82 `ST_TimePeriod`). */
export const PERIODS = [
  'yesterday',
  'today',
  'tomorrow',
  'last7Days',
  'lastWeek',
  'thisWeek',
  'nextWeek',
  'lastMonth',
  'thisMonth',
  'nextMonth',
] as const;

/** Colours of the data bar gallery (own palette). */
export const BAR_COLORS = {
  blue: '4A7BB7',
  green: '4FA36C',
  red: 'D9605B',
  orange: 'E6962E',
  teal: '2E9C9C',
  purple: '8A5BAF',
} as const;

export function barRule(color: string, gradient: boolean): CfRuleSpec {
  return {
    kind: 'dataBar',
    color,
    options: { ...defaultBarOptions(), gradient, border: gradient, borderColor: color },
  };
}

const [LOW, MID, HIGH, PLAIN, COOL] = ['F0716B', 'FCE38A', '66B97F', 'FFFFFF', '5B8FCB'];
/** Colour scales as (highest, middle, lowest). */
export const SCALES: Readonly<Record<string, readonly [string, string | null, string]>> = {
  gyr: [HIGH, MID, LOW],
  ryg: [LOW, MID, HIGH],
  gwr: [HIGH, PLAIN, LOW],
  rwg: [LOW, PLAIN, HIGH],
  bwr: [COOL, PLAIN, LOW],
  rwb: [LOW, PLAIN, COOL],
  wr: [PLAIN, null, LOW],
  rw: [LOW, null, PLAIN],
  gw: [HIGH, null, PLAIN],
  wg: [PLAIN, null, HIGH],
  gy: [HIGH, null, MID],
  yg: [MID, null, HIGH],
};

export function scaleRule(id: string): CfRuleSpec {
  const [maxColor, midColor, minColor] = SCALES[id] ?? SCALES.gyr!;
  return { kind: 'colorScale', minColor, maxColor, ...(midColor ? { midColor } : {}) };
}

/** Icon sets by what they show. */
export const ICON_GROUPS = {
  directional: [
    '3Arrows',
    '3ArrowsGray',
    '3Triangles',
    '4ArrowsGray',
    '4Arrows',
    '5ArrowsGray',
    '5Arrows',
  ],
  shapes: ['3TrafficLights1', '3TrafficLights2', '3Signs', '4TrafficLights', '4RedToBlack'],
  indicators: ['3Symbols', '3Symbols2', '3Flags'],
  ratings: ['3Stars', '4Rating', '5Quarters', '5Rating', '5Boxes'],
} as const;

export function BarPicture({ color, gradient }: { color: string; gradient: boolean }) {
  const id = `bar-${color}`;
  return (
    <svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
      <defs>
        <linearGradient id={id}>
          <stop offset="0" stopColor={`#${color}`} />
          <stop offset="1" stopColor={`#${color}`} stopOpacity="0.15" />
        </linearGradient>
      </defs>
      <rect x=".5" y=".5" width="27" height="27" fill="#fff" stroke="#b5b5b5" />
      {[8, 16, 24].map((w, i) => (
        <rect
          key={w}
          x="2.5"
          y={3 + i * 8}
          width={w - 1}
          height="6"
          fill={gradient ? `url(#${id})` : `#${color}`}
          stroke={gradient ? `#${color}` : 'none'}
          strokeWidth=".8"
        />
      ))}
    </svg>
  );
}

const mix = (a: string, b: string) =>
  [0, 2, 4]
    .map((i) =>
      Math.round((parseInt(a.slice(i, i + 2), 16) + parseInt(b.slice(i, i + 2), 16)) / 2)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('');

export function ScalePicture({ id }: { id: string }) {
  const [top, middle, low] = SCALES[id] ?? SCALES.gyr!;
  const mid = middle ?? mix(top, low);
  const bands = [top, mix(top, mid), mid, mix(mid, low), low];
  return (
    <svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
      {bands.map((c, i) => (
        <rect key={i} x="1" y={1 + i * 5.2} width="26" height="5.2" fill={`#${c}`} />
      ))}
      <rect x=".5" y=".5" width="27" height="27" fill="none" stroke="#b5b5b5" />
    </svg>
  );
}

/** One icon from its shapes (`iconPictures`). */
export function IconPicture({ shapes, size = 16 }: { shapes: string; size?: number }) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">${shapes}</svg>`;
  return (
    <img
      alt=""
      width={size}
      height={size}
      src={`data:image/svg+xml,${encodeURIComponent(svg)}`}
      draggable={false}
    />
  );
}
