import { drawRuleMarks } from './ruleMarks';
import './document-view.css';
import { onTextScaleChange } from '@blueoffice/platform';
import type {
  CaretRect,
  DocInfo,
  MarkKind,
  PageMarkup,
  SpellMark,
  EngineHost,
  MathState,
  PageDisplayList,
  SelRect,
} from '@blueoffice/platform';
import { ImeInput, type ImeEvent } from './ime';
import { GlyphStore, ImageStore, pxPerPt, renderPage } from './renderer';
import { drawMarkup, type MarkupSelect } from './markup';
import { drawFormattingMarks } from './marks';
import { DocMirror, type MirrorLabels } from './a11y';

/**
 * How pages are shown: printed pages with gaps and shadows; web layout (the
 * engine lays text out to the window width, strips stacked without gaps);
 * draft (no page decorations, page boundaries as dashed lines).
 */
export type PageMode = 'print' | 'web' | 'draft';

/** Pointer input on a page, in points relative to the page's top-left corner. */
export interface PagePointer {
  type: 'down' | 'drag' | 'up';
  page: number;
  x: number;
  y: number;
  shift: boolean;
  /** Click count (1 caret, 2 word, 3 paragraph). */
  count: number;
  /** Ctrl (Cmd) held: a click selects the sentence, or follows a hyperlink. */
  ctrl?: boolean;
  /** Alt held when the press started: block (column) selection. */
  alt?: boolean;
  /** Viewport point of the pointer (mouse-up: where the mini toolbar shows). */
  clientX?: number;
  clientY?: number;
}

/** Turn of the selected object, and the side of its turning handle. */
export interface ObjectTurn {
  /** Degrees clockwise about the centre of the frame. */
  degrees: number;
  knob: 'top' | 'bottom';
}

export interface DocumentViewOptions {
  /** Gap between pages in CSS pixels. */
  pageGap?: number;
  /** Extra pages rendered above/below the viewport. */
  overscan?: number;
  onPageChange?: (page: number) => void;
  /**
   * Zoom to page width when a document opens in a viewport narrower than its first page
   * (phones, tablets in portrait, narrow browser windows); wider viewports keep 100 %.
   */
  fitNarrow?: boolean;
  onZoomChange?: (zoom: number) => void;
  onInput?: (e: ImeEvent) => void;
  onPointer?: (e: PagePointer) => void;
  /** Right click on a page (points relative to the page). */
  onContextMenu?: (e: {
    page: number;
    x: number;
    y: number;
    clientX: number;
    clientY: number;
    /** Element under the pointer (a review balloon, the page). */
    target: EventTarget | null;
  }) => void;
  /** The pages moved on screen (scroll, zoom, resize, relayout): rulers follow them. */
  onViewport?: () => void;
  /** A review balloon was clicked (BlueDoc markup area). */
  onMarkupSelect?: (m: MarkupSelect) => void;
  /** Localised name of a change kind shown in its balloon. */
  markupLabel?: (kind: MarkKind, id: number) => string;
  /** Accessible name of the text input that receives typing (default "Document"). */
  inputLabel?: string;
  /** Accessible name of page `n` (1-based; default "page n"). */
  pageLabel?: (n: number) => string;
  /** Texts of the screen-reader mirror of the pages (default English). */
  mirrorLabels?: MirrorLabels;
}

/** Lines of View › Gridlines, points. */
export interface Gridlines {
  /** Between two lines. */
  dx: number;
  dy: number;
  /** Part of the page without a grid: top, right, bottom, left. */
  inset: readonly [number, number, number, number];
}

/** An eighth of an inch over the whole page. */
const DEFAULT_GRIDLINES: Gridlines = { dx: 9, dy: 9, inset: [0, 0, 0, 0] };
export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 5;

interface PageSlot {
  /** Table gridlines and shaded merge fields. */
  guides?: SVGSVGElement;
  el: HTMLDivElement;
  overlay: HTMLDivElement;
  /** Review markup (change bars, markup area, balloons); kept across selections. */
  markup: HTMLDivElement;
  /** Width of the page's markup area (points). */
  markupWidth: number;
  canvas: HTMLCanvasElement | null;
  renderedAt: string | null;
  /** Native render shown by `canvas`, the base of the next incremental render. */
  nativeId?: number | null;
}

/**
 * Virtualized, zoomable view of a paginated document. Only pages near the
 * viewport get a canvas; display lists are fetched from the engine on demand.
 */
/** A collaborator's caret / selection to draw over the pages. */
export interface PeerMark {
  caret: CaretRect | null;
  rects: SelRect[];
  /** The paragraph the collaborator's caret is in (bar in the left margin). */
  para?: CaretRect | null;
  color: string;
  /** Name shown next to the caret. */
  name: string;
  /** Accessible description (localised by the editor). */
  label: string;
  /** Accessible description of the margin bar (default: `label`). */
  paraLabel?: string;
}

/** What `setStoryFrame` shows (points). */
export interface StoryFrame {
  /** The page whose header or footer is edited. */
  page: number;
  /** The tag's side of the document text. */
  edge: 'top' | 'bottom';
  /** Height of the header and of the footer area. */
  top: number;
  bottom: number;
  /** Name in the tag. */
  label: string;
  /** The document text is shown, faded. */
  showText: boolean;
  /** Objects of the headers and footers within that text, left as they are. */
  objects?: readonly SelRect[];
}

/** `clip-path` that leaves the `holes` out of a box of `w` × `h`; none without holes. */
export function clipAround(
  w: number,
  h: number,
  holes: readonly { x: number; y: number; w: number; h: number }[],
): string {
  if (!holes.length) return '';
  const box = (x: number, y: number, bw: number, bh: number) => `M${x} ${y}h${bw}v${bh}h${-bw}z`;
  return `path(evenodd, "${box(0, 0, w, h)}${holes.map((r) => box(r.x, r.y, r.w, r.h)).join('')}")`;
}

/** Sizing handles of a drawing object, as shares of its width and height (`handleAt`). */
/** Distance of the turning handle from the edge of the object, points (`objectHandles.ts`). */
const KNOB_GAP = 18;

/** Cursor of the sizing handle at (`fx`, `fy`) of a frame turned by `degrees`. */
function sizeCursor(fx: number, fy: number, degrees: number): string {
  const a = (Math.atan2(fy - 0.5, fx - 0.5) * 180) / Math.PI + degrees;
  return ['ew', 'nwse', 'ns', 'nesw'][((Math.round(a / 45) % 4) + 4) % 4] + '-resize';
}

const OBJECT_HANDLES: readonly (readonly [number, number])[] = [
  [0, 0],
  [0.5, 0],
  [1, 0],
  [0, 0.5],
  [1, 0.5],
  [0, 1],
  [0.5, 1],
  [1, 1],
];

/** Half a line of text: lines cut by the edge of the window do not count. */
const EDGE_PX = 12;

