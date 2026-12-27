// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LeaveGuard, type OfflineCache, type Platform } from '@blueoffice/platform';
import { afterEach, expect, it, vi } from 'vitest';
import { useRecovery, type RecoverySource, type RecoveryTools } from '../src/useRecovery';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const enc = new TextEncoder();

function setup(source: Partial<RecoverySource> = {}, offline: Partial<OfflineCache> = {}) {
  const kept = new Map<string, Uint8Array>([
    ['x.autosave.list', enc.encode('["x.autosave.1"]')],
    ['x.autosave.1.name', enc.encode('cũ.xlsx')],
    ['x.autosave.1.xlsx', new Uint8Array([1])],
  ]);
  const leave = new LeaveGuard();
  const state = { changed: false, version: 0 };
  leave.attach({
    name: () => 'a.xlsx',
    changed: () => state.changed,
    save: async () => {},
    ask: async () => 'cancel',
  });
  const platform = {
    offline: {
      get: async (k: string) => kept.get(k) ?? null,
      put: async (k: string, v: Uint8Array) => void kept.set(k, v),
      delete: async (k: string) => void kept.delete(k),
      ...offline,
    },
    window: { leave },
  } as unknown as Platform;
  const open = vi.fn(async () => true);
  let tools!: RecoveryTools;
  function Host() {
    tools = useRecovery(
      platform,
      (k) => k,
      { prefix: 'x.autosave', ext: 'xlsx' },
      {
        name: 'a.xlsx',
        changed: () => state.changed,
        version: () => state.version,
        bytes: async () => new Uint8Array([2]),
        mayLeave: () => leave.mayLeave(),
        open,
        fail: (e) => {
          throw e;
        },
        ...source,
      },
      1000,
    );
    return <>{tools.bar}</>;
  }
  render(<Host />);
  const files = () => [...kept].filter(([k]) => k.endsWith('.xlsx')).map(([, v]) => v[0]);
  return { state, leave, open, files, tools: () => tools };
}

it('keeps a copy of changes only, until they are saved', async () => {
  vi.useFakeTimers();
  const h = setup();
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(h.files()).toEqual([1]);
  h.state.changed = true;
  h.state.version = 1;
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(h.files()).toEqual([1, 2]);
  // Something was typed while the file was written.
  await act(() => h.tools().saved());
  expect(h.files()).toEqual([1, 2]);
  h.state.changed = false;
  await act(() => h.tools().saved());
  expect(h.files()).toEqual([1]);
});

it('the bytes of a document given up meanwhile are no copy', async () => {
  let give!: (b: Uint8Array) => void;
  const h = setup({ bytes: () => new Promise((done) => (give = done)) });
  const keeping = h.tools().keep();
  await act(() => h.tools().drop());
  give(new Uint8Array([3]));
  await keeping;
  expect(h.files()).toEqual([1]);
});

it('the shell stores what was taken; what was given up meanwhile is forgotten', async () => {
  const log: string[] = [];
  const bytes = vi.fn(async () => new Uint8Array([2]));
  let wait: Promise<void> | null = null;
  const take = async (kind: string) => {
    log.push(`take ${kind}`);
    await wait;
    return {
      store: async (key: string) => void log.push(`store ${key.replace(/[^.]+(?=\.xlsx)/, 'ID')}`),
      forget: async () => void log.push('forget'),
    };
  };
  const h = setup({ bytes }, { take });
  await act(() => h.tools().keep());
  expect(log).toEqual(['take xlsx', 'store x.autosave.ID.xlsx']);
  let go!: () => void;
  wait = new Promise((done) => (go = done));
  const keeping = h.tools().keep();
  await act(() => h.tools().drop());
  go();
  await keeping;
  expect(log.slice(2)).toEqual(['take xlsx', 'forget']);
  expect(bytes).not.toHaveBeenCalled();
});

it('a restored copy is unsaved until it has a file; Cancel keeps the open document', async () => {
  const h = setup();
  h.state.changed = true;
  fireEvent.click(await screen.findByText('recovery.restore'));
  await waitFor(() => expect(h.leave.atRisk).toBe(true));
  await act(async () => {});
  expect(h.open).not.toHaveBeenCalled();
  h.state.changed = false;
  fireEvent.click(screen.getByText('recovery.restore'));
  await waitFor(() => expect(screen.queryByTestId('recovery')).toBeNull());
  expect(h.open).toHaveBeenCalledWith({ name: 'cũ.xlsx', bytes: new Uint8Array([1]) });
  expect(h.leave.atRisk).toBe(true);
  expect(h.tools().recovered).toBe(true);
  // The copy of this window now, and the only one.
  expect(h.files()).toEqual([1]);
  h.leave.saved();
  await act(() => h.tools().saved());
  expect(h.files()).toEqual([]);
});
