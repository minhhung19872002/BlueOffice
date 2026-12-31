/**
 * Page Layout view (SHEET-VIEW-001): the printed pages of a sheet beside and below each other as
 * the page breaks put them, the column and row headings and the rulers at the edges of the window,
 * headers and footers typed on the page (ECMA-376 Part 1, §18.3.1.46 headerFooter).
 */
import { GlyphStore, ImageStore, pxPerPt, renderPage } from '@blueoffice/canvas-host';
import { useTranslation } from '@blueoffice/i18n';
import type {
  HeaderFooterSpec,
  PageLayoutPage,
  PageSetupInfo,
  PrintPreviewInfo,
  SheetCommand,
  SheetHost,
} from '@blueoffice/platform';
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type MutableRefObject,
  type ReactNode,
} from 'react';
import { sheetMediaSource } from './cellMedia';
import { colName, type Range } from './grid';
import { joinSections, splitSections, type HfSections } from './hfCodes';
import css from './pageLayout.module.css';

/** Pixels between pages, and before the first one. */
const GAP = 8;
const EDGE = 16;
/** Pages this far outside the window are drawn already (pixels). */
const AHEAD = 900;

interface Placed {
  page: PageLayoutPage;
  index: number;
  /** Pixels from the corner of the first page's surroundings. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** Edges of the columns and rows, points of the page; one more than there are cells. */
  cols: number[];
  rows: number[];
}

/** Edges of cells whose sizes are given as runs of equal ones, from `from`. */
function edges(runs: readonly [number, number][], from: number, way = 1): number[] {
  const out = [from];
  let at = from;
  for (const [n, size] of runs) for (let i = 0; i < n; i++) out.push((at += size * way));
  return out;
}

/** Where the pages go: beside each other and below as the sheet is cut, one print area after another. */
export function placePages(pages: readonly PageLayoutPage[], scale: number): Placed[] {
  let top = EDGE;
  let area = 0;
  let next = EDGE;
  // A sheet that runs from the right: its first page is at the right.
  const rtl = pages.some((p) => p.rtl);
  const most = rtl ? Math.max(0, ...pages.map((p) => p.at?.[1] ?? 0)) : 0;
  return pages.map((page, index) => {
    const [w, h] = [page.width * scale, page.height * scale];
    // The pages of comments come after everything else.
    const [a, across, down] = page.at ?? [-1, 0, 0];
    if (a !== area) {
      area = a;
      top = next;
    }
    const y = page.at ? top + down * (h + GAP) : next;
    next = Math.max(next, y + h + GAP);
    const c = page.cells;
    return {
      page,
      index,
      x: EDGE + (rtl ? most - across : across) * (w + GAP),
      y,
      w,
      h,
      cols: c ? edges(c.colW, c.x, page.rtl ? -1 : 1) : [],
      rows: c ? edges(c.rowH, c.y) : [],
    };
  });
}

/** The part of `r` on a page, in points of the page. */
function partOf(p: Placed, r: Range) {
  const c = p.page.cells;
  if (!c) return null;
  const [r0, r1] = [Math.max(r.r0, c.r0), Math.min(r.r1, c.r1)];
  const [c0, c1] = [Math.max(r.c0, c.c0), Math.min(r.c1, c.c1)];
  if (r0 > r1 || c0 > c1) return null;
  const [from, to] = [p.cols[c0 - c.c0]!, p.cols[c1 - c.c0 + 1]!];
  const y = p.rows[r0 - c.r0]!;
  return { x: Math.min(from, to), y, w: Math.abs(to - from), h: p.rows[r1 - c.r0 + 1]! - y };
}

/** Marks of a ruler `length` points long whose zero is at `zero` (the margin). */
export function rulerMarks(length: number, zero: number, metric: boolean) {
  // Eighths of an inch, or half centimetres.
  const [step, per] = metric ? [72 / 2.54 / 2, 2] : [9, 8];
  const out: { at: number; size: 'unit' | 'half' | 'small'; label?: number }[] = [];
  for (let n = Math.ceil(-zero / step); zero + n * step <= length; n++) {
    const unit = n % per === 0;
    out.push({
      at: zero + n * step,
      size: unit ? 'unit' : !metric && n % 4 === 0 ? 'half' : 'small',
      ...(unit && n !== 0 ? { label: Math.abs(n / per) } : {}),
    });
  }
  return out;
}

