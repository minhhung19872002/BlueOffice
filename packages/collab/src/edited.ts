/**
 * Whether what a replica sends holds somebody's edits. Joining a room also sends the file as it
 * was opened (more than once: the queued seed and the answer to the server's step 1) and
 * BlueSheet's own changes of the shape mode; those must not make the server save a new version.
 */

/** Calls that are not edits of the user; every other one counts as an edit. */
const NOT_EDITS: ReadonlySet<PropertyKey> = new Set([
  'setTime',
  'start',
  'receive',
  'drainOutbox',
  'cellsJson',
  'setPresence',
  'peersJson',
  'clientId',
  'seed',
  'takeRemote',
  'fullState',
  'canUndo',
  'canRedo',
  'stopCapturing',
  'snapshot',
  'free',
]);

/** A live y-sync update from another participant (`messageSync`, `messageYjsUpdate`). */
const isLiveUpdate = (f: unknown): boolean => f instanceof Uint8Array && f[0] === 0 && f[1] === 2;

/** `replica` with a record of whether the user, or somebody else in the room, has edited. */
export function trackEdits<R extends object>(replica: R): { replica: R; edited: () => boolean } {
  let edited = false;
  const tracked = new Proxy(replica, {
    get(t, prop) {
      const v: unknown = Reflect.get(t, prop, t);
      if (typeof v !== 'function') return v;
      const f = v as (...a: unknown[]) => unknown;
      return (...a: unknown[]) => {
        if (!NOT_EDITS.has(prop) || (prop === 'receive' && isLiveUpdate(a[0]))) edited = true;
        return f.apply(t, a);
      };
    },
  });
  return { replica: tracked, edited: () => edited };
}
