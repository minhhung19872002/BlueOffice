/**
 * Controls of a format pane as in desktop editors: sections that fold, kinds as radio buttons,
 * amounts with arrows and — for percentages — a slider. One change is one command: a slider
 * reports when it is let go, a box on Enter, its arrows or when it loses the focus.
 */
import { ChevronDown, ChevronRight } from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { parseNumber } from '../chart/ChartFormatPane';
import styles from './paneControls.module.css';

export function Fold({
  title,
  testId,
  children,
}: {
  title: string;
  testId: string;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(true);
  const id = useId();
  return (
    <section className={styles.fold} aria-labelledby={id}>
      <button
        id={id}
        type="button"
        className={styles.head}
        aria-expanded={open}
        data-testid={testId}
        onClick={() => setOpen(!open)}
      >
        {open ? (
          <ChevronDown size={14} aria-hidden="true" />
        ) : (
          <ChevronRight size={14} aria-hidden="true" />
        )}
        {title}
      </button>
      {open && <div className={styles.body}>{children}</div>}
    </section>
  );
}

/** A choice of a few kinds, all of them seen. */
export function Radios({
  label,
  value,
  options,
  onChange,
  testId,
}: {
  label: string;
  value: string;
  options: [string, string][];
  onChange: (v: string) => void;
  testId: string;
}) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label={label} className={styles.radios} data-testid={testId}>
      {options.map(([v, text]) => (
        <label key={v}>
          <input
            type="radio"
            name={name}
            data-testid={`${testId}-${v}`}
            checked={v === value}
            onChange={() => onChange(v)}
          />
          <span>{text}</span>
        </label>
      ))}
    </div>
  );
}

const SLIDER_KEYS = /^(Arrow|Page|Home|End)/;

/** A number between two bounds with its unit; percentages have a slider as well. */
export function Amount({
  label,
  value,
  unit = '',
  step = 1,
  min,
  max,
  testId,
  onSet,
}: {
  label: string;
  value: number;
  unit?: '' | '%' | 'pt' | '°';
  step?: number;
  min: number;
  max: number;
  testId: string;
  onSet: (v: number) => void;
}) {
  // What is typed, or where the slider is while it moves; the value otherwise.
  const [typed, setTyped] = useState<string | null>(null);
  const [slid, setSlid] = useState<number | null>(null);
  const show = (n: number) => `${n}${unit === 'pt' ? ' pt' : unit}`;
  const read = (s: string) => parseNumber(s.replace(/(%|°|pt)\s*$/i, '').trim());
  const send = (n: number) => {
    const v = Math.min(max, Math.max(min, Number(n.toFixed(2))));
    if (v !== value) onSet(v);
  };
  const commit = () => {
    const n = typed === null ? null : read(typed);
    setTyped(null);
    if (n !== null) send(n);
  };
  const turn = (dir: 1 | -1) => {
    const from = (typed === null ? null : read(typed)) ?? value;
    setTyped(null);
    send(from + dir * step);
  };
  const drop = () => {
    if (slid !== null) send(slid);
    setSlid(null);
  };
  return (
    <div className={styles.amount}>
      <span aria-hidden="true">{label}</span>
      {unit === '%' && (
        <input
          type="range"
          aria-label={label}
          data-testid={`${testId}-slider`}
          min={min}
          max={max}
          value={slid ?? value}
          onChange={(e) => setSlid(Number(e.target.value))}
          onPointerUp={drop}
          onKeyUp={(e) => SLIDER_KEYS.test(e.key) && drop()}
          onBlur={drop}
        />
      )}
      <span className={styles.spin}>
        <input
          type="text"
          role="spinbutton"
          inputMode="decimal"
          autoComplete="off"
          aria-label={label}
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={value}
          aria-valuetext={show(value)}
          data-testid={testId}
          value={typed ?? show(slid ?? value)}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commit();
            else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
              e.preventDefault();
              turn(e.key === 'ArrowUp' ? 1 : -1);
            }
          }}
        />
        <span className={styles.arrows} aria-hidden="true">
          <button type="button" tabIndex={-1} data-testid={`${testId}-up`} onClick={() => turn(1)}>
            <svg viewBox="0 0 8 5" width="8" height="5">
              <path d="M1 4 4 1l3 3z" fill="currentColor" />
            </svg>
          </button>
          <button
            type="button"
            tabIndex={-1}
            data-testid={`${testId}-down`}
            onClick={() => turn(-1)}
          >
            <svg viewBox="0 0 8 5" width="8" height="5">
              <path d="M1 1l3 3 3-3z" fill="currentColor" />
            </svg>
          </button>
        </span>
      </span>
    </div>
  );
}