const RULER = 18;
const MARK = { unit: RULER, half: 8, small: 5 };

/** The ruler above (or beside) one page, measured from its margins, with the selected cells. */
function Ruler({
  page,
  down,
  scale,
  metric,
  mark,
}: {
  page: PageLayoutPage;
  down: boolean;
  scale: number;
  metric: boolean;
  /** The selected cells: start and size in points of the page. */
  mark: [number, number] | null;
}) {
  const [ml, mr, mt, mb] = page.margins;
  const length = down ? page.height : page.width;
  const [first, last] = down ? [mt, mb] : [ml, mr];
  const w = length * scale;
  const marks = rulerMarks(length, first, metric);
  // Drawn lying; the one beside the page is turned.
  return (
    <svg width={down ? RULER : w} height={down ? w : RULER}>
      <g transform={down ? 'matrix(0 1 1 0 0 0)' : undefined}>
        <rect className={css.rulerMargin} width={w} height={RULER} />
        <rect
          className={css.rulerBody}
          x={first * scale}
          width={Math.max(0, w - (first + last) * scale)}
          height={RULER}
        />
        {mark && (
          <rect
            className={css.rulerMark}
            data-testid={down ? 'page-ruler-mark-v' : 'page-ruler-mark-h'}
            x={mark[0] * scale}
            width={mark[1] * scale}
            height={RULER}
          />
        )}
        {marks.map((m) => (
          <path key={m.at} d={`M${m.at * scale} 0v${MARK[m.size]}`} />
        ))}
      </g>
      {marks.map(
        (m) =>
          m.label !== undefined && (
            <text
              key={m.at}
              textAnchor="end"
              transform={
                down
                  ? `translate(${RULER - 7} ${m.at * scale + 3}) rotate(-90)`
                  : `translate(${m.at * scale - 2} 9)`
              }
            >
              {m.label}
            </text>
          ),
      )}
    </svg>
  );
}

type Part = 'header' | 'footer';
const SECTIONS = ['left', 'center', 'right'] as const;

/** The three sections of a header or footer, typed on the page; leaving them takes the text. */
function PartEditor({
  text,
  section,
  label,
  onDone,
}: {
  text: string;
  /** Where the caret goes. */
  section: number;
  label: (s: (typeof SECTIONS)[number]) => string;
  /** `null`: nothing changed. */
  onDone: (text: string | null) => void;
}) {
  const [value, setValue] = useState<HfSections>(() => splitSections(text));
  const done = useRef(false);
  const finish = (keep: boolean) => {
    if (done.current) return;
    done.current = true;
    const next = joinSections(value);
    onDone(keep && next !== joinSections(splitSections(text)) ? next : null);
  };
  return (
    <div
      className={css.partEditor}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) finish(true);
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key !== 'Escape') return;
        e.preventDefault();
        finish(false);
      }}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {SECTIONS.map((s, i) => (
        <textarea
          key={s}
          // The section that was clicked.
          autoFocus={i === section}
          aria-label={label(s)}
          style={{ textAlign: s }}
          spellCheck={false}
          value={value[s]}
          onChange={(e) => setValue({ ...value, [s]: e.target.value })}
        />
      ))}
    </div>
  );
}

