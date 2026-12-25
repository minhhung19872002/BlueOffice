/**
 * `@blueoffice/collab` — connects an editor's CRDT replica (`bo-collab`,
 * compiled to WASM or run natively) to the BlueOffice server relay
 * (`WS /collab/{fileId}?session=&token=`, docs/bohp.md §C).
 *
 * Binary frames are y-protocols messages produced/consumed by the engine;
 * text frames are JSON control messages. Offline edits need no queue: the
 * server only relays (it has no Yjs document to answer a client's sync step 1
 * with a diff), so after a reconnect the client re-publishes its whole state
 * (`snapshot`) when it changed anything since the previous connection opened;
 * receivers drop what they already have.
 */

/** The replica side (implemented by `bo-collab::Session`). */
export interface CollabEngine {
  /** Sync step 1 + own awareness, sent right after connecting. */
  start(): Uint8Array;
  /** Handles one binary frame; returns replies for the server. */
  receive(frame: Uint8Array): Uint8Array[];
  /** Pending broadcasts (local updates, presence). */
  drainOutbox(): Uint8Array[];
  /** Full replica state as one Yjs v1 update (re-published after a reconnect). */
  snapshot?(): Uint8Array;
}

/** Connectivity of the device (browser `online` / `offline` events). */
export interface NetworkLike {
  online(): boolean;
  /** Calls `fn` on every change; returns the unsubscribe function. */
  onChange(fn: (online: boolean) => void): () => void;
}

/** `navigator.onLine` + window events, when running in a browser / web view. */
export function browserNetwork(): NetworkLike | undefined {
  const w = (globalThis as { window?: Window }).window;
  if (!w || typeof w.addEventListener !== 'function') return undefined;
  return {
    online: () => w.navigator.onLine !== false,
    onChange: (fn) => {
      const on = () => fn(true);
      const off = () => fn(false);
      w.addEventListener('online', on);
      w.addEventListener('offline', off);
      return () => {
        w.removeEventListener('online', on);
        w.removeEventListener('offline', off);
      };
    },
  };
}

/** y-protocols `messageSync` / `messageYjsUpdate` frame around a v1 update. */
export function encodeSyncUpdate(update: Uint8Array): Uint8Array {
  const len: number[] = [];
  let n = update.length;
  // lib0 var-uint: 7 bits per byte, little end first.
  while (n > 0x7f) {
    len.push((n & 0x7f) | 0x80);
    n = Math.floor(n / 128);
  }
  len.push(n);
  const out = new Uint8Array(2 + len.length + update.length);
  out[0] = 0;
  out[1] = 2;
  out.set(len, 2);
  out.set(update, 2 + len.length);
  return out;
}

/** JSON control message from the server. */
export interface ControlMessage {
  type:
    | 'welcome'
    | 'collaborators-changed'
    | 'mode-changed'
    | 'save-request'
    | 'saved'
    | 'save-conflict'
    | 'save-error'
    | 'session-revoked'
    | 'reload'
    | 'seed'
    | 'pong';
  [key: string]: unknown;
}

export type CollabStatus = 'connecting' | 'online' | 'offline' | 'closed';

/** Why the connection ended for good (no automatic reconnect). */
export type CloseReason = 'reload' | 'expired' | 'revoked' | 'closed';

/** Close codes (docs/bohp.md §C). */
export const CLOSE_RELOAD = 4001;
export const CLOSE_EXPIRED = 4401;
export const CLOSE_REVOKED = 4403;
/** The room is hosted by another api instance: not final, the client reconnects with backoff. */
export const CLOSE_MOVED = 4009;

/** The subset of the browser `WebSocket` used here (injectable for tests). */
export interface SocketLike {
  binaryType: string;
  readonly readyState: number;
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onclose: ((ev: { code: number; reason: string }) => void) | null;
  onerror: ((ev: unknown) => void) | null;
  send(data: string | Uint8Array): void;
  close(code?: number, reason?: string): void;
}

