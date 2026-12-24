import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TOKEN_MARGIN_MS, TOKEN_RETRY_MS, keepHostToken, wopiMessenger } from '../src';
import type { FetchLike, HostedSession } from '../src';

const ORIGIN = 'https://drive.example';
const HOUR = 3_600_000;
const START = Date.UTC(2026, 11, 24, 8);

const session = (expiresAt: number | null): HostedSession => ({
  sessionId: 's1',
  sessionToken: 'st',
  mode: 'edit',
  file: { id: 'f1', name: 'a.docx' },
  allowedOrigins: [ORIGIN],
  accessTokenExpiresAt: expiresAt === null ? null : new Date(expiresAt).toISOString(),
});

function setup(expiresAt: number | null, answer: () => { status: number; expiresAt?: number }) {
  const listeners = new Set<(e: MessageEvent) => void>();
  const parent = { postMessage: vi.fn() };
  const messenger = wopiMessenger(
    { origin: ORIGIN, close: false, sharing: false, versions: false, editNotification: false },
    parent,
    {
      addEventListener: (_, fn) => listeners.add(fn),
      removeEventListener: (_, fn) => listeners.delete(fn),
    },
  );
  const receive = (MessageId: string, Values: unknown, origin = ORIGIN) =>
    listeners.forEach((fn) =>
      fn({ origin, data: JSON.stringify({ MessageId, Values }) } as MessageEvent),
    );
  const fetchImpl = vi.fn<FetchLike>(async () => {
    const a = answer();
    return {
      ok: a.status === 200,
      status: a.status,
      json: async () => session(a.expiresAt ?? null),
      arrayBuffer: async () => new ArrayBuffer(0),
    };
  });
  receive('Host_PostmessageReady', {});
  const keeper = keepHostToken({ api: '', session: session(expiresAt), messenger, fetchImpl });
  const asked = () =>
    parent.postMessage.mock.calls
      .map((c) => JSON.parse(c[0] as string) as { MessageId: string; Values: unknown })
      .filter((m) => m.MessageId === 'App_TokenExpiring')
      .map((m) => m.Values);
  return { keeper, receive, fetchImpl, asked };
}

describe('host token of a WOPI session', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(START);
  });
  afterEach(() => vi.useRealTimers());

  it('asks before the expiry, again until a token arrives, and hands it to the server', async () => {
    const end = START + 10 * HOUR;
    const t = setup(end, () => ({ status: 200, expiresAt: end + 10 * HOUR }));
    await vi.advanceTimersByTimeAsync(10 * HOUR - TOKEN_MARGIN_MS - 1000);
    expect(t.asked()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(t.asked()).toEqual([{ ExpiresAt: end }]);
    await vi.advanceTimersByTimeAsync(TOKEN_RETRY_MS);
    expect(t.asked()).toHaveLength(2);

    t.receive('Host_AccessToken', { AccessToken: 'new', AccessTokenTtl: end + 10 * HOUR });
    await vi.advanceTimersByTimeAsync(0);
    const [url, init] = t.fetchImpl.mock.calls[0]!;
    expect(url).toBe('/api/sessions/s1/refresh');
    expect(init?.headers?.['x-session-token']).toBe('st');
    expect(JSON.parse(init?.body as string)).toEqual({
      token: 'new',
      tokenTtl: end + 10 * HOUR,
    });
    // Quiet until the margin before the new expiry (the token came one minute into the last margin).
    await vi.advanceTimersByTimeAsync(10 * HOUR - TOKEN_RETRY_MS - 1000);
    expect(t.asked()).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(t.asked()).toHaveLength(3);
    expect(t.asked()[2]).toEqual({ ExpiresAt: end + 10 * HOUR });
    t.keeper.dispose();
  });

  it('ignores tokens from another origin and messages without a token', async () => {
    const t = setup(START + HOUR, () => ({ status: 200 }));
    t.receive('Host_AccessToken', { AccessToken: 'stolen' }, 'https://evil.example');
    t.receive('Host_AccessToken', { AccessToken: '' });
    t.receive('Host_AccessToken', null);
    await vi.advanceTimersByTimeAsync(0);
    expect(t.fetchImpl).not.toHaveBeenCalled();
    t.keeper.dispose();
  });

  it('keeps asking when the server refuses the token, and asks at once after a 401', async () => {
    const t = setup(null, () => ({ status: 403 }));
    await vi.advanceTimersByTimeAsync(HOUR);
    expect(t.asked()).toEqual([]);
    t.keeper.ask();
    expect(t.asked()).toEqual([{ ExpiresAt: null }]);
    t.receive('Host_AccessToken', { AccessToken: 'of somebody else' });
    await vi.advanceTimersByTimeAsync(TOKEN_RETRY_MS);
    expect(t.asked()).toHaveLength(2);
    t.keeper.dispose();
    await vi.advanceTimersByTimeAsync(HOUR);
    expect(t.asked()).toHaveLength(2);
  });
});
