/**
 * BlueSheet ↔ `bo-collab` binding. With an engine that implements the
 * collaboration binding (bo_engine::sheet::collab) the whole workbook is
 * shared live — values, formulas with references as stable row/column ids,
 * formats, row/column inserts and deletes, sizes, merges, sheets, rules,
 * charts and pivots — and undo goes through the replica. A host without it
 * shares cell inputs only (last writer wins per cell).
 */
import type { CollabEngine } from './index';
import { isEmptyChange, type ChangeLike, type CollabUser } from './live';
import { cellPresence, sheetPeersOf, type SheetPeerView } from './presence';
import { CAP_EDIT, CAP_SHAPES, ShapeMode } from './shapeMode';

/** The `WasmCollab` surface used here (crates/bo-wasm/src/collab.rs). */
export interface WasmCollabLike {
  setTime(unixMs: number): void;
  start(): Uint8Array;
  receive(frame: Uint8Array): Uint8Array;
  drainOutbox(): Uint8Array;
  snapshot?(): Uint8Array;
  setCell(sheet: string, cell: string, input: string): void;
  cellsJson(): string;
  setPresence(json: string): void;
  peersJson(): string;
  clientId?(): number;
  applyLocal?(json: string): void;
  seed?(json: string): void;
  takeRemote?(): string;
  fullState?(): string;
  undo?(): boolean;
  redo?(): boolean;
  /** One step: `done`, `lost` (out of reach: dropped, nothing changed) or `empty`. */
  step?(redo: boolean): string;
  canUndo?(): boolean;
  canRedo?(): boolean;
  stopCapturing?(): void;
}

export interface Presence {
  userId: string;
  name: string;
  color: string;
  selection?: [number, number];
  cell?: string;
  shape?: string;
  /** What this build can do that earlier ones cannot ({@link CAP_SHAPES}). */
  caps?: string[];
}

/** Splits `[u32 LE length][bytes]…` frame packs. */
export function unpack(packed: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  const view = new DataView(packed.buffer, packed.byteOffset, packed.byteLength);
  let i = 0;
  while (i + 4 <= packed.length) {
    const len = view.getUint32(i, true);
    i += 4;
    if (i + len > packed.length) break;
    out.push(packed.slice(i, i + len));
    i += len;
  }
  return out;
}

/** Adapts a WASM replica to {@link CollabEngine}. */
export function wasmEngine(w: WasmCollabLike): CollabEngine {
  return {
    start: () => {
      w.setTime(Date.now());
      return w.start();
    },
    receive: (frame) => {
      w.setTime(Date.now());
      return unpack(w.receive(frame));
    },
    drainOutbox: () => unpack(w.drainOutbox()),
    ...(w.snapshot ? { snapshot: () => w.snapshot!() } : {}),
  };
}

/** Minimal sheet host surface (subset of `SheetHost` in @blueoffice/platform). */
export interface SheetLike {
  info(): Promise<{ sheets: { name: string }[]; canUndo?: boolean; canRedo?: boolean }>;
  setInputs(sheet: number, cells: [number, number, string][]): Promise<void>;
  exec<T = unknown>(cmd: { cmd: string; [k: string]: unknown }): Promise<T>;
  cell(sheet: number, row: number, col: number): Promise<{ input: string }>;
  onExternalChange?(listener: () => void): () => void;
  structural?(
    sheet: number,
    rows: boolean,
    at: number,
    count: number,
    remove: boolean,
  ): Promise<void>;
  addSheet?(name?: string): Promise<number>;
  renameSheet?(sheet: number, name: string): Promise<void>;
  deleteSheet?(sheet: number): Promise<void>;
  undo?(): Promise<boolean>;
  redo?(): Promise<boolean>;
  collabStart?(seed: boolean, clientId: number): Promise<unknown>;
  collabLocal?(): Promise<unknown>;
  collabApply?(change: string): Promise<unknown>;
  collabSync?(
    old: boolean,
    leader: boolean,
    settled: boolean,
  ): Promise<{ change: unknown; shown: boolean; foreign: number }>;
}

const colName = (col: number): string => {
  let n = col + 1;
  let s = '';
  while (n > 0) {
    const m = (n - 1) % 26;
    s = String.fromCharCode(65 + m) + s;
    n = Math.floor((n - 1) / 26);
  }
  return s;
};

export const cellKey = (row: number, col: number): string => `${colName(col)}${row + 1}`;