function LayoutPage({
  host,
  glyphs,
  images,
  sheet,
  placed,
  scale,
  revision,
  onCell,
  onCellDouble,
  selection,
  editor,
  editing,
  onPart,
  onPartDone,
  gridlines,
  fail,
}: {
  host: SheetHost;
  glyphs: GlyphStore;
  images: ImageStore;
  sheet: number;
  placed: Placed;
  scale: number;
  revision: number;
  /** `x`: points into the cell from the side its text starts at. */
  onCell: (row: number, col: number, extend: boolean, x: number) => void;
  onCellDouble?: (row: number, col: number, x: number) => void;
  /** The active cell and the selected ones, outlined on the pages that print them. */
  selection?: { active: { row: number; col: number }; range: Range };
  /** The in-cell editor, drawn over the active cell while it is edited. */
  editor?: (fontScale: number) => ReactNode;
  /** The header or footer typed on this page, and its section. */
  editing: { part: Part; section: number } | null;
  onPart: (part: Part, section: number) => void;
  onPartDone: (part: Part, text: string | null) => void;
  gridlines: boolean;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);
  const { page, index, w, h } = placed;
  useEffect(() => {
    let live = true;
    void (async () => {
      const r = await host.exec<PrintPreviewInfo>({
        cmd: 'printPreview',
        sheet,
        page: index,
        layout: true,
      });
      const el = canvas.current;
      const ctx = el?.getContext('2d');
      if (!live || !r.page || !el || !ctx) return;
      await Promise.all([glyphs.ensure(r.page), images.ensure(r.page)]);
      if (!live) return;
      const dpr = window.devicePixelRatio || 1;
      el.width = Math.round(r.page.width * scale * dpr);
      el.height = Math.round(r.page.height * scale * dpr);
      renderPage(ctx, r.page, glyphs, scale * dpr, images);
      el.dataset.rendered = String(revision);
    })().catch(fail);
    return () => {
      live = false;
    };
  }, [host, glyphs, images, sheet, index, scale, revision, fail]);
  const px = (r: { x: number; y: number; w: number; h: number }) => ({
    left: r.x * scale,
    top: r.y * scale,
    width: r.w * scale,
    height: r.h * scale,
  });
  const a = selection?.active;
  const box = a ? partOf(placed, { r0: a.row, r1: a.row, c0: a.col, c1: a.col }) : null;
  const r = selection?.range;
  const many = !!r && (r.r0 !== r.r1 || r.c0 !== r.c1);
  const all = many && r ? partOf(placed, r) : null;
  const [ml, mr, mt, mb, mh, mf] = page.margins;
  const hitAt = (e: ReactMouseEvent<HTMLDivElement>) => {
    const b = e.currentTarget.getBoundingClientRect();
    return host.exec<{ row: number; col: number; x: number } | null>({
      cmd: 'pageHit',
      sheet,
      page: index,
      x: (e.clientX - b.left) / scale,
      y: (e.clientY - b.top) / scale,
    });
  };
  const click = (e: ReactMouseEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).tagName === 'TEXTAREA') return;
    const extend = e.shiftKey;
    void hitAt(e)
      .then((hit) => hit && onCell(hit.row, hit.col, extend, hit.x))
      .catch(fail);
  };
  // Double-click on a cell edits it in place, as in the normal view.
  const doubleClick = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (!onCellDouble || (e.target as HTMLElement).tagName === 'TEXTAREA') return;
    void hitAt(e)
      .then((hit) => hit && onCellDouble(hit.row, hit.col, hit.x))
      .catch(fail);
  };
  const part = (which: Part) => {
    const text = page[which] ?? '';
    const head = which === 'header';
    const style = {
      left: (page.hfSides?.[0] ?? ml) * scale,
      right: (page.hfSides?.[1] ?? mr) * scale,
      ...(head ? { top: mh * scale } : { bottom: mf * scale }),
      height: Math.max(24, (head ? mt - mh : mb - mf) * scale),
    };
    if (editing?.part === which)
      return (
        <div className={css.part} style={style}>
          <PartEditor
            text={text}
            section={editing.section}
            label={(s) => `${t(`sheetViews.${which}Area`)}: ${t(`sheetViews.section.${s}`)}`}
            onDone={(v) => onPartDone(which, v)}
          />
        </div>
      );
    return (
      <button
        type="button"
        className={`${css.part} ${css.prompt}`}
        style={{ ...style, fontSize: 14 * scale }}
        title={t(`sheetViews.${which}Area`)}
        aria-label={t(`sheetViews.${which}Area`)}
        data-testid={`page-layout-${which}-${index}`}
        onClick={(e) => {
          e.stopPropagation();
          const b = e.currentTarget.getBoundingClientRect();
          const third = Math.floor(((e.clientX - b.left) / (b.width || 1)) * 3);
          // From the keyboard (no position), or an empty one: the middle.
          onPart(which, text && e.detail > 0 ? Math.max(0, Math.min(2, third)) : 1);
        }}
      >
        {!text && t(head ? 'sheetViews.addHeader' : 'sheetViews.addFooter')}
      </button>
    );
  };
  return (
    <div
      className={css.page}
      style={{ left: placed.x, top: placed.y, width: w, height: h }}
      data-testid={`page-layout-page-${index}`}
      onClick={click}
      onDoubleClick={doubleClick}
    >
      <canvas ref={canvas} style={{ width: w, height: h }} />
      {gridlines && page.cells && (
        // The first line across and down: the cells draw those after them.
        <div
          className={css.gridEdge}
          data-rtl={page.rtl || undefined}
          style={px({
            x: Math.min(page.cells.x, placed.cols[placed.cols.length - 1]!),
            y: page.cells.y,
            w: Math.abs(placed.cols[placed.cols.length - 1]! - page.cells.x),
            h: placed.rows[placed.rows.length - 1]! - page.cells.y,
          })}
        />
      )}
      {page.spare && (
        <div className={css.hint} style={{ fontSize: 14 * scale }}>
          {t('sheetViews.addData')}
        </div>
      )}
      {all && (
        <div className={css.range} data-testid={`page-layout-range-${index}`} style={px(all)} />
      )}
      {box && editor && (
        <div
          className={css.cellEdit}
          data-testid={`page-layout-editor-${index}`}
          style={{
            left: box.x * scale,
            top: box.y * scale,
            minWidth: box.w * scale,
            height: box.h * scale,
          }}
        >
          {editor(scale * (page.cells?.scale ?? 1))}
        </div>
      )}
      {box && !editor && !many && (
        <div
          className={css.activeCell}
          data-testid={`page-layout-active-${index}`}
          style={px(box)}
        />
      )}
      {part('header')}
      {part('footer')}
    </div>
  );
}

