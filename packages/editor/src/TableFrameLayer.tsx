import type { EditCommand, EditResult, TableFrame } from '@blueoffice/platform';
import {
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from 'react';
import { useTranslation } from '@blueoffice/i18n';
import { frameBox, gripAt, type Grip } from './tableFrame';
import { pageBoxIn, type PageBox } from './Ruler';
import styles from './TableFrameLayer.module.css';

/** Points from a line at which the pointer takes it. */
const GRIP = 2.5;
/** Screen pixels the pointer moves before a press is a drag. */
const SLOP = 3;
const twips = (pt: number) => Math.round(pt * 20);

type Drag = { kind: Grip['kind'] | 'move' | 'size'; dx: number; dy: number };

/**
 * What the desktop draws around a table in Print Layout: the move handle at its top left (a
 * click selects the table, dragging moves it), the size handle at its bottom right, and the
 * lines between columns and rows, which are dragged. The Table Layout tab has the same
 * commands for the keyboard.
 */
export function TableFrameLayer({
  box,
  frame,
  hover,
  onPage = true,
  run,
}: {
  /** The page on screen. */
  box: PageBox;
  /** The table under the pointer, or else the caret's. */
  frame: TableFrame;
  /** Pointer on the page in points. */
  hover: { x: number; y: number } | null;
  /** It is put on the page; in Web Layout, which has no pages, beside its paragraph. */
  onPage?: boolean;
  /** Runs the commands as one step, the caret in the table first. */
  run: (frame: TableFrame, commands: EditCommand[]) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [drag, setDrag] = useState<Drag | null>(null);
  const [held, setHeld] = useState<Grip | null>(null);
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  const b = frameBox(frame);
  const scale = box.k;
  const left = (pt: number) => box.x + pt * scale;
  const top = (pt: number) => box.y + pt * scale;
  // A right-to-left table starts at its right edge: the handles change sides.
  const side = frame.rtl ? -1 : 1;
  const grip = held ?? (hover && !drag ? gripAt(frame, hover.x, hover.y, GRIP) : null);

  const edit = (d: Drag, g: Grip | null): EditCommand[] => {
    const dx = d.dx / scale;
    const dy = d.dy / scale;
    if (g?.kind === 'column')
      return [{ cmd: 'tableEdit', edit: { kind: 'columnLine', line: g.line, delta: twips(dx) } }];
    if (g?.kind === 'row')
      return [
        {
          cmd: 'tableEdit',
          edit: { kind: 'rowLine', row: g.row, height: Math.max(1, twips(g.at - g.top + dy)) },
        },
      ];
    if (d.kind === 'size')
      return [
        {
          cmd: 'tableEdit',
          edit: {
            kind: 'resize',
            width: Math.abs(d.dx) > SLOP ? Math.max(1, twips(b.w + side * dx)) : null,
            // Only a table that is whole on the page has a height to scale.
            height: frame.starts && Math.abs(d.dy) > SLOP ? Math.max(1, twips(b.h + dy)) : null,
          },
        },
      ];
    return [
      {
        cmd: 'tableEdit',
        edit: {
          kind: 'position',
          float: {
            left_from_text: 180,
            right_from_text: 180,
            top_from_text: 0,
            bottom_from_text: 0,
            horz_anchor: onPage ? 'page' : 'text',
            vert_anchor: onPage ? 'page' : 'text',
            x: twips(onPage ? Math.max(0, b.x + dx) : (frame.place?.[0] ?? 0) + dx),
            x_align: null,
            y: twips(onPage ? Math.max(0, b.y + dy) : (frame.place?.[1] ?? 0) + dy),
            y_align: null,
          },
        },
      },
    ];
  };

  const start = (e: ReactPointerEvent, kind: Drag['kind'], g: Grip | null) => {
    if (e.button !== 0) return;
    // The keyboard stays in the document.
    e.preventDefault();
    e.stopPropagation();
    const from = { x: e.clientX, y: e.clientY };
    let now: Drag | null = null;
    setHeld(g);
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - from.x;
      const dy = ev.clientY - from.y;
      if (!now && Math.hypot(dx, dy) < SLOP) return;
      now = { kind, dx: kind === 'row' ? 0 : dx, dy: kind === 'column' ? 0 : dy };
      setDrag(now);
    };
    const end = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', end);
      window.removeEventListener('keydown', key, true);
      stop.current = null;
      setDrag(null);
      setHeld(null);
    };
    const up = () => {
      const d = now;
      end();
      if (d) void run(frame, edit(d, g));
      else if (kind === 'move')
        void run(frame, [{ cmd: 'tableEdit', edit: { kind: 'select', part: 'table' } }]);
    };
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return;
      ev.preventDefault();
      ev.stopPropagation();
      end();
    };
    stop.current = end;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', end);
    window.addEventListener('keydown', key, true);
  };

  const ghost =
    drag?.kind === 'move'
      ? {
          left: left(b.x) + drag.dx,
          top: top(b.y) + drag.dy,
          width: b.w * scale,
          height: b.h * scale,
        }
      : drag?.kind === 'size'
        ? {
            left: left(b.x) + (frame.rtl ? Math.min(drag.dx, b.w * scale - 8) : 0),
            top: top(b.y),
            width: Math.max(8, b.w * scale + side * drag.dx),
            height: Math.max(8, b.h * scale + drag.dy),
          }
        : null;
  return (
    <div
      className={styles.layer}
      data-testid="table-frame"
      data-dragging={drag?.kind}
      style={{ clipPath: box.clip }}
    >
      {grip?.kind === 'column' && (
        <div
          className={styles.column}
          data-testid="table-column-line"
          data-line={grip.line}
          style={{
            left: left(grip.at) - 3 + (drag?.dx ?? 0),
            top: top(grip.from),
            height: grip.length * scale,
          }}
          onPointerDown={(e) => start(e, 'column', grip)}
        />
      )}
      {grip?.kind === 'row' && (
        <div
          className={styles.row}
          data-testid="table-row-line"
          data-row={grip.row}
          style={{
            left: left(grip.from),
            top: top(grip.at) - 3 + (drag?.dy ?? 0),
            width: grip.length * scale,
          }}
          onPointerDown={(e) => start(e, 'row', grip)}
        />
      )}
      {drag?.kind === 'column' && grip && (
        <div className={styles.guideX} style={{ left: left(grip.at) + drag.dx }} />
      )}
      {drag?.kind === 'row' && grip && (
        <div className={styles.guideY} style={{ top: top(grip.at) + drag.dy }} />
      )}
      {ghost && <div className={styles.ghost} style={ghost} />}
      {frame.starts && (
        <div
          className={`${styles.handle} ${styles.move}`}
          data-testid="table-move-handle"
          title={t('tableFrame.move')}
          style={{ left: frame.rtl ? left(b.x + b.w) + 1 : left(b.x) - 19, top: top(b.y) - 19 }}
          onPointerDown={(e) => start(e, 'move', null)}
        >
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
            <path
              d="M7 1v12M1 7h12M5 3l2-2 2 2M5 11l2 2 2-2M3 5L1 7l2 2M11 5l2 2-2 2"
              fill="none"
              stroke="#444"
              strokeWidth="1.2"
            />
          </svg>
        </div>
      )}
      {frame.ends && (
        <div
          className={`${styles.handle} ${styles.size}`}
          data-testid="table-size-handle"
          title={t('tableFrame.size')}
          style={{
            left: frame.rtl ? left(b.x) - 19 : left(b.x + b.w) + 1,
            top: top(b.y + b.h) + 1,
            cursor: frame.rtl ? 'nesw-resize' : undefined,
          }}
          onPointerDown={(e) => start(e, 'size', null)}
        />
      )}
    </div>
  );
}

