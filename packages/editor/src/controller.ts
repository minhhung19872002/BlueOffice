import type { ImeEvent, PagePointer } from '@blueoffice/canvas-host';
import type {
  BorderPen,
  ClipPayload,
  DocObject,
  DrawingInfo,
  EditCommand,
  EditResult,
  EngineHost,
  ClipboardAccess,
  ClipboardContent,
  SelRect,
} from '@blueoffice/platform';
import { CLIP_MIME, inTextBox, ownForm } from '@blueoffice/platform';
import { blockMotion, keyToCommand } from './keys';
import { ExtendSelection } from './extendSelection';
import type { DocShapeTool } from './shapeFormat/catalog';
import { keyOf } from './DocSelectionPane';
import { keySize, objectKey, type ObjectKeyAction } from './shapeFormat/objectKeys';
import { DOC_REPEATABLE, RepeatTracker } from './repeat';
import { clipboardHistory, type ClipboardHistory, type ClipItem } from './clipboard/history';
import { around, type Box, type Snap } from './objectAlign';
import { GRIP, dragged, handleAt, inFrame, knobSide, onKnob, turnTo } from './objectHandles';
import { CopyInFlight } from './clipboard/copyInFlight';
import { clipMark, withClipMark } from './clipboard/mark';
import {
  DEFAULT_PASTE,
  defaultChoice,
  fromBase64,
  toBase64,
  type DocPasteChoice,
  type DocPasteRecord,
  type PasteDefaults,
} from './clipboard/docPaste';
import type { PasteClip, PasteForm } from './PasteSpecialDialog';

/** What the controller needs from the view (DocumentView implements it). */
export interface EditView {
  refresh(info: EditResult['info'], dirty: number[]): void;
  setSelection(
    caret: EditResult['caret'],
    rects: EditResult['rects'],
    scrollIntoView?: boolean,
  ): void;
  /** The equation being edited in place (drawn with the next selection). */
  setMathMarks?(m: EditResult['math'] | null): void;
  /** Scroll to the top of the first page. */
  scrollToStart?(): void;
  /** One screen up / down: the page point the caret goes to and the scroll position then. */
  screenStep?(down: boolean): { page: number; y: number; scrollTop: number } | null;
  scrollToY?(top: number): void;
  /** Frame of the selected drawing object, with its sizing handles unless its text is edited. */
  setObjectHandles?(
    frame: SelRect | null,
    sizes?: boolean,
    turn?: import('@blueoffice/canvas-host').ObjectTurn,
    guides?: { x: number[]; y: number[] },
  ): void;
  /** The caret for the screen-reader mirror (`edited`: the result changed the document). */
  setAccessibleSelection?(focus: EditResult['selection']['focus'], edited: boolean): void;
}

/** How long a copy may take to reach the system clipboard (ms). */
const CLIPBOARD_WAIT = 5000;

/** Engine error of a click / `mathEnter` on an equation that cannot be edited in place (it is
 * selected instead; ADR-0015 addendum). */
export const MATH_UNSUPPORTED = 'mathUnsupported';

export { handleAt, resized } from './objectHandles';

/** The selection is exactly an equation (not the caret after one) and no equation is being
 * edited in place: Enter / a double click open the equation dialog for it. */
export function equationSelected(r: EditResult | null | undefined): boolean {
  if (!r?.equation || r.math) return false;
  const { anchor, focus } = r.selection;
  return anchor.p !== focus.p || anchor.o !== focus.o;
}

/**
 * Sends editing commands to the engine one at a time (the engine is the
 * single source of truth), applies each result to the view and reports it.
 * Mouse drags are coalesced so only the latest pointer position is sent.
 */
/** What a drawing pointer inserts: a shape, with what the Shapes gallery adds to it. */
type ShapeTool = Extract<EditCommand, { cmd: 'insertShape' }> &
  Partial<Pick<DocShapeTool, 'line' | 'then'>>;

/** The selection that is object `d`: one character of the text, three bytes of UTF-8. */
const objectSelection = (d: DrawingInfo): EditResult['selection'] => ({
  anchor: { p: d.para, o: d.at },
  focus: { p: d.para, o: d.at + 3 },
});

/** The commands of an operation that runs as one unit (`DocController.atomic`). */
export interface DocSteps {
  run(cmd: EditCommand): Promise<EditResult | null>;
  /** A read-only command: its answer changes nothing on the screen. */
  query(cmd: EditCommand): Promise<EditResult | null>;
  insertImage(bytes: Uint8Array, name: string): Promise<EditResult | null>;
}

/**
 * What palettes and dialogs ask when they open. The answer tells about the main text: put on the
 * screen, it would take the caret out of the text box or header being edited.
 */
const QUESTIONS: ReadonlySet<EditCommand['cmd']> = new Set([
  'design',
  'tocState',
  'captionState',
  'noteSetup',
  'clipForms',
]);

/** How far from a table line the eraser still takes it (points). */
const ERASER_REACH = 5;
/** Points between two looks along a stroke of Border Painter. */
const STROKE_STEP = 6;

/** A rectangle on a page, in points. */
export interface PageArea {
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * What the pointer draws: an object to insert, the Draw Table pencil and the eraser (on until
 * Esc), Border Painter and Border Sampler, or the link pointer of Create Link (one click).
 */
export type DrawTool =
  | Extract<EditCommand, { cmd: 'insertShape' }>
  | 'table'
  | 'eraser'
  | 'borderPainter'
  | 'borderSampler'
  | 'link'
  | 'select';

/** Bytes of an object in the index text (U+FFFC in UTF-8). */
const PICTURE_LEN = 3;

export class DocController {
  private queue: Promise<unknown> = Promise.resolve();
  private dragPending: EditCommand | null = null;
  private dragBusy = false;
  /** Last clip copied from this editor (internal format for lossless paste). */
  lastClip: ClipPayload | null = null;
  /** The last paste while it can still be redone in another mode (paste options). */
  lastPaste: DocPasteRecord | null = null;
  /** Default paste modes (BlueEditor loads the user's). */
  pasteDefaults: PasteDefaults = DEFAULT_PASTE;
  /** Clipboard history copies are added to. */
  history: ClipboardHistory = clipboardHistory;
  /** The copy still on its way to the system clipboard (pastes wait for it). */
  readonly copies = new CopyInFlight<ClipPayload>();
  private pasteListener: ((r: DocPasteRecord | null) => void) | null = null;
  /** Last repeatable edit (F4, CORE-UI-004). */
  readonly repeats = new RepeatTracker<EditCommand>(DOC_REPEATABLE);
  /** Opens the equation dialog for the selected equation (double click, Enter). */
  onEquationDialog: (() => void) | null = null;
  /** Asks what to delete of a selected block of cells (Backspace). */
  onDeleteCells: (() => void) | null = null;
  /** A plain click placed the caret / selection (the engine's answer); SmartArt shape picking. */
  onClicked: ((e: PagePointer, r: EditResult | null) => void) | null = null;
  /** A shape or text box was inserted. */
  onObjectDrawn: (() => void) | null = null;
  /** The objects picked together (Ctrl+click): a drag from one of them moves them all. */
  picked: () => readonly DocObject[] = () => [];
  /** Select Objects: a click (an empty area) or a frame dragged over the page. */
  onSelectArea: ((area: PageArea, add: boolean) => void) | null = null;
  /** The frame being dragged: where it started and its size so far. */
  private selectFrame: PageArea | null = null;
  /** The last result applied. */
  private last: EditResult | null = null;

  constructor(
    private readonly engine: EngineHost,
    private readonly view: EditView,
    private readonly clipboard: ClipboardAccess,
    private readonly onResult: (r: EditResult) => void,
    private readonly onError: (e: unknown) => void,
  ) {}

