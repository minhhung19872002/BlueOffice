import { useTranslation } from '@blueoffice/i18n';
import type { ParaFormat, TableEdit } from '@blueoffice/platform';
import { Icon as SetIcon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { Fragment } from 'react';
import styles from './Editor.module.css';

/** Paragraph border presets (ECMA-376 Part 1, §17.3.1.24 pBdr). */
export const PARAGRAPH_BORDER_PRESETS = [
  'bottom',
  'top',
  'left',
  'right',
  'none',
  'all',
  'outside',
  'inside',
] as const;
export type ParagraphBorderPreset = (typeof PARAGRAPH_BORDER_PRESETS)[number];

/** The choices of Borders ▾, group by group: edges, sets, inner lines and cell diagonals. */
export const BORDER_GROUPS = [
  ['bottom', 'top', 'left', 'right'],
  ['none', 'all', 'outside', 'inside'],
  ['insideH', 'insideV', 'diagonalDown', 'diagonalUp'],
] as const;
export type BorderChoice = (typeof BORDER_GROUPS)[number][number];

/** What a choice does to selected paragraphs; null: only cells have such a line. */
export function paragraphBorder(choice: BorderChoice): ParaFormat | null {
  if (choice === 'insideH') return { kind: 'borders', preset: 'inside' };
  if (choice === 'insideV' || choice === 'diagonalDown' || choice === 'diagonalUp') return null;
  return { kind: 'borders', preset: choice };
}

type Pen = NonNullable<Extract<TableEdit, { kind: 'borders' }>['pen']>;

/** What a choice does to the selected cells; `diagonals`: the lines the cell has across it. */
export function cellBorder(
  choice: BorderChoice,
  pen: Pen,
  diagonals?: readonly (unknown | null)[] | null,
): TableEdit {
  if (choice === 'diagonalDown' || choice === 'diagonalUp') {
    const down = choice === 'diagonalDown';
    return { kind: 'cellDiagonal', down, pen: diagonals?.[down ? 0 : 1] ? null : pen };
  }
  return choice === 'none'
    ? { kind: 'borders', preset: choice }
    : { kind: 'borders', preset: choice, pen };
}

const LINES: Record<BorderChoice, string> = {
  bottom: 'M1.5 14.5h13',
  top: 'M1.5 1.5h13',
  left: 'M1.5 1.5v13',
  right: 'M14.5 1.5v13',
  none: '',
  all: 'M1.5 1.5h13v13h-13zM8 1.5v13M1.5 8h13',
  outside: 'M1.5 1.5h13v13h-13z',
  inside: 'M8 1.5v13M1.5 8h13',
  insideH: 'M1.5 8h13',
  insideV: 'M8 1.5v13',
  diagonalDown: 'M1.5 1.5l13 13',
  diagonalUp: 'M1.5 14.5l13-13',
};

/** A window of four dotted cells with the lines of a choice drawn through. */
function BorderIcon({ choice }: { choice: BorderChoice }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden>
      <path
        d="M1.5 1.5h13v13h-13zM8 1.5v13M1.5 8h13"
        strokeDasharray="1 1.17"
        strokeOpacity="0.55"
      />
      {LINES[choice] && <path d={LINES[choice]} strokeWidth="1.5" />}
    </svg>
  );
}

/** One more command of Borders ▾, under the choices. */
export interface BorderMenuCommand {
  id: string;
  label: string;
  icon?: string;
  enabled?: boolean;
  checked?: boolean;
  run: () => void;
}

/** The rows of Borders ▾, on Home and on Table Design. */
export function BorderChoices({
  label,
  close,
  onPick,
  cells,
  commands,
}: {
  label: string;
  close: () => void;
  onPick: (choice: BorderChoice) => void;
  /** The borders of cells: every choice counts. */
  cells: boolean;
  /** Groups of further commands. */
  commands: BorderMenuCommand[][];
}) {
  const { t } = useTranslation();
  return (
    <div className={`${styles.menu} ${styles.borderMenu}`} role="menu" aria-label={label}>
      {BORDER_GROUPS.map((group, i) => (
        <Fragment key={group[0]}>
          {i > 0 && <hr aria-hidden="true" />}
          {group.map((choice) => (
            <button
              key={choice}
              type="button"
              role="menuitem"
              data-border={choice}
              data-command={cells ? `table.borders.${choice}` : undefined}
              disabled={!cells && !paragraphBorder(choice)}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(choice);
              }}
            >
              <BorderIcon choice={choice} />
              {t(`tableBorders.presets.${choice}`)}
            </button>
          ))}
        </Fragment>
      ))}
      {commands.map((group) => (
        <Fragment key={group[0]?.id}>
          <hr aria-hidden="true" />
          {group.map((c) => (
            <button
              key={c.id}
              type="button"
              role={c.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
              aria-checked={c.checked}
              data-border={c.id}
              disabled={c.enabled === false}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                c.run();
              }}
            >
              {c.icon ? <SetIcon name={c.icon} size={16} /> : <span style={{ width: 16 }} />}
              {c.label}
            </button>
          ))}
        </Fragment>
      ))}
    </div>
  );
}

/** The Home › Paragraph borders drop-down: of the selected paragraphs, in a table of its cells. */
export function ParagraphBordersMenu({
  disabled,
  ...menu
}: {
  disabled: boolean;
  onPick: (choice: BorderChoice) => void;
  cells: boolean;
  commands: BorderMenuCommand[][];
}) {
  const { t } = useTranslation();
  const label = t('commands.format.borders');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="paragraph-borders"
      trigger={
        <>
          <SetIcon name="format.bottomBorder" size={16} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => <BorderChoices label={label} close={close} {...menu} />}
    </Popover>
  );
}
