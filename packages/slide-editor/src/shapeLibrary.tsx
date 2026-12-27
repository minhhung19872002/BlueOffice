/**
 * Insert › Shapes: every preset by kind with the ones used last on top, lines and connectors
 * drawn from end to end, and shapes drawn point by point.
 */
import type { CommandRegistry } from '@blueoffice/editor';
import type { SlideCommand } from '@blueoffice/platform';
import { PRESET_SHAPES, SHAPE_GROUPS, shapeIconPath } from '@blueoffice/ui';
import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import styles from './shapeLibrary.module.css';

type T = (key: string, o?: Record<string, unknown>) => string;

/** What the pointer draws besides a shape in a box. */
export type LineTool =
  | { kind: 'line'; preset: string; head?: boolean; tail?: boolean }
  | { kind: 'path'; mode: 'curve' | 'freeform' | 'scribble' };

export const LINE_TILES: { id: string; name: string; path: string; tool: LineTool }[] = [
  line('line', 'M4 4l16 16', 'straightConnector1'),
  line('lineArrow', 'M4 4l16 16M20 13v7h-7', 'straightConnector1', 1),
  line('lineDoubleArrow', 'M4 4l16 16M20 13v7h-7M4 11V4h7', 'straightConnector1', 2),
  line('elbow', 'M4 5h8v14h8', 'bentConnector3'),
  line('elbowArrow', 'M4 5h8v14h8M16 15l4 4-4 4', 'bentConnector3', 1),
  line('elbowDoubleArrow', 'M4 5h8v14h8M16 15l4 4-4 4M8 1L4 5l4 4', 'bentConnector3', 2),
  line('curve', 'M4 5c8 0 8 14 16 14', 'curvedConnector3'),
  line('curveArrow', 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4', 'curvedConnector3', 1),
  line('curveDoubleArrow', 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4M8 1L4 5l4 4', 'curvedConnector3', 2),
  path('curve', 'M3 17c2-12 6-12 8-5s5 6 10-6'),
  path('freeform', 'M4 18L7 6l7 5 6-6v13z'),
  path('scribble', 'M3 14c3-9 5-9 5-3s3 6 5-1 4-6 4 0 2 5 4 2'),
];

function line(k: string, d: string, preset: string, arrows = 0) {
  return {
    id: `insert.line.${k}`,
    name: `shapeFormatDoc.line.${k}`,
    path: d,
    tool: { kind: 'line' as const, preset, head: arrows > 1, tail: arrows > 0 },
  };
}

function path(mode: 'curve' | 'freeform' | 'scribble', d: string) {
  return {
    id: `insert.path.${mode}`,
    name: `slideView.draw.${mode}`,
    path: d,
    tool: { kind: 'path' as const, mode },
  };
}

/** Commands these four shapes had before the library. */
const OLD_IDS: Record<string, string> = {
  rect: 'insert.rect',
  ellipse: 'insert.ellipse',
  triangle: 'insert.triangle',
  rightArrow: 'insert.arrow',
};
export const shapeCommand = (preset: string) => OLD_IDS[preset] ?? `insert.shape.${preset}`;

// ---------------------------------------------------------------------------- Recently used

const RECENT = 'bo.slide.recentShapes';
const RECENT_MAX = 12;

const ALL = new Map<string, { name: string; path: string }>([
  ['insert.textBox', { name: 'slideEditor.textBox', path: 'M3 5h18v14H3zM8 9h8M12 9v7' }],
  ...LINE_TILES.map((l) => [l.id, l] as const),
  ...PRESET_SHAPES.map(
    (p) => [shapeCommand(p), { name: `presetShapes.name.${p}`, path: shapeIconPath(p) }] as const,
  ),
]);

/** Name and drawing of the shape a command inserts. */
export const shapeOf = (id: string) => ALL.get(id);

export function recentShapes(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(RECENT) ?? '[]');
    return Array.isArray(v)
      ? v.filter((x): x is string => typeof x === 'string' && ALL.has(x)).slice(0, RECENT_MAX)
      : [];
  } catch {
    return [];
  }
}

export function rememberShape(id: string): void {
  try {
    localStorage.setItem(
      RECENT,
      JSON.stringify([id, ...recentShapes().filter((x) => x !== id)].slice(0, RECENT_MAX)),
    );
  } catch {
    // Storage unavailable: no list of recent shapes.
  }
}

// ---------------------------------------------------------------------------- Gallery

const COLUMNS = 12;

