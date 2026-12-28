import {
  heldWindowLocks,
  holdWindowLock,
  newWindowId,
  withWindowLock,
  type OfflineCache,
  type TakenCopy,
} from '@blueoffice/platform';

/** The copies of one app. */
export interface CopyKind {
  /** Start of the keys. */
  prefix: string;
  /** The type of the copies. */
  ext: 'docx' | 'xlsx' | 'pptx';
  /** Copies of versions that kept one for all windows. */
  old?: readonly string[];
}

const DOCUMENTS: CopyKind = {
  prefix: 'bluedoc.autosave',
  ext: 'docx',
  old: ['bluedoc.recovered', 'bluedoc.autosave'],
};

/** An AutoRecover copy: its key without the extension, and the name of the document. */
export interface RecoveryCopy {
  id: string;
  name: string;
}

/**
 * `work` for a timer, not begun again before it is through: the shell keeps only the last copies
 * that were taken, so where writing is slower than the timer none would ever be stored.
 */
export function oneAtATime(work: () => Promise<void> | undefined): () => void {
  let busy = false;
  return () => {
    if (busy) return;
    const running = work();
    if (!running) return;
    busy = true;
    void running
      .catch(() => {})
      .finally(() => {
        busy = false;
      });
  };
}

const enc = new TextEncoder();
const dec = new TextDecoder();

/**
 * AutoRecover copies: every window keeps the document it shows under a key of its own, so no
 * window and no later document writes over the copy of another one. A window holds a lock
 * named after its copy while it runs; a copy nobody holds was left behind and is offered.
 */
export class AutosaveSlots {
  private id: string;
  private release: () => void = () => {};
  private queue: Promise<unknown> = Promise.resolve();
  /** This window has a copy of the open document. */
  private written = false;
  private switching = 0;

  constructor(
    private readonly offline: OfflineCache,
    private readonly kind: CopyKind = DOCUMENTS,
  ) {
    this.id = this.newId();
  }

  private newId(): string {
    return `${this.kind.prefix}.${newWindowId()}`;
  }

  private get listKey(): string {
    return `${this.kind.prefix}.list`;
  }

  private file(id: string): string {
    return `${id}.${this.kind.ext}`;
  }

  /** Mark the copies of this window as in use; returns the undo. */
  hold(): () => void {
    this.release = holdWindowLock(this.id);
    return () => this.release();
  }

  /** The document is being replaced: `false` means its bytes cannot be told apart now. */
  get steady(): boolean {
    return this.switching === 0;
  }

  async during<T>(work: () => Promise<T>): Promise<T> {
    this.switching++;
    try {
      return await work();
    } finally {
      this.switching--;
    }
  }

  /** The key the open document is kept under now. */
  get current(): string {
    return this.id;
  }

  /** The open document as it is now, for {@link write} or {@link forget}. */
  take(bytes: () => Promise<Uint8Array>): Promise<Uint8Array | TakenCopy> {
    return this.offline.take?.(this.kind.ext) ?? bytes();
  }

  /** What was taken is not wanted. */
  async forget(taken: Uint8Array | TakenCopy): Promise<void> {
    if (!(taken instanceof Uint8Array)) await taken.forget();
  }

  /** Keep `content` as the copy of the open document. */
  write(name: string, content: Uint8Array | TakenCopy): Promise<void> {
    const { id } = this;
    this.written = true;
    return this.run(() => this.put(id, name, content));
  }

  /** The copy of the open document, if one was made since it was last saved. */
  async own(): Promise<{ name: string; bytes: Uint8Array } | null> {
    return this.written ? this.read(this.id) : null;
  }

  async read(id: string): Promise<{ name: string; bytes: Uint8Array } | null> {
    const [bytes, name] = await Promise.all([
      this.offline.get(this.file(id)),
      this.offline.get(`${id}.name`),
    ]);
    return bytes?.length
      ? { bytes, name: (name && dec.decode(name)) || `document.${this.kind.ext}` }
      : null;
  }

  /** A copy nobody holds, as if left behind (Recover Unsaved Documents). */
  async leave(name: string, bytes: Uint8Array): Promise<RecoveryCopy> {
    const id = this.newId();
    await this.run(() => this.put(id, name, bytes));
    return { id, name };
  }

  /** The open document was saved, or its changes are given up. */
  drop(): Promise<void> {
    this.written = false;
    return this.remove(this.id);
  }

  remove(id: string): Promise<void> {
    return this.run(async () => {
      await this.offline.delete(this.file(id));
      await this.offline.delete(`${id}.name`);
      await this.list((ids) => ids.filter((x) => x !== id));
    });
  }

  /**
   * Another document is shown: the copy of the one before, when it was not saved, stays as it
   * is and the next copy gets a new key. Whether a copy was left.
   */
  next(): boolean {
    if (!this.written) return false;
    this.written = false;
    this.release();
    this.id = this.newId();
    this.release = holdWindowLock(this.id);
    return true;
  }

  /** The copies left behind, newest first. */
  async leftovers(): Promise<RecoveryCopy[]> {
    await this.queue.catch(() => {});
    const held = await heldWindowLocks();
    const ids = [...(await this.ids()).reverse(), ...(this.kind.old ?? [])];
    const out: RecoveryCopy[] = [];
    for (const id of ids) {
      if (id === this.id || held.has(id)) continue;
      const copy = await this.read(id);
      if (copy) out.push({ id, name: copy.name });
    }
    return out;
  }

  private async put(id: string, name: string, content: Uint8Array | TakenCopy): Promise<void> {
    try {
      await this.list((ids) => (ids.includes(id) ? ids : [...ids, id]));
      await this.offline.put(`${id}.name`, enc.encode(name));
    } catch (e) {
      await this.forget(content);
      throw e;
    }
    if (content instanceof Uint8Array) await this.offline.put(this.file(id), content);
    else await content.store(this.file(id));
  }

  private async ids(): Promise<string[]> {
    try {
      const v: unknown = JSON.parse(
        dec.decode((await this.offline.get(this.listKey)) ?? undefined),
      );
      return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
    } catch {
      return [];
    }
  }

  /** Change the list of copies, one window at a time. */
  private list(change: (ids: string[]) => string[]): Promise<void> {
    return withWindowLock(this.listKey, async () => {
      const ids = await this.ids();
      const next = change(ids);
      if (next.length !== ids.length)
        await this.offline.put(this.listKey, enc.encode(JSON.stringify(next)));
    });
  }

  /** One change at a time: a copy being written never lands after its removal. */
  private run(work: () => Promise<void>): Promise<void> {
    const r = this.queue.then(work, work);
    this.queue = r.catch(() => {});
    return r;
  }
}