  /** The selection after the last command: current inside `atomic`, where nothing is queued. */
  get selection(): EditResult['selection'] | undefined {
    return this.last?.selection;
  }

  private apply(r: EditResult): EditResult {
    if (r.dirty.length || r.info) this.view.refresh(r.info, r.dirty);
    this.view.setMathMarks?.(r.math ?? null);
    this.trackDrawing(r);
    this.view.setSelection(r.caret, r.rects);
    this.view.setAccessibleSelection?.(r.selection.focus, r.dirty.length > 0);
    this.last = r;
    this.onResult(r);
    return r;
  }

  /** The drawing the last click selected, while the selection stays on it (queries omit it). */
  private drawing: { d: DrawingInfo; sel: string } | null = null;

  private trackDrawing(r: EditResult): void {
    const sel = JSON.stringify(r.selection);
    if (r.drawing) this.drawing = { d: r.drawing, sel };
    else if (this.drawing && this.drawing.sel !== sel) this.drawing = null;
    this.showHandles(!inTextBox(r.story));
  }

  private showHandles(sizes = true): void {
    const d = this.drawing?.d;
    this.view.setObjectHandles?.(
      d ? { page: d.page, x: d.x, y: d.y, w: d.w, h: d.h } : null,
      sizes,
      d && this.turnOf(d),
    );
  }

  /** Turn of `d` and the side of its turning handle, for the view; a group has none. */
  private turnOf(d: DrawingInfo, degrees = d.rotation) {
    return degrees === undefined ? undefined : { degrees, knob: knobSide(d) };
  }

  /** Show a result produced elsewhere (a collaborator's edit): no scrolling to the caret. */
  external(r: EditResult): void {
    if (r.dirty.length || r.info) this.view.refresh(r.info, r.dirty);
    this.view.setSelection(r.caret, r.rects, false);
    this.last = r;
    this.trackDrawing(r);
    this.onResult(r);
  }

  /** Generated texts follow the language of the interface; without a document only later ones. */
  setUiLanguage(language: string): Promise<void> {
    const p = this.queue.then(async () => {
      try {
        const r = await this.engine.command({ cmd: 'setUiLanguage', language });
        if (r.dirty.length) this.external(r);
      } catch {
        // No document is open: there is nothing to draw again.
      }
    });
    this.queue = p;
    return p;
  }

  /** Run a command after the previous ones (stamped with the host clock for revisions).
   * Any other edit or click ends the chance to change the last paste's mode. */
  run(cmd: EditCommand): Promise<EditResult | null> {
    if (QUESTIONS.has(cmd.cmd)) return this.query(cmd);
    this.setPaste(null);
    this.repeats.record(cmd);
    return this.exec(cmd);
  }

  /** Like {@link run}, for a command made from the state of the document (a size bigger than the
   * one there): `make` runs once the commands before are applied. */
  runWith(make: () => EditCommand): Promise<EditResult | null> {
    this.setPaste(null);
    const p = this.turn().then(() => {
      const cmd = make();
      this.repeats.record(cmd);
      return this.execNow(cmd);
    });
    this.queue = p;
    return p;
  }

  /** Send the last repeatable edit again at the current selection (F4); null when none. */
  repeat(): Promise<EditResult | null> {
    const c = this.repeats.get();
    if (!c) return Promise.resolve(null);
    this.setPaste(null);
    // The repeated text is not joined to what is typed next.
    this.repeats.endRun();
    return this.exec(c);
  }

  /** Default paste modes for new pastes. */
  setPasteDefaults(d: PasteDefaults): void {
    this.pasteDefaults = d;
  }

  /** Follow the last paste (paste options button). */
  onPasteChange(listener: ((r: DocPasteRecord | null) => void) | null): void {
    this.pasteListener = listener;
  }

  /** Counts what ends the chance to change the last paste's mode, asked for meanwhile or not. */
  private pasteEnds = 0;

  private setPaste(r: DocPasteRecord | null): void {
    if (r === null) this.pasteEnds += 1;
    if (r === null && this.lastPaste === null) return;
    this.lastPaste = r;
    this.pasteListener?.(r);
  }

  /** The end of the queue, after the pointer position a running drag still holds back: a press
   * or a key right after a quick drag acts on the whole selection. */
  private turn(): Promise<unknown> {
    const c = this.dragPending;
    this.dragPending = null;
    if (c) this.queue = this.queue.then(() => this.execNow(c));
    return this.queue;
  }

  /** `instead`, checked once the commands before are applied, can take the place of `cmd`. */
  private exec(cmd: EditCommand, instead?: () => boolean): Promise<EditResult | null> {
    const p = this.turn().then(() => (instead?.() ? null : this.execNow(cmd)));
    this.queue = p;
    return p;
  }

  /**
   * PageUp / PageDown: the view and the caret move by one screen, whatever the printed page.
   * The target is read in turn, from the caret the keys before it left.
   */
  private moveScreen(down: boolean, extend: boolean): Promise<EditResult | null> {
    this.setPaste(null);
    // A caret move ends the typed run F4 repeats.
    this.repeats.record({ cmd: 'move', motion: down ? 'pageDown' : 'pageUp', extend });
    const p = this.turn().then(async () => {
      const to = this.view.screenStep?.(down);
      if (!to) return this.execNow({ cmd: 'move', motion: down ? 'pageDown' : 'pageUp', extend });
      const { page, y, scrollTop } = to;
      try {
        const r = await this.engine.command({
          cmd: 'moveScreen',
          page,
          y,
          down,
          extend,
          now: Date.now(),
        });
        // Scrolled first: showing the caret then only corrects what is left.
        this.view.scrollToY?.(scrollTop);
        return this.apply(r);
      } catch (e) {
        this.onError(e);
        return null;
      }
    });
    this.queue = p;
    return p;
  }

  private async execNow(cmd: EditCommand): Promise<EditResult | null> {
    try {
      const r = this.apply(await this.engine.command({ ...cmd, now: Date.now() }));
      if (cmd.cmd === 'insertShape' && r.drawing && !r.error) this.onObjectDrawn?.();
      return r;
    } catch (e) {
      this.onError(e);
      return null;
    }
  }

  private atomics = 0;

  /** An operation of `atomic` is waiting or running: undo has something to wait for. */
  get inAtomic(): boolean {
    return this.atomics > 0;
  }

  /**
   * Runs an operation of several commands as one unit of the queue: keys pressed meanwhile
   * (typing, Ctrl+Z) wait for its end instead of landing between two of its steps. `job` only
   * uses the steps it is given; `run` of the controller would wait for `job` itself.
   */
  atomic<T>(job: (steps: DocSteps) => Promise<T>): Promise<T> {
    this.setPaste(null);
    return this.unit(job);
  }

  private unit<T>(job: (steps: DocSteps) => Promise<T>): Promise<T> {
    this.atomics += 1;
    const steps: DocSteps = {
      run: (cmd) => {
        this.repeats.record(cmd);
        return this.execNow(cmd);
      },
      query: (cmd) => this.queryNow(cmd),
      insertImage: (bytes, name) => this.insertImageNow(bytes, name),
    };
    const p = this.turn()
      .then(() => job(steps))
      .finally(() => (this.atomics -= 1));
    this.queue = p.catch(() => null);
    return p;
  }

  /** Run a read-only command (spelling marks) after the previous ones without applying its result:
   * the caret, selection and open header/note editor are left as the editing commands set them. */
  query(cmd: EditCommand): Promise<EditResult | null> {
    const p = this.turn().then(() => this.queryNow(cmd));
    this.queue = p;
    return p;
  }

  private async queryNow(cmd: EditCommand): Promise<EditResult | null> {
    try {
      return await this.engine.command({ ...cmd, now: Date.now() });
    } catch (e) {
      this.onError(e);
      return null;
    }
  }

