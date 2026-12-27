import { useTranslation } from '@blueoffice/i18n';
import type { TableEdit } from '@blueoffice/platform';
import { startTransition, useRef, useState } from 'react';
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
 * (as `bo_edit::table_tools::LOOKS` / `look_preview`; the grid of a new table comes first).
 */
export const TABLE_LOOKS: {
  id: string;
  border: string | null;
  horizontal: boolean;
  header: string | null;
  band: string | null;
}[] = [
  { id: 'grid', border: '000000', horizontal: false, header: null, band: null },
  { id: 'plain', border: null, horizontal: false, header: null, band: null },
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

/** Rows and columns of a preview. */
const CELLS = 5;

/** A preview of a look shaped by the options. */
export function LookPreview({ look, o }: { look: (typeof TABLE_LOOKS)[number]; o: LookOptions }) {
  const cells = [];
  for (let r = 0; r < CELLS; r += 1) {
    for (let c = 0; c < CELLS; c += 1) {
      const head =
        (o.headerRow && r === 0) ||
        (o.totalRow && r === CELLS - 1) ||
        (o.firstColumn && c === 0) ||
        (o.lastColumn && c === CELLS - 1);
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

/** A quick table style (`''`: a style of the document) and its options. */
export interface TableLookChoice {
  preset: string;
  options: LookOptions;
}

/**
 * The look last applied (this session), and the one just chosen while its command runs: the boxes
 * follow the press at once, and a second press counts from the first one, not from what the
 * document still says.
 */
export function useTableLook() {
  const [look, setLook] = useState<TableLookChoice>({
    preset: 'grid',
    options: DEFAULT_LOOK_OPTIONS,
  });
  const [ahead, setAhead] = useState<TableLookChoice | null>(null);
  const running = useRef(0);
  const onLook = (next: TableLookChoice, applied: Promise<unknown>) => {
    setLook({ preset: next.preset || look.preset, options: next.options });
    setAhead(next);
    running.current += 1;
    const done = () => {
      running.current -= 1;
      // In a transition: drawn together with the document's answer (`useDeferredStore`).
      if (running.current === 0) startTransition(() => setAhead(null));
    };
    void applied.then(done, done);
  };
  return { look, ahead, onLook };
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