/** Arrow keys between the tiles of the gallery. */
function keys(e: ReactKeyboardEvent<HTMLElement>) {
  const by: Record<string, number> = {
    ArrowRight: 1,
    ArrowLeft: -1,
    ArrowDown: COLUMNS,
    ArrowUp: -COLUMNS,
  };
  const d = by[e.key];
  if (!d) return;
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('button')];
  const i = all.indexOf(document.activeElement as HTMLElement);
  if (i < 0) return;
  e.preventDefault();
  e.stopPropagation();
  all[Math.min(all.length - 1, Math.max(0, i + d))]?.focus();
}

/** Every shape by kind; `change`: only outlines that can replace the one of a shape. */
export function ShapeLibrary({
  t,
  label,
  change = false,
  enabled = true,
  exec,
  close,
}: {
  t: T;
  label: string;
  change?: boolean;
  enabled?: boolean;
  exec: (id: string) => void;
  close: () => void;
}) {
  const [recent] = useState(recentShapes);
  const groups: { id: string; title: string; ids: string[] }[] = [
    ...(change || !recent.length
      ? []
      : [{ id: 'recent', title: t('slideView.draw.recent'), ids: recent }]),
    ...(change
      ? []
      : [
          {
            id: 'lines',
            title: t('presetShapes.group.lines'),
            ids: LINE_TILES.map((l) => l.id),
          },
        ]),
    ...SHAPE_GROUPS.map((g) => ({
      id: g.id,
      title: t(`presetShapes.group.${g.id}`),
      ids: [
        ...(g.id === 'basic' && !change ? ['insert.textBox'] : []),
        ...g.shapes.map(shapeCommand),
      ],
    })),
  ];
  const presetOf = (id: string) =>
    Object.keys(OLD_IDS).find((k) => OLD_IDS[k] === id) ?? id.slice('insert.shape.'.length);
  return (
    <div className={styles.library} role="group" aria-label={label} onKeyDown={keys}>
      {groups.map((g) => (
        <div key={g.id} role="group" aria-label={g.title}>
          <div className={styles.heading} aria-hidden="true">
            {g.title}
          </div>
          <div className={styles.tiles}>
            {g.ids.map((id) => {
              const s = ALL.get(id);
              if (!s) return null;
              const command = change ? `shape.change.${presetOf(id)}` : id;
              return (
                <button
                  key={id}
                  type="button"
                  data-command={command}
                  title={t(s.name)}
                  aria-label={t(s.name)}
                  disabled={!enabled}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    close();
                    exec(command);
                  }}
                >
                  <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true">
                    <path d={s.path} fill="none" stroke="currentColor" strokeWidth="1.3" />
                  </svg>
                </button>
              );
            })}
          </div>
        </div>
      ))}
    </div>
  );
}

/** Register the shapes the ribbon has no tile for, and the lines. */
export function registerShapeLibrary<S extends { hasDeck: boolean }>(
  reg: CommandRegistry<S>,
  armShape: (preset: string) => void,
  armLine: (tool: LineTool) => void,
  armed: { preset?: string; tool?: LineTool },
): () => void {
  const isEnabled = (s: S) => s.hasDeck;
  const off = [
    ...PRESET_SHAPES.filter((p) => !OLD_IDS[p]).map((p) =>
      reg.register({
        id: shapeCommand(p),
        isEnabled,
        isChecked: () => armed.preset === p,
        run: () => {
          rememberShape(shapeCommand(p));
          armShape(p);
        },
      }),
    ),
    ...LINE_TILES.map((l) =>
      reg.register({
        id: l.id,
        isEnabled,
        isChecked: () => armed.tool === l.tool,
        run: () => {
          rememberShape(l.id);
          armLine(l.tool);
        },
      }),
    ),
  ];
  return () => off.forEach((f) => f());
}

// ---------------------------------------------------------------------------- Drawing

type Point = [number, number];

/** `b` on the nearest line of 15° steps through `a` (Shift). */
export function straight(a: Point, b: Point): Point {
  const r = Math.hypot(b[0] - a[0], b[1] - a[1]);
  const step = Math.PI / 12;
  const w = Math.round(Math.atan2(b[1] - a[1], b[0] - a[0]) / step) * step;
  return [a[0] + r * Math.cos(w), a[1] + r * Math.sin(w)];
}

/** Length a plain click gives a line, points. */
const CLICK_LINE = 72;
/** Pixels: near the first point the outline closes; ends glue to connection sites. */
const NEAR = 10;

