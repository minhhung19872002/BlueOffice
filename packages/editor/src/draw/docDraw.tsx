/**
 * Hand drawing in BlueDoc (CORE-INK-001): the tools of the Draw tab, the layer over the pages
 * in view and the ink replay. A stroke is one `addInk` command, a drag of the eraser one
 * `eraseInk`: one undo step each. The pointer layer, the recording of strokes and the replay
 * are those of BlueSlide.
 */
import type { DocumentView } from '@blueoffice/canvas-host';
import type {
  DocCanvas,
  DocInkAt,
  DocInkObject,
  EditCommand,
  EditResult,
  PageDisplayList,
  PageSize,
  SlideInkStrokeIn,
} from '@blueoffice/platform';
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import type { CommandRegistry } from '../commands';
import { DrawLayer } from './DrawLayer';
import { InkReplay } from './InkReplay';
import styles from './draw.module.css';
import { DRAW_TOOLS, WIDTH_PRESETS, applyDrawCommand, isDrawChecked } from './drawState';
import {
  HIGHLIGHTER_COLORS,
  INITIAL_DRAW,
  PEN_COLORS,
  lassoPick,
  type DrawState,
} from './inkTools';

type T = (key: string, o?: Record<string, unknown>) => string;
type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** Commands that need the page view of an editable text (the others: any document). */
const DOC_COMMANDS = ['review.hideInk', 'review.deleteInk'] as const;

/** Every command id of the Draw tab and of Review › Hide Ink. */
export const DOC_DRAW_COMMANDS: readonly string[] = [
  ...DRAW_TOOLS.map((t) => `draw.${t}`),
  ...Object.keys(PEN_COLORS).map((c) => `draw.color.${c}`),
  ...Object.keys(HIGHLIGHTER_COLORS).map((c) => `draw.highlight.${c}`),
  ...WIDTH_PRESETS.map((w) => `draw.width.${w}`),
  'draw.touch',
  'draw.nextInk',
  'draw.selectAllInk',
  'draw.inkToShape',
  'draw.autoShape',
  'draw.replay',
  'draw.canvas',
  ...DOC_COMMANDS,
];

/** An arrow key moves the picked ink by this much (points), with Ctrl by the small step. */
export const NUDGE = 7.2;
export const NUDGE_SMALL = 0.75;

/** Tools of the Draw tab of a document. */
export interface DocDrawState extends DrawState {
  /** Fingers draw; otherwise they scroll and only a pen or the mouse draws. */
  touch: boolean;
}

/** What the `draw.*` commands act on (set by [`useDocDraw`]). */
interface DocDrawActions {
  /** The pages can be drawn on. */
  enabled: boolean;
  /** A document is open. */
  document: boolean;
  checked: (id: string) => boolean;
  run: (id: string) => void;
  putDown: () => void;
}

export class DocDrawHub {
  private actions: DocDrawActions | null = null;
  set(a: DocDrawActions | null): void {
    this.actions = a;
  }
  get(): DocDrawActions | null {
    return this.actions;
  }
}

/** Register the commands of the Draw tab. */
export function registerDocDrawCommands<S>(reg: CommandRegistry<S>, hub: DocDrawHub): void {
  for (const id of DOC_DRAW_COMMANDS) {
    const view = (DOC_COMMANDS as readonly string[]).includes(id);
    reg.register({
      id,
      isEnabled: () => {
        const a = hub.get();
        return !!a && (view ? a.document : a.enabled);
      },
      isChecked: () => hub.get()?.checked(id) ?? false,
      run: () => hub.get()?.run(id),
    });
  }
}

/** Ink picked with the lasso: the objects of the list `ink` with the look they had then. */
interface Picked {
  ids: number[];
  looks: string[];
}
const NOTHING: Picked = { ids: [], looks: [] };

/** The objects as a command names them. */
const named = (o: readonly DocInkObject[]) => ({
  objects: o.map((x) => x.at),
  parts: o.map((x) => x.part),
});

/** What stays the same when an object is only moved: a list that changed keeps what is picked
 * while each picked object is still the same ink. */
