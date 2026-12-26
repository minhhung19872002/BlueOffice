/**
 * Notes of cells over the grid (`notes` of the engine): the red corner of a cell with a note,
 * its box under the pointer or always, and writing in it where it is. A thread has a corner of
 * another colour; its text is in the comments pane.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, SheetNote, SheetView } from '@blueoffice/platform';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import type { CSSProperties, MouseEvent as ReactMouseEvent } from 'react';
import css from './notes.module.css';
import { along } from './rtl';

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
interface Cell {
  row: number;
  col: number;
}
/** What the commands know of a note. */
export type NoteState = Pick<SheetNote, 'row' | 'col' | 'visible'>;
type Shown = SheetNote & { box: Box; cellBox: Box };

/** Milliseconds the pointer rests on a cell before its note comes. */
const REST = 250;
/** Points a key moves or sizes the box by. */
const STEP = 6;
/** Size of a new box (points), as the engine makes it. */
const NEW_BOX = { w: 114, h: 70 };

/**
 * Size of note text in CSS pixels: a whole number of pixels of the screen. Measured at 125 %: a
 * note that fits its text is as wide in the reference as text of 17 pixels, not of 16.67, and
 * lines break accordingly.
 */
export function noteFontPx(points: number, scale: number, dpr: number): number {
  return Math.max(1, Math.round(points * scale * dpr)) / dpr;
}

/** Where a box comes beside the cell `at` of row `row` (measured in the desktop spreadsheet: under
 * the pointer it comes there, wherever it is when it always shows); inside `width` pixels. */
export function besideCell(
  at: Box,
  row: number,
  size: { w: number; h: number },
  scale: number,
  width: number,
  rtl?: boolean,
): Box {
  if (rtl) return along(besideCell(along(at, width, rtl), row, size, scale, width), width, rtl);
  const x = at.x + at.w + 9 * scale;
  const y = at.y + (row ? -6.75 : 0.75) * scale;
  return {
    x: x + size.w > width ? Math.max(0, Math.min(x, at.x - 9 * scale - size.w)) : x,
    y,
    ...size,
  };
}

/** Lets the commands of the editor open the box of a cell for writing. */
export class NotesLink {
  private open: ((cell: Cell) => void) | null = null;
  attach(open: ((cell: Cell) => void) | null) {
    this.open = open;
  }
  edit(cell: Cell) {
    this.open?.(cell);
  }
}

const isAt = (a: Cell | null, b: Cell) => !!a && a.row === b.row && a.col === b.col;

/** Change of place and size (points) when `edge` (-1, 0, 1 each way; none: all of it) goes
 * by `dx`, `dy`. */
export function boxChange(edge: [number, number] | null, dx: number, dy: number) {
  if (!edge) return { by: [dx, dy] as [number, number], size: [0, 0] as [number, number] };
  const [ex, ey] = edge;
  return {
    by: [ex < 0 ? dx : 0, ey < 0 ? dy : 0] as [number, number],
    size: [ex * dx, ey * dy] as [number, number],
  };
}

/** The next cell with a note after (or before) `at`, over the sheets and round again. */
export async function findNote(
  host: SheetHost,
  sheets: number,
  at: Cell & { sheet: number },
  forward: boolean,
): Promise<(Cell & { sheet: number }) | null> {
  const step = forward ? 1 : -1;
  for (let n = 0; n <= sheets; n++) {
    const sheet = (at.sheet + step * n + sheets * 2) % sheets;
    const all = await host.exec<SheetNote[]>({ cmd: 'notes', sheet });
    const list = forward ? all : [...all].reverse();
    const after = (c: Cell) => ((c.row - at.row || c.col - at.col) as number) * step > 0;
    const hit = n === 0 ? list.find(after) : list[0];
    if (hit) return { sheet, row: hit.row, col: hit.col };
  }
  return null;
}

const HANDLES = [-1, 0, 1].flatMap((y) =>
  [-1, 0, 1].flatMap((x) => (x || y ? [[x, y] as [number, number]] : [])),
);

