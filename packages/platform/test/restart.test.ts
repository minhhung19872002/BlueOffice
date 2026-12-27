import { expect, it, vi } from 'vitest';
import { answerRestart } from '../src/desktop/restart';
import { LeaveGuard, type LeaveAnswer } from '../src/unsaved';

async function window(changed: boolean, answer: LeaveAnswer = 'cancel') {
  const guard = new LeaveGuard();
  guard.attach({
    name: () => 'a.docx',
    changed: () => changed,
    save: async () => {},
    ask: async () => answer,
  });
  const on = new Map<string, () => void>();
  const said: string[] = [];
  const accept = vi.fn();
  const show = vi.fn(async () => {});
  const closing = vi.fn(async () => {});
  await answerRestart({
    guard,
    listen: async (event, handler) => {
      on.set(event, handler);
      return () => {};
    },
    answer: async (a) => said.push(a),
    show,
    closing,
    accept,
  });
  return { said, accept, show, closing, fire: (event: string) => on.get(event)!() };
}

it('an unchanged window agrees unasked and takes no more input until the app stays', async () => {
  const w = await window(false);
  w.fire('app-may-leave');
  await vi.waitFor(() => expect(w.said).toEqual(['seen', 'yes']));
  expect(w.show).not.toHaveBeenCalled();
  expect(w.accept.mock.calls).toEqual([[false]]);
  w.fire('app-stay');
  expect(w.accept.mock.calls).toEqual([[false], [true]]);
  expect(w.closing).not.toHaveBeenCalled();
  w.fire('app-leaving');
  await vi.waitFor(() => expect(w.said).toEqual(['seen', 'yes', 'yes']));
  expect(w.closing).toHaveBeenCalledOnce();
});

it('Cancel in a changed window keeps the app; Don’t save lets it go', async () => {
  const w = await window(true);
  w.fire('app-may-leave');
  await vi.waitFor(() => expect(w.said).toEqual(['seen', 'no']));
  expect(w.show).toHaveBeenCalledOnce();
  expect(w.accept).not.toHaveBeenCalled();
  const other = await window(true, 'discard');
  other.fire('app-may-leave');
  await vi.waitFor(() => expect(other.said).toEqual(['seen', 'yes']));
});
