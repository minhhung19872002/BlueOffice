import { useTranslation } from '@blueoffice/i18n';
import type {
  HandleKind,
  SlideBox,
  SlideCommand,
  SlideCover,
  SlideEditResult,
  SlidePreview,
  SlideRect,
  SlideShapeBoxes,
  SlideShapeInfo,
  SlideTextEdit,
  SlideTransform,
} from '@blueoffice/platform';
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import type { SlideController } from './controller';
import { MathEditor } from './mathEditor';
import { HeldKeys, pressKey, type HeldKey } from './heldKeys';
import {
  boxHandles,
  constrainMove,
  drawnRect,
  fromEditorText,
  hitShape,
  inside,
  paragraphRange,
  snapTo,
  toEditorText,
  wordRange,
} from './editing';
import { nearestSite } from './editPoints';
import { insertsTab, moveByLine, typedChar } from './textKeys';
import { CoverMasks, coverMask } from './covers';
import { PlaceholderPrompts, type PromptInsert } from './prompts';
import shapeStyles from './shapeFormat.module.css';
import styles from './SlideEditor.module.css';
import { gridMove } from './viewTools';

/** Text being edited inside a shape. */
export interface TextEditing {
  id: number;
  text: string;
  rect: SlideBox;
  /** Font size in points (for the editor). */
  size: number;
  /** Slide point where editing started (caret goes there). */
  at?: { x: number; y: number };
  /** Table cell `[row, col]` whose text is edited (the rect is the cell's box). */
  cell?: [number, number];
  /** Initial text selection (UTF-16 offsets) when the engine placed the caret. */
  sel?: [number, number];
  /** Editing started from the keyboard on the selected shape (Enter, F2): all its text selected. */
  selectAll?: boolean;
  /** What was typed before the editor was there: added at the caret, else at the end. */
  insert?: string;
  /** Counts the openings: opened again, the text has a new caret place. */
  opening?: number;
}

/** Width of the band along a frame that takes the shape instead of its text, points. */
const EDGE = 3;

const sameCell = (a?: [number, number], b?: [number, number]) =>
  (!a && !b) || (!!a && !!b && a[0] === b[0] && a[1] === b[1]);

/** Is a slide point inside a (rotated) box? */
export function inBox(b: SlideBox, x: number, y: number, tol = 0): boolean {
  const a = (-b.rot * Math.PI) / 180;
  const dx = x - b.cx;
  const dy = y - b.cy;
  const lx = dx * Math.cos(a) - dy * Math.sin(a);
  const ly = dx * Math.sin(a) + dy * Math.cos(a);
  return Math.abs(lx) <= b.w / 2 + tol && Math.abs(ly) <= b.h / 2 + tol;
}

export interface SlideOverlayProps {
  /** Slide size in points. */
  slide: { width: number; height: number };
  /** The slide on screen: `edit` is still the one before until the engine has gone there. */
  index?: number;
  /** Displayed width in CSS pixels. */
  width: number;
  edit: SlideEditResult | null;
  preview: SlidePreview | null;
  controller: SlideController;
  editing: TextEditing | null;
  /** `sel`: where the caret is, when the engine has placed it already. */
  onStartEdit: (
    shape: SlideShapeInfo,
    at?: { x: number; y: number },
    sel?: [number, number],
  ) => void;
  /** Double-click on an embedded / linked object (CORE-EMBED-001). */
  onActivateObject?: () => void;
  /** A click on an equation (a point of the slide), a double click or a key on its box. */
  onEditEquation?: (id: number, at?: { x: number; y: number }) => Promise<boolean> | void;
  /** A key took the caret out of an equation (the engine's answer). */
  onLeaveEquation?: (r: SlideEditResult) => void;
  /** A plain click selected shapes (the engine's answer and the point, slide points). */
  onClicked?: (r: SlideEditResult, at: { x: number; y: number }) => void;
  /** Leave text editing (Escape, click outside the shape). */
  /** A press is on its way to the engine: the keys typed meanwhile belong to what it hits. */
  onPress?: (on: boolean) => void;
  onExitEdit: () => void;
  /** Keyboard shortcut inside the text (Ctrl+B, …); true when handled. */
  onTextShortcut?: (e: KeyboardEvent) => boolean;
  /** Ctrl+Enter in the edited text: the next text placeholder, or a new slide. */
  onNextPlaceholder?: () => void;
  /** What lies over the empty placeholders. */
  covers?: readonly SlideCover[];
  /** Input language of the keyboard, when known. */
  inputLanguage?: () => string | undefined;
  /** A button of an empty placeholder (picture, chart, table). */
  onPromptInsert?: (what: PromptInsert, placeholder: number, button: DOMRect) => void;
  /** Mouse-up after selecting text in the edited shape (viewport point; mini toolbar). */
  onTextSelectEnd?: (at: { x: number; y: number }) => void;
  label: string;
  editorLabel: string;
  /** Tooltips of adjust handles and connector ends. */
  adjustLabel?: string;
  connectorLabel?: string;
  /** Start editing the text of a table cell (result of `cellTextHit` / `cellNext`). */
  onStartCellEdit?: (te: SlideTextEdit) => void;
  /** Collaborators' selected objects on this slide (live collaboration). */
  peers?: { clientId: number; name: string; color: string; rect: SlideBox; label: string }[];
  /**
   * Drawing a new object (Insert › Shapes / Text box): a click puts it at its default size,
   * a drag at the dragged size; `onDraw` gets its box (slide points).
   */
  drawing?: 'shape' | 'text' | null;
  onDraw?: (rect: SlideRect) => void;
  /** The format painter is loaded: a click on a shape (or a text selection) applies it. */
  painting?: boolean;
  onPaint?: () => void;
  /** Gridlines shown every `step` points; drawn objects snap to them. */
  grid?: { show: boolean; step: number; snap?: boolean; smart?: boolean } | null;
  /** Drawing guides (vertical lines at `x`, horizontal at `y`, slide points); draggable. */
  guides?: { x: number[]; y: number[] } | null;
  /** A guide was dragged (`to` null: dragged off the slide, removed). */
  onGuideMove?: (axis: 'x' | 'y', index: number, to: number | null) => void;
  /** Labels of a guide's position while it is dragged. */
  guideLabel?: (points: number) => string;
}

interface Drag {
  mode: 'move' | 'resize' | 'rotate' | 'marquee' | 'adjust' | 'cxnEnd' | 'cells' | 'draw' | 'guide';
  /** Guide being dragged: axis and index. */
  guide?: ['x' | 'y', number];
  handle?: HandleKind;
  /** Adjust handle index / connector end. */
  index?: number;
  sx: number;
  sy: number;
  started: boolean;
  ready: boolean;
  last: SlideTransform | null;
  /** Ctrl was down on a selected shape: a click without a drag takes it out of the selection. */
  toggle?: { x: number; y: number };
}

/** Snap tolerance and handle size in CSS pixels. */
const SNAP_PX = 6;
const HANDLE_PX = 9;
const DRAG_THRESHOLD_PX = 3;
/** Snap distance of a connector end to a connection site, CSS pixels. */
const SITE_PX = 12;

function boxRect(b: SlideBox, className: string | undefined, key?: string | number, extra = {}) {
  return (
    <rect
      key={key}
      className={className}
      x={b.cx - b.w / 2}
      y={b.cy - b.h / 2}
      width={Math.max(b.w, 0)}
      height={Math.max(b.h, 0)}
      transform={b.rot ? `rotate(${b.rot} ${b.cx} ${b.cy})` : undefined}
      vectorEffect="non-scaling-stroke"
      {...extra}
    />
  );
}

/**
 * A box with nothing but an equation has no text to put a caret in; in a placeholder text can
 * be written around it.
 */
export const onlyEquation = (s: SlideShapeInfo) =>
  !!s.equation && s.kind !== 'table' && !s.placeholder && !s.text?.trim();

/**
 * Selection layer over the main slide canvas: outlines, resize/rotation
 * handles, drag previews with smart-guide lines and the text editor. All
 * geometry comes from the engine (slide points); the SVG viewBox is the slide.
 */