  /** Insert a picture through the engine. */
  insertImage(bytes: Uint8Array, name: string): Promise<EditResult | null> {
    this.setPaste(null);
    const p = this.turn().then(() => this.insertImageNow(bytes, name));
    this.queue = p;
    return p;
  }

  /** A picture put in by hand stays selected, with its tools at hand. */
  async insertPicture(bytes: Uint8Array, name: string): Promise<void> {
    await this.atomic(async (s) => {
      const at = (await s.insertImage(bytes, name))?.selection.focus;
      if (!at?.o) return;
      const start = { p: at.p, o: at.o - PICTURE_LEN };
      await s.run({ cmd: 'selectDrawing', selection: { anchor: start, focus: at } });
    });
  }

  private async insertImageNow(bytes: Uint8Array, name: string): Promise<EditResult | null> {
    try {
      return this.apply(await this.engine.insertImage(bytes, name));
    } catch (e) {
      this.onError(e);
      return null;
    }
  }

  private drag(cmd: EditCommand): void {
    this.dragPending = cmd;
    if (this.dragBusy) return;
    this.dragBusy = true;
    const next = async () => {
      const c = this.dragPending;
      this.dragPending = null;
      if (c) await this.run(c);
      if (this.dragPending) await next();
      else this.dragBusy = false;
    };
    void next();
  }

  /**
   * Drop the dragged selection at page point `e`: the drop position comes from a click
   * there, then the selection is restored and moved (Ctrl: copied) — one undo step.
   */
  private dropText(e: PagePointer): void {
    const from = this.last?.selection;
    const ranges = this.last?.textRanges;
    if (!from) return;
    this.setPaste(null);
    const p = this.turn().then(async () => {
      try {
        const at = this.apply(
          await this.engine.command({
            cmd: 'click',
            page: e.page,
            x: e.x,
            y: e.y,
            extend: false,
            count: 1,
            now: Date.now(),
          }),
        );
        this.apply(
          await this.engine.command(
            ranges?.length
              ? { cmd: 'selectRanges', ranges }
              : { cmd: 'setSelection', selection: from },
          ),
        );
        return this.apply(
          await this.engine.command({ cmd: 'moveText', to: at.selection.focus, copy: !!e.ctrl }),
        );
      } catch (err) {
        this.onError(err);
        return null;
      }
    });
    this.queue = p;
  }

  /** Ctrl+click on a hyperlink: follow it (BlueEditor opens the target). */
  onFollowLink: ((target: string) => void) | null = null;

  /** A block (column) selection is being dragged (Alt held when the press started). */
  private blockDrag = false;
  /** Ctrl+Shift+F8 pressed: the arrows extend a block selection from the caret. */
  private blockKeys = false;

  /** F8: the selection is extended by the caret keys, a click or a typed character. */
  readonly extending = new ExtendSelection((on) => this.onExtending?.(on));
  onExtending: ((on: boolean) => void) | null = null;

  /** F8 (`grow`) and Shift+F8. */
  extendSelection(grow: boolean): Promise<void> {
    return this.atomic((s) => (grow ? this.extending.grow(s) : this.extending.shrink(s)));
  }

  /** Start a block selection at the caret, extended with the arrow keys (Ctrl+Shift+F8). */
  startBlockSelection(): void {
    this.blockKeys = true;
  }

  /** A press inside the selection: dragging it moves the text (Ctrl: copies it). */
  private textDrag: { moved: boolean } | null = null;

  /** Whether page point `e` lies in the selection's highlight. */
  private inSelection(e: PagePointer): boolean {
    const sel = this.last?.selection;
    if (!sel) return false;
    const { anchor: a, focus: f } = sel;
    // A collapsed selection (its highlight rects are other marks): nothing to drag.
    if (a.p === f.p && a.o === f.o) return false;
    return (this.last?.rects ?? []).some(
      (r) => r.page === e.page && e.x >= r.x && e.x <= r.x + r.w && e.y >= r.y && e.y <= r.y + r.h,
    );
  }

  /** A press on the selected drawing: dragging moves it, or resizes it from a handle. */
  private objectDrag: {
    d: DrawingInfo;
    x: number;
    y: number;
    handle: ReturnType<typeof handleAt>;
    /** From the turning handle: the side it is on. */
    knob?: 'top' | 'bottom';
    moved: boolean;
  } | null = null;

  /** A press on one of several picked objects: dragging moves all of them. */
  private picksDrag: {
    page: number;
    x: number;
    y: number;
    moved: boolean;
    /** Around those on the page of the press. */
    box: Box;
  } | null = null;

  /** Moves the picked objects by (`dx`, `dy`) points, one undo step. */
  private movePicked(dx: number, dy: number): Promise<void> {
    return this.moveObjects(this.picked().map((object) => ({ object, dx, dy })));
  }

  /** Where the object dragged to `box` stops: alignment guides, the drawing grid. */
  snap: ((page: number, box: Box, others: readonly Box[]) => Snap) | null = null;
  /** The objects a drag can stop at: the others of its page, asked for as it begins. */
  private near: Box[] = [];

  private lookAround(page: number, dragged: (o: DocObject) => boolean): void {
    this.near = [];
    void this.query({ cmd: 'docObjects' }).then((r) => {
      this.near = (r?.objects ?? []).flatMap((o) =>
        o.frame?.page === page && !o.hidden && !dragged(o) ? [o.frame] : [],
      );
    });
  }

  /** Moves objects, each by its own (`dx`, `dy`) points, one undo step. */
  moveObjects(moves: readonly { object: DocObject; dx: number; dy: number }[]): Promise<void> {
    return this.atomic(async (steps) => {
      const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
      try {
        for (const { object: o, dx, dy } of moves) {
          const { p, o: at } = o.selection.anchor;
          await steps.run({ cmd: 'setDrawingFrame', para: p, at, dx, dy });
        }
      } finally {
        if (depth !== null) await steps.run({ cmd: 'mergeHistory', since: depth });
      }
    });
  }

  /**
   * Insert › Shapes / Text Box: the next press on a page draws the object (Word's crosshair):
   * a drag gives its frame, a plain click the default size at that point. `onEnd` runs when
   * the object is drawn or drawing is cancelled.
   */
  private drawArmed: {
    cmd: DrawTool;
    onEnd: () => void;
    start?: { page: number; x: number; y: number };
  } | null = null;

  armDraw(cmd: DrawTool, onEnd: () => void): void {
    this.drawArmed?.onEnd();
    this.drawArmed = { cmd, onEnd };
  }

  /** Esc while drawing is armed: back to the I-beam without inserting. */
  cancelDraw(): boolean {
    const a = this.drawArmed;
    if (!a) return false;
    this.drawArmed = null;
    a.onEnd();
    return true;
  }

  /** The pencil, eraser, link or Select Objects pointer in use. */
  get drawTool(): Extract<DrawTool, string> | null {
    const cmd = this.drawArmed?.cmd;
    return typeof cmd === 'string' ? cmd : null;
  }

  get drawArming(): boolean {
    return this.drawArmed !== null;
  }

