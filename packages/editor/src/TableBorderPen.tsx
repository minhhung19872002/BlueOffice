import { useTranslation } from '@blueoffice/i18n';
import { Popover, THEME_SLOTS, wordColor } from '@blueoffice/ui';
import { ChevronDown, Pen, Pipette } from 'lucide-react';
import type { ReactNode } from 'react';
import { ColorPalette, colorTextName, cssColor, useThemeColors } from './DocColorPalette';
import styles from './Editor.module.css';

/** The pen table borders are drawn with (§17.18.2 ST_Border, eighths of a point, RRGGBB). */
export interface TablePen {
  style: string;
  size: number;
  color: string | null;
}
export const DEFAULT_TABLE_PEN: TablePen = { style: 'single', size: 4, color: null };

const PEN_STYLES = ['single', 'double', 'dotted', 'dashed', 'thick', 'thinThickSmallGap', 'wave'];
const PEN_SIZES = [2, 4, 6, 8, 12, 18, 24, 36, 48];
/** A border `size` eighths of a point thick, drawn in its style (§17.18.2 ST_Border). */
export function BorderSample({
  style,
  size,
  width = 64,
}: {
  style: string;
  size: number;
  width?: number;
}) {
  const w = Math.max(0.75, (size / 8) * (4 / 3));
  const line = (y: number, weight: number, dash?: string) => (
    <path key={y} d={`M0 ${y}h${width}`} strokeWidth={weight} strokeDasharray={dash} />
  );
  const wave = `M0 7${Array.from({ length: Math.ceil(width / 8) }, () => 'q2 -4 4 0t4 0').join('')}`;
  const drawn: Record<string, ReactNode> = {
    double: [line(5, 1), line(9, 1)],
    dotted: line(7, w, `${w} ${w * 2}`),
    dashed: line(7, w, '5 3'),
    thick: line(7, Math.max(2.5, w)),
    thinThickSmallGap: [line(4, 1), line(8.5, 3)],
    wave: <path d={wave} strokeWidth={1} />,
  };
  return (
    <svg
      width={width}
      height="14"
      viewBox={`0 0 ${width} 14`}
      fill="none"
      stroke="currentColor"
      aria-hidden="true"
    >
      {drawn[style] ?? line(7, w)}
    </svg>
  );
}