export function parseCellKey(a1: string): [number, number] | null {
  const m = /^([A-Z]{1,3})([0-9]{1,7})$/.exec(a1);
  if (!m) return null;
  let col = 0;
  for (const ch of m[1]!) col = col * 26 + (ch.charCodeAt(0) - 64);
  return [Number(m[2]) - 1, col - 1];
}

/**
 * Wraps a sheet host so its edits are shared through `replica`.
 *
 * Hosts with the engine binding (`collabStart` / `collabLocal` /
 * `collabApply`, bo_engine::sheet::collab) share everything: cell values and
 * formulas (references as stable row/column ids), formats, row/column
 * inserts and deletes, sizes, merges, sheets, rules, charts, pivots; undo and
 * redo go through the replica (only this user's changes). Other hosts share
 * cell inputs only (last writer wins per cell).
 *
 * Call `remoteApplied()` after the collab client reports remote frames and
 * `seed()` when the server asks this editor to publish the file.
 *
 * With `user`, presence is shared too: `collabSelect(sheet, range)` publishes
 * this user's selection and `onSheetPeers` reports the collaborators' ones.
 */
export function collabSheetHost<H extends SheetLike>(
  host: H,
  replica: WasmCollabLike,
  flush: () => void,
  user?: CollabUser,
  canEdit: () => boolean = () => true,
): Wrapped<H> {
  const engine = host.collabStart && host.collabLocal && host.collabApply && replica.applyLocal;
  if (!engine) return withPresence(cellSheetHost(host, replica, flush), replica, flush, user);
  // Shapes merge while everybody says they can: without a user there is no presence to say it in.
  const merges = !!user && !!host.collabSync && !!replica.seed && !!replica.clientId;
  const w = engineSheetHost(host, replica, flush, merges ? canEdit : undefined);
  const caps = () => (merges ? [CAP_SHAPES, ...(canEdit() ? [CAP_EDIT] : [])] : []);
  return withPresence(w, replica, flush, user, caps);
}

/** What the wrapped sheet host adds. */
export interface SheetCollab {
  remoteApplied(): Promise<void>;
  seed(): Promise<void>;
  dispose(): void;
  /** Publishes this user's selected cell / range. */
  collabSelect(sheet: string, range: string): void;
  /** The connection to the room came or went. */
  collabOnline(on: boolean): void;
  /** Whether the last undo / redo met a step it can no longer reach (`SheetHost`). */
  collabStepLost?(): boolean;
  /** Whether it is this participant who refreshes queries on a timer (`SheetHost`). */
  mayRefreshByItself(): boolean;
  /** Collaborators' selected cells / ranges, on every remote change and presence update. */
  onSheetPeers(listener: (peers: SheetPeerView[]) => void): () => void;
}

type Wrapped<H> = H & SheetCollab;
type Bound<H> = H & {
  remoteApplied(): Promise<void>;
  seed(): Promise<void>;
  dispose(): void;
  collabOnline?(on: boolean): void;
  collabStepLost?(): boolean;
};

/** Adds selection presence (awareness `cell`) to a wrapped sheet host. */
function withPresence<H>(
  w: Bound<H>,
  replica: WasmCollabLike,
  flush: () => void,
  user: CollabUser | undefined,
  caps: () => string[] = () => [],
): Wrapped<H> {
  const listeners = new Set<(peers: SheetPeerView[]) => void>();
  let last = '';
  let lastPeers = '[]';
  const report = () => {
    if (!listeners.size) return;
    const json = replica.peersJson();
    if (json === lastPeers) return;
    lastPeers = json;
    const peers = sheetPeersOf(json);
    listeners.forEach((l) => l(peers));
  };
  const { remoteApplied, seed, dispose, collabOnline } = w;
  const out = w as Wrapped<H>;
  let cell: string | undefined;
  const publish = () => {
    if (!user) return;
    const can = caps();
    const p: Presence = {
      ...user,
      ...(cell ? { cell } : {}),
      ...(can.length ? { caps: can } : {}),
    };
    const json = JSON.stringify(p);
    if (json === last) return;
    last = json;
    replica.setPresence(json);
    flush();
  };
  out.remoteApplied = async () => {
    // Said before anything is selected: the others go by it.
    if (caps().length) publish();
    await remoteApplied();
    report();
  };
  out.seed = async () => {
    if (caps().length) publish();
    await seed();
  };
  out.collabOnline = (on) => collabOnline?.(on);
  out.collabSelect = (sheet: string, range: string) => {
    cell = cellPresence(sheet, range);
    publish();
  };
  out.mayRefreshByItself = () => {
    // The one who joined with the lowest number, of those who may edit.
    const me = replica.clientId?.() ?? 0;
    const peers = JSON.parse(replica.peersJson()) as [number, Presence][];
    return !peers.some(([id, p]) => id < me && (p.caps?.includes(CAP_EDIT) ?? true));
  };
  out.onSheetPeers = (l) => {
    listeners.add(l);
    l(sheetPeersOf(replica.peersJson()));
    return () => listeners.delete(l);
  };
  out.dispose = () => {
    listeners.clear();
    dispose();
  };
  return out;
}

