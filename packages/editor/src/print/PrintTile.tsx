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

/** One layer of a picture: its outline, what fills it and the colour of the line. */
type Layer = readonly [d: string, fill?: keyof typeof INKS, line?: keyof typeof INKS];

/** The colours of the ribbon's drawings (theme.css). */
const INKS = {
  page: 'var(--bo-ic-page)',
  ink: 'var(--bo-ic-ink)',
  blue: 'var(--bo-ic-blue)',
  green: 'var(--bo-ic-green)',
  orange: 'var(--bo-ic-orange)',
  soft: 'var(--bo-ic-soft)',
  none: 'none',
} as const;

const PORTRAIT: Layer = ['M8 3h16v26H8z', 'page'];
const LINES: Layer = ['M12 9h8M12 13h8M12 17h8M12 21h5', 'none', 'soft'];
const GRID: readonly Layer[] = [
  ['M4 6h24v20H4z', 'page'],
  ['M4 6h24v5H4z', 'soft'],
  ['M4 16h24M4 21h24M12 6v20M20 6v20', 'none', 'soft'],
];

/** The small pictures (own drawings), on a field of 32 units. */
const PICTURES = {
  sheet: GRID,
  sheets: [
    ['M9 4h20v16H9z', 'soft'],
    ['M4 9h20v17H4z', 'page'],
    ['M4 9h20v4H4z', 'blue'],
    ['M4 17h20M4 21h20M11 13v13M17 13v13', 'none', 'soft'],
  ],
  cells: [...GRID, ['M12 11h8v10h-8z', 'none', 'green']],
  page: [
    ['M8 3h11l5 5v21H8z', 'page'],
    ['M19 3v5h5'],
    ['M12 13h8M12 17h8M12 21h8', 'none', 'soft'],
  ],
  pages: [
    ['M13 4h14v18H13z', 'soft'],
    ['M9 7h14v18H9z', 'page'],
    ['M5 10h14v18H5z', 'page'],
    ['M8 15h8M8 19h8M8 23h5', 'none', 'soft'],
  ],
  marked: [PORTRAIT, ['M11 11h10v9H11z', 'blue', 'blue'], ['M12 7h8M12 24h8', 'none', 'soft']],
  range: [
    PORTRAIT,
    ['M12 8h8M12 12h8', 'none', 'soft'],
    ['M12 21h1.5M19 21h1.5M15 21h2', 'none', 'blue'],
  ],
  collated: [
    ['M13 5h9v13h-9z', 'soft'],
    ['M10 8h9v13h-9z', 'page'],
    ['M7 11h9v13H7z', 'page'],
    ['M10 15h3M10 18h3', 'none', 'blue'],
    ['M24 9v14M21.5 20.5L24 23l2.5-2.5', 'none', 'blue'],
  ],
  grouped: [
    ['M5 6h9v9H5zM18 6h9v9h-9z', 'page'],
    ['M5 18h9v9H5zM18 18h9v9h-9z', 'soft'],
    ['M8 10h3M21 10h3', 'none', 'blue'],
  ],
  portrait: [['M9 4h14v24H9z', 'page'], LINES],
  landscape: [
    ['M4 9h24v14H4z', 'page'],
    ['M8 13h16M8 16h16M8 19h9', 'none', 'soft'],
  ],
  paper: [['M9 4h14v24H9z', 'page']],
  margins: [
    ['M7 4h18v24H7z', 'page'],
    ['M11 4v24M21 4v24M7 8h18M7 24h18', 'none', 'blue'],
  ],
  actual: [PORTRAIT, ['M12 9h8M12 13h8M12 17h5', 'none', 'soft'], ['M12 24h8', 'none', 'blue']],
  fitSheet: [
    ['M4 4h24v24H4z', 'page'],
    ['M11 10h10v12H11z', 'soft'],
    ['M5 5l5 4M27 5l-5 4M5 27l5-4M27 27l-5-4', 'none', 'blue'],
  ],
  fitWidth: [
    ['M4 4h24v24H4z', 'page'],
    ['M11 8h10v16H11z', 'soft'],
    ['M6 16h4M22 16h4M8 14l-2 2 2 2M24 14l2 2-2 2', 'none', 'blue'],
  ],
  fitHeight: [
    ['M4 4h24v24H4z', 'page'],
    ['M8 11h16v10H8z', 'soft'],
    ['M16 6v4M16 22v4M14 8l2-2 2 2M14 24l2 2 2-2', 'none', 'blue'],
  ],
  slide: [
    ['M4 8h24v16H4z', 'page'],
    ['M8 13h16', 'none', 'orange'],
    ['M8 17h10M8 20h10', 'none', 'soft'],
  ],
  notes: [PORTRAIT, ['M11 6h10v7H11z', 'orange'], ['M11 17h10M11 20h10M11 23h7', 'none', 'soft']],
  outline: [
    PORTRAIT,
    ['M11 8h3M11 19h3', 'none', 'orange'],
    ['M13 12h8M13 15h8M13 23h8', 'none', 'soft'],
  ],
  handouts: [
    PORTRAIT,
    [
      'M11 6h4v4h-4zM17 6h4v4h-4zM11 14h4v4h-4zM17 14h4v4h-4zM11 22h4v4h-4zM17 22h4v4h-4z',
      'orange',
    ],
  ],
  oneSide: [['M9 4h14v24H9z', 'page'], LINES],
  twoSides: [
    ['M14 9h13v19H14z', 'soft'],
    ['M5 4h13v19H5z', 'page'],
    ['M8 9h7M8 13h7M8 17h4', 'none', 'soft'],
    ['M22 4.5c3 0 4 1 4 3M24.3 6l1.7 1.8L27.7 6', 'none', 'blue'],
  ],
  ink: [
    ['M12 4c4 5.5 6 8.5 6 11.5a6 6 0 0 1-12 0C6 12.5 8 9.5 12 4z', 'blue'],
    ['M21 12c3.5 4.7 5 7 5 9.5a5 5 0 0 1-10 0c0-2.5 1.5-4.8 5-9.5z', 'orange'],
  ],
  half: [
    ['M16 5a11 11 0 1 1 0 22 11 11 0 0 1 0-22z', 'page'],
    ['M16 5a11 11 0 1 1 0 22z', 'ink'],
  ],
  printer: [
    ['M9 12V4h14v8z', 'page'],
    ['M5 12h22v11H5z', 'soft'],
    ['M9 18h14v10H9z', 'page'],
    ['M12 22h8M12 25h8', 'none', 'soft'],
    ['M23.5 15h.01', 'none', 'green'],
  ],
  window: [
    ['M4 6h24v20H4z', 'page'],
    ['M4 6h24v5H4z', 'blue'],
    ['M9 16h14M9 20h9', 'none', 'soft'],
  ],
} as const satisfies Record<string, readonly Layer[]>;

/** A small picture of a setting. */
export function PrintPicture({ of }: { of: keyof typeof PICTURES }) {
  const layers: readonly Layer[] = PICTURES[of];
  return (
    <svg
      viewBox="0 0 32 32"
      width={32}
      height={32}
      strokeWidth={1.3}
      strokeLinejoin="round"
      strokeLinecap="round"
      aria-hidden
    >
      {layers.map(([d, fill = 'none', line = 'ink']) => (
        <path key={d} d={d} fill={INKS[fill]} stroke={INKS[line]} />
      ))}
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
