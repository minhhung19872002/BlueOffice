import { describe, expect, it } from 'vitest';
import type { EngineRequest } from '../src/web/protocol';
import { WebEngineHost } from '../src/web';

/** The engine starts in the language of the page (BlueDoc, BlueSlide). */
describe('WebEngineHost', () => {
  it('starts the engine with the language of the interface', async () => {
    const sent: EngineRequest[] = [];
    const worker = {
      onmessage: null as ((e: { data: unknown }) => void) | null,
      postMessage(m: EngineRequest) {
        sent.push(m);
        queueMicrotask(() => this.onmessage?.({ data: { id: m.id, ok: true, result: 0 } }));
      },
      terminate() {},
    };
    const fonts = { list: async () => [], load: async () => new Uint8Array() };
    const host = new WebEngineHost(
      fonts as never,
      () => worker as unknown as Worker,
      undefined,
      () => 'en',
    );
    await host.init();
    expect(sent).toMatchObject([{ method: 'init', language: 'en' }]);
  });
});
