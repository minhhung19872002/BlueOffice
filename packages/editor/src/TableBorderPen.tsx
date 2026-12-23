import { useTranslation } from '@blueoffice/i18n';
import type { TableEdit } from '@blueoffice/platform';
import styles from './Editor.module.css';

/** The pen table borders are drawn with (§17.18.2 ST_Border, eighths of a point, RRGGBB). */
export interface TablePen {
  style: string;
  size: number;
  color: string | null;
}
export const DEFAULT_TABLE_PEN: TablePen = { style: 'single', size: 4, color: null };

/** Border Styles ▾: ready-made pens. */
export const PEN_PRESETS: TablePen[] = [null, '2F6DB5', '3F8F5B', 'C8641B'].flatMap((color) =>
  [4, 12, 18].map((size) => ({ style: 'single', size, color })),
);

const PEN_STYLES = ['single', 'double', 'dotted', 'dashed', 'thick', 'thinThickSmallGap', 'wave'];
const PEN_SIZES = [2, 4, 6, 8, 12, 18, 24, 36, 48];
type Preset = Extract<TableEdit, { kind: 'borders' }>['preset'];
export const PRESETS: Preset[] = [
  'bottom',
  'top',
  'left',
  'right',
  'none',
  'all',
  'outside',
  'inside',
  'insideH',
  'insideV',
];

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
      <select
        aria-label={t('tableBorders.lineStyle')}
        title={t('tableBorders.lineStyle')}
        data-testid="table-pen-style"
        disabled={disabled}
        value={pen.style}
        onChange={(e) => onChange({ ...pen, style: e.target.value })}
      >
        {PEN_STYLES.map((s) => (
          <option key={s} value={s}>
            {t(`paragraphBordersDialog.styles.${s}`)}
          </option>
        ))}
      </select>
      <select
        aria-label={t('tableBorders.lineWeight')}
        title={t('tableBorders.lineWeight')}
        data-testid="table-pen-size"
        disabled={disabled}
        value={String(pen.size)}
        onChange={(e) => onChange({ ...pen, size: Number(e.target.value) })}
      >
        {PEN_SIZES.map((w) => (
          <option key={w} value={String(w)}>
            {`${w / 8} pt`}
          </option>
        ))}
      </select>
      <label className={styles.penColor} title={t('tableBorders.penColor')}>
        <span>{t('tableBorders.penColor')}</span>
        <input
          type="color"
          data-testid="table-pen-color"
          disabled={disabled}
          value={`#${pen.color ?? '000000'}`}
          onChange={(e) => onChange({ ...pen, color: e.target.value.slice(1).toUpperCase() })}
        />
      </label>
    </div>
  );
}
