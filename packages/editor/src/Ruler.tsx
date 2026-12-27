import { useTranslation } from '@blueoffice/i18n';
import type {
  EditCommand,
  FormatState,
  PageSetupSpec,
  TabKind,
  TabSpec,
  TableFrame,
} from '@blueoffice/platform';
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import styles from './Ruler.module.css';
import { columnLines, rowLines } from './tableFrame';

/** Ruler thickness in CSS pixels. */
export const RULER_SIZE = 22;

/** Page box in workspace coordinates (CSS pixels). */
export interface PageBox {
  x: number;
  y: number;
  w: number;
  h: number;
  /** Screen pixels per point. */
  k: number;
  /** `clip-path` keeping what is drawn over the page inside its pane (split view). */
  clip?: string;
}

/** Page `page` of `view` in the coordinates of `host`. */
export function pageBoxIn(
  host: Element,
  view: { pageRect(page: number): DOMRect | null; pxPerPoint: number; scroller: Element },
  page: number,
): PageBox | null {
  const r = view.pageRect(page);
  if (!r) return null;
  const w = host.getBoundingClientRect();
  const pane = view.scroller.getBoundingClientRect();
  const clip = `inset(${Math.max(0, pane.top - w.top)}px 0 ${Math.max(0, w.bottom - pane.bottom)}px)`;
  return {
    x: r.left - w.left,
    y: r.top - w.top,
    w: r.width,
    h: r.height,
    k: view.pxPerPoint,
    clip,
  };
}

type Run = (cmd: EditCommand) => Promise<unknown>;

/** Units: centimetres (vi-VN) or inches (en-US). */
function unitsOf(language: string) {
  return language === 'en-US'
    ? { unit: 1440, minor: 180, snap: 90, label: 'in' }
    : { unit: 567, minor: 141.75, snap: 70.875, label: 'cm' };
}

const TAB_KINDS: TabKind[] = ['left', 'center', 'right', 'decimal'];
const TAB_GLYPH: Record<TabKind, string> = {
  left: '⌊',
  center: '⊥',
  right: '⌋',
  decimal: '⊥.',
  bar: '|',
};

/** Page setup of the caret's section as a `setPageSetup` spec. */
export function setupOf(f: FormatState | null | undefined): PageSetupSpec | null {
  const s = f?.section;
  if (!s || !s.width) return null;
  return {
    width: s.width,
    height: s.height,
    marginTop: s.marginTop,
    marginBottom: s.marginBottom,
    marginLeft: s.marginLeft,
    marginRight: s.marginRight,
    header: s.header,
    footer: s.footer,
    columns: s.columns,
    columnSpace: s.columnSpace,
  };
}

type DragKind =
  | 'marginLeft'
  | 'marginRight'
  | 'marginTop'
  | 'marginBottom'
  | 'first'
  | 'hanging'
  | 'left'
  | 'right'
  | 'tab'
  | 'column'
  | 'row';

interface Drag {
  kind: DragKind;
  /** Current position in twips along the ruler (from the page edge). */
  pos: number;
  /** Pointer moved away from the ruler (tab removal). */
  away: boolean;
  /** Number of the tab stop, column line or row. */
  tab?: number;
}

function ticks(length: number, unit: number, minor: number, origin: number) {
  const out: { at: number; major: boolean; half: boolean; label?: number }[] = [];
  const n0 = Math.ceil(-origin / minor);
  const n1 = Math.floor((length - origin) / minor);
  const per = Math.round(unit / minor);
  for (let n = n0; n <= n1; n++) {
    const major = n % per === 0;
    out.push({
      at: origin + n * minor,
      major,
      half: per % 2 === 0 && !major && n % (per / 2) === 0,
      label: major && n !== 0 ? Math.abs(n / per) : undefined,
    });
  }
  return out;
}

/** An indent marker: white with a grey outline, pointing down or up, or the box below. */
function Marker({ shape }: { shape: 'down' | 'up' | 'box' }) {
  const d = {
    down: 'M.5.5h10v3.5L5.5 8.5.5 4z',
    up: 'M5.5.5l5 4v3.5H.5V4.5z',
    box: 'M.5.5h10v4H.5z',
  }[shape];
  const h = shape === 'box' ? 5 : 9;
  return (
    <svg width="11" height={h} viewBox={`0 0 11 ${h}`} aria-hidden="true">
      <path d={d} fill="#fff" stroke="#8a8a8a" />
    </svg>
  );
}

/**
 * Horizontal and vertical rulers of the caret's page: margins (ECMA-376 Part 1,
 * §17.6.11 pgMar), paragraph indents (§17.3.1.12 ind) and tab stops (§17.3.1.37 tabs)
 * are dragged; clicking the horizontal ruler adds a tab stop of the selected kind,
 * dragging one off the ruler removes it. Every change is an engine command.
 */
