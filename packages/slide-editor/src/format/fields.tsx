/** Controls of the Format Shape pane and the dialogs of the Home tab. */
import { useTranslation } from '@blueoffice/i18n';
import type { SlidePaintColor, SlidePaintPalette } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown, ChevronRight } from 'lucide-react';
import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import styles from './format.module.css';

/** Lengths as people write them: inches in American English, else centimetres. */
export function lengthUnit(language: string) {
  return language === 'en-US'
    ? { per: 72, label: '"', step: 0.1 }
    : { per: 72 / 2.54, label: 'cm', step: 0.1 };
}

export const roundTo = (v: number, digits = 2) => Number(v.toFixed(digits));

/** Calls `fn` once a value is settled (typed, a spinner or slider released), not on the way. */
function useSettled(ref: RefObject<HTMLInputElement | null>, fn: (el: HTMLInputElement) => void) {
  const latest = useRef(fn);
  useEffect(() => {
    latest.current = fn;
  });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const on = () => latest.current(el);
    el.addEventListener('change', on);
    return () => el.removeEventListener('change', on);
  }, [ref]);
}

/** A number with its unit and a spinner; `slider` puts one before it. */
export function NumberField({
  id,
  label,
  value,
  unit = '',
  min,
  max,
  step = 1,
  slider,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  /** `null`: nothing to show. */
  value: number | null;
  unit?: string;
  min: number;
  max: number;
  step?: number;
  /** End of the slider. */
  slider?: number;
  disabled?: boolean;
  onChange: (v: number) => void;
}) {
  const number = useRef<HTMLInputElement>(null);
  const range = useRef<HTMLInputElement>(null);
  const text = value === null ? '' : String(value);
  // Enter, the spinner and leaving the field settle the same number: it is sent once.
  const sent = useRef<number | null>(null);
  // Changed elsewhere (a drag, undo, the other control): shown without losing the focus.
  useEffect(() => {
    sent.current = null;
    if (number.current && number.current.value !== text) number.current.value = text;
    if (range.current) range.current.value = text || String(min);
  }, [text, min]);
  const settle = (el: HTMLInputElement) => {
    const v = el.valueAsNumber;
    if (!Number.isFinite(v) || v < min || v > max) el.value = text;
    else if (v !== value && v !== sent.current) {
      sent.current = v;
      onChange(v);
    }
  };
  useSettled(number, settle);
  useSettled(range, settle);
  return (
    <label className={styles.row}>
      <span>{label}</span>
      <span className={styles.number}>
        {slider !== undefined && (
          <input
            ref={range}
            type="range"
            aria-label={label}
            data-testid={`${id}-slider`}
            min={min}
            max={slider}
            step={step}
            disabled={disabled}
            defaultValue={text || String(min)}
          />
        )}
        <span className={styles.spin} data-unit={unit || undefined} data-disabled={disabled}>
          <input
            ref={number}
            type="number"
            data-testid={id}
            min={min}
            max={max}
            step={step}
            disabled={disabled}
            defaultValue={text}
            onBlur={(e) => settle(e.currentTarget)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') settle(e.currentTarget);
            }}
          />
          {unit && !disabled && <span aria-hidden="true">{unit}</span>}
        </span>
      </span>
    </label>
  );
}

