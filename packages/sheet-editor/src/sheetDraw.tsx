/**
 * Hand drawing over the cells (CORE-INK-001): the tools of the Draw tab, the layer over the grid
 * and Review › Hide Ink. A stroke is one `addInk` command, a drag of the eraser one `eraseInk`:
 * one undo step each. Ink is an object of the sheet: what the lasso finds is selected as any
 * other object. The pointer layer, the pens and the recording are those of BlueDoc and BlueSlide.
 */
import {
  DRAW_TOOLS,
  DrawLayer,
  HIGHLIGHTER_COLORS,
  INITIAL_DRAW,
  InkReplay,
  PEN_COLORS,
  WIDTH_PRESETS,
  applyDrawCommand,
  isDrawChecked,
  lassoPick,
  type DrawState,
} from '@blueoffice/editor';
import type {
  SheetCommand,
  SheetHost,
  SheetInkAdded,
  SheetInkConverted,
  SheetInkInfo,
  SheetView,
  SlideInkObject,
  SlideInkStrokeIn,
} from '@blueoffice/platform';
import type { RibbonGroup, RibbonItem, RibbonTab } from '@blueoffice/ui';
import { Circle, Minus } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import type { ribbonButtons, RibbonTools } from './ribbonTabs';

type T = (key: string, o?: Record<string, unknown>) => string;
type Point = [number, number];

/** Every command id of the Draw tab and of Review › Hide Ink. */
export const SHEET_DRAW_COMMANDS: readonly string[] = [
  ...DRAW_TOOLS.map((x) => `draw.${x}`),
  ...Object.keys(PEN_COLORS).map((c) => `draw.color.${c}`),
  ...Object.keys(HIGHLIGHTER_COLORS).map((c) => `draw.highlight.${c}`),
  ...WIDTH_PRESETS.map((w) => `draw.width.${w}`),
  'draw.inkToShape',
  'draw.autoShape',
  'draw.ruler',
  'draw.rulerLeft',
  'draw.rulerRight',
  'draw.replay',
  'review.hideInk',
  'review.deleteInk',
];

/** What the commands act on (set by [`useSheetDraw`]). */
export class SheetDrawHub {
  private act: ((id: string) => Promise<void>) | null = null;

  set(act: ((id: string) => Promise<void>) | null): void {
    this.act = act;
  }

  async run(id: string): Promise<void> {
    await this.act?.(id);
  }
}

/** Frames after its command within which a new stroke is painted by the grid itself. */
const PAINT_FRAMES = 3;

