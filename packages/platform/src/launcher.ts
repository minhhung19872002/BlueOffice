/**
 * The organization's custom app tiles (BlueAdmin contract 2.5, P-OFFICE-14) for the app
 * launcher, served by the BlueOffice server at `GET /api/launcher/tiles` (it trades the
 * person's token for BlueAdmin's `launcher.read`). Never throws: anything that goes wrong
 * means no tiles, and the page goes on.
 */
import type { AuthSession } from './types';

/** A tile: an https link with its name, description and icon. */
export interface LauncherTile {
  id: string;
  name: string;
  url: string;
  description: string | null;
  iconUrl: string | null;
}

/** Most tiles an organization has (contract 2.5). */
export const LAUNCHER_MAX_TILES = 24;

function https(u: unknown): u is string {
  if (typeof u !== 'string') return false;
  try {
    return new URL(u).protocol === 'https:';
  } catch {
    return false;
  }
}

/** The signed-in person's tiles; `[]` when signed out, for guests, or on any failure. */
export async function fetchLauncherTiles(
  api: string,
  auth: AuthSession | null,
  fetchImpl: (url: string, init?: RequestInit) => Promise<Response> = (u, i) => window.fetch(u, i),
): Promise<LauncherTile[]> {
  if (!auth?.user) return [];
  try {
    const token = await auth.getAccessToken().catch(() => null);
    const extra = (await auth.requestHeaders?.().catch(() => ({}))) ?? {};
    const r = await fetchImpl(`${api}/api/launcher/tiles`, {
      // Web BFF: its cookie; a bearer token (desktop) needs none (see fetchOrganizationPolicy).
      credentials: token ? 'omit' : 'include',
      headers: {
        Accept: 'application/json',
        ...extra,
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
      },
    });
    if (!r.ok) return [];
    const body = (await r.json()) as { items?: unknown };
    if (!Array.isArray(body.items)) return [];
    const tiles: LauncherTile[] = [];
    for (const raw of body.items as Record<string, unknown>[]) {
      if (tiles.length >= LAUNCHER_MAX_TILES) break;
      const { id, name, url, description, iconUrl } = raw ?? {};
      // Only https links are shown (contract 2.5), whatever the server sends.
      if (typeof id !== 'string' || typeof name !== 'string' || !name || !https(url)) continue;
      tiles.push({
        id,
        name,
        url,
        description: typeof description === 'string' && description ? description : null,
        iconUrl: https(iconUrl) ? iconUrl : null,
      });
    }
    return tiles;
  } catch {
    return [];
  }
}
