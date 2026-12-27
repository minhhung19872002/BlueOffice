import { ChevronDown } from 'lucide-react';
import type { HTMLAttributes, ReactNode } from 'react';
import { Popover } from './Popover';
import styles from './StyleStrip.module.css';

/** A choice of a gallery with its preview. */
export interface StripChoice {
  id: string;
  label: string;
  preview: ReactNode;
}

/** Choices left when the group is short of room (the style sheet hides the others). */
const SHORT = 4;

/**
 * The choices to show on the ribbon: the row of the whole gallery (`count` a row, `lead` cells
 * such as "None" before the first choice) with the current one, or a run that has it among the
 * first `SHORT`, so that it stays visible when the group shrinks.
 */
export function stripRun<T extends { id: string }>(
  choices: readonly T[],
  current: string | null | undefined,
  count: number,
  lead = 0,
): T[] {
  const at = Math.max(
    0,
    choices.findIndex((c) => c.id === current),
  );
  const cell = at + lead;
  const row = cell - (cell % count);
  const start = Math.max(0, (cell - row < SHORT ? row : cell - (cell % SHORT)) - lead);
  return choices.slice(start, start + count);
}

/**
 * A style gallery on the ribbon, as desktop office apps show it: a strip of previews that
 * apply at a click, and a small arrow opening the whole gallery.
 */
export function StyleStrip({
  label,
  choices,
  current,
  count,
  onPick,
  hover,
  disabled,
  testId,
  lead,
  wide,
  tall,
  children,
}: {
  /** Name of the gallery (the strip and its arrow). */
  label: string;
  choices: readonly StripChoice[];
  current?: string | null;
  /** Previews on the ribbon while there is room. */
  count: number;
  onPick: (id: string) => void;
  /** Handlers of a preview on the ribbon that show the choice in the document. */
  hover?: (id: string) => HTMLAttributes<HTMLButtonElement>;
  disabled?: boolean;
  /** Test id of the arrow; a preview gets `<testId>-strip-<id>`. */
  testId: string;
  /** Cells before the first choice in the gallery's first row ("None"). */
  lead?: number;
  /** Wider previews (charts). */
  wide?: boolean;
  /** Wide previews over the whole height of the ribbon (table styles). */
  tall?: boolean;
  /** The whole gallery. */
  children: (close: () => void) => ReactNode;
}) {
  return (
    <div
      className={`${styles.strip} ${wide || tall ? styles.wide : ''} ${tall ? styles.tall : ''}`}
      role="group"
      aria-label={label}
    >
      {stripRun(choices, current, count, lead).map((c) => (
        <button
          key={c.id}
          type="button"
          className={styles.choice}
          title={c.label}
          aria-label={c.label}
          aria-pressed={current === undefined ? undefined : c.id === current}
          disabled={disabled}
          data-testid={`${testId}-strip-${c.id}`}
          // The document keeps the keyboard.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onPick(c.id)}
          {...hover?.(c.id)}
        >
          {c.preview}
        </button>
      ))}
      <Popover
        label={label}
        testId={testId}
        disabled={disabled}
        className={styles.more}
        trigger={<ChevronDown size={14} aria-hidden="true" />}
      >
        {children}
      </Popover>
    </div>
  );
}