const lookOf = (o: DocInkObject | undefined): string =>
  o ? `${o.page} ${o.rect[2].toFixed(1)} ${o.rect[3].toFixed(1)} ${o.strokes.length}` : '';

export function pickedInk(ink: readonly DocInkObject[], p: Picked): DocInkObject[] {
  return p.ids.flatMap((id, i) => {
    const o = ink[id];
    return o && lookOf(o) === p.looks[i] ? [o] : [];
  });
}

export function pickInk(ink: readonly DocInkObject[], ids: number[]): Picked {
  return { ids, looks: ids.map((id) => lookOf(ink[id])) };
}

/** The place `ids` go to with an arrow key; `null` for another key. */
export function nudgeOf(key: string, small: boolean): [number, number] | null {
  const d = small ? NUDGE_SMALL : NUDGE;
  switch (key) {
    case 'ArrowLeft':
      return [-d, 0];
    case 'ArrowRight':
      return [d, 0];
    case 'ArrowUp':
      return [0, -d];
    case 'ArrowDown':
      return [0, d];
    default:
      return null;
  }
}

export interface DocDrawHost {
  t: T;
  hub: DocDrawHub;
  /** The pages are shown and their text can be drawn on. */
  enabled: boolean;
  /** Changes with every document shown. */
  document: number | null;
  /** Page sizes (points). */
  pages: readonly PageSize[];
  /** The page of the replay and of the conversion (the one in view), from 0. */
  page: number;
  zoom: number;
  /** Bumped when the layout changes: the ink is read again. */
  revision: number;
  /** The panes that show the document. */
  views: () => DocumentView[];
  run: Run;
  /** Read-only commands. */
  read: Run;
  /** A drawing tool was taken: another pointer tool is put down. */
  onTool: () => void;
  /** Give the keyboard to the pages. */
  focus: () => void;
  /** Status line. */
  notify: (key: string, params?: Record<string, string>) => void;
}

export interface DocDraw {
  state: DocDrawState;
  /** Review › Hide Ink. */
  hidden: boolean;
  /** Put the pen down. */
  putDown: () => void;
  layer: ReactNode;
}