export class DocumentView {
  readonly scroller: HTMLDivElement;
  private readonly content: HTMLDivElement;
  private readonly glyphs: GlyphStore;
  private readonly images: ImageStore;
  private dragging = false;
  private caret: CaretRect | null = null;
  /** The caret element, reused by every `setSelection`. */
  private caretEl: HTMLDivElement | null = null;
  /** The equation box while editing in place, reused by every redraw. */
  private mathZoneEl: HTMLDivElement | null = null;
  /** Interim dictation text shown at the caret (not in the document; CORE-LANG-002). */
  private dictationPreview: string | null = null;
  private peers: PeerMark[] = [];
  /** Misspelt words (red wavy underline, never printed). */
  private spelling: SpellMark[] = [];
  /** Find "highlight all" boxes (never printed). */
  private findMarks: SelRect[] = [];
  private objectFrames: SelRect[] = [];
  /** Editable regions of a protected document the user may edit (CORE-SEC-001). */
  private regionMarks: SelRect[] = [];
  /** The equation being edited in place: its box and empty slots (CORE-MATH-010). */
  private mathMarks: MathState | null = null;
  /** Read aloud: the paragraph and the word being spoken (CORE-LANG-003). */
  private speechMarks: { word: SelRect[]; para: SelRect[] } = { word: [], para: [] };
  /** The content control around the caret: its extent and title (never printed). */
  private controlFrame: {
    rects: SelRect[];
    title: string | null;
    appearance: string | null;
    color: string | null;
    action?: { label: string; run: () => void } | null;
  } = { rects: [], title: null, appearance: null, color: null };
  private readonly ime: ImeInput;
  /** Screen-reader mirror of the text of the pages in view (WCAG 1.3.1 / 4.1.2). */
  readonly a11y: DocMirror;
  private slots: PageSlot[] = [];
  private lists = new Map<number, Promise<PageDisplayList>>();
  private info: DocInfo | null = null;
  private zoomValue = 1;
  private frame = 0;
  private dprMedia: MediaQueryList | null = null;
  private readonly offTextScale: () => void;
  private currentPage = -1;
  /** The page last named to `onPageChange`. */
  private namedPage = -1;
  private mode: PageMode = 'print';
  private readonly opts: Required<
    Omit<
      DocumentViewOptions,
      | 'onPageChange'
      | 'onZoomChange'
      | 'onInput'
      | 'onPointer'
      | 'onViewport'
      | 'onContextMenu'
      | 'onMarkupSelect'
      | 'markupLabel'
      | 'inputLabel'
      | 'pageLabel'
      | 'mirrorLabels'
    >
  > &
    DocumentViewOptions;

  constructor(
    private readonly host: HTMLElement,
    private readonly engine: EngineHost,
    opts: DocumentViewOptions = {},
  ) {
    this.opts = { pageGap: 16, overscan: 1, fitNarrow: false, ...opts };
    this.glyphs = new GlyphStore(engine);
    this.images = new ImageStore(engine);
    this.scroller = document.createElement('div');
    this.scroller.className = 'bo-doc-scroller';
    this.scroller.tabIndex = 0;
    this.scroller.setAttribute('role', 'document');
    this.scroller.style.cssText =
      'position:relative;overflow:auto;width:100%;height:100%;outline:none;';
    this.content = document.createElement('div');
    this.content.style.cssText = `position:relative;display:flex;flex-direction:column;align-items:center;gap:${this.opts.pageGap}px;padding:${this.opts.pageGap}px 0;min-width:min-content;`;
    this.scroller.appendChild(this.content);
    host.appendChild(this.scroller);
    this.ime = new ImeInput(this.scroller, (e) => this.opts.onInput?.(e), opts.inputLabel);
    this.a11y = new DocMirror(this.scroller, engine, opts.mirrorLabels, this.ime.element);
    this.scroller.addEventListener('scroll', this.schedule);
    this.scroller.addEventListener('wheel', this.onWheel, { passive: false });
    this.scroller.addEventListener('mousedown', this.onMouseDown);
    this.scroller.addEventListener('contextmenu', this.onContextMenu);
    window.addEventListener('mousemove', this.onMouseMove);
    window.addEventListener('mouseup', this.onMouseUp);
    window.addEventListener('resize', this.schedule);
    this.watchDpr();
    this.offTextScale = onTextScaleChange(this.onTextScale);
  }

  get zoom(): number {
    return this.zoomValue;
  }

  /** Show a newly opened document. */
  setDocument(info: DocInfo): void {
    this.images.clear();
    this.buildSlots(info);
    this.scroller.scrollTop = 0;
    this.a11y.invalidate();
    this.schedule();
  }

  /** The caret moved (`edited`: by an edit): the screen-reader mirror follows it. */
  setAccessibleCaret(focus: { p: number; o: number }, edited: boolean): void {
    this.a11y.select(focus, edited);
  }

  private makeSlot(i: number): PageSlot {
    const el = document.createElement('div');
    el.className = 'bo-page';
    el.dataset.page = String(i + 1);
    // A labelled group (an aria-label needs a role): the page's pictures and marks inside.
    el.setAttribute('role', 'group');
    el.setAttribute('aria-label', this.opts.pageLabel?.(i + 1) ?? `page ${i + 1}`);
    el.style.cssText =
      'position:relative;background:#fff;box-shadow:0 1px 3px rgba(0,0,0,.25),0 0 0 1px rgba(0,0,0,.06);flex:none;cursor:text;';
    this.stylePage(el, i);
    const overlay = document.createElement('div');
    overlay.className = 'bo-overlay';
    overlay.style.cssText = 'position:absolute;inset:0;z-index:2;pointer-events:none;';
    el.appendChild(overlay);
    const markup = document.createElement('div');
    markup.className = 'bo-markup';
    markup.style.cssText = 'position:absolute;left:0;top:0;z-index:3;pointer-events:none;';
    el.appendChild(markup);
    this.content.appendChild(el);
    return { el, overlay, markup, markupWidth: 0, canvas: null, renderedAt: null };
  }

  private buildSlots(info: DocInfo): void {
    this.info = info;
    this.lists.clear();
    this.content.replaceChildren();
    this.slots = info.pages.map((_, i) => this.makeSlot(i));
    this.currentPage = -1;
    this.namedPage = -1;
    this.layoutSlots();
    const page = info.pages[0]?.width;
    if (this.opts.fitNarrow && this.zoomValue === 1 && page) {
      const room = this.scroller.clientWidth - 2 * this.opts.pageGap - 16;
      if (room > 0 && page * pxPerPt() > room) this.fitWidth();
    }
  }

  /**
   * Repaint after an edit: only the `dirty` pages (whose content changed, as
   * reported by the engine's incremental layout) are fetched and drawn again.
   * A changed page count adds or removes slots at the end and keeps the others
   * with their display lists and canvases (scroll position is kept).
   */
  refresh(info: DocInfo, dirty: number[]): void {
    const old = this.info;
    if (!old) {
      this.buildSlots(info);
    } else {
      const top = this.scroller.scrollTop;
      this.info = info;
      while (this.slots.length > info.pages.length) {
        this.slots.pop()?.el.remove();
        this.lists.delete(this.slots.length);
      }
      while (this.slots.length < info.pages.length) {
        this.slots.push(this.makeSlot(this.slots.length));
      }
      info.pages.forEach((p, i) => {
        const o = old.pages[i];
        if (o && (o.width !== p.width || o.height !== p.height)) this.invalidate(i);
      });
      if (old.pages.length !== info.pages.length) this.currentPage = -1;
      this.layoutSlots();
      this.scroller.scrollTop = top;
    }
    for (const i of dirty) this.invalidate(i);
    // Typing latency: ask for the changed pages in view at once (before the next frame and
    // before the screen-reader mirror's query), so they are ready when the frame paints.
    if (dirty.length && this.slots.length) {
      const [first, last] = this.visibleRange();
      for (const i of dirty) if (i >= first && i <= last) void this.pageList(i).catch(() => {});
    }
    if (dirty.length) {
      this.a11y.invalidate();
      // Fetching/painting is asynchronous, but need not wait for an extra animation frame.
      cancelAnimationFrame(this.frame);
      void this.update().catch(() => {});
    } else {
      this.schedule();
    }
  }

  /** Forget page `i`'s display list and drawing. */
  private invalidate(i: number): void {
    this.lists.delete(i);
    const s = this.slots[i];
    if (s) s.renderedAt = null;
  }

