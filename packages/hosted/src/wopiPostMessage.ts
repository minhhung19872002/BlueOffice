/**
 * WOPI PostMessage between the editor frame and the WOPI host page (Microsoft "Using PostMessage
 * to interact with the Office for the web application frame", read 2026-12-08). Messages are JSON
 * strings `{ MessageId, SendTime, Values }`, posted to the host page's `PostMessageOrigin` only.
 * Until the host sends `Host_PostmessageReady`, outgoing messages wait in a queue.
 */

/** PostMessage settings of a WOPI session (CheckFileInfo `PostMessageOrigin` + `*PostMessage`). */
export interface WopiPostMessage {
  origin: string;
  close: boolean;
  sharing: boolean;
  versions: boolean;
  editNotification: boolean;
}

/** Messages the editor sends. */
export type WopiAppMessage =
  | 'App_LoadingStatus'
  | 'UI_Close'
  | 'UI_Sharing'
  | 'UI_FileVersions'
  | 'Edit_Notification'
  | 'File_Rename'
  // Ours, agreed with BlueDrive (docs/wopi-bluedrive.md §8a), not Microsoft's.
  | 'App_TokenExpiring';

/** Messages of the host page the editor acts on, besides `Host_PostmessageReady`. */
export type WopiHostMessage = 'Host_AccessToken';

interface MessageTarget {
  postMessage(message: string, targetOrigin: string): void;
}

interface MessageSource {
  addEventListener(type: 'message', fn: (e: MessageEvent) => void): void;
  removeEventListener(type: 'message', fn: (e: MessageEvent) => void): void;
}

export interface WopiMessenger {
  send(id: WopiAppMessage, values?: Record<string, unknown>): void;
  /** Listens for a message of the host page; returns the unsubscribe function. */
  on(id: WopiHostMessage, handler: (values: Record<string, unknown>) => void): () => void;
  /** The host page said `Host_PostmessageReady`. */
  readonly ready: boolean;
  dispose(): void;
}

/**
 * Remembers which origins said `Host_PostmessageReady` while the document still opens: a host page
 * says it once, when the frame has loaded, and the session's origin is known only later.
 */
export function hostReadyWatch(self: MessageSource): (origin: string) => boolean {
  const seen = new Set<string>();
  self.addEventListener('message', (e) => {
    if (seen.size > 8 || typeof e.data !== 'string' || !e.data.includes('Host_PostmessageReady'))
      return;
    try {
      const m = JSON.parse(e.data) as { MessageId?: unknown } | null;
      if (m?.MessageId === 'Host_PostmessageReady') seen.add(e.origin);
    } catch {
      // Not a WOPI message.
    }
  });
  return (origin) => seen.has(origin);
}

/** Connects to the host page (`parent`) and listens on `self` for its messages. */
export function wopiMessenger(
  settings: WopiPostMessage,
  parent: MessageTarget,
  self: MessageSource,
  now: () => number = Date.now,
  /** The host page was ready before this call ({@link hostReadyWatch}). */
  wasReady = false,
): WopiMessenger {
  let ready = wasReady;
  const queue: string[] = [];
  const handlers = new Map<string, Set<(values: Record<string, unknown>) => void>>();
  const post = (m: string) => parent.postMessage(m, settings.origin);
  const onMessage = (e: MessageEvent) => {
    if (e.origin !== settings.origin || typeof e.data !== 'string') return;
    let msg: { MessageId?: unknown; Values?: unknown } | null;
    try {
      msg = JSON.parse(e.data) as typeof msg;
    } catch {
      return;
    }
    if (typeof msg?.MessageId !== 'string') return;
    if (msg.MessageId === 'Host_PostmessageReady' && !ready) {
      ready = true;
      queue.splice(0).forEach(post);
    }
    const values = msg.Values && typeof msg.Values === 'object' ? msg.Values : {};
    handlers.get(msg.MessageId)?.forEach((fn) => fn(values as Record<string, unknown>));
  };
  self.addEventListener('message', onMessage);
  return {
    send(id, values = {}) {
      const m = JSON.stringify({ MessageId: id, SendTime: now(), Values: values });
      if (ready) post(m);
      else queue.push(m);
    },
    on(id, handler) {
      const set = handlers.get(id) ?? new Set();
      handlers.set(id, set.add(handler));
      return () => set.delete(handler);
    },
    get ready() {
      return ready;
    },
    dispose() {
      self.removeEventListener('message', onMessage);
      handlers.clear();
    },
  };
}