/** The cells on screen: the grid without its headings (CSS px). */
export interface CellArea {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** `points` of the cell area as points of the view, or back with `way` -1. */
const shifted = (points: readonly Point[], [dx, dy]: Point): Point[] =>
  points.map(([x, y]) => [x + dx, y + dy]);

function inArea(o: SlideInkObject, [dx, dy]: Point): SlideInkObject {
  return {
    ...o,
    rect: [o.rect[0] - dx, o.rect[1] - dy, o.rect[2], o.rect[3]],
    strokes: o.strokes.map((s) => ({
      ...s,
      points: s.points.map(([x, y, w]) => [x - dx, y - dy, w]),
    })),
  };
}

export interface SheetDrawHost {
  t: T;
  hub: SheetDrawHub;
  host: SheetHost | null;
  sheet: number;
  view: SheetView;
  /** CSS px per point. */
  scale: number;
  area: CellArea | null;
  /** Bumped with every change of the workbook. */
  revision: number;
  /** Changes with every workbook opened. */
  workbook: number;
  /** The selected objects. */
  selected: readonly number[];
  exec: <R>(cmd: SheetCommand) => Promise<R | null>;
  onSelect: (indexes: number[]) => void;
  /** Hidden or shown ink: the grid is painted again. */
  repaint: () => void;
  /** Status line. */
  notify: (text: string) => void;
  /** Gives the keyboard to the grid. */
  focus: () => void;
}

export interface SheetDraw {
  state: DrawState;
  /** Review › Hide Ink. */
  hidden: boolean;
  /** The layer over the grid while something is drawn. */
  layer: ReactNode;
}

const NO_INK: SlideInkObject[] = [];

/** Tool state and layer of the Draw tab. */
export function useSheetDraw(o: SheetDrawHost): SheetDraw {
  const [state, setState] = useState<DrawState>(INITIAL_DRAW);
  const [found, setFound] = useState<SlideInkObject[]>(NO_INK);
  const [hiddenOf, setHiddenOf] = useState<number | null>(null);
  const [wet, setWet] = useState<{ key: number; sheet: number; stroke: SlideInkStrokeIn }[]>([]);
  const [replay, setReplay] = useState<SlideInkObject[] | null>(null);
  const serial = useRef(0);
  const live = useRef(o);
  useEffect(() => {
    live.current = o;
  });
  const { hub, host, sheet, view, scale, area, revision, workbook } = o;
  const hidden = hiddenOf === workbook;
  const active = !!host && !!area && state.tool !== 'select';
  const needsInk =
    active &&
    (state.tool === 'lasso' || state.tool === 'eraserStroke' || state.tool === 'eraserPoint');
  const { scrollX, scrollY, width, height } = view;

  // The eraser and the lasso need to know where the ink is.
  useEffect(() => {
    if (!needsInk || !host) return undefined;
    let on = true;
    host
      .exec<SheetInkInfo>({ cmd: 'ink', sheet, view: { scrollX, scrollY, width, height } })
      .then((r) => {
        if (on) setFound(r.objects);
      })
      .catch(() => {});
    return () => {
      on = false;
    };
  }, [needsInk, host, sheet, scrollX, scrollY, width, height, revision]);

  const show = useCallback(async (hide: boolean) => {
    const h = live.current;
    await h.host?.exec({ cmd: 'hideInk', hidden: hide });
    setHiddenOf(hide ? h.workbook : null);
    h.repaint();
  }, []);

  const run = useCallback(
    async (id: string) => {
      const h = live.current;
      const name = h.t('sheetDraw.shape');
      switch (id) {
        case 'review.hideInk':
          await show(!hidden);
          return;
        case 'review.deleteInk': {
          const r = await h.exec<{ count: number }>({ cmd: 'deleteInk', sheet: h.sheet });
          if (r?.count === 0) h.notify(h.t('sheetDraw.noInk'));
          return;
        }
        case 'draw.replay': {
          const { host: engine, area: cells, view: seen } = h;
          const all = await engine?.exec<SheetInkInfo>({
            cmd: 'ink',
            sheet: h.sheet,
            view: {
              scrollX: seen.scrollX,
              scrollY: seen.scrollY,
              width: seen.width,
              height: seen.height,
            },
          });
          if (!cells || !all || all.objects.length === 0) {
            h.notify(h.t('sheetDraw.noInk'));
            return;
          }
          h.onSelect([]);
          setState((s) => ({ ...s, tool: 'select' }));
          // The cells without their ink are what it is drawn on again.
          await show(true);
          const corner: Point = [cells.left / h.scale, cells.top / h.scale];
          setReplay(all.objects.map((x) => inArea(x, corner)));
          return;
        }
        case 'draw.inkToShape': {
          const all = await h.host?.exec<SheetInkInfo>({ cmd: 'ink', sheet: h.sheet });
          const ink = all?.objects.map((x) => x.id) ?? [];
          const chosen = h.selected.filter((i) => ink.includes(i));
          if (ink.length === 0) {
            h.notify(h.t('sheetDraw.noInk'));
            return;
          }
          const r = await h.exec<SheetInkConverted>({
            cmd: 'inkToShapes',
            sheet: h.sheet,
            indexes: chosen,
            name,
          });
          if (!r) return;
          if (r.shapes.length > 0) h.onSelect([]);
          h.notify(
            r.shapes.length === 0
              ? h.t('drawTools.noShapes')
              : h.t('drawTools.converted', { count: r.shapes.length, kept: r.kept }),
          );
          return;
        }
        default: {
          const drawing = id !== 'draw.select' && id !== 'draw.lasso';
          const page = {
            width: (h.area?.width ?? 0) / h.scale,
            height: (h.area?.height ?? 0) / h.scale,
          };
          setState((s) => {
            const next = applyDrawCommand(s, id, page);
            // A ruler is there to draw along.
            return next.ruler && next.tool === 'select' ? { ...next, tool: 'pen' } : next;
          });
          if (id === 'draw.select') return;
          h.onSelect([]);
          // Nobody draws what cannot be seen.
          if (drawing && hidden) await show(false);
        }
      }
    },
    [hidden, show],
  );
  useEffect(() => {
    hub.set(async (id) => {
      await run(id);
      if (id.startsWith('draw.')) live.current.focus();
    });
    return () => hub.set(null);
  }, [hub, run]);

  // Escape puts the pen down.
  useEffect(() => {
    if (!active) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.isComposing || e.defaultPrevented) return;
      const at = e.target instanceof Element ? e.target : null;
      // A menu, dialog or cell being edited has it first.
      if (at?.closest('[role="dialog"],[role="menu"],[role="listbox"],[role="tablist"]')) return;
      e.preventDefault();
      e.stopPropagation();
      setState((s) => ({ ...s, tool: 'select' }));
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [active]);

  const endReplay = useCallback(() => {
    setReplay(null);
    live.current.focus();
  }, []);
  // The ink is back after the replay, which ends when the view moves: elsewhere is other ink.
  useEffect(() => {
    if (!replay) return undefined;
    return () => {
      setReplay(null);
      void show(false);
    };
  }, [replay, show, host, sheet, scrollX, scrollY, width, height, revision]);

  if (replay && area) {
    const cells = { width: area.width / scale, height: area.height / scale };
    // The sheet is below this layer: its colours are multiplied where there is a highlighter.
    const marks = replay.some((x) => x.strokes.some((s) => s.highlighter));
    const layer = (
      <div
        style={{
          position: 'absolute',
          overflow: 'hidden',
          zIndex: 7,
          mixBlendMode: marks ? 'multiply' : undefined,
          ...area,
        }}
      >
        <InkReplay
          backdrop={cells}
          objects={replay}
          width={area.width}
          onDone={endReplay}
          labels={{
            region: o.t('drawTools.replay'),
            stop: o.t('drawTools.stopReplay'),
            again: o.t('drawTools.replayAgain'),
            progress: o.t('drawTools.replayProgress'),
          }}
        />
      </div>
    );
    return { state, hidden: false, layer };
  }
  if (!active || !area) return { state, hidden, layer: null };

  const off: Point = [area.left / scale, area.top / scale];
  const size = { width: area.width / scale, height: area.height / scale };
  const viewport = { scrollX, scrollY, width, height };
  const ink = needsInk ? found.map((x) => inArea(x, off)) : NO_INK;

  const draw = (stroke: SlideInkStrokeIn) => {
    const key = (serial.current += 1);
    setWet((w) => [...w, { key, sheet, stroke }]);
    void o
      .exec<SheetInkAdded>({
        cmd: 'addInk',
        sheet,
        view: viewport,
        stroke: { ...stroke, points: shifted(stroke.points, off) },
        name: o.t('drawTools.inkName'),
        ...(state.autoShape && !stroke.highlighter ? { autoShape: o.t('sheetDraw.shape') } : {}),
      })
      .finally(() => {
        let left = PAINT_FRAMES;
        const next = () => {
          left -= 1;
          if (left > 0) requestAnimationFrame(next);
          else setWet((w) => w.filter((x) => x.key !== key));
        };
        requestAnimationFrame(next);
      });
  };

  // A highlighter leaves the cells below readable, as the finished stroke does.
  const mixBlendMode =
    state.tool === 'highlighter' || wet.some((w) => w.stroke.highlighter) ? 'multiply' : undefined;
  const layer = (
    <div style={{ position: 'absolute', overflow: 'hidden', zIndex: 7, mixBlendMode, ...area }}>
      <svg
        style={{ position: 'absolute', inset: 0, width: '100%', height: '100%' }}
        viewBox={`0 0 ${size.width} ${size.height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        {wet
          .filter((w) => w.sheet === sheet)
          .map(({ key, stroke: s }) => (
            <polyline
              key={key}
              points={(s.points.length === 1 ? [...s.points, ...s.points] : s.points)
                .map((q) => q.join(','))
                .join(' ')}
              fill="none"
              stroke={`#${s.color}`}
              strokeOpacity={1}
              strokeWidth={s.width}
              strokeLinecap={s.highlighter ? 'square' : 'round'}
              strokeLinejoin="round"
            />
          ))}
      </svg>
      <DrawLayer
        slide={size}
        state={state}
        ink={ink}
        onStroke={draw}
        onErase={(points, radius, mode) =>
          void o.exec({
            cmd: 'eraseInk',
            sheet,
            view: viewport,
            points: shifted(points, off),
            radius,
            mode,
          })
        }
        onLasso={(path) => {
          const picked = lassoPick(ink, path);
          o.notify(
            picked.length === 0
              ? o.t('sheetDraw.nothingInLasso')
              : o.t('drawTools.picked', { count: picked.length }),
          );
          if (picked.length === 0) return;
          // The ink is an object now, moved and sized with the pointer.
          o.onSelect(picked);
          setState((s) => ({ ...s, tool: 'select' }));
          o.focus();
        }}
        onRuler={(ruler) => setState((s) => ({ ...s, ruler }))}
        labels={{
          layer: o.t('sheetDraw.layer'),
          ruler: o.t('drawTools.ruler'),
          rulerAngle: o.t('drawTools.rulerAngle'),
        }}
      />
    </div>
  );
  return { state, hidden, layer };
}

