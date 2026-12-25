import type { FetchLike, HostedSession } from './session';
import type { WopiMessenger } from './wopiPostMessage';

/** The host page is asked for a new token this long before the old one expires. */
export const TOKEN_MARGIN_MS = 15 * 60_000;
/** … and again at this distance until a new one arrives. */
export const TOKEN_RETRY_MS = 60_000;
/** Longest delay `setTimeout` takes. */
const MAX_DELAY = 2 ** 31 - 1;

export interface TokenKeeper {
  /** The host refused the token before its time (a save answered 401): ask for a new one now. */
  ask(): void;
  dispose(): void;
}

export interface TokenKeeperOptions {
  api: string;
  session: HostedSession;
  messenger: Pick<WopiMessenger, 'send' | 'on'>;
  fetchImpl: FetchLike;
  /** The server took a new token. */
  onRenewed?: () => void;
  now?: () => number;
}

/** Hands a new host token to the session (`POST …/refresh`); resolves its expiry, ms since 1970. */
async function refreshToken(
  o: TokenKeeperOptions,
  token: string,
  tokenTtl: number | null,
): Promise<number | null> {
  const { sessionId, sessionToken } = o.session;
  const res = await o.fetchImpl(`${o.api}/api/sessions/${encodeURIComponent(sessionId)}/refresh`, {
    method: 'POST',
    headers: { 'x-session-token': sessionToken, 'content-type': 'application/json' },
    body: JSON.stringify({ token, ...(tokenTtl === null ? {} : { tokenTtl }) }),
  });
  if (!res.ok) throw new Error(`session.refresh ${res.status}`);
  return expiryOf((await res.json()) as HostedSession);
}

const expiryOf = (s: HostedSession): number | null => {
  const at = s.accessTokenExpiresAt ? Date.parse(s.accessTokenExpiresAt) : NaN;
  return Number.isFinite(at) ? at : null;
};

/**
 * Renews the host token of a WOPI session without reloading the frame (docs/wopi-bluedrive.md
 * §8a): `App_TokenExpiring` asks the host page, `Host_AccessToken` brings the new token. The
 * token goes straight to the server and is not kept in the page.
 */
export function keepHostToken(o: TokenKeeperOptions): TokenKeeper {
  const now = o.now ?? Date.now;
  let expiresAt = expiryOf(o.session);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  let generation = 0;

  const wait = (ms: number) => {
    clearTimeout(timer);
    if (disposed) return;
    timer = setTimeout(tick, Math.min(Math.max(ms, 0), MAX_DELAY));
  };
  const ask = () => {
    if (disposed) return;
    o.messenger.send('App_TokenExpiring', { ExpiresAt: expiresAt });
    wait(TOKEN_RETRY_MS);
  };
  /** Waits for the margin before the expiry; a session without a known expiry waits for a 401. */
  const schedule = () => {
    clearTimeout(timer);
    if (expiresAt !== null) wait(expiresAt - TOKEN_MARGIN_MS - now());
  };
  function tick() {
    if (expiresAt !== null && expiresAt - TOKEN_MARGIN_MS > now()) schedule();
    else ask();
  }

  const off = o.messenger.on('Host_AccessToken', (values) => {
    const token = values.AccessToken;
    if (typeof token !== 'string' || !token) return;
    const raw = Number(values.AccessTokenTtl);
    const ttl = Number.isFinite(raw) && raw > 0 ? Math.trunc(raw) : null;
    const mine = ++generation;
    refreshToken(o, token, ttl).then(
      (at) => {
        // A later token overtook this one.
        if (disposed || mine !== generation) return;
        expiresAt = at;
        o.onRenewed?.();
        // A host that keeps sending an old token is asked at the retry distance, not in a loop.
        if (at !== null && at - TOKEN_MARGIN_MS <= now()) wait(TOKEN_RETRY_MS);
        else schedule();
      },
      // Refused (another user, another tenant) or unreachable: ask again later.
      () => {
        if (!disposed && mine === generation) wait(TOKEN_RETRY_MS);
      },
    );
  });
  schedule();

  return {
    ask,
    dispose() {
      disposed = true;
      clearTimeout(timer);
      off();
    },
  };
}
