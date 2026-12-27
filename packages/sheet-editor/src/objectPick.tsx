/**
 * Find & Select › Select Objects: the pointer picks pictures, shapes and charts instead of
 * cells. A box drawn over the sheet selects the objects wholly in it (Ctrl or Shift: too);
 * Escape or the command again gives the cells back.
 */
import type { SheetDrawing, SheetHost, SheetView } from '@blueoffice/platform';
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from 'react';
import styles from './SheetEditor.module.css';
import { idOf, type Box, type ObjectId } from './shapes';

/** The objects wholly in `box`, back to front. */
export function objectsIn(list: readonly SheetDrawing[], box: Box): ObjectId[] {
  return list
    .filter((d) => {
      const r = d.rect;
      return (
        (d.kind === 'shapeGroup' || d.kind === 'chart') &&
        !d.hidden &&
        !!r &&
        r.x >= box.x &&
        r.y >= box.y &&
        r.x + r.w <= box.x + box.w &&
        r.y + r.h <= box.y + box.h
      );
    })
    .map(idOf);
}

const between = (a: [number, number], b: [number, number]): Box => ({
  x: Math.min(a[0], b[0]),
  y: Math.min(a[1], b[1]),
  w: Math.abs(a[0] - b[0]),
  h: Math.abs(a[1] - b[1]),
});

export interface ObjectPick {
  on: boolean;
  set: (on: boolean) => void;
  /** Mouse down beside the objects: draws the box until the button is up. */
  start: (e: ReactMouseEvent, canvas: HTMLElement, more: readonly ObjectId[]) => void;
  /** The box being drawn. */
  frame: ReactNode;
}

export function useObjectPick(o: {
  host: SheetHost | null;
  sheet: number;
  view: SheetView;
  /** CSS px per point. */
  scale: number;
  onSelect: (ids: ObjectId[]) => void;
}): ObjectPick {
  const [on, set] = useState(false);
  const [box, setBox] = useState<Box | null>(null);
  const latest = useRef(o);
  useEffect(() => {
    latest.current = o;
  });
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);
  // What is under the pointer is asked first: a quick click is over before the box starts.
  const lastUp = useRef<MouseEvent | null>(null);
  useEffect(() => {
    if (!on) return undefined;
    const seen = (m: MouseEvent) => {
      lastUp.current = m;
    };
    window.addEventListener('mouseup', seen, true);
    return () => window.removeEventListener('mouseup', seen, true);
  }, [on]);
  const start = useCallback(
    (e: ReactMouseEvent, canvas: HTMLElement, more: readonly ObjectId[]) => {
      stop.current?.();
      const at = canvas.getBoundingClientRect();
      const point = (m: { clientX: number; clientY: number }): [number, number] => [
        m.clientX - at.left,
        m.clientY - at.top,
      ];
      const from = point(e);
      const move = (m: MouseEvent) => setBox(between(from, point(m)));
      const end = () => {
        window.removeEventListener('mousemove', move);
        window.removeEventListener('mouseup', up);
        stop.current = null;
        setBox(null);
      };
      const up = (m: MouseEvent) => {
        const drawn = between(from, point(m));
        end();
        const { host, sheet, view, scale: k, onSelect } = latest.current;
        const { scrollX, scrollY, width, height } = view;
        void host
          ?.exec<SheetDrawing[]>({
            cmd: 'drawings',
            sheet,
            view: { scrollX, scrollY, width, height },
          })
          .then((list) => {
            const area = { x: drawn.x / k, y: drawn.y / k, w: drawn.w / k, h: drawn.h / k };
            const found = objectsIn(list ?? [], area);
            onSelect([...more.filter((i) => !found.includes(i)), ...found]);
          })
          .catch(() => {});
      };
      const over = lastUp.current;
      if (over && over.timeStamp >= e.timeStamp) {
        up(over);
        return;
      }
      stop.current = end;
      window.addEventListener('mousemove', move);
      window.addEventListener('mouseup', up);
    },
    [],
  );
  const frame = box && (
    <div
      className={styles.objectBox}
      data-testid="object-box"
      style={{ left: box.x, top: box.y, width: box.w, height: box.h }}
    />
  );
  return { on, set, start, frame };
}
