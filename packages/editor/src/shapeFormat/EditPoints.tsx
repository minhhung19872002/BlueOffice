import { useTranslation } from '@blueoffice/i18n';
import type {
  DrawingPart,
  DrawingPoints,
  EditCommand,
  EditResult,
  PointEdit,
  PointKind,
  SelRect,
} from '@blueoffice/platform';
import { ContextMenu, isContextMenuKey, type MenuLine } from '@blueoffice/ui';
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { latestOnly } from '../SmartArtTools';
import styles from './shapeFormat.module.css';

type ScreenBox = { left: number; top: number; width: number; height: number };

/** An anchor (`side` undefined) or one of its two control points. */
export interface PointTarget {
  path: number;
  point: number;
  side?: 0 | 1;
}

/** How near (px) a click must be to the outline to add a point there. */
const NEAR = 7;
/** Keys held or pressed one after another make one change, ms. */
const SETTLE = 400;

export const moveEdit = (t: PointTarget, x: number, y: number): PointEdit =>
  t.side === undefined
    ? { kind: 'move', path: t.path, point: t.point, x, y }
    : { kind: 'handle', path: t.path, point: t.point, side: t.side, x, y };

/** Where a target is on the page. */
export function placeOf(p: DrawingPoints, t: PointTarget): [number, number] | null {
  const a = p.paths[t.path]?.points[t.point];
  if (!a) return null;
  return t.side === undefined ? [a.x, a.y] : a.handles[t.side];
}

/** Step of an arrow key in points: Shift further, Ctrl finer. */
export function arrowStep(
  e: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey'>,
): [number, number] | null {
  const by = e.shiftKey ? 10 : e.ctrlKey ? 0.25 : 1;
  switch (e.key) {
    case 'ArrowLeft':
      return [-by, 0];
    case 'ArrowRight':
      return [by, 0];
    case 'ArrowUp':
      return [0, -by];
    case 'ArrowDown':
      return [0, by];
    default:
      return null;
  }
}

/** The segments that meet at an anchor: before and after it. */
export function segmentsAt(p: DrawingPoints, t: PointTarget): { before?: number; after?: number } {
  // Segments count across the subpaths: as many as points when every subpath is closed.
  const path = p.paths[t.path];
  if (!path) return {};
  const closed = path.segments.length === path.points.length;
  const n = path.points.length;
  return {
    before: t.point > 0 ? t.point - 1 : closed ? n - 1 : undefined,
    after: t.point < path.segments.length ? t.point : undefined,
  };
}

/**
 * Edit Points of the shape and Edit Wrap Points of the floating object at the selection: the
 * points over the page. A drag or the arrow keys move a point, a click on the outline or Insert
 * adds one, Delete removes it; its menu (right click, Enter, Shift+F10) bends the outline. Every
 * change is one undo step; the engine has the geometry (`drawingPoints`, `editDrawingPoint`).
 */