export function Rulers({
  box,
  format,
  run,
  language,
  disabled,
  table,
}: {
  box: PageBox | null;
  format: FormatState | null | undefined;
  run: Run;
  language: string;
  disabled: boolean;
  /** The caret's table: its column and row markers, indents within the cell. */
  table: TableFrame | null;
}) {
  const { t } = useTranslation();
  const [tabKind, setTabKind] = useState<TabKind>('left');
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragRef = useRef<Drag | null>(null);
  const track = useRef<HTMLDivElement>(null);
  const vtrack = useRef<HTMLDivElement>(null);
  const setup = setupOf(format);
  const u = unitsOf(language);

  useEffect(() => {
    dragRef.current = drag;
  }, [drag]);

  if (!box || !setup) {
    return (
      <>
        <div className={styles.corner} />
        <div className={styles.hruler} data-testid="ruler" />
        <div className={styles.vruler} data-testid="vruler" />
      </>
    );
  }
  const k = box.w / setup.width; // px per twip
  const kv = box.h / setup.height;
  const ml = setup.marginLeft;
  const textRight = setup.width - setup.marginRight;
  // In a table the ruler starts at the text of the caret's cell.
  const from = table ? table.text[0] * 20 : ml;
  const to = table ? table.text[1] * 20 : textRight;
  const columns = table ? columnLines(table) : [];
  const rows = table ? rowLines(table) : [];
  const left = format?.indentLeft ?? 0;
  const right = format?.indentRight ?? 0;
  const first = format?.firstLine ?? 0;
  const tabs: TabSpec[] = format?.tabs ?? [];
  const snap = (tw: number, alt: boolean) =>
    alt ? Math.round(tw) : Math.round(Math.round(tw / u.snap) * u.snap);

  const posOf = (e: { clientX: number; clientY: number }, vertical: boolean, alt: boolean) => {
    if (vertical) {
      const r = vtrack.current?.getBoundingClientRect();
      return snap(r ? (e.clientY - r.top) / kv : 0, alt);
    }
    const r = track.current?.getBoundingClientRect();
    return snap(r ? (e.clientX - r.left) / k : 0, alt);
  };

  const commit = (d: Drag) => {
    const clampH = (v: number) => Math.max(0, Math.min(setup.width, v));
    const clampV = (v: number) => Math.max(0, Math.min(setup.height, v));
    const indents = (l: number, r: number, f: number) =>
      run({ cmd: 'formatParagraph', format: { kind: 'indents', left: l, right: r, firstLine: f } });
    switch (d.kind) {
      case 'marginLeft':
        return run({ cmd: 'setPageSetup', setup: { ...setup, marginLeft: clampH(d.pos) } });
      case 'marginRight':
        return run({
          cmd: 'setPageSetup',
          setup: { ...setup, marginRight: clampH(setup.width - d.pos) },
        });
      case 'marginTop':
        return run({ cmd: 'setPageSetup', setup: { ...setup, marginTop: clampV(d.pos) } });
      case 'marginBottom':
        return run({
          cmd: 'setPageSetup',
          setup: { ...setup, marginBottom: clampV(setup.height - d.pos) },
        });
      case 'column':
        return run({
          cmd: 'tableEdit',
          edit: {
            kind: 'columnLine',
            line: columns[d.tab ?? 0]![0],
            delta: Math.round(d.pos - columns[d.tab ?? 0]![1] * 20),
          },
        });
      case 'row': {
        const r = rows[d.tab ?? 0]!;
        const height = Math.max(1, Math.round(d.pos - r.top * 20));
        return run({ cmd: 'tableEdit', edit: { kind: 'rowLine', row: r.row, height } });
      }
      case 'first':
        return indents(left, right, d.pos - from - left);
      case 'hanging': {
        const l = Math.max(0, d.pos - from);
        return indents(l, right, left + first - l);
      }
      case 'left':
        return indents(Math.max(0, d.pos - from), right, first);
      case 'right':
        return indents(left, to - d.pos, first);
      case 'tab': {
        const rest = tabs.filter((_, i) => i !== d.tab);
        const next = d.away
          ? rest
          : [...rest, { ...tabs[d.tab ?? 0]!, pos: Math.max(0, d.pos - from) }];
        return run({
          cmd: 'formatParagraph',
          format: { kind: 'tabs', tabs: next.sort((a, b) => a.pos - b.pos) },
        });
      }
    }
  };

  const start = (e: ReactPointerEvent, kind: DragKind, tab?: number) => {
    if (disabled || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const vertical = kind === 'marginTop' || kind === 'marginBottom' || kind === 'row';
    const origin = { x: e.clientX, y: e.clientY };
    const d: Drag = { kind, pos: posOf(e, vertical, e.altKey), away: false, tab };
    setDrag(d);
    dragRef.current = d;
    const move = (ev: PointerEvent) => {
      const away = kind === 'tab' && Math.abs(ev.clientY - origin.y) > RULER_SIZE;
      const n: Drag = { kind, pos: posOf(ev, vertical, ev.altKey), away, tab };
      dragRef.current = n;
      setDrag(n);
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      const last = dragRef.current;
      setDrag(null);
      dragRef.current = null;
      if (last) void commit(last);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };

  // Positions (twips from the page's left edge), following a drag in progress.
  const live = (kind: DragKind, value: number) => (drag?.kind === kind ? drag.pos : value);
  const mlLive = live('marginLeft', ml);
  const mrLive = live('marginRight', textRight);
  const leftPos = live('left', live('hanging', from + left));
  const firstPos =
    drag?.kind === 'first'
      ? drag.pos
      : drag?.kind === 'left'
        ? drag.pos + first
        : from + left + first;
  const rightPos = live('right', to - right);
  const px = (tw: number) => tw * k;

  const addTab = (e: ReactPointerEvent) => {
    if (disabled || e.button !== 0) return;
    const pos = posOf(e, false, e.altKey) - from;
    if (pos <= 0 || pos >= to - from) return;
    const next = [...tabs.filter((x) => x.pos !== pos), { pos, align: tabKind }];
    void run({
      cmd: 'formatParagraph',
      format: { kind: 'tabs', tabs: next.sort((a, b) => a.pos - b.pos) },
    });
  };

  const hTicks = ticks(setup.width, u.unit, u.minor, from);
  const vTicks = ticks(setup.height, u.unit, u.minor, setup.marginTop);
  const mt = live('marginTop', setup.marginTop);
  const mb = live('marginBottom', setup.height - setup.marginBottom);
  const twLabel = (tw: number) =>
    `${(tw / u.unit).toLocaleString(language, { maximumFractionDigits: 2 })} ${u.label}`;

  return (
    <>
      <button
        type="button"
        className={styles.corner}
        data-testid="ruler-tab-type"
        data-kind={tabKind}
        title={t('ruler.tabType', { kind: t(`ruler.tab.${tabKind}`) })}
        aria-label={t('ruler.tabType', { kind: t(`ruler.tab.${tabKind}`) })}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setTabKind(TAB_KINDS[(TAB_KINDS.indexOf(tabKind) + 1) % TAB_KINDS.length]!)}
      >
        {TAB_GLYPH[tabKind]}
      </button>
      <div className={styles.hruler} data-testid="ruler" aria-label={t('ruler.horizontal')}>
        <div
          ref={track}
          className={styles.track}
          style={{ left: box.x - RULER_SIZE, width: box.w }}
          onPointerDown={addTab}
        >
          {!table && <div className={styles.margin} style={{ left: 0, width: px(mlLive) }} />}
          {!table && (
            <div
              className={styles.margin}
              style={{ left: px(mrLive), width: Math.max(0, box.w - px(mrLive)) }}
            />
          )}
          {table &&
            columns.map(([line, x], i) => (
              // Between the text of two cells: their margins.
              <div
                key={line}
                className={styles.margin}
                style={{
                  left: i ? px((x - table.margins[1]) * 20) : 0,
                  right: i < columns.length - 1 ? box.w - px((x + table.margins[0]) * 20) : 0,
                }}
              />
            ))}
          {hTicks.map((tk) => (
            <span
              key={tk.at}
              className={tk.major ? styles.major : tk.half ? styles.half : styles.minor}
              style={{ left: px(tk.at) }}
            >
              {/* No number half under a column marker. */}
              {tk.label !== undefined &&
                !columns.some(([, x]) => Math.abs(px(x * 20) - px(tk.at)) < 9) && (
                  <span className={styles.num}>{tk.label}</span>
                )}
            </span>
          ))}
          {columns.map(([line, x], i) => (
            <div
              key={line}
              className={styles.columnMark}
              data-testid="ruler-column"
              data-line={line}
              title={t('tableFrame.column')}
              style={{
                left: px(drag?.kind === 'column' && drag.tab === i ? drag.pos : x * 20) - 5,
              }}
              onPointerDown={(e) => start(e, 'column', i)}
            />
          ))}
          <div
            hidden={!!table}
            className={styles.marginHandle}
            data-testid="ruler-margin-left"
            data-twips={ml}
            title={t('ruler.marginLeft', { value: twLabel(mlLive) })}
            style={{ left: px(mlLive) - 3 }}
            onPointerDown={(e) => start(e, 'marginLeft')}
          />
          <div
            hidden={!!table}
            className={styles.marginHandle}
            data-testid="ruler-margin-right"
            data-twips={setup.marginRight}
            title={t('ruler.marginRight', { value: twLabel(setup.width - mrLive) })}
            style={{ left: px(mrLive) - 3 }}
            onPointerDown={(e) => start(e, 'marginRight')}
          />
          <div
            className={`${styles.marker} ${styles.first}`}
            data-testid="ruler-first-line"
            data-twips={first}
            title={t('ruler.firstLine')}
            style={{ left: px(firstPos) - 5 }}
            onPointerDown={(e) => start(e, 'first')}
          >
            <Marker shape="down" />
          </div>
          <div
            className={`${styles.marker} ${styles.hanging}`}
            data-testid="ruler-hanging"
            title={t('ruler.hanging')}
            style={{ left: px(drag?.kind === 'left' ? drag.pos : leftPos) - 5 }}
            onPointerDown={(e) => start(e, 'hanging')}
          >
            <Marker shape="up" />
          </div>
          <div
            className={`${styles.marker} ${styles.leftBox}`}
            data-testid="ruler-left-indent"
            data-twips={left}
            title={t('ruler.leftIndent')}
            style={{ left: px(drag?.kind === 'hanging' ? drag.pos : leftPos) - 5 }}
            onPointerDown={(e) => start(e, 'left')}
          >
            <Marker shape="box" />
          </div>
          <div
            className={`${styles.marker} ${styles.hanging}`}
            data-testid="ruler-right-indent"
            data-twips={right}
            title={t('ruler.rightIndent')}
            style={{ left: px(rightPos) - 5 }}
            onPointerDown={(e) => start(e, 'right')}
          >
            <Marker shape="up" />
          </div>
          {tabs.map((tab, i) => {
            const at = drag?.kind === 'tab' && drag.tab === i ? drag.pos : from + tab.pos;
            const gone = drag?.kind === 'tab' && drag.tab === i && drag.away;
            return (
              <div
                key={`${tab.pos}-${i}`}
                className={styles.tabStop}
                data-testid="ruler-tab"
                data-twips={tab.pos}
                data-kind={tab.align ?? 'left'}
                title={t(`ruler.tab.${tab.align ?? 'left'}`)}
                style={{ left: px(at) - 4, opacity: gone ? 0.3 : 1 }}
                onPointerDown={(e) => start(e, 'tab', i)}
              >
                {TAB_GLYPH[tab.align ?? 'left']}
              </div>
            );
          })}
          {drag && !['marginTop', 'marginBottom', 'row'].includes(drag.kind) && (
            <div className={styles.guide} style={{ left: px(drag.pos) }} />
          )}
        </div>
      </div>
      <div className={styles.vruler} data-testid="vruler" aria-label={t('ruler.vertical')}>
        <div
          ref={vtrack}
          className={styles.vtrack}
          style={{ top: box.y - RULER_SIZE, height: box.h }}
        >
          <div className={styles.vmargin} style={{ top: 0, height: mt * kv }} />
          <div
            className={styles.vmargin}
            style={{ top: mb * kv, height: Math.max(0, box.h - mb * kv) }}
          />
          {vTicks.map((tk) => (
            <span
              key={tk.at}
              className={tk.major ? styles.vmajor : tk.half ? styles.vhalf : styles.vminor}
              style={{ top: tk.at * kv }}
            >
              {tk.label !== undefined && <span className={styles.vnum}>{tk.label}</span>}
            </span>
          ))}
          {rows.map((r, i) => (
            <div
              key={r.row}
              className={styles.rowMark}
              data-testid="ruler-row"
              data-row={r.row}
              title={t('tableFrame.row')}
              style={{
                top: (drag?.kind === 'row' && drag.tab === i ? drag.pos : r.bottom * 20) * kv - 4,
              }}
              onPointerDown={(e) => start(e, 'row', i)}
            />
          ))}
          <div
            className={styles.vmarginHandle}
            data-testid="ruler-margin-top"
            data-twips={setup.marginTop}
            title={t('ruler.marginTop', { value: twLabel(mt) })}
            style={{ top: mt * kv - 3 }}
            onPointerDown={(e) => start(e, 'marginTop')}
          />
          <div
            className={styles.vmarginHandle}
            data-testid="ruler-margin-bottom"
            data-twips={setup.marginBottom}
            title={t('ruler.marginBottom', { value: twLabel(setup.height - mb) })}
            style={{ top: mb * kv - 3 }}
            onPointerDown={(e) => start(e, 'marginBottom')}
          />
        </div>
      </div>
    </>
  );
}
