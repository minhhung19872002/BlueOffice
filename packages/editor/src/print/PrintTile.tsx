/**
 * A setting of the Print page: its picture, the choice made and a line that says what it does.
 * A click or an arrow key opens the list of choices, which reads the same way.
 */
import { ChevronDown } from 'lucide-react';
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import own from './PrintPanel.module.css';

export interface PrintChoice {
  value: string;
  label: string;
  /** What it does, or its measures. */
  detail?: string;
  icon?: ReactNode;
}

export interface PrintTileProps {
  /** `data-testid` is `print-<id>`, a choice in the list `print-<id>-<value>`. */
  id: string;
  /** Name of the setting (read aloud, not shown). */
  label: string;
  value: string;
  choices: readonly PrintChoice[];
  onChange: (value: string) => void;
  /** Shown while `value` is none of the choices. */
  other?: Omit<PrintChoice, 'value'>;
  /** More under the choices, such as the dialog with every measure. */
  more?: { label: string; onSelect: () => void };
}

export function PrintTile({ id, label, value, choices, onChange, other, more }: PrintTileProps) {
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const ids = useId();
  const chosen = choices.findIndex((c) => c.value === value);
  const shown = choices[chosen] ?? other;
  const count = choices.length + (more ? 1 : 0);

  const show = () => {
    setAt(Math.max(0, chosen));
    setOpen(true);
  };
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  const pick = (i: number) => {
    close();
    const c = choices[i];
    if (!c) more?.onSelect();
    else if (c.value !== value) onChange(c.value);
  };
  useEffect(() => {
    if (!open) return undefined;
    list.current?.focus();
    const away = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('mousedown', away, true);
    return () => window.removeEventListener('mousedown', away, true);
  }, [open]);
  useEffect(() => {
    if (open) list.current?.children[at]?.scrollIntoView?.({ block: 'nearest' });
  }, [open, at]);

  const onListKey = (e: KeyboardEvent) => {
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: count - 1 }[e.key];
    if (to !== undefined) setAt(Math.min(count - 1, Math.max(0, to)));
    else if (e.key === 'Enter' || e.key === ' ') pick(at);
    else if (e.key === 'Escape') close();
    else if (e.key === 'Tab') {
      setOpen(false);
      return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const face = (c: Omit<PrintChoice, 'value'> | undefined) => (
    <>
      <span className={own.tileIcon} aria-hidden>
        {c?.icon}
      </span>
      <span className={own.tileText}>
        <span>{c?.label}</span>
        {c?.detail && <span className={own.tileDetail}>{c.detail}</span>}
      </span>
    </>
  );
  return (
    <div className={own.tileBox} ref={box}>
      <button
        ref={button}
        type="button"
        className={own.tile}
        data-testid={`print-${id}`}
        data-value={value}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={[`${label}: ${shown?.label ?? ''}`, shown?.detail].filter(Boolean).join(', ')}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
          e.preventDefault();
          show();
        }}
      >
        {face(shown)}
        <ChevronDown size={14} aria-hidden />
      </button>
      {open && (
        <ul
          ref={list}
          role="listbox"
          tabIndex={-1}
          aria-label={label}
          aria-activedescendant={`${ids}-${at}`}
          className={own.tileList}
          onKeyDown={onListKey}
        >
          {choices.map((c, i) => (
            // The list has the focus and its keys.
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events
            <li
              key={c.value}
              id={`${ids}-${i}`}
              role="option"
              aria-selected={i === chosen}
              data-active={i === at || undefined}
              data-testid={`print-${id}-${c.value}`}
              onMouseMove={() => i !== at && setAt(i)}
              onClick={() => pick(i)}
            >
              {face(c)}
            </li>
          ))}
          {more && (
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events
            <li
              id={`${ids}-${choices.length}`}
              role="option"
              aria-selected={false}
              className={own.tileMore}
              data-active={at === choices.length || undefined}
              data-testid={`print-${id}-more`}
              onMouseMove={() => at !== choices.length && setAt(choices.length)}
              onClick={() => pick(choices.length)}
            >
              {more.label}
            </li>
          )}
        </ul>
      )}
    </div>
  );
}

