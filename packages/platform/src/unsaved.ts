/**
 * The question before unsaved work is lost: one per window, asked when the window closes and
 * when another document is about to take the place of the open one.
 *
 * The editor registers its document ({@link LeaveGuard.attach}); whoever is about to end it
 * (the window's close request, New / Open, the shell going back to its Start screen) awaits
 * {@link LeaveGuard.mayLeave} and goes on only when it answers `true`.
 */
import type { SheetCommand, SheetHost } from './sheet';
import { sheetCommandKind } from './sheetCommandKinds';

export type LeaveAnswer = 'save' | 'discard' | 'cancel';

/** The document a window shows, as the guard needs it. */
export interface GuardedDocument {
  /** The name shown in the question. */
  name(): string;
  /** The document differs from its file. */
  changed(): boolean;
  /** Something typed is not in the document yet: nobody else can hold it. */
  typing?(): boolean;
  /** Puts typed text into the document and lets commands on their way finish. */
  idle?(): Promise<unknown>;
  /** Save as Ctrl+S does; what is left unsaved afterwards says whether it worked. */
  save(): Promise<unknown>;
  /** The changes are given up. */
  discard?(): Promise<unknown> | void;
  /** Writes a recovery copy of what is unsaved. */
  keep?(): Promise<unknown>;
  /** Shows the question. */
  ask(name: string): Promise<LeaveAnswer>;
}

/** Another place that holds the edits of the open document (a collaboration room, a host). */
export interface EditKeeper {
  /** Nothing would be lost now: the edits are there. */
  held(): boolean;
  /** The user gave the changes up. */
  dropped(): void;
}

/** How long commands on their way are waited for before the question. */
const IDLE_MS = 5000;

export class LeaveGuard {
  private doc: GuardedDocument | null = null;
  private keeper: EditKeeper | null = null;
  private asking: Promise<boolean> | null = null;
  /** The document came from another window with changes that are in no file. */
  private carried = false;
  private moved = false;

  /** The window shows `doc` from now on; returns the undo. */
  attach(doc: GuardedDocument, keeper?: EditKeeper | null): () => void {
    this.doc = doc;
    this.keeper = keeper ?? null;
    return () => {
      if (this.doc !== doc) return;
      this.doc = null;
      this.keeper = null;
    };
  }

  /** Closing now would lose something. */
  get atRisk(): boolean {
    if (!this.doc || this.moved) return false;
    if (this.doc.typing?.()) return true;
    return (this.carried || this.doc.changed()) && !this.keeper?.held();
  }

  /** The document this window opens was handed over by another window, unsaved. */
  carry(): void {
    this.carried = true;
  }

  /** The document was written to its file. */
  saved(): void {
    this.carried = false;
  }

  /** The document goes on in another page (New Window): this one may end. */
  handOver(): void {
    this.moved = true;
  }

  /** The window may be ended from outside any moment: a recovery copy of what is unsaved. */
  async keep(): Promise<void> {
    if (this.atRisk) await this.doc?.keep?.();
  }

  /**
   * Whether the open document may go. Asks when it has changes nobody holds; a second request
   * while the question is open (Alt+F4 again) waits for the same answer.
   */
  mayLeave(): Promise<boolean> {
    this.asking ??= this.decide().finally(() => {
      this.asking = null;
    });
    return this.asking;
  }

  private async decide(): Promise<boolean> {
    const { doc, keeper } = this;
    if (!doc) return true;
    // An engine that no longer answers must not keep the window open.
    await Promise.race([
      Promise.resolve(doc.idle?.()).catch(() => {}),
      new Promise((done) => setTimeout(done, IDLE_MS)),
    ]);
    if (!this.atRisk) return true;
    const answer = await doc.ask(doc.name());
    if (answer === 'cancel') return false;
    if (answer === 'discard') {
      // A copy that cannot be deleted must not keep the window open.
      await Promise.resolve()
        .then(() => doc.discard?.())
        .catch(() => {});
      keeper?.dropped();
      this.carried = false;
      return true;
    }
    await doc.save();
    // Cancelled in the file dialog, refused, or failed: the document stays.
    return !this.atRisk;
  }
}

/**
 * The browser's own question on closing or reloading the tab; it takes neither our text nor our
 * buttons. Nothing is asked while nothing is at risk.
 */
export function guardUnload(
  guard: LeaveGuard,
  target: Pick<Window, 'addEventListener' | 'removeEventListener'>,
): () => void {
  const onUnload = (e: BeforeUnloadEvent) => {
    if (!guard.atRisk) return;
    e.preventDefault();
    // Older browsers ask only when this is set.
    e.returnValue = true;
  };
  target.addEventListener('beforeunload', onUnload);
  return () => target.removeEventListener('beforeunload', onUnload);
}

/** Counts the changes of a workbook since it was opened or saved (its engine keeps no mark). */
export class ChangeCount {
  private made = 0;
  private kept = 0;

  mark(): void {
    this.made += 1;
  }

  get changed(): boolean {
    return this.made !== this.kept;
  }

  /** The changes made so far; pass it to {@link saved} once they are in the file. */
  get now(): number {
    return this.made;
  }

  /** The file has the changes up to `at`: those made while it was written stay unsaved. */
  saved(at = this.made): void {
    this.kept = at;
  }
}

/** `sheet` telling `changes` about every call that changed the workbook, its peers' included. */
export function countSheetChanges(sheet: SheetHost, changes: ChangeCount): SheetHost {
  const marked =
    <A extends unknown[], R>(call: (...args: A) => Promise<R>, changedIf?: (r: R) => boolean) =>
    async (...args: A): Promise<R> => {
      const r = await call(...args);
      if (!changedIf || changedIf(r)) changes.mark();
      return r;
    };
  const external = sheet.onExternalChange;
  const overrides: Partial<SheetHost> = {
    setInputs: marked((...a: Parameters<SheetHost['setInputs']>) => sheet.setInputs(...a)),
    structural: marked((...a: Parameters<SheetHost['structural']>) => sheet.structural(...a)),
    addSheet: marked((...a: Parameters<SheetHost['addSheet']>) => sheet.addSheet(...a)),
    renameSheet: marked((...a: Parameters<SheetHost['renameSheet']>) => sheet.renameSheet(...a)),
    deleteSheet: marked((...a: Parameters<SheetHost['deleteSheet']>) => sheet.deleteSheet(...a)),
    undo: marked(() => sheet.undo(), Boolean),
    redo: marked(() => sheet.redo(), Boolean),
    exec: async <T = unknown>(cmd: SheetCommand): Promise<T> => {
      const r = await sheet.exec<T>(cmd);
      if (sheetCommandKind(cmd) !== 'read') changes.mark();
      return r;
    },
    ...(external
      ? {
          onExternalChange: (listener: () => void) =>
            external.call(sheet, () => {
              changes.mark();
              listener();
            }),
        }
      : {}),
  };
  return new Proxy(sheet, {
    get(t, prop) {
      if (Object.prototype.hasOwnProperty.call(overrides, prop))
        return (overrides as Record<PropertyKey, unknown>)[prop];
      const v: unknown = Reflect.get(t, prop, t);
      return typeof v === 'function' ? (v as (...a: unknown[]) => unknown).bind(t) : v;
    },
  });
}
