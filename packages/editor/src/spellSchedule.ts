import type { SpellMark } from '@blueoffice/platform';

/** An edit is checked near the caret this long after it, also while typing goes on: with the
 * check itself the mark comes about 0.3 s after the word ends, as measured on word processors. */
export const NEAR_MS = 250;
/** The other pages are checked once no edit came for this long … */
export const REST_MS = 700;
/** … in batches, so that a key pressed meanwhile waits for one of them only. */
export const BATCH = 10;

export interface SpellAnswer {
  marks: SpellMark[];
  /** The word being typed was left out: ask again once the caret left it. */
  held: boolean;
}

const same = (a: SpellMark[], b: SpellMark[]) =>
  a.length === b.length &&
  a.every((m, i) => {
    const n = b[i]!;
    return (
      m.page === n.page && m.x === n.x && m.y === n.y && m.w === n.w && m.grammar === n.grammar
    );
  });

/** When which pages are checked for spelling, and the marks known so far. */
export class SpellSchedule {
  private marks: SpellMark[] = [];
  private known = false;
  private held = false;
  private page = 0;
  private pages = 1;
  private near: ReturnType<typeof setTimeout> | undefined;
  private rest: ReturnType<typeof setTimeout> | undefined;
  /** Counts edits: a running pass over the document stops at the next one. */
  private turn = 0;

  constructor(
    private readonly check: (pages: number[]) => Promise<SpellAnswer | null>,
    private readonly show: (marks: SpellMark[]) => void,
  ) {}

  /** The document changed, the caret is on `page` of `pages`. */
  edited(page: number, pages: number): void {
    this.turn += 1;
    this.page = page;
    this.pages = pages;
    this.near ??= setTimeout(() => void this.checkNear(), NEAR_MS);
    clearTimeout(this.rest);
    this.rest = setTimeout(() => void this.checkRest(), REST_MS);
  }

  /** The caret moved: a word left behind gets its mark. */
  moved(page: number): void {
    if (!this.held) return;
    this.near ??= setTimeout(() => void this.checkNear(), NEAR_MS);
    // The word left behind may be on the page before.
    if (Math.abs(page - this.page) > 1) return;
    this.page = page;
  }

  /** All marks, from a command that answers with them. */
  set(marks: SpellMark[]): void {
    this.stop();
    this.known = true;
    this.marks = marks;
    this.show(marks);
  }

  /** Another document. */
  reset(): void {
    this.stop();
    this.marks = [];
    this.known = false;
    this.held = false;
  }

  stop(): void {
    this.turn += 1;
    clearTimeout(this.near);
    clearTimeout(this.rest);
    this.near = undefined;
  }

  private nearPages(): number[] {
    return [this.page - 1, this.page, this.page + 1].filter((p) => p >= 0 && p < this.pages);
  }

  private async checkNear(): Promise<void> {
    this.near = undefined;
    await this.ask(this.nearPages());
  }

  private async checkRest(): Promise<void> {
    const { turn } = this;
    const near = new Set(this.nearPages());
    const left = Array.from({ length: this.pages }, (_, i) => i).filter((p) => !near.has(p));
    for (let i = 0; i < left.length; i += BATCH) {
      await this.ask(left.slice(i, i + BATCH));
      // Lets keys and clicks in between.
      await new Promise((r) => setTimeout(r));
      if (turn !== this.turn) return;
    }
  }

  private async ask(pages: number[]): Promise<void> {
    const { turn } = this;
    const a = await this.check(pages);
    // An answer from before the last edit has old positions only on the page typed in: shown
    // anyway, the next check follows. One from before `set` or `reset` is dropped there.
    if (!a || (turn !== this.turn && !this.near)) return;
    this.held = a.held;
    const of = new Set(pages);
    const old = this.marks.filter((m) => of.has(m.page));
    const gone = this.marks.some((m) => m.page >= this.pages);
    if (this.known && !gone && same(old, a.marks)) return;
    this.known = true;
    this.marks = [
      ...this.marks.filter((m) => !of.has(m.page) && m.page < this.pages),
      ...a.marks,
    ].sort((x, y) => x.page - y.page);
    this.show(this.marks);
  }
}
