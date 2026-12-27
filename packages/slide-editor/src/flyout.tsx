/**
 * A menu of a ribbon button whose entries open galleries or further entries beside it, under the
 * pointer, on a click or with →; ← goes back. Entries are the rows of WAI-ARIA's menu pattern.
 */
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import styles from './flyout.module.css';

export interface FlyoutRow {
  /** The command it runs, or a name within the menu. */
  id: string;
  label: string;
  icon?: ReactNode;
  enabled?: boolean;
  checked?: boolean;
  /** The choice in force, drawn as such (an entry with a picture has no room for a tick). */
  current?: boolean;
  onSelect?: () => void;
  /** Opens beside the entry. */
  content?: () => ReactNode;
}
export type FlyoutEntry = 'line' | { heading: string } | FlyoutRow;

const ROWS = ':scope > button:not(:disabled)';
/** What takes the focus in an opened gallery. */
const STOPS = 'button:not(:disabled), input, select';

/** The arrow keys in a gallery go to the nearest choice in their direction. */
function step(from: HTMLElement, all: HTMLElement[], key: string): HTMLElement | null {
  const a = from.getBoundingClientRect();
  const [x, y] = [a.left + a.width / 2, a.top + a.height / 2];
  const across = key === 'ArrowLeft' || key === 'ArrowRight';
  const sign = key === 'ArrowRight' || key === 'ArrowDown' ? 1 : -1;
  let best: [number, HTMLElement] | null = null;
  for (const e of all) {
    if (e === from) continue;
    const b = e.getBoundingClientRect();
    const [dx, dy] = [b.left + b.width / 2 - x, b.top + b.height / 2 - y];
    const [along, aside] = across ? [dx * sign, Math.abs(dy)] : [dy * sign, Math.abs(dx)];
    if (along < 2 || (across && aside > a.height / 2)) continue;
    const far = along + aside * 3;
    if (!best || far < best[0]) best = [far, e];
  }
  return best?.[1] ?? null;
}

function Side({
  anchor,
  label,
  keys,
  onBack,
  children,
}: {
  anchor: HTMLElement;
  label: string;
  /** Opened from the keyboard: takes the focus. */
  keys: boolean;
  onBack: () => void;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: 0, top: 0 });
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const place = () => {
      const menu = (anchor.parentElement ?? anchor).getBoundingClientRect();
      const row = anchor.getBoundingClientRect();
      const right = menu.right - 1 + el.offsetWidth <= window.innerWidth - 4;
      setAt({
        left: right ? menu.right - 1 : Math.max(4, menu.left + 1 - el.offsetWidth),
        top: Math.max(4, Math.min(row.top, window.innerHeight - el.offsetHeight - 4)),
      });
    };
    place();
    // A gallery that loads its previews grows.
    const seen = new ResizeObserver(place);
    seen.observe(el);
    return () => seen.disconnect();
  }, [anchor]);
  useEffect(() => {
    if (keys) box.current?.querySelector<HTMLElement>(STOPS)?.focus();
  }, [keys]);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (!e.key.startsWith('Arrow') || !(e.target instanceof HTMLButtonElement)) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>(STOPS)];
    const to = step(e.target, all, e.key);
    if (!to && e.key !== 'ArrowLeft') return;
    e.preventDefault();
    if (to) to.focus();
    else onBack();
  };
  return createPortal(
    <div
      ref={box}
      role="dialog"
      aria-label={label}
      data-bo-popover=""
      data-testid="flyout-side"
      className={styles.side}
      style={at}
      onKeyDown={onKeyDown}
    >
      {children}
    </div>,
    (anchor.closest('.bo-root') as HTMLElement | null) ?? document.body,
  );
}

export function Flyout({
  entries,
  label,
  large = false,
}: {
  entries: readonly FlyoutEntry[];
  label: string;
  /** Rows with a picture of what they do. */
  large?: boolean;
}) {
  const [open, setOpen] = useState<{ id: string; el: HTMLElement; keys: boolean } | null>(null);
  const wait = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(wait.current), []);
  const later = useCallback((run: () => void) => {
    window.clearTimeout(wait.current);
    wait.current = window.setTimeout(run, 220);
  }, []);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const rows = [...e.currentTarget.querySelectorAll<HTMLElement>(ROWS)];
    const i = rows.indexOf(e.target as HTMLElement);
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: rows.length - 1 }[e.key];
    if (to === undefined || rows.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    rows[(to + rows.length) % rows.length]?.focus();
  };
  const shown = entries.find(
    (e): e is FlyoutRow => typeof e === 'object' && 'id' in e && e.id === open?.id,
  );
  return (
    <div
      role="menu"
      aria-label={label}
      className={large ? `${styles.menu} ${styles.large}` : styles.menu}
      onKeyDown={onKeyDown}
    >
      {entries.map((e, i) => {
        if (e === 'line') return <div key={i} role="separator" className={styles.line} />;
        if ('heading' in e)
          return (
            <div key={e.heading} role="presentation" className={styles.heading}>
              {e.heading}
            </div>
          );
        const off = e.enabled === false;
        const show = (el: HTMLElement, keys: boolean) =>
          setOpen(e.content ? { id: e.id, el, keys } : null);
        return (
          <button
            key={e.id}
            type="button"
            role={e.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
            aria-checked={e.checked}
            aria-haspopup={e.content ? 'dialog' : undefined}
            aria-expanded={e.content ? open?.id === e.id : undefined}
            disabled={off}
            data-flyout={e.id}
            data-command={e.onSelect && e.id.includes('.') ? e.id : undefined}
            aria-current={e.current || undefined}
            className={open?.id === e.id ? `${styles.row} ${styles.open}` : styles.row}
            onMouseDown={(ev) => ev.preventDefault()}
            onMouseEnter={(ev) => {
              const el = ev.currentTarget;
              later(() => show(el, false));
            }}
            onMouseLeave={() => window.clearTimeout(wait.current)}
            onClick={(ev) => {
              window.clearTimeout(wait.current);
              if (e.content) show(ev.currentTarget, ev.detail === 0);
              else e.onSelect?.();
            }}
            onKeyDown={(ev) => {
              if (ev.key !== 'ArrowRight' || !e.content) return;
              ev.preventDefault();
              ev.stopPropagation();
              show(ev.currentTarget, true);
            }}
          >
            <span className={styles.icon} aria-hidden="true">
              {e.checked ? '✓' : e.icon}
            </span>
            <span className={styles.label}>{e.label}</span>
            {e.content && <span className={styles.arrow} aria-hidden="true" />}
          </button>
        );
      })}
      {open && shown?.content && (
        <Side
          key={open.id}
          anchor={open.el}
          label={shown.label}
          keys={open.keys}
          onBack={() => {
            setOpen(null);
            open.el.focus();
          }}
        >
          {shown.content()}
        </Side>
      )}
    </div>
  );
}
