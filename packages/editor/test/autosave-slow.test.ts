import { expect, it } from 'vitest';
import type { OfflineCache, TakenCopy } from '@blueoffice/platform';
import { AutosaveSlots, oneAtATime } from '../src/autosaveSlots';

/** A shell that keeps the last two copies taken, as the desktop does, and writes slowly. */
function shell(slow: number) {
  const files = new Map<string, Uint8Array>();
  const stored: number[] = [];
  let kept: number[] = [];
  let id = 0;
  const wait = () => new Promise((r) => setTimeout(r, slow));
  const offline: OfflineCache = {
    get: async (key) => files.get(key) ?? null,
    put: async (key, bytes) => {
      await wait();
      files.set(key, bytes);
    },
    delete: async (key) => void files.delete(key),
    take: async (): Promise<TakenCopy> => {
      const own = ++id;
      kept = [...kept, own].slice(-2);
      return {
        store: async () => {
          if (!kept.includes(own)) throw new Error('copy:gone');
          kept = kept.filter((k) => k !== own);
          await wait();
          stored.push(own);
        },
        forget: async () => {},
      };
    },
  };
  return { offline, stored };
}

async function autosave(guard: typeof oneAtATime) {
  const { offline, stored } = shell(20);
  const slots = new AutosaveSlots(offline);
  const keep = guard(() =>
    slots.take(async () => new Uint8Array()).then((copy) => slots.write('a.docx', copy)),
  );
  const timer = setInterval(keep, 2);
  await new Promise((r) => setTimeout(r, 400));
  clearInterval(timer);
  return stored.length;
}

it('copies are stored although writing one takes longer than the timer waits', async () => {
  expect(await autosave(oneAtATime)).toBeGreaterThan(1);
});

it('a copy that failed does not end the later ones', async () => {
  let calls = 0;
  const tick = oneAtATime(async () => {
    calls++;
    throw new Error('disk full');
  });
  tick();
  tick();
  expect(calls).toBe(1);
  await new Promise((r) => setTimeout(r, 0));
  tick();
  expect(calls).toBe(2);
});

it('nothing to do does not count as running', () => {
  let calls = 0;
  const tick = oneAtATime(() => void calls++);
  tick();
  tick();
  expect(calls).toBe(2);
});
