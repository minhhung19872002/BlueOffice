/**
 * The selected pictures, shapes, groups and charts over the cells:
 * their frames with eight handles, moving (Ctrl: copying) and sizing by the mouse to the point,
 * and by the arrow keys (Shift: size). The objects themselves are drawn on the grid's canvas.
 */
import type {
  SheetCommand,
  SheetDrawing,
  SheetHost,
  SheetObjects,
  SheetView,
} from '@blueoffice/platform';
import { RotateCw } from 'lucide-react';
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from 'react';
import { snapDrag, type Snap, type SnapLines } from './snap';
import styles from './SheetEditor.module.css';

/**
 * A selected object: the place of a picture, shape or group in the sheet's list of shapes, or
 * `~index` (negative) of a chart in its list.
 */
export type ObjectId = number;

export const idOf = (d: Pick<SheetDrawing, 'kind' | 'index'>): ObjectId =>
  d.kind === 'chart' ? ~d.index : d.index;

/** Objects in the form the engine's commands take. */
export function objectsOf(ids: readonly ObjectId[]): {
  indexes: number[];
  charts: number[];
} {
  return { indexes: ids.filter((i) => i >= 0), charts: ids.filter((i) => i < 0).map((i) => ~i) };
}

/** The list and the place there of an object. */
export const drawingOf = (id: ObjectId | null) =>
  id === null
    ? null
    : id < 0
      ? { kind: 'chart' as const, index: ~id }
      : { kind: 'shapeGroup' as const, index: id };

/** The objects of an answer of the engine, to be selected. */
export const idsOf = (o: SheetObjects): ObjectId[] => [
  ...o.indexes,
  ...(o.charts ?? []).map((i) => ~i),
];

/** Which edges a handle drags: -1 left / top, 1 right / bottom, 0 none. */
export type Handle = readonly [-1 | 0 | 1, -1 | 0 | 1];

const HANDLES: readonly Handle[] = [
  [-1, -1],
  [0, -1],
  [1, -1],
  [-1, 0],
  [1, 0],
  [-1, 1],
  [0, 1],
  [1, 1],
];

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A change of a box: `by` moves its corner, `size` grows it (points). */
export interface ShapeChange {
  by: [number, number];
  size: [number, number];
}

/**
 * The change of box `b` when `handle` (`null`: the whole object) is dragged by (`dx`, `dy`).
 * With `ratio` a corner keeps the proportions and a move its direction; no edge passes the
 * opposite one.
 */
export function dragChange(
  b: Box,
  handle: Handle | null,
  dx: number,
  dy: number,
  ratio: boolean,
): ShapeChange {
  if (!handle) {
    // Shift keeps to the row or the column, whichever is nearer.
    if (ratio) return { by: Math.abs(dx) > Math.abs(dy) ? [dx, 0] : [0, dy], size: [0, 0] };
    return { by: [dx, dy], size: [0, 0] };
  }
  const [hx, hy] = handle;
  // A flat line stays flat; anything else keeps a point of size.
  let dw = Math.max(hx * dx, Math.min(1 - b.w, 0));
  let dh = Math.max(hy * dy, Math.min(1 - b.h, 0));
  if (ratio && hx && hy && b.w > 0 && b.h > 0) {
    // The edge that moved more, for its length, leads.
    const k = Math.abs(dw / b.w) > Math.abs(dh / b.h) ? dw / b.w : dh / b.h;
    dw = b.w * k;
    dh = b.h * k;
  }
  return {
    by: [hx < 0 ? -dw || 0 : 0, hy < 0 ? -dh || 0 : 0],
    size: [dw || 0, dh || 0],
  };
}

const NUDGE: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/**
 * The change an arrow key makes: a pixel of `px` points; with Shift a tenth of the size about
 * the centre, where the smaller step undoes the larger one (measured in the reference).
 */
