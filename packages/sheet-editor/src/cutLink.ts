import type { MessageBus } from '@blueoffice/platform';

/** Name of the channel the BlueSheet windows talk on about cut cells. */
export const CUT_CHANNEL = 'sheet-cut';

/** Waits for an answer in milliseconds: is the window there; have the cells left it. */
const WAIT_HELD = 1_000;
const WAIT_TAKEN = 30_000;

/** Where cut cells were pasted. */
export interface CutPlace {
  book: string;
  /** Sheet name. */
  to: string;
  row: number;
  col: number;
}

/** The window the cells were cut in. */
export interface CutSource {
  /** Whether the cells cut as `name` are still marked here to be moved. */
  held(name: string): boolean;
  /** They are at `place` now: whether they left this workbook. */
  leave(name: string, place: CutPlace): Promise<boolean>;
}

type Message =
  | { ask: 'held'; name: string; n: string }
  | { ask: 'taken'; name: string; n: string; place: CutPlace }
  | { answer: boolean; n: string };

function isPlace(p: unknown): p is CutPlace {
  if (typeof p !== 'object' || p === null) return false;
  const { book, to, row, col } = p as Record<string, unknown>;
  const index = (v: unknown) => Number.isInteger(v) && (v as number) >= 0;
  return typeof book === 'string' && typeof to === 'string' && index(row) && index(col);
}

/**
 * Cells cut in one window and pasted in another: the second asks whether the first still has
 * them, pastes, and tells it to let them go.
 */
export class CutLink {
  private readonly waiting = new Map<string, (yes: boolean) => void>();
  private readonly off: () => void;

  constructor(
    private readonly bus: MessageBus,
    private readonly source: CutSource,
  ) {
    this.off = bus.onMessage((m) => void this.receive(m));
  }

  /** Whether the window that cut `name` is there and still has the cells to move. */
  held(name: string): Promise<boolean> {
    const n = crypto.randomUUID();
    return this.ask({ ask: 'held', name, n }, WAIT_HELD);
  }

  /** Tells that window where they are; whether they left it. */
  taken(name: string, place: CutPlace): Promise<boolean> {
    const n = crypto.randomUUID();
    return this.ask({ ask: 'taken', name, n, place }, WAIT_TAKEN);
  }

  close(): void {
    this.off();
    this.bus.close();
    for (const done of this.waiting.values()) done(false);
    this.waiting.clear();
  }

  private ask(m: Exclude<Message, { answer: boolean }>, wait: number): Promise<boolean> {
    return new Promise((resolve) => {
      const done = (yes: boolean) => {
        clearTimeout(timer);
        this.waiting.delete(m.n);
        resolve(yes);
      };
      const timer = setTimeout(() => done(false), wait);
      this.waiting.set(m.n, done);
      this.bus.post(m);
    });
  }

  private async receive(m: unknown): Promise<void> {
    if (typeof m !== 'object' || m === null) return;
    const { ask, answer, name, n, place } = m as Record<string, unknown>;
    if (typeof n !== 'string') return;
    if (typeof answer === 'boolean') {
      this.waiting.get(n)?.(answer);
      return;
    }
    // Other windows' cells are none of this one's business: no answer.
    if (typeof name !== 'string' || !this.source.held(name)) return;
    if (ask === 'held') this.bus.post({ answer: true, n });
    if (ask === 'taken' && isPlace(place)) {
      const left = await this.source.leave(name, place).catch(() => false);
      this.bus.post({ answer: left, n });
    }
  }
}

/** What one window knows of cut cells: its own, and those it took from another window. */
export class CutDesk {
  private link: CutLink | null = null;
  private source: CutSource | null = null;
  private own: string | null = null;
  private other: string | null = null;

  /** Listens to the other windows; gives the function that ends it. */
  open(bus: MessageBus): () => void {
    const link = new CutLink(bus, {
      held: (name) => this.source?.held(name) ?? false,
      leave: async (name, place) => (await this.source?.leave(name, place)) ?? false,
    });
    this.link = link;
    return () => {
      this.link = null;
      link.close();
    };
  }
  /** Who answers for the cells cut here; gives the function that ends it. */
  serve(source: CutSource): () => void {
    this.source = source;
    return () => {
      this.source = null;
    };
  }
  /** A copy begins: the name other windows know the cells by when they are cut. */
  start(cut: boolean): string | undefined {
    this.other = null;
    this.own = cut && this.link ? crypto.randomUUID() : null;
    return this.own ?? undefined;
  }
  isOwn(name: string): boolean {
    return this.own === name;
  }
  /** The cells cut here have been asked for: nobody gets them again. */
  letGo(): void {
    this.own = null;
  }
  /** Cells of another window were taken; `null` when they are only copied. */
  bring(name: string | null): void {
    this.other = name;
  }
  /** The other window's cut cells that were just pasted, once. */
  brought(): string | null {
    const name = this.other;
    this.other = null;
    return name;
  }
  async held(name: string): Promise<boolean> {
    return (await this.link?.held(name)) ?? false;
  }
  async taken(name: string, place: CutPlace): Promise<boolean> {
    return (await this.link?.taken(name, place)) ?? false;
  }
}