  /** Show the caret (collapsed selection) or the selection rectangles. */
  setSelection(caret: CaretRect | null, rects: SelRect[], scrollIntoView = true): void {
    this.caret = caret;
    this.lastRects = rects;
    for (const s of this.slots) s.overlay.replaceChildren();
    const k = this.pxPerPoint;
    this.drawSpeechMarks(k);
    this.drawFindMarks(k);
    this.drawRegionMarks(k);
    this.drawMathMarks(k);
    this.drawControlFrame(k);
    this.drawObjectFrames(k);
    this.drawObjectHandles(k);
    this.drawStoryFrame(k);
    // An object shows its handles; only text is shaded.
    for (const r of this.handles?.sizes ? [] : rects) {
      const slot = this.slots[r.page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = 'bo-sel';
      d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
      slot.overlay.appendChild(d);
    }
    if (caret && rects.length === 0) {
      const slot = this.slots[caret.page];
      if (slot) {
        // One caret element, moved: what reads it (tests, assistive tools) never holds a
        // node that a later selection update has thrown away.
        const c = (this.caretEl ??= document.createElement('div'));
        c.className = 'bo-caret';
        c.dataset.testid = 'caret';
        c.style.left = `${caret.x * k}px`;
        c.style.top = `${caret.y * k}px`;
        c.style.height = `${caret.h * k}px`;
        // A selected object has its handles instead of a caret.
        c.style.visibility = this.handles?.sizes ? 'hidden' : '';
        slot.overlay.appendChild(c);
        // The caret shows at once where it moved to (the blink starts over).
        for (const a of c.getAnimations?.() ?? []) a.currentTime = 0;
      }
    }
    this.drawPeers(k);
    this.drawSpelling(k);
    this.drawDictationPreview(k);
    if (caret) {
      const slot = this.slots[caret.page];
      if (slot) {
        const x = this.content.offsetLeft + slot.el.offsetLeft + caret.x * k;
        const y = this.content.offsetTop + slot.el.offsetTop + caret.y * k;
        this.ime.moveTo(x, y, caret.h * k);
        if (scrollIntoView && !this.objectInView()) {
          const h = caret.h * k;
          const st = this.scroller.scrollTop;
          const vh = this.scroller.clientHeight;
          // Upwards on the first page: its top comes into view with the caret when both fit.
          if (y < st) this.scroller.scrollTop = caret.page === 0 && y + h <= vh ? 0 : y - 24;
          else if (y + h > st + vh) this.scroller.scrollTop = y + h - vh + 24;
          // Across too, for a window narrower than the page: the caret is brought a third of
          // the width inside the view, as the desktop word processor does.
          const sl = this.scroller.scrollLeft;
          const vw = this.scroller.clientWidth;
          if (x < sl || x > sl + vw - 8) this.scroller.scrollLeft = Math.max(0, x - vw / 3);
        }
      }
    }
    this.namePage();
  }

  /**
   * The page the status bar names: the caret's while the caret is in view, else the topmost
   * page in view (measured black-box in the desktop word processor).
   */
  private namePage(): void {
    if (this.currentPage < 0) return;
    let page = this.currentPage;
    const c = this.caret;
    const slot = c && this.slots[c.page];
    if (c && slot) {
      const k = this.pxPerPoint;
      const y = this.content.offsetTop + slot.el.offsetTop + c.y * k - this.scroller.scrollTop;
      if (y + c.h * k > 0 && y < this.scroller.clientHeight) page = c.page;
    }
    if (page === this.namedPage) return;
    this.namedPage = page;
    this.opts.onPageChange?.(page);
  }

  /**
   * Dictation: the interim text, underlined, at the caret — only drawn, not in the document
   * (`null` hides it).
   */
  setDictationPreview(text: string | null): void {
    if (text === this.dictationPreview) return;
    this.dictationPreview = text || null;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawDictationPreview(k: number): void {
    const caret = this.caret;
    const text = this.dictationPreview;
    if (!caret || !text) return;
    const slot = this.slots[caret.page];
    if (!slot) return;
    const d = document.createElement('div');
    d.className = 'bo-dictation-preview';
    d.dataset.testid = 'dictation-preview';
    d.textContent = text;
    const h = caret.h * k;
    d.style.cssText =
      `position:absolute;left:${caret.x * k}px;top:${caret.y * k}px;height:${h}px;` +
      `line-height:${h}px;font-size:${Math.max(8, h * 0.72)}px;white-space:pre;` +
      'pointer-events:none;color:#555;background:rgba(255,255,255,0.85);' +
      'text-decoration:underline dotted;text-underline-offset:2px;padding:0 1px;';
    slot.overlay.appendChild(d);
  }

  /**
   * The frame of the content control around the caret, with its title in a tab above it
   * (ECMA-376 Part 1, §17.5.2.1 alias); `[]` hides it.
   */
  setControlFrame(
    rects: SelRect[],
    title: string | null,
    look: {
      appearance?: string | null;
      color?: string | null;
      /** A button beside the title (a contents table: "Update Table…"). */
      action?: { label: string; run: () => void } | null;
    } = {},
  ): void {
    const action = look.action ?? null;
    const appearance = look.appearance ?? null;
    const color = look.color ?? null;
    const same =
      title === this.controlFrame.title &&
      appearance === this.controlFrame.appearance &&
      color === this.controlFrame.color &&
      action?.label === this.controlFrame.action?.label &&
      rects.length === this.controlFrame.rects.length &&
      rects.every((r, i) => {
        const o = this.controlFrame.rects[i];
        return !!o && o.page === r.page && o.x === r.x && o.y === r.y && o.w === r.w && o.h === r.h;
      });
    if (same) return;
    this.controlFrame = { rects, title, appearance, color, action };
    this.setSelection(this.caret, this.lastRects, false);
  }

  /**
   * [MS-DOCX] w15:appearance: `hidden` draws nothing, `tags` a start and an end tag (with the
   * title) instead of the box; w15:color colours the frame.
   */
  private drawControlFrame(k: number): void {
    const { appearance, color } = this.controlFrame;
    if (appearance === 'hidden') return;
    const hex = color && /^[0-9A-Fa-f]{6}$/.test(color) ? `#${color}` : null;
    if (appearance === 'tags') {
      const rects = this.controlFrame.rects;
      const first = rects[0];
      const last = rects[rects.length - 1];
      if (!first || !last) return;
      const tag = (r: SelRect, end: boolean) => {
        const slot = this.slots[r.page];
        if (!slot) return;
        const d = document.createElement('div');
        d.className = 'bo-cc-tag';
        d.dataset.testid = end ? 'control-tag-end' : 'control-tag-start';
        d.textContent = `${end ? '/' : ''}${this.controlFrame.title ?? ''}`;
        const h = r.h * k;
        d.style.cssText =
          `top:${r.y * k}px;height:${h}px;line-height:${h}px;` +
          (end ? `left:${(r.x + r.w) * k + 1}px;` : `right:calc(100% - ${r.x * k - 1}px);`) +
          (hex ? `border-color:${hex};color:${hex};` : '');
        slot.overlay.appendChild(d);
      };
      tag(first, false);
      tag(last, true);
      return;
    }
    // One box per page around the control's rectangles.
    const boxes = new Map<number, { x0: number; y0: number; x1: number; y1: number }>();
    for (const r of this.controlFrame.rects) {
      const b = boxes.get(r.page);
      boxes.set(
        r.page,
        b
          ? {
              x0: Math.min(b.x0, r.x),
              y0: Math.min(b.y0, r.y),
              x1: Math.max(b.x1, r.x + r.w),
              y1: Math.max(b.y1, r.y + r.h),
            }
          : { x0: r.x, y0: r.y, x1: r.x + r.w, y1: r.y + r.h },
      );
    }
    let first = true;
    for (const [page, b] of boxes) {
      const slot = this.slots[page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = 'bo-cc-frame';
      d.dataset.testid = 'control-frame';
      const pad = 2;
      d.style.cssText =
        `left:${b.x0 * k - pad}px;top:${b.y0 * k - pad}px;` +
        `width:${(b.x1 - b.x0) * k + 2 * pad}px;height:${(b.y1 - b.y0) * k + 2 * pad}px;` +
        (hex ? `border-color:${hex};` : '');
      if (hex) d.dataset.color = hex;
      if (first && this.controlFrame.title) {
        const tab = document.createElement('div');
        tab.className = 'bo-cc-title';
        tab.dataset.testid = 'control-frame-title';
        tab.textContent = this.controlFrame.title;
        if (hex) tab.style.borderColor = hex;
        const { action } = this.controlFrame;
        if (action) tab.appendChild(this.frameButton(action));
        d.appendChild(tab);
      }
      first = false;
      slot.overlay.appendChild(d);
    }
  }

  /** The button of a frame's title tab; pressing it leaves the caret where it is. */
  private frameButton(action: { label: string; run: () => void }): HTMLElement {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'bo-cc-action';
    b.dataset.testid = 'control-frame-action';
    b.textContent = action.label;
    for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'dblclick'])
      b.addEventListener(type, (e) => {
        e.preventDefault();
        e.stopPropagation();
      });
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      action.run();
    });
    return b;
  }

  /** Highlight every find match (drawn under the selection); `[]` clears. */
  setFindHighlights(rects: SelRect[]): void {
    // Clearing nothing (after every edit) does not redraw the selection overlay.
    if (rects.length === 0 && this.findMarks.length === 0) return;
    this.findMarks = rects;
    this.setSelection(this.caret, this.lastRects, false);
  }

  /** Frames around the drawing objects picked together (Ctrl+click), before they are grouped. */
  setObjectFrames(rects: SelRect[]): void {
    if (rects.length === 0 && this.objectFrames.length === 0) return;
    this.objectFrames = rects;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private story: StoryFrame | null = null;

  /**
   * An open header or footer: dashed lines bound the text of the document, which is faded (or
   * left out), and a tag on the edited page names the header or footer; `null` when closed.
   */
  setStoryFrame(f: StoryFrame | null): void {
    if (!f && !this.story) return;
    this.story = f;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawStoryFrame(k: number): void {
    const f = this.story;
    if (!f) return;
    this.slots.forEach((slot, i) => {
      const height = this.info?.pages[i]?.height ?? 0;
      const h = height - f.top - f.bottom;
      if (h <= 0) return;
      const d = document.createElement('div');
      d.className = 'bo-story-body';
      d.dataset.testid = 'hf-frame';
      d.dataset.text = f.showText ? 'faded' : 'hidden';
      d.style.cssText = `top:${f.top * k}px;height:${h * k}px;`;
      d.style.clipPath = clipAround(
        (this.info?.pages[i]?.width ?? 0) * k,
        h * k,
        // One point more: the line around the object.
        (f.objects ?? [])
          .filter((r) => r.page === i)
          .map((r) => ({
            x: (r.x - 1) * k,
            y: (r.y - 1 - f.top) * k,
            w: (r.w + 2) * k,
            h: (r.h + 2) * k,
          })),
      );
      if (i === f.page) {
        const tag = document.createElement('span');
        tag.className = 'bo-story-tag';
        tag.dataset.testid = 'hf-kind';
        tag.dataset.edge = f.edge;
        tag.textContent = f.label;
        d.appendChild(tag);
      }
      slot.overlay.appendChild(d);
    });
  }

  /** A selected object stands in view: the caret of its anchor may be far from it, and the view
   * does not leave the object for that. */
  private objectInView(): boolean {
    const f = this.handles?.sizes ? this.handles.frame : null;
    const slot = f && this.slots[f.page];
    if (!f || !slot) return false;
    const k = this.pxPerPoint;
    const y = this.content.offsetTop + slot.el.offsetTop + f.y * k - this.scroller.scrollTop;
    return y + f.h * k > 0 && y < this.scroller.clientHeight;
  }

  private handles: {
    frame: SelRect;
    sizes: boolean;
    turn?: ObjectTurn;
    guides?: { x: number[]; y: number[] };
  } | null = null;

  /**
   * The selected drawing object: its frame, with the eight sizing handles unless its text is
   * edited (`sizes: false`), and the turning handle when it has a `turn`; `null` when there is
   * none. `guides`: lines over the whole page at which a dragged object stopped (points).
   */
  setObjectHandles(
    frame: SelRect | null,
    sizes = true,
    turn?: ObjectTurn,
    guides?: { x: number[]; y: number[] },
  ): void {
    if (!frame && !this.handles) return;
    this.handles = frame && { frame, sizes, turn, guides };
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawObjectHandles(k: number): void {
    const h = this.handles;
    const slot = h && this.slots[h.frame.page];
    if (!h || !slot) return;
    const { x, y, w, h: height } = h.frame;
    for (const axis of ['x', 'y'] as const)
      for (const at of h.guides?.[axis] ?? []) {
        const line = document.createElement('div');
        line.className = 'bo-guide';
        line.dataset.testid = `align-guide-${axis}`;
        line.style.cssText =
          axis === 'x' ? `left:${at * k}px;top:0;bottom:0;` : `top:${at * k}px;left:0;right:0;`;
        slot.overlay.appendChild(line);
      }
    const d = document.createElement('div');
    d.className = 'bo-object-handles';
    d.dataset.testid = 'object-handles';
    d.style.cssText = `left:${x * k}px;top:${y * k}px;width:${w * k}px;height:${height * k}px;`;
    const degrees = h.turn?.degrees ?? 0;
    if (degrees) d.style.transform = `rotate(${degrees}deg)`;
    if (h.sizes)
      for (const [fx, fy] of OBJECT_HANDLES) {
        const dot = document.createElement('span');
        dot.style.cssText = `left:${fx * 100}%;top:${fy * 100}%;cursor:${sizeCursor(fx, fy, degrees)};`;
        d.appendChild(dot);
      }
    if (h.sizes && h.turn) {
      const knob = document.createElement('i');
      knob.className = 'bo-object-knob';
      knob.dataset.testid = 'object-knob';
      knob.dataset.side = h.turn.knob;
      knob.style.setProperty('--bo-knob-gap', `${KNOB_GAP * k}px`);
      d.appendChild(knob);
    }
    slot.overlay.appendChild(d);
  }

  private drawObjectFrames(k: number): void {
    for (const r of this.objectFrames) {
      const slot = this.slots[r.page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = 'bo-object-frame';
      d.dataset.testid = 'object-frame';
      d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
      slot.overlay.appendChild(d);
    }
  }

  private drawFindMarks(k: number): void {
    for (const r of this.findMarks) {
      const slot = this.slots[r.page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = 'bo-find';
      d.dataset.testid = 'find-highlight';
      d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
      slot.overlay.appendChild(d);
    }
  }

  /**
   * Read aloud: highlight the word being spoken (and its paragraph lightly), scrolling the word
   * into view when `follow`; empty arrays clear.
   */
  setSpeechHighlights(word: SelRect[], para: SelRect[], follow = true): void {
    this.speechMarks = { word, para };
    this.setSelection(this.caret, this.lastRects, false);
    const r = word[0];
    const slot = r && this.slots[r.page];
    if (!follow || !r || !slot) return;
    const k = this.pxPerPoint;
    const y = this.content.offsetTop + slot.el.offsetTop + r.y * k;
    const h = r.h * k;
    const st = this.scroller.scrollTop;
    const vh = this.scroller.clientHeight;
    if (y < st || y + h > st + vh) this.scroller.scrollTop = Math.max(0, y - vh / 3);
  }

  private drawSpeechMarks(k: number): void {
    const draw = (rects: SelRect[], cls: string) => {
      for (const r of rects) {
        const slot = this.slots[r.page];
        if (!slot) continue;
        const d = document.createElement('div');
        d.className = cls;
        d.dataset.testid = cls;
        d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
        slot.overlay.appendChild(d);
      }
    };
    draw(this.speechMarks.para, 'bo-speech-para');
    draw(this.speechMarks.word, 'bo-speech-word');
  }

  /** Highlight the editable regions of a protected document; `[]` clears. */
  setRegionHighlights(rects: SelRect[]): void {
    this.regionMarks = rects;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawRegionMarks(k: number): void {
    for (const r of this.regionMarks) {
      const slot = this.slots[r.page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = 'bo-region';
      d.dataset.testid = 'region-highlight';
      d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
      slot.overlay.appendChild(d);
    }
  }

  /** The equation being edited in place: a light box around it and dotted empty slots; `null`
   * clears (drawn with the selection overlay, never printed). */
  setMathMarks(m: MathState | null): void {
    this.mathMarks = m;
  }

  private drawMathMarks(k: number): void {
    const m = this.mathMarks;
    if (!m) return;
    const draw = (r: SelRect, cls: string, reuse?: HTMLDivElement) => {
      const slot = this.slots[r.page];
      if (!slot) return;
      const d = reuse ?? document.createElement('div');
      d.className = cls;
      d.dataset.testid = cls;
      d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;`;
      slot.overlay.appendChild(d);
    };
    // The zone box is kept across redraws like the caret.
    draw(m.zone, 'bo-math-zone', (this.mathZoneEl ??= document.createElement('div')));
    for (const p of m.placeholders) draw(p, 'bo-math-slot');
  }

  /** Underline misspelt words (drawn with the selection overlay). */
  setSpelling(marks: SpellMark[]): void {
    this.spelling = marks;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawSpelling(k: number): void {
    for (const m of this.spelling) {
      const slot = this.slots[m.page];
      if (!slot) continue;
      const d = document.createElement('div');
      d.className = m.grammar ? 'bo-spell bo-grammar' : 'bo-spell';
      d.dataset.testid = m.grammar ? 'grammar-mark' : 'spell-mark';
      d.style.cssText = `left:${m.x * k}px;top:${m.y * k}px;width:${m.w * k}px;`;
      slot.overlay.appendChild(d);
    }
  }

  /** Show collaborators' carets and selections (drawn with the own selection). */
  setPeers(peers: PeerMark[]): void {
    this.peers = peers;
    this.setSelection(this.caret, this.lastRects, false);
  }

  private drawPeers(k: number): void {
    // Margin bars: one per collaborator, side by side when they share a paragraph.
    const bars = new Map<string, number>();
    for (const p of this.peers) {
      const b = p.para;
      const slot = b ? this.slots[b.page] : undefined;
      if (!b || !slot) continue;
      const at = `${b.page}:${Math.round(b.y)}`;
      const n = bars.get(at) ?? 0;
      bars.set(at, n + 1);
      const el = document.createElement('div');
      el.className = 'bo-peer-bar';
      el.dataset.testid = 'peer-bar';
      el.setAttribute('role', 'img');
      el.setAttribute('aria-label', p.paraLabel ?? p.label);
      el.title = p.paraLabel ?? p.label;
      const left = Math.max(2, b.x * k - 12 - n * 6);
      el.style.cssText = `left:${left}px;top:${b.y * k}px;height:${Math.max(b.h * k, 4)}px;background:${p.color};`;
      if (n === 0) {
        const tag = document.createElement('span');
        tag.className = 'bo-peer-bar-name';
        tag.textContent = p.name;
        tag.style.background = p.color;
        el.appendChild(tag);
      }
      slot.overlay.appendChild(el);
    }
    for (const p of this.peers) {
      for (const r of p.rects) {
        const slot = this.slots[r.page];
        if (!slot) continue;
        const d = document.createElement('div');
        d.className = 'bo-peer-sel';
        d.style.cssText = `left:${r.x * k}px;top:${r.y * k}px;width:${r.w * k}px;height:${r.h * k}px;background:${p.color};`;
        slot.overlay.appendChild(d);
      }
      const c = p.caret;
      const slot = c ? this.slots[c.page] : undefined;
      if (!c || !slot) continue;
      const el = document.createElement('div');
      el.className = 'bo-peer-caret';
      el.dataset.testid = 'peer-caret';
      el.setAttribute('role', 'img');
      el.setAttribute('aria-label', p.label);
      el.title = p.label;
      el.style.cssText = `left:${c.x * k}px;top:${c.y * k}px;height:${c.h * k}px;background:${p.color};`;
      const tag = document.createElement('span');
      tag.className = 'bo-peer-name';
      tag.textContent = p.name;
      tag.style.background = p.color;
      el.appendChild(tag);
      slot.overlay.appendChild(el);
    }
  }

  /** Page and point (points) under the pointer, of the nearest page beside them. */
  pointAt(e: { clientX: number; clientY: number }): { page: number; x: number; y: number } | null {
    const k = this.pxPerPoint;
    let best: { page: number; x: number; y: number; d: number } | null = null;
    this.slots.forEach((s, i) => {
      const r = s.el.getBoundingClientRect();
      const d =
        e.clientY < r.top ? r.top - e.clientY : e.clientY > r.bottom ? e.clientY - r.bottom : 0;
      if (!best || d < best.d)
        best = { page: i, x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k, d };
    });
    if (!best) return null;
    const { page, x, y } = best;
    return { page, x, y };
  }

  private onContextMenu = (e: MouseEvent) => {
    if (!this.opts.onContextMenu) return;
    const p = this.pointAt(e);
    if (!p || !this.info) return;
    e.preventDefault();
    this.opts.onContextMenu({ ...p, clientX: e.clientX, clientY: e.clientY, target: e.target });
  };

  private onMouseDown = (e: MouseEvent) => {
    if (e.button !== 0) return;
    const p = this.pointAt(e);
    if (p && this.info) {
      e.preventDefault();
      this.dragging = true;
      this.opts.onPointer?.({
        type: 'down',
        ...p,
        shift: e.shiftKey,
        count: Math.min(3, e.detail || 1),
        ctrl: e.ctrlKey || e.metaKey,
        alt: e.altKey,
      });
    }
    this.ime.focus();
  };

  private onMouseMove = (e: MouseEvent) => {
    if (!this.dragging || (e.buttons & 1) === 0) return;
    const p = this.pointAt(e);
    if (p) this.opts.onPointer?.({ type: 'drag', ...p, shift: true, count: 1 });
  };

  private onMouseUp = (e: MouseEvent) => {
    if (!this.dragging) return;
    this.dragging = false;
    const p = this.pointAt(e);
    if (p)
      this.opts.onPointer?.({
        type: 'up',
        ...p,
        shift: e.shiftKey,
        count: 1,
        ctrl: e.ctrlKey || e.metaKey,
        clientX: e.clientX,
        clientY: e.clientY,
      });
  };

  /** Show pages as printed, as web layout strips or as draft (see {@link PageMode}). */
  setPageMode(mode: PageMode): void {
    if (mode === this.mode) return;
    this.mode = mode;
    this.content.dataset.mode = mode;
    const gap = mode === 'print' ? this.opts.pageGap : 0;
    this.content.style.gap = `${gap}px`;
    this.content.style.padding = mode === 'print' ? `${gap}px 0` : '0';
    this.slots.forEach((s, i) => this.stylePage(s.el, i));
    this.schedule();
  }

  get pageMode(): PageMode {
    return this.mode;
  }

  private stylePage(el: HTMLElement, i: number): void {
    const print = this.mode === 'print';
    el.style.boxShadow = print ? '0 1px 3px rgba(0,0,0,.25),0 0 0 1px rgba(0,0,0,.06)' : 'none';
    // Draft: a dashed line where a new page starts.
    el.style.borderTop = this.mode === 'draft' && i > 0 ? '1px dashed #9aa3b2' : '';
    el.style.boxSizing = 'content-box';
  }

  /** Width available to a web layout page, in points at the current zoom. */
  contentWidthPt(): number {
    // Room for a vertical scroll bar that the reflowed text may bring.
    return Math.max(1, this.scroller.clientWidth - 20) / this.pxPerPoint;
  }

  /** Number of pages shown. */
  get pageCount(): number {
    return this.slots.length;
  }

  /** Draw page `index` into `canvas`, `width` CSS pixels wide (page thumbnails). */
  async renderThumbnail(index: number, canvas: HTMLCanvasElement, width: number): Promise<void> {
    const list = await this.pageList(index);
    const glyphs = this.glyphs.ensure(list);
    // Attach a handler while image decoding is pending; awaiting still propagates errors.
    void glyphs.catch(() => {});
    await this.images.withPage(list, async () => {
      await glyphs;
      const dpr = window.devicePixelRatio || 1;
      const scale = (width / list.width) * dpr;
      canvas.width = Math.max(1, Math.round(list.width * scale));
      canvas.height = Math.max(1, Math.round(list.height * scale));
      canvas.style.width = `${width}px`;
      canvas.style.height = `${Math.round((width * list.height) / list.width)}px`;
      const ctx = canvas.getContext('2d');
      if (ctx) renderPage(ctx, list, this.glyphs, scale, this.images, { wholePixels: true });
    });
  }

  setZoom(z: number): void {
    const next = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(z * 100) / 100));
    if (next === this.zoomValue) return;
    this.relayoutSlots(() => {
      this.zoomValue = next;
    });
    this.opts.onZoomChange?.(next);
    this.schedule();
  }

  /** Size the pages anew (after `change`), the point at the viewport centre kept in place. */
  private relayoutSlots(change?: () => void): void {
    const cy =
      (this.scroller.scrollTop + this.scroller.clientHeight / 2) /
      Math.max(1, this.content.scrollHeight);
    change?.();
    this.layoutSlots();
    this.limitRow();
    // Rows of pages wrap anew with the zoom: the current page stays in view instead.
    const at = this.across > 1 ? this.slots[Math.max(0, this.currentPage)]?.el : undefined;
    this.scroller.scrollTop = at
      ? this.content.offsetTop + at.offsetTop - this.opts.pageGap
      : cy * this.content.scrollHeight - this.scroller.clientHeight / 2;
    this.redrawSelection();
  }

  /** Pages side by side in print layout (View › Multiple Pages); 1 = one column. */
  private across = 1;
  /** Never more than `across` pages in a row, however wide the window (Zoom › Many pages). */
  private exactly = false;

  get pagesAcross(): number {
    return this.across;
  }

  /**
   * Lay pages `n` across (wrapping rows) and zoom so that `n` whole pages fit the
   * viewport (View › One Page with 1, Multiple Pages with 2).
   */
  showPagesAcross(n: number, down = 1, exactly = false): void {
    const page = this.info?.pages[0];
    if (!page) return;
    this.across = Math.max(1, Math.floor(n));
    this.exactly = exactly && this.across > 1;
    this.sideways = false;
    this.content.style.padding = `${this.opts.pageGap}px 0`;
    const gap = this.opts.pageGap;
    this.content.style.flexDirection = this.across > 1 ? 'row' : 'column';
    this.content.style.flexWrap = this.across > 1 ? 'wrap' : 'nowrap';
    this.content.style.justifyContent = this.across > 1 ? 'center' : '';
    this.content.style.alignItems = this.across > 1 ? 'flex-start' : 'center';
    const w = page.width + (this.slots[0]?.markupWidth ?? 0);
    const byWidth =
      (this.scroller.clientWidth - (this.across + 1) * gap - 16) / (this.across * w * pxPerPt());
    const byHeight =
      (this.scroller.clientHeight - (down + 1) * gap) / (down * page.height * pxPerPt());
    this.setZoom(Math.min(byWidth, byHeight));
    this.limitRow();
    const at = this.slots[Math.max(0, this.currentPage)]?.el;
    // The gap above the page stays in view.
    if (at) this.scroller.scrollTop = this.content.offsetTop + at.offsetTop - gap;
  }

  private limitRow(): void {
    const w = parseFloat(this.slots[0]?.el.style.width ?? '') || 0;
    const most = this.across * w + (this.across - 1) * this.opts.pageGap;
    this.content.style.maxWidth = this.exactly && w > 0 ? `${Math.ceil(most) + 1}px` : '';
    this.content.style.margin = this.exactly ? '0 auto' : '';
  }

  /** View › Page Movement › Side to Side: one row of whole pages, scrolled sideways. */
  private sideways = false;

  get sideToSide(): boolean {
    return this.sideways;
  }

  setSideToSide(on: boolean): void {
    const page = this.info?.pages[0];
    if (!page) return;
    this.sideways = on;
    this.across = 1;
    this.exactly = false;
    this.content.style.flexDirection = on ? 'row' : 'column';
    this.content.style.flexWrap = 'nowrap';
    this.content.style.justifyContent = '';
    this.content.style.alignItems = on ? 'flex-start' : 'center';
    this.content.style.padding = on ? `${this.opts.pageGap}px` : `${this.opts.pageGap}px 0`;
    if (on) {
      this.setZoom(
        (this.scroller.clientHeight - 2 * this.opts.pageGap - 16) / (page.height * pxPerPt()),
      );
    }
    this.slots[Math.max(0, this.currentPage)]?.el.scrollIntoView({
      block: 'nearest',
      inline: 'start',
    });
  }

  /** Back to one column of pages. */
  private oneColumn(): void {
    if (this.across > 1 || this.sideways) {
      this.across = 1;
      this.exactly = false;
      this.sideways = false;
      this.content.style.padding = `${this.opts.pageGap}px 0`;
      this.content.style.flexDirection = 'column';
      this.content.style.flexWrap = 'nowrap';
      this.content.style.justifyContent = '';
      this.content.style.alignItems = 'center';
    }
  }

  /** Fit the text of the page, `left` points from its edge and `width` wide, into the viewport. */
  fitText(left: number, width: number): void {
    if (!this.info?.pages[0] || width <= 0) return;
    this.oneColumn();
    this.setZoom((this.scroller.clientWidth - 24) / (width * pxPerPt()));
    const page = this.slots[Math.max(0, this.currentPage)]?.el;
    if (page)
      this.scroller.scrollLeft +=
        page.getBoundingClientRect().left +
        left * pxPerPt() * this.zoomValue -
        this.scroller.getBoundingClientRect().left -
        12;
  }

  /** Fit page width (with its markup area) into the viewport. */
  fitWidth(): void {
    const page = this.info?.pages[0]?.width;
    if (!page) return;
    this.oneColumn();
    const w = page + (this.slots[0]?.markupWidth ?? 0);
    this.setZoom((this.scroller.clientWidth - 2 * this.opts.pageGap - 16) / (w * pxPerPt()));
  }

  /** Screen pixels per point. */
  get pxPerPoint(): number {
    return pxPerPt() * this.zoomValue;
  }

  /** Screen rectangle of a page (CSS pixels), or null when it does not exist. */
  pageRect(index: number): DOMRect | null {
    return this.slots[index]?.el.getBoundingClientRect() ?? null;
  }

  /** The element of a page: a layer over the page (the Draw tab) is put into it. */
  pageElement(index: number): HTMLElement | null {
    return this.slots[index]?.el ?? null;
  }

  /** The first and the last page in view. */
  get pagesInView(): readonly [number, number] {
    return this.visibleRange();
  }

  /** The loaded glyphs and pictures, for drawing a page elsewhere (the ink replay). */
  get stores(): { glyphs: GlyphStore; images: ImageStore } {
    return { glyphs: this.glyphs, images: this.images };
  }

  /** The top of the first page (Ctrl+Home), which its caret need not ask for. */
  scrollToStart(): void {
    this.scroller.scrollTop = 0;
  }

  /**
   * PageUp / PageDown: where the caret goes when the view moves by one screen (less the caret's
   * line, so the reader keeps the thread) and the scroll position then. The caret keeps its
   * place in the window; one scrolled out of view starts from the window's edge. `null` when
   * there is nothing to go by (no caret, no height, pages side by side).
   */
  screenStep(down: boolean): { page: number; y: number; scrollTop: number } | null {
    const caret = this.caret;
    const vh = this.scroller.clientHeight;
    const own = caret && this.slots[caret.page];
    if (!caret || !own || vh <= 0 || this.sideways) return null;
    const k = this.pxPerPoint;
    const line = caret.h * k;
    const step = Math.max(vh - line, vh / 2) * (down ? 1 : -1);
    const top = this.scroller.scrollTop;
    const base = this.content.offsetTop;
    const at = base + own.el.offsetTop + caret.y * k + line / 2;
    const y = Math.min(Math.max(at, top + line / 2), top + vh - line / 2) + step;
    // The page at that height, in the caret's column of pages; a gap belongs to the page after
    // it on the way (the last one past the end).
    const column = this.slots
      .map((s, page) => ({ page, el: s.el, top: base + s.el.offsetTop }))
      .filter((s) => Math.abs(s.el.offsetLeft - own.el.offsetLeft) < own.el.offsetWidth / 2);
    const hit = down
      ? (column.find((s) => y <= s.top + s.el.offsetHeight) ?? column.at(-1))
      : (column.filter((s) => y >= s.top).at(-1) ?? column[0]);
    if (!hit) return null;
    return { page: hit.page, y: (y - hit.top) / k, scrollTop: Math.max(0, top + step) };
  }

  /** The point (page, points) of the first or the last text the window shows. */
  windowEdge(end: boolean): { page: number; x: number; y: number } | null {
    const top = this.scroller.scrollTop - this.content.offsetTop;
    const at = top + (end ? this.scroller.clientHeight - EDGE_PX : EDGE_PX);
    const pages = this.slots.map((s, page) => ({ page, el: s.el }));
    const hit = end
      ? pages.filter((s) => s.el.offsetTop < at).at(-1)
      : pages.find((s) => s.el.offsetTop + s.el.offsetHeight > at);
    if (!hit) return null;
    const k = this.pxPerPoint;
    const y = Math.min(Math.max(at - hit.el.offsetTop, 0), hit.el.offsetHeight) / k;
    return { page: hit.page, x: end ? hit.el.offsetWidth / k : 0, y };
  }

  /** Scroll to a position of {@link screenStep}. */
  scrollToY(top: number): void {
    this.scroller.scrollTop = top;
  }

  scrollToPage(index: number): void {
    this.slots[index]?.el.scrollIntoView({ block: 'start' });
  }

  focus(): void {
    this.ime.focus();
  }

  private lastRects: SelRect[] = [];

  private redrawSelection(): void {
    this.setSelection(this.caret, this.lastRects, false);
  }

  dispose(): void {
    cancelAnimationFrame(this.frame);
    this.dprMedia?.removeEventListener('change', this.onDprChange);
    window.removeEventListener('resize', this.schedule);
    window.removeEventListener('mousemove', this.onMouseMove);
    window.removeEventListener('mouseup', this.onMouseUp);
    this.offTextScale();
    this.ime.dispose();
    this.a11y.dispose();
    this.scroller.remove();
    // Decoded pictures of the closed document (CORE-PERF-001: no leak across documents).
    this.images.clear();
  }

  // A window can cross monitors without changing its CSS size. Re-arm the query for the new
  // scale each time, so visible canvases are redrawn at the new physical pixel density.
  private watchDpr(): void {
    this.dprMedia?.removeEventListener('change', this.onDprChange);
    if (typeof window.matchMedia !== 'function') return;
    this.dprMedia = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
    this.dprMedia.addEventListener('change', this.onDprChange);
  }

  private onDprChange = () => {
    this.watchDpr();
    this.schedule();
  };

  /** The system's text size changed: the pages keep their size on screen. */
  private onTextScale = () => {
    this.relayoutSlots();
    this.schedule();
  };

  private onWheel = (e: WheelEvent) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    this.setZoom(this.zoomValue * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
  };

  /**
   * Show a page's backing store 1:1 on the device pixel grid. A page box is fractional at most
   * zoom/DPI combinations; stretching the canvas over it made the browser resample the whole
   * page, which blurred hinted text and one-pixel rules. The canvas keeps its exact pixel size
   * and moves by less than one device pixel so its top-left corner lands on a pixel boundary.
   */
  private alignToDevicePixels(slot: { el: HTMLElement; canvas: HTMLCanvasElement | null }): void {
    const canvas = slot.canvas;
    if (!canvas || !canvas.width) return;
    const dpr = window.devicePixelRatio || 1;
    const box = slot.el.getBoundingClientRect();
    const dx = (Math.round(box.left * dpr) - box.left * dpr) / dpr;
    const dy = (Math.round(box.top * dpr) - box.top * dpr) / dpr;
    const css =
      `position:absolute;left:${dx}px;top:${dy}px;` +
      `width:${canvas.width / dpr}px;height:${canvas.height / dpr}px;`;
    if (canvas.style.cssText !== css) canvas.style.cssText = css;
  }

  private layoutSlots(): void {
    if (!this.info) return;
    this.info.pages.forEach((p, i) => {
      const slot = this.slots[i];
      if (!slot) return;
      // Keep CSS dimensions fractional. Rounding here and again for the backing store can
      // scale the rendered page by more than a physical pixel at fractional DPI/zoom.
      slot.el.style.width = `${p.width * this.pxPerPoint}px`;
      slot.el.style.height = `${p.height * this.pxPerPoint}px`;
      // The view's page grows by its markup area (the page itself keeps its size).
      slot.el.style.marginRight = `${Math.round(slot.markupWidth * this.pxPerPoint)}px`;
      this.paintGrid(slot.overlay);
    });
  }

  /** View › Gridlines: a light drawing grid over the pages (not printed, not saved). */
  private grid = false;
  private gridSpec = DEFAULT_GRIDLINES;

  get gridlines(): boolean {
    return this.grid;
  }

  setGridlines(on: boolean, lines: Gridlines = DEFAULT_GRIDLINES): void {
    this.grid = on;
    this.gridSpec = lines;
    for (const slot of this.slots) this.paintGrid(slot.overlay);
  }

  private paintGrid(overlay: HTMLElement): void {
    // The lines stay inside the padding: what lies over the page is placed absolutely, so the
    // padding moves none of it.
    overlay.style.boxSizing = this.grid ? 'border-box' : '';
    overlay.style.backgroundOrigin = this.grid ? 'content-box' : '';
    overlay.style.backgroundClip = this.grid ? 'content-box' : '';
    if (!this.grid) {
      overlay.style.backgroundImage = '';
      overlay.style.padding = '';
      return;
    }
    const k = this.pxPerPoint;
    const { dx, dy, inset } = this.gridSpec;
    overlay.style.padding = inset.map((v) => `${v * k}px`).join(' ');
    const line = 'rgba(80,120,170,.22)';
    overlay.style.backgroundImage = `linear-gradient(to bottom, ${line} 1px, transparent 1px), linear-gradient(to right, ${line} 1px, transparent 1px)`;
    overlay.style.backgroundSize = `${dx * k}px ${dy * k}px`;
  }

  private schedule = () => {
    cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame(() => void this.update());
  };

  private visibleRange(): [number, number] {
    const top = this.scroller.scrollTop;
    const bottom = top + this.scroller.clientHeight;
    let first = -1;
    let last = -1;
    const left = this.scroller.scrollLeft;
    const right = left + this.scroller.clientWidth;
    this.slots.forEach((s, i) => {
      const y = s.el.offsetTop;
      const h = s.el.offsetHeight;
      const x = s.el.offsetLeft;
      const w = s.el.offsetWidth;
      // Side to side: pages share a row, so the horizontal extent decides.
      const seen = this.sideways ? x + w >= left && x <= right : y + h >= top && y <= bottom;
      if (seen) {
        if (first < 0) first = i;
        last = i;
      }
    });
    if (first < 0) return [0, Math.min(this.slots.length - 1, 0)];
    return [first, last];
  }

  /** Icons (simple markup) whose balloon is open. */
  private openMarkup = new Set<string>();

  /** Table gridlines and shaded merge fields: over the page picture, never printed. */
  private paintGuides(slot: PageSlot, list: PageDisplayList): void {
    const grid = list.grid ?? [];
    const fields = list.fields ?? [];
    slot.el.dataset.grid = String(grid.length);
    slot.el.dataset.fields = String(fields.length);
    const rules = list.rules ?? [];
    slot.el.dataset.rules = String(rules.length);
    if (!grid.length && !fields.length && !rules.length) {
      slot.guides?.remove();
      slot.guides = undefined;
      return;
    }
    const NS = 'http://www.w3.org/2000/svg';
    const svg = slot.guides ?? document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'bo-page-guides');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('viewBox', `0 0 ${list.width} ${list.height}`);
    svg.replaceChildren();
    const add = (tag: string, attrs: Record<string, string>) => {
      const el = document.createElementNS(NS, tag);
      for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
      svg.appendChild(el);
    };
    for (const [x, y, w, h] of fields)
      add('rect', { x: `${x}`, y: `${y}`, width: `${w}`, height: `${h}`, class: 'bo-merge-field' });
    if (grid.length)
      add('path', { d: grid.map(([a, b, c, d]) => `M${a} ${b}L${c} ${d}`).join('') });
    drawRuleMarks(svg, rules);
    if (!slot.guides) {
      slot.el.insertBefore(svg, slot.overlay);
      slot.guides = svg;
    }
  }

  private paintMarkup(slot: PageSlot, w: number, h: number, markup: PageMarkup | undefined): void {
    const width = markup?.width ?? 0;
    if (width !== slot.markupWidth) {
      slot.markupWidth = width;
      this.layoutSlots();
    }
    slot.el.dataset.markup = width > 0 ? 'true' : 'false';
    const draw = () =>
      drawMarkup(slot.markup, markup, {
        k: this.pxPerPoint,
        pageWidth: w,
        pageHeight: h,
        label: this.opts.markupLabel,
        open: this.openMarkup,
        onSelect: (m) => this.opts.onMarkupSelect?.({ ...m, page: this.slots.indexOf(slot) }),
        onToggle: draw,
      });
    draw();
  }

  private pageList(i: number): Promise<PageDisplayList> {
    let p = this.lists.get(i);
    if (!p) {
      p = this.engine.getPage(i);
      this.lists.set(i, p);
    }
    return p;
  }

  private async update(): Promise<void> {
    if (!this.info || this.slots.length === 0) return;
    this.opts.onViewport?.();
    const [first, last] = this.visibleRange();
    this.a11y.setRange(first, last);
    // Layout changes (window resize, sidebars) move pages by fractions of a pixel.
    for (let i = Math.max(0, first); i <= last; i++) {
      const slot = this.slots[i];
      if (slot) this.alignToDevicePixels(slot);
    }
    const from = Math.max(0, first - this.opts.overscan);
    const to = Math.min(this.slots.length - 1, last + this.opts.overscan);
    this.currentPage = first;
    this.namePage();
    // Release rendered surfaces and display lists far from the viewport. The engine can
    // reconstruct an evicted list when the user scrolls back to that page.
    this.slots.forEach((s, i) => {
      if (i < from - 2 || i > to + 2) {
        this.lists.delete(i);
        if (s.canvas) {
          // Release the backing store now, rather than waiting for WebView GC.
          s.canvas.width = 0;
          s.canvas.height = 0;
          s.canvas.remove();
          s.canvas = null;
          s.renderedAt = null;
        }
      }
    });
    const dpr = window.devicePixelRatio || 1;
    const key = `${this.pxPerPoint}@${dpr}`;
    await Promise.all(
      Array.from({ length: to - from + 1 }, (_, k) => from + k).map(async (i) => {
        const slot = this.slots[i];
        if (!slot || slot.renderedAt === key) return;
        const request = this.pageList(i);
        const list = await request;
        if (this.lists.get(i) !== request || this.slots[i] !== slot) return;
        const glyphs = this.glyphs.ensure(list);
        void glyphs.catch(() => {});
        await this.images.withPage(list, async () => {
          await glyphs;
          // A newer edit or another update may have replaced/painted this page meanwhile.
          if (
            this.lists.get(i) !== request ||
            this.slots[i] !== slot ||
            key !== `${this.pxPerPoint}@${window.devicePixelRatio || 1}` ||
            slot.renderedAt === key
          )
            return;
          const scale = this.pxPerPoint * dpr;
          // Formatting marks are painted over the image by this view, outside the native
          // display list: with marks shown (now or before) the page is drawn in full.
          const marks = list.marks?.length ?? 0;
          const base =
            slot.canvas && slot.nativeId != null && !marks && slot.el.dataset.marks === '0'
              ? slot.nativeId
              : undefined;
          let raster = await this.engine.getNativePageRaster?.(list, scale, base).catch(() => null);
          const fits = (r: NonNullable<typeof raster>) =>
            !r.band ||
            (r.band.width === r.width && r.band.height === r.height) ||
            (slot.canvas?.width === r.width && slot.canvas.height === r.height);
          if (raster && !fits(raster)) {
            // The canvas no longer matches (resized meanwhile): ask for the whole page.
            raster = await this.engine.getNativePageRaster?.(list, scale).catch(() => null);
          }
          // A native render is asynchronous too: discard it if an edit, zoom or resize won.
          if (
            this.lists.get(i) !== request ||
            this.slots[i] !== slot ||
            key !== `${this.pxPerPoint}@${window.devicePixelRatio || 1}` ||
            slot.renderedAt === key
          )
            return;
          const canvas = slot.canvas ?? document.createElement('canvas');
          const band = raster?.band ?? {
            left: 0,
            top: 0,
            width: raster?.width ?? 0,
            height: raster?.height ?? 0,
          };
          const partial =
            !!raster && (band.width !== raster.width || band.height !== raster.height);
          // Assigning a size clears the canvas: keep it when only a band is replaced.
          if (!partial) {
            canvas.width = raster?.width ?? Math.round(list.width * scale);
            canvas.height = raster?.height ?? Math.round(list.height * scale);
          }
          const ctx = canvas.getContext('2d');
          if (!ctx) return;
          if (raster) {
            if (band.width && band.height) {
              // Direct2D output is already opaque RGBA: wrap it without copying.
              const rgba = new Uint8ClampedArray(
                raster.pixels.buffer as ArrayBuffer,
                raster.pixels.byteOffset,
                raster.pixels.byteLength,
              );
              ctx.putImageData(new ImageData(rgba, band.width, band.height), band.left, band.top);
            }
          } else {
            renderPage(ctx, list, this.glyphs, scale, this.images, { wholePixels: true });
          }
          slot.nativeId = raster?.id ?? null;
          slot.el.dataset.renderer = raster ? 'direct2d' : 'canvas';
          if (marks) drawFormattingMarks(ctx, list.marks ?? [], scale);
          slot.el.dataset.marks = String(list.marks?.length ?? 0);
          this.paintGuides(slot, list);
          this.paintMarkup(slot, list.width, list.height, list.markup);
          if (!slot.canvas) {
            slot.el.insertBefore(canvas, slot.overlay);
            slot.canvas = canvas;
          }
          this.alignToDevicePixels(slot);
          slot.renderedAt = key;
          slot.el.dataset.rendered = 'true';
        });
      }),
    );
  }
}
