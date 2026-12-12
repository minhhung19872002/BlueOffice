import { describe, expect, it } from 'vitest';
import {
  fetchOrganizationPolicy,
  mimeFor,
  openPolicy,
  organizationOdf,
  policyBlocksCommand,
  policySigning,
  replacePolicy,
  type AuthSession,
  type OrganizationPolicy,
  type SigningService,
} from '../src';

const POLICY: OrganizationPolicy = {
  addins: 'ALL',
  vbaMacros: 'KEEP',
  blueScript: 'ALLOWED',
  digitalSignatures: 'ALLOWED',
  signatureTimestampUrl: 'https://tsa.acme.test/',
  externalSharing: 'ANYONE',
  linkMaxDays: 30,
  defaultFormats: { doc: 'odt', sheet: 'ods', slide: 'odp' },
};

const json = (body: unknown) =>
  new Response(JSON.stringify(body), { headers: { 'content-type': 'application/json' } });

function session(token: string | null, headers?: Record<string, string>): AuthSession {
  return {
    user: { id: 'u', name: 'An' },
    signIn: async () => {},
    signOut: async () => {},
    getAccessToken: async () => token,
    ...(headers ? { requestHeaders: async () => headers } : {}),
  };
}

describe('organization policy', () => {
  it('desktop: reads the policy with the BlueID token and no cookie (another origin)', async () => {
    let init: RequestInit | undefined;
    let url = '';
    const got = await fetchOrganizationPolicy(
      'https://office.acme.test',
      session('tok'),
      async (u, i) => {
        url = u;
        init = i;
        return json(POLICY);
      },
    );
    expect(url).toBe('https://office.acme.test/api/org/policy');
    expect(new Headers(init?.headers).get('authorization')).toBe('Bearer tok');
    expect(init?.credentials).toBe('omit');
    expect(got?.defaultFormats.doc).toBe('odt');
  });

  it('web: the server session cookie and its anti-forgery header, no token', async () => {
    let init: RequestInit | undefined;
    await fetchOrganizationPolicy(
      '',
      session(null, { 'X-BlueOffice-Csrf': '1' }),
      async (_u, i) => {
        init = i;
        return json(POLICY);
      },
    );
    expect(init?.credentials).toBe('include');
    const h = new Headers(init?.headers);
    expect(h.get('authorization')).toBeNull();
    expect(h.get('x-blueoffice-csrf')).toBe('1');
  });

  it('default formats: ODF for documents and workbooks; decks stay .pptx', () => {
    expect(organizationOdf(undefined, 'doc')).toBeNull();
    expect(organizationOdf(POLICY, 'doc')).toBe('odt');
    expect(organizationOdf(POLICY, 'sheet')).toBe('ods');
    // No ODP writer that keeps a deck's drawing: a save must not lose content.
    expect(organizationOdf(POLICY, 'slide')).toBe('odp');
    const ooxml = {
      ...POLICY,
      defaultFormats: { doc: 'docx', sheet: 'xlsx', slide: 'pptx' },
    } as const;
    expect(organizationOdf(ooxml, 'doc')).toBeNull();
    expect(organizationOdf(ooxml, 'sheet')).toBeNull();
    expect(mimeFor('a.odt')).toBe('application/vnd.oasis.opendocument.text');
    expect(mimeFor('a.ods')).toBe('application/vnd.oasis.opendocument.spreadsheet');
  });

  it('signatures take the time-stamping authority of the policy read later', async () => {
    const current: { policy?: OrganizationPolicy } = {};
    const base = {
      kinds: ['file'],
      defaults: async () => ({ tsaUrl: 'https://own.tsa/', remoteUrl: 'https://sign/' }),
      sign: async (b: Uint8Array) => b,
      verify: async () => ({ signatures: [] }),
    } as unknown as SigningService;
    const s = policySigning(base, () => current.policy);
    expect((await s.defaults()).tsaUrl).toBe('https://own.tsa/');
    current.policy = POLICY;
    expect(await s.defaults()).toEqual({
      tsaUrl: 'https://tsa.acme.test/',
      remoteUrl: 'https://sign/',
    });
    expect(s.kinds).toEqual(['file']);
    expect(await s.sign(new Uint8Array([1]), {} as never)).toEqual(new Uint8Array([1]));
  });
});

describe('replacePolicy', () => {
  it('changes the one object every copy of the platform holds', () => {
    const live = openPolicy();
    const editorCopy = { policy: live }; // what `{ ...platform }` gives an editor
    expect(policyBlocksCommand(editorCopy.policy, 'script.run')).toBe(false);

    expect(replacePolicy(live, { ...POLICY, blueScript: 'DISABLED' })).toBe(true);
    expect(policyBlocksCommand(editorCopy.policy, 'script.run')).toBe(true);
    expect(organizationOdf(editorCopy.policy, 'doc')).toBe('odt');
    expect(replacePolicy(live, { ...POLICY, blueScript: 'DISABLED' })).toBe(false);

    // Signed out: nothing is turned off, new files are OOXML again.
    expect(replacePolicy(live, undefined)).toBe(true);
    expect(policyBlocksCommand(editorCopy.policy, 'script.run')).toBe(false);
    expect(organizationOdf(editorCopy.policy, 'doc')).toBeNull();
    expect(live).toEqual(openPolicy());
  });
});