export type SocketFactory = (url: string) => SocketLike;

export interface CollabOptions {
  /** `collab.url` from `SessionInfo`, e.g. `wss://office.x.vn/collab/F1`. */
  url: string;
  sessionId: string;
  sessionToken: string;
  engine: CollabEngine;
  /**
   * False while the updates to send hold nobody's edits (`trackEdits`): the server is told, so
   * that opening a file does not save a new version. Without it every update is an edit.
   */
  edited?: () => boolean;
  socket?: SocketFactory;
  /** Ping interval in ms (default 25 s). */
  pingMs?: number;
  /** Reconnect backoff: first delay and maximum, ms (defaults 500 / 30 000). */
  backoff?: { initialMs: number; maxMs: number };
  /**
   * Device connectivity (default: browser events). Going offline closes the
   * socket at once (a dead socket may otherwise look open for a long time);
   * coming back online reconnects without waiting for the backoff.
   */
  network?: NetworkLike | null;
}

export interface CollabEvents {
  status: (s: CollabStatus) => void;
  control: (m: ControlMessage) => void;
  /** Remote changes were applied to the engine; re-render. */
  remote: () => void;
  ended: (r: CloseReason) => void;
}

const OPEN = 1;

export class CollabClient {
  private socket: SocketLike | null = null;
  private status: CollabStatus = 'offline';
  private retry = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private stopped = false;
  private opened = false;
  /** Local document updates were produced since the current/last socket opened. */
  private localSinceOpen = false;
  private readonly network: NetworkLike | undefined;
  private unNetwork: (() => void) | null = null;
  private readonly listeners: { [K in keyof CollabEvents]: Set<CollabEvents[K]> } = {
    status: new Set(),
    control: new Set(),
    remote: new Set(),
    ended: new Set(),
  };

  constructor(private readonly o: CollabOptions) {
    this.network = o.network === null ? undefined : (o.network ?? browserNetwork());
  }

  on<K extends keyof CollabEvents>(event: K, fn: CollabEvents[K]): () => void {
    this.listeners[event].add(fn);
    return () => this.listeners[event].delete(fn);
  }

  get currentStatus(): CollabStatus {
    return this.status;
  }

  /** WebSocket URL with session credentials (query string, as the server expects). */
  socketUrl(): string {
    const u = new URL(this.o.url);
    u.searchParams.set('session', this.o.sessionId);
    u.searchParams.set('token', this.o.sessionToken);
    return u.toString();
  }

  connect(): void {
    if (this.stopped || this.socket) return;
    if (this.network && !this.unNetwork) {
      this.unNetwork = this.network.onChange((online) => this.onNetwork(online));
    }
    if (this.network && !this.network.online()) {
      // Wait for the `online` event.
      this.setStatus('offline');
      return;
    }
    this.setStatus('connecting');
    const factory: SocketFactory =
      this.o.socket ?? ((url) => new WebSocket(url) as unknown as SocketLike);
    const ws = factory(this.socketUrl());
    ws.binaryType = 'arraybuffer';
    this.socket = ws;
    ws.onopen = () => {
      this.retry = 0;
      this.setStatus('online');
      ws.send(this.o.engine.start());
      const resync = this.opened && this.localSinceOpen;
      this.opened = true;
      this.localSinceOpen = false;
      this.flush();
      const snapshot = resync ? this.o.engine.snapshot?.() : undefined;
      // Changes made offline (or lost with the previous socket) reach the room.
      if (snapshot && snapshot.length > 2) this.sendFrame(ws, encodeSyncUpdate(snapshot));
      this.pingTimer = setInterval(() => this.sendJson({ type: 'ping' }), this.o.pingMs ?? 25_000);
    };
    ws.onmessage = (ev) => this.onMessage(ev.data);
    ws.onerror = () => {};
    ws.onclose = (ev) => this.onClose(ev.code);
  }

