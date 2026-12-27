import { textScale, type PageSize } from '@blueoffice/platform';
import { useTranslation } from '@blueoffice/i18n';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import styles from './Views.module.css';

export interface ReadModeProps {
  /** Document name shown in the bar. */
  name: string;
  /** Sizes of the laid-out pages (points). */
  pages: PageSize[];
  /** Page to start on (0-based). */
  start: number;
  /** Draw page `index` into `canvas`, `width` CSS pixels wide. */
  renderPage: (index: number, canvas: HTMLCanvasElement, width: number) => Promise<void>;
  /**
   * Lay the text out in columns of `width` × `height` points (`null`: the printed pages);
   * answers the page where page `at` of the layout before starts now.
   */
  layout?: (column: { width: number; height: number } | null, at: number) => Promise<number>;
  /** Leave read mode on a page. */
  onExit: (page: number) => void;
}

/** Room around the pages (CSS px). */
const MARGIN = 24;
const GAP = 24;
/** Widest text column (CSS px): longer lines are hard to follow. */
const MAX_COLUMN = 760;
const ZOOMS = [0.75, 1, 1.25, 1.5, 2, 2.5];

/** Pages per screen: two side by side when they fit at a readable size. */
export function spreadSize(width: number, height: number, page: PageSize | undefined): 1 | 2 {
  if (!page) return 1;
  const h = height - 2 * MARGIN;
  const k = h / page.height;
  return 2 * page.width * k + GAP + 2 * MARGIN <= width && width > 900 ? 2 : 1;
}

/** Column of the reading layout: two side by side in a wide window (CSS px). */
export function columnSize(width: number, height: number): { per: 1 | 2; w: number; h: number } {
  const per = width > 900 ? 2 : 1;
  const w = Math.min(MAX_COLUMN, (width - 2 * MARGIN - (per - 1) * GAP) / per);
  return {
    per,
    w: Math.max(200, Math.floor(w)),
    h: Math.max(200, Math.floor(height - 2 * MARGIN)),
  };
}

/** Points of a column at text size `zoom` (1 = 100 %). */
export const columnPoints = (c: { w: number; h: number }, zoom: number) => ({
  width: Math.round((c.w * 0.75 * textScale()) / zoom),
  height: Math.round((c.h * 0.75 * textScale()) / zoom),
});

/** First page of the screen holding `page`. */
export const spreadStart = (page: number, per: 1 | 2): number => page - (page % per);

/** First page of the screen `delta` screens away (clamped to the document). */
const stepTo = (page: number, delta: number, per: 1 | 2, total: number): number =>
  Math.min(
    spreadStart(Math.max(0, total - 1), per),
    Math.max(0, spreadStart(page, per) + delta * per),
  );

/**
 * Read mode: the document full window, one or two pages per screen, turned with
 * ←/→, PageUp/PageDown, Space, Home/End; Esc leaves.
 */