  /**
   * Inserts the armed object with its frame from `from` to `to` (page points); without them at
   * the caret, in its default size.
   */
  private async drawObject(
    steps: DocSteps,
    { then, line, ...cmd }: ShapeTool,
    from?: { page: number; x: number; y: number },
    to?: { x: number; y: number },
  ): Promise<void> {
    const [dx, dy] = from && to ? [to.x - from.x, to.y - from.y] : [0, 0];
    // A line can be level or upright.
    const drawn = line ? Math.hypot(dx, dy) >= 4 : Math.abs(dx) >= 4 && Math.abs(dy) >= 4;
    const width = drawn ? Math.max(1, Math.abs(dx)) : cmd.width;
    const height = drawn ? Math.max(1, Math.abs(dy)) : cmd.height;
    const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
    try {
      // The anchor goes to the paragraph under the press; the frame then moves to the point.
      // With a header or footer open it belongs there, wherever it is drawn.
      const kind = this.last?.story?.kind;
      if (from && kind !== 'header' && kind !== 'footer')
        await steps.run({
          cmd: 'click',
          page: from.page,
          x: from.x,
          y: from.y,
          extend: false,
          count: 1,
        });
      // At the caret: beside a selected object, not in its place.
      else if (this.drawing) await steps.run({ cmd: 'move', motion: 'right' });
      const r = await steps.run({ ...cmd, width, height });
      const d = r?.drawing;
      const left = from ? from.x + Math.min(0, drawn ? dx : 0) : d?.x;
      const top = from ? from.y + Math.min(0, drawn ? dy : 0) : d?.y;
      if (
        d &&
        d.anchored &&
        left !== undefined &&
        top !== undefined &&
        (d.x !== left || d.y !== top)
      ) {
        await steps.run({
          cmd: 'setDrawingFrame',
          para: d.para,
          at: d.at,
          dx: left - d.x,
          dy: top - d.y,
        });
      }
      if (d && (then?.length || line)) {
        // The commands act on the selected object.
        await steps.run({ cmd: 'selectDrawing', selection: objectSelection(d) });
        for (const c of then ?? []) await steps.run(c);
        if (line && drawn && dx < 0) await steps.run({ cmd: 'pictureFlip', axis: 'horizontal' });
        if (line && drawn && dy < 0) await steps.run({ cmd: 'pictureFlip', axis: 'vertical' });
      }
    } finally {
      if (depth !== null) await steps.run({ cmd: 'mergeHistory', since: depth });
    }
  }

  /**
   * Draw Table pencil stroke from `from` to `to` (page points), one undo step: outside a
   * table a box makes a one-cell table of that size; in a cell a vertical line splits it
   * into two columns and a horizontal one adds a row below.
   */
  private async drawTable(
    steps: DocSteps,
    from: { page: number; x: number; y: number },
    to: { x: number; y: number },
  ): Promise<void> {
    const dx = Math.abs(to.x - from.x);
    const dy = Math.abs(to.y - from.y);
    if (dx < 4 && dy < 4) return;
    const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
    try {
      const at = await steps.run({
        cmd: 'click',
        page: from.page,
        x: Math.min(from.x, to.x),
        y: Math.min(from.y, to.y),
        extend: false,
        count: 1,
      });
      if (at?.format?.table) {
        await steps.run({
          cmd: 'tableEdit',
          edit: dy > dx ? { kind: 'splitCell' } : { kind: 'insertRow', below: true },
        });
        return;
      }
      if (dx < 12 || dy < 6) return;
      const r = await steps.run({ cmd: 'insertTable', rows: 1, cols: 1 });
      if (!r?.format?.table) return;
      // Sizes in twips (20 per point).
      await steps.run({
        cmd: 'tableEdit',
        edit: { kind: 'columnWidth', twips: Math.round(dx * 20) },
      });
      await steps.run({
        cmd: 'tableEdit',
        edit: { kind: 'rowHeight', twips: Math.round(dy * 20) },
      });
    } finally {
      if (depth !== null) await steps.run({ cmd: 'mergeHistory', since: depth });
    }
  }

  /**
   * Eraser stroke from `from` to `to` (page points), one undo step: a line between two cells
   * goes away with the cells joined, a stroke across several joins them all, and a line at the
   * edge of the table loses its border.
   */
  private async eraseTable(
    steps: DocSteps,
    from: { page: number; x: number; y: number },
    to: { x: number; y: number },
  ): Promise<void> {
    const { page } = from;
    const probe = async (x: number, y: number) => {
      const r = await steps.run({ cmd: 'click', page, x, y, extend: false, count: 1 });
      const cell = r?.format?.table;
      if (!cell) return null;
      const c = r.caret;
      return {
        row: cell.row,
        col: cell.col,
        x,
        y,
        caretX: c?.x ?? x,
        caretY: c ? c.y + c.h / 2 : y,
      };
    };
    type Cell = NonNullable<Awaited<ReturnType<typeof probe>>>;
    const other = (a: Cell, b: Cell) => a.row !== b.row || a.col !== b.col;
    const join = async (a: Cell, b: Cell) => {
      await steps.run({ cmd: 'click', page, x: a.x, y: a.y, extend: false, count: 1 });
      await steps.run({ cmd: 'click', page, x: b.x, y: b.y, extend: true, count: 1 });
      await steps.run({ cmd: 'tableEdit', edit: { kind: 'mergeCells' } });
    };
    const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
    try {
      const a = await probe(from.x, from.y);
      const b = await probe(to.x, to.y);
      if (a && b && other(a, b)) {
        await join(a, b);
        return;
      }
      const x = (from.x + to.x) / 2;
      const y = (from.y + to.y) / 2;
      const found = await steps.run({ cmd: 'tableLineAt', page, x, y, reach: ERASER_REACH });
      const line = found?.rects[0];
      if (!line) return;
      // The cells on its two sides; a point beside the table gives the cell at its edge.
      const across = line.w > line.h;
      const off = ERASER_REACH;
      const before = await probe(across ? x : line.x - off, across ? line.y - off : y);
      const after = await probe(across ? x : line.x + off, across ? line.y + off : y);
      if (before && after && other(before, after)) {
        await join(before, after);
        return;
      }
      const cell = after ?? before;
      if (!cell) return;
      await probe(cell.x, cell.y);
      // The caret of the cell is on the inner side of the line.
      const inner = across ? cell.caretY > line.y : cell.caretX > line.x;
      const edge = across ? (inner ? 'top' : 'bottom') : inner ? 'left' : 'right';
      await steps.run({ cmd: 'tableEdit', edit: { kind: 'clearEdge', edge } });
    } finally {
      if (depth !== null) await steps.run({ cmd: 'mergeHistory', since: depth });
    }
  }

  /** The pen of Border Painter, and who takes the one of Border Sampler. */
  borderPen: () => BorderPen = () => ({ style: 'single', size: 4, color: null });
  onBorderSample: ((pen: BorderPen) => void) | null = null;
  /** A stroke of Border Painter is on its way: the selection moves only for it. */
  painting = false;

  /**
   * Border Painter: the lines of the cells along the stroke get the pen, one undo step. The
   * selection stays where it was.
   */
  private async paintBorders(
    steps: DocSteps,
    from: { page: number; x: number; y: number },
    to: { x: number; y: number },
  ): Promise<void> {
    const { page } = from;
    const length = Math.hypot(to.x - from.x, to.y - from.y);
    const level = Math.abs(to.x - from.x) >= Math.abs(to.y - from.y);
    const pen = this.borderPen();
    this.painting = true;
    const before = (await steps.run({ cmd: 'state' }))?.selection;
    const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
    const done = new Set<string>();
    try {
      const n = Math.ceil(length / STROKE_STEP);
      for (let i = 0; i <= n; i++) {
        const k = n ? i / n : 0;
        const x = from.x + (to.x - from.x) * k;
        const y = from.y + (to.y - from.y) * k;
        const found = await steps.run({ cmd: 'tableLineAt', page, x, y, reach: ERASER_REACH });
        const line = found?.rects[0];
        if (!line) continue;
        const across = line.w > line.h;
        // A stroke along a line does not take the ones it crosses.
        if (n > 1 && across !== level) continue;
        // The cell on each side: its edge at the line is drawn with the pen.
        for (const side of [-1, 1] as const) {
          const off = side * ERASER_REACH;
          const px = across ? x : line.x + off;
          const py = across ? line.y + off : y;
          const r = await steps.run({ cmd: 'click', page, x: px, y: py, extend: false, count: 1 });
          const cell = r?.format?.table;
          const c = r?.caret;
          if (!cell || !c) continue;
          // Beside the table the click gives the cell at its edge.
          const inner = across ? c.y + c.h / 2 > line.y : c.x > line.x;
          if (inner !== side > 0) continue;
          const edge = across ? (inner ? 'top' : 'bottom') : inner ? 'left' : 'right';
          const key = `${cell.row}/${cell.col}/${edge}`;
          if (done.has(key)) continue;
          done.add(key);
          await steps.run({ cmd: 'tableEdit', edit: { kind: 'clearEdge', edge, pen } });
        }
      }
    } finally {
      if (before) await steps.run({ cmd: 'setSelection', selection: before });
      if (depth !== null) await steps.run({ cmd: 'mergeHistory', since: depth });
      this.painting = false;
    }
  }