  /** Sends the engine's pending broadcasts (call after each local edit). */
  flush(): void {
    const frames = this.o.engine.drainOutbox();
    // Sync frames (type 0) carry document changes; awareness (1) only presence.
    if (frames.some((f) => f[0] === 0)) this.localSinceOpen = true;
    const ws = this.socket;
    // While offline the frames are dropped on purpose: reconnect re-syncs by state vector.
    if (!ws || ws.readyState !== OPEN) return;
    for (const f of frames) this.sendFrame(ws, f);
  }

  /** Sends a frame; a document update without anybody's edits is announced as such. */
  private sendFrame(ws: SocketLike, frame: Uint8Array): void {
    const update = frame[0] === 0 && (frame[1] === 1 || frame[1] === 2);
    if (update && this.o.edited?.() === false) ws.send(JSON.stringify({ type: 'unedited' }));
    ws.send(frame);
  }

  /** Asks the server to save to the host now (`{"type":"save"}`). */
  requestSave(): void {
    this.sendJson({ type: 'save' });
  }

  close(): void {
    this.stopped = true;
    this.unNetwork?.();
    this.unNetwork = null;
    this.clearTimers();
    this.socket?.close(1000, 'closed');
    this.socket = null;
    this.setStatus('closed');
    this.emit('ended', 'closed');
  }

  private sendJson(m: Record<string, unknown>): void {
    if (this.socket?.readyState === OPEN) this.socket.send(JSON.stringify(m));
  }

  private onMessage(data: unknown): void {
    if (typeof data === 'string') {
      let msg: ControlMessage;
      try {
        msg = JSON.parse(data) as ControlMessage;
      } catch {
        return;
      }
      if (typeof msg === 'object' && msg !== null && typeof msg.type === 'string') {
        this.emit('control', msg);
      }
      return;
    }
    const frame =
      data instanceof Uint8Array ? data : data instanceof ArrayBuffer ? new Uint8Array(data) : null;
    if (!frame) return;
    const replies = this.o.engine.receive(frame);
    for (const r of replies) if (this.socket) this.sendFrame(this.socket, r);
    this.emit('remote');
  }

  private onNetwork(online: boolean): void {
    if (this.stopped) return;
    if (!online) {
      const ws = this.socket;
      this.clearTimers();
      this.socket = null;
      if (ws) {
        ws.onclose = null;
        ws.onmessage = null;
        ws.close(1000, 'offline');
      }
      this.setStatus('offline');
    } else if (!this.socket) {
      this.clearTimers();
      this.retry = 0;
      this.connect();
    }
  }

  private onClose(code: number): void {
    this.clearTimers();
    this.socket = null;
    if (this.stopped) return;
    const final: CloseReason | null =
      code === CLOSE_RELOAD
        ? 'reload'
        : code === CLOSE_EXPIRED
          ? 'expired'
          : code === CLOSE_REVOKED
            ? 'revoked'
            : null;
    if (final) {
      this.stopped = true;
      this.unNetwork?.();
      this.unNetwork = null;
      this.setStatus('closed');
      this.emit('ended', final);
      return;
    }
    this.setStatus('offline');
    const { initialMs, maxMs } = this.o.backoff ?? { initialMs: 500, maxMs: 30_000 };
    const delay = Math.min(maxMs, initialMs * 2 ** this.retry);
    this.retry += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, delay);
  }

  private clearTimers(): void {
    if (this.pingTimer) clearInterval(this.pingTimer);
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer);
    this.pingTimer = null;
    this.reconnectTimer = null;
  }

  private setStatus(s: CollabStatus): void {
    if (this.status === s) return;
    this.status = s;
    this.emit('status', s);
  }

  private emit<K extends keyof CollabEvents>(event: K, ...args: Parameters<CollabEvents[K]>): void {
    for (const fn of this.listeners[event]) {
      (fn as (...a: Parameters<CollabEvents[K]>) => void)(...args);
    }
  }
}
export * from './sheet';
export * from './live';
export * from './doc';
export * from './slide';
export * from './presence';
export * from './shapeMode';
export * from './edited';
