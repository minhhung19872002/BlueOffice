import { afterEach, expect, it, vi } from 'vitest';
import { watchSession } from '../src/desktop/session';
import { LeaveGuard } from '../src/unsaved';

afterEach(() => vi.useRealTimers());

it('tells the shell about unsaved changes; the end of the session keeps a copy, then closes', async () => {
  vi.useFakeTimers();
  const guard = new LeaveGuard();
  let changed = false;
  const done: string[] = [];
  guard.attach({
    name: () => 'a.docx',
    changed: () => changed,
    save: async () => {},
    ask: async () => 'cancel',
    keep: async () => done.push('copy'),
  });
  const hold = vi.fn(async (_unsaved: boolean) => {});
  let ending = () => {};
  const stop = await watchSession({
    guard,
    listen: async (_event, handler) => {
      ending = handler;
      return () => {};
    },
    hold,
    close: async () => done.push('close'),
  });
  await vi.advanceTimersByTimeAsync(2000);
  expect(hold).not.toHaveBeenCalled();
  changed = true;
  await vi.advanceTimersByTimeAsync(2000);
  expect(hold.mock.calls).toEqual([[true]]);
  ending();
  await vi.advanceTimersByTimeAsync(0);
  expect(done).toEqual(['copy', 'close']);
  changed = false;
  await vi.advanceTimersByTimeAsync(500);
  expect(hold.mock.calls).toEqual([[true], [false]]);
  // Nothing unsaved: no copy is left behind.
  ending();
  await vi.advanceTimersByTimeAsync(0);
  expect(done).toEqual(['copy', 'close', 'close']);
  stop();
});