export function keyChange(key: string, shift: boolean, b: Box, px: number): ShapeChange | null {
  const d = NUDGE[key];
  if (!d) return null;
  if (!shift) return { by: [d[0] * px, d[1] * px], size: [0, 0] };
  // Up makes it taller, down shorter.
  const grown = (dir: number, v: number) => (dir > 0 ? v * 0.1 : dir < 0 ? v / 1.1 - v : 0);
  const [w, h] = [grown(d[0], b.w), grown(-d[1], b.h)];
  return { by: [-w / 2 || 0, -h / 2 || 0], size: [w, h] };
}

/** The resize arrow nearest to the way a handle of an object turned by `deg` pulls. */
export function cursorOf([x, y]: Handle, deg = 0): string {
  const way = (Math.atan2(y, x) * 180) / Math.PI + deg;
  const eighth = ((Math.round(way / 45) % 4) + 4) % 4;
  return ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][eighth]!;
}

export interface ShapeSelectionOptions {
  host: SheetHost | null;
  sheet: number;
  view: SheetView;
  /** CSS px per point. */
  scale: number;
  revision: number;
  /** The selected objects, the last clicked one last. */
  selected: readonly ObjectId[];
  onSelect: (ids: ObjectId[]) => void;
  exec: <T>(cmd: SheetCommand) => Promise<T | null>;
  /** Accessible name of an object without a name. */
  label: string;
  /** Name of a chart by its place in the list. */
  chartLabel: (index: number) => string;
  /** Edges go to cell borders and other objects while dragging. */
  snap?: Snap;
  /** The cell borders on screen. */
  lines?: () => SnapLines | null;
}

export interface ShapeSelection {
  /**
   * Mouse down on object `id`: drags the selection until the button is up; `click` runs when
   * the mouse did not move.
   */
  grab: (e: ReactMouseEvent, id: ObjectId, click?: () => void) => void;
  /** An arrow key while objects are selected; `false` when it is another key. */
  key: (key: string, shift: boolean) => boolean;
  /** Name of the only selected object. */
  name: string | null;
  /** Every object that is shown, back to front. */
  all: readonly ObjectId[];
  /** A group is selected. */
  group: boolean;
  /** It takes text. */
  takesText: boolean;
  /** Its box in CSS px, also while it is dragged. */
  box: Box | null;
  frame: ReactNode;
  /** The selected objects as last listed. */
  objects: readonly SheetDrawing[];
}

/** Distance of the handle that turns above the box (CSS px; measured). */
const TURN_HANDLE = 34;

const radians = (deg: number) => (deg * Math.PI) / 180;

/**
 * Change `c` of an object turned by `deg`, made along its own edges: the frame before turning
 * that keeps the edge or corner opposite the handle where it is.
 */
export function turnedChange(c: ShapeChange, deg: number): ShapeChange {
  if (!deg) return c;
  const [sin, cos] = [Math.sin(radians(deg)), Math.cos(radians(deg))];
  // How far the middle goes, along its edges and then on the sheet.
  const mx = c.by[0] + c.size[0] / 2;
  const my = c.by[1] + c.size[1] / 2;
  return {
    by: [mx * cos - my * sin - c.size[0] / 2, mx * sin + my * cos - c.size[1] / 2],
    size: c.size,
  };
}

/** Degrees (0–359) of a turn that ends with the mouse at (`dx`, `dy`) from the middle. */
export function turnAt(dx: number, dy: number, snap: boolean): number {
  const step = snap ? 15 : 1;
  const deg = (Math.atan2(dx, -dy) * 180) / Math.PI;
  return (((Math.round(deg / step) * step) % 360) + 360) % 360;
}

/** The drag of the mouse in points. */
interface Drag {
  /** The object whose handle is held. */
  id: ObjectId;
  handle: Handle | null;
  dx: number;
  dy: number;
  shift: boolean;
}

/** A chart does not turn, nor does a group with one (measured). */
const canTurn = (o: SheetDrawing) => o.kind !== 'chart' && o.turns !== false;

/** Objects being turned: by how much more than they are. */
type Turning = { by: number };

type Shown = SheetDrawing & { id: ObjectId; rect: Box };