/** Tool state, layer and replay of the Draw tab. */
export function useDocDraw(host: DocDrawHost): DocDraw {
  const { hub, enabled, revision } = host;
  const [state, setState] = useState<DocDrawState>({ ...INITIAL_DRAW, touch: true });
  const [ink, setInk] = useState<DocInkObject[]>([]);
  const [canvases, setCanvases] = useState<DocCanvas[]>([]);
  const [picks, setPicks] = useState<Picked>(NOTHING);
  const [hiddenOf, setHiddenOf] = useState<number | null>(null);
  const [replay, setReplay] = useState<{
    page: number;
    backdrop: PageDisplayList;
    objects: DocInkObject[];
  } | null>(null);
  const live = useRef(host);
  useLayoutEffect(() => {
    live.current = host;
  });
  /** A line just made by the automatic mode: the next stroke may be its arrowhead. */
  const lastLine = useRef<{ page: number; at: DocInkAt } | null>(null);
  const hidden = host.document !== null && hiddenOf === host.document;
  const active = enabled && state.tool !== 'select';
  const picked = useMemo(
    () => (active && state.tool === 'lasso' ? pickedInk(ink, picks) : []),
    [active, state.tool, ink, picks],
  );
  const pickedRef = useRef(picked);
  // Before the outlines show: a key pressed as soon as they do acts on what they are around.
  useLayoutEffect(() => {
    pickedRef.current = picked;
  });

  /** Take what a command says about the ink. */
  const take = useCallback((r: EditResult | null): EditResult | null => {
    const i = r?.ink;
    if (i?.objects) setInk(i.objects);
    if (i?.canvases) setCanvases(i.canvases);
    if (i) setHiddenOf(i.hidden ? live.current.document : null);
    if (r?.error === 'inkPlace' || r?.error === 'noInk') live.current.notify(`docDraw.${r.error}`);
    return r;
  }, []);

  // The eraser and the lasso need to know where the ink is, every tool where the canvases are.
  useEffect(() => {
    if (!active) return;
    let on = true;
    void live.current.read({ cmd: 'inkInfo' }).then((r) => {
      if (on) take(r);
    });
    return () => {
      on = false;
    };
  }, [active, revision, host.document, take]);

  const putDown = useCallback(() => {
    lastLine.current = null;
    setState((s) => (s.tool === 'select' ? s : { ...s, tool: 'select' }));
    setPicks(NOTHING);
  }, []);

  const pick = useCallback((objects: readonly DocInkObject[], ids: number[]) => {
    setPicks(pickInk(objects, ids));
    live.current.notify('drawTools.picked', { count: String(ids.length) });
  }, []);

  const exec = useCallback(
    async (id: string) => {
      const h = live.current;
      const ofPage = (r: EditResult | null) =>
        (r?.ink?.objects ?? []).filter((o) => o.page === live.current.page);
      switch (id) {
        case 'review.hideInk': {
          const now = take(await h.read({ cmd: 'inkInfo' }))?.ink?.hidden ?? false;
          take(await h.run({ cmd: 'hideInk', hidden: !now }));
          return;
        }
        case 'review.deleteInk':
          take(await h.run({ cmd: 'deleteInk' }));
          return;
        case 'draw.touch':
          setState((s) => ({ ...s, touch: !s.touch }));
          return;
        case 'draw.canvas': {
          // With the pen in hand: that shows where the canvas is.
          h.onTool();
          take(await h.run({ cmd: 'insertCanvas' }));
          setPicks(NOTHING);
          setState((s) => ({ ...s, tool: 'pen' }));
          return;
        }
        case 'draw.replay': {
          const r = take(await h.read({ cmd: 'inkInfo', backdrop: h.page }));
          const objects = ofPage(r);
          if (objects.length === 0 || !r?.ink?.backdrop) h.notify('docDraw.noInkOnPage');
          else setReplay({ page: h.page, backdrop: r.ink.backdrop, objects });
          return;
        }
        case 'draw.inkToShape': {
          const chosen = pickedRef.current;
          const from = chosen.length > 0 ? chosen : ofPage(take(await h.read({ cmd: 'inkInfo' })));
          if (from.length === 0) {
            h.notify('docDraw.noInkOnPage');
            return;
          }
          const r = take(await h.run({ cmd: 'inkToShapes', ...named(from) }));
          const c = r?.ink?.converted;
          if (!c) return;
          setPicks(NOTHING);
          if (c.shapes.length === 0) h.notify('drawTools.noShapes');
          else
            h.notify('drawTools.converted', {
              count: String(c.shapes.length),
              kept: String(c.kept),
            });
          return;
        }
        case 'draw.nextInk':
        case 'draw.selectAllInk': {
          h.onTool();
          setState((s) => ({ ...s, tool: 'lasso' }));
          const r = take(await h.read({ cmd: 'inkInfo' }));
          const here = ofPage(r);
          if (here.length === 0) {
            h.notify('docDraw.noInkOnPage');
            return;
          }
          const all = r?.ink?.objects ?? [];
          if (id === 'draw.selectAllInk') {
            pick(
              all,
              here.map((o) => o.id),
            );
            return;
          }
          const last = here.findIndex((o) => o.id === pickedRef.current[0]?.id);
          const next = here[(last + 1) % here.length];
          if (next) pick(all, [next.id]);
          return;
        }
        default:
          lastLine.current = null;
          if (id !== 'draw.select') h.onTool();
          setState((s) => ({ ...s, ...applyDrawCommand(s, id, { width: 0, height: 0 }) }));
          if (id !== 'draw.lasso') setPicks(NOTHING);
      }
    },
    [pick, take],
  );

  useEffect(() => {
    hub.set({
      enabled,
      document: host.document !== null,
      checked: (id) =>
        id === 'review.hideInk'
          ? hidden
          : id === 'draw.touch'
            ? state.touch
            : isDrawChecked(state, id),
      run: (id) =>
        void exec(id).then(() => {
          if (id.startsWith('draw.')) live.current.focus();
        }),
      putDown,
    });
  });
  useEffect(() => () => hub.set(null), [hub]);

  const move = useCallback(
    async (dx: number, dy: number) => {
      const objects = pickedRef.current;
      if (objects.length === 0) return;
      take(await live.current.run({ cmd: 'moveInk', ...named(objects), dx, dy }));
    },
    [take],
  );

  // Esc puts the pen down; the picked ink moves with the arrow keys and goes with Delete. Keys
  // of dialogs, panes and the ribbon stay theirs.
  useEffect(() => {
    if (!active || replay) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || e.defaultPrevented) return;
      const at = e.target instanceof Element ? e.target : null;
      const inPages =
        !at || at === document.body || live.current.views().some((v) => v.scroller.contains(at));
      if (!inPages) return;
      const step = e.altKey ? null : nudgeOf(e.key, e.ctrlKey || e.metaKey);
      if (e.key === 'Escape') putDown();
      else if (pickedRef.current.length === 0) return;
      else if (step) void move(step[0], step[1]);
      else if (e.key === 'Delete' || e.key === 'Backspace') {
        const gone = named(pickedRef.current);
        // The next key may come before the answer: other ink stands there by then.
        pickedRef.current = [];
        setPicks(NOTHING);
        void live.current.run({ cmd: 'deleteInk', ...gone }).then(take);
      } else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [active, replay, move, putDown, take]);

  /** A pen stroke: ink, or in the automatic mode the shape it looks like. */
  const stroke = useCallback(
    async (page: number, s: SlideInkStrokeIn, autoShape: boolean) => {
      const auto = autoShape && !s.highlighter;
      const line = auto && lastLine.current?.page === page ? lastLine.current.at : null;
      const r = take(
        await live.current.run({
          cmd: 'addInk',
          page,
          stroke: s,
          ...(auto ? { autoShape: true } : {}),
          ...(line ? { attachTo: line } : {}),
        }),
      );
      const made = r?.ink?.converted?.shapes[0];
      lastLine.current =
        made?.at && (made.kind === 'line' || made.kind === 'arrow') ? { page, at: made.at } : null;
    },
    [take],
  );

  const layer =
    enabled && (active || replay) ? (
      <DrawPages
        host={host}
        state={state}
        ink={ink}
        canvases={canvases}
        picked={picked}
        replay={replay}
        onReplayDone={() => setReplay(null)}
        onStroke={(page, s) => stroke(page, s, state.autoShape)}
        onErase={(page, points, radius, mode) =>
          void host.run({ cmd: 'eraseInk', page, points, radius, mode }).then(take)
        }
        onLasso={(page, path, add) => {
          const found = lassoPick(
            ink.filter((o) => o.page === page),
            path,
          );
          const kept = add ? picked.map((o) => o.id).filter((id) => !found.includes(id)) : [];
          pick(ink, [...kept, ...found]);
        }}
        onMove={(dx, dy) => void move(dx, dy)}
      />
    ) : null;

  return { state, hidden, putDown, layer };
}

