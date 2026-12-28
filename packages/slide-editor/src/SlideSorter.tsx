/**
 * The slide sorter: every slide small, with a zoom of its own. Slides are selected (Ctrl, Shift),
 * dragged (Ctrl copies), and reached with the arrows, Home and End; Enter opens one.
 */
import {
  useEffect,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from 'react';
import { Star } from 'lucide-react';
import type { SlideSection } from '@blueoffice/platform';
import type { PaneEntry } from './sections';
import { formatElapsed } from './show';
import { useSlideWheel } from './SlideScroller';
import { AT_FULL, clampSorterZoom, gapAt, slideInRow, type Box } from './sorterPlaces';
import styles from './SlideSorter.module.css';

export interface SlideSorterProps {
  entries: PaneEntry[];
  count: number;
  /** The current slide. */
  shown: number;
  /** Several selected slides; empty: the current one. */
  selected: readonly number[];
  /** Width of a slide in CSS pixels at its full size. */
  fullWidth: number;
  zoom: number;
  label: string;
  onZoom: (zoom: number) => void;
  onGo: (index: number) => void;
  onSelect: (slides: number[]) => void;
  /** Double click or Enter: the slide in the normal view. */
  onOpen: (index: number) => void;
  /** The selected slides go before slide `to`; `copy` leaves them where they are. */
  onMove: (to: number, copy: boolean) => void;
  /** The menu of the slides, or of the gap after the current one. */
  onMenu: (at: { x: number; y: number }, gap: boolean) => void;
  onPaste: () => void;
  exec: (id: string) => void;
  header: (index: number, section: SlideSection) => ReactNode;
  canvas: (index: number, width: number) => ReactNode;
  name: (index: number) => string;
  hidden: readonly number[];
  /** Slides with a transition or animations. */
  effects: readonly number[];
  /** The milliseconds after which the show goes on by itself. */
  time: (index: number) => number | null;
}

export function SlideSorter(p: SlideSorterProps) {
  const [pane, setPane] = useState<HTMLDivElement | null>(null);
  const anchor = useRef(p.shown);
  const [drop, setDrop] = useState<ReturnType<typeof gapAt>>(null);
  const dragging = useRef(false);
  /** The gap after this slide was clicked: new slides go there, no slide is marked. */
  const [caret, setCaret] = useState<number | null>(null);
  const inGap = caret !== null && caret === p.shown && p.selected.length < 2;
  const width = Math.max(24, Math.round(p.fullWidth * AT_FULL * p.zoom));
  const picked = (i: number) =>
    p.selected.length > 1 ? p.selected.includes(i) : i === p.shown && !inGap;

  useSlideWheel(pane, { zoom: (by) => p.onZoom(clampSorterZoom(p.zoom + by / 10)) });

  // The keyboard is at the current slide, from the start and after each change.
  useEffect(() => {
    const el = pane?.querySelector<HTMLElement>(`[data-sorter="${p.shown}"]`);
    if (
      !el ||
      (document.querySelector('[role="dialog"], [role="menu"]') &&
        !pane?.contains(document.activeElement))
    )
      return;
    el.focus({ preventScroll: true });
    el.scrollIntoView?.({ block: 'nearest' });
  }, [pane, p.shown, p.count]);

  const boxes = (): Box[] =>
    [...(pane?.querySelectorAll<HTMLElement>('[data-sorter]') ?? [])].map((el) => {
      const r = el.getBoundingClientRect();
      return {
        index: Number(el.dataset.sorter),
        left: r.left,
        top: r.top,
        width: r.width,
        height: r.height,
      };
    });
  /** Over a slide its nearer side; elsewhere the nearest slide of the row. */
  const gapOf = (e: MouseEvent) => {
    const over = e.target instanceof Element ? e.target.closest('[data-sorter]') : null;
    const all = boxes();
    const own = all.find((b) => over && b.index === Number(over.getAttribute('data-sorter')));
    return gapAt(own ? [own] : all, e.clientX, e.clientY);
  };
  const only = (i: number) => {
    setCaret(null);
    anchor.current = i;
    p.onSelect([]);
    p.onGo(i);
  };
  const upTo = (i: number) => {
    setCaret(null);
    const a = p.selected.length > 1 ? anchor.current : p.shown;
    anchor.current = a;
    p.onSelect(Array.from({ length: Math.abs(i - a) + 1 }, (_, k) => Math.min(a, i) + k));
    p.onGo(i);
  };
  const intoGap = (e: MouseEvent): boolean => {
    // The gap before the first slide has no slide it follows.
    const to = gapOf(e)?.to;
    if (!to) return false;
    only(to - 1);
    setCaret(to - 1);
    return true;
  };
  const click = (e: MouseEvent, i: number) => {
    if (e.shiftKey) upTo(i);
    else if (e.ctrlKey || e.metaKey) {
      const now = p.selected.length > 1 ? [...p.selected] : [p.shown];
      const next = now.includes(i) ? now.filter((x) => x !== i) : [...now, i];
      if (!next.length) return;
      anchor.current = i;
      p.onSelect(next.length > 1 ? next : []);
      p.onGo(next.includes(i) ? i : next[next.length - 1]!);
    } else only(i);
  };

  const keys = (e: KeyboardEvent) => {
    if (e.altKey || !(e.target instanceof Element) || !e.target.closest('[data-sorter]')) return;
    const mod = e.ctrlKey || e.metaKey;
    const go = (i: number | null) => {
      if (i === null) return;
      const to = Math.max(0, Math.min(p.count - 1, i));
      if (e.shiftKey) upTo(to);
      else only(to);
    };
    const sel = p.selected.length > 1 ? [...p.selected].sort((a, b) => a - b) : [p.shown];
    const visible = p.entries.flatMap((x) => (x.kind === 'slide' ? [x.index] : []));
    const beside = (by: number) => visible[visible.indexOf(p.shown) + by] ?? null;
    const page = () => {
      const all = boxes();
      const own = all.find((b) => b.index === p.shown);
      const rows = new Set(all.map((b) => Math.round(b.top))).size;
      const tall = own && rows > 1 ? (all[all.length - 1]!.top - all[0]!.top) / (rows - 1) : 0;
      return tall > 0 ? Math.max(1, Math.floor((pane?.clientHeight ?? 0) / tall)) : 1;
    };
    const rows = (by: 1 | -1, n: number) => {
      const all = boxes();
      let at: number | null = null;
      for (let k = 0; k < n; k++) at = slideInRow(all, at ?? p.shown, by) ?? at;
      return at;
    };
    const back = e.key === 'ArrowLeft' || e.key === 'ArrowUp';
    let did = true;
    if (mod && /^Arrow/.test(e.key)) {
      // The same without a drag: one place on, with Shift to the start or the end.
      const to = e.shiftKey ? (back ? 0 : p.count) : back ? sel[0]! - 1 : sel[sel.length - 1]! + 2;
      if (to >= 0 && to <= p.count) p.onMove(to, false);
    } else if (e.key === 'ArrowLeft') go(beside(-1));
    else if (e.key === 'ArrowRight') go(beside(1));
    else if (e.key === 'ArrowUp') go(rows(-1, 1));
    else if (e.key === 'ArrowDown') go(rows(1, 1));
    else if (e.key === 'PageUp') go(rows(-1, page()));
    else if (e.key === 'PageDown') go(rows(1, page()));
    else if (e.key === 'Home') go(visible[0] ?? null);
    else if (e.key === 'End') go(visible[visible.length - 1] ?? null);
    else if (e.key === 'Enter' && !mod) p.onOpen(p.shown);
    else if (e.key === ' ' && !mod) only(p.shown);
    else if ((e.key === 'Delete' || e.key === 'Backspace') && !mod) {
      if (!inGap) p.exec('slide.delete');
    } else if (mod && !e.shiftKey && e.key.toLowerCase() === 'a') p.exec('slide.selectAll');
    else if (mod && e.key.toLowerCase() === 'd') p.exec('slide.duplicate');
    else did = false;
    if (did) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const over = (e: DragEvent) => {
    if (!dragging.current) return;
    e.preventDefault();
    const g = gapOf(e);
    if (g?.to !== drop?.to || g?.at !== drop?.at) setDrop(g);
  };
  const end = () => {
    dragging.current = false;
    setDrop(null);
  };

  return (
    <div
      ref={setPane}
      className={styles.sorter}
      role="group"
      aria-label={p.label}
      data-testid="slide-sorter"
      data-slide-thumbs
      onKeyDown={keys}
      onPaste={(e) => {
        e.preventDefault();
        e.stopPropagation();
        p.onPaste();
      }}
      onDragOver={over}
      onDrop={(e) => {
        if (!dragging.current) return;
        e.preventDefault();
        const to = gapOf(e)?.to;
        end();
        if (to !== undefined) p.onMove(to, e.ctrlKey);
      }}
      onContextMenu={(e) => {
        // Between the slides: what can be put there.
        if (e.target !== e.currentTarget) return;
        e.preventDefault();
        if (intoGap(e)) p.onMenu({ x: e.clientX, y: e.clientY }, true);
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) intoGap(e);
      }}
    >
      {p.entries.map((en) =>
        en.kind === 'section' ? (
          <div key={`s${en.section.id}`} className={styles.heading}>
            {p.header(en.index, en.section)}
          </div>
        ) : (
          <button
            key={en.index}
            type="button"
            draggable
            data-testid={`sorter-${en.index + 1}`}
            data-sorter={en.index}
            data-picked={picked(en.index) ? 'true' : undefined}
            data-hidden={p.hidden.includes(en.index) ? 'true' : undefined}
            data-drop={
              drop?.at === en.index ? drop.side : inGap && caret === en.index ? 'after' : undefined
            }
            tabIndex={en.index === p.shown ? 0 : -1}
            aria-current={en.index === p.shown}
            aria-pressed={picked(en.index)}
            aria-label={p.name(en.index)}
            className={styles.item}
            style={{ width }}
            onClick={(e) => click(e, en.index)}
            onDoubleClick={() => p.onOpen(en.index)}
            onContextMenu={(e) => {
              e.preventDefault();
              if (!picked(en.index)) only(en.index);
              p.onMenu({ x: e.clientX, y: e.clientY }, false);
            }}
            onDragStart={(e) => {
              if (!picked(en.index)) only(en.index);
              dragging.current = true;
              e.dataTransfer?.setData('text/plain', String(en.index));
            }}
            onDragEnd={end}
          >
            {p.canvas(en.index, width)}
            <span className={styles.foot}>
              <span className={styles.number}>{en.index + 1}</span>
              {(p.effects.includes(en.index) || p.time(en.index) !== null) && (
                <span className={styles.time}>
                  {p.effects.includes(en.index) && (
                    <Star
                      size={12}
                      fill="currentColor"
                      data-testid={`sorter-effect-${en.index + 1}`}
                    />
                  )}
                  {p.time(en.index) !== null && formatElapsed(p.time(en.index) ?? 0)}
                </span>
              )}
            </span>
          </button>
        ),
      )}
    </div>
  );
}
