/** Objects as the engine copied them, and their text on the system clipboard. */
export interface CopiedShapes {
  data: string;
  text: string;
}

/**
 * What the last copy left, and the copy that is still under way: a paste right after it waits
 * for it, else it would find the older clipboard (CORE-MISC-003). Not state of the editor: a
 * paste that waited still has the values of the render before the copy.
 */
export class LastCopy {
  private shapes: CopiedShapes | null = null;
  private cells: string | null = null;
  private done: Promise<unknown> = Promise.resolve();

  setShapes(shapes: CopiedShapes) {
    this.shapes = shapes;
    this.cells = null;
  }
  setCells(text: string | null) {
    this.shapes = null;
    this.cells = text;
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
