/**
 * When a recovery copy is due where the user chose no interval: soon after a change, but not so
 * often that writing a large document gets in the way of typing (the engine answers nothing else
 * meanwhile). All times in ms.
 */

/** Nothing was changed for this long: a good moment. A small document waits no longer than this. */
const SOON = 15_000;
/** A copy that takes no longer is not noticed while typing. */
const LIGHT = 150;
/** Work without a pause, before the first copy tells how long one takes. */
const PATIENCE = 60_000;
/** Copies take up at most one part in this many of the time. */
const SHARE = 100;

export class CopyTimes {
  /** The version looked at last; at the start none. */
  private seen: unknown = this;
  /** The first and the last change that are in no copy. */
  private first: number | null = null;
  private last = 0;
  private ended = Number.NEGATIVE_INFINITY;
  private cost: number | null = null;

  /** `longest`: however large the document is, a copy is made this long after a change. */
  constructor(private readonly longest: number) {}

  /**
   * Whether to write a copy at `now` of a document with unsaved changes; `version` differs
   * after every change.
   */
  due(version: unknown, now: number): boolean {
    if (version !== this.seen) {
      this.first ??= now;
      this.last = now;
      this.seen = version;
    }
    if (this.first === null) return false;
    const waited = now - this.first;
    if (this.cost !== null && this.cost <= LIGHT) return waited >= SOON;
    const gap = Math.min(this.longest, Math.max(SOON, (this.cost ?? 0) * SHARE));
    if (now - this.ended < gap) return false;
    const latest = Math.min(this.longest, Math.max(PATIENCE, 2 * gap));
    return now - this.last >= SOON || waited >= latest;
  }

  /** A copy of the document as it was at `version` was written; reading it took `cost`. */
  wrote(version: unknown, cost: number, now: number): void {
    this.cost = cost;
    this.ended = now;
    this.first = null;
    this.seen = version;
  }

  /** None could be written: tried again, but a large document no sooner than after a copy. */
  failed(now: number): void {
    this.ended = now;
  }

  /** Nothing is unsaved. */
  clean(version: unknown): void {
    this.first = null;
    this.seen = version;
  }
}