/** Headings of the pages in view, aligned with their cells. */
function Headings({
  pages,
  rows,
  scale,
  range,
  offset,
  onPick,
}: {
  /** The pages of one row (columns) or one column (rows) of pages. */
  pages: Placed[];
  rows: boolean;
  scale: number;
  range: Range | undefined;
  offset: number;
  onPick: (index: number, extend: boolean) => void;
}) {
  const [from, to] = range ? (rows ? [range.r0, range.r1] : [range.c0, range.c1]) : [1, 0];
  return (
    <div
      className={css.headings}
      style={{ transform: rows ? `translateY(${-offset}px)` : `translateX(${-offset}px)` }}
    >
      {pages.flatMap((p) => {
        const c = p.page.cells;
        if (!c) return [];
        const at = rows ? p.rows : p.cols;
        const start = rows ? p.y : p.x;
        const first = rows ? c.r0 : c.c0;
        return at.slice(1).flatMap((end, i) => {
          const size = Math.abs(end - at[i]!) * scale;
          if (size <= 0) return [];
          const n = first + i;
          const pos = start + Math.min(at[i]!, end) * scale;
          return [
            <div
              key={n}
              className={css.heading}
              data-heading={n}
              data-on={(n >= from && n <= to) || undefined}
              style={rows ? { top: pos, height: size } : { left: pos, width: size }}
              onMouseDown={(e) => {
                e.preventDefault();
                if (e.button === 0) onPick(n, e.shiftKey);
              }}
            >
              {rows ? n + 1 : colName(n)}
            </div>,
          ];
        });
      })}
    </div>
  );
}