  /** Create Link: the text of `from` continues in the empty box under the point. */
  private async linkBox(
    steps: DocSteps,
    from: DrawingInfo,
    to: { page: number; x: number; y: number },
  ): Promise<void> {
    const r = await steps.run({ cmd: 'click', ...to, extend: false, count: 1 });
    const d = r?.drawing;
    if (!d) return;
    await steps.run({
      cmd: 'linkTextBoxes',
      para: from.para,
      at: from.at,
      toPara: d.para,
      toAt: d.at,
    });
  }

  /** The object last clicked or drawn: Ctrl / Shift with a click on another one picks both. */
  get currentObject(): DrawingInfo | null {
    return this.drawArmed === null ? (this.drawing?.d ?? null) : null;
  }

  /**
   * Select Objects: a press beside the selected objects draws a frame; on them it moves them as
   * always (false: not handled here).
   */
  private selectObjects(e: PagePointer): boolean {
    const add = e.shift || !!e.ctrl;
    if (e.type === 'down') {
      const inside = (r: PageArea, by: number) =>
        r.page === e.page &&
        e.x >= r.x - by &&
        e.x <= r.x + r.w + by &&
        e.y >= r.y - by &&
        e.y <= r.y + r.h + by;
      const d = this.drawing?.d;
      const held =
        (!!d && inside(d, GRIP)) || this.picked().some((o) => o.frame && inside(o.frame, 0));
      if (held && !add) return false;
      this.selectFrame = { page: e.page, x: e.x, y: e.y, w: 0, h: 0 };
      return true;
    }
    const s = this.selectFrame;
    if (!s) return false;
    if (e.page === s.page) {
      s.w = e.x - s.x;
      s.h = e.y - s.y;
    }
    const area = {
      page: s.page,
      x: Math.min(s.x, s.x + s.w),
      y: Math.min(s.y, s.y + s.h),
      w: Math.abs(s.w),
      h: Math.abs(s.h),
    };
    if (e.type === 'drag') {
      this.view.setObjectHandles?.(area, false);
      return true;
    }
    this.selectFrame = null;
    this.view.setObjectHandles?.(null);
    this.onSelectArea?.(area, add);
    return true;
  }

  /** A Ctrl press on the main text, until it is known to be a click or a drag. */
  private ctrlPress: { at: PagePointer; copies: boolean; moved: boolean } | null = null;

  /**
   * Ctrl+click: a hyperlink is followed, other text selects its sentence. One step of the
   * queue: a copy pressed right after sees the sentence selected.
   */
  private ctrlClick(e: PagePointer): void {
    const at = { page: e.page, x: e.x, y: e.y };
    this.setPaste(null);
    const p = this.turn().then(async () => {
      try {
        const r = this.apply(
          await this.engine.command({
            cmd: 'click',
            ...at,
            extend: false,
            count: 1,
            now: Date.now(),
          }),
        );
        const link = r.format.link;
        if (link && this.onFollowLink) {
          this.onFollowLink(link);
          return r;
        }
        return this.apply(
          await this.engine.command({ cmd: 'selectSentence', ...at, now: Date.now() }),
        );
      } catch (err) {
        this.onError(err);
        return null;
      }
    });
    this.queue = p;
  }