interface DrawPagesProps {
  host: DocDrawHost;
  state: DocDrawState;
  ink: DocInkObject[];
  canvases: DocCanvas[];
  picked: DocInkObject[];
  replay: { page: number; backdrop: PageDisplayList; objects: DocInkObject[] } | null;
  onReplayDone: () => void;
  onStroke: (page: number, s: SlideInkStrokeIn) => Promise<void>;
  onErase: (
    page: number,
    points: [number, number][],
    radius: number,
    mode: 'stroke' | 'point',
  ) => void;
  onLasso: (page: number, path: [number, number][], add: boolean) => void;
  onMove: (dx: number, dy: number) => void;
}

/** A page with a layer over it. */
interface Sheet {
  key: string;
  page: number;
  el: HTMLElement;
  view: DocumentView;
}

/** The layer of every page in view (of both panes of a split window). */
function DrawPages(p: DrawPagesProps) {
  const { host, state, replay } = p;
  const { t, views, pages, zoom, revision } = host;
  const [sheets, setSheets] = useState<Sheet[]>([]);
  useEffect(() => {
    const all = views();
    const look = () => {
      const next = all.flatMap((view, v) => {
        const [first, last] = view.pagesInView;
        const out: Sheet[] = [];
        for (let page = first; page <= last; page++) {
          const el = view.pageElement(page);
          if (el) out.push({ key: `${v}:${page}`, page, el, view });
        }
        return out;
      });
      setSheets((old) =>
        old.length === next.length && old.every((s, i) => s.el === next[i]?.el) ? old : next,
      );
    };
    look();
    for (const v of all) v.scroller.addEventListener('scroll', look);
    window.addEventListener('resize', look);
    return () => {
      for (const v of all) v.scroller.removeEventListener('scroll', look);
      window.removeEventListener('resize', look);
    };
  }, [views, pages, zoom, revision]);

  return (
    <>
      {sheets.map((s) => {
        const size = pages[s.page];
        if (!size) return null;
        const width = size.width * s.view.pxPerPoint;
        const height = size.height * s.view.pxPerPoint;
        return createPortal(
          replay ? (
            replay.page === s.page ? (
              <div className={styles.sheet} style={{ width, height }}>
                <InkReplay
                  backdrop={replay.backdrop}
                  objects={replay.objects}
                  {...s.view.stores}
                  width={width}
                  onDone={p.onReplayDone}
                  labels={{
                    region: t('drawTools.replay'),
                    stop: t('drawTools.stopReplay'),
                    again: t('drawTools.replayAgain'),
                    progress: t('drawTools.replayProgress'),
                  }}
                />
              </div>
            ) : null
          ) : (
            <div className={styles.sheet} style={{ width, height }}>
              <PageDrawLayer {...p} page={s.page} size={size} state={state} />
            </div>
          ),
          s.el,
          s.key,
        );
      })}
    </>
  );
}

