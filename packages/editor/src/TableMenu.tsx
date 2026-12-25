import { useTranslation } from '@blueoffice/i18n';
import { Icon } from '@blueoffice/ui';
import { ChevronRight } from 'lucide-react';
import { useState, type KeyboardEvent, type ReactNode } from 'react';
import styles from './Editor.module.css';
import { QUICK_TABLES, type QuickTable } from './QuickTables';

const COLS = 10;
const ROWS = 8;

export interface TableMenuEntry {
  id: string;
  label: string;
  icon: ReactNode;
  enabled?: boolean;
  onSelect: () => void;
}

/**
 * Insert › Table: the size grid (10 × 8, the size under the pointer in the title), the table
 * commands and the quick tables, as desktop word processors list them.
 */
export function TableMenu({
  entries,
  close,
  onInsert,
  onQuick,
}: {
  entries: TableMenuEntry[];
  close: () => void;
  onInsert: (cols: number, rows: number) => void;
  onQuick: (kind: QuickTable) => void;
}) {
  const { t } = useTranslation();
  /** Columns and rows under the pointer or the focus (0: none yet). */
  const [[cols, rows], setAt] = useState<[number, number]>([0, 0]);
  const [quick, setQuick] = useState(false);
  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const step: [number, number] | undefined = {
      ArrowLeft: [-1, 0] as [number, number],
      ArrowRight: [1, 0] as [number, number],
      ArrowUp: [0, -1] as [number, number],
      ArrowDown: [0, 1] as [number, number],
    }[e.key];
    if (!step) return;
    const c = cols + step[0];
    const r = rows + step[1];
    // Past the first or last row the arrows walk on through the menu.
    if (r < 1 || r > ROWS) {
      if (r > ROWS) {
        e.preventDefault();
        e.stopPropagation();
        e.currentTarget.parentElement?.querySelector<HTMLElement>('[data-command]')?.focus();
      }
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget
      .querySelector<HTMLElement>(`[data-cell="${Math.min(COLS, Math.max(1, c))}x${r}"]`)
      ?.focus();
  };
  return (
    <div className={styles.menu} role="group" aria-label={t('commands.insert.table')}>
      <div className={styles.tableGridTitle} data-testid="table-grid-title" aria-live="polite">
        {cols ? t('docRibbon.tableGridSize', { cols, rows }) : t('docRibbon.tableGridTitle')}
      </div>
      <div
        className={styles.tableGrid}
        role="grid"
        aria-label={t('docRibbon.tableGridTitle')}
        data-testid="table-grid"
        onKeyDown={move}
        onPointerLeave={() => setAt([0, 0])}
      >
        {Array.from({ length: ROWS }, (_, r) => (
          <div key={r} role="row">
            {Array.from({ length: COLS }, (_, c) => (
              <button
                key={c}
                type="button"
                role="gridcell"
                tabIndex={c + 1 === Math.max(1, cols) && r + 1 === Math.max(1, rows) ? 0 : -1}
                data-cell={`${c + 1}x${r + 1}`}
                data-on={c < cols && r < rows ? 'true' : undefined}
                aria-label={t('docRibbon.tableGridSize', { cols: c + 1, rows: r + 1 })}
                onMouseDown={(e) => e.preventDefault()}
                onPointerEnter={() => setAt([c + 1, r + 1])}
                onFocus={() => setAt([c + 1, r + 1])}
                onClick={() => {
                  close();
                  onInsert(c + 1, r + 1);
                }}
              />
            ))}
          </div>
        ))}
      </div>
      {entries.map((m) => (
        <button
          key={m.id}
          type="button"
          className={styles.dropItem}
          data-command={m.id}
          disabled={m.enabled === false}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            m.onSelect();
          }}
        >
          {m.icon}
          {m.label}
        </button>
      ))}
      <button
        type="button"
        className={styles.dropItem}
        data-testid="quick-tables"
        aria-expanded={quick}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setQuick((q) => !q)}
      >
        <Icon name="doc.quickTables" size={16} />
        {t('quickTables.title')}
        <ChevronRight
          size={12}
          aria-hidden="true"
          style={{ marginLeft: 'auto', transform: quick ? 'rotate(90deg)' : undefined }}
        />
      </button>
      {quick &&
        QUICK_TABLES.map((kind) => (
          <button
            key={kind}
            type="button"
            className={styles.quickTable}
            data-quick-table={kind}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              onQuick(kind);
            }}
          >
            {t(`quickTables.kinds.${kind}`)}
          </button>
        ))}
    </div>
  );
}
