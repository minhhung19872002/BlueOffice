/**
 * Closing a desktop window (title bar, Alt+F4, task bar, system menu): the shell holds the
 * close back while the page listens, asks the {@link LeaveGuard} and closes when it may.
 */
import type { LeaveGuard } from '../unsaved';

/** The window calls needed here (Tauri's current window; tests inject a fake). */
export interface CloseApi {
  /** Every request to close; the window stays open until {@link destroy}. */
  onCloseRequested(handler: () => void): Promise<() => void>;
  /** Closes without asking again. */
  destroy(): Promise<void>;
  /** An ordinary close: goes through when nobody listens to the request any more. */
  close(): Promise<void>;
  /** The window comes to the front: the question may be about a minimised one. */
  show(): Promise<void>;
}

/** How long the last work may take before the window closes anyway. */
const CLOSING_MS = 8000;

async function tauriClose(): Promise<CloseApi> {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const w = getCurrentWindow();
  return {
    onCloseRequested: (handler) =>
      w.onCloseRequested((e) => {
        e.preventDefault();
        handler();
      }),
    destroy: () => w.destroy(),
    close: () => w.close(),
    show: async () => {
      await w.unminimize();
      await w.setFocus();
    },
  };
}

/** Closing asks `guard`; `closing` runs once the window may go. Returns the undo. */
export async function interceptClose(
  guard: LeaveGuard,
  closing?: () => Promise<unknown> | undefined,
  api: () => Promise<CloseApi> = tauriClose,
): Promise<() => void> {
  const win = await api();
  let going = false;
  const stop = await win.onCloseRequested(() => {
    if (going) return;
    going = true;
    void (async () => {
      if (guard.atRisk) await win.show().catch(() => {});
      if (!(await guard.mayLeave())) return;
      await Promise.race([
        Promise.resolve(closing?.()).catch(() => {}),
        new Promise((done) => setTimeout(done, CLOSING_MS)),
      ]);
      await win.destroy().catch(async () => {
        // The shell refused: without a listener it closes the window by itself, now or at
        // the next request. The question was answered, so nothing is lost unasked.
        stop();
        await win.close();
      });
    })()
      // The question itself failed: the document stays, and the next request asks again.
      .catch(() => {})
      .finally(() => {
        going = false;
      });
  });
  return stop;
}
