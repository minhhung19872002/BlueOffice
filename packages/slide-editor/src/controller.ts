import type {
  ClipboardContent,
  EngineHost,
  SlideCommand,
  SlideEditResult,
  SlideTransform,
} from '@blueoffice/platform';
import { CopyInFlight, RepeatTracker, SLIDE_REPEATABLE } from '@blueoffice/editor';

/**
 * Sends slide commands to the engine one at a time (the engine holds the
 * deck, the selection and the history) and reports every result. Drag
 * previews are coalesced: only the latest pointer position is sent.
 */
export class SlideController {
  private queue: Promise<unknown> = Promise.resolve();
  private pending: SlideCommand | null = null;
  private busy = false;
  /** Last repeatable command (F4, CORE-UI-004). */
  readonly repeats = new RepeatTracker<SlideCommand>(SLIDE_REPEATABLE);
  /** The latest result, as soon as it arrives (dictation reads it between renders). */
  last: SlideEditResult | null = null;

  constructor(
    private readonly engine: EngineHost,
    private readonly onResult: (r: SlideEditResult) => void,
    private readonly onError: (e: unknown) => void,
  ) {}

  private enqueue(f: () => Promise<SlideEditResult>): Promise<SlideEditResult | null> {
    const p = this.queue.then(async () => {
      try {
        const r = await f();
        this.last = r;
        this.onResult(r);
        return r;
      } catch (e) {
        this.onError(e);
        return null;
      }
    });
    this.queue = p;
    return p;
  }

  /**
   * What was typed in a window beside the slide and is not in the deck yet (the chart data
   * window), as a command. It goes before everything else: the next command may leave the slide.
   */
  private typed: (() => SlideCommand | null) | null = null;

  /** The window tells how to read it; the answer ends that. */
  watchTyped(read: () => SlideCommand | null): () => void {
    this.typed = read;
    return () => {
      this.typed = null;
    };
  }

  /** Sends what was typed beside the slide; `false`: nothing was. */
  private sendTyped(): boolean {
    const cmd = this.typed?.();
    if (!cmd) return false;
    void this.enqueue(() => this.engine.slideCommand(cmd));
    return true;
  }

  /** Runs `work` on the whole deck: at once, or after what was typed beside the slide. */
  settled(work: () => void): void {
    if (this.sendTyped()) void this.queue.then(work);
    else work();
  }

  /** Run a command after the previous ones. */
  run(cmd: SlideCommand): Promise<SlideEditResult | null> {
    // `state` only reads: nobody has asked for anything.
    if (cmd.cmd !== 'state') this.sendTyped();
    this.repeats.record(cmd);
    return this.enqueue(() => this.engine.slideCommand(cmd));
  }

  /**
   * Runs a command that depends on the objects as they are by then: it is made when it is its
   * turn. Two quick presses of a key that turns an object turn it twice.
   */
  runLate(
    make: (last: SlideEditResult | null) => SlideCommand | null,
  ): Promise<SlideEditResult | null> {
    this.sendTyped();
    return this.enqueue(() => {
      const cmd = make(this.last) ?? { cmd: 'state' as const };
      this.repeats.record(cmd);
      return this.engine.slideCommand(cmd);
    });
  }

  /**
   * Many commands with one report for all of them: the editor draws once, at the end, what any of
   * them changed. `work` gets how to run one; when one fails the ones before it are reported.
   */
  together<T>(
    work: (run: (cmd: SlideCommand) => Promise<SlideEditResult | null>) => Promise<T>,
  ): Promise<T | null> {
    this.sendTyped();
    const p = this.queue.then(async () => {
      const dirty = new Set<number>();
      let slidesChanged = false;
      let latest: SlideEditResult | null = null;
      try {
        return await work(async (cmd) => {
          const r = await this.engine.slideCommand(cmd);
          // The answer of a query says nothing about the deck.
          if (!r.info) return r;
          r.dirty.forEach((i) => dirty.add(i));
          slidesChanged ||= r.slidesChanged;
          latest = r;
          return r;
        });
      } catch (e) {
        this.onError(e);
        return null;
      } finally {
        if (latest) {
          const r: SlideEditResult = {
            ...(latest as SlideEditResult),
            dirty: [...dirty],
            slidesChanged,
          };
          this.last = r;
          this.onResult(r);
        }
      }
    });
    this.queue = p;
    return p;
  }

  /**
   * A query after the queued commands whose answer is not reported as the editor's latest
   * result (it changes nothing; the shape boxes of a hit test in the editor, a dialog's state).
   */
  query(cmd: SlideCommand): Promise<SlideEditResult | null> {
    const p = this.queue.then(() => this.engine.slideCommand(cmd).catch(() => null));
    this.queue = p;
    return p;
  }

