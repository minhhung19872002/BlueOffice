/**
 * Times on the ribbon: seconds with two digits before and after the point (02.00), with minutes
 * before them (00:02.00) for the time a slide stays. Arrow keys and the two small buttons go in
 * steps of a quarter of a second; Enter or leaving the box applies what was typed.
 */
import { Icon } from '@blueoffice/ui';
import { ChevronDown, ChevronUp } from 'lucide-react';
import { useState } from 'react';
import styles from './timeField.module.css';

/** Milliseconds. */
const STEP = 250;
/** Most a box takes: just under an hour. */
const MAX = 3_599_990;

/** `02.00`, with minutes `00:02.00`. */
export function timeText(ms: number, minutes = false): string {
  const hundredths = Math.round(ms / 10);
  const s = minutes ? hundredths % 6000 : hundredths;
  const text = (s / 100).toFixed(2).padStart(5, '0');
  return minutes ? `${String(Math.floor(hundredths / 6000)).padStart(2, '0')}:${text}` : text;
}

/** Milliseconds of `2`, `2.5`, `2,5`, `01:30` or `1:30.5`; `null` for anything else. */
export function timeOf(text: string): number | null {
  const m = /^(?:(\d{1,2}):)?(\d{1,4}(?:[.,]\d*)?|[.,]\d+)\s*s?$/i.exec(text.trim());
  if (!m) return null;
  const ms = Math.round((Number(m[1] ?? 0) * 60 + Number(m[2]!.replace(',', '.'))) * 1000);
  return ms <= MAX ? ms : null;
}

export function TimeField({
  id,
  label,
  icon,
  ms,
  min,
  minutes = false,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  icon?: string;
  ms: number | null;
  /** Seconds. */
  min: number;
  minutes?: boolean;
  disabled: boolean;
  onChange: (ms: number) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const shown = ms !== null || minutes ? timeText(ms ?? 0, minutes) : '';
  const apply = (text: string) => {
    const v = timeOf(text);
    setTyped(null);
    if (v !== null && v >= min * 1000 && v !== ms) onChange(v);
  };
  const step = (by: number) => {
    const now = (typed === null ? null : timeOf(typed)) ?? ms ?? 0;
    // On the grid of the steps, as from 0.6 to 0.75.
    const next =
      by > 0 ? Math.floor(now / STEP) * STEP + STEP : Math.ceil(now / STEP) * STEP - STEP;
    setTyped(null);
    const v = Math.min(MAX, Math.max(min * 1000, next));
    if (v !== ms) onChange(v);
  };
  const arrow = (by: 1 | -1) => (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden="true"
      disabled={disabled}
      data-testid={`${id}-${by > 0 ? 'up' : 'down'}`}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => step(by)}
    >
      {by > 0 ? <ChevronUp size={10} /> : <ChevronDown size={10} />}
    </button>
  );
  return (
    <span className={styles.field}>
      {icon && <Icon name={icon} size={16} />}
      <label htmlFor={id}>{label}</label>
      <span className={styles.box}>
        <input
          id={id}
          type="text"
          role="spinbutton"
          inputMode="decimal"
          aria-valuemin={min}
          aria-valuenow={ms === null ? undefined : ms / 1000}
          aria-valuetext={shown || undefined}
          data-testid={id}
          disabled={disabled}
          value={typed ?? shown}
          style={{ width: minutes ? 58 : 42 }}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={(e) => {
            if (typed !== null) apply(e.currentTarget.value);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') apply(e.currentTarget.value);
            else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
              e.preventDefault();
              step(e.key === 'ArrowUp' ? 1 : -1);
            } else if (e.key === 'Escape') setTyped(null);
          }}
        />
        <span className={styles.arrows}>
          {arrow(1)}
          {arrow(-1)}
        </span>
      </span>
    </span>
  );
}
