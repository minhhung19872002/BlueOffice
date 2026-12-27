import { describe, expect, it, vi } from 'vitest';
import { interceptClose, type CloseApi } from '../src/desktop';
import type { SheetCommand, SheetHost } from '../src/sheet';
import { SHEET_COMMAND_KINDS } from '../src/sheetCommandKinds';
import {
  ChangeCount,
  countSheetChanges,
  guardUnload,
  LeaveGuard,
  type EditKeeper,
  type GuardedDocument,
  type LeaveAnswer,
} from '../src/unsaved';
import { openDocumentWindow, takeWindowDocument } from '../src/windows';
import type { OfflineCache } from '../src/types';

/** A document with one unsaved change; `answer` is what the user says. */
function openDoc(answer: LeaveAnswer, saves = true) {
  const state = { changed: true, typing: false, asked: [] as string[] };
  const doc: GuardedDocument = {
    name: () => 'Plan.docx',
    changed: () => state.changed,
    typing: () => state.typing,
    save: vi.fn(async () => {
      if (saves) state.changed = false;
    }),
    discard: vi.fn(),
    ask: async (name) => {
      state.asked.push(name);
      return answer;
    },
  };
  return { state, doc };
}

function fakeWindow() {
  let request = () => {};
  const stop = vi.fn();
  const api: CloseApi = {
    onCloseRequested: async (h) => {
      request = h;
      return stop;
    },
    destroy: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    show: vi.fn(async () => {}),
  };
  return {
    api,
    stop,
    /** Title bar, Alt+F4, task bar: all arrive as this request. */
    close: async () => {
      request();
      await new Promise((r) => setTimeout(r, 0));
      await new Promise((r) => setTimeout(r, 0));
    },
  };
}

describe('LeaveGuard', () => {
  it('goes at once when nothing changed or no document is open', async () => {
    const guard = new LeaveGuard();
    expect(await guard.mayLeave()).toBe(true);
    const { doc, state } = openDoc('cancel');
    state.changed = false;
    guard.attach(doc);
    expect(await guard.mayLeave()).toBe(true);
    expect(state.asked).toEqual([]);
  });

  it('names the file; Cancel keeps it, Save saves, Don’t save gives the changes up', async () => {
    for (const [answer, leaves] of [
      ['cancel', false],
      ['save', true],
      ['discard', true],
    ] as const) {
      const guard = new LeaveGuard();
      const { doc, state } = openDoc(answer);
      guard.attach(doc);
      expect(await guard.mayLeave()).toBe(leaves);
      expect(state.asked).toEqual(['Plan.docx']);
      expect(doc.save).toHaveBeenCalledTimes(answer === 'save' ? 1 : 0);
      expect(doc.discard).toHaveBeenCalledTimes(answer === 'discard' ? 1 : 0);
    }
  });

  it('stays when Save As was cancelled or saving failed', async () => {
    const guard = new LeaveGuard();
    guard.attach(openDoc('save', false).doc);
    expect(await guard.mayLeave()).toBe(false);
  });

  it('asks once for two requests at the same time', async () => {
    const guard = new LeaveGuard();
    const { doc, state } = openDoc('discard');
    guard.attach(doc);
    expect(await Promise.all([guard.mayLeave(), guard.mayLeave()])).toEqual([true, true]);
    expect(state.asked).toHaveLength(1);
  });

  it('does not ask while a collaboration room holds the edits, but for text only typed', async () => {
    const guard = new LeaveGuard();
    const { doc, state } = openDoc('discard');
    let online = true;
    const keeper: EditKeeper = { held: () => online, dropped: vi.fn() };
    guard.attach(doc, keeper);
    expect(await guard.mayLeave()).toBe(true);
    expect(state.asked).toEqual([]);
    state.typing = true;
    expect(guard.atRisk).toBe(true);
    state.typing = false;
    online = false;
    expect(await guard.mayLeave()).toBe(true);
    expect(state.asked).toHaveLength(1);
    expect(keeper.dropped).toHaveBeenCalledTimes(1);
  });

  it('forgets a document whose editor is gone', () => {
    const guard = new LeaveGuard();
    const off = guard.attach(openDoc('cancel').doc);
    expect(guard.atRisk).toBe(true);
    off();
    expect(guard.atRisk).toBe(false);
  });
});