/** Frames after its command within which a new stroke is painted by the page itself. */
const PAINT_FRAMES = 3;

/** The layer of one page; a finished stroke stays on it until the page shows it. */
function PageDrawLayer({
  host: { t },
  state,
  ink,
  canvases,
  picked,
  page,
  size,
  onStroke,
  onErase,
  onLasso,
  onMove,
}: DrawPagesProps & { page: number; size: PageSize }) {
  const [wet, setWet] = useState<{ key: number; stroke: SlideInkStrokeIn }[]>([]);
  const serial = useRef(0);
  const here = useMemo(() => ink.filter((o) => o.page === page), [ink, page]);
  const chosen = useMemo(() => picked.filter((o) => o.page === page), [picked, page]);
  const draw = (stroke: SlideInkStrokeIn) => {
    const key = (serial.current += 1);
    setWet((w) => [...w, { key, stroke }]);
    void onStroke(page, stroke).finally(() => {
      let left = PAINT_FRAMES;
      const next = () => {
        left -= 1;
        if (left > 0) requestAnimationFrame(next);
        else setWet((w) => w.filter((x) => x.key !== key));
      };
      requestAnimationFrame(next);
    });
  };
  return (
    <>
      <svg
        className={`${styles.wet} ${wet.some((w) => w.stroke.highlighter) ? styles.multiply : ''}`}
        viewBox={`0 0 ${size.width} ${size.height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        {canvases
          .filter((c) => c.page === page)
          .map((c) => (
            <rect
              key={`canvas ${c.at.join(' ')}`}
              className={styles.canvas}
              x={c.rect[0]}
              y={c.rect[1]}
              width={c.rect[2]}
              height={c.rect[3]}
            />
          ))}
        {wet.map(({ key, stroke: s }) => (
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
        ink={here}
        picked={chosen}
        touch={state.touch}
        onStroke={draw}
        onErase={(points, radius, mode) => onErase(page, points, radius, mode)}
        onLasso={(path, add) => onLasso(page, path, add)}
        onMovePicked={chosen.length > 0 ? onMove : undefined}
        onRuler={() => undefined}
        labels={{
          layer: t('docDraw.layer', { page: page + 1 }),
          ruler: t('drawTools.ruler'),
          rulerAngle: t('drawTools.rulerAngle'),
        }}
      />
    </>
  );
}