  /** Generated texts follow the language of the interface; without a deck only later ones. */
  setUiLanguage(language: string): Promise<void> {
    const p = this.queue.then(async () => {
      try {
        const r = await this.engine.slideCommand({ cmd: 'setUiLanguage', language });
        if (!r.dirty.length) return;
        this.last = r;
        this.onResult(r);
      } catch {
        // No deck is open: there is nothing to draw again.
      }
    });
    this.queue = p;
    return p;
  }

  /** Send the last repeatable command again (F4); null when there is none. */
  repeat(): Promise<SlideEditResult | null> {
    const c = this.repeats.get();
    return c ? this.enqueue(() => this.engine.slideCommand(c)) : Promise.resolve(null);
  }

  /**
   * Ctrl+Y: redo, or with nothing to redo the last repeatable command again. Decided when it is
   * its turn: an undo pressed just before may still be on its way.
   */
  redoOrRepeat(): Promise<SlideEditResult | null> {
    return this.enqueue(() => {
      const again = this.last?.canRedo === false ? this.repeats.get() : null;
      return this.engine.slideCommand(again ?? { cmd: 'redo' });
    });
  }

  /** Insert a picture on the current slide. */
  insertPicture(bytes: Uint8Array, name: string): Promise<SlideEditResult | null> {
    return this.enqueue(() => this.engine.slideInsertPicture(bytes, name));
  }

  /** Preview a transform (coalesced while the engine is busy). */
  preview(transform: SlideTransform, snap: boolean, tolerance: number): void {
    this.pending = { cmd: 'transform', transform, snap, tolerance, preview: true };
    if (this.busy) return;
    this.busy = true;
    const next = async () => {
      const c = this.pending;
      this.pending = null;
      if (c) await this.run(c);
      if (this.pending) await next();
      else this.busy = false;
    };
    void next();
  }

  /** Drop a queued preview (the drag ended). */
  cancelPreview(): void {
    this.pending = null;
  }

  /** Wait for queued commands, with what was typed beside the slide. */
  idle(): Promise<unknown> {
    this.sendTyped();
    return this.queue;
  }

  private waiting: string[] = [];

  /** Keeps editor command `id` until the engine has answered everything asked so far. */
  async waitFor(id: string): Promise<void> {
    await this.idle();
    this.waiting.push(id);
  }

  /** The commands whose turn has come, once each. */
  takeWaiting(): string[] {
    return this.waiting.splice(0);
  }

  private clipMark = '';
  private clipText: string | null = null;

  /** New marker for a copy (with its plain text) written to the system clipboard. */
  newClipMark(text: string): string {
    this.clipMark = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
    this.clipText = text;
    return this.clipMark;
  }

  /**
   * Is the system clipboard still holding the last copy of this editor? By its
   * HTML marker, or — hosts sanitize HTML — by the same plain text.
   */
  isOwnClip(mark: string | undefined, text?: string): boolean {
    if (mark) return mark === this.clipMark;
    return this.clipText !== null && (text ?? '') === this.clipText;
  }

  /** The copy still on its way to the system clipboard (pastes wait for it). */
  readonly copies = new CopyInFlight<SlideEditResult>();

  /**
   * Copy or cut (`cmd`) in the engine, then hand the clip to `toSystem` (system
   * clipboard write); tracked as the copy in flight until both are done.
   */
  copy(
    cmd: SlideCommand,
    toSystem: (r: SlideEditResult) => Promise<void>,
  ): Promise<SlideEditResult | null> {
    return this.copies.track(
      (async () => {
        const r = await this.run(cmd);
        if (!r?.clipboard) return null;
        await toSystem(r);
        return r;
      })(),
    );
  }

  /**
   * The clipboard content a paste should use, after any copy in flight: null means
   * "paste the engine's own copy" — a copy was running, so what `read` gives (or
   * gave, for a paste event) is older than it (CORE-MISC-003).
   */
  async clipboardForPaste(
    read: () => Promise<ClipboardContent | null | undefined>,
  ): Promise<ClipboardContent | null> {
    const copied = await this.copies.settle();
    if (copied.result) return null;
    return (await read()) ?? null;
  }

  private copiedShapes: { text: string; png?: string } | null = null;

  get shapesCopy(): { text: string; png?: string } | null {
    return this.copiedShapes;
  }

  rememberShapesCopy(copy: { text: string; png?: string } | null): void {
    this.copiedShapes = copy;
  }
}