/** A list of lines, the one in use on its button. */
function LineList({
  label,
  testId,
  disabled,
  value,
  lines,
  onPick,
}: {
  label: string;
  testId: string;
  disabled: boolean;
  value: string;
  lines: { id: string; name: string; style: string; size: number; caption?: string }[];
  onPick: (id: string) => void;
}) {
  const now = lines.find((l) => l.id === value);
  return (
    <Popover
      label={now ? `${label}: ${now.name}` : label}
      testId={testId}
      menuId={testId}
      disabled={disabled}
      className={styles.penBox}
      trigger={
        <>
          {now?.caption && <span className={styles.penCaption}>{now.caption}</span>}
          {now && <BorderSample style={now.style} size={now.size} width={now.caption ? 40 : 72} />}
          <ChevronDown size={12} aria-hidden="true" />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          {lines.map((l) => (
            <button
              key={l.id}
              type="button"
              role="menuitemradio"
              aria-checked={l.id === value}
              aria-label={l.name}
              title={l.name}
              className={styles.penLine}
              data-choice={l.id}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(l.id);
              }}
            >
              {l.caption && <span className={styles.penCaption}>{l.caption}</span>}
              <BorderSample style={l.style} size={l.size} width={110} />
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}

/** A line weight as word processors write it: ¼, ½, 1½. */
export function pointsText(points: number): string {
  const whole = Math.floor(points);
  const part = { 0.25: '¼', 0.5: '½', 0.75: '¾' }[points - whole];
  return part ? `${whole || ''}${part}` : String(points);
}

/** Table Design › Borders: line style, weight and pen colour. */
export function TablePenControls({
  pen,
  disabled,
  onChange,
}: {
  pen: TablePen;
  disabled: boolean;
  onChange: (pen: TablePen) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.penControls} role="group" aria-label={t('tableBorders.pen')}>
      <LineList
        label={t('tableBorders.lineStyle')}
        testId="table-pen-style"
        disabled={disabled}
        value={pen.style}
        lines={PEN_STYLES.map((style) => ({
          id: style,
          name: t(`paragraphBordersDialog.styles.${style}`),
          style,
          size: 6,
        }))}
        onPick={(style) => onChange({ ...pen, style })}
      />
      <LineList
        label={t('tableBorders.lineWeight')}
        testId="table-pen-size"
        disabled={disabled}
        value={String(pen.size)}
        lines={PEN_SIZES.map((size) => {
          const name = `${t('docRibbon.table.points', { n: pointsText(size / 8) })}`;
          return { id: String(size), name, caption: name, style: 'single', size };
        })}
        onPick={(size) => onChange({ ...pen, size: Number(size) })}
      />
      <Popover
        label={t('tableBorders.penColor')}
        testId="table-pen-color"
        menuId="table-pen-color"
        disabled={disabled}
        className={styles.penBox}
        trigger={
          <>
            <span className={styles.penColor}>
              <Pen size={14} aria-hidden="true" />
              <span style={{ background: cssColor(pen.color, 'currentColor') }} />
            </span>
            <span className={styles.penName}>{t('tableBorders.penColor')}</span>
            <ChevronDown size={12} aria-hidden="true" />
          </>
        }
      >
        {(close) => (
          <ColorPalette
            kind="color"
            value={pen.color}
            testId="table-pen-palette"
            onPick={(color) => {
              close();
              onChange({ ...pen, color });
            }}
          />
        )}
      </Popover>
    </div>
  );
}

/** Lines of the ready-made pens: a row of Border Styles each. */
export const PRESET_LINES: [style: string, size: number][] = [
  ['single', 4],
  ['single', 12],
  ['single', 18],
  ['double', 4],
];

/** Border Styles ▾: ready-made pens, a column for black and each accent of the theme. */
export function PenPresets({
  onPick,
  onSample,
}: {
  onPick: (pen: TablePen) => void;
  /** Border Sampler: the pen of a line clicked in the document. */
  onSample: () => void;
}) {
  const { t } = useTranslation();
  const theme = useThemeColors();
  const colors = [
    null,
    ...(theme
      ? THEME_SLOTS.filter((s) => s.startsWith('accent')).map((slot) =>
          wordColor({ rgb: theme[slot], slot }),
        )
      : []),
  ];
  return (
    <div
      className={styles.penPresets}
      role="menu"
      aria-label={t('docRibbon.table.borderStyles')}
      style={{ gridTemplateColumns: `repeat(${colors.length}, 44px)` }}
    >
      {PRESET_LINES.flatMap(([style, size]) =>
        colors.map((color) => {
          const name = [
            t(`paragraphBordersDialog.styles.${style}`),
            t('docRibbon.table.points', { n: pointsText(size / 8) }),
            color ? colorTextName(color, t) : t('colorPicker.automatic'),
          ].join(', ');
          return (
            <button
              key={`${style}${size}${color ?? ''}`}
              type="button"
              role="menuitem"
              data-choice={`${style}:${size}:${color ?? 'auto'}`}
              aria-label={name}
              title={name}
              style={{ color: cssColor(color, 'inherit') }}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onPick({ style, size, color })}
            >
              <BorderSample style={style} size={size} width={32} />
            </button>
          );
        }),
      )}
      <button
        type="button"
        role="menuitem"
        className={styles.penSampler}
        data-command="table.borderSampler"
        onMouseDown={(e) => e.preventDefault()}
        onClick={onSample}
      >
        <Pipette size={16} aria-hidden="true" />
        {t('docRibbon.table.borderSampler')}
      </button>
    </div>
  );
}