describe('closing a desktop window', () => {
  it('asks and closes on Save or Don’t save, stays on Cancel and asks again', async () => {
    for (const answer of ['save', 'discard', 'cancel'] as const) {
      const guard = new LeaveGuard();
      const { doc, state } = openDoc(answer);
      guard.attach(doc);
      const w = fakeWindow();
      await interceptClose(guard, undefined, async () => w.api);
      await w.close();
      expect(state.asked).toEqual(['Plan.docx']);
      expect(w.api.destroy).toHaveBeenCalledTimes(answer === 'cancel' ? 0 : 1);
      if (answer === 'cancel') {
        await w.close();
        expect(state.asked).toHaveLength(2);
      }
    }
  });

  it('closes an unchanged window at once, after the last work of a host session', async () => {
    const w = fakeWindow();
    const closing = vi.fn(async () => {});
    await interceptClose(new LeaveGuard(), closing, async () => w.api);
    await w.close();
    expect(closing).toHaveBeenCalledTimes(1);
    expect(w.api.show).not.toHaveBeenCalled();
    expect(w.api.destroy).toHaveBeenCalledTimes(1);
  });

  it('leaves the close to the shell when it refuses ours, and nobody is stuck', async () => {
    const guard = new LeaveGuard();
    const { doc, state } = openDoc('discard');
    doc.discard = async () => {
      throw new Error('the copy is in use');
    };
    guard.attach(doc);
    const w = fakeWindow();
    w.api.destroy = vi.fn(async () => {
      throw new Error('not allowed');
    });
    await interceptClose(guard, undefined, async () => w.api);
    await w.close();
    await vi.waitFor(() => expect(w.api.close).toHaveBeenCalledTimes(1));
    expect(state.asked).toHaveLength(1);
    expect(w.stop).toHaveBeenCalledTimes(1);
    expect(w.stop.mock.invocationCallOrder[0]!).toBeLessThan(
      vi.mocked(w.api.close).mock.invocationCallOrder[0]!,
    );
  });

  it('a save that throws keeps the window', async () => {
    const guard = new LeaveGuard();
    const { doc } = openDoc('save');
    doc.save = async () => {
      throw new Error('disk full');
    };
    guard.attach(doc);
    const w = fakeWindow();
    await interceptClose(guard, undefined, async () => w.api);
    await w.close();
    expect(w.api.destroy).not.toHaveBeenCalled();
  });
});

