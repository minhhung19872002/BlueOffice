import { describe, expect, it } from 'vitest';
import { fetchLauncherTiles, type AuthSession } from '../src';

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

function session(token: string | null): AuthSession {
  return {
    user: { id: 'u', name: 'An' },
    signIn: async () => {},
    signOut: async () => {},
    getAccessToken: async () => token,
  };
}

describe('organization app tiles (BlueAdmin contract 2.5)', () => {
  it('reads the tiles with the bearer token and keeps only https links', async () => {
    const calls: [string, RequestInit | undefined][] = [];
    const tiles = await fetchLauncherTiles('https://office.test', session('tok'), async (u, i) => {
      calls.push([u, i]);
      return json({
        items: [
          {
            id: 'a',
            name: 'Chấm công',
            url: 'https://hr.acme.test',
            description: 'Giờ làm',
            iconUrl: 'https://hr.acme.test/i.png',
          },
          { id: 'b', name: 'Cũ', url: 'http://old.acme.test', description: null, iconUrl: null },
          {
            id: 'c',
            name: 'Wiki',
            url: 'https://wiki.acme.test',
            description: '',
            iconUrl: 'javascript:alert(1)',
          },
        ],
      });
    });
    expect(calls[0]?.[0]).toBe('https://office.test/api/launcher/tiles');
    expect(calls[0]?.[1]?.credentials).toBe('omit');
    expect((calls[0]?.[1]?.headers as Record<string, string>).Authorization).toBe('Bearer tok');
    expect(tiles).toEqual([
      {
        id: 'a',
        name: 'Chấm công',
        url: 'https://hr.acme.test',
        description: 'Giờ làm',
        iconUrl: 'https://hr.acme.test/i.png',
      },
      { id: 'c', name: 'Wiki', url: 'https://wiki.acme.test', description: null, iconUrl: null },
    ]);
  });

  it('gives no tiles when signed out, on errors or on a broken answer', async () => {
    let asked = 0;
    const count = async () => {
      asked += 1;
      return json({ items: [] });
    };
    expect(await fetchLauncherTiles('', { ...session(null), user: null }, count)).toEqual([]);
    expect(asked).toBe(0);
    expect(await fetchLauncherTiles('', session(null), async () => json({}, 500))).toEqual([]);
    expect(await fetchLauncherTiles('', session(null), async () => new Response('<html>'))).toEqual(
      [],
    );
    expect(
      await fetchLauncherTiles('', session(null), async () => {
        throw new TypeError('offline');
      }),
    ).toEqual([]);
  });
});