function engineSheetHost<H extends SheetLike>(
  host: H,
  replica: WasmCollabLike,
  flush: () => void,
  /** Given when shapes can be merged: whether this participant may edit. */
  canEdit?: () => boolean,
): Bound<H> {
  const listeners = new Set<() => void>();
  let phase: 'closed' | 'live' = 'closed';
  let tail: Promise<unknown> = Promise.resolve();
  /** Runs engine work one task at a time (local edits and remote changes keep their order). */
  const run = <T>(f: () => Promise<T>): Promise<T> => {
    const p = tail.then(f, f);
    tail = p.catch(() => undefined);
    return p;
  };
  const empty = (json: string) => !json || isEmptyChange(JSON.parse(json) as ChangeLike);
  const mode = canEdit
    ? new ShapeMode({
        me: replica.clientId?.() ?? 0,
        canEdit,
        peers: () =>
          (JSON.parse(replica.peersJson()) as [number, Presence][]).map(([id, p]) => ({
            id,
            caps: p.caps ?? [],
          })),
        sync: async (old, leader, settled) => {
          const r = await host.collabSync!(old, leader, settled);
          const json = JSON.stringify(r.change);
          if (!empty(json)) {
            // Not an edit of this user: nothing to undo.
            replica.seed?.(json);
            flush();
          }
          if (r.shown) listeners.forEach((l) => l());
          return r.foreign;
        },
        run: () => void run(() => mode!.run()),
      })
    : null;
  /** True when there was something to share. */
  const share = async (): Promise<boolean> => {
    if (phase !== 'live' || !host.collabLocal) return false;
    const json = JSON.stringify(await host.collabLocal());
    if (!empty(json)) {
      mode?.touch();
      // Every sheet command is its own undo step.
      replica.stopCapturing?.();
      replica.applyLocal?.(json);
    }
    flush();
    return !empty(json);
  };
  const applyRemote = async (json: string) => {
    if (empty(json) || !host.collabApply) return;
    mode?.touch();
    await host.collabApply(json);
    // Applying never creates local changes; anything pending is shared.
    await share();
    listeners.forEach((l) => l());
  };
  const bindJoiner = async () => {
    if (phase === 'live' || !host.collabStart) return;
    await host.collabStart(false, replica.clientId?.() ?? 0);
    phase = 'live';
    await applyRemote(replica.fullState?.() ?? '');
    mode?.join();
  };

  const wrapped = Object.create(host) as Bound<H>;
  const local =
    <A extends unknown[], R>(f: (...a: A) => Promise<R>) =>
    (...a: A): Promise<R> =>
      run(async () => {
        const r = await f.apply(host, a);
        if (await share()) await mode?.run();
        return r;
      });
  wrapped.setInputs = local(host.setInputs);
  wrapped.exec = local(host.exec) as H['exec'];
  if (host.structural) wrapped.structural = local(host.structural);
  if (host.addSheet) wrapped.addSheet = local(host.addSheet);
  if (host.renameSheet) wrapped.renameSheet = local(host.renameSheet);
  if (host.deleteSheet) wrapped.deleteSheet = local(host.deleteSheet);
  // While live, undo is the replica's: the engine's own list is not used.
  wrapped.info = (async () => {
    const info = await host.info();
    if (phase !== 'live' || !replica.undo) return info;
    return { ...info, canUndo: replica.canUndo?.(), canRedo: replica.canRedo?.() };
  }) as H['info'];
  let lost = false;
  wrapped.collabStepLost = () => lost;
  const history = (redo: boolean) => () =>
    run(async () => {
      lost = false;
      if (phase !== 'live' || !replica.undo || !replica.redo) {
        return (redo ? host.redo?.() : host.undo?.()) ?? false;
      }
      const step = replica.step?.(redo);
      lost = step === 'lost';
      const done = step ? step === 'done' : redo ? replica.redo() : replica.undo();
      if (done || lost) await applyRemote(replica.takeRemote?.() ?? '');
      if (done) await mode?.run();
      flush();
      return done;
    });
  if (host.undo) wrapped.undo = history(false);
  if (host.redo) wrapped.redo = history(true);
  wrapped.onExternalChange = (l: () => void) => {
    listeners.add(l);
    return () => listeners.delete(l);
  };
  wrapped.remoteApplied = () =>
    run(async () => {
      if (phase !== 'live') await bindJoiner();
      else await applyRemote(replica.takeRemote?.() ?? '');
      await mode?.run();
    });
  wrapped.collabOnline = (on) => mode?.setOnline(on);
  wrapped.seed = () =>
    run(async () => {
      if (!host.collabStart) return;
      // Seed only an empty room (a joiner bound before the room filled up re-binds).
      if (!empty(replica.fullState?.() ?? '')) {
        if (phase !== 'live') await bindJoiner();
        return;
      }
      const change = await host.collabStart(true, replica.clientId?.() ?? 0);
      phase = 'live';
      const json = JSON.stringify(change);
      if (!empty(json)) replica.seed?.(json);
      flush();
      mode?.join();
      await mode?.run();
    });
  wrapped.dispose = () => {
    mode?.dispose();
    listeners.clear();
    phase = 'closed';
  };
  return wrapped;
}