/** Lines of the small pictures, on a field of 32 units. */
const PICTURES = {
  sheet: 'M4 6h24v20H4zM4 12h24M4 18h24M12 6v20M20 6v20',
  sheets: 'M8 4h20v16H8zM8 9h20M8 14h20M15 4v16M22 4v16M4 9v15h20',
  cells: 'M4 6h24v20H4zM4 12h24M4 18h24M12 6v20M20 6v20M12 12h8v6h-8z',
  page: 'M8 3h11l5 5v21H8zM19 3v5h5M11 13h10M11 17h10M11 21h10M11 25h6',
  pages: 'M5 7h13v18H5zM22 9v18H9M26 11v18H13M8 12h7M8 16h7M8 20h7',
  marked: 'M8 3h16v26H8zM11 9h10M11 23h10M11 13h10v6H11z',
  range: 'M8 3h16v26H8zM12 20h2M17 20h3M12 10h8M12 14h8',
  collated: 'M3 9h8v12H3zM13 9h8v12h-8zM23 9h6v12h-6M5 12h4M15 12h4',
  grouped: 'M3 7h9v13H3zM6 23h9V10M17 7h9v13h-9zM20 23h9V10',
  portrait: 'M9 4h14v24H9zM12 9h8M12 13h8M12 17h8',
  landscape: 'M4 9h24v14H4zM8 13h16M8 17h16',
  paper: 'M9 4h14v24H9z',
  margins: 'M7 4h18v24H7zM11 4v24M21 4v24M7 8h18M7 24h18',
  actual: 'M8 4h16v24H8zM12 9h8M12 13h8M12 17h5',
  fitSheet: 'M4 4h24v24H4zM11 10h10v12H11zM4 4l5 5M28 4l-5 5M4 28l5-5M28 28l-5-5',
  fitWidth: 'M4 4h24v24H4zM11 8h10v16H11zM5 16h5M22 16h5M7 14l-2 2 2 2M25 14l2 2-2 2',
  fitHeight: 'M4 4h24v24H4zM8 11h16v10H8zM16 5v5M16 22v5M14 7l2-2 2 2M14 25l2 2 2-2',
  slide: 'M4 8h24v16H4zM8 13h16M8 17h10',
  notes: 'M8 3h16v26H8zM11 6h10v7H11zM11 17h10M11 20h10M11 23h7',
  outline: 'M8 3h16v26H8zM11 8h3M13 12h8M13 15h8M11 20h3M13 24h8',
  handouts:
    'M8 3h16v26H8zM11 6h4v4h-4zM17 6h4v4h-4zM11 14h4v4h-4zM17 14h4v4h-4zM11 22h4v4h-4zM17 22h4v4h-4z',
  oneSide: 'M9 4h14v24H9zM12 9h8M12 13h8',
  twoSides: 'M5 4h12v20H5zM17 8h10v20H15v-4M8 9h6M8 13h6',
  ink: 'M16 4c5 7 8 11 8 15a8 8 0 0 1-16 0c0-4 3-8 8-15z',
  half: 'M16 5a11 11 0 1 1 0 22zM16 5v22',
  printer: 'M9 12V4h14v8M6 12h20v11h-3M9 23H6V12M9 19h14v9H9z',
  window: 'M4 6h24v20H4zM4 11h24M9 16h14M9 20h9',
} as const;

/** A small picture of a setting. */
export function PrintPicture({ of }: { of: keyof typeof PICTURES }) {
  return (
    <svg viewBox="0 0 32 32" width={32} height={32} aria-hidden>
      <path
        d={PICTURES[of]}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.4}
        strokeLinejoin="round"
        strokeLinecap="round"
      />
    </svg>
  );
}

/** Width × height as people of `language` write it; `w` and `h` in points. */
export function paperMeasures(w: number, h: number, language: string): string {
  const inches = language === 'en-US';
  const n = new Intl.NumberFormat(language, { maximumFractionDigits: inches ? 2 : 1 });
  const of = (v: number) => (inches ? `${n.format(v / 72)}"` : n.format((v / 72) * 2.54));
  return inches ? `${of(w)} × ${of(h)}` : `${of(w)} × ${of(h)} cm`;
}

/** A length in points as people of `language` write it. */
export function lengthText(v: number, language: string): string {
  const inches = language === 'en-US';
  const n = new Intl.NumberFormat(language, { maximumFractionDigits: 2 });
  return inches ? `${n.format(v / 72)}"` : `${n.format((v / 72) * 2.54)} cm`;
}
