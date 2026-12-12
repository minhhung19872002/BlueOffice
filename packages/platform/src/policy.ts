/**
 * The organization's policy (BlueAdmin contract 1.0, `GET /api/org/policy`) applied by the
 * web and desktop shells: commands it turns off ({@link policyBlocksCommand}), the
 * time-stamping authority of signatures and the default file format of new documents.
 */
import type { AuthSession, OrganizationPolicy, SigningService } from './types';

/** HTTP fetch used to read the policy (the window's, or a test double). */
export type PolicyFetch = (url: string, init?: RequestInit) => Promise<Response>;

/**
 * The organization's policy for the signed-in person, or `undefined` when signed out, or the
 * server is older / unreachable (no restriction is applied then; the server enforces what it
 * can itself).
 */
export async function fetchOrganizationPolicy(
  api: string,
  auth: AuthSession | null,
  fetchImpl: PolicyFetch = (u, i) => window.fetch(u, i),
): Promise<OrganizationPolicy | undefined> {
  if (!auth?.user) return undefined;
  const token = await auth.getAccessToken().catch(() => null);
  const extra = (await auth.requestHeaders?.().catch(() => ({}))) ?? {};
  const r = await fetchImpl(`${api}/api/org/policy`, {
    // The web BFF signs in with its cookie; a bearer token (desktop, another origin) needs
    // none, and a credentialed request there would fail CORS.
    credentials: token ? 'omit' : 'include',
    headers: {
      Accept: 'application/json',
      ...extra,
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
  }).catch(() => null);
  if (!r?.ok) return undefined;
  return ((await r.json().catch(() => null)) as OrganizationPolicy | null) ?? undefined;
}

/**
 * The ODF type new files of `app` are saved in when the organization's default format is
 * OpenDocument, or `null` (OOXML). Presentations stay `.pptx`: the apps have no ODP writer
 * that keeps a deck's drawing yet, and a save must not lose content.
 */
export function organizationOdf(
  policy: OrganizationPolicy | undefined,
  app: 'doc' | 'sheet' | 'slide',
): 'odt' | 'ods' | null {
  const f = policy?.defaultFormats;
  if (app === 'doc' && f?.doc === 'odt') return 'odt';
  if (app === 'sheet' && f?.sheet === 'ods') return 'ods';
  return null;
}

/**
 * `signing` whose defaults take the organization's time-stamping authority (read when the
 * signing form opens, so a policy fetched later applies too).
 */
export function policySigning(
  signing: SigningService,
  policy: () => OrganizationPolicy | undefined,
): SigningService {
  const wrapped = Object.create(signing) as SigningService;
  wrapped.defaults = async () => {
    const d = await signing.defaults();
    const tsa = policy()?.signatureTimestampUrl;
    return tsa ? { ...d, tsaUrl: tsa } : d;
  };
  return wrapped;
}

/** A policy that turns nothing off (signed out, or a server without BlueAdmin). */
export function openPolicy(): OrganizationPolicy {
  return {
    addins: 'ALL',
    vbaMacros: 'KEEP',
    blueScript: 'ALLOWED',
    digitalSignatures: 'ALLOWED',
    signatureTimestampUrl: null,
    externalSharing: 'ANYONE',
    linkMaxDays: 0,
    defaultFormats: { doc: 'docx', sheet: 'xlsx', slide: 'pptx' },
  };
}

/**
 * Puts `next` (or {@link openPolicy} when `undefined`) into `target` in place and returns
 * whether it changed. A shell keeps one policy object for its whole life: every copy of its
 * `Platform` (an editor's, a hosted session's) holds the same object, so editors already open
 * follow a sign-in, a sign-out or a change made in BlueAdmin.
 */
export function replacePolicy(
  target: OrganizationPolicy,
  next: OrganizationPolicy | undefined,
): boolean {
  const value = next ?? openPolicy();
  const before = JSON.stringify(target);
  for (const k of Object.keys(target)) delete (target as unknown as Record<string, unknown>)[k];
  Object.assign(target, value, { defaultFormats: { ...value.defaultFormats } });
  return JSON.stringify(target) !== before;
}