interface View {
  pageRect(page: number): DOMRect | null;
  pointAt(e: { clientX: number; clientY: number }): { page: number; x: number; y: number } | null;
  readonly pxPerPoint: number;
  readonly scroller: HTMLElement;
}

interface Hover {
  frame: TableFrame | null;
  /** The caret's table then: with another one the document has changed. */
  of: TableFrame | null;
  /** The document it was found in. */
  revision: number;
  page: number;
  x: number;
  y: number;
  box: PageBox;
}

/** Points around a table in which its handles stay. */
const AROUND = 15;

const near = (f: TableFrame, p: { page: number; x: number; y: number }) => {
  const b = frameBox(f);
  return (
    f.page === p.page &&
    p.x >= b.x - AROUND &&
    p.x <= b.x + b.w + AROUND &&
    p.y >= b.y - AROUND &&
    p.y <= b.y + b.h + AROUND
  );
};

/** The table under the pointer, else the one holding the caret, with its handles. */
export function TableFrames({
  workspace,
  views,
  pageBox,
  caret,
  revision,
  onPage,
  query,
  run,
}: {
  workspace: RefObject<HTMLElement | null>;
  /** The panes that show the document. */
  views: () => View[];
  /** The caret's page on screen. */
  pageBox: PageBox | null;
  /** The caret's table. */
  caret: TableFrame | null;
  /** Changes with the document: a table found before may lie elsewhere then. */
  revision: number;
  /** As in {@link TableFrameLayer}. */
  onPage: boolean;
  query: (c: EditCommand) => Promise<EditResult | null | undefined>;
  run: (frame: TableFrame, commands: EditCommand[]) => Promise<unknown>;
}) {
  const [hover, setHover] = useState<Hover | null>(null);
  const known = useRef<{ caret: TableFrame | null; hover: TableFrame | null; revision: number }>({
    caret,
    hover: null,
    revision,
  });
  useEffect(() => {
    // The document changed: a table found before may have moved.
    known.current = { caret, hover: null, revision };
  }, [caret, revision]);
  useEffect(() => {
    const host = workspace.current;
    if (!host) return undefined;
    let frame = 0;
    let turn = 0;
    const at = (e: PointerEvent) => {
      const v = views().find((pane) => {
        const s = pane.scroller.getBoundingClientRect();
        return e.clientY >= s.top && e.clientY < s.bottom;
      });
      const p = e.buttons === 0 && v ? v.pointAt(e) : null;
      const r = p && v?.pageRect(p.page);
      if (!p || !r || p.x < 0 || p.y < 0 || p.y * v!.pxPerPoint > r.height) {
        if (e.buttons === 0) setHover(null);
        return;
      }
      const box = pageBoxIn(host, v!, p.page)!;
      const k = known.current;
      const f = [k.caret, k.hover].find((v2) => v2 && near(v2, p)) ?? null;
      setHover((old) =>
        f || old?.frame ? { ...p, box, frame: f, of: k.caret, revision: k.revision } : null,
      );
      if (f) return;
      const mine = ++turn;
      void query({ cmd: 'tableFrame', page: p.page, x: p.x, y: p.y }).then((res) => {
        // Asked before the document changed: the next move of the pointer asks again.
        if (mine !== turn || known.current !== k) return;
        const found = res?.tableFrame ?? null;
        k.hover = found;
        setHover(found && { ...p, box, frame: found, of: k.caret, revision: k.revision });
      });
    };
    const move = (e: PointerEvent) => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => at(e));
    };
    const leave = () => {
      cancelAnimationFrame(frame);
      turn++;
      setHover(null);
    };
    host.addEventListener('pointermove', move);
    host.addEventListener('pointerleave', leave);
    // Pages move under a resting pointer.
    host.addEventListener('scroll', leave, true);
    return () => {
      leave();
      host.removeEventListener('pointermove', move);
      host.removeEventListener('pointerleave', leave);
      host.removeEventListener('scroll', leave, true);
    };
  }, [workspace, views, query]);

  const over = hover?.of === caret && hover.revision === revision ? hover : null;
  const f = over?.frame ?? caret;
  const box = over?.frame ? over.box : pageBox;
  if (!f || !box) return null;
  return <TableFrameLayer box={box} frame={f} hover={over} onPage={onPage} run={run} />;
}
