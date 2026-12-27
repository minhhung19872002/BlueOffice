import type { Page } from '@playwright/test';

/** Requests to the engine worker without an answer yet, kept on the page by {@link trackEngine}. */
type Tracked = { __engineWaits?: Set<number> };

/** Counts what the editor asks the engine worker; call it before the page is opened. */
export async function trackEngine(page: Page) {
  await page.addInitScript(() => {
    const waits = new Set<number>();
    (window as Tracked).__engineWaits = waits;
    const heard = new WeakSet<Worker>();
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (this: Worker, ...args: unknown[]) {
      // `EngineRequest` (packages/platform/src/web/protocol.ts): one answer for each id.
      const m = args[0] as { id?: unknown; method?: unknown } | null;
      if (typeof m?.id === 'number' && typeof m.method === 'string') {
        waits.add(m.id);
        if (!heard.has(this)) {
          heard.add(this);
          this.addEventListener('message', (e: MessageEvent<{ id?: number } | null>) => {
            if (typeof e.data?.id === 'number') waits.delete(e.data.id);
          });
        }
      }
      Reflect.apply(post, this, args);
    };
  });
}

/**
 * Waits until the engine has answered every key and click so far. The next queued command is sent
 * in the same task that applies an answer, so with none waiting the caret stands where the last
 * key put it. A key press returns before that: the engine works in a worker.
 */
export async function engineAnswered(page: Page) {
  await page.waitForFunction(() => (window as Tracked).__engineWaits?.size === 0);
}