  pointer(e: PagePointer): void {
    const armed = this.drawArmed;
    if (armed?.cmd === 'select') {
      if (this.selectObjects(e)) return;
    } else if (armed) {
      if (e.type === 'down') armed.start = { page: e.page, x: e.x, y: e.y };
      else if (e.type === 'up' && armed.start) {
        const start = armed.start;
        const end = e.page === start.page ? e : start;
        if (armed.cmd === 'table' || armed.cmd === 'eraser') {
          const erase = armed.cmd === 'eraser' || e.shift;
          armed.start = undefined;
          void this.atomic((steps) =>
            erase ? this.eraseTable(steps, start, end) : this.drawTable(steps, start, end),
          );
        } else if (armed.cmd === 'borderPainter') {
          armed.start = undefined;
          void this.atomic((steps) => this.paintBorders(steps, start, end));
        } else if (armed.cmd === 'borderSampler') {
          armed.start = undefined;
          const at = { page: start.page, x: start.x, y: start.y, reach: ERASER_REACH };
          void this.query({ cmd: 'tableLineAt', ...at }).then((r) => {
            if (r?.borderPen) this.onBorderSample?.(r.borderPen);
          });
        } else if (armed.cmd === 'link') {
          const box = this.drawing?.d;
          this.cancelDraw();
          if (box) void this.atomic((steps) => this.linkBox(steps, box, start));
        } else {
          const { cmd, onEnd } = armed;
          this.drawArmed = null;
          void this.atomic((steps) => this.drawObject(steps, cmd, start, end)).finally(onEnd);
        }
      }
      return;
    }
    if (this.picksDrag) {
      const o = this.picksDrag;
      const free = { ...o.box, x: o.box.x + e.x - o.x, y: o.box.y + e.y - o.y };
      const still = e.x === o.x && e.y === o.y;
      const stop = e.alt || still ? null : this.snap?.(o.page, free, this.near);
      const to = { ...free, ...(stop && { x: stop.x, y: stop.y }) };
      if (e.type === 'drag') {
        if (!o.moved) {
          const keys = new Set(this.picked().map(keyOf));
          this.lookAround(o.page, (x) => keys.has(keyOf(x)));
        }
        o.moved = true;
        // One frame around them shows where they go, with the guides they stop at.
        if (e.page === o.page)
          this.view.setObjectHandles?.({ page: o.page, ...to }, false, undefined, stop?.guides);
        return;
      }
      this.picksDrag = null;
      this.showHandles();
      const same = e.page === o.page;
      if (e.type === 'up' && o.moved && same && !still) {
        void this.movePicked(to.x - o.box.x, to.y - o.box.y);
        return;
      }
      if (e.type === 'up') {
        void this.run({ cmd: 'click', page: e.page, x: e.x, y: e.y, extend: false, count: 1 });
        return;
      }
    }
    if (e.type === 'down' && e.count === 1 && !e.shift && !e.alt && !e.ctrl) {
      const picks = this.picked();
      if (
        picks.length > 1 &&
        picks.some(
          ({ frame: f }) =>
            f?.page === e.page && e.x >= f.x && e.x <= f.x + f.w && e.y >= f.y && e.y <= f.y + f.h,
        )
      ) {
        const frames = picks.flatMap(({ frame }) => (frame?.page === e.page ? [frame] : []));
        const box = around(frames);
        this.picksDrag = { page: e.page, x: e.x, y: e.y, moved: false, box };
        this.near = [];
        return;
      }
    }
    // The drawing selected by the last click: drag its body to move it (floating objects), a
    // handle to resize it. In a text box the body is its text: its border moves it.
    const d = this.drawing?.d;
    if (
      e.type === 'down' &&
      e.count === 1 &&
      !e.shift &&
      !e.alt &&
      !e.ctrl &&
      d &&
      d.page === e.page
    ) {
      if (onKnob(d, e.x, e.y)) {
        this.objectDrag = { d, x: e.x, y: e.y, handle: null, knob: knobSide(d), moved: false };
        return;
      }
      // A turned object: its frame and handles turn with it.
      const p = inFrame(d, e.x, e.y);
      const handle = handleAt(d, p.x, p.y);
      const within = (by: number) =>
        p.x >= d.x - by && p.x <= d.x + d.w + by && p.y >= d.y - by && p.y <= d.y + d.h + by;
      const body = d.textBox ? within(GRIP) && !within(-GRIP) : within(0);
      if (handle || (body && d.anchored)) {
        this.objectDrag = { d, x: e.x, y: e.y, handle, moved: false };
        this.near = [];
        return;
      }
    }
    if (this.objectDrag) {
      const o = this.objectDrag;
      const dx = e.x - o.x;
      const dy = e.y - o.y;
      if (o.knob) {
        const degrees = turnTo(o.d, o.knob, e.x, e.y, e.shift);
        if (e.type === 'drag') {
          o.moved = true;
          this.view.setObjectHandles?.(
            { page: o.d.page, x: o.d.x, y: o.d.y, w: o.d.w, h: o.d.h },
            true,
            {
              degrees,
              knob: o.knob,
            },
          );
          return;
        }
        this.objectDrag = null;
        if (e.type === 'up') {
          if (o.moved && degrees !== o.d.rotation)
            void this.run({ cmd: 'setDrawingLayout', rotation: degrees });
          else this.showHandles();
          return;
        }
      }
      // Shift, and a picture's corner always, keep the proportions.
      const free = { x: o.d.x + dx, y: o.d.y + dy, w: o.d.w, h: o.d.h };
      // Alt: anywhere, whatever is near.
      const stop =
        o.handle || e.alt || (dx === 0 && dy === 0) ? null : this.snap?.(o.d.page, free, this.near);
      const to = o.handle
        ? dragged(o.d, o.handle, dx, dy, e.shift || !!o.d.picture)
        : { ...free, ...(stop && { x: stop.x, y: stop.y }) };
      if (e.type === 'drag') {
        if (!o.moved && !o.handle) this.lookAround(o.d.page, (x) => x.selected);
        o.moved = true;
        // The frame shows where the object goes.
        if (e.page === o.d.page)
          this.view.setObjectHandles?.(
            { page: o.d.page, ...to },
            true,
            this.turnOf(o.d),
            stop?.guides,
          );
        return;
      }
      this.objectDrag = null;
      if (e.type === 'up') {
        if (o.moved && (dx !== 0 || dy !== 0)) {
          const at = { cmd: 'setDrawingFrame', para: o.d.para, at: o.d.at } as const;
          const moves = o.d.anchored ? { dx: to.x - o.d.x, dy: to.y - o.d.y } : {};
          void this.run(
            o.handle ? { ...at, ...moves, width: to.w, height: to.h } : { ...at, ...moves },
          );
        } else {
          void this.run({ cmd: 'click', page: e.page, x: e.x, y: e.y, extend: false, count: 1 });
        }
        return;
      }
    }
    // Drag-and-drop of the selected text: press in the selection, release elsewhere.
    if (
      e.type === 'down' &&
      e.count === 1 &&
      !e.shift &&
      !e.alt &&
      !e.ctrl &&
      this.inSelection(e)
    ) {
      this.textDrag = { moved: false };
      return;
    }
    // Ctrl: a drag from the selection copies it, a drag elsewhere selects more text; a click
    // is decided when the button comes up.
    if (e.type === 'down' && e.count === 1 && e.ctrl && !e.shift && !e.alt) {
      this.ctrlPress = { at: e, copies: this.inSelection(e), moved: false };
      return;
    }
    if (this.ctrlPress) {
      const p = this.ctrlPress;
      if (e.type === 'drag') {
        if (!p.moved && Math.hypot(e.x - p.at.x, e.y - p.at.y) < 2) return;
        if (!p.moved && !p.copies) {
          this.setPaste(null);
          void this.run({ cmd: 'addRange', page: p.at.page, x: p.at.x, y: p.at.y });
        }
        p.moved = true;
        if (!p.copies) this.drag({ cmd: 'dragTo', page: e.page, x: e.x, y: e.y });
        return;
      }
      this.ctrlPress = null;
      if (e.type === 'up') {
        if (!p.moved) this.ctrlClick(p.at);
        else if (p.copies) this.dropText({ ...e, ctrl: true });
        return;
      }
    }
    if (this.textDrag) {
      if (e.type === 'drag') {
        this.textDrag.moved = true;
        return;
      }
      const { moved } = this.textDrag;
      this.textDrag = null;
      if (e.type === 'up') {
        if (moved) this.dropText(e);
        // A click in the selection without dragging places the caret there.
        else
          void this.run({
            cmd: 'click',
            page: e.page,
            x: e.x,
            y: e.y,
            extend: false,
            count: 1,
          }).then((r) => this.onClicked?.(e, r));
        return;
      }
    }
    // Alt+drag: block selection (one rectangle across lines).
    if (e.type === 'down' && e.alt && !e.ctrl && e.count === 1) {
      this.blockDrag = true;
      void this.run({ cmd: 'blockSelect', page: e.page, x: e.x, y: e.y });
      return;
    }
    if (this.blockDrag) {
      if (e.type === 'drag') {
        this.drag({ cmd: 'blockSelect', page: e.page, x: e.x, y: e.y, extend: true });
        return;
      }
      if (e.type === 'up') {
        this.blockDrag = false;
        return;
      }
      this.blockDrag = false;
    }
    if (e.type === 'down') {
      void this.run({
        cmd: 'click',
        page: e.page,
        x: e.x,
        y: e.y,
        extend: e.shift || this.extending.on,
        count: e.count,
      }).then((r) => {
        // A double click on an equation (the engine selects it) opens the equation dialog.
        if (e.count === 2 && !e.shift && equationSelected(r)) this.onEquationDialog?.();
        if (e.count === 1 && !e.shift) this.onClicked?.(e, r);
      });
    } else if (e.type === 'drag') {
      this.drag({ cmd: 'dragTo', page: e.page, x: e.x, y: e.y });
    }
  }

  /**
   * The keyboard's way to do what the pointer does with drawing objects: Enter inserts the
   * armed shape at its default size, and `objectKey` tells the keys of the selected object.
   */
  private objectInput(e: Extract<ImeEvent, { type: 'key' }>): boolean {
    const armed = this.drawArmed;
    if (armed && typeof armed.cmd !== 'string') {
      if (e.key !== 'Enter' || e.ctrl || e.alt) return false;
      const { cmd, onEnd } = armed;
      this.drawArmed = null;
      void this.atomic((steps) => this.drawObject(steps, cmd)).finally(onEnd);
      return true;
    }
    if (!this.drawing?.d.anchored || inTextBox(this.last?.story)) return false;
    const action = objectKey(e);
    if (!action) return false;
    if (action.do === 'move' && this.picked().length > 1) {
      void this.movePicked(action.dx, action.dy);
      return true;
    }
    void this.atomic((steps) => this.objectAction(steps, action)).catch((err: unknown) =>
      this.onError(err),
    );
    return true;
  }

