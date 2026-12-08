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
  | 'File_Rename';

interface MessageTarget {
  postMessage(message: string, targetOrigin: string): void;
}

interface MessageSource {
  addEventListener(type: 'message', fn: (e: MessageEvent) => void): void;
  removeEventListener(type: 'message', fn: (e: MessageEvent) => void): void;
}

export interface WopiMessenger {
  send(id: WopiAppMessage, values?: Record<string, unknown>): void;
  /** The host page said `Host_PostmessageReady`. */
  readonly ready: boolean;
  dispose(): void;
}

/** Connects to the host page (`parent`) and listens on `self` for its messages. */
export function wopiMessenger(
  settings: WopiPostMessage,
  parent: MessageTarget,
  self: MessageSource,
  now: () => number = Date.now,
): WopiMessenger {
  let ready = false;
  const queue: string[] = [];
  const post = (m: string) => parent.postMessage(m, settings.origin);
  const onMessage = (e: MessageEvent) => {
    if (e.origin !== settings.origin || typeof e.data !== 'string') return;
    let msg: { MessageId?: unknown };
    try {
      msg = JSON.parse(e.data) as { MessageId?: unknown };
    } catch {
      return;
    }
    if (msg.MessageId === 'Host_PostmessageReady' && !ready) {
      ready = true;
      queue.splice(0).forEach(post);
    }
  };
  self.addEventListener('message', onMessage);
  return {
    send(id, values = {}) {
      const m = JSON.stringify({ MessageId: id, SendTime: now(), Values: values });
      if (ready) post(m);
      else queue.push(m);
    },
    get ready() {
      return ready;
    },
    dispose() {
      self.removeEventListener('message', onMessage);
    },
  };
}