/** Page Layout view: the sheet's printed pages. */
export function PageLayoutView({
  host,
  sheet,
  revision,
  zoom,
  exec,
  onCell,
  onCellDouble,
  onHeading,
  onKeyDown,
  regionRef,
  selection,
  editor,
  ruler = false,
  headings = false,
  gridlines = false,
  start,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  revision: number;
  zoom: number;
  exec: <R>(cmd: SheetCommand) => Promise<R | null>;
  /** Rulers above and beside the page of the active cell. */
  ruler?: boolean;
  /** Column letters and row numbers. */
  headings?: boolean;
  gridlines?: boolean;
  /** The lower or right pane of a split window: opens at this cell and stays where it is. */
  start?: { row: number; col: number };
  /** `x`: points into the cell from the side its text starts at. */
  onCell: (row: number, col: number, extend: boolean, x: number) => void;
  /** Double-click on a cell (edit it in place). */
  onCellDouble?: (row: number, col: number, x: number) => void;
  /** A click on a heading: the whole row or column. */
  onHeading?: (rows: boolean, index: number, extend: boolean) => void;
  /** Keys while the pages have the focus (shortcuts, typing into the selected cell). */
  onKeyDown?: (e: ReactKeyboardEvent<HTMLDivElement>) => void;
  /** Receives the focusable pages element (the editor returns the focus to it). */
  regionRef?: MutableRefObject<HTMLDivElement | null>;
  selection?: { active: { row: number; col: number }; range: Range };
  /** The in-cell editor while the active cell is edited (given the text scale). */
  editor?: (fontScale: number) => ReactNode;
  fail: (e: unknown) => void;
}) {
  const { t, i18n } = useTranslation();
  const [pages, setPages] = useState<PageLayoutPage[]>([]);
  const scroller = useRef<HTMLDivElement | null>(null);
  const [port, setPort] = useState({ x: 0, y: 0, w: 0, h: 0 });
  const [editing, setEditing] = useState<{ index: number; part: Part; section: number } | null>(
    null,
  );
  const glyphs = useMemo(() => new GlyphStore(host), [host]);
  const images = useMemo(() => new ImageStore(sheetMediaSource(host)), [host]);
  useEffect(() => () => images.clear(), [images]);
  useEffect(() => {
    let live = true;
    void host
      .exec<{ pages: PageLayoutPage[] }>({
        cmd: 'pageLayout',
        sheet,
        spare: true,
      })
      .then((r) => live && setPages(r.pages))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [host, sheet, revision, fail]);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const read = () =>
      setPort({ x: el.scrollLeft, y: el.scrollTop, w: el.clientWidth, h: el.clientHeight });
    read();
    el.addEventListener('scroll', read, { passive: true });
    const size = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(read);
    size?.observe(el);
    return () => {
      el.removeEventListener('scroll', read);
      size?.disconnect();
    };
  }, []);
  const scale = pxPerPt() * zoom;
  const placed = useMemo(() => placePages(pages, scale), [pages, scale]);
  const near = placed.filter(
    (p) =>
      p.x < port.x + port.w + AHEAD &&
      p.x + p.w > port.x - AHEAD &&
      p.y < port.y + port.h + AHEAD &&
      p.y + p.h > port.y - AHEAD,
  );
  const width = Math.max(0, ...placed.map((p) => p.x + p.w)) + EDGE;
  const height = Math.max(0, ...placed.map((p) => p.y + p.h)) + EDGE;
  const a = selection?.active;
  const onPage = a && placed.find((p) => partOf(p, { r0: a.row, r1: a.row, c0: a.col, c1: a.col }));
  const measured = onPage ?? placed[0];
  const chosen = onPage && selection ? partOf(onPage, selection.range) : null;
  // The active cell stays in the window as the selection moves.
  const cell = onPage && a && partOf(onPage, { r0: a.row, r1: a.row, c0: a.col, c1: a.col });
  const goal =
    onPage && cell
      ? [onPage.x + cell.x * scale, onPage.y + cell.y * scale, cell.w * scale, cell.h * scale]
      : null;
  // A second pane stays where it is.
  const goalKey = start ? undefined : goal?.map(Math.round).join();
  useEffect(() => {
    const el = scroller.current;
    if (!el || !goalKey) return;
    const [x = 0, y = 0, w = 0, h = 0] = goalKey.split(',').map(Number);
    if (x < el.scrollLeft) el.scrollLeft = x - EDGE;
    else if (x + w > el.scrollLeft + el.clientWidth) el.scrollLeft = x + w - el.clientWidth + EDGE;
    if (y < el.scrollTop) el.scrollTop = y - EDGE;
    else if (y + h > el.scrollTop + el.clientHeight) el.scrollTop = y + h - el.clientHeight + EDGE;
  }, [goalKey]);

  const started = useRef(false);
  useEffect(() => {
    const el = scroller.current;
    if (!el || !start || started.current || !placed.length) return;
    started.current = true;
    const { row, col } = start;
    for (const p of placed) {
      const b = partOf(p, { r0: row, r1: row, c0: col, c1: col });
      if (b) el.scrollTo(p.x + b.x * scale - EDGE, p.y + b.y * scale - EDGE);
    }
  }, [start, placed, scale]);

  // The headings are those of the pages at the corner of the window.
  const corner =
    near.find((p) => p.page.at && p.y + p.h > port.y && p.x + p.w > port.x) ?? placed[0];
  const at = corner?.page.at;
  const line = (rows: boolean) =>
    near.filter((p) => {
      const q = p.page.at;
      return !!at && !!q && q[0] === at[0] && (rows ? q[1] === at[1] : q[2] === at[2]);
    });
  const pick = (rows: boolean) => (index: number, extend: boolean) => {
    onHeading?.(rows, index, extend);
    scroller.current?.focus({ preventScroll: true });
  };
  const partDone = async (part: Part, text: string | null) => {
    const kind = (editing && pages[editing.index]?.hf) || 'odd';
    setEditing(null);
    if (text !== null) {
      const p = await host.exec<PageSetupInfo>({ cmd: 'pageSetup', sheet });
      const key = `${kind}${part === 'header' ? 'Header' : 'Footer'}` as const;
      const headerFooter: HeaderFooterSpec = { ...p.extra.headerFooter, [key]: text };
      await exec({ cmd: 'setPageSetup', sheet, headerFooter });
    }
    if (document.activeElement === document.body) scroller.current?.focus({ preventScroll: true });
  };
  return (
    <div
      className={css.frame}
      data-ruler={ruler || undefined}
      data-headings={headings || undefined}
    >
      {ruler &&
        measured &&
        [false, true].map((down) => (
          <div
            key={String(down)}
            className={down ? css.rulerV : css.rulerH}
            data-testid={down ? 'page-ruler-v' : 'page-ruler-h'}
            aria-hidden
          >
            <div
              style={{
                transform: down
                  ? `translateY(${measured.y - port.y}px)`
                  : `translateX(${measured.x - port.x}px)`,
              }}
            >
              <Ruler
                page={measured.page}
                down={down}
                scale={scale}
                metric={!i18n.language.startsWith('en-US')}
                mark={chosen && (down ? [chosen.y, chosen.h] : [chosen.x, chosen.w])}
              />
            </div>
          </div>
        ))}
      {headings &&
        [false, true].map((rows) => (
          <div
            key={String(rows)}
            className={rows ? css.rowHeads : css.colHeads}
            data-testid={rows ? 'page-headings-rows' : 'page-headings-cols'}
            aria-hidden
          >
            <Headings
              pages={line(rows)}
              rows={rows}
              scale={scale}
              range={selection?.range}
              offset={rows ? port.y : port.x}
              onPick={pick(rows)}
            />
          </div>
        ))}
      <div
        className={css.pages}
        data-testid={start ? 'page-layout-split' : 'page-layout-view'}
        role="region"
        aria-label={t('sheetViews.layoutView')}
        tabIndex={0}
        ref={(el) => {
          scroller.current = el;
          if (regionRef) regionRef.current = el;
        }}
        onKeyDown={onKeyDown}
      >
        <div className={css.desk} style={{ width, height }}>
          {near.map((p) => (
            <LayoutPage
              key={p.index}
              host={host}
              glyphs={glyphs}
              images={images}
              sheet={sheet}
              placed={p}
              scale={scale}
              revision={revision}
              onCell={onCell}
              {...(onCellDouble ? { onCellDouble } : {})}
              {...(selection ? { selection } : {})}
              {...(editor ? { editor } : {})}
              editing={editing?.index === p.index ? editing : null}
              onPart={(part, section) => setEditing({ index: p.index, part, section })}
              onPartDone={(part, text) => void partDone(part, text).catch(fail)}
              gridlines={gridlines}
              fail={fail}
            />
          ))}
        </div>
      </div>
    </div>
  );
}