  /** In turn: keys pressed quickly each start from what the one before made. */
  private async objectAction(steps: DocSteps, action: ObjectKeyAction): Promise<void> {
    const d = this.drawing?.d;
    if (!d) return;
    const at = { cmd: 'setDrawingFrame', para: d.para, at: d.at } as const;
    switch (action.do) {
      case 'move':
        await steps.run({ ...at, dx: action.dx, dy: action.dy });
        break;
      case 'size':
        await steps.run({ ...at, ...keySize(d, action.dw, action.dh) });
        break;
      case 'turn':
        if (d.rotation !== undefined)
          await steps.run({ cmd: 'setDrawingLayout', rotation: (d.rotation + action.by) % 360 });
        break;
      case 'text':
        // As a click in the text; Enter never replaces the object.
        if (d.textBox)
          await steps.run({
            cmd: 'click',
            page: d.page,
            x: d.x + d.w / 2,
            y: d.y + d.h / 2,
            extend: false,
            count: 1,
          });
        break;
      case 'leave':
        await steps.run({ cmd: 'move', motion: 'right' });
        break;
    }
  }

  input(e: ImeEvent): void {
    switch (e.type) {
      case 'insert':
        if (this.extending.on && e.text.length === 1) {
          void this.atomic((s) => this.extending.reach(s, e.text));
          break;
        }
        void this.run({ cmd: 'insertText', text: e.text });
        break;
      case 'key': {
        if (e.key === 'Escape' && this.cancelDraw()) break;
        if (this.objectInput(e)) break;
        // Block selection from the keyboard: the arrows extend it, Esc ends it.
        if (this.blockKeys) {
          const motion = blockMotion(e);
          if (motion) {
            void this.run({ cmd: 'blockMove', motion });
            break;
          }
          this.blockKeys = false;
          if (e.key === 'Escape') {
            void this.run({ cmd: 'blockClear' });
            break;
          }
        }
        if (this.extending.on && e.key === 'Escape') {
          this.extending.end();
          break;
        }
        const c = keyToCommand(e);
        if (this.extending.on && c) {
          if (c.cmd === 'move') c.extend = true;
          else this.extending.end();
        }
        if (c?.cmd === 'move' && (c.motion === 'pageDown' || c.motion === 'pageUp')) {
          void this.moveScreen(c.motion === 'pageDown', !!c.extend);
          break;
        }
        // Enter on a selected equation edits it in the equation dialog. Decided in turn, once
        // the keys before it are applied (End then Enter splits after the equation).
        if (c?.cmd === 'splitParagraph' && this.onEquationDialog) {
          this.setPaste(null);
          this.repeats.record(c);
          void this.exec(c, () => {
            if (!equationSelected(this.last)) return false;
            this.onEquationDialog?.();
            return true;
          });
          break;
        }
        // Backspace on a block of cells that is no whole row or column asks what to delete.
        if (c?.cmd === 'deleteBackward' && this.onDeleteCells) {
          this.setPaste(null);
          this.repeats.record(c);
          void this.exec(c, () => {
            const table = this.last?.format.table;
            if (!table?.multiCell || table.part) return false;
            this.onDeleteCells?.();
            return true;
          });
          break;
        }
        if (c)
          void this.run(c).then(() => {
            if (c.cmd === 'move' && c.motion === 'docStart') this.view.scrollToStart?.();
          });
        break;
      }
      case 'paste':
        this.pasteEvent(e.text, e.html, e.internal, e.image).catch((err: unknown) =>
          this.onError(err),
        );
        break;
      case 'composition':
        break;
    }
  }

  /** A `paste` event: its content was read when the event fired, so when a copy of this
   * editor was still on its way to the system clipboard that content is older than the
   * copy — paste the copy instead (CORE-MISC-003). */
  async pasteEvent(
    text: string,
    html: string,
    internal = '',
    image?: Blob,
  ): Promise<EditResult | null> {
    const copied = await this.copies.settle();
    if (copied.result) return this.pasteOwn(copied.result);
    if (!internal && !this.ownClip(text, html)) {
      const all = await this.elsewhere(html);
      if (all) return this.pasteContent(all);
    }
    if (image && !text && !html && !internal) {
      return this.paste('', '', '', new Uint8Array(await image.arrayBuffer()));
    }
    return this.paste(text, html, internal);
  }

  /** All the clipboard holds, for a paste event that carries the common forms only. In a browser
   * reading it may ask the user, so only for a copy of another window of BlueDoc. */
  private async elsewhere(html: string): Promise<ClipboardContent | null> {
    if (!this.clipboard.read || !(this.clipboard.direct || clipMark(html))) return null;
    const all = await this.clipboard.read().catch(() => null);
    return all && (all.text || all.html || all.image || all.own || all.rtf || all.drawing)
      ? all
      : null;
  }

  private async pasteContent(all: ClipboardContent): Promise<EditResult | null> {
    return this.pasteRecord(await this.contentRecord(all));
  }

  private async contentRecord(all: ClipboardContent): Promise<DocPasteRecord> {
    const { text = '', html = '', image, rtf } = all;
    if (this.ownClip(text, html)) return this.recordOf(text, html);
    const internal = ownForm(all, CLIP_MIME.doc);
    // All of the copy, also what a page cannot say (charts, diagrams, objects).
    if (all.document && !internal) {
      const document = toBase64(all.document);
      const r = await this.query({ cmd: 'clipForms', document, html }).catch(() => null);
      if (r?.clip?.internal) return this.recordOf(text, html, r.clip.internal);
    }
    // Shapes, charts and diagrams as such; the page of the same copy has a picture of them.
    if (all.drawing && !internal) {
      const drawing = toBase64(all.drawing);
      const r = await this.query({ cmd: 'clipForms', drawing }).catch(() => null);
      if (r?.clip?.internal) return this.recordOf(text, html, r.clip.internal);
    }
    // The page of a word processor only names its pictures; the RTF of the same copy has them.
    if (rtf && !internal && (!html || /<img\b[^>]*\bfile:/i.test(html))) {
      const r = await this.query({ cmd: 'clipForms', rtf: toBase64(rtf), html });
      return this.recordOf(text, r?.clip?.html || html, r?.clip?.internal, image);
    }
    return this.recordOf(text, html, internal, image);
  }

  /** The last copy made here, when it is what the clipboard holds: by the mark in its HTML, or
   * by its text where the clipboard keeps no HTML (or drops the mark). A copy without text (a
   * picture, a drawing) needs the mark, else any other program's picture would be taken for it. */
  ownClip(text: string, html: string): ClipPayload | null {
    const own = this.lastClip;
    if (!own) return null;
    const mark = clipMark(html);
    if (mark) return mark === clipMark(own.html) ? own : null;
    return own.text && own.text === text ? own : null;
  }

  private pasteOwn(own: ClipPayload): Promise<EditResult | null> {
    return this.pasteRecord(this.ownRecord(own));
  }

  private ownRecord(own: ClipPayload): DocPasteRecord {
    return {
      text: own.text,
      html: own.html,
      internal: own.internal,
      png: own.png,
      source: own.internal ? 'same' : own.html ? 'other' : 'plain',
      mode: 'keep',
    };
  }

  /** Paste, preferring the lossless internal format of our own copies; the mode comes
   * from the user's defaults for where the content comes from. */
  paste(text: string, html: string, internal = '', image?: Uint8Array): Promise<EditResult | null> {
    return this.pasteRecord(this.recordOf(text, html, internal, image));
  }

  private recordOf(text: string, html: string, internal = '', image?: Uint8Array): DocPasteRecord {
    const own = internal ? null : this.ownClip(text, html);
    if (own) return this.ownRecord(own);
    return {
      text,
      html,
      internal,
      png: image ? toBase64(image) : undefined,
      pictureOnly: !!image && !text && !html && !internal,
      source: internal ? 'same' : html ? 'other' : 'plain',
      mode: 'keep',
    };
  }

  /** Paste an item of the clipboard history. */
  pasteItem(item: ClipItem): Promise<EditResult | null> {
    const internal = item.internal ?? '';
    return this.pasteRecord({
      text: item.text,
      html: item.html ?? '',
      internal,
      png: item.png,
      pictureOnly: !item.text && !internal && !!item.png,
      source:
        internal && internal === this.lastClip?.internal
          ? 'same'
          : internal || item.html
            ? 'other'
            : 'plain',
      mode: 'keep',
    });
  }

