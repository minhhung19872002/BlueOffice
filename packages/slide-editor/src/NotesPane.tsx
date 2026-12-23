import { useState, type PointerEvent, type ReactNode } from 'react';
import styles from './SlideEditor.module.css';

const KEY = 'bo.slide.notesHeight';
/** One line of notes, as the reference presentation app opens it (measured: 32 px). */
export const NOTES_MIN = 32;
const NOTES_MAX = 600;
const STEP = 16;

const fit = (h: number) => Math.min(NOTES_MAX, Math.max(NOTES_MIN, Math.round(h)));

function saved(): number {
  try {
    const h = Number(localStorage.getItem(KEY));
    return h > 0 ? fit(h) : NOTES_MIN;
  } catch {
    return NOTES_MIN;
  }
}

/**
 * The speaker notes under the slide. The upper edge drags; with the keyboard ↑ / ↓ change the
 * height, Home / End take the least and the most, a double click goes back to one line. The
 * height is kept per browser / app.
 */
export function NotesPane({
  label,
  resizeLabel,
  children,
}: {
  label: string;
  resizeLabel: string;
  children: ReactNode;
}) {
  const [height, setHeight] = useState(saved);
  const [drag, setDrag] = useState<{ y: number; h: number } | null>(null);
  const keep = (h: number) => {
    const next = fit(h);
    setHeight(next);
    try {
      localStorage.setItem(KEY, String(next));
    } catch {
      // Storage unavailable: the height lasts for this session.
    }
  };
  const moved = (e: PointerEvent, from: { y: number; h: number }) => from.h + from.y - e.clientY;
  return (
    <div className={styles.notesPane} style={{ height }} data-testid="notes-pane">
      <div
        role="separator"
        aria-orientation="horizontal"
        aria-label={resizeLabel}
        aria-valuenow={height}
        aria-valuemin={NOTES_MIN}
        aria-valuemax={NOTES_MAX}
        tabIndex={0}
        className={styles.notesSplitter}
        data-testid="notes-splitter"
        onPointerDown={(e) => {
          e.preventDefault();
          e.currentTarget.setPointerCapture?.(e.pointerId);
          // The height it really has: the window may be too low for the one asked for.
          setDrag({
            y: e.clientY,
            h: e.currentTarget.parentElement?.getBoundingClientRect().height || height,
          });
        }}
        onPointerMove={(e) => drag && setHeight(fit(moved(e, drag)))}
        onPointerUp={(e) => {
          if (drag && e.clientY !== drag.y) keep(moved(e, drag));
          setDrag(null);
        }}
        onPointerCancel={() => {
          if (drag) setHeight(fit(drag.h));
          setDrag(null);
        }}
        onDoubleClick={() => keep(NOTES_MIN)}
        onKeyDown={(e) => {
          const to: Record<string, number> = {
            ArrowUp: height + STEP,
            ArrowDown: height - STEP,
            Home: NOTES_MIN,
            End: NOTES_MAX,
          };
          const h = to[e.key];
          if (h === undefined) return;
          e.preventDefault();
          e.stopPropagation();
          keep(h);
        }}
      />
      <section className={styles.notes} aria-label={label}>
        {children}
      </section>
    </div>
  );
}