/** Over the slide while a line or an outline is drawn. */
export function DrawLayer({
  tool,
  slide,
  width,
  label,
  onDone,
}: {
  tool: LineTool;
  slide: { width: number; height: number };
  /** Displayed width, CSS pixels. */
  width: number;
  label: string;
  /** The command to run, or `null` when the drawing was given up. */
  onDone: (cmd: SlideCommand | null) => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const [points, setPoints] = useState<Point[]>([]);
  const [at, setAt] = useState<Point | null>(null);
  const pressed = useRef(false);
  const scale = width / (slide.width || 1);
  const scribble = tool.kind === 'path' && tool.mode === 'scribble';
  const near = (a: Point | undefined, b: Point) =>
    !!a && Math.hypot(a[0] - b[0], a[1] - b[1]) * scale <= NEAR;

  const finish = (list: Point[], closed: boolean) => {
    if (tool.kind !== 'path') return;
    onDone(
      list.length < 2
        ? null
        : { cmd: 'insertFreeform', points: list, closed, smooth: tool.mode !== 'freeform' },
    );
  };
  const addLine = (from: Point, to: Point) => {
    if (tool.kind !== 'line') return;
    onDone({
      cmd: 'insertLine',
      preset: tool.preset,
      from,
      to,
      head: !!tool.head,
      tail: !!tool.tail,
      tolerance: NEAR / scale,
    });
  };
  const keyed = useRef<(e: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    keyed.current = (e) => {
      if (e.key !== 'Escape' && e.key !== 'Enter' && e.key !== 'Backspace') return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Backspace') setPoints((p) => p.slice(0, -1));
      else if (e.key === 'Enter' && tool.kind === 'line') {
        // From the keyboard: a line in the middle of the slide.
        const [x, y] = [slide.width / 2, slide.height / 2];
        addLine([x - CLICK_LINE / 2, y], [x + CLICK_LINE / 2, y]);
      } else finish(points, false);
    };
  });
  useEffect(() => {
    svg.current?.focus();
    const on = (e: KeyboardEvent) => keyed.current(e);
    window.addEventListener('keydown', on, true);
    return () => window.removeEventListener('keydown', on, true);
  }, []);

  const point = (e: { clientX: number; clientY: number }): Point => {
    const r = svg.current?.getBoundingClientRect();
    if (!r?.width || !r.height) return [0, 0];
    return [
      ((e.clientX - r.left) / r.width) * slide.width,
      ((e.clientY - r.top) / r.height) * slide.height,
    ];
  };
  const last = points[points.length - 1];
  const target = (e: ReactPointerEvent): Point => {
    const p = point(e);
    return e.shiftKey && last && !scribble ? straight(last, p) : p;
  };
  const d = [...points, ...(at && points.length ? [at] : [])]
    .map((p, i) => `${i ? 'L' : 'M'}${p[0]} ${p[1]}`)
    .join('');
  return (
    <svg
      ref={svg}
      className={styles.layer}
      viewBox={`0 0 ${slide.width} ${slide.height}`}
      role="application"
      aria-label={label}
      tabIndex={-1}
      data-testid="draw-layer"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.stopPropagation();
        e.currentTarget.setPointerCapture?.(e.pointerId);
        pressed.current = true;
        const p = target(e);
        if (tool.kind === 'line' || scribble) {
          setPoints([p]);
          return;
        }
        if (points.length > 2 && near(points[0], p)) {
          finish(points, true);
          return;
        }
        // A second press on the last point (double-click) ends the outline.
        if (points.length > 1 && near(last, p)) {
          finish(points, false);
          return;
        }
        setPoints([...points, p]);
      }}
      onPointerMove={(e) => {
        const p = target(e);
        setAt(p);
        // Dragging draws freehand, for the freeform too.
        if (pressed.current && tool.kind === 'path' && tool.mode !== 'curve' && !near(last, p))
          setPoints((v) => [...v, p]);
      }}
      onPointerUp={(e) => {
        if (!pressed.current) return;
        pressed.current = false;
        const p = target(e);
        const from = points[0];
        if (tool.kind === 'line' && from)
          addLine(from, near(from, p) ? [from[0] + CLICK_LINE, from[1] + CLICK_LINE] : p);
        else if (scribble) finish([...points, p], points.length > 3 && near(from, p));
      }}
      onPointerCancel={() => {
        pressed.current = false;
        if (scribble || tool.kind === 'line') setPoints([]);
      }}
    >
      <rect width={slide.width} height={slide.height} fill="transparent" />
      <path d={d} className={styles.trace} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
