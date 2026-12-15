import { useTranslation } from '@blueoffice/i18n';
import type { TableEdit } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, Table2 } from 'lucide-react';
import styles from './Editor.module.css';

export type LookOptions = {
  headerRow: boolean;
  totalRow: boolean;
  firstColumn: boolean;
  lastColumn: boolean;
  bandedRows: boolean;
  bandedColumns: boolean;
};
export const LOOK_OPTION_KEYS: (keyof LookOptions)[] = [
  'headerRow',
  'firstColumn',
  'totalRow',
  'lastColumn',
  'bandedRows',
  'bandedColumns',
];
/** A desktop word processor's defaults for a new table (as the engine's). */
export const DEFAULT_LOOK_OPTIONS: LookOptions = {
  headerRow: true,
  totalRow: false,
  firstColumn: true,
  lastColumn: false,
  bandedRows: true,
  bandedColumns: false,
};

/**
 * Bluestar's own quick table looks, in gallery order, with the colours of their previews
 * (mirrors `bo_edit::table_tools::LOOKS` / `look_preview`).
 */
export const TABLE_LOOKS: {
  id: string;
  border: string | null;
  horizontal: boolean;
  header: string | null;
  band: string | null;
}[] = [
  { id: 'plain', border: null, horizontal: false, header: null, band: null },
  { id: 'grid', border: '000000', horizontal: false, header: null, band: null },
  { id: 'gridLight', border: 'BFBFBF', horizontal: false, header: 'F2F2F2', band: null },
  { id: 'listLight', border: '7F7F7F', horizontal: true, header: null, band: 'F2F2F2' },
  { id: 'gridBlue', border: '8FB3DE', horizontal: false, header: 'B9D2EE', band: 'E8F0FA' },
  { id: 'listBlue', border: '2B6AB8', horizontal: true, header: 'D6E4F5', band: 'EEF4FB' },
  { id: 'gridGreen', border: 'A8D08D', horizontal: false, header: 'E2EFDA', band: 'F2F8EE' },
  { id: 'gridOrange', border: 'F4B183', horizontal: false, header: 'FCE4D6', band: 'FEF4EE' },
];

/** The edit applying look `preset` with `options` to the table at the caret. */
export const lookEdit = (preset: string, options: LookOptions): TableEdit => ({
  kind: 'look',
  preset,
  options,
});

/** A 4 × 4 preview of a look shaped by the options. */
function LookPreview({ look, o }: { look: (typeof TABLE_LOOKS)[number]; o: LookOptions }) {
  const cells = [];
  for (let r = 0; r < 4; r += 1) {
    for (let c = 0; c < 4; c += 1) {
      const head =
        (o.headerRow && r === 0) ||
        (o.totalRow && r === 3) ||
        (o.firstColumn && c === 0) ||
        (o.lastColumn && c === 3);
      const band =
        (o.bandedRows && r % 2 === 1 && !(o.headerRow && r === 0)) ||
        (o.bandedColumns && c % 2 === 1);
      const fill = head ? look.header : band ? look.band : null;
      const line = look.border ? `1px solid #${look.border}` : '1px dashed transparent';
      cells.push(
        <span
          key={`${r}-${c}`}
          style={{
            background: fill ? `#${fill}` : 'transparent',
            borderTop: line,
            borderLeft: look.horizontal ? 'none' : line,
            fontWeight: head ? 700 : 400,
          }}
        />,
      );
    }
  }
  return <span className={styles.lookPreview}>{cells}</span>;
}

/** Table Design › Table Styles: the quick looks, shown with the current style options. */
export function TableStylesGallery({
  options,
  disabled,
  onPick,
}: {
  options: LookOptions;
  disabled: boolean;
  onPick: (preset: string) => void;
}) {
  const { t } = useTranslation();
  const label = t('tableStyles.label');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="table-styles"
      trigger={
        <>
          <Table2 size={16} />
          <span>{label}</span>
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.lookGrid} role="menu" aria-label={label}>
          {TABLE_LOOKS.map((l) => (
            <button
              key={l.id}
              type="button"
              role="menuitem"
              data-table-look={l.id}
              aria-label={t(`tableStyles.looks.${l.id}`)}
              title={t(`tableStyles.looks.${l.id}`)}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(l.id);
              }}
            >
              <LookPreview look={l} o={options} />
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}

/** Table Design › Table Style Options: which rows and columns stand out. */
export function TableStyleOptions({
  options,
  disabled,
  onChange,
}: {
  options: LookOptions;
  disabled: boolean;
  onChange: (o: LookOptions) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={styles.lookOptions} role="group" aria-label={t('tableStyles.options')}>
      {LOOK_OPTION_KEYS.map((k) => (
        <label key={k}>
          <input
            type="checkbox"
            data-look-option={k}
            disabled={disabled}
            checked={options[k]}
            onChange={(e) => onChange({ ...options, [k]: e.target.checked })}
          />
          {t(`tableStyles.optionNames.${k}`)}
        </label>
      ))}
    </div>
  );
}