describe('closing a browser tab', () => {
  it('lets the browser ask only while something is at risk', () => {
    const guard = new LeaveGuard();
    const { doc, state } = openDoc('cancel');
    guard.attach(doc);
    const tab = new EventTarget();
    guardUnload(guard, tab as unknown as Window);
    const leave = () => {
      const e = new Event('beforeunload', { cancelable: true });
      tab.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(leave()).toBe(true);
    state.changed = false;
    expect(leave()).toBe(false);
  });
});

describe('unsaved changes of a workbook', () => {
  const host = (over: Partial<SheetHost> = {}) =>
    ({
      setInputs: async () => {},
      exec: async () => null,
      undo: async () => false,
      ...over,
    }) as unknown as SheetHost;

  it('counts edits, not queries, refused edits or an empty undo', async () => {
    const changes = new ChangeCount();
    let fails = false;
    const s = countSheetChanges(
      host({
        setInputs: async () => {
          if (fails) throw new Error('sheet.protected');
        },
      }),
      changes,
    );
    await s.exec({ cmd: 'places' });
    await s.undo();
    fails = true;
    await expect(s.setInputs(0, [[0, 0, 'x']])).rejects.toThrow();
    expect(changes.changed).toBe(false);
    fails = false;
    await s.setInputs(0, [[0, 0, 'x']]);
    expect(changes.changed).toBe(true);
  });

  // Recovery copies and the question on closing go by this mark: every way to change a workbook.
  const at = { sheet: 0, row: 0, col: 0 };
  const range = { r0: 0, c0: 0, r1: 1, c1: 1 };
  const ways: Record<string, (s: SheetHost) => Promise<unknown>> = {
    'cells typed': (s) => s.setInputs(0, [[0, 0, 'x']]),
    'text pasted': (s) =>
      s.exec({ cmd: 'setInputs', sheet: 0, cells: [[0, 0, 'x']], pasted: true }),
    'cells pasted': (s) => s.exec({ cmd: 'paste', ...at } as unknown as SheetCommand),
    'objects pasted': (s) => s.exec({ cmd: 'pasteShapes', sheet: 0, data: '' } as SheetCommand),
    'cells filled': (s) => s.exec({ cmd: 'autofill' } as unknown as SheetCommand),
    'cells dragged away': (s) => s.exec({ cmd: 'cutTaken' } as unknown as SheetCommand),
    'rows inserted': (s) => s.structural(0, true, 0, 1, false),
    undo: (s) => s.undo(),
    redo: (s) => s.redo(),
    'pivot made': (s) => s.exec({ cmd: 'pivotCreate' } as unknown as SheetCommand),
    'pivot refreshed': (s) => s.exec({ cmd: 'pivotRefresh' } as unknown as SheetCommand),
    sorted: (s) => s.exec({ cmd: 'sort', sheet: 0, range } as unknown as SheetCommand),
    'table made': (s) => s.exec({ cmd: 'createTable' } as unknown as SheetCommand),
    'chart made': (s) => s.exec({ cmd: 'insertChart' } as unknown as SheetCommand),
    'chart moved': (s) => s.exec({ cmd: 'moveChart' } as unknown as SheetCommand),
    'several at once': (s) =>
      s.exec({
        cmd: 'batch',
        cmds: [{ cmd: 'places' }, { cmd: 'merge' }],
      } as unknown as SheetCommand),
    'a command nobody listed': (s) => s.exec({ cmd: 'brandNew' } as unknown as SheetCommand),
  };
  it.each(Object.keys(ways))(
    '%s: the workbook is unsaved, before and after a save',
    async (way) => {
      const changes = new ChangeCount();
      const done = async () => true;
      const s = countSheetChanges(
        host({
          setInputs: async () => {},
          structural: async () => {},
          undo: done,
          redo: done,
        }),
        changes,
      );
      await ways[way]!(s);
      expect(changes.changed).toBe(true);
      changes.saved();
      await ways[way]!(s);
      expect(changes.changed).toBe(true);
    },
  );

  it('every command that is not a question marks the workbook', async () => {
    const wrong: string[] = [];
    for (const [cmd, kind] of Object.entries(SHEET_COMMAND_KINDS)) {
      if (cmd === 'batch' || cmd === 'copyShapes') continue;
      const changes = new ChangeCount();
      await countSheetChanges(host({}), changes).exec({ cmd } as unknown as SheetCommand);
      if (changes.changed !== (kind !== 'read')) wrong.push(cmd);
    }
    expect(wrong).toEqual([]);
  });

  it('a change made while the file is written stays unsaved', async () => {
    const changes = new ChangeCount();
    changes.mark();
    const written = changes.now;
    changes.mark();
    changes.saved(written);
    expect(changes.changed).toBe(true);
    changes.saved();
    expect(changes.changed).toBe(false);
  });

  it('counts what another window of the same workbook changed', () => {
    const changes = new ChangeCount();
    let tell = () => {};
    const s = countSheetChanges(
      host({
        onExternalChange: (l) => {
          tell = l;
          return () => {};
        },
      }),
      changes,
    );
    const seen = vi.fn();
    s.onExternalChange?.(seen);
    tell();
    expect(seen).toHaveBeenCalledTimes(1);
    expect(changes.changed).toBe(true);
  });
});

it('New Window hands unsaved changes over instead of asking about them', async () => {
  const kept = new Map<string, Uint8Array>();
  const offline = {
    get: async (k: string) => kept.get(k) ?? null,
    put: async (k: string, b: Uint8Array) => void kept.set(k, b),
    delete: async (k: string) => void kept.delete(k),
  } as unknown as OfflineCache;
  const leave = new LeaveGuard();
  leave.attach(openDoc('cancel').doc);
  await openDocumentWindow(
    { offline, window: { setTitle: () => {}, openNew: async () => {}, leave } },
    { bytes: new Uint8Array([1]), name: 'Plan.docx' },
    { location: { pathname: '/doc', search: '' }, navigate: () => {}, id: 'w1' },
  );
  expect(leave.atRisk).toBe(false);
  expect((await takeWindowDocument(offline, 'w1'))?.unsaved).toBe(true);
  // The page that goes on with it: nothing edited there yet, still in no file.
  const next = new LeaveGuard();
  next.carry();
  const { doc, state } = openDoc('cancel');
  state.changed = false;
  next.attach(doc);
  expect(next.atRisk).toBe(true);
  next.saved();
  expect(next.atRisk).toBe(false);
});
