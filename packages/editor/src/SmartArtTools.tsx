import type {
  SlideSmartArtColors,
  SlideSmartArtItem,
  SlideSmartArtLayout,
  SlideSmartArtStyle,
  SmartArtBranch,
} from '@blueoffice/platform';
import { StyleStrip, type RibbonGroup, type RibbonItem } from '@blueoffice/ui';
import { ChevronLeft, ChevronRight, X } from 'lucide-react';
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from 'react';
import {
  editOutline,
  SMARTART_LIBRARY,
  type SmartArtNodeOp,
  type SmartArtPreviewLoader,
} from './SmartArtDialog';
import {
  SMARTART_COLOR_GROUPS,
  SMARTART_STYLE_GROUPS,
  SMARTART_STYLES,
  smartArtColorName,
  smartArtGroupName,
  type SmartArtChoices,
} from './smartArtLooks';
import styles from './SmartArtTools.module.css';

/**
 * The SmartArt Design tools shared by BlueDoc, BlueSheet and BlueSlide (CORE-SMART-004): the text
 * pane (a pane beside the diagram, opened from the arrow on its frame) and the SmartArt Design
 * ribbon tab — Add Shape (after / before / above / below / assistant), Promote / Demote, Move Up /
 * Down, Right to Left, the layout gallery with live preview, Change Colours, SmartArt Styles, Reset
 * Graphic and Convert (to shapes; to text in BlueSlide). Every action is one `setSmartArt` (or
 * conversion) command of the app's engine: one undo step.
 */

/** The diagram the tools act on. */
export interface SmartArtState {
  layout: SlideSmartArtLayout;
  items: SlideSmartArtItem[];
  colors: SlideSmartArtColors;
  style: SlideSmartArtStyle;
  rtl?: boolean;
}

/** A change of the diagram (absent fields keep their value). */
export type SmartArtPatch = Partial<SmartArtState>;

/** Actions on the current shape of a diagram (the node the text pane / canvas has). */
export type SmartArtAction =
  | 'addAfter'
  | 'addBefore'
  | 'addAbove'
  | 'addBelow'
  | 'addAssistant'
  | 'promote'
  | 'demote'
  | 'up'
  | 'down'
  | 'remove';

export const SMARTART_ADD_ACTIONS: SmartArtAction[] = [
  'addAfter',
  'addBefore',
  'addAbove',
  'addBelow',
  'addAssistant',
];

const OUTLINE_OP: Partial<Record<SmartArtAction, SmartArtNodeOp>> = {
  promote: 'promote',
  demote: 'demote',
  up: 'up',
  down: 'down',
  remove: 'remove',
};

/** Levels as the engine reads them: the first node at the top, no node more than one deeper. */
function clamp(items: SlideSmartArtItem[]): SlideSmartArtItem[] {
  let prev = -1;
  return items.map((i) => {
    const level = Math.max(0, Math.min(i.level, prev + 1));
    prev = level;
    return level === i.level ? i : { ...i, level };
  });
}

/** The index after node `i` and its sub-nodes. */
function subtreeEnd(items: SlideSmartArtItem[], i: number): number {
  const level = items[i]?.level ?? 0;
  let j = i + 1;
  while (j < items.length && (items[j]?.level ?? 0) > level) j++;
  return j;
}

/** Can `action` apply to node `node` (`null`: the whole graphic is selected, no shape)? */
export function canSmartArtAction(
  s: Pick<SmartArtState, 'items' | 'layout'>,
  node: number | null,
  action: SmartArtAction,
): boolean {
  const items = clamp(s.items);
  const cur = node === null ? undefined : items[node];
  switch (action) {
    case 'addAfter':
    case 'addBefore':
      return true;
    case 'addAbove':
    case 'addBelow':
      return !!cur;
    case 'addAssistant':
      // Organisation charts only, below a shape.
      return !!cur && s.layout.startsWith('hierarchy');
    case 'remove':
      return !!cur && items.length > 1;
    default: {
      const op = OUTLINE_OP[action];
      if (!cur || !op || node === null) return false;
      const r = editOutline(items, node, op);
      return JSON.stringify(r.items) !== JSON.stringify(items);
    }
  }
}

/**
 * Apply an action of the SmartArt Design tab to the outline at node `node` (black-box Office
 * behaviour): Add Shape After / Before puts an empty shape at the same level after the node (and its
 * sub-shapes) / right before it — at the end / start of the top level when no shape is selected;
 * Above puts a new shape in its place with the node (and its sub-shapes) one level down under it;
 * Below adds an empty last child; Assistant an empty assistant first under it. Promote / Demote /
 * Move Up / Down take the node's sub-shapes along. Returns the new outline and the shape selected
 * afterwards (the new one), or `null` when the action does not apply.
 */
