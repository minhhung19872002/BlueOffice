/**
 * The pens of the Draw tab (CORE-INK-001): a box of pens and highlighters, each with its colour
 * and thickness, that the user changes, adds to and takes from. The box is remembered on this
 * device. The drawings are our own.
 */
import type { DrawState } from '@blueoffice/editor';
import { Icon, Popover, colorName, requestMoreColors } from '@blueoffice/ui';
import { ChevronDown, Trash2 } from 'lucide-react';
import { Flyout } from '../flyout';
import styles from './pens.module.css';

type T = (key: string, o?: Record<string, unknown>) => string;

export interface Pen {
  id: number;
  highlighter: boolean;
  /** `RRGGBB`. */
  color: string;
  /** Millimetres. */
  mm: number;
}

/** Thicknesses a pen offers, millimetres. */
const THICK = {
  pen: [0.25, 0.35, 0.5, 1, 2, 3.5],
  highlighter: [2, 4, 6, 8, 10],
} as const;

const COLORS = {
  pen: [
    ...['1B1B1B', '4A4F57', '8A9099', 'FFFFFF'],
    ...['C8261E', 'E8590C', 'F2A900', '8D5A2B'],
    ...['1E8C3A', '74B816', '0B8F8F', '35B6E6'],
    ...['1F5FBF', '1B3A78', '7A3DB8', 'C2317F'],
  ],
  highlighter: [
    ...['FFE600', '9BE22D', '35D4F0', 'FF6FB5'],
    ...['FFB547', 'C9EFA0', 'B5DDFB', 'FFC4DD'],
    ...['FF7A6B', '3DCB87', '4F9BEA', 'D3B8F5'],
    ...['E8590C', 'E3E5E8', '9AA0A6', '1B1B1B'],
  ],
} as const;

const kindOf = (p: { highlighter: boolean }) => (p.highlighter ? 'highlighter' : 'pen');

const FIRST: readonly Omit<Pen, 'id'>[] = [
  { highlighter: false, color: '1B1B1B', mm: 0.35 },
  { highlighter: false, color: 'C8261E', mm: 0.35 },
  { highlighter: false, color: '7A3DB8', mm: 0.5 },
  { highlighter: false, color: '8A9099', mm: 0.5 },
  { highlighter: true, color: 'FFE600', mm: 6 },
  { highlighter: false, color: '1F5FBF', mm: 1 },
  { highlighter: false, color: '1E8C3A', mm: 1 },
];

/** A box holds no more, so the tab keeps its other groups. */
export const MOST_PENS = 12;

const KEY = 'blueoffice.slidePens';

function isPen(p: unknown): p is Pen {
  const v = p as Partial<Pen> | null;
  return (
    typeof v === 'object' &&
    v !== null &&
    typeof v.id === 'number' &&
    typeof v.highlighter === 'boolean' &&
    typeof v.color === 'string' &&
    /^[0-9A-F]{6}$/i.test(v.color) &&
    typeof v.mm === 'number' &&
    v.mm > 0 &&
    v.mm <= 20
  );
}

export function loadPens(): Pen[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    if (Array.isArray(kept)) return kept.filter(isPen).slice(0, MOST_PENS);
  } catch {
    // No storage, or something else is in it.
  }
  return FIRST.map((p, i) => ({ ...p, id: i + 1 }));
}

export function savePens(pens: readonly Pen[]): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(pens));
  } catch {
    // The box lasts as long as the window.
  }
}

/** Millimetres → points. */
const points = (mm: number) => (mm * 72) / 25.4;

/** The pen in hand. */
export function holding(s: DrawState, p: Pen): DrawState {
  return {
    ...s,
    tool: kindOf(p),
    brush: { color: p.color, width: points(p.mm), highlighter: p.highlighter },
  };
}

export interface PenBox {
  pens: readonly Pen[];
  /** The pen in hand. */
  held: number | null;
  onPick: (p: Pen) => void;
  onChange: (p: Pen) => void;
  onAdd: (highlighter: boolean) => void;
  onRemove: (id: number) => void;
}

/** A pen like the last of its kind, for Add. */
export function newPen(pens: readonly Pen[], highlighter: boolean): Pen {
  const used = new Set(pens.filter((p) => p.highlighter === highlighter).map((p) => p.color));
  const colors: readonly string[] = COLORS[kindOf({ highlighter })];
  return {
    id: Math.max(0, ...pens.map((p) => p.id)) + 1,
    highlighter,
    color: colors.find((c) => !used.has(c)) ?? colors[0] ?? '1B1B1B',
    mm: highlighter ? 6 : 0.5,
  };
}

