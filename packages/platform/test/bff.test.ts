import { describe, expect, it } from 'vitest';
import { policyBlocksCommand, type OrganizationPolicy } from '../src';
import { BffSession, fetchOrganizationPolicy, serverHeaders } from '../src/web';

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

describe('BffSession (BlueID through the server)', () => {
  it('is null when the server has no BlueID session endpoint', async () => {
    const s = await BffSession.load({
      api: '',
      fetch: async () => new Response('', { status: 404 }),
    });
    expect(s).toBeNull();
  });

  it('reads the signed-in person and sends the anti-forgery header, never a token', async () => {
    const s = await BffSession.load({
      api: '',
      fetch: async () =>
        json({ signedIn: true, sub: 'u1', name: 'An', csrfHeader: 'X-BlueOffice-Csrf' }),
    });
    expect(s?.user).toEqual({ id: 'u1', name: 'An' });
    expect(await s?.getAccessToken()).toBeNull();
    expect(await serverHeaders(s ?? undefined)).toEqual({ 'X-BlueOffice-Csrf': '1' });
  });

  it('signs out at the server and then at BlueID', async () => {
    const calls: string[] = [];
    const went: string[] = [];
    const s = await BffSession.load({
      api: 'http://api',
      navigate: (u) => went.push(u),
      fetch: async (url, init) => {
        calls.push(`${init?.method ?? 'GET'} ${url}`);
        return url.endsWith('/signout')
          ? json({ url: 'https://id.blue.test/connect/endsession?x=1' })
          : json({ signedIn: true, sub: 'u1' });
      },
    });
    const seen: unknown[] = [];
    s?.onChange((u) => seen.push(u));
    await s?.signOut();
    expect(calls).toEqual(['GET http://api/api/auth/session', 'POST http://api/api/auth/signout']);
    expect(seen).toEqual([null]);
    expect(s?.user).toBeNull();
    expect(went).toEqual(['https://id.blue.test/connect/endsession?x=1']);
  });

  it('signs in through the server with a local return path', async () => {
    const went: string[] = [];
    const s = await BffSession.load({
      api: '',
      navigate: (u) => went.push(u),
      fetch: async () => json({ signedIn: false }),
    });
    await s?.signIn('/sheet?x=1');
    expect(went).toEqual(['/api/auth/signin?returnUrl=%2Fsheet%3Fx%3D1']);
  });
});

describe('organization policy', () => {
  const policy: OrganizationPolicy = {
    addins: 'ALL',
    vbaMacros: 'KEEP',
    blueScript: 'DISABLED',
    digitalSignatures: 'DISABLED',
    signatureTimestampUrl: null,
    externalSharing: 'ANYONE',
    linkMaxDays: 0,
    defaultFormats: { doc: 'docx', sheet: 'xlsx', slide: 'pptx' },
  };

  it('turns BlueScript and signing commands off, keeps viewing macros and checking signatures', () => {
    expect(policyBlocksCommand(policy, 'script.editor')).toBe(true);
    expect(policyBlocksCommand(policy, 'script.record')).toBe(true);
    expect(policyBlocksCommand(policy, 'script.viewMacros')).toBe(false);
    expect(policyBlocksCommand(policy, 'file.sign')).toBe(true);
    expect(policyBlocksCommand(policy, 'file.verifySignatures')).toBe(false);
    expect(policyBlocksCommand(undefined, 'file.sign')).toBe(false);
    expect(
      policyBlocksCommand(
        { ...policy, blueScript: 'NO_SCHEDULES', digitalSignatures: 'ALLOWED' },
        'file.sign',
      ),
    ).toBe(false);
  });

  it('is fetched only for a signed-in person', async () => {
    const anon = {
      user: null,
      getAccessToken: async () => null,
      signIn: async () => {},
      signOut: async () => {},
    };
    expect(await fetchOrganizationPolicy('', anon, async () => json(policy))).toBeUndefined();
    const signed = { ...anon, user: { id: 'u', name: 'u' }, getAccessToken: async () => 't' };
    let auth = '';
    const got = await fetchOrganizationPolicy('', signed, async (_u, init) => {
      auth = new Headers(init?.headers).get('authorization') ?? '';
      return json(policy);
    });
    expect(got?.blueScript).toBe('DISABLED');
    expect(auth).toBe('Bearer t');
    expect(await fetchOrganizationPolicy('', signed, async () => json({}, 500))).toBeUndefined();
  });
});
