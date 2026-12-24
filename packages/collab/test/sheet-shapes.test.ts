/**
 * Shapes of BlueSheet between a build that merges them and a client whose engine lacks the call
 * (`collabSync`; an installed desktop version): the room stays in the way the older one knows.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import { initSync, WasmCollab, WasmSheet } from '@blueoffice/engine-wasm';
import { collabSheetHost, wasmEngine, type SheetLike } from '../src';

beforeAll(() => {
  const root = join(__dirname, '..', '..', '..');
  initSync({
    module: readFileSync(join(root, 'packages', 'engine-wasm', 'pkg', 'bo_wasm_bg.wasm')),
  });
});
beforeEach(() => void vi.useFakeTimers({ now: 1_800_000_000_000 }));
afterEach(() => void vi.useRealTimers());

const parse = <T>(s: string): T => JSON.parse(s) as T;

function peer(id: number, merges: boolean) {
  const e = new WasmSheet();
  e.setLocale('en-US');
  e.newWorkbook('chung.xlsx');
  const exec = async <T>(cmd: { cmd: string }) => parse<T>(e.exec(JSON.stringify(cmd)));
  const host: SheetLike = {
    info: async () => parse(e.info()),
    setInputs: async (s, list) => e.setInputs(s, JSON.stringify(list)),
    exec,
    cell: async (s, r, c) => parse(e.cell(s, r, c)),
    undo: async () => e.undo(),
    redo: async () => e.redo(),
    collabStart: async (seed, i) => parse(e.collabStart(seed, i)),
    collabLocal: async () => parse(e.collabLocal()),
    collabApply: async (j) => parse(e.collabApply(j)),
    ...(merges ? { collabSync: async (a, b, c) => parse(e.collabSync(a, b, c)) } : {}),
  };
  const replica = new WasmCollab(id);
  const engine = wasmEngine(replica);
  const outbox: Uint8Array[] = [];
  const user = { userId: `u${id}`, name: `U${id}`, color: '#123456' };
  const flush = () => void outbox.push(...engine.drainOutbox());
  const shared = collabSheetHost(host, replica, flush, user);
  return {
    engine,
    shared,
    outbox,
    put: (name: string, x: number) =>
      shared.exec({
        cmd: 'putDrawing',
        sheet: 0,
        rect: [x, 40, 60, 30],
        shape: 'rect',
        name,
      } as { cmd: string }),
    names: async () => {
      const list = await exec<{ name: string }[]>({ cmd: 'drawings', sheet: 0 } as {
        cmd: string;
      });
      return list.map((s) => s.name.split(' ')[0]).sort();
    },
    open: () =>
      (parse<{ meta?: Record<string, string> }>(replica.fullState()).meta?.soe ?? '').includes(
        '"open":true',
      ),
  };
}
type Peer = ReturnType<typeof peer>;

async function settle(a: Peer, b: Peer) {
  for (let i = 0; i < 4; i++)
    for (const [p, q] of [
      [a, b],
      [b, a],
    ] as const) {
      for (const f of p.outbox.splice(0)) for (const r of q.engine.receive(f)) p.engine.receive(r);
      await q.shared.remoteApplied();
    }
}

async function enter(a: Peer, b: Peer) {
  for (const r of a.engine.receive(b.engine.start())) b.engine.receive(r);
  for (const r of b.engine.receive(a.engine.start())) a.engine.receive(r);
  await b.shared.remoteApplied();
  b.shared.collabSelect('Sheet1', 'B2');
  for (let t = 0; t < 8; t++) {
    await settle(a, b);
    await vi.advanceTimersByTimeAsync(1000);
  }
  await settle(a, b);
}

async function room(merges: boolean) {
  const a = peer(11, true);
  const b = peer(12, merges);
  await a.shared.seed();
  a.shared.collabSelect('Sheet1', 'A1');
  await enter(a, b);
  return [a, b] as const;
}

it('merges shapes drawn at once when both can', async () => {
  const [a, b] = await room(true);
  expect(a.open()).toBe(true);
  await Promise.all([a.put('A', 10), b.put('B', 200)]);
  await settle(a, b);
  expect(await a.names()).toEqual(['A', 'B']);
  expect(await b.names()).toEqual(['A', 'B']);
});

it('treats a client without the call as an older build', async () => {
  const [a, b] = await room(false);
  expect(a.open()).toBe(false);
  await a.put('A', 10);
  await settle(a, b);
  await b.put('B', 200);
  await settle(a, b);
  await vi.advanceTimersByTimeAsync(60_000);
  await settle(a, b);
  expect(a.open()).toBe(false);
  expect(await a.names()).toEqual(['A', 'B']);
  expect(await b.names()).toEqual(['A', 'B']);
});

it('undoes no older edit in place of one it can no longer reach', async () => {
  const a = peer(11, true);
  await a.shared.seed();
  a.shared.collabSelect('Sheet1', 'A1');
  await vi.advanceTimersByTimeAsync(8000);
  await a.shared.remoteApplied();
  expect(a.open()).toBe(true);
  await a.shared.setInputs(0, [[0, 0, 'x']]);
  await a.put('A', 10);
  const b = peer(12, false);
  await enter(a, b);
  expect(a.open()).toBe(false);
  // One undo is one step: the shape is out of reach, the cell before it stays.
  expect(await a.shared.undo!()).toBe(false);
  expect(a.shared.collabStepLost?.()).toBe(true);
  expect(await a.names()).toEqual(['A']);
  expect((await a.shared.cell(0, 0, 0)).input).toBe('x');
  // The next one is the cell's.
  expect(await a.shared.undo!()).toBe(true);
  expect(a.shared.collabStepLost?.()).toBe(false);
  expect((await a.shared.cell(0, 0, 0)).input).toBe('');
});