export function NotesLayer({
  host,
  view,
  revision,
  scale,
  headers,
  toScreen,
  threads,
  author,
  link,
  exec,
  onDone,
}: {
  host: SheetHost;
  view: SheetView;
  revision: number;
  /** Pixels of a point. */
  scale: number;
  /** Size of the row and column headers in pixels: notes go under them. */
  headers: { w: number; h: number } | null;
  toScreen: (r: Box | null) => Box | null;
  /** Cells with a thread of comments. */
  threads: readonly Cell[];
  /** Begins a new note. */
  author: string;
  link: NotesLink;
  exec: <R>(cmd: SheetCommand) => Promise<R | null>;
  /** Writing has ended. */
  onDone: () => void;
}) {
  const { t } = useTranslation();
  const root = useRef<HTMLDivElement>(null);
  const [notes, setNotes] = useState<{ sheet: number; list: Shown[] }>({ sheet: -1, list: [] });
  const [marks, setMarks] = useState<{ cell: Cell; box: Box }[]>([]);
  const [over, setOver] = useState<Cell | null>(null);
  const [edit, setEdit] = useState<{ sheet: number; cell: Cell; text: string } | null>(null);
  const [draft, setDraft] = useState<Box | null>(null);
  /** The box while it is dragged. */
  const [pulled, setPulled] = useState<Box | null>(null);
  const sheet = view.sheet;

  useEffect(() => {
    let live = true;
    void host
      .exec<SheetNote[]>({ cmd: 'notes', sheet, view })
      .then((all) => {
        const list = all.flatMap((n) => {
          const [box, cellBox] = [toScreen(n.rect ?? null), toScreen(n.at ?? null)];
          return box && cellBox ? [{ ...n, box, cellBox }] : [];
        });
        if (live) {
          setNotes({ sheet, list });
          setPulled(null);
        }
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, sheet, view, revision, toScreen]);
  useEffect(() => {
    let live = true;
    void Promise.all(
      threads.map(async (cell) => {
        const { row, col } = cell;
        return { cell, box: toScreen(await host.rangeRect(view, row, col, row, col)) };
      }),
    )
      .then((all) => {
        if (live) setMarks(all.flatMap(({ cell, box }) => (box ? [{ cell, box }] : [])));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, view, threads, toScreen]);

  const list = useMemo(() => (notes.sheet === sheet ? notes.list : []), [notes, sheet]);
  const latest = useRef(list);
  useEffect(() => {
    latest.current = list;
  });
  // The pointer over the grid: listened to here, so that the editor does not render for it.
  useEffect(() => {
    const area = root.current?.parentElement;
    if (!area) return;
    let timer = 0;
    let last: Cell | null = null;
    const to = (cell: Cell | null) => {
      if (cell ? isAt(last, cell) : !last) return;
      last = cell;
      window.clearTimeout(timer);
      if (cell) timer = window.setTimeout(() => setOver(cell), REST);
      else setOver(null);
    };
    const move = (e: MouseEvent) => {
      const o = area.getBoundingClientRect();
      const [x, y] = [e.clientX - o.left, e.clientY - o.top];
      const inside = ({ cellBox: b }: Shown) =>
        x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
      const hit = e.buttons === 0 ? latest.current.find(inside) : undefined;
      to(hit ? { row: hit.row, col: hit.col } : null);
    };
    const leave = () => to(null);
    area.addEventListener('mousemove', move);
    area.addEventListener('mouseleave', leave);
    return () => {
      window.clearTimeout(timer);
      area.removeEventListener('mousemove', move);
      area.removeEventListener('mouseleave', leave);
    };
  }, []);

  const start = useCallback(
    async (cell: Cell) => {
      const is = latest.current.find((n) => isAt(cell, n));
      // Drawn before the next key comes: what is typed right after Shift+F2 belongs to the
      // note, not to the cell. The box has no place until the engine says where the cell is.
      const text = is?.text ?? (author ? `${author}:\n` : '');
      flushSync(() => {
        setDraft(null);
        setEdit({ sheet, cell, text });
      });
      if (is) return;
      const at = toScreen(await host.rangeRect(view, cell.row, cell.col, cell.row, cell.col));
      if (!at) {
        setEdit((now) => (now?.sheet === sheet && isAt(cell, now.cell) ? null : now));
        onDone();
        return;
      }
      const box = { w: NEW_BOX.w * scale, h: NEW_BOX.h * scale };
      setDraft(besideCell(at, cell.row, box, scale, view.width * scale, view.rtl));
    },
    [author, host, onDone, scale, sheet, toScreen, view],
  );
  useEffect(() => {
    link.attach((cell) => void start(cell));
    return () => link.attach(null);
  }, [link, start]);

  const finish = (refocus: boolean) => {
    if (!edit) return;
    const { cell, text } = edit;
    setEdit(null);
    void exec({ cmd: 'setNote', sheet: edit.sheet, ...cell, text, author });
    if (refocus) onDone();
  };
  const move = (change: ReturnType<typeof boxChange>) => {
    if (edit) void exec({ cmd: 'moveNote', sheet: edit.sheet, ...edit.cell, ...change });
  };
  const drag = (e: ReactMouseEvent, box: Box, edge: [number, number] | null) => {
    e.preventDefault();
    e.stopPropagation();
    const [x0, y0] = [e.clientX, e.clientY];
    const at = (m: MouseEvent) => boxChange(edge, m.clientX - x0, m.clientY - y0);
    const moved = (m: MouseEvent) => {
      const { by, size } = at(m);
      setPulled({
        x: box.x + by[0],
        y: box.y + by[1],
        w: Math.max(8, box.w + size[0]),
        h: Math.max(8, box.h + size[1]),
      });
    };
    const up = (m: MouseEvent) => {
      window.removeEventListener('mousemove', moved);
      window.removeEventListener('mouseup', up);
      const { by, size } = at(m);
      if (![...by, ...size].some((v) => v)) return;
      const pt = (v: [number, number]): [number, number] => [v[0] / scale, v[1] / scale];
      move({ by: pt(by), size: pt(size) });
    };
    window.addEventListener('mousemove', moved);
    window.addEventListener('mouseup', up);
  };

  const editing = edit?.sheet === sheet ? edit : null;
  const known = editing && list.find((n) => isAt(editing.cell, n));
  const shown = list
    .filter((n) => (n.visible || isAt(over, n)) && !isAt(editing?.cell ?? null, n))
    .map((n) =>
      n.visible
        ? n
        : {
            ...n,
            box: besideCell(
              n.cellBox,
              n.row,
              { w: n.box.w, h: n.box.h },
              scale,
              view.width * scale,
              view.rtl,
            ),
          },
    );
  const dpr = window.devicePixelRatio || 1;
  const style = (b: Box, fill?: string | null): CSSProperties => ({
    left: b.x,
    top: b.y,
    width: b.w,
    height: b.h,
    fontSize: noteFontPx(9, scale, dpr),
    ...(fill ? { background: fill } : {}),
  });
  const frame = known ? (pulled ?? known.box) : draft;
  const place: CSSProperties = frame ? style(frame, known?.fill) : { opacity: 0 };
  return (
    <div
      ref={root}
      className={css.layer}
      style={{
        width: view.width * scale,
        height: view.height * scale,
        clipPath: view.rtl
          ? `inset(${headers?.h ?? 0}px ${headers?.w ?? 0}px 0 0)`
          : `inset(${headers?.h ?? 0}px 0 0 ${headers?.w ?? 0}px)`,
      }}
    >
      {list.map((n) => (
        <div
          key={n.cell}
          className={css.mark}
          data-testid="note-mark"
          data-cell={n.cell}
          data-rtl={view.rtl}
          style={{
            left: view.rtl ? n.cellBox.x + 1 : n.cellBox.x + n.cellBox.w - 7,
            top: n.cellBox.y + 1,
          }}
        />
      ))}
      {marks.map(({ cell, box }) => (
        <div
          key={`${cell.row}:${cell.col}`}
          className={css.threadMark}
          data-testid="thread-mark"
          data-rtl={view.rtl}
          style={{ left: view.rtl ? box.x + 1 : box.x + box.w - 9, top: box.y + 1 }}
        />
      ))}
      <svg className={css.lines} aria-hidden="true">
        {[...shown.map((n) => ({ key: n.cell, at: n.cellBox, box: n.box }))].map((l) => {
          const [x, y] = [view.rtl ? l.at.x : l.at.x + l.at.w, l.at.y];
          const left = Math.abs(l.box.x - x) <= Math.abs(l.box.x + l.box.w - x);
          const to = [left ? l.box.x : l.box.x + l.box.w, l.box.y] as const;
          const turn = (Math.atan2(to[1] - y, to[0] - x) * 180) / Math.PI;
          return (
            <g key={l.key}>
              <line x1={x} y1={y} x2={to[0]} y2={to[1]} />
              <path d="M0 0L7 -3L7 3Z" transform={`translate(${x} ${y}) rotate(${turn})`} />
            </g>
          );
        })}
      </svg>
      {shown.map((n) => {
        const fixed = n.visible;
        return (
          <div
            key={n.cell}
            className={css.box}
            role="note"
            aria-label={t('sheetNotes.of', { cell: n.cell })}
            data-testid="note-box"
            data-cell={n.cell}
            data-fixed={fixed || undefined}
            style={style(n.box, n.fill)}
            onMouseDown={(e) => {
              if (!fixed) return;
              e.preventDefault();
              e.stopPropagation();
              setEdit({ sheet, cell: { row: n.row, col: n.col }, text: n.text });
            }}
          >
            {n.runs.map((r, i) => (
              <span
                key={i}
                style={{
                  fontFamily: r.font ? `"${r.font}", sans-serif` : undefined,
                  fontSize: r.size ? noteFontPx(r.size, scale, dpr) : undefined,
                  fontWeight: r.bold ? 700 : undefined,
                  fontStyle: r.italic ? 'italic' : undefined,
                  color: r.color ?? undefined,
                  textDecoration:
                    [r.underline && 'underline', r.strike && 'line-through']
                      .filter(Boolean)
                      .join(' ') || undefined,
                }}
              >
                {r.text}
              </span>
            ))}
          </div>
        );
      })}
      {editing && (
        <div className={css.editor} data-testid="note-editor" style={place}>
          {known && (
            <div
              className={css.edge}
              data-testid="note-edge"
              onMouseDown={(e) => drag(e, known.box, null)}
            />
          )}
          <textarea
            autoFocus
            aria-label={t('sheetNotes.of', { cell: known?.cell ?? '' }).trim()}
            title={t('sheetNotes.keys')}
            value={editing.text}
            onFocus={(e) =>
              e.target.setSelectionRange(e.target.value.length, e.target.value.length)
            }
            onChange={(e) => setEdit({ ...editing, text: e.target.value })}
            onBlur={() => finish(false)}
            onMouseDown={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === 'Escape') {
                e.preventDefault();
                finish(true);
                return;
              }
              // The keys that do what dragging does (WCAG 2.5.7).
              const by = {
                ArrowLeft: [-1, 0],
                ArrowRight: [1, 0],
                ArrowUp: [0, -1],
                ArrowDown: [0, 1],
              };
              const d = by[e.key as keyof typeof by];
              if (!e.altKey || !d || !known) return;
              e.preventDefault();
              move(boxChange(e.shiftKey ? [1, 1] : null, d[0]! * STEP, d[1]! * STEP));
            }}
          />
          {known &&
            HANDLES.map(([x, y]) => (
              <div
                key={`${x}:${y}`}
                className={css.handle}
                data-handle={`${x}:${y}`}
                style={{
                  left: `${(x + 1) * 50}%`,
                  top: `${(y + 1) * 50}%`,
                  cursor: !x
                    ? 'ns-resize'
                    : !y
                      ? 'ew-resize'
                      : x === y
                        ? 'nwse-resize'
                        : 'nesw-resize',
                }}
                onMouseDown={(e) => drag(e, known.box, [x, y])}
              />
            ))}
        </div>
      )}
    </div>
  );
}