const placed = (b: Box, c: ShapeChange, k: 1 | -1 = 1): Box => ({
  x: b.x + k * c.by[0],
  y: b.y + k * c.by[1],
  w: b.w + k * c.size[0],
  h: b.h + k * c.size[1],
});

/** What drag `d` does to each of `objects`: the others size by as much of their own size. */
export function dragChanges(
  objects: readonly Pick<Shown, 'id' | 'rect' | 'lockAspect' | 'rotation'>[],
  d: Drag,
): ShapeChange[] {
  const object = objects.find((o) => o.id === d.id);
  const held = object?.rect;
  // A handle pulls along the edges of the object it is on.
  const back = d.handle ? radians(-(object?.rotation ?? 0)) : 0;
  const [sin, cos] = [Math.sin(back), Math.cos(back)];
  const [dx, dy] = [d.dx * cos - d.dy * sin, d.dx * sin + d.dy * cos];
  return objects.map(({ rect: b, lockAspect, rotation }) => {
    // A picture keeps its proportions unless Shift says otherwise.
    const ratio = d.handle ? !!lockAspect !== d.shift : d.shift;
    const k = (own: number, of?: number) => (d.handle && of ? own / of : 1);
    const c = dragChange(b, d.handle, dx * k(b.w, held?.w), dy * k(b.h, held?.h), ratio);
    return d.handle ? turnedChange(c, rotation ?? 0) : c;
  });
}