export function smartArtAction(
  items: SlideSmartArtItem[],
  node: number | null,
  action: SmartArtAction,
): { items: SlideSmartArtItem[]; node: number } | null {
  const src = clamp(items);
  const cur = node === null ? undefined : src[node];
  const blank = (level: number, assistant = false): SlideSmartArtItem =>
    assistant ? { text: '', level, assistant } : { text: '', level };
  if (node === null || !cur) {
    if (action === 'addAfter') return { items: [...src, blank(0)], node: src.length };
    if (action === 'addBefore') return { items: [blank(0), ...src], node: 0 };
    return null;
  }
  const end = subtreeEnd(src, node);
  switch (action) {
    case 'addAfter':
      return {
        items: [...src.slice(0, end), blank(cur.level), ...src.slice(end)],
        node: end,
      };
    case 'addBefore':
      return { items: [...src.slice(0, node), blank(cur.level), ...src.slice(node)], node };
    case 'addAbove': {
      const moved = src.slice(node, end).map((i) => ({ ...i, level: i.level + 1 }));
      return {
        items: [...src.slice(0, node), blank(cur.level), ...moved, ...src.slice(end)],
        node,
      };
    }
    case 'addBelow':
      return {
        items: [...src.slice(0, end), blank(cur.level + 1), ...src.slice(end)],
        node: end,
      };
    case 'addAssistant':
      return {
        items: [...src.slice(0, node + 1), blank(cur.level + 1, true), ...src.slice(node + 1)],
        node: node + 1,
      };
    case 'remove':
      if (src.length < 2) return null;
      break;
    default:
      break;
  }
  const op = OUTLINE_OP[action];
  if (!op) return null;
  const r = editOutline(src, node, op);
  if (JSON.stringify(r.items) === JSON.stringify(src)) return null;
  return { items: r.items, node: r.index };
}

/** How the children of a shape of an organisation chart are arranged (`standard`: side by side). */
export type BranchChoice = 'standard' | SmartArtBranch;
export const SMARTART_BRANCHES: BranchChoice[] = ['standard', 'both', 'left', 'right'];

/** The branch of the current shape; `null`: no organisation chart or nothing below the shape. */
export function branchOf(
  s: Pick<SmartArtState, 'items' | 'layout'>,
  node: number | null,
): BranchChoice | null {
  const cur = node === null ? undefined : s.items[node];
  if (!cur || node === null) return null;
  if (s.layout !== 'hierarchy' && s.layout !== 'hierarchyHorizontal') return null;
  const below = s.items
    .slice(node + 1, subtreeEnd(s.items, node))
    .some((i) => i.level === cur.level + 1 && !i.assistant);
  return below ? (cur.branch ?? 'standard') : null;
}

/** The outline with the branch of shape `node` changed. */
export function withBranch(
  items: SlideSmartArtItem[],
  node: number,
  choice: BranchChoice,
): SlideSmartArtItem[] {
  return items.map((i, k) => {
    if (k !== node) return i;
    const next = { ...i };
    delete next.branch;
    if (choice !== 'standard') next.branch = choice;
    return next;
  });
}

// --------------------------------------------------------------------------------- text pane

/** Strings of the text pane. */
export interface SmartArtPaneLabels {
  title: string;
  close: string;
  /** Accessible name of the line of node `n` (1-based). */
  node: (n: number) => string;
  /** Shown in an empty line. */
  placeholder: string;
}

/**
 * The outline after a key of the text pane on line `i` with the caret at `caret` (Office text pane):
 * Enter splits the line into a new shape at the same level; Tab / Shift+Tab demote / promote the
 * shape (with its sub-shapes); Backspace at the start of an empty line deletes the shape (at the
 * start of a line with text, the text joins the line above); Delete at the end of a line joins the
 * line below. Returns the outline, the line and caret to go to, or `null` (the key is not handled).
 */
export function paneKey(
  items: SlideSmartArtItem[],
  i: number,
  caret: number,
  key: 'Enter' | 'Tab' | 'ShiftTab' | 'Backspace' | 'Delete',
  selection = 0,
): { items: SlideSmartArtItem[]; line: number; caret: number } | null {
  const cur = items[i];
  if (!cur) return null;
  switch (key) {
    case 'Enter': {
      const before = cur.text.slice(0, caret);
      const after = cur.text.slice(caret + selection);
      const next = [...items];
      next[i] = { ...cur, text: before };
      next.splice(i + 1, 0, { text: after, level: cur.level });
      return { items: next, line: i + 1, caret: 0 };
    }
    case 'Tab':
    case 'ShiftTab': {
      const r = smartArtAction(items, i, key === 'Tab' ? 'demote' : 'promote');
      return r ? { items: r.items, line: r.node, caret } : { items, line: i, caret };
    }
    case 'Backspace': {
      if (caret !== 0 || selection !== 0) return null;
      if (cur.text === '') {
        if (items.length < 2) return null;
        const next = clamp(items.filter((_, k) => k !== i));
        const line = Math.max(0, i - 1);
        return { items: next, line, caret: i > 0 ? (next[line]?.text.length ?? 0) : 0 };
      }
      const prev = items[i - 1];
      if (!prev) return null;
      const next = [...items];
      next[i - 1] = { ...prev, text: prev.text + cur.text };
      next.splice(i, 1);
      return { items: clamp(next), line: i - 1, caret: prev.text.length };
    }
    case 'Delete': {
      const below = items[i + 1];
      if (caret !== cur.text.length || selection !== 0 || !below) return null;
      const next = [...items];
      next[i] = { ...cur, text: cur.text + below.text };
      next.splice(i + 1, 1);
      return { items: clamp(next), line: i, caret };
    }
  }
}