  /** What a paste would put in, without pasting (paste options of the context menu); only where
   * the clipboard is read without asking the person, else the copy made here. */
  async clipboardRecord(): Promise<DocPasteRecord | null> {
    const copied = await this.copies.settle();
    if (copied.result) return this.ownRecord(copied.result);
    if (!this.clipboard.direct) return this.lastClip && this.ownRecord(this.lastClip);
    const all = await Promise.resolve()
      .then(() => this.clipboard.read?.())
      .catch(() => undefined);
    return all ? this.contentRecord(all) : null;
  }

  /** Paste a record in the way the person picked. */
  pasteChoice(rec: DocPasteRecord, mode: DocPasteChoice): Promise<EditResult | null> {
    return this.pasteRecord({ ...rec }, mode);
  }

  private async pasteRecord(
    rec: DocPasteRecord,
    picked?: DocPasteChoice,
  ): Promise<EditResult | null> {
    if (!rec.text && !rec.html && !rec.internal && !rec.png) return null;
    this.setPaste(null);
    rec.mode = picked ?? defaultChoice(rec, this.pasteDefaults);
    // Content of another document keeps its look but for the styles this one has too.
    if (rec.internal && rec.mode === 'keep') rec.mode = 'styles';
    const ends = this.pasteEnds;
    const r = await this.pasteAs(rec, rec.mode);
    if (rec.internal && r && !r.error) {
      // Only the engine knows which document a copy is from.
      rec.source = r.pastedOther ? 'other' : 'same';
      if (rec.source === 'same' && rec.mode === 'styles') rec.mode = 'keep';
    }
    if (r?.leftOut) this.onError(new Error('pasteIncomplete'));
    if (r && !r.error && this.pasteEnds === ends) this.setPaste(rec);
    return r;
  }

  private pasteAs(rec: DocPasteRecord, mode: DocPasteChoice): Promise<EditResult | null> {
    const p = this.turn().then(() => this.pasteNow(rec, mode));
    this.queue = p;
    return p;
  }

  private async pasteNow(rec: DocPasteRecord, mode: DocPasteChoice): Promise<EditResult | null> {
    if (mode === 'picture') {
      return rec.png ? this.insertImageNow(fromBase64(rec.png), 'clipboard.png') : null;
    }
    return this.execNow({
      cmd: 'paste',
      internal: rec.internal,
      html: rec.html,
      text: rec.text,
      mode,
    });
  }

  /** Paste Special: `clip` in the form chosen in the dialog. */
  pasteSpecial(clip: PasteClip, form: PasteForm): Promise<EditResult | null> {
    this.setPaste(null);
    const mode = form === 'document' || form === 'html' ? 'keep' : form;
    return this.pasteAs(
      {
        ...clip,
        // The HTML of a copy made here instead of the content itself.
        internal: form === 'html' ? '' : clip.internal,
        source: clip.internal ? 'same' : clip.html ? 'other' : 'plain',
        mode,
      },
      mode,
    );
  }

  /**
   * Redo the last paste in another mode: undo it, paste again (one undo step overall). One unit
   * of the queue: Ctrl+Z pressed meanwhile undoes the new paste, not what was there before it.
   */
  switchPaste(mode: DocPasteChoice): Promise<EditResult | null> {
    const rec = this.lastPaste;
    if (!rec || rec.mode === mode) return Promise.resolve(null);
    const ends = this.pasteEnds;
    return this.unit(async () => {
      const undone = await this.execNow({ cmd: 'undo' });
      if (!undone || undone.error) return undone;
      const r = await this.pasteNow(rec, mode);
      if (r && !r.error) {
        // An edit already waiting behind this one has ended the paste options.
        if (this.pasteEnds === ends) this.setPaste({ ...rec, mode });
        return r;
      }
      // Could not paste that way: put the paste back as it was.
      await this.pasteNow(rec, rec.mode);
      return r;
    });
  }

  /** Copy (or cut) the selection to the clipboard history and the system clipboard; a
   * paste started before it is done waits for it (`copies`). */
  async copy(cut = false): Promise<void> {
    await this.copies.track(this.copyNow(cut));
  }

  /** A cut deletes only what is on the clipboard: the content is copied first, and stays in the
   * document when that failed. */
  private async copyNow(cut: boolean): Promise<ClipPayload | null> {
    if (!cut) {
      const clip = this.kept(await this.run({ cmd: 'copy' }));
      // The copy can still be pasted here when the system clipboard refuses it.
      if (clip) await this.toClipboard(clip, this).catch(() => {});
      return clip;
    }
    return this.atomic(async (steps) => {
      const clip = this.kept(await steps.run({ cmd: 'copy' }));
      if (!clip) return null;
      try {
        await this.toClipboard(clip, steps);
      } catch {
        this.onError(new Error('cutNotCopied'));
        return clip;
      }
      await steps.run({ cmd: 'cut' });
      return clip;
    });
  }

  /** The copy of a result, marked and kept for pasting here and in the clipboard history. */
  private kept(r: EditResult | null): ClipPayload | null {
    if (!r?.clip || r.error || (!r.clip.text && !r.clip.internal)) return null;
    const clip = { ...r.clip, html: withClipMark(r.clip.html) };
    this.lastClip = clip;
    this.history.push({
      app: 'doc',
      kind: clip.internal ? 'formatted' : 'text',
      text: clip.text,
      html: clip.html || undefined,
      internal: clip.internal || undefined,
      png: clip.png,
    });
    return clip;
  }

  /** Rejects when the system clipboard took nothing, or not in time. */
  private async toClipboard(clip: ClipPayload, ask: Pick<DocSteps, 'query'>): Promise<void> {
    const { html, text, png, internal } = clip;
    const write = async () => {
      try {
        if (!this.clipboard.writeItems) await this.clipboard.writeHtml(html, text);
        else {
          // Browsers take no RTF.
          const forms =
            this.clipboard.direct && internal
              ? await ask.query({ cmd: 'clipForms', internal })
              : null;
          const { rtf, drawing, object } = forms?.clip ?? {};
          await this.clipboard.writeItems({
            text,
            // Word processors take the page before the RTF, and a page has only its picture.
            html: object && png ? undefined : html,
            rtf: rtf ? fromBase64(rtf) : undefined,
            drawing: drawing ? fromBase64(drawing) : undefined,
            // What has no text is a picture for other programs.
            png: !text && png ? fromBase64(png) : undefined,
            own: internal ? [{ mime: CLIP_MIME.doc, data: internal }] : undefined,
          });
        }
      } catch (e) {
        if (!text) throw e;
        await this.clipboard.writeText(text);
      }
    };
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error('clipboard')), CLIPBOARD_WAIT);
    });
    try {
      await Promise.race([write(), late]);
    } finally {
      clearTimeout(timer);
    }
  }

  /** Paste from the system clipboard (ribbon button): text, HTML and pictures when the
   * platform can read them, else plain text. A copy still in flight is pasted itself
   * (the system clipboard may not hold it yet, or may refuse it). */
  async pasteFromClipboard(): Promise<void> {
    const copied = await this.copies.settle();
    if (copied.result) {
      await this.pasteOwn(copied.result);
      return;
    }
    const all = await Promise.resolve()
      .then(() => this.clipboard.read?.())
      .catch(() => undefined);
    if (all && (all.text || all.html || all.image || all.own || all.rtf || all.drawing)) {
      await this.pasteContent(all);
      return;
    }
    const text = await this.clipboard.readText().catch(() => '');
    await this.paste(text, '');
  }

  /** Wait for queued commands; an operation of several ({@link atomic}) counts as one. */
  idle(): Promise<unknown> {
    return this.turn();
  }
}
