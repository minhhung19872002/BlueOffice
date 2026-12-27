/** Objects as the engine copied them, and their text on the system clipboard. */
export interface CopiedShapes {
  data: string;
  text: string;
}

const lines = (s: string) => s.replace(/\r\n/g, '\n').replace(/\n$/, '');

/**
 * What the last copy left, and the copy that is still under way: a paste right after it waits
 * for it, else it would find the older clipboard (CORE-MISC-003). Not state of the editor: a
 * paste that waited still has the values of the render before the copy.
 */
export class LastCopy {
  private shapes: CopiedShapes | null = null;
  private cells: string | null = null;
  /** What a copy that failed left on the system clipboard: the text of the one before. */
  private stale: string | null = null;
  private done: Promise<unknown> = Promise.resolve();

  setShapes(shapes: CopiedShapes) {
    this.shapes = shapes;
    this.cells = null;
    this.stale = null;
  }
  setCells(text: string | null) {
    this.shapes = null;
    this.cells = text;
    this.stale = null;
  }
  /** The copy failed: what was copied before is not to be pasted in its place. */
  fail() {
    this.stale = this.shapes?.text ?? this.cells ?? this.stale;
    this.shapes = null;
    this.cells = null;
  }
  /** Whether the text on the clipboard is older than a copy that failed. */
  isStale(text: string): boolean {
    return this.stale !== null && lines(text) === lines(this.stale);
  }
  /** Runs a copy; pastes wait for it, also when it fails. */
  track(run: Promise<void>): Promise<void> {
    this.done = run.catch(() => undefined);
    return run;
  }
  async settled(): Promise<{ shapes: CopiedShapes | null; cells: string | null }> {
    await this.done;
    return { shapes: this.shapes, cells: this.cells };
  }
}
