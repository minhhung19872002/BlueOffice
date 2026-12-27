/**
 * Unsaved-changes tracking of a hosted file for the editor SDK's `dirty`
 * event (prompt §6A.2): a local command that changes the document makes the
 * session dirty, a saved host version makes it clean again. Remote changes of
 * other participants do not count (they save their own edits).
 */
import { overlay } from '@blueoffice/collab';
import type {
  EditResult,
  EngineHost,
  Platform,
  SheetCommand,
  SheetHost,
  SlideCommand,
  SlideEditResult,
  TimedCommand,
} from '@blueoffice/platform';
import { sheetCommandKind } from '@blueoffice/platform';
import { DOC_READ_COMMANDS, SLIDE_READ_COMMANDS } from './readonly';

export class DirtyState {
  private value = false;
  /** Edits so far, and those the last saved version has. */
  private made = 0;
  private readonly taken = new WeakMap<Uint8Array, number>();
  private readonly listeners = new Set<(dirty: boolean) => void>();

  get dirty(): boolean {
    return this.value;
  }

  set(dirty: boolean): void {
    if (dirty) this.made += 1;
    this.show(dirty);
  }

  /** `bytes` are the file with the edits `at` a moment (now, unless they are known already). */
  took(bytes: Uint8Array, at?: number): Uint8Array {
    if (at !== undefined || !this.taken.has(bytes)) this.taken.set(bytes, at ?? this.made);
    return bytes;
  }

  /** The edits so far, for {@link took}. */
  get now(): number {
    return this.made;
  }

  /** The host has `bytes`: edits made while they were sent stay unsaved. */
  saved(bytes: Uint8Array): void {
    if ((this.taken.get(bytes) ?? this.made) === this.made) this.show(false);
  }

  private show(dirty: boolean): void {
    if (dirty === this.value) return;
    this.value = dirty;
    this.listeners.forEach((l) => l(dirty));
  }

  subscribe(fn: (dirty: boolean) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }
}

/** Wraps the platform's engines: every successful document-changing call marks `state` dirty. */
export function trackDirty(p: Platform, state: DirtyState): Platform {
  const engine = p.engine;
  const mark = <T>(r: T): T => {
    state.set(true);
    return r;
  };
  const taking = async (bytes: () => Promise<Uint8Array>) => {
    const at = state.now;
    return state.took(await bytes(), at);
  };
  const tracked = overlay(engine, {
    saveDocx: () => taking(() => engine.saveDocx()),
    savePptx: () => taking(() => engine.savePptx()),
    command: async (cmd: TimedCommand): Promise<EditResult> => {
      const r = await engine.command(cmd);
      // `setAuthor` runs when a document opens; it changes nothing the user sees.
      return DOC_READ_COMMANDS.has(cmd.cmd) || cmd.cmd === 'setAuthor' || r.error ? r : mark(r);
    },
    insertImage: async (bytes: Uint8Array, name: string): Promise<EditResult> =>
      mark(await engine.insertImage(bytes, name)),
    slideCommand: async (cmd: SlideCommand): Promise<SlideEditResult> => {
      const r = await engine.slideCommand(cmd);
      return SLIDE_READ_COMMANDS.has(cmd.cmd) || r.error ? r : mark(r);
    },
    slideInsertPicture: async (bytes: Uint8Array, name: string): Promise<SlideEditResult> =>
      mark(await engine.slideInsertPicture(bytes, name)),
  }) as EngineHost;
  const sheet = p.sheet;
  const trackedSheet: SheetHost | undefined = sheet
    ? (overlay(sheet, {
        save: (...args: Parameters<SheetHost['save']>) => taking(() => sheet.save(...args)),
        setInputs: async (s: number, cells: [number, number, string][]) =>
          mark(await sheet.setInputs(s, cells)),
        structural: async (...args: Parameters<SheetHost['structural']>) =>
          mark(await sheet.structural(...args)),
        undo: async () => {
          const r = await sheet.undo();
          if (r) state.set(true);
          return r;
        },
        redo: async () => {
          const r = await sheet.redo();
          if (r) state.set(true);
          return r;
        },
        addSheet: async (name?: string) => mark(await sheet.addSheet(name)),
        renameSheet: async (s: number, name: string) => mark(await sheet.renameSheet(s, name)),
        deleteSheet: async (s: number) => mark(await sheet.deleteSheet(s)),
        exec: async <T = unknown>(cmd: SheetCommand): Promise<T> => {
          const r = await sheet.exec<T>(cmd);
          return sheetCommandKind(cmd) === 'read' ? r : mark(r);
        },
      }) as SheetHost)
    : undefined;
  return { ...p, engine: tracked, ...(trackedSheet ? { sheet: trackedSheet } : {}) };
}
