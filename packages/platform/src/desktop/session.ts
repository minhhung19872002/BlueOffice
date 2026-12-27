/**
 * Sign-out and shutdown (`WM_QUERYENDSESSION`): Windows wants the answer at once, so the shell
 * always knows whether this window has unsaved changes. When it held the end of the session
 * back, a recovery copy is written first (the user may end the session anyway), then the window
 * closes as with its close button: it asks, and Windows goes on once it is gone.
 */
import type { LeaveGuard } from '../unsaved';
import type { Listen } from './restart';

/** How often the state is compared; the shell hears only of changes. */
const LOOK_MS = 500;

export async function watchSession(o: {
  guard: LeaveGuard;
  listen: Listen;
  /** Unsaved changes there are, or no more. */
  hold: (unsaved: boolean) => Promise<unknown>;
  /** The request of the close button. */
  close: () => Promise<unknown>;
}): Promise<() => void> {
  let held = false;
  const look = () => {
    const now = o.guard.atRisk;
    if (now === held) return;
    held = now;
    void o.hold(now).catch(() => {
      // Told again at the next look.
      held = !now;
    });
  };
  const timer = setInterval(look, LOOK_MS);
  const stop = await o.listen('session-ending', () => {
    void o.guard
      .keep()
      .catch(() => {})
      .then(() => o.close())
      .catch(() => {});
  });
  return () => {
    clearInterval(timer);
    stop();
  };
}