/** A list of choices with its label. */
export function Choice<V extends string>({
  id,
  label,
  value,
  options,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  value: V;
  options: readonly (readonly [V, string])[];
  disabled?: boolean;
  onChange: (v: V) => void;
}) {
  return (
    <label className={styles.row}>
      <span>{label}</span>
      <select
        data-testid={id}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value as V)}
      >
        {options.map(([v, text]) => (
          <option key={v} value={v}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );
}

export function Check({
  id,
  label,
  checked,
  onChange,
}: {
  id: string;
  label: string;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className={styles.check}>
      <input
        type="checkbox"
        data-testid={id}
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      {label}
    </label>
  );
}

/** Radio buttons under each other. */
export function Radios<V extends string>({
  name,
  label,
  value,
  options,
  onChange,
}: {
  name: string;
  label: string;
  value: V | null;
  options: readonly (readonly [V, string])[];
  onChange: (v: V) => void;
}) {
  return (
    <div role="radiogroup" aria-label={label} className={styles.radios}>
      {options.map(([v, text]) => (
        <label key={v} className={styles.check}>
          <input
            type="radio"
            name={name}
            data-testid={`${name}-${v}`}
            checked={v === value}
            onChange={() => onChange(v)}
          />
          {text}
        </label>
      ))}
    </div>
  );
}

/** A labelled button that opens a gallery. */
export function Gallery({
  id,
  label,
  face,
  children,
}: {
  id: string;
  label: string;
  face: ReactNode;
  children: (close: () => void) => ReactNode;
}) {
  return (
    <div className={styles.row}>
      <span aria-hidden="true">{label}</span>
      <Popover
        className={styles.drop}
        label={label}
        testId={id}
        trigger={
          <>
            {face}
            <span aria-hidden="true" className={styles.arrow} />
          </>
        }
      >
        {(close) => children(close)}
      </Popover>
    </div>
  );
}

/** The gallery's tiles; `pick` closes it. */
export function Tiles<V>({
  items,
  columns,
  onPick,
}: {
  items: readonly { id: string; label: string; value: V; face: ReactNode; on?: boolean }[];
  columns: number;
  onPick: (v: V) => void;
}) {
  return (
    <div
      className={styles.tiles}
      style={{ gridTemplateColumns: `repeat(${columns}, max-content)` }}
    >
      {items.map((i) => (
        <button
          key={i.id}
          type="button"
          data-tile={i.id}
          aria-label={i.label}
          aria-pressed={i.on}
          title={i.label}
          onClick={() => onPick(i.value)}
        >
          {i.face}
        </button>
      ))}
    </div>
  );
}

const STANDARD = [
  'C00000',
  'FF0000',
  'FFC000',
  'FFFF00',
  '92D050',
  '00B050',
  '00B0F0',
  '0070C0',
  '002060',
  '7030A0',
];

export const plain = (rgb: string): SlidePaintColor => ({ rgb, transparency: 0 });

/** `rgba(…)` of a colour. */
export function cssOf(c: SlidePaintColor): string {
  const v = parseInt(c.rgb, 16);
  return `rgb(${v >> 16} ${(v >> 8) & 255} ${v & 255} / ${100 - c.transparency}%)`;
}

const sameColor = (a: SlidePaintColor, b: SlidePaintColor) =>
  a.scheme === b.scheme && a.lumMod === b.lumMod && a.lumOff === b.lumOff && a.rgb === b.rgb;

export const scheme = (name: string, lumMod?: number, lumOff?: number): SlidePaintColor => ({
  rgb: '',
  scheme: name,
  ...(lumMod === undefined ? {} : { lumMod }),
  ...(lumOff === undefined ? {} : { lumOff }),
  transparency: 0,
});

/** `c` as the palette draws it (a colour made here has no `rgb` yet). */
export function drawn(c: SlidePaintColor, palette: SlidePaintPalette | null): SlidePaintColor {
  if (c.rgb) return c;
  const same = palette?.theme
    .flatMap((x) => x.colors)
    .find((x) => x.scheme === c.scheme && x.lumMod === c.lumMod && x.lumOff === c.lumOff);
  return { ...c, rgb: same?.rgb ?? '808080' };
}

/** Arrows, Enter and letters belong to the field of a pane, not to the shape on the slide. */
export function paneKeys(e: KeyboardEvent) {
  const plainKey = !e.ctrlKey && !e.metaKey && !/^(F\d+|Escape)$/.test(e.key);
  if (plainKey || e.key.startsWith('Arrow')) e.stopPropagation();
}

/** A section of a pane that folds away. */
export function Section({
  id,
  title,
  open: first = false,
  children,
}: {
  id: string;
  title: string;
  open?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(first);
  const body = useId();
  return (
    <section className={styles.section}>
      <button
        type="button"
        className={styles.fold}
        data-testid={`format-section-${id}`}
        aria-expanded={open}
        aria-controls={body}
        onClick={() => setOpen((o) => !o)}
      >
        {open ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
        {title}
      </button>
      {open && (
        <div id={body} className={styles.body}>
          {children}
        </div>
      )}
    </section>
  );
}

/** Theme colours with their lighter and darker variants, the standard ones, any other. */
export function ColorPalette({
  palette,
  value,
  standard = STANDARD,
  onPick,
  onMore,
  more = true,
}: {
  palette: SlidePaintPalette | null;
  value: SlidePaintColor | null;
  /** Colours under those of the theme. */
  standard?: readonly string[];
  onPick: (c: SlidePaintColor) => void;
  /** More Colours… opens the caller's picker (one that outlives a menu). */
  onMore?: () => void;
  /** The caller has its own entry for any other colour. */
  more?: boolean;
}) {
  const { t } = useTranslation();
  const own = useRef<HTMLInputElement>(null);
  useSettled(own, (el) => onPick(plain(el.value.slice(1).toUpperCase())));
  const name = (c: SlidePaintColor) => {
    const base = t(`slideFormat.themeColor.${c.scheme}`);
    if (c.lumOff) return t('slideFormat.lighter', { name: base, pct: c.lumOff });
    if (c.lumMod !== undefined) return t('slideFormat.darker', { name: base, pct: 100 - c.lumMod });
    return base;
  };
  const swatch = (c: SlidePaintColor, label: string) => (
    <button
      key={`${c.scheme ?? c.rgb}-${c.lumMod ?? ''}-${c.lumOff ?? ''}`}
      type="button"
      data-color={c.scheme ? [c.scheme, c.lumMod, c.lumOff].filter(Boolean).join('-') : c.rgb}
      aria-label={label}
      aria-pressed={!!value && sameColor(c, value)}
      title={label}
      style={{ background: `#${c.rgb}` }}
      onClick={() => onPick(c)}
    />
  );
  const columns = palette?.theme.map((x) => x.colors) ?? [];
  const rows = columns[0]?.length ?? 0;
  return (
    // The text being edited keeps the focus.
    <div
      className={styles.palette}
      onMouseDown={(e) => {
        if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
      }}
    >
      <div className={styles.heading}>{t('slideFormat.themeColors')}</div>
      <div className={styles.swatches}>
        {Array.from({ length: rows }, (_, r) => columns.map((c) => c[r]!))
          .flat()
          .map((c) => swatch(c, name(c)))}
      </div>
      <div className={styles.heading}>{t('slideFormat.standardColors')}</div>
      <div className={styles.swatches}>{standard.map((c) => swatch(plain(c), `#${c}`))}</div>
      {!more ? null : onMore ? (
        <button
          type="button"
          className={styles.moreButton}
          data-testid="palette-more"
          onClick={onMore}
        >
          {t('slideFormat.moreColors')}
        </button>
      ) : (
        <label className={styles.more}>
          {t('slideFormat.moreColors')}
          <input
            ref={own}
            type="color"
            data-testid="palette-more"
            defaultValue={`#${(value?.rgb ?? '000000').toLowerCase()}`}
          />
        </label>
      )}
    </div>
  );
}

/** A colour of the theme or any other; the transparency stays as it is. */
export function ColorField({
  id,
  label,
  value,
  palette,
  onChange,
}: {
  id: string;
  label: string;
  value: SlidePaintColor;
  palette: SlidePaintPalette | null;
  onChange: (c: SlidePaintColor) => void;
}) {
  return (
    <Gallery
      id={id}
      label={label}
      face={<span className={styles.chip} style={{ background: `#${value.rgb}` }} />}
    >
      {(close) => (
        <ColorPalette
          palette={palette}
          value={value}
          onPick={(c) => {
            close();
            onChange({ ...c, transparency: value.transparency });
          }}
        />
      )}
    </Gallery>
  );
}