/** Where the pane goes: beside the diagram's frame (viewport px). */
export interface SmartArtPaneAnchor {
  left: number;
  top: number;
  width: number;
  height: number;
}

const PANE_WIDTH = 240;

/** Pane position: left of the frame, else right of it, inside the window. */
export function panePosition(a: SmartArtPaneAnchor | null, vw: number, vh: number): CSSProperties {
  if (!a) return { left: 16, top: Math.max(8, vh / 4) };
  const left =
    a.left - PANE_WIDTH - 12 >= 4
      ? a.left - PANE_WIDTH - 12
      : Math.min(vw - PANE_WIDTH - 4, a.left + a.width + 12);
  return { left: Math.max(4, left), top: Math.max(4, Math.min(a.top, vh - 260)) };
}

/** Typing commits after this pause (one undo step per burst of typing). */
export const PANE_COMMIT_MS = 700;

/**
 * The text pane: one line per shape, indented by level, edited in place. Every structural key
 * (Enter, Tab, Shift+Tab, Backspace / Delete joining lines) is committed at once; typing is committed
 * after a pause, when the pane loses focus or when it closes.
 */
export function SmartArtTextPane({
  items,
  node,
  onNode,
  onCommit,
  onClose,
  anchor,
  labels,
}: {
  items: SlideSmartArtItem[];
  /** The current shape (its line has the caret). */
  node: number | null;
  onNode: (node: number) => void;
  /** Apply a new outline (one undo step); `node`: the line with the caret. The promise: applied. */
  onCommit: (items: SlideSmartArtItem[], node: number) => void | Promise<unknown>;
  onClose: () => void;
  /** Where the diagram is on screen (read when the pane opens and when the window resizes). */
  anchor: () => SmartArtPaneAnchor | null;
  labels: SmartArtPaneLabels;
}) {
  const [draft, setDraft] = useState(items);
  const draftRef = useRef(items);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const dirty = useRef(false);
  /** Commits the document has not answered yet. */
  const pending = useRef(0);
  const lineRefs = useRef<(HTMLInputElement | null)[]>([]);
  const focusTo = useRef<{ line: number; caret: number } | null>(null);
  const commitRef = useRef(onCommit);
  const nodeRef = useRef(node);
  useLayoutEffect(() => {
    commitRef.current = onCommit;
    nodeRef.current = node;
  });
  // The engine's outline replaces the draft unless typing is waiting to be committed, or a later
  // commit is on its way: the outline of an earlier one lacks what was typed since.
  const key = JSON.stringify(items);
  useEffect(() => {
    if (dirty.current || pending.current > 0) return;
    draftRef.current = items;
    setDraft(items);
    // `key` stands for `items`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const send = (next: SlideSmartArtItem[], line: number) => {
    dirty.current = false;
    const applied = commitRef.current(next, line);
    if (!applied) return;
    pending.current += 1;
    const done = () => {
      pending.current -= 1;
    };
    void applied.then(done, done);
  };
  const flush = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    if (!dirty.current) return;
    send(draftRef.current, nodeRef.current ?? 0);
  };
  // `flush` only reads refs.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => flush, []);
  useLayoutEffect(() => {
    const f = focusTo.current;
    if (!f) return;
    focusTo.current = null;
    const el = lineRefs.current[f.line];
    if (el) {
      el.focus();
      el.setSelectionRange(f.caret, f.caret);
    }
  });
  const set = (next: SlideSmartArtItem[], commit: boolean, line: number, caret?: number) => {
    draftRef.current = next;
    setDraft(next);
    if (caret !== undefined) focusTo.current = { line, caret };
    if (line !== nodeRef.current) onNode(line);
    nodeRef.current = line;
    if (commit) {
      if (timer.current) clearTimeout(timer.current);
      timer.current = null;
      send(next, line);
    } else {
      dirty.current = true;
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(flush, PANE_COMMIT_MS);
    }
  };
  const [place, setPlace] = useState<CSSProperties>({ left: 16, top: 120 });
  const anchorRef = useRef(anchor);
  useLayoutEffect(() => {
    anchorRef.current = anchor;
  });
  useLayoutEffect(() => {
    const at = () =>
      setPlace(panePosition(anchorRef.current(), window.innerWidth, window.innerHeight));
    at();
    window.addEventListener('resize', at);
    return () => window.removeEventListener('resize', at);
  }, []);
  return (
    <section
      className={styles.pane}
      style={{ ...place, width: PANE_WIDTH }}
      aria-label={labels.title}
      data-testid="smartart-pane"
      data-f6-region
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) flush();
      }}
    >
      <header className={styles.head}>
        <span>{labels.title}</span>
        <button
          type="button"
          className={styles.close}
          aria-label={labels.close}
          title={labels.close}
          data-testid="smartart-pane-close"
          onClick={() => {
            flush();
            onClose();
          }}
        >
          <X size={14} aria-hidden />
        </button>
      </header>
      <ul className={styles.lines}>
        {draft.map((it, i) => (
          <li
            key={i}
            className={styles.line}
            style={{ paddingLeft: 4 + it.level * 16 }}
            data-level={it.level}
            data-assistant={it.assistant ? 'true' : undefined}
          >
            <span className={styles.bullet} aria-hidden="true">
              {it.level === 0 ? '•' : '–'}
            </span>
            <input
              ref={(el) => {
                lineRefs.current[i] = el;
              }}
              className={i === node ? `${styles.input} ${styles.current}` : styles.input}
              value={it.text}
              placeholder={labels.placeholder}
              aria-label={labels.node(i + 1)}
              data-testid={`smartart-pane-line-${i}`}
              spellCheck={false}
              onFocus={() => {
                if (nodeRef.current !== i) {
                  nodeRef.current = i;
                  onNode(i);
                }
              }}
              onChange={(e) => {
                const next = [...draftRef.current];
                const was = next[i];
                if (!was) return;
                next[i] = { ...was, text: e.target.value };
                set(next, false, i);
              }}
              onKeyDown={(e) => {
                const el = e.currentTarget;
                const caret = el.selectionStart ?? 0;
                const sel = (el.selectionEnd ?? caret) - caret;
                if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                  const to = i + (e.key === 'ArrowUp' ? -1 : 1);
                  const target = lineRefs.current[to];
                  if (target) {
                    e.preventDefault();
                    target.focus();
                    const c = Math.min(caret, target.value.length);
                    target.setSelectionRange(c, c);
                  }
                  return;
                }
                if (e.key === 'Escape') {
                  e.preventDefault();
                  flush();
                  onClose();
                  return;
                }
                const k =
                  e.key === 'Tab'
                    ? e.shiftKey
                      ? 'ShiftTab'
                      : 'Tab'
                    : e.key === 'Enter' && !e.shiftKey
                      ? 'Enter'
                      : e.key === 'Backspace'
                        ? 'Backspace'
                        : e.key === 'Delete'
                          ? 'Delete'
                          : null;
                if (!k) return;
                const r = paneKey(draftRef.current, i, caret, k, sel);
                if (!r) {
                  if (k === 'Tab' || k === 'ShiftTab' || k === 'Enter') e.preventDefault();
                  return;
                }
                e.preventDefault();
                set(r.items, true, r.line, r.caret);
              }}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The arrow on the left edge of the selected diagram's frame: shows / hides the text pane. */
export function SmartArtPaneToggle({
  open,
  label,
  style,
  onToggle,
}: {
  open: boolean;
  label: string;
  /** Position (the frame's left edge, vertically centred). */
  style: CSSProperties;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      className={styles.toggle}
      style={style}
      aria-label={label}
      aria-pressed={open}
      title={label}
      data-testid="smartart-pane-toggle"
      onMouseDown={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onClick={(e) => {
        e.stopPropagation();
        onToggle();
      }}
    >
      {open ? <ChevronRight size={12} aria-hidden /> : <ChevronLeft size={12} aria-hidden />}
    </button>
  );
}

/**
 * The frame of the selected diagram and the box of its current shape (the one a click picked or
 * the text pane's caret is on), drawn over the document like the selection of a shape inside a
 * diagram in the office suites. `frame` / `node` are boxes in the caller's pixels.
 */
export function SmartArtSelection({
  frame,
  node,
  nodeIndex,
  position = 'absolute',
}: {
  frame: { left: number; top: number; width: number; height: number } | null;
  node: { left: number; top: number; width: number; height: number } | null;
  nodeIndex: number | null;
  position?: 'absolute' | 'fixed';
}) {
  return (
    <>
      {frame && (
        <div
          className={styles.frame}
          style={{ position, ...frame }}
          aria-hidden="true"
          data-testid="smartart-frame"
        />
      )}
      {node && nodeIndex !== null && (
        <div
          className={styles.nodeMark}
          style={{ position, ...node }}
          aria-hidden="true"
          data-testid="smartart-node-selection"
          data-node={nodeIndex}
        />
      )}
    </>
  );
}

/** A live preview over the diagram's frame (the layout / colours / style under the pointer). */
export function SmartArtLivePreview({ svg, style }: { svg: string; style: CSSProperties }) {
  return (
    <img
      className={styles.live}
      style={style}
      src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`}
      alt=""
      aria-hidden="true"
      data-testid="smartart-live-preview"
      draggable={false}
    />
  );
}

// ------------------------------------------------------------------------------ design tab

/** Strings of the SmartArt Design tab (from i18n). */
export interface SmartArtDesignLabels {
  createGroup: string;
  layoutsGroup: string;
  stylesGroup: string;
  resetGroup: string;
  addShape: string;
  addBullet: string;
  convert: string;
  action: (a: SmartArtAction) => string;
  rtl: string;
  branch: (b: BranchChoice | 'menu') => string;
  textPane: string;
  layouts: string;
  layoutName: (l: SlideSmartArtLayout) => string;
  categoryName: (c: string) => string;
  colors: string;
  colorName: (c: SlideSmartArtColors) => string;
  styles: string;
  styleName: (s: SlideSmartArtStyle) => string;
  groupName: (g: SmartArtChoices<string>) => string;
  reset: string;
  toShapes: string;
  toText: string;
}

/** What the Design tab works with, from the app. */
export interface SmartArtToolsApi {
  /** The selected diagram (`null`: none). */
  state: () => SmartArtState | null;
  /** The current shape of the diagram (`null`: the whole graphic). */
  node: () => number | null;
  setNode: (node: number | null) => void;
  /** Apply a change: one engine command, one undo step. */
  apply: (patch: SmartArtPatch) => void | Promise<void>;
  toShapes: () => void | Promise<void>;
  /** BlueSlide only. */
  toText?: () => void | Promise<void>;
  paneOpen: () => boolean;
  togglePane: () => void;
  /** Library thumbnails (generic sample content) in colours / look. */
  loadPreviews?: SmartArtPreviewLoader;
  /** Show the diagram drawn with `patch` over its frame while the pointer is on a gallery item
   * (`null`: end the preview). */
  preview?: (patch: SmartArtPatch | null) => void;
}

/** Counts the steps sent to the engine that it has not answered yet. */
export function openSteps(): { begin: () => void; end: () => void; count: () => number } {
  let n = 0;
  return {
    begin: () => {
      n += 1;
    },
    end: () => {
      n -= 1;
    },
    count: () => n,
  };
}

/**
 * A guard for answers that arrive out of order (live previews while the pointer moves): `run(p,
 * then)` calls `then` with `p`'s answer only when no later call was made meanwhile.
 */
export function latestOnly(): <T>(p: Promise<T>, then: (v: T) => void) => void {
  let n = 0;
  return (p, then) => {
    const k = ++n;
    p.then(
      (v) => {
        if (k === n) then(v);
      },
      () => undefined,
    );
  };
}

/** Command ids of the SmartArt Design tab. */
export const SMARTART_COMMANDS = {
  action: (a: SmartArtAction) => `smartart.${a}`,
  bullet: 'smartart.bullet',
  branch: (b: BranchChoice) => `smartart.branch.${b}`,
  rtl: 'smartart.rtl',
  textPane: 'smartart.textPane',
  layouts: 'smartart.layouts',
  colors: 'smartart.colors',
  styles: 'smartart.styles',
  reset: 'smartart.reset',
  toShapes: 'smartart.toShapes',
  toText: 'smartart.toText',
} as const;

/** Reset Graphic: the library's default colours and look (layout, text and direction stay). */
export const SMARTART_RESET: SmartArtPatch = { colors: 'colorful', style: 'fill' };

/** Run action `a` of the Add Shape / Promote … buttons through `api`. */
export function runSmartArtAction(api: SmartArtToolsApi, a: SmartArtAction): void {
  const s = api.state();
  if (!s) return;
  const r = smartArtAction(s.items, api.node(), a);
  if (!r) return;
  api.setNode(r.node);
  void api.apply({ items: r.items });
}

/**
 * Register the SmartArt Design commands in an app's registry (`enabled(state)`: a diagram is
 * selected). `api` is read when a command runs.
 */
export function registerSmartArtTools<S>(
  reg: {
    register: (c: {
      id: string;
      run: (s: S) => void | Promise<void>;
      isEnabled?: (s: S) => boolean;
      isChecked?: (s: S) => boolean;
    }) => unknown;
  },
  api: () => SmartArtToolsApi | null,
  enabled: (s: S) => boolean,
): void {
  const can = (a: SmartArtAction) => (s: S) => {
    const x = api();
    const st = x?.state();
    return enabled(s) && !!x && !!st && canSmartArtAction(st, x.node(), a);
  };
  for (const a of [
    ...SMARTART_ADD_ACTIONS,
    'promote',
    'demote',
    'up',
    'down',
  ] as SmartArtAction[]) {
    reg.register({
      id: SMARTART_COMMANDS.action(a),
      isEnabled: can(a),
      run: () => {
        const x = api();
        if (x) runSmartArtAction(x, a);
      },
    });
  }
  // A bullet is a line below the current shape.
  reg.register({
    id: SMARTART_COMMANDS.bullet,
    isEnabled: can('addBelow'),
    run: () => {
      const x = api();
      if (x) runSmartArtAction(x, 'addBelow');
    },
  });
  for (const b of SMARTART_BRANCHES) {
    const of = () => {
      const x = api();
      const st = x?.state();
      return st ? branchOf(st, x?.node() ?? null) : null;
    };
    reg.register({
      id: SMARTART_COMMANDS.branch(b),
      isEnabled: (s) => enabled(s) && of() !== null,
      isChecked: () => of() === b,
      run: () => {
        const x = api();
        const st = x?.state();
        const node = x?.node() ?? null;
        if (x && st && node !== null && of() !== b)
          void x.apply({ items: withBranch(st.items, node, b) });
      },
    });
  }
  reg.register({
    id: SMARTART_COMMANDS.rtl,
    isEnabled: enabled,
    isChecked: () => !!api()?.state()?.rtl,
    run: () => {
      const x = api();
      const st = x?.state();
      if (x && st) void x.apply({ rtl: !st.rtl });
    },
  });
  reg.register({
    id: SMARTART_COMMANDS.textPane,
    isEnabled: enabled,
    isChecked: () => !!api()?.paneOpen(),
    run: () => api()?.togglePane(),
  });
  reg.register({
    id: SMARTART_COMMANDS.reset,
    isEnabled: enabled,
    run: () => void api()?.apply(SMARTART_RESET),
  });
  reg.register({
    id: SMARTART_COMMANDS.toShapes,
    isEnabled: enabled,
    run: () => void api()?.toShapes(),
  });
  reg.register({
    id: SMARTART_COMMANDS.toText,
    isEnabled: (s) => enabled(s) && !!api()?.toText,
    run: () => void api()?.toText?.(),
  });
}

const svgUrl = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

/**
 * Ends the live preview when the gallery / menu closes. The app's tools change with every edit
 * result (a preview is one), so only the last ones are kept, not followed by the effect.
 */
function useEndPreview(api: SmartArtToolsApi) {
  const latest = useRef(api);
  useLayoutEffect(() => {
    latest.current = api;
  });
  useEffect(() => () => latest.current.preview?.(null), []);
}

/** The layout gallery: the library by category; pointing at a layout previews it on the diagram. */
function LayoutGallery({
  api,
  labels,
  current,
  close,
}: {
  api: SmartArtToolsApi;
  labels: SmartArtDesignLabels;
  current: SmartArtState;
  close: () => void;
}) {
  const thumbs = useThumbs(api, current.colors, current.style);
  useEndPreview(api);
  return (
    <div
      className={styles.gallery}
      role="listbox"
      aria-label={labels.layouts}
      data-testid="smartart-layouts-grid"
    >
      {SMARTART_LIBRARY.map((g) => (
        <div
          key={g.category}
          className={styles.galleryRow}
          role="group"
          aria-label={labels.categoryName(g.category)}
        >
          {g.layouts.map((l) => {
            const svg = thumbs.get(l);
            return (
              <button
                key={l}
                type="button"
                role="option"
                aria-selected={current.layout === l}
                className={styles.galleryItem}
                title={labels.layoutName(l)}
                aria-label={labels.layoutName(l)}
                data-testid={`smartart-gallery-${l}`}
                onPointerEnter={() => api.preview?.({ layout: l })}
                onFocus={() => api.preview?.({ layout: l })}
                onPointerLeave={() => api.preview?.(null)}
                onClick={() => {
                  api.preview?.(null);
                  close();
                  if (l !== current.layout) void api.apply({ layout: l });
                }}
              >
                {svg ? <img src={svgUrl(svg)} alt="" draggable={false} /> : labels.layoutName(l)}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}

/** Blocks of the pictures: enough for the way of the colours, few and large for the looks. */
const blocks = (n: number): SlideSmartArtItem[] =>
  Array.from({ length: n }, () => ({ text: '', level: 0 }));
const SAMPLE = {
  colors: { layout: 'list', of: 'colors', items: blocks(6), width: 100, height: 68 },
  styles: { layout: 'list', of: 'styles', items: blocks(2), width: 100, height: 68 },
} as const;

/** Blocks in every colouring (`colors`) or look (`styles`). */
function useVariants(api: SmartArtToolsApi, of: 'colors' | 'styles'): Map<string, string> {
  const [thumbs, setThumbs] = useState<Map<string, string>>(new Map());
  const load = api.loadPreviews;
  const st = api.state();
  const colors = !st || st.colors === 'file' ? 'colorful' : st.colors;
  const style = !st || st.style === 'file' ? 'fill' : st.style;
  useEffect(() => {
    let live = true;
    load?.(colors, style, SAMPLE[of]).then(
      (list) => live && setThumbs(new Map(list.map((p) => [p.layout, p.svg]))),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load, colors, style, of]);
  return thumbs;
}

/** A gallery of choices previewed on the diagram while pointed at (colours, styles). */
function VariantGallery<Id extends string>({
  api,
  groups,
  current,
  of,
  name,
  groupName,
  label,
  close,
  testId,
}: {
  api: SmartArtToolsApi;
  groups: SmartArtChoices<Id>[];
  current: string;
  of: 'colors' | 'styles';
  name: (c: Id) => string;
  groupName: (g: SmartArtChoices<string>) => string;
  label: string;
  close: () => void;
  testId: string;
}) {
  const thumbs = useVariants(api, of);
  useEndPreview(api);
  const field = of === 'colors' ? 'colors' : 'style';
  return (
    <div
      className={`${styles.gallery} ${styles.variants}`}
      role="listbox"
      aria-label={label}
      data-testid={testId}
    >
      {groups.map((g) => (
        <div key={g.title + (g.n ?? '')} role="group" aria-label={groupName(g)}>
          <div className={styles.galleryHead} aria-hidden="true">
            {groupName(g)}
          </div>
          <div className={styles.galleryRow}>
            {g.ids.map((c) => {
              const svg = thumbs.get(c);
              const show = () => api.preview?.({ [field]: c });
              return (
                <button
                  key={c}
                  type="button"
                  role="option"
                  aria-selected={c === current}
                  className={styles.galleryItem}
                  title={name(c)}
                  aria-label={name(c)}
                  data-testid={`${testId}-${c}`}
                  onPointerEnter={show}
                  onFocus={show}
                  onPointerLeave={() => api.preview?.(null)}
                  onClick={() => {
                    api.preview?.(null);
                    close();
                    if (c !== current) void api.apply({ [field]: c });
                  }}
                >
                  {svg && <img src={svgUrl(svg)} alt="" draggable={false} />}
                </button>
              );
            })}
          </div>
        </div>
      ))}
    </div>
  );
}

/** The library's thumbnails in the diagram's own colours and look. */
function useThumbs(
  api: SmartArtToolsApi,
  colors: SlideSmartArtColors,
  style: SlideSmartArtStyle,
): Map<string, string> {
  const [thumbs, setThumbs] = useState<Map<string, string>>(new Map());
  const load = api.loadPreviews;
  useEffect(() => {
    let live = true;
    load?.(colors === 'file' ? 'colorful' : colors, style === 'file' ? 'fill' : style).then(
      (list) => live && setThumbs(new Map(list.map((p) => [p.layout, p.svg]))),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load, colors, style]);
  return thumbs;
}

const LAYOUTS = SMARTART_LIBRARY.flatMap((g) => g.layouts);

const thumb = (svg: string | undefined) => (
  <span className={styles.thumb}>{svg && <img src={svgUrl(svg)} alt="" draggable={false} />}</span>
);

/** Layouts on the ribbon: a strip of the library, the rest below its arrow. */
function LayoutStrip({ api, labels }: { api: SmartArtToolsApi; labels: SmartArtDesignLabels }) {
  const st = api.state();
  const thumbs = useThumbs(api, st?.colors ?? 'colorful', st?.style ?? 'fill');
  return (
    <StyleStrip
      label={labels.layouts}
      choices={LAYOUTS.map((l) => ({
        id: l,
        label: labels.layoutName(l),
        preview: thumb(thumbs.get(l)),
      }))}
      current={st?.layout ?? null}
      count={4}
      wide
      tall
      disabled={!st}
      testId="smartart-layouts"
      onPick={(l) => {
        if (l !== st?.layout) void api.apply({ layout: l as SlideSmartArtLayout });
      }}
    >
      {(close) =>
        st ? <LayoutGallery api={api} labels={labels} current={st} close={close} /> : null
      }
    </StyleStrip>
  );
}

/** SmartArt Styles on the ribbon: the diagram's own layout in each look. */
function LookStrip({ api, labels }: { api: SmartArtToolsApi; labels: SmartArtDesignLabels }) {
  const st = api.state();
  const looks = useVariants(api, 'styles');
  return (
    <StyleStrip
      label={labels.styles}
      choices={SMARTART_STYLES.map((s) => ({
        id: s,
        label: labels.styleName(s),
        preview: thumb(looks.get(s)),
      }))}
      current={st?.style ?? null}
      count={4}
      wide
      tall
      disabled={!st}
      testId="smartart-styles-menu"
      onPick={(s) => {
        if (s !== st?.style) void api.apply({ style: s as SlideSmartArtStyle });
      }}
    >
      {(close) =>
        st ? (
          <VariantGallery
            api={api}
            groups={SMARTART_STYLE_GROUPS}
            current={st.style}
            of="styles"
            name={labels.styleName}
            groupName={labels.groupName}
            label={labels.styles}
            close={close}
            testId="smartart-styles-list"
          />
        ) : null
      }
    </StyleStrip>
  );
}

/**
 * The groups of the SmartArt Design tab. `mk` builds a ribbon button for a registered command
 * (the app's own helper: enabled / checked state from its registry).
 */
export function smartArtDesignGroups({
  api,
  labels,
  mk,
}: {
  api: SmartArtToolsApi;
  labels: SmartArtDesignLabels;
  mk: (id: string, label: string, icon: ReactNode, size?: 'large' | 'small') => RibbonItem;
}): RibbonGroup[] {
  const st = api.state();
  const small = (id: string, label: string, iconName: string): RibbonItem => ({
    ...mk(id, label, null, 'small'),
    iconName,
    labelled: true,
  });
  const large = (id: string, label: string, iconName: string): RibbonItem => ({
    ...mk(id, label, null, 'large'),
    iconName,
  });
  const action = (a: SmartArtAction, iconName: string) =>
    small(SMARTART_COMMANDS.action(a), labels.action(a), iconName);
  const toShapes = large(SMARTART_COMMANDS.toShapes, labels.toShapes, 'smartart.toShapes');
  return [
    {
      id: 'smartartCreate',
      label: labels.createGroup,
      threeRows: true,
      smallColumns: true,
      // In columns of three, as in the reference.
      items: [
        {
          ...small('smartart.addShape', labels.addShape, 'smartart.addAfter'),
          enabled: !!st,
          onSelect: () => runSmartArtAction(api, 'addAfter'),
          menu: SMARTART_ADD_ACTIONS.map((a) => action(a, `smartart.${a}`)),
        },
        small(SMARTART_COMMANDS.bullet, labels.addBullet, 'smartart.bullet'),
        small(SMARTART_COMMANDS.textPane, labels.textPane, 'smartart.textPane'),
        action('promote', 'smartart.promote'),
        action('demote', 'smartart.demote'),
        small(SMARTART_COMMANDS.rtl, labels.rtl, 'smartart.rtl'),
        action('up', 'smartart.up'),
        action('down', 'smartart.down'),
        {
          ...small('smartart.branch', labels.branch('menu'), 'smartart.branch'),
          enabled: !!st && branchOf(st, api.node()) !== null,
          menuOnly: true,
          onSelect: () => undefined,
          menu: SMARTART_BRANCHES.map((b) =>
            small(SMARTART_COMMANDS.branch(b), labels.branch(b), `smartart.branch.${b}`),
          ),
        },
      ],
    },
    {
      id: 'smartartLayouts',
      label: labels.layoutsGroup,
      items: [
        {
          id: SMARTART_COMMANDS.layouts,
          label: labels.layouts,
          enabled: !!st,
          onSelect: () => undefined,
          render: <LayoutStrip api={api} labels={labels} />,
        },
      ],
    },
    {
      id: 'smartartStyles',
      label: labels.stylesGroup,
      // The strip beside the button, not below it.
      threeRows: true,
      items: [
        {
          id: SMARTART_COMMANDS.colors,
          label: labels.colors,
          iconName: 'smartart.colors',
          size: 'large',
          enabled: !!st,
          menuOnly: true,
          menu: [],
          onSelect: () => undefined,
          menuContent: (close) =>
            st ? (
              <VariantGallery
                api={api}
                groups={SMARTART_COLOR_GROUPS}
                current={st.colors}
                of="colors"
                name={labels.colorName}
                groupName={labels.groupName}
                label={labels.colors}
                close={close}
                testId="smartart-colors-list"
              />
            ) : null,
        },
        {
          id: SMARTART_COMMANDS.styles,
          label: labels.styles,
          enabled: !!st,
          onSelect: () => undefined,
          render: <LookStrip api={api} labels={labels} />,
        },
      ],
    },
    {
      id: 'smartartReset',
      label: labels.resetGroup,
      items: [
        large(SMARTART_COMMANDS.reset, labels.reset, 'smartart.reset'),
        // Word processor / spreadsheet: one button; slides also convert to a text box.
        api.toText
          ? {
              id: 'smartart.convert',
              label: labels.convert,
              iconName: 'smartart.toShapes',
              size: 'large',
              enabled: !!st,
              menuOnly: true,
              onSelect: () => undefined,
              menu: [large(SMARTART_COMMANDS.toText, labels.toText, 'smartart.toText'), toShapes],
            }
          : toShapes,
      ],
    },
  ];
}

/** The Design tab strings from an i18n `t`. */
export function smartArtDesignLabels(t: (k: string, o?: Record<string, unknown>) => string): {
  design: SmartArtDesignLabels;
  pane: SmartArtPaneLabels;
} {
  const k = 'slideEditor.smartart';
  return {
    design: {
      createGroup: t(`${k}.design.create`),
      layoutsGroup: t(`${k}.design.layouts`),
      stylesGroup: t(`${k}.design.styles`),
      resetGroup: t(`${k}.design.reset`),
      addShape: t(`${k}.design.addShape`),
      addBullet: t(`${k}.design.addBullet`),
      convert: t(`${k}.design.convert`),
      action: (a) => t(`${k}.design.action.${a}`),
      rtl: t(`${k}.design.rtl`),
      branch: (b) => t(`${k}.design.branch.${b}`),
      textPane: t(`${k}.textPane`),
      layouts: t(`${k}.design.layoutGallery`),
      layoutName: (l) => t(`${k}.layouts.${l}`),
      categoryName: (c) => t(`${k}.categories.${c}`),
      colors: t(`${k}.design.colors`),
      colorName: (c) => smartArtColorName(t, c),
      styles: t(`${k}.design.styleGallery`),
      styleName: (s) => t(`${k}.styles.${s}`),
      groupName: (g) => smartArtGroupName(t, g),
      reset: t(`${k}.design.resetGraphic`),
      toShapes: t(`${k}.toShapes`),
      toText: t(`${k}.design.toText`),
    },
    pane: {
      title: t(`${k}.pane.title`),
      close: t(`${k}.pane.close`),
      node: (n) => t(`${k}.pane.node`, { n }),
      placeholder: t(`${k}.pane.placeholder`),
    },
  };
}
