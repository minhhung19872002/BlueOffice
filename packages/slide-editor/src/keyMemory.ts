/** What a shortcut goes on from: the last search and the effects taken from a shape. */
import type { LastFind } from './findReplace';

export class KeyMemory {
  private lastFind: LastFind | null = null;
  private taken: { from: number; slide: number } | null = null;

  /** The last search (Shift+F4 goes on with it). */
  get find(): LastFind | null {
    return this.lastFind;
  }

  searched(f: LastFind): void {
    this.lastFind = f;
  }

  /** Shape and slide whose effects Alt+Shift+C took. */
  get effects(): { from: number; slide: number } | null {
    return this.taken;
  }

  takeEffects(from: number, slide: number): void {
    this.taken = { from, slide };
  }
}
