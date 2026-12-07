/**
 * Web wiring of {@link OidcSession}: configuration from the BlueOffice server
 * (`GET /api/auth/config`), redirect URI `<origin><base>auth/callback`,
 * tokens in `sessionStorage`, navigation with `location.assign`.
 */
import { OidcSession, fetchOidcConfig, resolveOidcEndpoints, type OidcFetch } from '../oidc';
import { BffSession } from './bff';

/** Path (relative to the app base) the provider redirects back to. */
export const AUTH_CALLBACK_PATH = 'auth/callback';

export interface WebAuthOptions {
  /** Server base (`""` = same origin). */
  api: string;
  /** App base URL path (Vite `BASE_URL`, default `/`). */
  base?: string;
  fetch?: OidcFetch;
}

/**
 * The session of the server: its BlueID cookie session (BFF) when it signs in with BlueID, else
 * the OIDC session when it has a web client configured, else `null` (anonymous).
 */
export async function createWebAuth(o: WebAuthOptions): Promise<OidcSession | BffSession | null> {
  const bff = await BffSession.load({ api: o.api });
  if (bff) return bff;
  const fetchImpl: OidcFetch =
    o.fetch ??
    ((url, init) =>
      window.fetch(url, init).then((r) => ({ ok: r.ok, status: r.status, json: () => r.json() })));
  const cfg = await fetchOidcConfig(o.api, fetchImpl).catch(() => null);
  if (!cfg) return null;
  const endpoints = await resolveOidcEndpoints(cfg, fetchImpl);
  const base = o.base ?? '/';
  return new OidcSession({
    endpoints,
    redirectUri: new URL(`${base}${AUTH_CALLBACK_PATH}`, window.location.origin).toString(),
    fetch: fetchImpl,
    storage: window.sessionStorage,
    navigate: (url) => window.location.assign(url),
  });
}

/** The organization's policy for the signed-in person (moved to `../policy`). */
export { fetchOrganizationPolicy } from '../policy';