export function SlideOverlay({
  slide,
  index,
  width,
  edit,
  preview,
  controller,
  editing,
  onStartEdit,
  onActivateObject,
  onEditEquation,
  onLeaveEquation,
  onClicked,
  onPress,
  onExitEdit,
  onTextShortcut,
  onNextPlaceholder,
  covers,
  inputLanguage,
  onPromptInsert,
  onTextSelectEnd,
  label,
  editorLabel,
  adjustLabel = '',
  connectorLabel = '',
  onStartCellEdit,
  peers = [],
  drawing = null,
  onDraw,
  painting = false,
  onPaint,
  grid = null,
  guides = null,
  onGuideMove,
  guideLabel,
}: SlideOverlayProps) {
  const { t } = useTranslation();
  const svgRef = useRef<SVGSVGElement>(null);
  const drag = useRef<Drag | null>(null);
  const textDrag = useRef<{
    busy: boolean;
    pending: { x: number; y: number } | null;
    /** Where the button went down. */
    from: { x: number; y: number };
  } | null>(null);
  const [hitSeq, setHitSeq] = useState(0);
  // Text editing that started while a click was still on its way (double-click).
  const editingNow = useRef(false);
  /** The press still waiting for the engine; `double`: a double-click came meanwhile. */
  const pressing = useRef<{ double: (() => void) | null } | null>(null);
  /** Counts the presses: a word chosen by a double-click does not replace a later caret. */
  const presses = useRef(0);
  /** The press that opened a text (its number): the text's editor may not be drawn yet. */
  const opened = useRef(-1);
  /** A double-click on that text before its editor was drawn: the word there is chosen then. */
  const wordAt = useRef<{ x: number; y: number } | null>(null);
  // Caret placements by the pointer still with the engine: what is typed meanwhile waits for them.
  const [held] = useState(() => new HeldKeys());
  const placed = () => {
    held.answered();
    setHitSeq((n) => n + 1);
  };
  // Bumped by a double-click: clicks still in flight from it are dropped.
  const gesture = useRef(0);
  useEffect(() => {
    editingNow.current = !!editing;
  }, [editing]);
  // The slide goes away with a press unanswered: the keys do not wait for it.
  const pressEnds = useRef(onPress);
  useEffect(() => {
    pressEnds.current = onPress;
  }, [onPress]);
  useEffect(
    () => () => {
      if (pressing.current) pressEnds.current?.(false);
      pressing.current = null;
    },
    [],
  );
  // Live drags of adjust handles / connector ends: one command in flight, latest wins.
  const live = useRef<{ busy: boolean; pending: SlideCommand | null; active: boolean }>({
    busy: false,
    pending: null,
    active: false,
  });
  const runLive = (cmd: SlideCommand) => {
    const l = live.current;
    if (l.busy) {
      l.pending = cmd;
      return;
    }
    l.busy = true;
    void controller.run(cmd).then(() => {
      l.busy = false;
      const next = l.pending;
      l.pending = null;
      if (next) runLive(next);
    });
  };
  const [marquee, setMarquee] = useState<{ x: number; y: number; w: number; h: number } | null>(
    null,
  );
  // Connection site a dragged connector end will snap to (CORE-SHAPE-001).
  const [snapSite, setSnapSite] = useState<[number, number] | null>(null);
  // The boxes of the slide's shapes as a click hits them (`shapeBoxes`): a click is hit-tested
  // here and its selection drawn at once, the engine's own click confirms it.
  const hitBoxes = useRef<{ slide: number; boxes: SlideShapeBoxes } | null>(null);
  const boxesAsked = useRef(false);
  // What is known of the slide before says nothing about a click on this one.
  const arrived = index === undefined || edit?.slide === index;
  const knownBoxes = () =>
    arrived && hitBoxes.current?.slide === edit?.slide ? hitBoxes.current?.boxes : undefined;
  const ensureBoxes = () => {
    if (hitBoxes.current || boxesAsked.current || !edit) return;
    boxesAsked.current = true;
    void controller.query({ cmd: 'shapeBoxes' }).then((r) => {
      boxesAsked.current = false;
      if (r?.shapeBoxes) hitBoxes.current = { slide: r.slide, boxes: r.shapeBoxes };
    });
  };
  // Any change of the slide makes the boxes stale.
  useEffect(() => {
    if (!edit) return;
    const h = hitBoxes.current;
    if (h && (h.slide !== edit.slide || edit.dirty.length > 0 || edit.slidesChanged)) {
      hitBoxes.current = null;
    }
  }, [edit]);
  // The selection as drawn before the engine answered a click.
  const [opt, setOpt] = useState<{ ids: number[]; boxes: SlideBox[]; upright?: boolean } | null>(
    null,
  );
  // The box being drawn (Insert › Shapes / Text box).
  const [drawBox, setDrawBox] = useState<SlideRect | null>(null);
  // Position of the guide being dragged.
  const [guideAt, setGuideAt] = useState<{ axis: 'x' | 'y'; index: number; pos: number } | null>(
    null,
  );
  const table = edit?.table;
  const tableFrame = table && edit?.selection.find((s) => s.id === table.id)?.rect;
  const textEdit: SlideTextEdit | null =
    editing && edit?.textEdit?.id === editing.id && sameCell(edit.textEdit.cell, editing.cell)
      ? edit.textEdit
      : null;
  /** Edit the text of the table cell at a slide point, or the equation there. */
  const editCellAt = (x: number, y: number) => {
    onPress?.(true);
    void controller.run({ cmd: 'cellTextHit', x, y }).then(async (r) => {
      const te = r?.textEdit;
      const equation = te?.cell && r?.selection.some((s) => s.id === te.id && s.equation);
      const went = equation && (await onEditEquation?.(te.id, { x, y }));
      if (te?.cell && !went) onStartCellEdit?.(te);
      onPress?.(false);
    });
  };
  const scale = slide.width > 0 ? width / slide.width : 1;
  const height = slide.height * scale;

  const toPt = (e: { clientX: number; clientY: number }) => {
    const r = svgRef.current?.getBoundingClientRect();
    if (!r || r.width === 0 || r.height === 0) return { x: 0, y: 0 };
    return {
      x: ((e.clientX - r.left) / r.width) * slide.width,
      y: ((e.clientY - r.top) / r.height) * slide.height,
    };
  };

  /** Smart guides: on unless turned off, or while Alt is held. */
  const guided = (e: { altKey: boolean }) => !e.altKey && grid?.smart !== false;

  /** A drawn point snapped to the grid (snap to grid is on by default, as in the reference). */
  const snapped = (q: { x: number; y: number }) => {
    if (grid?.snap === false) return q;
    const step = grid?.step ?? 6;
    return { x: snapTo(q.x, step, step / 2), y: snapTo(q.y, step, step / 2) };
  };

  const transformOf = (
    d: Drag,
    x: number,
    y: number,
    { shiftKey: shift, ctrlKey, metaKey, altKey }: ReactPointerEvent,
  ): SlideTransform => {
    if (d.mode === 'rotate') return { kind: 'rotate', x, y, step: shift };
    if (d.mode === 'resize') {
      const single = edit?.selection.length === 1 ? edit.selection[0] : undefined;
      return {
        // Ctrl keeps the centre in place.
        kind: ctrlKey || metaKey ? 'resizeCenter' : 'resize',
        handle: d.handle ?? 'se',
        dx: x - d.sx,
        dy: y - d.sy,
        keepAspect: shift !== (single?.lockAspect ?? false),
      };
    }
    // Shift keeps the move on one axis.
    const by = constrainMove(x - d.sx, y - d.sy, shift);
    const b = edit?.bounds;
    if (!b || !grid || grid.snap === false || altKey) return { kind: 'move', ...by };
    // The top left corner lands on the grid.
    return { kind: 'move', ...gridMove({ x: b.cx - b.w / 2, y: b.cy - b.h / 2 }, by, grid.step) };
  };

  /** Ctrl+drag: a copy of the selection lands at the drop point, as one undo step. */
  const dropCopy = async (t: SlideTransform, snap: boolean) => {
    if (t.kind !== 'move') return;
    const since = (await controller.run({ cmd: 'historyLen' }))?.history;
    const before = edit?.selection[0]?.rect;
    const dup = await controller.run({ cmd: 'duplicate' });
    const after = dup?.selection[0]?.rect;
    if (!dup || dup.error || !before || !after) return;
    // The copy was placed a little off the original: move it by what is left.
    await controller.run({
      cmd: 'transform',
      transform: {
        kind: 'move',
        dx: t.dx - (after.cx - before.cx),
        dy: t.dy - (after.cy - before.cy),
      },
      snap,
      tolerance: SNAP_PX / scale,
    });
    if (since !== undefined) await controller.run({ cmd: 'mergeHistory', since });
  };

  /** Caret to a slide point of the edited shape; coalesced while dragging. */
  const hitText = (x: number, y: number, extend: boolean) => {
    const td = textDrag.current;
    if (td?.busy) {
      td.pending = { x, y };
      return;
    }
    if (td) td.busy = true;
    held.wait();
    void controller.run({ cmd: 'textHit', x, y, extend }).then(() => {
      placed();
      const t = textDrag.current;
      if (!t) return;
      t.busy = false;
      const next = t.pending;
      t.pending = null;
      if (next) hitText(next.x, next.y, true);
    });
  };

  useEffect(() => {
    // The press that opened the text goes on as a selection of its text.
    const td = textDrag.current;
    if (!editing || !td?.busy) return;
    td.busy = false;
    const next = td.pending;
    td.pending = null;
    if (next) hitText(next.x, next.y, true);
    // `hitText` only sends commands.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing]);

  const onPointerDown = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    const inMath = !editing && !drawing && !painting && onEditEquation ? edit?.math : undefined;
    if (inMath && inside(inMath.zone, toPt(e).x, toPt(e).y, -EDGE)) {
      // Another place in the equation with the caret.
      e.preventDefault();
      void onEditEquation?.(inMath.id, toPt(e));
      return;
    }
    // Keyboard focus to the slide (shortcuts act on shapes, not on the slide panel).
    if (!editing) (svgRef.current?.closest('[tabindex]') as HTMLElement | null)?.focus();
    const p = toPt(e);
    presses.current += 1;
    if (editing) {
      const grip = (e.target as Element).closest('[data-handle],[data-adjust]');
      const mine = editing.cell
        ? inBox(editing.rect, p.x, p.y, 2 / scale)
        : inside(textEdit?.rect ?? editing.rect, p.x, p.y, EDGE);
      if (!grip && mine) {
        e.preventDefault();
        svgRef.current?.setPointerCapture?.(e.pointerId);
        textDrag.current = { busy: false, pending: null, from: p };
        const shift = e.shiftKey;
        if (
          onEditEquation &&
          !shift &&
          edit?.selection.some((s) => s.id === editing.id && s.equation)
        ) {
          // On an equation in the text: the caret goes into it.
          void Promise.resolve(onEditEquation(editing.id, p)).then((went) => {
            if (!went) hitText(p.x, p.y, false);
          });
          return;
        }
        hitText(p.x, p.y, shift);
        return;
      }
      if (!grip && editing.cell && tableFrame && inBox(tableFrame, p.x, p.y)) {
        // Another cell of the same table.
        e.preventDefault();
        svgRef.current?.setPointerCapture?.(e.pointerId);
        textDrag.current = { busy: true, pending: null, from: p };
        editCellAt(p.x, p.y);
        return;
      }
      // Anywhere else the text is left and the press does what it always does there.
      onExitEdit();
      editingNow.current = false;
      held.clear();
    }
    e.preventDefault();
    svgRef.current?.setPointerCapture?.(e.pointerId);
    if (drawing) {
      // Insert › Shapes / Text box: a click or a drag on the slide places the new object.
      drag.current = { mode: 'draw', sx: p.x, sy: p.y, started: false, ready: true, last: null };
      return;
    }
    const guideEl = (e.target as Element).getAttribute('data-guide');
    if (guideEl) {
      const [axis, i] = guideEl.split(':') as ['x' | 'y', string];
      drag.current = {
        mode: 'guide',
        guide: [axis, Number(i)],
        sx: p.x,
        sy: p.y,
        started: false,
        ready: true,
        last: null,
      };
      return;
    }
    // Table editing: cells are selected with the pointer, Shift/drag extends.
    if (table && tableFrame) {
      if (inBox(tableFrame, p.x, p.y)) {
        drag.current = { mode: 'cells', sx: p.x, sy: p.y, started: false, ready: true, last: null };
        void controller.run({ cmd: 'tableHit', x: p.x, y: p.y, extend: e.shiftKey });
        return;
      }
      void controller.run({ cmd: 'tableExit' });
    }
    const target = e.target as Element;
    const adj = target.getAttribute('data-adjust');
    const cxn = target.getAttribute('data-cxn-end');
    if (adj !== null || cxn !== null) {
      drag.current = {
        mode: adj !== null ? 'adjust' : 'cxnEnd',
        index: Number(adj ?? cxn),
        sx: p.x,
        sy: p.y,
        started: false,
        ready: true,
        last: null,
      };
      live.current.active = true;
      return;
    }
    const handle = target.getAttribute('data-handle') as HandleKind | null;
    if (handle) {
      drag.current = {
        mode: handle === 'rot' ? 'rotate' : 'resize',
        handle,
        sx: p.x,
        sy: p.y,
        started: false,
        ready: true,
        last: null,
      };
      return;
    }
    const d: Drag = { mode: 'move', sx: p.x, sy: p.y, started: false, ready: false, last: null };
    drag.current = d;
    // Shift or Ctrl + click adds to / takes from the selection.
    const ctrl = e.ctrlKey || e.metaKey;
    const extend = e.shiftKey || ctrl;
    const g = gesture.current;
    // As drawn: the engine may not have answered the click before this one.
    const selectedIds = new Set(
      opt?.ids ?? (arrived ? (edit?.selection ?? []) : []).map((x) => x.id),
    );
    const known = knownBoxes();
    // What is typed from here on is for what this press hits.
    const waits = !extend && !painting;
    const own: { double: (() => void) | null } = { double: null };
    const settled = () => {
      // A newer press answers for the keys and the double-click.
      if (!waits || pressing.current !== own) return;
      pressing.current = null;
      own.double?.();
      onPress?.(false);
    };
    const before = pressing.current;
    pressing.current = waits ? own : null;
    if (waits) onPress?.(true);
    // This press only adds to the selection: nobody else answers for the keys any more.
    else if (before) void controller.idle().then(() => !pressing.current && onPress?.(false));
    const press = (known: SlideShapeBoxes) => {
      // The hit test runs here: the selection is drawn on this mouse-down, the engine's
      // answer confirms it a moment later.
      const met = hitShape(known, p.x, p.y);
      const hit = met?.id ?? null;
      const boxOf = (id: number) => known.shapes.find((x) => x.id === id)?.rect;
      if (hit === null) {
        // Empty space: nothing selected (unless extending); a drag draws a selection box.
        d.mode = 'marquee';
        d.ready = true;
        if (!extend) {
          setOpt({ ids: [], boxes: [] });
          void controller.run({ cmd: 'select', ids: [] }).then(() => {
            setOpt(null);
            settled();
          });
        }
        return;
      }
      const upright = known.shapes.some((x) => x.id === hit && x.upright);
      const only = boxOf(hit);
      if (met?.text && !extend && !painting && only) {
        // On the text of a shape: the caret goes there, a drag selects its text.
        if (drag.current === d) {
          drag.current = null;
          textDrag.current = { busy: true, pending: null, from: p };
        }
        setOpt({ ids: [hit], boxes: [only], upright });
        void (async () => {
          const r = await controller.run({ cmd: 'select', ids: [hit] });
          setOpt(null);
          const one = r?.selection.length === 1 ? r.selection[0] : undefined;
          const opens = one?.editableText && !(onEditEquation && onlyEquation(one));
          if (one?.id === hit && opens && pressing.current === own) {
            // Also when the press before this one opened the text meanwhile: selecting the shape
            // has closed it again.
            // Where the caret goes is known before the editor opens: keys typed at once land there.
            let sel: [number, number] | undefined;
            if (one.text) {
              await controller.run({ cmd: 'textSelect', id: hit, start: 0, end: 0 });
              const at = await controller.run({ cmd: 'textHit', x: p.x, y: p.y });
              if (at && at.slide !== r?.slide) {
                // Another slide was made or shown meanwhile: the text stays closed.
                textDrag.current = null;
                settled();
                return;
              }
              const te = at?.textEdit;
              if (te) sel = own.double ? wordRange(te.text, te.start) : [te.start, te.end];
              // A second press came meanwhile and closed the text again: it opens it.
              if (pressing.current !== own) return;
            }
            own.double = null;
            opened.current = presses.current;
            onStartEdit(one, undefined, sel);
          } else {
            if (pressing.current === own) textDrag.current = null;
            // On an equation: the caret goes into it.
            if (one?.id === hit && onEditEquation && onlyEquation(one)) onEditEquation(one.id, p);
          }
          settled();
        })();
        return;
      }
      if (ctrl && selectedIds.has(hit)) {
        // Ctrl on a selected shape: a drag copies the selection, a plain click takes it out.
        d.toggle = { x: p.x, y: p.y };
        d.ready = true;
        return;
      }
      let ids = [...selectedIds];
      if (!extend) {
        if (!selectedIds.has(hit)) ids = [hit];
      } else if (selectedIds.has(hit)) {
        ids = ids.filter((id) => id !== hit);
      } else {
        ids.push(hit);
      }
      const shown = ids.map((id) => boxOf(id) ?? edit?.selection.find((x) => x.id === id)?.rect);
      if (shown.every((b): b is SlideBox => !!b)) setOpt({ ids, boxes: shown, upright });
      // Shift+click only changes the selection; a plain or Ctrl press may start a drag.
      d.ready = !(extend && !ctrl);
      void controller.run({ cmd: 'select', ids }).then((r) => {
        setOpt(null);
        if (drag.current === d && (!r || r.selection.length === 0)) drag.current = null;
        if (r && painting && !extend) onPaint?.();
        if (r && !extend) onClicked?.(r, p);
        const one = r?.selection.length === 1 ? r.selection[0] : undefined;
        if (one?.kind === 'table' && !extend && !painting && inside(one.rect, p.x, p.y, EDGE)) {
          // Inside a table: the caret goes into the cell; the edge moves the table.
          if (drag.current === d) {
            drag.current = null;
            textDrag.current = { busy: true, pending: null, from: p };
          }
          if (pressing.current === own) pressing.current = null;
          editCellAt(p.x, p.y);
        } else settled();
      });
    };
    if (known) {
      press(known);
      return;
    }
    /** An engine without boxes: its own hit test. */
    const askEngine = () =>
      void controller
        .run({ cmd: 'hitTest', x: p.x, y: p.y })
        .then((h) => {
          if (editingNow.current || gesture.current !== g) return null;
          if (ctrl && h?.hits?.some((id) => selectedIds.has(id))) {
            // Ctrl on a selected shape: a drag copies the selection, a plain click toggles it
            // (the button may be up again already).
            if (drag.current !== d) return controller.run({ cmd: 'click', x: p.x, y: p.y, extend });
            d.toggle = { x: p.x, y: p.y };
            return h;
          }
          // Empty space: a drag draws a selection box (marquee).
          if (h?.hits && h.hits.length === 0) {
            if (!extend) void controller.run({ cmd: 'select', ids: [] });
            if (drag.current === d) {
              d.mode = 'marquee';
              d.ready = true;
            }
            return null;
          }
          return controller.run({ cmd: 'click', x: p.x, y: p.y, extend });
        })
        .then((r) => {
          if (r && painting && !extend && r.selection.length > 0) onPaint?.();
          if (r && !extend && 'selection' in r && r.selection.length > 0) onClicked?.(r, p);
          settled();
          if (drag.current !== d || d.mode === 'marquee') return;
          if (!r || (extend && !ctrl) || r.selection.length === 0) drag.current = null;
          else d.ready = true;
        });
    // Not asked for yet (the slide has just changed): the boxes first.
    void controller.query({ cmd: 'shapeBoxes' }).then((r) => {
      if (editingNow.current || gesture.current !== g) {
        settled();
        return;
      }
      if (!r?.shapeBoxes) {
        askEngine();
        return;
      }
      hitBoxes.current = { slide: r.slide, boxes: r.shapeBoxes };
      press(r.shapeBoxes);
    });
  };

  const onPointerMove = (e: ReactPointerEvent<SVGSVGElement>) => {
    ensureBoxes();
    if (textDrag.current) {
      const p = toPt(e);
      const from = textDrag.current.from;
      if (editing?.cell && tableFrame && !inBox(editing.rect, p.x, p.y)) {
        if (!inBox(tableFrame, p.x, p.y)) return;
        // Dragged out of the cell: the cells are selected instead of the text.
        textDrag.current = null;
        onExitEdit();
        drag.current = {
          mode: 'cells',
          sx: from.x,
          sy: from.y,
          started: true,
          ready: true,
          last: null,
        };
        void controller.run({ cmd: 'tableHit', x: from.x, y: from.y });
        runLive({ cmd: 'tableHit', x: p.x, y: p.y, extend: true });
        return;
      }
      hitText(p.x, p.y, true);
      return;
    }
    if (!drag.current && svgRef.current) {
      // The I-beam where a click goes into a text, the move pointer where it takes a shape.
      const p = toPt(e);
      const boxes = knownBoxes();
      const own = editing && inside(textEdit?.rect ?? editing.rect, p.x, p.y, EDGE);
      const met = boxes && !drawing && !painting ? hitShape(boxes, p.x, p.y) : null;
      svgRef.current.style.cursor = own || met?.text ? 'text' : met ? 'move' : '';
    }
    if (editing) return;
    const d = drag.current;
    if (!d || !d.ready) return;
    const p = toPt(e);
    if (!d.started && Math.hypot(p.x - d.sx, p.y - d.sy) * (scale || 1) < DRAG_THRESHOLD_PX) {
      return;
    }
    d.started = true;
    if (d.mode === 'draw') {
      setDrawBox(
        drawnRect(snapped({ x: d.sx, y: d.sy }), snapped(p), {
          square: e.shiftKey,
          text: drawing === 'text',
        }),
      );
      return;
    }
    if (d.mode === 'guide') {
      const [axis, index] = d.guide ?? ['x', 0];
      const pos = axis === 'x' ? p.x : p.y;
      setGuideAt({ axis, index, pos: Math.round(pos * 2) / 2 });
      return;
    }
    if (d.mode === 'cells') {
      runLive({ cmd: 'tableHit', x: p.x, y: p.y, extend: true });
      return;
    }
    if (d.mode === 'adjust') {
      runLive({ cmd: 'adjust', index: d.index ?? 0, x: p.x, y: p.y, merge: true });
      return;
    }
    if (d.mode === 'cxnEnd') {
      setSnapSite(nearestSite(edit?.sites ?? [], p.x, p.y, SITE_PX / (scale || 1)));
      runLive({
        cmd: 'connectorEnd',
        end: d.index === 1 ? 1 : 0,
        x: p.x,
        y: p.y,
        merge: true,
        tolerance: SITE_PX / (scale || 1),
      });
      return;
    }
    if (d.mode === 'marquee') {
      setMarquee({
        x: Math.min(d.sx, p.x),
        y: Math.min(d.sy, p.y),
        w: Math.abs(p.x - d.sx),
        h: Math.abs(p.y - d.sy),
      });
      return;
    }
    d.last = transformOf(d, p.x, p.y, e);
    controller.preview(d.last, guided(e), SNAP_PX / scale);
  };

  const onPointerUp = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (textDrag.current) {
      textDrag.current = null;
      svgRef.current?.releasePointerCapture?.(e.pointerId);
      // The format painter goes onto the text just selected.
      if (painting) onPaint?.();
      else onTextSelectEnd?.({ x: e.clientX, y: e.clientY });
      return;
    }
    const d = drag.current;
    drag.current = null;
    svgRef.current?.releasePointerCapture?.(e.pointerId);
    live.current.active = false;
    setSnapSite(null);
    if (d && !d.started && d.toggle) {
      void controller.run({ cmd: 'click', x: d.toggle.x, y: d.toggle.y, extend: true });
      return;
    }
    if (d?.mode === 'draw') {
      const p = toPt(e);
      setDrawBox(null);
      const a = snapped({ x: d.sx, y: d.sy });
      onDraw?.(
        drawnRect(a, d.started ? snapped(p) : null, {
          square: e.shiftKey,
          text: drawing === 'text',
        }),
      );
      return;
    }
    if (d?.mode === 'guide' && d.guide) {
      const p = toPt(e);
      setGuideAt(null);
      if (!d.started) return;
      const [axis, i] = d.guide;
      const pos = axis === 'x' ? p.x : p.y;
      const max = axis === 'x' ? slide.width : slide.height;
      // Dragged off the slide: the guide is removed.
      onGuideMove?.(axis, i, pos < 0 || pos > max ? null : Math.round(pos * 2) / 2);
      return;
    }
    if (d?.mode === 'cells' && !d.started && !e.shiftKey) {
      // A click in a table: the caret goes into the cell.
      editCellAt(d.sx, d.sy);
      return;
    }
    if (!d?.started || d.mode === 'cells') return;
    const p = toPt(e);
    if (d.mode === 'adjust') {
      runLive({ cmd: 'adjust', index: d.index ?? 0, x: p.x, y: p.y, merge: true });
      return;
    }
    if (d.mode === 'cxnEnd') {
      runLive({
        cmd: 'connectorEnd',
        end: d.index === 1 ? 1 : 0,
        x: p.x,
        y: p.y,
        merge: true,
        tolerance: SITE_PX / (scale || 1),
      });
      return;
    }
    if (d.mode === 'marquee') {
      setMarquee(null);
      const rect = {
        x: Math.min(d.sx, p.x),
        y: Math.min(d.sy, p.y),
        w: Math.abs(p.x - d.sx),
        h: Math.abs(p.y - d.sy),
      };
      void controller.run({ cmd: 'selectRect', rect, extend: e.shiftKey });
      return;
    }
    const t = d.ready ? transformOf(d, p.x, p.y, e) : d.last;
    controller.cancelPreview();
    if (t && d.mode === 'move' && (e.ctrlKey || e.metaKey)) {
      void dropCopy(t, guided(e));
    } else if (t) {
      void controller.run({
        cmd: 'transform',
        transform: t,
        snap: guided(e),
        tolerance: SNAP_PX / scale,
      });
    }
  };

  /** In the edited text: a double-click selects the word, a triple-click the paragraph. */
  const selectAround = (p: { x: number; y: number }, paragraph: boolean) => {
    if (!editing || !inBox(editing.rect, p.x, p.y, 2 / scale)) return;
    const press = presses.current;
    held.wait();
    void controller
      .run({ cmd: 'textHit', x: p.x, y: p.y })
      .then((r) => {
        const te = r?.textEdit;
        if (!te || presses.current !== press) return null;
        const [start, end] = (paragraph ? paragraphRange : wordRange)(te.text, te.start);
        if (start === end) return null;
        return controller.run({ cmd: 'textSelect', id: te.id, start, end, cell: te.cell });
      })
      .then(placed);
  };
  useEffect(() => {
    // `wordAt`: the editor of a text opened by this double-click is here now.
    const p = wordAt.current;
    wordAt.current = null;
    if (editing && p) selectAround(p, false);
    if (!editing) held.clear();
    // `selectAround` only sends commands.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing]);

  /** Opens what is selected, as a double-click at `p` does. */
  const openSelected = (p: { x: number; y: number }) => {
    const sel = (controller.last ?? edit)?.selection ?? [];
    const one = sel.length === 1 ? sel[0] : undefined;
    if (!one) return;
    if (one.kind === 'table') {
      // Double-click a cell: edit its text on the canvas, caret at the point.
      editCellAt(p.x, p.y);
      return;
    }
    if (one.kind === 'object') {
      onActivateObject?.();
      return;
    }
    if (onEditEquation && onlyEquation(one)) {
      onEditEquation(one.id, p);
      return;
    }
    if (one.kind === 'group') {
      void controller.run({ cmd: 'click', x: p.x, y: p.y, deep: true });
    } else if (one.editableText || one.kind === 'smartart') {
      // A diagram: the node under the pointer is edited in place, else its text pane opens.
      onStartEdit(one, p);
    }
  };

  const onDoubleClick = (e: ReactMouseEvent<SVGSVGElement>) => {
    // Two fast Shift / Ctrl clicks: each has added to or taken from the selection.
    if (!editing && (e.shiftKey || e.ctrlKey || e.metaKey)) return;
    const p = toPt(e);
    if (pressing.current) {
      // The engine has not answered the press yet: what it selects is what is opened.
      pressing.current.double = () => openSelected(p);
      return;
    }
    if (editing) {
      selectAround(p, false);
      return;
    }
    if (opened.current === presses.current) {
      wordAt.current = p;
      return;
    }
    gesture.current += 1;
    openSelected(p);
  };

  const hs = HANDLE_PX / scale;
  const optBox = opt?.boxes.length === 1 ? opt.boxes[0] : undefined;
  const showHandles = !preview && !table && (opt ? !!optBox : !!edit?.bounds);
  // Before the engine answered a click: the handles of the box drawn here.
  const handles = opt ? (optBox ? boxHandles(optBox, opt.upright) : []) : (edit?.handles ?? []);
  const math = editing || preview || opt ? undefined : edit?.math;
  const caret = textEdit?.caret ?? math?.caret;
  const rotHandle = handles.find((h) => h.kind === 'rot');
  const topCenter = handles.find((h) => h.kind === 'n');

  return (
    <div className={styles.overlay} style={{ width, height }}>
      <svg
        ref={svgRef}
        className={styles.overlaySvg}
        data-testid="slide-overlay"
        data-drawing={drawing ?? undefined}
        data-painting={painting ? 'true' : undefined}
        role="application"
        aria-label={label}
        width={width}
        height={height}
        viewBox={`0 0 ${slide.width} ${slide.height}`}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => {
          drag.current = null;
          setMarquee(null);
          controller.cancelPreview();
        }}
        onDoubleClick={onDoubleClick}
        onClick={(e) => {
          if (e.detail === 3) selectAround(toPt(e), true);
        }}
      >
        {grid?.show && (
          <GridLines width={slide.width} height={slide.height} step={grid.step * 12} />
        )}
        {guides &&
          [
            ...guides.x.map((v, i) => ['x', i, v] as const),
            ...guides.y.map((v, i) => ['y', i, v] as const),
          ].map(([axis, i, v]) => {
            const moving = guideAt?.axis === axis && guideAt.index === i;
            const pos = moving ? guideAt.pos : v;
            return (
              <g key={`guide-${axis}${i}`}>
                <line
                  className={styles.staticGuide}
                  data-testid="static-guide"
                  data-axis={axis}
                  x1={axis === 'x' ? pos : -slide.width}
                  x2={axis === 'x' ? pos : slide.width * 2}
                  y1={axis === 'y' ? pos : -slide.height}
                  y2={axis === 'y' ? pos : slide.height * 2}
                  vectorEffect="non-scaling-stroke"
                />
                <line
                  className={styles.guideGrip}
                  data-guide={`${axis}:${i}`}
                  x1={axis === 'x' ? pos : 0}
                  x2={axis === 'x' ? pos : slide.width}
                  y1={axis === 'y' ? pos : 0}
                  y2={axis === 'y' ? pos : slide.height}
                  style={{ cursor: axis === 'x' ? 'col-resize' : 'row-resize' }}
                />
                {moving && guideLabel && (
                  <text
                    className={styles.guideTip}
                    x={axis === 'x' ? pos + 4 / scale : 4 / scale}
                    y={axis === 'y' ? pos - 4 / scale : 14 / scale}
                    style={{ fontSize: 11 / scale }}
                  >
                    {guideLabel(pos - (axis === 'x' ? slide.width : slide.height) / 2)}
                  </text>
                )}
              </g>
            );
          })}
        {covers && (
          <CoverMasks covers={covers} layer="ph" width={slide.width} height={slide.height} />
        )}
        {edit?.placeholders.map((b, i) => (
          <g key={`ph${i}`} mask={coverMask(covers, 'ph', edit.placeholderShapes?.[i])}>
            {boxRect(b, styles.placeholder)}
          </g>
        ))}
        {edit && (
          <PlaceholderPrompts
            t={t}
            edit={edit}
            editing={editing && !editing.cell ? editing.rect : null}
            scale={width / slide.width}
            covers={covers}
            onInsert={onPromptInsert}
          />
        )}
        {peers.map((p) => (
          <g key={`peer${p.clientId}`} data-testid="peer-selection" aria-label={p.label}>
            <title>{p.label}</title>
            {boxRect(p.rect, styles.peer, undefined, { style: { stroke: p.color } })}
            <text
              className={styles.peerName}
              x={p.rect.cx - p.rect.w / 2}
              y={p.rect.cy - p.rect.h / 2 - 3 / scale}
              style={{ fill: p.color, fontSize: 11 / scale }}
            >
              {p.name}
            </text>
          </g>
        ))}
        {editing
          ? boxRect(
              textEdit?.rect ?? editing.rect,
              editing.cell ? styles.editingFrame : styles.selected,
              'edit',
              {
                'data-testid': 'text-editing-frame',
              },
            )
          : opt
            ? // Same keys as the confirmed selection below: the outline stays the same element.
              opt.boxes.map((b, i) =>
                boxRect(b, styles.selected, opt.ids[i], { 'data-testid': 'selection-box' }),
              )
            : edit?.selection.map((s) =>
                boxRect(s.rect, styles.selected, s.id, { 'data-testid': 'selection-box' }),
              )}
        {table?.cells.map((cell) => {
          const [r0, c0, r1, c1] = table.sel;
          const inside = cell.row >= r0 && cell.row <= r1 && cell.col >= c0 && cell.col <= c1;
          return boxRect(
            cell.rect,
            inside ? styles.cellSel : styles.cell,
            `c${cell.row}-${cell.col}`,
            {
              'data-testid': inside ? 'table-cell-selected' : 'table-cell',
            },
          );
        })}
        {math && (
          <g data-testid="slide-math" pointerEvents="none">
            {boxRect(math.zone, styles.mathZone, 'mz', { 'data-testid': 'slide-math-zone' })}
            {math.placeholders.map((b, i) =>
              boxRect(b, styles.mathSlot, `mp${i}`, { 'data-testid': 'slide-math-slot' }),
            )}
            {math.rects.map((b, i) => boxRect(b, styles.textSel, `mr${i}`))}
          </g>
        )}
        {textEdit?.rects.map((b, i) =>
          boxRect(b, styles.textSel, `ts${i}`, { 'data-testid': 'text-selection' }),
        )}
        {caret && (
          <line
            className={styles.caret}
            data-testid="text-caret"
            x1={caret[0]}
            y1={caret[1]}
            x2={caret[2]}
            y2={caret[3]}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {showHandles &&
          !opt &&
          edit?.bounds &&
          edit.selection.length > 1 &&
          boxRect(edit.bounds, styles.bounds, 'b')}
        {showHandles && rotHandle && topCenter && (
          <line
            className={styles.rotLine}
            x1={topCenter.x}
            y1={topCenter.y}
            x2={rotHandle.x}
            y2={rotHandle.y}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {showHandles &&
          handles.map((h) =>
            h.kind === 'rot' ? (
              <g key={h.kind}>
                <circle
                  className={styles.rotHandle}
                  data-handle={h.kind}
                  data-testid={`handle-${h.kind}`}
                  cx={h.x}
                  cy={h.y}
                  r={hs * 0.6}
                  vectorEffect="non-scaling-stroke"
                />
                {/* A circular arrow inside: the rotation handle, not a sizing one. */}
                <path
                  className={styles.rotArrow}
                  d={`M${h.x + hs * 0.32} ${h.y - hs * 0.12}A${hs * 0.32} ${hs * 0.32} 0 1 1 ${h.x + hs * 0.1} ${h.y - hs * 0.3}`}
                  vectorEffect="non-scaling-stroke"
                />
              </g>
            ) : (
              // Round sizing handles, white with an outline.
              <circle
                key={h.kind}
                className={styles.handle}
                data-handle={h.kind}
                data-testid={`handle-${h.kind}`}
                cx={h.x}
                cy={h.y}
                r={hs / 2}
                style={{ cursor: `${h.kind}-resize` }}
                vectorEffect="non-scaling-stroke"
              />
            ),
          )}
        {showHandles &&
          !opt &&
          edit?.sites?.map(([x, y], i) => (
            <path
              key={`site${i}`}
              className={styles.site}
              d={`M${x - hs / 3} ${y - hs / 3}L${x + hs / 3} ${y + hs / 3}M${x - hs / 3} ${y + hs / 3}L${x + hs / 3} ${y - hs / 3}`}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        {snapSite && (
          <circle
            className={shapeStyles.snapSite}
            data-testid="connector-snap-site"
            cx={snapSite[0]}
            cy={snapSite[1]}
            r={hs}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {showHandles &&
          !opt &&
          edit?.connector?.ends.map(([x, y], i) => (
            <circle
              key={`cxn${i}`}
              className={edit.connector?.attached[i] ? styles.cxnAttached : styles.cxnEnd}
              data-cxn-end={i}
              data-testid={`connector-end-${i}`}
              cx={x}
              cy={y}
              r={hs / 2}
              vectorEffect="non-scaling-stroke"
            >
              <title>{connectorLabel}</title>
            </circle>
          ))}
        {showHandles &&
          !opt &&
          edit?.adjust.map((h) => (
            <path
              key={`adj${h.index}`}
              className={styles.adjust}
              data-adjust={h.index}
              data-testid={`adjust-${h.index}`}
              d={`M${h.x} ${h.y - hs / 2}L${h.x + hs / 2} ${h.y}L${h.x} ${h.y + hs / 2}L${h.x - hs / 2} ${h.y}Z`}
              vectorEffect="non-scaling-stroke"
            >
              <title>{adjustLabel}</title>
            </path>
          ))}
        {preview?.boxes.map((b, i) =>
          boxRect(b, styles.ghost, `g${i}`, { 'data-testid': 'drag-outline' }),
        )}
        {drawBox && (
          <rect
            className={styles.drawBox}
            data-testid="draw-box"
            x={drawBox.x}
            y={drawBox.y}
            width={drawBox.w}
            height={drawBox.h}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {marquee && (
          <rect
            className={styles.marquee}
            data-testid="marquee"
            x={marquee.x}
            y={marquee.y}
            width={marquee.w}
            height={marquee.h}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {preview?.guides.map((g, i) =>
          g.axis === 'v' ? (
            <line
              key={`l${i}`}
              className={styles.guide}
              data-testid="smart-guide"
              x1={g.pos}
              x2={g.pos}
              y1={g.from}
              y2={g.to}
              vectorEffect="non-scaling-stroke"
            />
          ) : (
            <line
              key={`l${i}`}
              className={styles.guide}
              data-testid="smart-guide"
              x1={g.from}
              x2={g.to}
              y1={g.pos}
              y2={g.pos}
              vectorEffect="non-scaling-stroke"
            />
          ),
        )}
      </svg>
      {math && (
        <MathEditor
          key={`math-${math.id}/${math.cell?.join(',') ?? ''}/${math.index}`}
          math={math}
          scale={scale}
          label={editorLabel}
          controller={controller}
          onLeave={onLeaveEquation}
          onShortcut={onTextShortcut}
        />
      )}
      {editing && (
        <TextEditor
          key={`${editing.id}/${editing.cell?.join(',') ?? ''}/${editing.opening ?? 0}`}
          editing={editing}
          textEdit={textEdit}
          hitSeq={hitSeq}
          held={held}
          scale={scale}
          label={editorLabel}
          controller={controller}
          onExit={onExitEdit}
          onShortcut={onTextShortcut}
          inputLanguage={inputLanguage}
          onCell={onStartCellEdit}
          onNextPlaceholder={onNextPlaceholder}
          list={edit?.format.numbering ? 'numbering' : edit?.format.bullets ? 'bullets' : null}
        />
      )}
    </div>
  );
}

/** Gridlines every `step` points, running out from the centre of the slide. */
function GridLines({ width, height, step }: { width: number; height: number; step: number }) {
  if (step <= 0) return null;
  const xs: number[] = [];
  const ys: number[] = [];
  for (let x = width / 2; x > 0; x -= step) xs.push(x);
  for (let x = width / 2 + step; x < width; x += step) xs.push(x);
  for (let y = height / 2; y > 0; y -= step) ys.push(y);
  for (let y = height / 2 + step; y < height; y += step) ys.push(y);
  return (
    <g className={styles.gridLines} data-testid="slide-gridlines" pointerEvents="none">
      {xs.map((x) => (
        <line key={`x${x}`} x1={x} x2={x} y1={0} y2={height} vectorEffect="non-scaling-stroke" />
      ))}
      {ys.map((y) => (
        <line key={`y${y}`} x1={0} x2={width} y1={y} y2={y} vectorEffect="non-scaling-stroke" />
      ))}
    </g>
  );
}

interface TextEditorProps {
  inputLanguage?: () => string | undefined;
  editing: TextEditing;
  textEdit: SlideTextEdit | null;
  /** Bumped after a caret placement with the pointer. */
  hitSeq: number;
  held: HeldKeys;
  scale: number;
  label: string;
  controller: SlideController;
  onExit: () => void;
  onShortcut?: (e: KeyboardEvent) => boolean;
  /** Tab moved to another table cell. */
  onCell?: (te: SlideTextEdit) => void;
  onNextPlaceholder?: () => void;
  /** The list kind of the paragraph with the caret (Backspace at its start removes it). */
  list: 'bullets' | 'numbering' | null;
}

/**
 * Invisible `<textarea>` over the shape: it receives typing and the browser/OS
 * IME (Telex, VNI) while the engine draws the text, the caret and the selection
 * on the canvas. Every change is sent as `setText` (merged into one undo step);
 * the textarea is uncontrolled and never rewritten during a composition.
 */
export function TextEditor({
  editing,
  textEdit,
  hitSeq,
  held,
  scale,
  label,
  controller,
  onExit,
  onShortcut,
  inputLanguage,
  onCell,
  onNextPlaceholder,
  list,
}: TextEditorProps) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const composing = useRef(false);
  const inflight = useRef(0);
  // Set once the editor is leaving (Escape) or unmounted: a selection event fired while the
  // textarea goes away must not reach the engine after `textExit` (it would reopen text editing
  // there, and a following undo / redo would act inside that text session).
  const closed = useRef(false);
  // The user typed or pressed a key: a late caret placement from the engine (the opening
  // double-click's `textHit`) must not move the selection any more.
  const touched = useRef(false);
  // The engine's text when our last local edit was sent: a late result still carrying it (from
  // a command issued before that edit) must not overwrite what was typed since.
  const staleText = useRef<string | null>(null);
  // The texts sent since the editor opened (the latest last). The engine echoes each of them;
  // the effect that follows the engine may run after a later keystroke was already answered,
  // so an echo of an earlier keystroke must not replace what is in the textarea now.
  const sent = useRef<string[]>([]);
  // Until the engine answers, its text is the one the editor opened with: the key that opened a
  // new text box is sent at once, and the answer to the opening (still without it) may be
  // followed late.
  const engineTextNow = useRef<string>(textEdit?.text ?? editing.text);
  // The last AutoCorrect correction the textarea has.
  const seenRev = useRef(textEdit?.rev);
  // Where the last Up or Down put the caret, and the x it aims at.
  const goal = useRef<{ at: number; x: number } | null>(null);
  const latestEngineText = textEdit?.text;
  useEffect(() => {
    if (latestEngineText !== undefined) engineTextNow.current = latestEngineText;
  }, [latestEngineText]);
  useEffect(
    () => () => {
      closed.current = true;
    },
    [],
  );
  const b = editing.rect;
  const minH = Math.max(b.h, editing.size * 1.6);

  const selection = (): [number, number] => {
    const ta = ref.current;
    return ta ? [ta.selectionStart, ta.selectionEnd] : [0, 0];
  };

  const sendSelect = () => {
    if (composing.current || closed.current) return;
    const [start, end] = selection();
    void controller.run({ cmd: 'textSelect', id: editing.id, start, end, cell: editing.cell });
  };

  const sendText = (typed?: string) => {
    const ta = ref.current;
    if (!ta) return;
    touched.current = true;
    if (engineTextNow.current !== fromEditorText(ta.value))
      staleText.current = engineTextNow.current;
    inflight.current += 1;
    sent.current = [...sent.current.slice(-63), fromEditorText(ta.value)];
    void controller
      .run({
        cmd: 'setText',
        id: editing.id,
        text: fromEditorText(ta.value),
        merge: true,
        sel: selection(),
        cell: editing.cell,
        lang: inputLanguage?.(),
        typed,
        rev: seenRev.current,
      })
      .finally(() => {
        inflight.current -= 1;
      })
      .then((r) => {
        // Corrected (now or by an earlier key still unanswered): the textarea takes the text over
        // before the next key.
        const te = r?.textEdit;
        if (!te?.rev || te.rev <= (seenRev.current ?? 0) || te.id !== editing.id) return;
        if (inflight.current > 0) {
          // A later key is still on its way and its answer brings the correction too. This one may
          // be drawn after it: known as older, it must not take that key away again.
          sent.current.push(te.text);
          return;
        }
        follow(te, true);
      });
  };

  /** Puts the engine's text into the textarea, unless it is older than what was typed here. */
  const follow = (te: SlideTextEdit, corrected = false) => {
    const ta = ref.current;
    if (!ta || composing.current || inflight.current > 0) return;
    if (corrected) {
      // The answers before this one may be drawn after it: they stay known as older.
      if (staleText.current === te.text) staleText.current = null;
      sent.current.push(te.text);
    } else {
      if (te.text === staleText.current) return;
      const echo = sent.current.lastIndexOf(te.text);
      if (echo >= 0 && echo < sent.current.length - 1) return;
      // Not something typed here (undo, formatting, a replacement): start over.
      if (echo < 0) sent.current = [te.text];
    }
    seenRev.current = te.rev;
    const shown = toEditorText(te.text);
    if (ta.value !== shown) {
      ta.value = shown;
      ta.setSelectionRange(te.start, te.end);
    }
  };

  /** Up / Down by the lines the engine drew; false when it has not answered the last key yet. */
  const lineMove = (by: 1 | -1, extend: boolean): boolean => {
    const ta = ref.current;
    const te = controller.last?.textEdit;
    if (!ta || !te?.lines || te.id !== editing.id || !sameCell(te.cell, editing.cell)) return false;
    if (inflight.current > 0 || te.text !== fromEditorText(ta.value)) return false;
    const [start, end] = selection();
    const back = ta.selectionDirection === 'backward';
    const from = extend ? (back ? start : end) : by < 0 ? start : end;
    const to = moveByLine(te.lines, from, by, goal.current?.at === from ? goal.current.x : null);
    if (!to) return false;
    goal.current = to;
    const anchor = extend ? (back ? end : start) : to.at;
    ta.setSelectionRange(
      Math.min(anchor, to.at),
      Math.max(anchor, to.at),
      to.at < anchor ? 'backward' : 'forward',
    );
    sendSelect();
    return true;
  };

  /** Backspace at the start of a bulleted / numbered paragraph takes the bullet away. */
  const takesBullet = (ta: HTMLTextAreaElement): boolean => {
    const at = ta.selectionStart;
    if (!list || at !== ta.selectionEnd || (at > 0 && ta.value[at - 1] !== '\n')) return false;
    void controller.run({ cmd: 'formatText', format: { kind: list, value: false } });
    return true;
  };

  /** The next / previous cell of the table, its text selected; what is typed meanwhile waits. */
  const nextCell = (back: boolean, rest?: HeldKey[]) => {
    held.leaveCell(rest);
    void controller.run({ cmd: 'cellNext', back }).then((r) => {
      if (closed.current) return;
      const te = r?.textEdit;
      if (te?.cell && onCell && !sameCell(te.cell, editing.cell)) onCell(te);
      else {
        held.inCell();
        replay();
      }
    });
  };

  /** Does the keys typed while a click or a Tab was on its way, in their order. */
  const replay = () => {
    const ta = ref.current;
    const keys = held.take();
    if (!ta || keys.length === 0) return;
    let typed = false;
    for (const [i, k] of keys.entries()) {
      if (k.key === 'ArrowUp' || k.key === 'ArrowDown') {
        // By the lines the engine draws: the keys after it wait for them.
        const by = k.key === 'ArrowUp' ? -1 : 1;
        if (typed) sendText();
        held.giveBack(keys.slice(i + 1));
        void controller.idle().then(() => {
          lineMove(by, k.shift);
          held.answered();
          replay();
        });
        return;
      }
      if (k.key === 'Tab' && !insertsTab(ta, false, k.shift, !!editing.cell)) {
        if (typed) sendText();
        typed = false;
        if (editing.cell) {
          nextCell(k.shift, keys.slice(i + 1));
          return;
        }
        const delta = k.shift ? -1 : 1;
        void controller.run({ cmd: 'formatText', format: { kind: 'level', delta } });
        continue;
      }
      if (k.key === 'Backspace' && takesBullet(ta)) continue;
      typed = pressKey(ta, k.key === 'Tab' ? { ...k, key: '\t' } : k) || typed;
    }
    if (typed) sendText();
    else sendSelect();
  };

  // Before the next key can arrive: one typed between the mount and a later effect would find an
  // editor without the focus and be lost.
  useLayoutEffect(() => {
    const ta = ref.current;
    if (!ta) return;
    ta.focus();
    if (editing.cell) {
      // The engine already placed the caret (or selected the cell's text).
      const [a, z] = editing.sel ?? [ta.value.length, ta.value.length];
      ta.setSelectionRange(a, z);
      if (editing.insert) {
        ta.setRangeText(editing.insert, a, z, 'end');
        sendText();
      }
      // Typed after the Tab that led here.
      held.inCell();
      replay();
      return;
    }
    const n = ta.value.length;
    const [start, end] = editing.sel ?? [editing.selectAll ? 0 : n, n];
    ta.setSelectionRange(start, end);
    void controller.run({ cmd: 'textSelect', id: editing.id, start, end });
    if (editing.insert) {
      // The keys that started the editing: typed at the caret, else at the end of the text
      // (over the selection when the text was opened with all of it selected).
      ta.setRangeText(editing.insert, start, end, 'end');
      sendText();
    }
    if (editing.at) {
      void controller.run({ cmd: 'textHit', x: editing.at.x, y: editing.at.y }).then((r) => {
        const te = r?.textEdit;
        if (te && ref.current && !touched.current) ref.current.setSelectionRange(te.start, te.end);
      });
    }
    // Runs once per opening (the component is keyed by the shape and the opening).
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The engine changed the text (undo, redo, formatting): follow it.
  useEffect(() => {
    if (textEdit) follow(textEdit);
  }, [textEdit]);

  // A pointer placed the caret on the canvas.
  useEffect(() => {
    const ta = ref.current;
    if (!ta || !textEdit || hitSeq === 0) return;
    ta.focus();
    ta.setSelectionRange(
      Math.min(textEdit.start, textEdit.end),
      Math.max(textEdit.start, textEdit.end),
      textEdit.end < textEdit.start ? 'backward' : 'forward',
    );
    replay();
    // Only after a new caret placement.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hitSeq]);

  const onKeyDown = (e: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    e.stopPropagation();
    touched.current = true;
    if (composing.current || e.nativeEvent.isComposing) return;
    const mod = e.ctrlKey || e.metaKey;
    if (held.hold(e)) {
      // Typed right after a click: goes where that click puts the caret, over the word chosen.
      e.preventDefault();
      return;
    }
    // Escape and F2 leave the text: the shape stays selected.
    if (e.key === 'Escape' || (e.key === 'F2' && !mod && !e.altKey && !e.shiftKey)) {
      e.preventDefault();
      closed.current = true;
      onExit();
      return;
    }
    if (
      e.key === 'Enter' &&
      mod &&
      !e.altKey &&
      !e.shiftKey &&
      !editing.cell &&
      onNextPlaceholder
    ) {
      // Ctrl+Enter: on to the next text placeholder (a new slide after the last one).
      e.preventDefault();
      closed.current = true;
      onNextPlaceholder();
      return;
    }
    if (e.altKey && e.shiftKey && !mod && e.key.startsWith('Arrow')) {
      // Alt+Shift+arrows: the paragraphs up or down, a list level out or in.
      e.preventDefault();
      sendSelect();
      const across = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : 0;
      staleText.current = null;
      sent.current = [];
      void controller.run(
        across
          ? { cmd: 'formatText', format: { kind: 'level', delta: across } }
          : { cmd: 'moveParagraphs', up: e.key === 'ArrowUp' },
      );
      return;
    }
    if (e.key === 'Backspace' && !mod && !e.altKey && takesBullet(e.currentTarget)) {
      // The paragraph and its text stay (the next Backspace joins the paragraphs).
      e.preventDefault();
      return;
    }
    if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && !mod && !e.altKey) {
      const by = e.key === 'ArrowUp' ? -1 : 1;
      const extend = e.shiftKey;
      const te = controller.last?.textEdit;
      if (lineMove(by, extend)) e.preventDefault();
      else if (te?.lines && te.id === editing.id) {
        // The lines of what was typed last are not known yet.
        e.preventDefault();
        void controller.idle().then(() => lineMove(by, extend));
      }
      return;
    }
    if (
      e.key === 'Tab' &&
      !e.altKey &&
      insertsTab(e.currentTarget, mod, e.shiftKey, !!editing.cell)
    ) {
      // A tab character: inside a paragraph, and with Ctrl in a table cell.
      e.preventDefault();
      e.currentTarget.setRangeText('\t', ...selection(), 'end');
      sendText('\t');
      return;
    }
    if (e.key === 'Tab' && editing.cell) {
      // Tab / Shift+Tab in a table: next / previous cell.
      e.preventDefault();
      nextCell(e.shiftKey);
      return;
    }
    if (e.key === 'Tab') {
      // Tab / Shift+Tab: list level of the selected paragraphs (§21.1.2.2.7 pPr@lvl).
      e.preventDefault();
      void controller.run({
        cmd: 'formatText',
        format: { kind: 'level', delta: e.shiftKey ? -1 : 1 },
      });
      return;
    }
    if (mod && !e.altKey && (e.key === 'z' || e.key === 'y' || e.key === 'Z')) {
      e.preventDefault();
      const redo = e.key === 'y' || (e.key === 'Z' && e.shiftKey) || (e.key === 'z' && e.shiftKey);
      // Undo / redo may bring an earlier text back: follow the engine again.
      staleText.current = null;
      sent.current = [];
      if (e.key === 'y') void controller.redoOrRepeat();
      else void controller.run({ cmd: redo ? 'redo' : 'undo' });
      return;
    }
    if ((mod || e.altKey || /^F\d+$/.test(e.key)) && onShortcut?.(e.nativeEvent))
      e.preventDefault();
  };

  return (
    <textarea
      ref={ref}
      className={styles.textEditor}
      data-testid="slide-text-editor"
      aria-label={label}
      spellCheck={false}
      defaultValue={toEditorText(editing.text)}
      style={{
        left: (b.cx - b.w / 2) * scale,
        top: (b.cy - minH / 2) * scale,
        width: Math.max(b.w * scale, 40),
        height: minH * scale,
        fontSize: Math.max(editing.size * scale, 8),
        transform: b.rot ? `rotate(${b.rot}deg)` : undefined,
      }}
      onCompositionStart={() => {
        composing.current = true;
      }}
      onCompositionEnd={() => {
        composing.current = false;
        sendText();
      }}
      onInput={(e) => sendText(composing.current ? undefined : typedChar(e.nativeEvent))}
      onSelect={sendSelect}
      onKeyUp={(e) => {
        if (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End') sendSelect();
      }}
      onKeyDown={onKeyDown}
    />
  );
}
