import { useTranslation } from '@blueoffice/i18n';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import type { EditCommand } from '@blueoffice/platform';
import styles from './Editor.module.css';
import { lookEdit, type LookOptions } from './TableStyles';

export const QUICK_TABLES = ['list', 'matrix', 'subheads', 'calendar'] as const;
export type QuickTable = (typeof QUICK_TABLES)[number];

/** Days of `month` (0-based) of `year` in weeks starting on Monday; '' outside the month. */
export function calendarWeeks(year: number, month: number): string[][] {
  const first = new Date(year, month, 1);
  const days = new Date(year, month + 1, 0).getDate();
  const lead = (first.getDay() + 6) % 7;
  const cells = [
    ...Array.from({ length: lead }, () => ''),
    ...Array.from({ length: days }, (_, i) => String(i + 1)),
  ];
  while (cells.length % 7) cells.push('');
  const weeks: string[][] = [];
  for (let i = 0; i < cells.length; i += 7) weeks.push(cells.slice(i, i + 7));
  return weeks;
}

/** A ready-made table: an optional title paragraph, its cells (first row = header) and look. */
export interface QuickTableSpec {
  title?: string;
  rows: string[][];
  look: string;
}

/** The sample content of a quick table in the person's language. */
export function quickTableSpec(
  kind: QuickTable,
  text: (key: string) => string,
  language: string,
  today = new Date(),
): QuickTableSpec {
  if (kind === 'calendar') {
    const title = new Intl.DateTimeFormat(language, { month: 'long', year: 'numeric' }).format(
      today,
    );
    // 2024-01-01 is a Monday.
    const weekday = new Intl.DateTimeFormat(language, { weekday: 'short' });
    const names = Array.from({ length: 7 }, (_, i) => weekday.format(new Date(2024, 0, 1 + i)));
    return {
      title,
      rows: [names, ...calendarWeeks(today.getFullYear(), today.getMonth())],
      look: 'gridBlue',
    };
  }
  const [head = '', ...lines] = text(`quickTables.data.${kind}`).split('\n');
  const cols = head.split('|').length;
  const rows = [head, ...lines].map((l) => {
    // "# Title": a subheading row, its title in the first cell.
    const cells = l.startsWith('# ') ? [l.slice(2)] : l.split('|');
    return Array.from({ length: cols }, (_, i) => cells[i] ?? '');
  });
  return { rows, look: kind === 'matrix' ? 'gridLight' : 'listBlue' };
}

/**
 * The editing commands that build a quick table at the caret: the title, the table, the
 * cells typed one after another (Tab moves to the next cell), then the look.
 */
export function quickTableCommands(spec: QuickTableSpec, options: LookOptions): EditCommand[] {
  const out: EditCommand[] = [];
  if (spec.title) out.push({ cmd: 'insertText', text: spec.title }, { cmd: 'splitParagraph' });
  const cols = spec.rows[0]?.length ?? 0;
  out.push({ cmd: 'insertTable', rows: spec.rows.length, cols });
  spec.rows.forEach((row, r) =>
    row.forEach((cell, c) => {
      if (r || c) out.push({ cmd: 'tab' });
      if (cell) out.push({ cmd: 'insertText', text: cell });
    }),
  );
  out.push({ cmd: 'tableEdit', edit: lookEdit(spec.look, options) });
  return out;
}

/** Insert › Table › Quick Tables: ready-made tables. */
export function QuickTablesMenu({
  disabled,
  onPick,
}: {
  disabled: boolean;
  onPick: (kind: QuickTable) => void;
}) {
  const { t } = useTranslation();
  const label = t('quickTables.title');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="quick-tables"
      trigger={
        <>
          {/* Icon only, beside Convert to table and Draw table; the name is the tooltip. */}
          <Icon name="doc.quickTables" size={20} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          {QUICK_TABLES.map((kind) => (
            <button
              key={kind}
              type="button"
              role="menuitem"
              data-quick-table={kind}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(kind);
              }}
            >
              {t(`quickTables.kinds.${kind}`)}
            </button>
          ))}
        </div>
      )}
    </Popover>
  );
}
