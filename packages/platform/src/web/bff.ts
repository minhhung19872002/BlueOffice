/**
 * Sign-in through the BlueOffice server as a backend for frontend (BlueID, `docs/deploy/blueid.md`):
 * the server runs OpenID Connect with BlueID and keeps the tokens; the page only has the server's
 * `__Host-bo_session` cookie. Writes carry the anti-forgery header the server asks for.
 */
import type { AuthSession, UserInfo } from '../types';

/** `GET /api/auth/session` of a BlueID-enabled server. */
interface SessionInfo {
  signedIn: boolean;
  sub?: string;
  name?: string;
  email?: string;
  csrfHeader?: string;
}

export type BffFetch = (url: string, init?: RequestInit) => Promise<Response>;

export interface BffSessionOptions {
  /** Server base (`""` = same origin, the deployment of `deploy/web/nginx.conf`). */
  api: string;
  fetch?: BffFetch;
  /** Navigation (tests replace it). */
  navigate?: (url: string) => void;
}

/** {@link AuthSession} of the server's cookie session. */
export class BffSession implements AuthSession {
  private info: SessionInfo;
  private readonly listeners = new Set<(u: UserInfo | null) => void>();
  private readonly fetchImpl: BffFetch;
  private readonly navigate: (url: string) => void;

  private constructor(
    private readonly o: BffSessionOptions,
    info: SessionInfo,
  ) {
    this.info = info;
    this.fetchImpl = o.fetch ?? ((url, init) => window.fetch(url, init));
    this.navigate = o.navigate ?? ((url) => window.location.assign(url));
  }

  /**
   * The session of a server that signs in with BlueID, or `null` when the server does not (no
   * `/api/auth/session`, or not reachable).
   */
  static async load(o: BffSessionOptions): Promise<BffSession | null> {
    const fetchImpl = o.fetch ?? ((url: string, init?: RequestInit) => window.fetch(url, init));
    const r = await fetchImpl(`${o.api}/api/auth/session`, {
      credentials: 'include',
      headers: { Accept: 'application/json' },
    }).catch(() => null);
    if (!r?.ok) return null;
    const info = (await r.json().catch(() => null)) as SessionInfo | null;
    return info && typeof info.signedIn === 'boolean' ? new BffSession(o, info) : null;
  }

  get user(): UserInfo | null {
    if (!this.info.signedIn) return null;
    const id = this.info.sub ?? '';
    return { id, name: this.info.name ?? this.info.email ?? id };
  }

  onChange(fn: (u: UserInfo | null) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** The page holds no token: the cookie goes along by itself. */
  async getAccessToken(): Promise<string | null> {
    return null;
  }

  async requestHeaders(): Promise<Record<string, string>> {
    return this.info.signedIn ? { [this.info.csrfHeader ?? 'X-BlueOffice-Csrf']: '1' } : {};
  }

  /** Off to BlueID through the server; back at `returnTo` (a path of this site). */
  async signIn(returnTo?: string, claims?: string): Promise<void> {
    const back = returnTo?.startsWith('/')
      ? returnTo
      : window.location.pathname + window.location.search;
    const q = new URLSearchParams({ returnUrl: back });
    if (claims) q.set('claims', claims);
    this.navigate(`${this.o.api}/api/auth/signin?${q.toString()}`);
  }

  /** Ends the server session and BlueID's (RP-initiated logout). */
  async signOut(): Promise<void> {
    const r = await this.fetchImpl(`${this.o.api}/api/auth/signout`, {
      method: 'POST',
      credentials: 'include',
      headers: { Accept: 'application/json', [this.info.csrfHeader ?? 'X-BlueOffice-Csrf']: '1' },
    }).catch(() => null);
    this.info = { signedIn: false };
    for (const fn of this.listeners) fn(null);
    const body = r?.ok ? ((await r.json().catch(() => null)) as { url?: string } | null) : null;
    if (body?.url) this.navigate(body.url);
  }
}