export function EditPointsOverlay({
  of,
  query,
  run,
  boxOnScreen,
  viewport,
  edit,
  onHistory,
  onError,
  onExit,
}: {
  of: DrawingPart;
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  /** A box of a page on screen (viewport px). */
  boxOnScreen: (b: SelRect) => ScreenBox | null;
  viewport: () => DOMRect | null;
  /** The last result: the points are read again after it. */
  edit: EditResult | null;
  /** Undo and redo stay at hand while a point has the focus. */
  onHistory: (cmd: 'undo' | 'redo') => void;
  onError: (code: string) => void;
  onExit: () => void;
}): ReactNode {
  const { t } = useTranslation();
  const [points, setPoints] = useState<DrawingPoints | null>(null);
  const [selected, setSelected] = useState<PointTarget>({ path: 0, point: 0 });
  const [menu, setMenu] = useState<{
    x: number;
    y: number;
    at: PointTarget;
    items: MenuLine[];
  } | null>(null);
  const [said, setSaid] = useState('');
  const [screen, setScreen] = useState<{ k: number; x: number; y: number; clip: string } | null>(
    null,
  );
  const root = useRef<HTMLDivElement>(null);
  const latest = useMemo(() => latestOnly(), []);
  /** The change shown but not made: a drag, or keys still being pressed. */
  const pending = useRef<{ edit: PointEdit; timer?: ReturnType<typeof setTimeout> } | null>(null);
  const drag = useRef<{ target: PointTarget; x: number; y: number; moved: boolean } | null>(null);
  const focusTo = useRef<PointTarget | null>({ path: 0, point: 0 });
  const handlers = useRef({ onError, onExit, run });
  useEffect(() => {
    handlers.current = { onError, onExit, run };
  });

  // The object's points after every change of the document; none: another object, or nothing.
  useEffect(() => {
    latest(query({ cmd: 'drawingPoints', of }), (r) => {
      if (r?.drawingPoints) setPoints(r.drawingPoints);
      else {
        if (r?.error && r.error !== 'noPicture') handlers.current.onError(r.error);
        handlers.current.onExit();
      }
    });
  }, [of, edit, query, latest]);

  // The sizing handles make room for the points.
  useEffect(() => {
    const root = document.documentElement;
    root.dataset.boEditPoints = '';
    return () => {
      delete root.dataset.boEditPoints;
    };
  }, []);

  const page = points?.page;
  useEffect(() => {
    if (page === undefined) return undefined;
    let raf = 0;
    const place = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const box = boxOnScreen({ page, x: 0, y: 0, w: 100, h: 100 });
        const v = viewport();
        if (!box || !v) {
          setScreen(null);
          return;
        }
        // Not over the ribbon, the rulers or the panes.
        const cut = [v.top, window.innerWidth - v.right, window.innerHeight - v.bottom, v.left];
        setScreen({
          k: box.width / 100,
          x: box.left,
          y: box.top,
          clip: `inset(${cut.map((n) => `${Math.max(0, n)}px`).join(' ')})`,
        });
      });
    };
    place();
    window.addEventListener('scroll', place, true);
    window.addEventListener('resize', place);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('scroll', place, true);
      window.removeEventListener('resize', place);
    };
  }, [page, edit, boxOnScreen, viewport]);

  const focusPoint = useCallback((to: PointTarget) => {
    const id = [to.path, to.point, to.side].filter((v) => v !== undefined).join('-');
    root.current?.querySelector<HTMLElement>(`[data-edit-point="${id}"]`)?.focus();
  }, []);
  const shown = !!points && !!screen;
  useEffect(() => {
    if (!shown || !focusTo.current) return;
    focusPoint(focusTo.current);
    focusTo.current = null;
  }, [shown, points, focusPoint]);

  const make = useCallback(
    async (e: PointEdit) => {
      pending.current = null;
      const r = await handlers.current.run({ cmd: 'editDrawingPoint', of, edit: e });
      if (r?.error) handlers.current.onError(r.error);
      return !r?.error;
    },
    [of],
  );
  const settle = useCallback(() => {
    const p = pending.current;
    if (!p) return;
    clearTimeout(p.timer);
    void make(p.edit);
  }, [make]);
  // Leaving keeps what the keys did.
  useEffect(() => settle, [settle]);

  /** Shows the outline after `e` without making it. */
  const show = (e: PointEdit) =>
    latest(query({ cmd: 'drawingPoints', of, edit: e }), (r) => {
      if (r?.drawingPoints) setPoints(r.drawingPoints);
    });

  if (!points || !screen) return null;
  const { k } = screen;
  const px = ([x, y]: readonly [number, number]) => ({
    left: screen.x + x * k,
    top: screen.y + y * k,
  });
  const at = (e: { clientX: number; clientY: number }) => ({
    x: (e.clientX - screen.x) / k,
    y: (e.clientY - screen.y) / k,
  });
  /** Number of a point among all of them. */
  const number = (p: PointTarget) =>
    points.paths.slice(0, p.path).reduce((n, q) => n + q.points.length, 0) + p.point + 1;
  const say = (target: PointTarget, x: number, y: number) =>
    setSaid(
      t('drawingPoints.moved', {
        n: number(target),
        x: Math.round(x),
        y: Math.round(y),
      }),
    );

  const down = (target: PointTarget) => (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    settle();
    e.currentTarget.focus();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    drag.current = { target, x: e.clientX, y: e.clientY, moved: false };
  };
  const move = (e: PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d) return;
    if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 3) return;
    d.moved = true;
    const p = at(e);
    show(moveEdit(d.target, p.x, p.y));
  };
  const up = (e: PointerEvent<HTMLElement>) => {
    const d = drag.current;
    drag.current = null;
    if (!d?.moved) return;
    const p = at(e);
    void make(moveEdit(d.target, p.x, p.y));
  };

  const add = (x: number, y: number, tolerance?: number) => {
    settle();
    void make({ kind: 'add', x, y, ...(tolerance === undefined ? {} : { tolerance }) });
  };
  const remove = async (target: PointTarget) => {
    settle();
    const next = { path: target.path, point: Math.max(0, target.point - 1) };
    if (await make({ kind: 'delete', path: target.path, point: target.point })) {
      setSelected(next);
      focusTo.current = next;
      setSaid(t('drawingPoints.removed', { n: number(target) }));
    }
  };
  /** A new point halfway to the next one, which becomes the current one. */
  const addAfter = async (target: PointTarget) => {
    settle();
    const { before, after } = segmentsAt(points, target);
    const segment = points.paths[target.path]?.segments[after ?? before ?? -1];
    if (!segment) return;
    const [x, y] = segment.mid;
    if (await make({ kind: 'add', x, y })) {
      const next = { path: target.path, point: target.point + (after === undefined ? 0 : 1) };
      setSelected(next);
      focusTo.current = next;
      setSaid(t('drawingPoints.added', { n: number(next) }));
    }
  };

  const menuLines = (target: PointTarget): MenuLine[] => {
    const point = points.paths[target.path]?.points[target.point];
    const { before, after } = segmentsAt(points, target);
    const segments = points.paths[target.path]?.segments ?? [];
    const lines: MenuLine[] = [
      {
        id: 'points.add',
        label: t('drawingPoints.add'),
        shortcut: 'Insert',
        onSelect: () => void addAfter(target),
      },
      {
        id: 'points.delete',
        label: t('slideEditor.shapeTools.deletePoint'),
        shortcut: 'Delete',
        onSelect: () => void remove(target),
      },
    ];
    // A wrap polygon has straight sides only.
    if (of === 'outline') {
      lines.push(
        { separator: true },
        ...(['corner', 'smooth', 'symmetric'] satisfies PointKind[]).map((kind) => ({
          id: `points.${kind}`,
          label: t(`slideEditor.shapeTools.${kind}`),
          checked: point?.kind === kind,
          onSelect: () =>
            void make({
              kind: 'pointType',
              path: target.path,
              point: target.point,
              pointType: kind,
            }),
        })),
      );
      for (const [name, segment] of [
        ['before', before],
        ['after', after],
      ] as const)
        if (segment !== undefined)
          lines.push(
            { separator: true },
            {
              id: `points.curve.${name}`,
              label: t(`drawingPoints.curve.${name}`),
              checked: !!segments[segment]?.curved,
              onSelect: () =>
                void make({
                  kind: 'segment',
                  path: target.path,
                  segment,
                  curved: !segments[segment]?.curved,
                }),
            },
          );
    }
    lines.push(
      { separator: true },
      { id: 'points.done', label: t('drawingPoints.done'), onSelect: onExit },
    );
    return lines;
  };

  const openMenu = (target: PointTarget, x: number, y: number) => {
    settle();
    setSelected(target);
    const point = { path: target.path, point: target.point };
    setMenu({ x, y, at: point, items: menuLines(point) });
  };
  const key = (target: PointTarget) => (e: KeyboardEvent<HTMLElement>) => {
    const take = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    const by = arrowStep(e);
    // Faster than the answers: from where the last key put it.
    const held = pending.current?.edit;
    const place: readonly [number, number] | null =
      held && 'x' in held ? [held.x, held.y] : placeOf(points, target);
    if (by && place) {
      take();
      const [x, y] = [place[0] + by[0], place[1] + by[1]];
      clearTimeout(pending.current?.timer);
      const change = moveEdit(target, x, y);
      pending.current = { edit: change, timer: setTimeout(settle, SETTLE) };
      show(change);
      say(target, x, y);
    } else if (e.key === 'Escape') {
      take();
      onExit();
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && target.side === undefined) {
      take();
      void remove(target);
    } else if (e.key === 'Insert' || e.key === '+') {
      take();
      void addAfter(target);
    } else if (e.key === 'Enter' || e.key === ' ' || isContextMenuKey(e.nativeEvent)) {
      take();
      const r = e.currentTarget.getBoundingClientRect();
      openMenu(target, r.right, r.bottom);
    } else if (e.ctrlKey && /^[zy]$/i.test(e.key)) {
      take();
      settle();
      onHistory(e.key.toLowerCase() === 'z' && !e.shiftKey ? 'undo' : 'redo');
    }
  };

  const all = points.paths.flatMap((p) => p.points);
  const [xs, ys] = [all.map((p) => p.x), all.map((p) => p.y)];
  const from = px([Math.min(...xs), Math.min(...ys)]);
  const to = px([Math.max(...xs), Math.max(...ys)]);
  const dot = (target: PointTarget, place: readonly [number, number], label: string) => {
    const id = [target.path, target.point, target.side].filter((v) => v !== undefined).join('-');
    const current = selected.path === target.path && selected.point === target.point;
    return (
      <button
        key={id}
        type="button"
        className={target.side === undefined ? styles.anchor : styles.control}
        style={px(place)}
        data-edit-point={id}
        data-testid={target.side === undefined ? 'edit-point' : 'edit-control'}
        data-current={(target.side === undefined && current) || undefined}
        aria-label={label}
        aria-haspopup="menu"
        aria-describedby="bo-edit-points-help"
        onFocus={() => setSelected({ path: target.path, point: target.point })}
        onBlur={settle}
        onPointerDown={down(target)}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={() => {
          drag.current = null;
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          openMenu(target, e.clientX, e.clientY);
        }}
        onKeyDown={key(target)}
      />
    );
  };
  const title = t(`drawingPoints.${of}`);
  return createPortal(
    <>
      <div
        ref={root}
        className={styles.points}
        style={{ clipPath: screen.clip }}
        role="group"
        aria-label={title}
        data-testid="edit-points"
        data-of={of}
      >
        <svg aria-hidden="true">
          {/* The sizing handles underneath do not take a press beside a point. */}
          <rect
            className={styles.pointsBack}
            x={from.left - 10}
            y={from.top - 10}
            width={to.left - from.left + 20}
            height={to.top - from.top + 20}
          />
          <g transform={`translate(${screen.x} ${screen.y}) scale(${k})`}>
            {points.paths.map((p, i) => (
              <g key={i}>
                <path className={styles.outline} d={p.d} vectorEffect="non-scaling-stroke" />
                <path
                  className={styles.outlineHit}
                  d={p.d}
                  vectorEffect="non-scaling-stroke"
                  data-testid="edit-points-outline"
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    e.preventDefault();
                    const q = at(e);
                    add(q.x, q.y, NEAR / k);
                  }}
                />
                {p.points.map((a, n) =>
                  selected.path === i && selected.point === n
                    ? a.handles.map((h, side) =>
                        h ? (
                          <path
                            key={side}
                            className={styles.outline}
                            d={`M${a.x} ${a.y}L${h[0]} ${h[1]}`}
                            vectorEffect="non-scaling-stroke"
                          />
                        ) : null,
                      )
                    : null,
                )}
              </g>
            ))}
          </g>
        </svg>
        {points.paths.map((p, path) =>
          p.points.map((a, point) => {
            const n = number({ path, point });
            const current = selected.path === path && selected.point === point;
            return [
              dot({ path, point }, [a.x, a.y], t('drawingPoints.point', { n, of: all.length })),
              // Control points of the current point only.
              ...([0, 1] as const).map((side) => {
                const h = current ? a.handles[side] : null;
                return h
                  ? dot(
                      { path, point, side },
                      h,
                      t(`drawingPoints.control.${side === 0 ? 'before' : 'after'}`, { n }),
                    )
                  : null;
              }),
            ];
          }),
        )}
        <p id="bo-edit-points-help" className={styles.unseen}>
          {t('drawingPoints.help')}
        </p>
        <p className={styles.unseen} role="status" data-testid="edit-points-said">
          {said}
        </p>
      </div>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={title}
          testId="edit-points-menu"
          items={menu.items}
          onClose={() => {
            setMenu(null);
            focusPoint(menu.at);
          }}
        />
      )}
    </>,
    document.body,
  );
}