export function useShapeSelection({
  host,
  sheet,
  view,
  scale,
  revision,
  selected,
  onSelect,
  exec,
  label,
  chartLabel,
  snap,
  lines,
}: ShapeSelectionOptions): ShapeSelection {
  const [at, setAt] = useState<{ sheet: number; list: Shown[] } | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [turning, setTurning] = useState<Turning | null>(null);
  const any = selected.length > 0;
  useEffect(() => {
    if (!host || !any) return;
    let cancelled = false;
    void (async () => {
      const { scrollX, scrollY, width, height } = view;
      const list = await host.exec<SheetDrawing[]>({
        cmd: 'drawings',
        sheet,
        view: { scrollX, scrollY, width, height },
      });
      if (cancelled) return;
      const all = (list ?? [])
        .filter((d) => d.kind === 'shapeGroup' || d.kind === 'chart')
        .map((d) => ({ ...d, id: idOf(d) }));
      setAt({ sheet, list: all.filter((d): d is Shown => !!d.rect) });
      // Gone by an undo, a deletion or another editor: not selected any more.
      const left = selected.filter((i) => all.some((d) => d.id === i && !d.hidden));
      if (left.length < selected.length) onSelect(left);
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, view, revision, any, selected, onSelect]);

  const objects = useMemo(
    () =>
      at?.sheet === sheet
        ? selected.flatMap((i) => at.list.find((d) => d.id === i && !d.hidden) ?? [])
        : [],
    [at, sheet, selected],
  );

  // The mouse listeners of a drag read the latest objects and scale.
  const latest = useRef({ objects, exec, scale, sheet, onSelect, snap, lines, at });
  useEffect(() => {
    latest.current = { objects, exec, scale, sheet, onSelect, snap, lines, at };
  });
  const stop = useRef<(() => void) | null>(null);
  // The engine says what was hit after the mouse went down: a quick click is over by then.
  const pressed = useRef(false);
  useEffect(() => {
    const set = (e: MouseEvent) => {
      if (e.button === 0) pressed.current = e.type === 'mousedown';
    };
    window.addEventListener('mousedown', set, true);
    window.addEventListener('mouseup', set, true);
    return () => {
      window.removeEventListener('mousedown', set, true);
      window.removeEventListener('mouseup', set, true);
    };
  }, []);
  useEffect(() => () => stop.current?.(), []);

  /** Does `changes` to `list` as one undo step, on the frames at once. */
  const apply = useCallback((list: readonly Shown[], changes: ShapeChange[]) => {
    const { exec: run, sheet: on } = latest.current;
    const cmds: SheetCommand[] = list.map((o, i) => ({
      cmd: o.kind === 'chart' ? 'moveChartBy' : 'moveShape',
      sheet: on,
      index: o.index,
      ...changes[i]!,
    }));
    if (!cmds.length) return;
    const shift = (k: 1 | -1) =>
      setAt(
        (a) =>
          a && {
            ...a,
            list: a.list.map((d) => {
              const i = list.findIndex((o) => o.id === d.id);
              return i < 0 ? d : { ...d, rect: placed(d.rect, changes[i]!, k) };
            }),
          },
      );
    shift(1);
    // Back when the engine refuses.
    void run(cmds.length === 1 ? cmds[0]! : { cmd: 'batch', cmds }).then((r) => {
      if (r === null) shift(-1);
    });
  }, []);

  const begin = useCallback(
    (e: ReactMouseEvent, id: ObjectId, handle: Handle | null, click?: () => void) => {
      stop.current?.();
      if (!pressed.current) {
        click?.();
        return;
      }
      const { clientX: x0, clientY: y0 } = e;
      let moved = false;
      const dragAt = (m: MouseEvent): Drag => {
        const { scale: k, objects: list, snap: to, lines: borders, at: shown } = latest.current;
        let by: [number, number] = [(m.clientX - x0) / k, (m.clientY - y0) / k];
        const held = list.find((o) => o.id === id);
        const onGrid = (to?.grid ?? false) !== m.altKey;
        // The edges of a turned object do not run along the cells.
        if (held && !held.rotation && (onGrid || to?.shape)) {
          const others = to?.shape
            ? (shown?.list ?? []).filter((o) => !list.some((s) => s.id === o.id) && !o.hidden)
            : [];
          const grid = onGrid ? (borders?.() ?? null) : null;
          by = snapDrag(
            held.rect,
            handle,
            by,
            grid,
            others.map((o) => o.rect),
          );
        }
        return { id, handle, dx: by[0], dy: by[1], shift: m.shiftKey };
      };
      const move = (m: MouseEvent) => {
        moved ||= Math.abs(m.clientX - x0) >= 3 || Math.abs(m.clientY - y0) >= 3;
        if (moved) setDrag(dragAt(m));
      };
      const up = (m: MouseEvent) => {
        end();
        setDrag(null);
        if (!moved) {
          click?.();
          return;
        }
        void drop(dragAt(m), m.ctrlKey || m.metaKey);
      };
      const drop = async (d: Drag, copy: boolean) => {
        // A quick drag can end before the engine told where the objects are.
        for (let i = 0; i < 40 && !latest.current.objects.length; i++)
          await new Promise((r) => setTimeout(r, 25));
        const { objects: list, exec: run, sheet: on, onSelect: select } = latest.current;
        const changes = dragChanges(list, d);
        if (!handle && copy && changes[0]) {
          // Dropped with Ctrl: copies there, which are selected.
          void run<SheetObjects>({
            cmd: 'duplicateShapes',
            sheet: on,
            ...objectsOf(list.map((o) => o.id)),
            by: changes[0].by,
          }).then((r) => r && select(idsOf(r)));
          return;
        }
        apply(list, changes);
      };
      const cancel = (k: KeyboardEvent) => {
        if (k.key !== 'Escape') return;
        k.preventDefault();
        k.stopPropagation();
        end();
        setDrag(null);
      };
      const end = () => {
        window.removeEventListener('mousemove', move);
        window.removeEventListener('mouseup', up);
        window.removeEventListener('keydown', cancel, true);
        stop.current = null;
      };
      window.addEventListener('mousemove', move);
      window.addEventListener('mouseup', up);
      window.addEventListener('keydown', cancel, true);
      stop.current = end;
    },
    [apply],
  );

  /** Mouse down on the handle that turns object `o`; all selected ones turn with it. */
  const beginTurn = (e: ReactMouseEvent, o: Shown) => {
    e.preventDefault();
    e.stopPropagation();
    stop.current?.();
    const frameBox = e.currentTarget.parentElement?.getBoundingClientRect();
    if (!frameBox) return;
    const [cx, cy] = [frameBox.x + frameBox.width / 2, frameBox.y + frameBox.height / 2];
    let by = 0;
    const move = (m: MouseEvent) => {
      by = turnAt(m.clientX - cx, m.clientY - cy, m.shiftKey) - (o.rotation ?? 0);
      setTurning({ by });
    };
    const end = () => {
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', up);
      window.removeEventListener('keydown', cancel, true);
      stop.current = null;
    };
    const up = () => {
      end();
      const { objects: list, exec: run, sheet: on } = latest.current;
      if (!by) {
        setTurning(null);
        return;
      }
      const { indexes } = objectsOf(list.filter(canTurn).map((x) => x.id));
      void run({ cmd: 'turnShapes', sheet: on, indexes, by }).finally(() => setTurning(null));
    };
    const cancel = (k: KeyboardEvent) => {
      if (k.key !== 'Escape') return;
      k.preventDefault();
      k.stopPropagation();
      end();
      setTurning(null);
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
    window.addEventListener('keydown', cancel, true);
    stop.current = end;
  };

  const grab = useCallback(
    (e: ReactMouseEvent, id: ObjectId, click?: () => void) => begin(e, id, null, click),
    [begin],
  );
  const key = (name: string, shift: boolean) => {
    if (!NUDGE[name] || !objects.length) return false;
    apply(
      objects,
      objects.map((o) => keyChange(name, shift, o.rect, 1 / scale)!),
    );
    return true;
  };

  const changes = drag ? dragChanges(objects, drag) : null;
  const boxes = objects.map((o, i) => {
    const b = changes ? placed(o.rect, changes[i]!) : o.rect;
    return { x: b.x * scale, y: b.y * scale, w: b.w * scale, h: b.h * scale };
  });
  const frame = objects.map((o, i) => {
    const b = boxes[i]!;
    const deg = (o.rotation ?? 0) + (canTurn(o) ? (turning?.by ?? 0) : 0);
    const chart = o.kind === 'chart';
    return (
      <div
        key={o.id}
        className={styles.shapeSelection}
        data-testid={chart ? 'chart-selection' : 'shape-selection'}
        data-shape={chart ? undefined : o.index}
        data-chart={chart ? o.index : undefined}
        role="img"
        aria-label={chart ? chartLabel(o.index) : o.name || label}
        style={{
          left: b.x,
          top: b.y,
          width: b.w,
          height: b.h,
          transform: deg ? `rotate(${deg}deg)` : undefined,
        }}
      >
        {canTurn(o) && (
          <div
            className={styles.shapeTurn}
            data-testid="shape-turn"
            style={{ top: -TURN_HANDLE }}
            onMouseDown={(e) => {
              if (e.button === 0) beginTurn(e, o);
            }}
          >
            <RotateCw size={18} aria-hidden />
          </div>
        )}
        {HANDLES.map((h) => (
          <div
            key={h.join()}
            className={styles.shapeHandle}
            data-handle={h.join()}
            data-testid={chart && h[0] === 1 && h[1] === 1 ? 'chart-resize' : undefined}
            style={{
              left: `${(h[0] + 1) * 50}%`,
              top: `${(h[1] + 1) * 50}%`,
              cursor: cursorOf(h, deg),
            }}
            onMouseDown={(e) => {
              if (e.button !== 0) return;
              e.preventDefault();
              e.stopPropagation();
              begin(e, o.id, h);
            }}
          />
        ))}
      </div>
    );
  });
  return {
    grab,
    key,
    name:
      objects.length !== 1
        ? null
        : objects[0]!.kind === 'chart'
          ? chartLabel(objects[0]!.index)
          : (objects[0]!.name ?? null),
    all: useMemo(
      () => (at?.sheet === sheet ? at.list.filter((d) => !d.hidden).map((d) => d.id) : []),
      [at, sheet],
    ),
    group: objects.some((o) => o.group),
    takesText: objects.length === 1 && !!objects[0]!.takesText,
    box: boxes.length === 1 ? boxes[0]! : null,
    frame,
    objects,
  };
}

/** A click without a drag draws a shape of an inch. */
const CLICK_SIZE = 72;

/** The box from `a` to `b`; with Shift a square, or a line at a multiple of 45°. */
export function drawnBox(
  a: readonly [number, number],
  b: readonly [number, number],
  line: boolean,
  shift: boolean,
): [number, number, number, number] {
  let [w, h] = [b[0] - a[0], b[1] - a[1]];
  if (shift && line) {
    const turn = (Math.round((Math.atan2(h, w) * 4) / Math.PI) * Math.PI) / 4;
    const len = Math.hypot(w, h);
    [w, h] = [len * Math.cos(turn), len * Math.sin(turn)];
  } else if (shift) {
    const side = Math.max(Math.abs(w), Math.abs(h));
    [w, h] = [Math.sign(w || 1) * side, Math.sign(h || 1) * side];
  }
  return [a[0], a[1], w, h];
}

/** Over the cells while a shape is chosen: the next drag draws it. */
export function ShapeDrawing({
  shape,
  scale,
  size,
  label,
  onDone,
}: {
  shape: string;
  /** The grid's, in CSS px. */
  size: { w: number; h: number };
  /** Pixels per point. */
  scale: number;
  label: string;
  /** Box in points of the view; `null`: given up. */
  onDone: (rect: [number, number, number, number] | null) => void;
}) {
  const [box, setBox] = useState<[number, number, number, number] | null>(null);
  const line = /^(line|elbow)/.test(shape);
  const done = useRef(onDone);
  useEffect(() => {
    done.current = onDone;
  });
  useEffect(() => {
    const cancel = (k: KeyboardEvent) => {
      if (k.key !== 'Escape') return;
      k.preventDefault();
      k.stopPropagation();
      done.current(null);
    };
    window.addEventListener('keydown', cancel, true);
    return () => window.removeEventListener('keydown', cancel, true);
  }, []);
  return (
    <div
      className={styles.shapeDrawing}
      data-testid="shape-drawing"
      style={{ width: size.w, height: size.h }}
      role="img"
      aria-label={label}
      onContextMenu={(e) => {
        e.preventDefault();
        onDone(null);
      }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        const el = e.currentTarget;
        const at = el.getBoundingClientRect();
        const point = (p: { clientX: number; clientY: number }): [number, number] => [
          (p.clientX - at.x) / scale,
          (p.clientY - at.y) / scale,
        ];
        const a = point(e);
        el.setPointerCapture(e.pointerId);
        const to = (p: PointerEvent) => drawnBox(a, point(p), line, p.shiftKey);
        const move = (p: PointerEvent) => setBox(to(p));
        const up = (p: PointerEvent) => {
          el.removeEventListener('pointermove', move);
          el.removeEventListener('pointerup', up);
          const r = to(p);
          const click = Math.abs(r[2]) * scale < 3 && Math.abs(r[3]) * scale < 3;
          onDone(
            click
              ? [a[0], a[1], CLICK_SIZE, CLICK_SIZE]
              : line
                ? r
                : [
                    Math.min(r[0], r[0] + r[2]),
                    Math.min(r[1], r[1] + r[3]),
                    Math.max(1, Math.abs(r[2])),
                    Math.max(1, Math.abs(r[3])),
                  ],
          );
        };
        el.addEventListener('pointermove', move);
        el.addEventListener('pointerup', up);
      }}
    >
      {box && (
        <div
          className={styles.shapeDrawn}
          style={{
            left: Math.min(box[0], box[0] + box[2]) * scale,
            top: Math.min(box[1], box[1] + box[3]) * scale,
            width: Math.abs(box[2]) * scale,
            height: Math.abs(box[3]) * scale,
          }}
        />
      )}
    </div>
  );
}