/** The Draw tab; the colours are those of the pen in hand. */
export function sheetDrawTab(
  { t, item }: RibbonTools,
  b: ReturnType<typeof ribbonButtons>,
  draw: DrawState,
): RibbonTab {
  const on = (id: string) => ({ checked: isDrawChecked(draw, id) });
  const tool = (id: string, icon: string, extra?: Partial<RibbonItem>) =>
    b.big(id, { iconName: icon, simplified: true, ...on(id), ...extra });
  const swatches = (kind: string, colors: Readonly<Record<string, string>>): RibbonItem[] =>
    Object.entries(colors).map(([name, hex]) => {
      const id = `draw.${kind}.${name}`;
      return {
        ...item(
          id,
          t(`drawTools.colors.${name}`),
          <Circle size={18} fill={`#${hex}`} color={`#${hex}`} aria-hidden="true" />,
          'small',
        ),
        simplified: true,
        ...on(id),
      };
    });
  return {
    id: 'draw',
    label: t('drawTools.tab'),
    groups: [
      b.group('undo', [b.mini('edit.undo'), b.mini('edit.redo')]),
      b.group('drawTools', [
        tool('draw.select', 'ink.select'),
        tool('draw.lasso', 'ink.lasso'),
        tool('draw.eraserStroke', 'ink.eraserStroke', {
          checked: draw.tool === 'eraserStroke' || draw.tool === 'eraserPoint',
          menu: [
            b.make('draw.eraserStroke', 'small', {
              label: t('drawTools.eraserStroke'),
              ...on('draw.eraserStroke'),
            }),
            b.make('draw.eraserPoint', 'small', on('draw.eraserPoint')),
          ],
        }),
        tool('draw.pen', 'ink.pen'),
        tool('draw.highlighter', 'ink.highlighter'),
      ]),
      b.group(
        'drawColors',
        draw.tool === 'highlighter'
          ? swatches('highlight', HIGHLIGHTER_COLORS)
          : swatches('color', PEN_COLORS),
      ),
      b.group(
        'drawWidths',
        WIDTH_PRESETS.map((w, i) => ({
          ...item(
            `draw.width.${w}`,
            t(`drawTools.width.${w}`),
            <Minus size={18} strokeWidth={1.2 + i * 1.8} aria-hidden="true" />,
            'small',
          ),
          labelled: true,
          ...on(`draw.width.${w}`),
        })),
      ),
      b.group('drawRuler', [
        tool('draw.ruler', 'ink.ruler', {
          menu: [
            b.make('draw.ruler', 'small', on('draw.ruler')),
            b.make('draw.rulerLeft', 'small'),
            b.make('draw.rulerRight', 'small'),
          ],
        }),
      ]),
      b.group('drawConvert', [
        b.big('draw.inkToShape', { iconName: 'ink.toShape' }),
        b.named('draw.autoShape', { iconName: 'ink.autoShape', ...on('draw.autoShape') }),
      ]),
      b.group('drawReplay', [b.big('draw.replay', { iconName: 'ink.replay' })]),
    ],
  };
}

/** Review › Ink. */
export function inkGroup(b: ReturnType<typeof ribbonButtons>, hidden: boolean): RibbonGroup {
  return b.group('ink', [
    b.big('review.hideInk', {
      iconName: 'ink.hide',
      checked: hidden,
      menu: [
        b.make('review.hideInk', 'small', { iconName: 'ink.hide', checked: hidden }),
        b.make('review.deleteInk', 'small', { iconName: 'ink.delete' }),
      ],
    }),
  ]);
}
