/** Drawings and small controls of the Format Cells pages. */
import { useTranslation } from '@blueoffice/i18n';
import type { ReactNode } from 'react';
import styles from './formatCells.module.css';
import { hexOf } from '../themeColor';

/** Line styles (§18.18.3), in the two columns of the list. */
export const LINE_STYLES = [
  '',
  'hair',
  'dotted',
  'dashDotDot',
  'dashDot',
  'dashed',
  'thin',
  'mediumDashDotDot',
  'slantDashDot',
  'mediumDashDot',
  'mediumDashed',
  'medium',
  'thick',
  'double',
] as const;

const DASHES: Record<string, string> = {
  hair: '1 1',
  dotted: '2 2',
  dashDotDot: '8 2 2 2 2 2',
  dashDot: '8 2 2 2',
  dashed: '4 2',
  mediumDashDotDot: '8 3 3 3 3 3',
  slantDashDot: '9 2 4 2',
  mediumDashDot: '9 3 3 3',
  mediumDashed: '8 4',
};
const thickness = (style: string) =>
  style === 'thick' ? 3 : style.startsWith('medium') || style === 'slantDashDot' ? 2 : 1;

/** A border line from one point to another. */
export function BorderLine({
  style,
  color,
  x1,
  y1,
  x2,
  y2,
}: {
  style: string;
  color: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}) {
  if (!style) return null;
  const stroke = color ? `#${hexOf(color)}` : '#000';
  if (style === 'double') {
    // Two lines beside the way of the line.
    const long = Math.hypot(x2 - x1, y2 - y1) || 1;
    const [nx, ny] = [(-(y2 - y1) / long) * 1.25, ((x2 - x1) / long) * 1.25];
    return (
      <g stroke={stroke} strokeWidth="1">
        <line x1={x1 + nx} y1={y1 + ny} x2={x2 + nx} y2={y2 + ny} />
        <line x1={x1 - nx} y1={y1 - ny} x2={x2 - nx} y2={y2 - ny} />
      </g>
    );
  }
  return (
    <line
      x1={x1}
      y1={y1}
      x2={x2}
      y2={y2}
      stroke={stroke}
      strokeWidth={thickness(style)}
      strokeDasharray={DASHES[style]}
    />
  );
}

/** Pattern styles (§18.18.55), in the order of the list. */
export const PATTERNS = [
  'solid',
  'darkGray',
  'mediumGray',
  'lightGray',
  'gray125',
  'gray0625',
  'darkHorizontal',
  'darkVertical',
  'darkDown',
  'darkUp',
  'darkGrid',
  'darkTrellis',
  'lightHorizontal',
  'lightVertical',
  'lightDown',
  'lightUp',
  'lightGrid',
  'lightTrellis',
] as const;

const DENSITY: Record<string, number> = {
  darkGray: 0.75,
  mediumGray: 0.5,
  lightGray: 0.25,
  gray125: 0.125,
  gray0625: 0.0625,
};

/** A pattern as a CSS background, close to how the sheet draws it. */
export function patternCss(pattern: string, color: string, patternColor: string): string {
  const fg = patternColor ? `#${hexOf(patternColor)}` : '#000';
  const bg = color ? `#${hexOf(color)}` : '#fff';
  if (pattern === 'none') return color ? bg : '#fff';
  if (pattern === 'solid') return bg;
  const density = DENSITY[pattern];
  if (density !== undefined) return `color-mix(in srgb, ${fg} ${density * 100}%, ${bg})`;
  const w = pattern.startsWith('dark') ? 2 : 1;
  const kind = pattern.replace(/^(dark|light)/, '');
  const stripes = (angle: number) =>
    `repeating-linear-gradient(${angle}deg, ${fg} 0 ${w}px, transparent ${w}px 4px)`;
  const angles: Record<string, number[]> = {
    Horizontal: [0],
    Vertical: [90],
    Down: [45],
    Up: [135],
    Grid: [0, 90],
    Trellis: [45, 135],
  };
  return `${(angles[kind] ?? []).map(stripes).join(', ')}, ${bg}`;
}

/** A framed sample. */
export const Sample = ({ children, testId }: { children?: ReactNode; testId?: string }) => (
  <div className={styles.sample} data-testid={testId}>
    {children}
  </div>
);

/** A box to type in over the list of its choices. */
export function ComboList({
  label,
  value,
  text,
  options,
  onText,
  onPick,
  testId,
  width,
  readOnly,
  rows = 6,
}: {
  label: string;
  /** The chosen option (`null`: none of them). */
  value: string | null;
  text: string;
  options: readonly { value: string; label: string }[];
  onText?: (text: string) => void;
  onPick: (value: string) => void;
  testId: string;
  width?: number;
  readOnly?: boolean;
  rows?: number;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.combo} style={width ? { width, flex: 'none' } : undefined}>
      <input
        type="text"
        aria-label={label}
        data-testid={testId}
        autoComplete="off"
        spellCheck={false}
        readOnly={readOnly}
        value={text}
        onChange={(e) => onText?.(e.target.value)}
      />
      <select
        size={rows}
        aria-label={`${label} (${t('sheetDlg.fc.list')})`}
        data-testid={`${testId}-list`}
        value={value ?? ''}
        onChange={(e) => onPick(e.target.value)}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </div>
  );
}
