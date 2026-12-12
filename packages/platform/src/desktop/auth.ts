/**
 * BlueOffice user sign-in of the desktop apps (prompt §3.4 `auth`: "desktop =
 * OAuth device/loopback"): OAuth 2.0 for native apps (RFC 8252) — the
 * authorization code + PKCE flow of {@link OidcSession} runs in the system
 * browser (§6, never in the app's web view) and comes back through the app's
 * private-use URI scheme (§7.1): `bluedoc://auth/oidc?code=…&state=…`,
 * forwarded by the Tauri shell as an `auth-callback` event. The provider is
 * the one the BlueOffice server publishes (`GET /api/auth/config`); its
 * client must allow the `blue*://auth/oidc` redirect URIs.
 *
 * Tokens are kept per server in the web view's `localStorage`, so the user
 * stays signed in across restarts until the refresh token expires.
 *
 * A server that signs in with BlueID (`GET /api/auth/desktop`, the Blue suite) is preferred: its
 * public client `blueoffice-desktop` redirects to a loopback listener of the shell on a port
 * chosen at sign-in (`http://127.0.0.1:{port}/oauth/callback`, RFC 8252 §7.3), and discovery and
 * the token endpoint go through the shell (BlueID sends no CORS headers for the web view).
 */
import {
  OidcSession,
  fetchOidcConfig,
  resolveOidcEndpoints,
  type KeyValueStore,
  type OidcFetch,
} from '../oidc';
import type { AuthSession, ShellIntegration, UserInfo } from '../types';

/** Path of the sign-in redirect (`<scheme>://auth/oidc`). */
export const DESKTOP_OIDC_PATH = 'auth/oidc';

/** Path of the BlueID loopback redirect (registered at BlueID as `http://127.0.0.1/oauth/callback`). */
export const LOOPBACK_PATH = '/oauth/callback';

/** What the shell does for a BlueID sign-in (Tauri commands `oidc_http`, `oidc_loopback_start`). */
export interface NativeOidc {
  /** `GET url`, or `POST url` with a form body; HTTPS, outside the web view. */
  http(url: string, form?: string): Promise<{ status: number; body: string }>;
  /** Starts the one-shot loopback listener; resolves its port. The redirect arrives as an auth callback. */
  loopback(): Promise<number>;
}

/** `GET /api/auth/desktop` of a BlueID-enabled BlueOffice server. */
interface BlueIdDesktopConfig {
  issuer: string;
  clientId: string;
  resource?: string;
  scope?: string;
}

export type DesktopScheme = 'bluedoc' | 'bluesheet' | 'blueslide';

export interface DesktopAuthOptions {
  scheme: DesktopScheme;
  shell: Pick<ShellIntegration, 'openExternal' | 'onAuthCallback'>;
  fetch?: OidcFetch;
  /** Token store (default `localStorage`). */
  storage?: KeyValueStore;
  now?: () => number;
  random?: (n: number) => Uint8Array;
  /** The shell's BlueID sign-in helpers; without them only the older OIDC client is used. */
  native?: NativeOidc;
  /** Calls `fn` when another window changes the shared storage (the window's `storage` event). */
  onStorageChange?: (fn: () => void) => void;
}