export function ReadMode({ name, pages, start, renderPage, layout, onExit }: ReadModeProps) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  // Keys go to read mode, not to the document's text input.
  useEffect(() => root.current?.focus(), []);
  const [size, setSize] = useState({ w: 1200, h: 800 });
  const [columns, setColumns] = useState(false);
  const [zoom, setZoom] = useState(1);
  const column = columnSize(size.w, size.h);
  const per = columns ? column.per : spreadSize(size.w, size.h, pages[0]);
  const [shownFrom, setFirst] = useState(start);
  // The screen starts on a page aligned to the spread size.
  const first = spreadStart(shownFrom, per);
  const total = pages.length;
  const shown = Array.from({ length: per }, (_, i) => first + i).filter((i) => i < total);

  useLayoutEffect(() => {
    const el = host.current;
    if (!el) return;
    const measure = () => setSize({ w: el.clientWidth || 1200, h: el.clientHeight || 800 });
    measure();
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  }, []);

  // One layout at a time: the place read is kept through each of them.
  const queue = useRef(Promise.resolve(start));
  const place = useRef(start);
  useEffect(() => {
    place.current = first;
  }, [first]);
  const relayout = useCallback(
    (to: { width: number; height: number } | null) => {
      if (!layout) return Promise.resolve(place.current);
      queue.current = queue.current.then(async () => {
        const at = await layout(to, place.current).catch(() => place.current);
        place.current = at;
        setFirst(at);
        return at;
      });
      return queue.current;
    },
    [layout],
  );
  const { width: colW, height: colH } = columnPoints(column, zoom);
  const relayoutRef = useRef(relayout);
  useEffect(() => {
    relayoutRef.current = relayout;
  });
  const laidOut = useRef(false);
  useEffect(() => {
    if (!columns && !laidOut.current) return;
    laidOut.current = columns;
    const timer = setTimeout(
      () => void relayoutRef.current(columns ? { width: colW, height: colH } : null),
      columns ? 80 : 0,
    );
    return () => clearTimeout(timer);
  }, [columns, colW, colH]);
  // Leaving goes back to the printed pages first, so that the page is one of theirs.
  const leave = useCallback(() => {
    if (!laidOut.current) return onExit(place.current);
    laidOut.current = false;
    void relayoutRef.current(null).then(onExit);
  }, [onExit]);

  const go = (delta: number) => setFirst((raw) => stepTo(raw, delta, per, total));
  useEffect(() => {
    const go = (delta: number) => setFirst((raw) => stepTo(raw, delta, per, total));
    const onKey = (e: KeyboardEvent) => {
      switch (e.key) {
        case 'Escape':
          leave();
          break;
        case 'ArrowRight':
        case 'ArrowDown':
        case 'PageDown':
        case ' ':
          go(1);
          break;
        case 'ArrowLeft':
        case 'ArrowUp':
        case 'PageUp':
          go(-1);
          break;
        case 'Home':
          setFirst(0);
          break;
        case 'End':
          setFirst(spreadStart(Math.max(0, total - 1), per));
          break;
        default:
          return;
      }
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [leave, per, total]);

  const last = shown[shown.length - 1] ?? first;
  return (
    <div
      ref={root}
      tabIndex={-1}
      className={styles.read}
      role="dialog"
      aria-label={t('views.read.title')}
      data-testid="read-mode"
    >
      <div className={styles.readBar}>
        <strong>{name}</strong>
        <span data-testid="read-position">
          {shown.length > 1
            ? t('views.read.pages', { from: first + 1, to: last + 1, total })
            : t('views.read.page', { n: first + 1, total })}
        </span>
        <span className={styles.spacer} />
        {layout && (
          <button
            type="button"
            aria-pressed={columns}
            data-testid="read-columns"
            onClick={() => setColumns((c) => !c)}
          >
            {t('views.read.columns')}
          </button>
        )}
        {columns &&
          ([-1, 1] as const).map((d) => {
            const next = ZOOMS[ZOOMS.indexOf(zoom) + d];
            return (
              <button
                key={d}
                type="button"
                disabled={next === undefined}
                aria-label={t(d < 0 ? 'views.read.smaller' : 'views.read.larger')}
                data-testid={d < 0 ? 'read-smaller' : 'read-larger'}
                onClick={() => next !== undefined && setZoom(next)}
              >
                {d < 0 ? 'A−' : 'A+'}
              </button>
            );
          })}
        <button
          type="button"
          onClick={() => go(-1)}
          disabled={first === 0}
          aria-label={t('views.read.previous')}
          data-testid="read-previous"
        >
          ‹
        </button>
        <button
          type="button"
          onClick={() => go(1)}
          disabled={last >= total - 1}
          aria-label={t('views.read.next')}
          data-testid="read-next"
        >
          ›
        </button>
        <button type="button" onClick={leave} data-testid="read-exit">
          {t('views.read.exit')}
        </button>
      </div>
      <div ref={host} className={styles.readPages}>
        {shown.map((i) => (
          <ReadPage
            key={i}
            index={i}
            page={pages[i]}
            height={size.h - 2 * MARGIN}
            maxWidth={(size.w - 2 * MARGIN - (per - 1) * GAP) / per}
            render={renderPage}
          />
        ))}
      </div>
    </div>
  );
}

function ReadPage({
  index,
  page,
  height,
  maxWidth,
  render,
}: {
  index: number;
  page: PageSize | undefined;
  height: number;
  maxWidth: number;
  render: ReadModeProps['renderPage'];
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  const k = page ? Math.min(height / page.height, maxWidth / page.width) : 1;
  const width = Math.max(50, Math.round((page?.width ?? 595) * k));
  useEffect(() => {
    if (ref.current) void render(index, ref.current, width).catch(() => {});
  }, [index, width, render]);
  return (
    <canvas ref={ref} className={styles.readPage} data-testid="read-page" data-page={index + 1} />
  );
}
