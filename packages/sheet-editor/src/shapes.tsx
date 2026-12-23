/**
 * The selected picture, shape or group over the cells (`SheetShapeGroup` of the engine): its
 * frame with eight handles, moving and sizing by the mouse to the point, and by the arrow keys
 * (Shift: size). The object itself is drawn on the grid's canvas.
 */
import type { SheetCommand, SheetDrawing, SheetHost, SheetView } from '@blueoffice/platform';
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from 'react';
import styles from './SheetEditor.module.css';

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

interface Box {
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
 * With `ratio` a corner keeps the proportions; no edge passes the opposite one.
 */
export function dragChange(
  b: Box,
  handle: Handle | null,
  dx: number,
  dy: number,
  ratio: boolean,
): ShapeChange {
  if (!handle) return { by: [dx, dy], size: [0, 0] };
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

const cursorOf = ([x, y]: Handle) =>
  x === 0 ? 'ns-resize' : y === 0 ? 'ew-resize' : x === y ? 'nwse-resize' : 'nesw-resize';

export interface ShapeSelectionOptions {
  host: SheetHost | null;
  sheet: number;
  view: SheetView;
  /** CSS px per point. */
  scale: number;
  revision: number;
  /** The selected object's place in the sheet's list of shapes. */
  selected: number | null;
  onGone: () => void;
  exec: <T>(cmd: SheetCommand) => Promise<T | null>;
  /** Accessible name of an object without a name. */
  label: string;
}

export interface ShapeSelection {
  /** Mouse down on object `index`: drags it until the button is up. */
  grab: (e: ReactMouseEvent, index: number) => void;
  /** An arrow key while an object is selected; `false` when it is another key. */
  key: (key: string, shift: boolean) => boolean;
  frame: ReactNode;
}

/** The drag of the mouse in points. */
interface Drag {
  handle: Handle | null;
  dx: number;
  dy: number;
  shift: boolean;
}

export function useShapeSelection({
  host,
  sheet,
  view,
  scale,
  revision,
  selected,
  onGone,
  exec,
  label,
}: ShapeSelectionOptions): ShapeSelection {
  const [at, setAt] = useState<(SheetDrawing & { sheet: number }) | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  useEffect(() => {
    if (!host || selected === null) return;
    let cancelled = false;
    void (async () => {
      const { scrollX, scrollY, width, height } = view;
      const list = await host.exec<SheetDrawing[]>({
        cmd: 'drawings',
        sheet,
        view: { scrollX, scrollY, width, height },
      });
      if (cancelled) return;
      const found = list?.find((d) => d.kind === 'shapeGroup' && d.index === selected);
      // Gone by an undo, a deletion or another editor: nothing is selected.
      if (found && !found.hidden) setAt({ ...found, sheet });
      else onGone();
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, view, revision, selected, onGone]);

  const shown = at && at.index === selected && at.sheet === sheet ? at : null;
  const box = shown?.rect ?? null;
  const change = useCallback(
    (d: Drag) => {
      if (!box) return null;
      // A picture keeps its proportions unless Shift says otherwise.
      return dragChange(box, d.handle, d.dx, d.dy, !!shown?.lockAspect !== d.shift);
    },
    [box, shown?.lockAspect],
  );

  // The mouse listeners of a drag read the latest box and scale.
  const latest = useRef({ change, exec, scale, sheet });
  useEffect(() => {
    latest.current = { change, exec, scale, sheet };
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

  const begin = useCallback((e: ReactMouseEvent, index: number, handle: Handle | null) => {
    stop.current?.();
    if (!pressed.current) return;
    const { clientX: x0, clientY: y0 } = e;
    let moved = false;
    const dragAt = (m: MouseEvent): Drag => ({
      handle,
      dx: (m.clientX - x0) / latest.current.scale,
      dy: (m.clientY - y0) / latest.current.scale,
      shift: m.shiftKey,
    });
    const move = (m: MouseEvent) => {
      moved ||= Math.abs(m.clientX - x0) >= 3 || Math.abs(m.clientY - y0) >= 3;
      if (moved) setDrag(dragAt(m));
    };
    const up = (m: MouseEvent) => {
      const c = moved ? latest.current.change(dragAt(m)) : null;
      end();
      setDrag(null);
      if (!c) return;
      const { exec: run, sheet: on } = latest.current;
      // The frame is at the new place at once; back when the engine refuses.
      const shift = (k: 1 | -1) =>
        setAt((a) =>
          a?.rect
            ? {
                ...a,
                rect: {
                  x: a.rect.x + k * c.by[0],
                  y: a.rect.y + k * c.by[1],
                  w: a.rect.w + k * c.size[0],
                  h: a.rect.h + k * c.size[1],
                },
              }
            : a,
        );
      shift(1);
      void run({ cmd: 'moveShape', sheet: on, index, ...c }).then((r) => {
        if (r === null) shift(-1);
      });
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
  }, []);

  const grab = useCallback((e: ReactMouseEvent, index: number) => begin(e, index, null), [begin]);
  const key = (name: string, shift: boolean) => {
    if (!box || selected === null) return false;
    const c = keyChange(name, shift, box, 1 / scale);
    if (c) void exec({ cmd: 'moveShape', sheet, index: selected, ...c });
    return !!c;
  };

  let frame: ReactNode = null;
  if (box && selected !== null) {
    const c = drag && change(drag);
    const b = c
      ? { x: box.x + c.by[0], y: box.y + c.by[1], w: box.w + c.size[0], h: box.h + c.size[1] }
      : box;
    frame = (
      <div
        className={styles.shapeSelection}
        data-testid="shape-selection"
        role="img"
        aria-label={shown?.name || label}
        style={{
          left: b.x * scale,
          top: b.y * scale,
          width: b.w * scale,
          height: b.h * scale,
        }}
      >
        {HANDLES.map((h) => (
          <div
            key={h.join()}
            className={styles.shapeHandle}
            data-handle={h.join()}
            style={{
              left: `${(h[0] + 1) * 50}%`,
              top: `${(h[1] + 1) * 50}%`,
              cursor: cursorOf(h),
            }}
            onMouseDown={(e) => {
              if (e.button !== 0) return;
              e.preventDefault();
              e.stopPropagation();
              begin(e, selected, h);
            }}
          />
        ))}
      </div>
    );
  }
  return { grab, key, frame };
}
