import { useEffect, useLayoutEffect, useRef } from 'react';
import styles from './SlideScroller.module.css';

/** One notch of a mouse wheel (px). */
const NOTCH = 100;
/** The bar rests this long before its slide opens: a drag passes over many. */
const REST_MS = 60;

/** Whole notches in `sum`, and what is left over (small steps of a touch pad add up). */
export function wheelSteps(sum: number): { steps: number; rest: number } {
  const steps = Math.trunc(sum / NOTCH);
  return { steps, rest: sum - steps * NOTCH };
}

/** The slide at scroll position `top` of a bar whose page is `page` px high. */
export function slideAt(top: number, page: number, count: number): number {
  if (page <= 0) return 0;
  return Math.max(0, Math.min(count - 1, Math.round(top / page)));
}

/**
 * The wheel over the slide: the next or previous slide; with Ctrl, the zoom. A slide larger than the
 * stage scrolls first and turns at its end.
 */
export function useSlideWheel(
  stage: HTMLElement | null,
  on: { turn?: (by: number) => void; zoom: (by: number) => void },
): void {
  const latest = useRef(on);
  useEffect(() => {
    latest.current = on;
  });
  useEffect(() => {
    if (!stage) return;
    let sum = 0;
    let zoomSum = 0;
    const onWheel = (e: WheelEvent) => {
      if (e.deltaY === 0) return;
      // A 3-D model being panned and zoomed takes the wheel itself.
      if (e.target instanceof Element && e.target.closest('[data-pan-zoom="true"]')) return;
      const px = e.deltaMode === 0 ? e.deltaY : e.deltaY * 33;
      if (e.ctrlKey) {
        e.preventDefault();
        const z = wheelSteps(zoomSum + px);
        zoomSum = z.rest;
        if (z.steps) latest.current.zoom(-z.steps);
        return;
      }
      // Without slides to turn (the sorter) the pane scrolls.
      if (!latest.current.turn) return;
      const room =
        px > 0
          ? stage.scrollHeight - stage.clientHeight - stage.scrollTop > 1
          : stage.scrollTop > 0;
      if (stage.dataset.zoomed && room) {
        sum = 0;
        return;
      }
      e.preventDefault();
      const s = wheelSteps(Math.sign(sum) === -Math.sign(px) ? px : sum + px);
      sum = s.rest;
      if (s.steps) latest.current.turn?.(s.steps);
    };
    stage.addEventListener('wheel', onWheel, { passive: false });
    return () => stage.removeEventListener('wheel', onWheel);
  }, [stage]);
}

/**
 * The scroll bar beside the slide, through the slides of the deck, with the buttons for the previous
 * and the next slide under it. The slide panel offers the same to the keyboard and to screen readers.
 */
export function SlideScroller({
  current,
  count,
  onSlide,
  labels,
}: {
  current: number;
  count: number;
  onSlide: (slide: number) => void;
  labels: { previous: string; next: string };
}) {
  const bar = useRef<HTMLDivElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The slide and the bar may move again while the timer waits: it compares with what is shown then.
  const latest = useRef({ current, onSlide });
  useLayoutEffect(() => {
    latest.current = { current, onSlide };
  });
  // Placed with the slide, not after it: a timer that ends in between must not see the old place.
  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const place = () => {
      if (slideAt(el.scrollTop, el.clientHeight, count) !== current)
        el.scrollTop = current * el.clientHeight;
    };
    place();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      el.scrollTop = current * el.clientHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [current, count]);
  useEffect(() => () => clearTimeout(timer.current), []);
  const keep = (e: { preventDefault: () => void }) => e.preventDefault();
  return (
    <div className={styles.scroller} data-testid="slide-scroller">
      <div
        ref={bar}
        className={styles.bar}
        data-testid="slide-scrollbar"
        aria-hidden="true"
        tabIndex={-1}
        onScroll={() => {
          clearTimeout(timer.current);
          timer.current = setTimeout(() => {
            const el = bar.current;
            if (!el) return;
            const to = slideAt(el.scrollTop, el.clientHeight, count);
            if (to !== latest.current.current) latest.current.onSlide(to);
          }, REST_MS);
        }}
      >
        <div style={{ height: `${Math.max(1, count) * 100}%` }} />
      </div>
      {([-1, 1] as const).map((by) => {
        const label = by < 0 ? labels.previous : labels.next;
        return (
          <button
            key={by}
            type="button"
            className={styles.turn}
            data-testid={by < 0 ? 'slide-previous' : 'slide-next'}
            aria-label={label}
            title={label}
            tabIndex={-1}
            disabled={by < 0 ? current <= 0 : current >= count - 1}
            // The caret stays where it is.
            onMouseDown={keep}
            onClick={() => onSlide(current + by)}
          >
            <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
              <path d={by < 0 ? 'M2 6 6 2l4 4M2 10l4-4 4 4' : 'M2 2l4 4 4-4M2 6l4 4 4-4'} />
            </svg>
          </button>
        );
      })}
    </div>
  );
}