function cellSheetHost<H extends SheetLike>(
  host: H,
  replica: WasmCollabLike,
  flush: () => void,
): Bound<H> {
  const listeners = new Set<() => void>();
  let known = new Map<string, string>(
    Object.entries(JSON.parse(replica.cellsJson()) as Record<string, string>),
  );
  let applying = false;

  const sheetName = async (i: number) => (await host.info()).sheets[i]?.name ?? `Sheet${i + 1}`;

  const share = async (sheet: number, cells: [number, number, string][]) => {
    if (applying) return;
    const name = await sheetName(sheet);
    for (const [r, c, input] of cells) {
      const key = `${name}!${cellKey(r, c)}`;
      replica.setCell(name, cellKey(r, c), input);
      if (input) known.set(key, input);
      else known.delete(key);
    }
    flush();
  };

  const wrapped = Object.create(host) as Bound<H>;
  wrapped.setInputs = async (sheet, cells) => {
    await host.setInputs(sheet, cells);
    await share(sheet, cells);
  };
  wrapped.exec = (async (cmd: { cmd: string; [k: string]: unknown }) => {
    const r = await host.exec(cmd);
    if (cmd.cmd === 'setInputs' && Array.isArray(cmd.cells) && typeof cmd.sheet === 'number') {
      await share(cmd.sheet, cmd.cells as [number, number, string][]);
    }
    return r;
  }) as H['exec'];
  wrapped.onExternalChange = (l: () => void) => {
    listeners.add(l);
    return () => listeners.delete(l);
  };

  /** Applies the replica's cell map to the engine (diff against what we know). */
  wrapped.remoteApplied = async () => {
    const now = new Map(Object.entries(JSON.parse(replica.cellsJson()) as Record<string, string>));
    const sheets = (await host.info()).sheets.map((s) => s.name);
    const bySheet = new Map<number, [number, number, string][]>();
    const push = (key: string, input: string) => {
      const bang = key.lastIndexOf('!');
      const idx = sheets.indexOf(key.slice(0, bang));
      const pos = parseCellKey(key.slice(bang + 1));
      if (idx < 0 || !pos) return;
      const list = bySheet.get(idx) ?? [];
      list.push([pos[0], pos[1], input]);
      bySheet.set(idx, list);
    };
    for (const [k, v] of now) if (known.get(k) !== v) push(k, v);
    for (const k of known.keys()) if (!now.has(k)) push(k, '');
    known = now;
    if (!bySheet.size) return;
    applying = true;
    try {
      for (const [sheet, cells] of bySheet) await host.setInputs(sheet, cells);
    } finally {
      applying = false;
    }
    listeners.forEach((l) => l());
  };

  /** First editor in the session: publishes the file's cells (server `seed`). */
  wrapped.seed = async () => {
    const info = await host.info();
    for (let i = 0; i < info.sheets.length; i++) {
      const s = info.sheets[i] as {
        name: string;
        lastRow?: number | null;
        lastCol?: number | null;
      };
      for (let r = 0; r <= (s.lastRow ?? -1); r++) {
        for (let c = 0; c <= (s.lastCol ?? -1); c++) {
          const { input } = await host.cell(i, r, c);
          if (input) {
            replica.setCell(s.name, cellKey(r, c), input);
            known.set(`${s.name}!${cellKey(r, c)}`, input);
          }
        }
      }
    }
    flush();
  };
  wrapped.dispose = () => listeners.clear();
  return wrapped;
}
