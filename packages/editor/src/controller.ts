import type { ImeEvent, PagePointer } from '@blueoffice/canvas-host';
import type {
  ClipPayload,
  DrawingInfo,
  EditCommand,
  EditResult,
  EngineHost,
  ClipboardAccess,
} from '@blueoffice/platform';
import { blockMotion, keyToCommand } from './keys';
import { DOC_REPEATABLE, RepeatTracker } from './repeat';
import { clipboardHistory, type ClipboardHistory, type ClipItem } from './clipboard/history';
import { CopyInFlight } from './clipboard/copyInFlight';
import {
  DEFAULT_PASTE,
  defaultChoice,
  fromBase64,
  toBase64,
  type DocPasteChoice,
  type DocPasteRecord,
  type PasteDefaults,
} from './clipboard/docPaste';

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
  /** The caret for the screen-reader mirror (`edited`: the result changed the document). */
  setAccessibleSelection?(focus: EditResult['selection']['focus'], edited: boolean): void;
}

/** Engine error of a click / `mathEnter` on an equation that cannot be edited in place (it is
 * selected instead; ADR-0015 addendum). */
export const MATH_UNSUPPORTED = 'mathUnsupported';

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
/** The commands of an operation that runs as one unit (`DocController.atomic`). */
export interface DocSteps {
  run(cmd: EditCommand): Promise<EditResult | null>;
  insertImage(bytes: Uint8Array, name: string): Promise<EditResult | null>;
}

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
  /** A plain click placed the caret / selection (the engine's answer); SmartArt shape picking. */
  onClicked: ((e: PagePointer, r: EditResult | null) => void) | null = null;
  /** The last result applied. */
  private last: EditResult | null = null;

  constructor(
    private readonly engine: EngineHost,
    private readonly view: EditView,
    private readonly clipboard: ClipboardAccess,
    private readonly onResult: (r: EditResult) => void,
    private readonly onError: (e: unknown) => void,
  ) {}

  private apply(r: EditResult): EditResult {
    if (r.dirty.length || r.info) this.view.refresh(r.info, r.dirty);
    this.view.setMathMarks?.(r.math ?? null);
    this.view.setSelection(r.caret, r.rects);
    this.view.setAccessibleSelection?.(r.selection.focus, r.dirty.length > 0);
    this.last = r;
    this.trackDrawing(r);
    this.onResult(r);
    return r;
  }

  /** The drawing the last click selected, while the selection stays on it (queries omit it). */
  private drawing: { d: DrawingInfo; sel: string } | null = null;

  private trackDrawing(r: EditResult): void {
    const sel = JSON.stringify(r.selection);
    if (r.drawing) this.drawing = { d: r.drawing, sel };
    else if (this.drawing && this.drawing.sel !== sel) this.drawing = null;
  }

  /** Show a result produced elsewhere (a collaborator's edit): no scrolling to the caret. */
  external(r: EditResult): void {
    if (r.dirty.length || r.info) this.view.refresh(r.info, r.dirty);
    this.view.setSelection(r.caret, r.rects, false);
    this.last = r;
    this.trackDrawing(r);
    this.onResult(r);
  }

  /** Run a command after the previous ones (stamped with the host clock for revisions).
   * Any other edit or click ends the chance to change the last paste's mode. */
  run(cmd: EditCommand): Promise<EditResult | null> {
    this.setPaste(null);
    this.repeats.record(cmd);
    return this.exec(cmd);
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

  private setPaste(r: DocPasteRecord | null): void {
    if (r === null && this.lastPaste === null) return;
    this.lastPaste = r;
    this.pasteListener?.(r);
  }

  /** `instead`, checked once the commands before are applied, can take the place of `cmd`. */
  private exec(cmd: EditCommand, instead?: () => boolean): Promise<EditResult | null> {
    const p = this.queue.then(() => (instead?.() ? null : this.execNow(cmd)));
    this.queue = p;
    return p;
  }

  private async execNow(cmd: EditCommand): Promise<EditResult | null> {
    try {
      return this.apply(await this.engine.command({ ...cmd, now: Date.now() }));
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
    this.atomics += 1;
    const steps: DocSteps = {
      run: (cmd) => {
        this.repeats.record(cmd);
        return this.execNow(cmd);
      },
      insertImage: (bytes, name) => this.insertImageNow(bytes, name),
    };
    const p = this.queue.then(() => job(steps)).finally(() => (this.atomics -= 1));
    this.queue = p.catch(() => null);
    return p;
  }

  /** Run a read-only command (spelling marks) after the previous ones without applying its result:
   * the caret, selection and open header/note editor are left as the editing commands set them. */
  query(cmd: EditCommand): Promise<EditResult | null> {
    const p = this.queue.then(async () => {
      try {
        return await this.engine.command({ ...cmd, now: Date.now() });
      } catch (e) {
        this.onError(e);
        return null;
      }
    });
    this.queue = p;
    return p;
  }

  /** Insert a picture through the engine. */
  insertImage(bytes: Uint8Array, name: string): Promise<EditResult | null> {
    this.setPaste(null);
    return this.insertImageRaw(bytes, name);
  }

  private insertImageRaw(bytes: Uint8Array, name: string): Promise<EditResult | null> {
    const p = this.queue.then(() => this.insertImageNow(bytes, name));
    this.queue = p;
    return p;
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
    if (!from) return;
    this.setPaste(null);
    const p = this.queue.then(async () => {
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
        this.apply(await this.engine.command({ cmd: 'setSelection', selection: from }));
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

  /** A press on the selected drawing: dragging moves it, or resizes it from its corner. */
  private objectDrag: {
    d: DrawingInfo;
    x: number;
    y: number;
    resize: boolean;
    moved: boolean;
  } | null = null;

  /**
   * Insert › Shapes / Text Box: the next press on a page draws the object (Word's crosshair):
   * a drag gives its frame, a plain click the default size at that point. `onEnd` runs when
   * the object is drawn or drawing is cancelled.
   */
  private drawArmed: {
    /** The object to insert, or `table` for the Draw Table pencil (stays on until Esc). */
    cmd: Extract<EditCommand, { cmd: 'insertShape' }> | 'table';
    onEnd: () => void;
    start?: { page: number; x: number; y: number };
  } | null = null;

  armDraw(cmd: Extract<EditCommand, { cmd: 'insertShape' }> | 'table', onEnd: () => void): void {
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

  get drawArming(): boolean {
    return this.drawArmed !== null;
  }

  /** Inserts the armed object with its frame from `from` to `to` (page points). */
  private async drawObject(
    steps: DocSteps,
    cmd: Extract<EditCommand, { cmd: 'insertShape' }>,
    from: { page: number; x: number; y: number },
    to: { x: number; y: number },
  ): Promise<void> {
    const dragged = Math.abs(to.x - from.x) >= 4 && Math.abs(to.y - from.y) >= 4;
    const width = dragged ? Math.abs(to.x - from.x) : cmd.width;
    const height = dragged ? Math.abs(to.y - from.y) : cmd.height;
    const left = dragged ? Math.min(from.x, to.x) : from.x;
    const top = dragged ? Math.min(from.y, to.y) : from.y;
    const depth = (await steps.run({ cmd: 'historyLen' }))?.count ?? null;
    try {
      // The anchor goes to the paragraph under the press; the frame then moves to the point.
      await steps.run({
        cmd: 'click',
        page: from.page,
        x: from.x,
        y: from.y,
        extend: false,
        count: 1,
      });
      const r = await steps.run({ ...cmd, width, height });
      const d = r?.drawing;
      if (d && d.anchored && (d.x !== left || d.y !== top)) {
        await steps.run({
          cmd: 'setDrawingFrame',
          para: d.para,
          at: d.at,
          dx: left - d.x,
          dy: top - d.y,
        });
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

  /** The object last clicked or drawn: Ctrl / Shift with a click on another one picks both. */
  get currentObject(): DrawingInfo | null {
    return this.drawArmed === null ? (this.drawing?.d ?? null) : null;
  }

  pointer(e: PagePointer): void {
    const armed = this.drawArmed;
    if (armed) {
      if (e.type === 'down') armed.start = { page: e.page, x: e.x, y: e.y };
      else if (e.type === 'up' && armed.start) {
        const start = armed.start;
        const end = e.page === start.page ? e : start;
        if (armed.cmd === 'table') {
          armed.start = undefined;
          void this.atomic((steps) => this.drawTable(steps, start, end));
        } else {
          const { cmd, onEnd } = armed;
          this.drawArmed = null;
          void this.atomic((steps) => this.drawObject(steps, cmd, start, end)).finally(onEnd);
        }
      }
      return;
    }
    // The drawing selected by the last click: drag its body to move it (floating objects),
    // its bottom-right corner to resize it.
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
      const corner = Math.abs(e.x - (d.x + d.w)) <= 8 && Math.abs(e.y - (d.y + d.h)) <= 8;
      const inside = e.x >= d.x && e.x <= d.x + d.w && e.y >= d.y && e.y <= d.y + d.h;
      if (corner || (inside && d.anchored)) {
        this.objectDrag = { d, x: e.x, y: e.y, resize: corner, moved: false };
        return;
      }
    }
    if (this.objectDrag) {
      const o = this.objectDrag;
      if (e.type === 'drag') {
        o.moved = true;
        return;
      }
      this.objectDrag = null;
      if (e.type === 'up') {
        const dx = e.x - o.x;
        const dy = e.y - o.y;
        if (o.moved && (dx !== 0 || dy !== 0)) {
          void this.run(
            o.resize
              ? {
                  cmd: 'setDrawingFrame',
                  para: o.d.para,
                  at: o.d.at,
                  width: Math.max(8, o.d.w + dx),
                  height: Math.max(8, o.d.h + dy),
                }
              : { cmd: 'setDrawingFrame', para: o.d.para, at: o.d.at, dx, dy },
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
    if (e.type === 'down' && e.ctrl && !e.shift && e.count === 1) {
      // Ctrl+click: a hyperlink is followed, other text selects its sentence.
      // One step of the queue: a copy pressed right after sees the sentence selected.
      const at = { page: e.page, x: e.x, y: e.y };
      this.setPaste(null);
      const p = this.queue.then(async () => {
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
      return;
    }
    if (e.type === 'down') {
      void this.run({
        cmd: 'click',
        page: e.page,
        x: e.x,
        y: e.y,
        extend: e.shift,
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

  input(e: ImeEvent): void {
    switch (e.type) {
      case 'insert':
        void this.run({ cmd: 'insertText', text: e.text });
        break;
      case 'key': {
        if (e.key === 'Escape' && this.cancelDraw()) break;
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
        const c = keyToCommand(e);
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
        if (c) void this.run(c);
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
    if (copied.result) return this.paste(copied.result.text, copied.result.html);
    if (image && !text && !html && !internal) {
      return this.paste('', '', '', new Uint8Array(await image.arrayBuffer()));
    }
    return this.paste(text, html, internal);
  }

  /** Paste, preferring the lossless internal format of our own copies; the mode comes
   * from the user's defaults for where the content comes from. */
  paste(text: string, html: string, internal = '', image?: Uint8Array): Promise<EditResult | null> {
    const own = !internal && this.lastClip && this.lastClip.text === text ? this.lastClip : null;
    const ownInternal = internal || own?.internal || '';
    return this.pasteRecord({
      text,
      html,
      internal: ownInternal,
      png: own?.png ?? (image ? toBase64(image) : undefined),
      pictureOnly: !!image && !text && !html && !internal,
      source: ownInternal ? 'same' : html ? 'other' : 'plain',
      mode: 'keep',
    });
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

  private async pasteRecord(rec: DocPasteRecord): Promise<EditResult | null> {
    if (!rec.text && !rec.html && !rec.internal && !rec.png) return null;
    this.setPaste(null);
    rec.mode = defaultChoice(rec, this.pasteDefaults);
    const r = await this.pasteAs(rec, rec.mode);
    if (r && !r.error) this.setPaste(rec);
    return r;
  }

  private pasteAs(rec: DocPasteRecord, mode: DocPasteChoice): Promise<EditResult | null> {
    if (mode === 'picture') {
      return rec.png
        ? this.insertImageRaw(fromBase64(rec.png), 'clipboard.png')
        : Promise.resolve(null);
    }
    return this.exec({
      cmd: 'paste',
      internal: rec.internal,
      html: rec.html,
      text: rec.text,
      mode,
    });
  }

  /** Redo the last paste in another mode: undo it, paste again (one undo step overall). */
  async switchPaste(mode: DocPasteChoice): Promise<EditResult | null> {
    const rec = this.lastPaste;
    if (!rec || rec.mode === mode) return null;
    const undone = await this.exec({ cmd: 'undo' });
    if (!undone || undone.error) return undone;
    const r = await this.pasteAs(rec, mode);
    if (r && !r.error) {
      this.setPaste({ ...rec, mode });
      return r;
    }
    // Could not paste that way: put the paste back as it was.
    await this.pasteAs(rec, rec.mode);
    return r;
  }

  /** Copy (or cut) the selection to the clipboard history and the system clipboard; a
   * paste started before it is done waits for it (`copies`). */
  async copy(cut = false): Promise<void> {
    await this.copies.track(this.copyNow(cut));
  }

  private async copyNow(cut: boolean): Promise<ClipPayload | null> {
    const r = await this.run({ cmd: cut ? 'cut' : 'copy' });
    if (!r?.clip || !r.clip.text) return null;
    this.lastClip = r.clip;
    this.history.push({
      app: 'doc',
      kind: r.clip.internal ? 'formatted' : 'text',
      text: r.clip.text,
      html: r.clip.html || undefined,
      internal: r.clip.internal || undefined,
      png: r.clip.png,
    });
    try {
      await this.clipboard.writeHtml(r.clip.html, r.clip.text);
    } catch {
      await this.clipboard.writeText(r.clip.text).catch(() => {});
    }
    return r.clip;
  }

  /** Paste from the system clipboard (ribbon button): text, HTML and pictures when the
   * platform can read them, else plain text. A copy still in flight is pasted itself
   * (the system clipboard may not hold it yet, or may refuse it). */
  async pasteFromClipboard(): Promise<void> {
    const copied = await this.copies.settle();
    if (copied.result) {
      await this.paste(copied.result.text, copied.result.html);
      return;
    }
    const all = await Promise.resolve()
      .then(() => this.clipboard.read?.())
      .catch(() => undefined);
    if (all && (all.text || all.html || all.image)) {
      await this.paste(all.text ?? '', all.html ?? '', '', all.image);
      return;
    }
    const text = await this.clipboard.readText().catch(() => '');
    await this.paste(text, '');
  }

  /** Wait for queued commands; an operation of several ({@link atomic}) counts as one. */
  idle(): Promise<unknown> {
    return this.queue;
  }
}