function PenDrawing({ pen }: { pen: Pen }) {
  const c = `#${pen.color}`;
  const line = { stroke: 'var(--bo-text)', strokeWidth: 1, strokeLinejoin: 'round' as const };
  return (
    <svg width="32" height="58" viewBox="0 0 32 58" aria-hidden="true">
      {pen.highlighter ? (
        <>
          <path d="M3 0h26v32H3z" fill={c} {...line} />
          <path d="M3 32h26l-6 11H9z" fill="var(--bo-surface)" {...line} />
          <path d="M11 43h10v5l-10 5z" fill={c} {...line} />
        </>
      ) : (
        <>
          <path d="M7 0h18v31H7z" fill={c} {...line} />
          <path d="M7 31h18l-6 16h-6z" fill="var(--bo-surface)" {...line} />
          <path d="M13 47h6l-3 7z" fill={c} {...line} />
        </>
      )}
    </svg>
  );
}

function PenMenu({ t, pen, box, close }: { t: T; pen: Pen; box: PenBox; close: () => void }) {
  const kind = kindOf(pen);
  const widths = THICK[kind];
  const step = (by: 1 | -1) => {
    const next =
      by > 0 ? widths.find((w) => w > pen.mm) : [...widths].reverse().find((w) => w < pen.mm);
    if (next !== undefined) box.onChange({ ...pen, mm: next });
  };
  const paint = (color: string) => box.onChange({ ...pen, color });
  return (
    <div className={styles.menu}>
      <div className={styles.heading}>{t('slidePens.thickness')}</div>
      <div className={styles.widths} role="group" aria-label={t('slidePens.thickness')}>
        <button type="button" aria-label={t('slidePens.thinner')} onClick={() => step(-1)}>
          −
        </button>
        {widths.map((w, i) => (
          <button
            key={w}
            type="button"
            data-width={w}
            aria-label={t('slidePens.mm', { mm: w.toLocaleString() })}
            title={t('slidePens.mm', { mm: w.toLocaleString() })}
            aria-pressed={w === pen.mm}
            onClick={() => box.onChange({ ...pen, mm: w })}
          >
            <span style={{ width: 4 + i * 2, height: 4 + i * 2 }} />
          </button>
        ))}
        <button type="button" aria-label={t('slidePens.thicker')} onClick={() => step(1)}>
          +
        </button>
      </div>
      <div className={styles.heading}>{t('slidePens.colors')}</div>
      <div className={styles.colors} role="group" aria-label={t('slidePens.colors')}>
        {COLORS[kind].map((c) => (
          <button
            key={c}
            type="button"
            data-color={c}
            aria-label={colorName({ rgb: c }, t)}
            title={colorName({ rgb: c }, t)}
            aria-pressed={c === pen.color}
            style={{ background: `#${c}` }}
            onClick={() => {
              close();
              paint(c);
            }}
          />
        ))}
      </div>
      <button
        type="button"
        className={styles.entry}
        onClick={() => {
          close();
          requestMoreColors({ current: pen.color, onPick: paint });
        }}
      >
        <Icon name="ink.color" size={18} />
        {t('colorPicker.moreColors')}
      </button>
      <button
        type="button"
        className={styles.entry}
        onClick={() => {
          close();
          box.onRemove(pen.id);
        }}
      >
        <Trash2 size={16} aria-hidden="true" />
        {t('slidePens.delete')}
      </button>
    </div>
  );
}

/** The pens side by side; the arrow under each opens its menu. */
export function Pens({ t, box, enabled }: { t: T; box: PenBox; enabled: boolean }) {
  return (
    <div className={styles.pens} role="group" aria-label={t('slidePens.group')}>
      {box.pens.map((p) => {
        const name = t(`slidePens.name.${kindOf(p)}`, {
          color: colorName({ rgb: p.color }, t),
          mm: p.mm.toLocaleString(),
        });
        const held = box.held === p.id;
        return (
          <div key={p.id} className={`${styles.pen} ${held ? styles.held : ''}`}>
            <button
              type="button"
              className={styles.pick}
              data-pen={p.id}
              aria-label={name}
              title={name}
              aria-pressed={held}
              disabled={!enabled}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => box.onPick(p)}
            >
              <PenDrawing pen={p} />
            </button>
            <Popover
              label={t('slidePens.options', { name })}
              testId={`draw-pen-${p.id}`}
              className={styles.arrow}
              disabled={!enabled}
              trigger={<ChevronDown size={12} aria-hidden="true" />}
            >
              {(close) => <PenMenu t={t} pen={p} box={box} close={close} />}
            </Popover>
          </div>
        );
      })}
    </div>
  );
}

/** Add ▾. */
export function AddPenMenu({ t, box, close }: { t: T; box: PenBox; close: () => void }) {
  const add = (highlighter: boolean) => ({
    id: highlighter ? 'highlighter' : 'pen',
    label: t(highlighter ? 'drawTools.highlighter' : 'drawTools.pen'),
    icon: <Icon name={highlighter ? 'ink.highlighter' : 'ink.pen'} size={24} />,
    enabled: box.pens.length < MOST_PENS,
    onSelect: () => {
      close();
      box.onAdd(highlighter);
    },
  });
  return <Flyout label={t('slidePens.add')} entries={[add(false), add(true)]} />;
}
