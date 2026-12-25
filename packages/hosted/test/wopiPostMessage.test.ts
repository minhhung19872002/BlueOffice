import { describe, expect, it, vi } from 'vitest';
import { hostReadyWatch, wopiMessenger, type WopiPostMessage } from '../src';

const settings: WopiPostMessage = {
  origin: 'https://drive.example',
  close: true,
  sharing: true,
  versions: false,
  editNotification: false,
};

function frame() {
  const listeners = new Set<(e: MessageEvent) => void>();
  return {
    self: {
      addEventListener: (_: 'message', fn: (e: MessageEvent) => void) => listeners.add(fn),
      removeEventListener: (_: 'message', fn: (e: MessageEvent) => void) => listeners.delete(fn),
    },
    receive(origin: string, data: unknown) {
      listeners.forEach((fn) => fn({ origin, data } as MessageEvent));
    },
    listeners,
  };
}

describe('WOPI PostMessage', () => {
  it('queues messages until Host_PostmessageReady, then posts them to the host origin only', () => {
    const parent = { postMessage: vi.fn() };
    const f = frame();
    const m = wopiMessenger(settings, parent, f.self, () => 1000);
    m.send('App_LoadingStatus', { DocumentLoadedTime: 1000 });
    expect(parent.postMessage).not.toHaveBeenCalled();
    expect(m.ready).toBe(false);

    // Wrong origin, not JSON, other message: ignored.
    f.receive('https://evil.example', JSON.stringify({ MessageId: 'Host_PostmessageReady' }));
    f.receive(settings.origin, 'not json');
    f.receive(settings.origin, JSON.stringify({ MessageId: 'Grab_Focus' }));
    expect(m.ready).toBe(false);

    f.receive(settings.origin, JSON.stringify({ MessageId: 'Host_PostmessageReady', Values: {} }));
    expect(m.ready).toBe(true);
    expect(parent.postMessage).toHaveBeenCalledWith(
      JSON.stringify({
        MessageId: 'App_LoadingStatus',
        SendTime: 1000,
        Values: { DocumentLoadedTime: 1000 },
      }),
      'https://drive.example',
    );

    m.send('UI_Close');
    expect(JSON.parse(parent.postMessage.mock.calls[1]![0] as string)).toEqual({
      MessageId: 'UI_Close',
      SendTime: 1000,
      Values: {},
    });
    expect(parent.postMessage.mock.calls[1]![1]).toBe('https://drive.example');

    m.dispose();
    expect(f.listeners.size).toBe(0);
  });

  it('sends at once when the host page was ready while the document still opened', () => {
    const parent = { postMessage: vi.fn() };
    const f = frame();
    const ready = hostReadyWatch(f.self);
    f.receive('https://evil.example', JSON.stringify({ MessageId: 'Other' }));
    f.receive(settings.origin, JSON.stringify({ MessageId: 'Host_PostmessageReady' }));
    expect(ready('https://evil.example')).toBe(false);
    const m = wopiMessenger(settings, parent, f.self, () => 1, ready(settings.origin));
    m.send('UI_Close');
    expect(parent.postMessage).toHaveBeenCalledTimes(1);
  });
});
