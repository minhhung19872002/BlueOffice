/**
 * A drop-down menu whose entries open side menus: lists of commands and galleries of pictures.
 * The arrows move, Right opens a side menu, Left closes it, Enter runs a command.
 */
import { ChevronRight } from 'lucide-react';
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react';
import type { SheetCommand } from '@blueoffice/platform';
import { useCellPreview } from './cellPreview';
import styles from './flyMenu.module.css';

export interface FlyCommand {
  id: string;
  label: string;
  icon?: ReactNode;
  enabled?: boolean;
  run: () => void;
}

export interface FlyGallery {
  title: string;
  columns: number;
  cells: readonly {
    id: string;
    label: string;
    picture: ReactNode;
    enabled?: boolean;
    /** What the grid shows while the cell is pointed at. */
    preview?: SheetCommand;
    run: () => void;
  }[];
}

/** An entry with a side menu: galleries first, commands below. */
export interface FlySide {
  id: string;
  label: string;
  icon?: ReactNode;
  galleries?: readonly FlyGallery[];
  items?: readonly FlyLine[];
}

export type FlyLine = FlyCommand | FlySide | 'separator';

const isSide = (l: FlyCommand | FlySide): l is FlySide => !('run' in l);

/** Buttons of one menu, those of its side menus left out. */
function buttonsOf(menu: HTMLElement): HTMLElement[] {
  return [...menu.querySelectorAll<HTMLElement>('button:not([aria-disabled="true"])')].filter(
    (b) => b.closest('[data-fly]') === menu,
  );
}

function Lines({
  lines,
  close,
  label,
  galleries = [],
  onBack,
  focusFirst,
  testId,
}: {
  lines: readonly FlyLine[];
  galleries?: readonly FlyGallery[];
  close: () => void;
  label: string;
  onBack?: () => void;
  focusFirst?: boolean;
  testId: string;
}) {
  const [open, setOpen] = useState<{ id: string; byKey: boolean } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const live = useCellPreview();
  useEffect(() => {
    if (focusFirst && box.current) buttonsOf(box.current)[0]?.focus();
  }, [focusFirst]);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const menu = box.current;
    if (!menu || e.altKey || e.ctrlKey || e.metaKey) return;
    const from = (e.target as HTMLElement).closest<HTMLElement>('button');
    // A side menu has handled its own keys.
    if (from && from.closest('[data-fly]') !== menu) return;
    const all = buttonsOf(menu);
    const at = from ? all.indexOf(from) : -1;
    const columns = Number(from?.dataset.columns ?? 1);
    const place = Number(from?.dataset.place ?? 0);
    let to: number | null = null;
    if (e.key === 'ArrowDown') to = at + columns;
    else if (e.key === 'ArrowUp') to = at - columns;
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = all.length - 1;
    else if (e.key === 'ArrowRight') {
      if (from?.dataset.side) setOpen({ id: from.dataset.side, byKey: true });
      else if (columns > 1) to = at + 1;
    } else if (e.key === 'ArrowLeft') {
      if (columns > 1 && place % columns > 0) to = at - 1;
      else onBack?.();
    } else return;
    e.preventDefault();
    e.stopPropagation();
    if (to === null || !all.length) return;
    // From the last row of a gallery Down goes on to the commands below.
    const next = columns > 1 && to >= all.length ? all.length - 1 : (to + all.length) % all.length;
    all[next]?.focus();
  };

  return (
    <div
      ref={box}
      role="menu"
      aria-label={label}
      className={styles.menu}
      data-fly=""
      data-testid={testId}
      onKeyDown={onKeyDown}
    >
      {galleries.map((g) => (
        <div key={g.title} role="group" aria-label={g.title}>
          <div className={styles.head} aria-hidden="true">
            {g.title}
          </div>
          <div
            className={styles.grid}
            style={{ gridTemplateColumns: `repeat(${g.columns}, auto)` }}
          >
            {g.cells.map((c, i) => (
              <button
                key={c.id}
                type="button"
                role="menuitem"
                className={styles.cell}
                title={c.label}
                aria-label={c.label}
                aria-disabled={c.enabled === false}
                data-testid={`fly-${c.id}`}
                data-columns={g.columns}
                data-place={i}
                onMouseDown={(e) => e.preventDefault()}
                {...live(c.enabled === false ? null : c.preview)}
                onClick={() => {
                  if (c.enabled === false) return;
                  close();
                  c.run();
                }}
              >
                {c.picture}
              </button>
            ))}
          </div>
        </div>
      ))}
      {lines.map((l, i) => {
        if (l === 'separator')
          return <div key={`s${i}`} role="separator" className={styles.separator} />;
        const side = isSide(l);
        const shown = open?.id === l.id;
        const off = !side && l.enabled === false;
        return (
          <div
            key={l.id}
            className={styles.item}
            onPointerEnter={(e) => {
              if (e.pointerType !== 'touch') setOpen(side ? { id: l.id, byKey: false } : null);
            }}
          >
            <button
              type="button"
              role="menuitem"
              className={styles.button}
              data-testid={`fly-${l.id}`}
              data-side={side ? l.id : undefined}
              aria-haspopup={side ? 'menu' : undefined}
              aria-expanded={side ? shown : undefined}
              aria-disabled={off}
              onMouseDown={(e) => e.preventDefault()}
              onClick={(e) => {
                if (side) setOpen({ id: l.id, byKey: e.detail === 0 });
                else if (!off) {
                  close();
                  l.run();
                }
              }}
            >
              <span className={styles.icon} aria-hidden="true">
                {l.icon}
              </span>
              <span className={styles.text}>{l.label}</span>
              {side && <ChevronRight size={12} aria-hidden />}
            </button>
            {side && shown && (
              <Side
                side={l}
                close={close}
                byKey={open.byKey}
                onBack={() => {
                  setOpen(null);
                  box.current?.querySelector<HTMLElement>(`[data-side="${l.id}"]`)?.focus();
                }}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}

/** The side menu of an entry, beside it or, without room, on its other side. */
function Side({
  side,
  close,
  byKey,
  onBack,
}: {
  side: FlySide;
  close: () => void;
  byKey: boolean;
  onBack: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  useLayoutEffect(() => {
    const el = box.current;
    const entry = el?.parentElement?.getBoundingClientRect();
    if (!el || !entry) return;
    const { offsetWidth: w, offsetHeight: h } = el;
    const right = entry.right - 2;
    setPos({
      left: right + w > window.innerWidth - 4 ? Math.max(4, entry.left - w + 2) : right,
      top: Math.max(4, Math.min(entry.top - 5, window.innerHeight - h - 4)),
    });
  }, []);
  return (
    <div ref={box} className={styles.fly} style={pos ?? { left: 0, top: 0 }}>
      <Lines
        lines={side.items ?? []}
        galleries={side.galleries}
        close={close}
        label={side.label}
        onBack={onBack}
        focusFirst={byKey}
        testId={`fly-menu-${side.id}`}
      />
    </div>
  );
}

export function FlyMenu({
  lines,
  galleries,
  close,
  label,
  testId,
}: {
  lines: readonly FlyLine[];
  galleries?: readonly FlyGallery[];
  close: () => void;
  label: string;
  testId: string;
}) {
  return <Lines lines={lines} galleries={galleries} close={close} label={label} testId={testId} />;
}
