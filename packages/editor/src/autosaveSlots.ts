import {
  heldWindowLocks,
  holdWindowLock,
  newWindowId,
  withWindowLock,
  type OfflineCache,
} from '@blueoffice/platform';

/**
 * AutoRecover copies: every window keeps the document it shows under a key of its own, so no
 * window and no later document writes over the copy of another one. A window holds a lock
 * named after its copy while it runs; a copy nobody holds was left behind and is offered.
 */
const PREFIX = 'bluedoc.autosave';
const LIST_KEY = 'bluedoc.autosave.list';
/** Copies of versions that kept one for all windows. */
const OLD_COPIES = ['bluedoc.recovered', PREFIX] as const;

/** An AutoRecover copy: its key without the extension, and the name of the document. */
export interface RecoveryCopy {
  id: string;
  name: string;
}

const enc = new TextEncoder();
const dec = new TextDecoder();
const newId = () => `${PREFIX}.${newWindowId()}`;

export class AutosaveSlots {
  private id = newId();
  private release: () => void = () => {};
  private queue: Promise<unknown> = Promise.resolve();
  /** This window has a copy of the open document. */
  private written = false;
  private switching = 0;

  constructor(private readonly offline: OfflineCache) {}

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

  /** Keep `bytes` as the copy of the open document. */
  write(name: string, bytes: Uint8Array): Promise<void> {
    const { id } = this;
    this.written = true;
    return this.run(() => this.put(id, name, bytes));
  }

  /** The copy of the open document, if one was made since it was last saved. */
  async own(): Promise<{ name: string; bytes: Uint8Array } | null> {
    return this.written ? this.read(this.id) : null;
  }

  async read(id: string): Promise<{ name: string; bytes: Uint8Array } | null> {
    const [bytes, name] = await Promise.all([
      this.offline.get(`${id}.docx`),
      this.offline.get(`${id}.name`),
    ]);
    return bytes?.length ? { bytes, name: (name && dec.decode(name)) || 'document.docx' } : null;
  }

  /** A copy nobody holds, as if left behind (Recover Unsaved Documents). */
  async leave(name: string, bytes: Uint8Array): Promise<RecoveryCopy> {
    const id = newId();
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
      await this.offline.delete(`${id}.docx`);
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
    this.id = newId();
    this.release = holdWindowLock(this.id);
    return true;
  }

  /** The copies left behind, newest first. */
  async leftovers(): Promise<RecoveryCopy[]> {
    await this.queue.catch(() => {});
    const held = await heldWindowLocks();
    const ids = [...(await this.ids()).reverse(), ...OLD_COPIES];
    const out: RecoveryCopy[] = [];
    for (const id of ids) {
      if (id === this.id || held.has(id)) continue;
      const copy = await this.read(id);
      if (copy) out.push({ id, name: copy.name });
    }
    return out;
  }

  private async put(id: string, name: string, bytes: Uint8Array): Promise<void> {
    await this.list((ids) => (ids.includes(id) ? ids : [...ids, id]));
    await this.offline.put(`${id}.name`, enc.encode(name));
    await this.offline.put(`${id}.docx`, bytes);
  }

  private async ids(): Promise<string[]> {
    try {
      const v: unknown = JSON.parse(dec.decode((await this.offline.get(LIST_KEY)) ?? undefined));
      return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
    } catch {
      return [];
    }
  }

  /** Change the list of copies, one window at a time. */
  private list(change: (ids: string[]) => string[]): Promise<void> {
    return withWindowLock(LIST_KEY, async () => {
      const ids = await this.ids();
      const next = change(ids);
      if (next.length !== ids.length)
        await this.offline.put(LIST_KEY, enc.encode(JSON.stringify(next)));
    });
  }

  /** One change at a time: a copy being written never lands after its removal. */
  private run(work: () => Promise<void>): Promise<void> {
    const r = this.queue.then(work, work);
    this.queue = r.catch(() => {});
    return r;
  }
}