/** Is `url` a BlueOffice sign-in redirect (not a BlueDrive one, `…://auth`)? */
export function isOidcCallback(url: string): boolean {
  if (/^http:\/\/127\.0\.0\.1:\d+\/oauth\/callback(?:[?#]|$)/.test(url)) return true;
  const m = /^blue(?:doc|sheet|slide):\/\/([^?#]*)/i.exec(url);
  return !!m && m[1]?.replace(/\/+$/, '') === DESKTOP_OIDC_PATH;
}

/** `store` with every key prefixed (tokens of different servers stay apart). */
function prefixed(store: KeyValueStore, prefix: string): KeyValueStore {
  return {
    getItem: (k) => store.getItem(`${prefix}${k}`),
    setItem: (k, v) => store.setItem(`${prefix}${k}`, v),
    removeItem: (k) => store.removeItem(`${prefix}${k}`),
  };
}

const memoryStore = (): KeyValueStore => {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
  };
};

/**
 * {@link AuthSession} of the desktop shell: anonymous until {@link DesktopAuth.configure}
 * finds an OIDC client on the BlueOffice server.
 */
export class DesktopAuth implements AuthSession {
  private session: OidcSession | null = null;
  private api: string | null = null;
  private offSession: (() => void) | null = null;
  private readonly listeners = new Set<(u: UserInfo | null) => void>();
  private readonly errors = new Set<(e: Error) => void>();
  private offCallback: (() => void) | null = null;

  constructor(private readonly o: DesktopAuthOptions) {
    // The app's windows share their storage: one that signs in, out or refreshes the tokens
    // tells the others through a `storage` event.
    this.o.onStorageChange?.(() => this.session?.reload());
  }

  /** Listens for the sign-in redirect (once a provider is configured). */
  private listen(): void {
    this.offCallback ??=
      this.o.shell.onAuthCallback?.((url) => {
        if (!isOidcCallback(url) || !this.session) return;
        this.session.handleRedirect(url).catch((e: unknown) => {
          const err = e instanceof Error ? e : new Error(String(e));
          this.errors.forEach((f) => f(err));
        });
      }) ?? null;
  }

  /** An OIDC client is configured on the current server. */
  get enabled(): boolean {
    return this.session !== null;
  }

  get user(): UserInfo | null {
    return this.session?.user ?? null;
  }

  /**
   * Uses the OIDC client of the BlueOffice server at `api` (`null`: no server,
   * anonymous). Returns whether sign-in is available.
   */
  async configure(api: string | null): Promise<boolean> {
    const base = api ? api.replace(/\/+$/, '') : null;
    if (base === this.api && (this.session || !base)) return this.enabled;
    const before = this.user?.id ?? null;
    this.api = base;
    this.offSession?.();
    this.offSession = null;
    this.session = null;
    const fetchImpl = this.o.fetch ?? defaultFetch;
    const storage = this.o.storage ?? globalThis.localStorage ?? memoryStore();
    const blueId =
      base && this.o.native
        ? await this.blueIdSession(base, fetchImpl, this.o.native, storage)
        : null;
    if (blueId && this.api === base) {
      this.session = blueId;
      this.offSession = blueId.onChange((u) => this.listeners.forEach((f) => f(u)));
      this.listen();
    }
    const cfg =
      base && !this.session ? await fetchOidcConfig(base, fetchImpl).catch(() => null) : null;
    if (cfg && this.api === base && base) {
      const endpoints = await resolveOidcEndpoints(cfg, fetchImpl).catch(() => null);
      if (endpoints && this.api === base) {
        this.session = new OidcSession({
          endpoints,
          redirectUri: `${this.o.scheme}://${DESKTOP_OIDC_PATH}`,
          fetch: fetchImpl,
          storage: prefixed(storage, `blueoffice.desktop.${base}|`),
          navigate: (url) => void this.o.shell.openExternal?.(url),
          ...(this.o.now ? { now: this.o.now } : {}),
          ...(this.o.random ? { random: this.o.random } : {}),
        });
        this.offSession = this.session.onChange((u) => this.listeners.forEach((f) => f(u)));
        this.listen();
      }
    }
    if ((this.user?.id ?? null) !== before) this.listeners.forEach((f) => f(this.user));
    return this.enabled;
  }

  /** The BlueID session of a server that signs in with BlueID, else `null`. */
  private async blueIdSession(
    base: string,
    fetchImpl: OidcFetch,
    native: NativeOidc,
    storage: KeyValueStore,
  ): Promise<OidcSession | null> {
    const res = await fetchImpl(`${base}/api/auth/desktop`).catch(() => null);
    if (!res?.ok) return null;
    const cfg = (await res.json().catch(() => null)) as Partial<BlueIdDesktopConfig> | null;
    if (!cfg?.issuer || !cfg.clientId) return null;
    const viaShell: OidcFetch = async (url, init) => {
      const r = await native.http(url, init?.method === 'POST' ? (init.body ?? '') : undefined);
      return {
        ok: r.status >= 200 && r.status < 300,
        status: r.status,
        json: async () => JSON.parse(r.body) as unknown,
      };
    };
    const endpoints = await resolveOidcEndpoints(
      { authority: cfg.issuer, clientId: cfg.clientId, scope: cfg.scope ?? null },
      viaShell,
    ).catch(() => null);
    if (!endpoints) return null;
    return new OidcSession({
      endpoints: { ...endpoints, ...(cfg.resource ? { resource: cfg.resource } : {}) },
      redirectUri: `http://127.0.0.1${LOOPBACK_PATH}`,
      prepareRedirect: async () => `http://127.0.0.1:${await native.loopback()}${LOOPBACK_PATH}`,
      fetch: viaShell,
      storage: prefixed(storage, `blueoffice.desktop.blueid.${base}|`),
      navigate: (url) => void this.o.shell.openExternal?.(url),
      ...(this.o.now ? { now: this.o.now } : {}),
      ...(this.o.random ? { random: this.o.random } : {}),
    });
  }

  onChange(fn: (u: UserInfo | null) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** Sign-in failures (state mismatch, token endpoint errors). */
  onError(fn: (e: Error) => void): () => void {
    this.errors.add(fn);
    return () => this.errors.delete(fn);
  }

  getAccessToken(): Promise<string | null> {
    return this.session?.getAccessToken() ?? Promise.resolve(null);
  }

  /** Opens the provider's sign-in page in the system browser. */
  async signIn(): Promise<void> {
    if (!this.session) throw new Error('auth.notConfigured');
    if (!this.o.shell.openExternal) throw new Error('signIn.unsupported');
    await this.session.signIn();
  }

  async signOut(): Promise<void> {
    await this.session?.signOut();
  }

  dispose(): void {
    this.offCallback?.();
    this.offCallback = null;
    this.offSession?.();
  }
}

const defaultFetch: OidcFetch = (url, init) =>
  globalThis.fetch(url, init).then((r) => ({ ok: r.ok, status: r.status, json: () => r.json() }));
