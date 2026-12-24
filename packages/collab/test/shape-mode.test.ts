/** When BlueSheet's room changes the way it shares shapes (shapeMode.ts). */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CAP_EDIT, CAP_SHAPES, OLD_MS, QUIET_MS, ShapeMode } from '../src';

const NEW = [CAP_SHAPES, CAP_EDIT];

function room(me = 5) {
  const calls: [boolean, boolean, boolean][] = [];
  const o = { peers: [] as { id: number; caps: string[] }[], foreign: 0, edit: true };
  const mode: ShapeMode = new ShapeMode({
    me,
    peers: () => o.peers,
    canEdit: () => o.edit,
    sync: async (...a) => {
      calls.push(a);
      return o.foreign;
    },
    run: () => void mode.run(),
  });
  const last = () => calls[calls.length - 1];
  return { mode, calls, last, o };
}

describe('ShapeMode', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('settles nothing before the first exchange of presence is over', async () => {
    const r = room();
    await r.mode.run();
    expect(r.calls).toEqual([]);
    r.mode.join();
    await r.mode.run();
    expect(r.last()).toEqual([false, true, false]);
    await vi.advanceTimersByTimeAsync(QUIET_MS + 100);
    // Alone in the room: everybody is new.
    expect(r.last()).toEqual([false, true, true]);
    r.mode.dispose();
  });

  it('counts an older build as present while its presence lapses', async () => {
    const r = room();
    r.mode.join();
    r.o.peers = [{ id: 9, caps: [] }];
    await r.mode.run();
    expect(r.last()![0]).toBe(true);
    r.o.peers = [];
    await vi.advanceTimersByTimeAsync(OLD_MS - 1000);
    expect(r.calls.every((c) => c[0])).toBe(true);
    r.o.peers = [{ id: 9, caps: [] }];
    await r.mode.run();
    r.o.peers = [];
    await vi.advanceTimersByTimeAsync(OLD_MS - 1000);
    expect(r.calls.every((c) => c[0])).toBe(true);
    await vi.advanceTimersByTimeAsync(2000);
    expect(r.last()).toEqual([false, true, true]);
    r.mode.dispose();
  });

  it('takes a sheet of an unannounced older build for a sign of it', async () => {
    const r = room();
    r.mode.join();
    await vi.advanceTimersByTimeAsync(QUIET_MS + 100);
    r.o.foreign = 1;
    r.mode.touch();
    await r.mode.run();
    await vi.advanceTimersByTimeAsync(QUIET_MS + 100);
    expect(r.last()).toEqual([true, true, true]);
    await vi.advanceTimersByTimeAsync(OLD_MS);
    expect(r.last()).toEqual([false, true, true]);
    r.mode.dispose();
  });

  it('leads as the lowest id that may edit, while connected', async () => {
    const r = room();
    r.mode.join();
    const lead = async () => {
      await r.mode.run();
      return r.last()![1];
    };
    r.o.peers = [{ id: 3, caps: NEW }];
    expect(await lead()).toBe(false);
    r.o.peers = [{ id: 3, caps: [CAP_SHAPES] }];
    expect(await lead()).toBe(true);
    r.mode.setOnline(false);
    expect(await lead()).toBe(false);
    r.mode.setOnline(true);
    expect(await lead()).toBe(true);
    expect(r.last()![2]).toBe(false);
    r.o.edit = false;
    expect(await lead()).toBe(false);
    r.mode.dispose();
  });
});
