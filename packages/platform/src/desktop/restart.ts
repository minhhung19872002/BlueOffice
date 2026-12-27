/**
 * The shell wants to end the whole app (restart into an update, `leave.rs`): this window asks
 * about its unsaved changes and answers. Once it agreed it takes no more input until the app is
 * gone, or stays because another window said no.
 */
import type { LeaveGuard } from '../unsaved';

export type Listen = (event: string, handler: () => void) => Promise<() => void>;

export async function answerRestart(o: {
  guard: LeaveGuard;
  listen: Listen;
  answer: (answer: 'seen' | 'yes' | 'no') => Promise<unknown>;
  /** The window comes to the front for the question. */
  show: () => Promise<void>;
  /** Last work before the end. */
  closing?: (() => Promise<unknown> | undefined) | undefined;
  /** The page takes input or not. */
  accept: (input: boolean) => void;
}): Promise<void> {
  const say = (answer: 'seen' | 'yes' | 'no') => void o.answer(answer).catch(() => {});
  await o.listen('app-may-leave', () => {
    say('seen');
    void (async () => {
      if (o.guard.atRisk) await o.show().catch(() => {});
      return o.guard.mayLeave();
    })()
      .catch(() => false)
      .then((ok) => {
        if (ok) o.accept(false);
        say(ok ? 'yes' : 'no');
      });
  });
  await o.listen('app-leaving', () => {
    void Promise.resolve()
      .then(() => o.closing?.())
      .catch(() => {})
      .then(() => say('yes'));
  });
  await o.listen('app-stay', () => o.accept(true));
}
