// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import {
  ARRAY_PART,
  LeaveGuard,
  type OpenedFile,
  type Platform,
  type SheetCommand,
  type SheetHost,
  type WorkbookInfo,
} from '@blueoffice/platform';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BlueSheetEditor } from '../src';

afterEach(cleanup);
vi.setConfig({ testTimeout: 40_000 });

globalThis.ResizeObserver ??= class {
  observe() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

/** An editor on an engine that only keeps cell inputs; what each save would write is in `files`. */
async function setup() {
  const cells = new Map<string, string>();
  const calls: string[] = [];
  const files: Record<string, string>[] = [];
  const over: { exec?: (cmd: SheetCommand) => unknown; open?: () => Promise<WorkbookInfo> } = {};
  let picked: OpenedFile | null = null;
  const wb: WorkbookInfo = {
    name: 'Book.xlsx',
    sheets: [
      {
        name: 'Sheet1',
        lastRow: null,
        lastCol: null,
        frozenRows: 0,
        frozenCols: 0,
        hidden: false,
        hiddenRows: [],
        hiddenCols: [],
        autoFilter: null,
        merges: [],
        charts: 0,
        pivots: 0,
        protected: false,
        tabColor: null,
      },
    ],
    encrypted: false,
    macros: false,
    structureLocked: false,
  };
  const host = {
    init: async () => {},
    open: vi.fn(async () => (over.open ? over.open() : wb)),
    newWorkbook: vi.fn(async () => wb),
    info: async () => wb,
    render: async (v: { width: number; height: number }) => ({
      width: v.width,
      height: v.height,
      commands: [],
    }),
    hitTest: async () => ({ kind: 'cell', row: 2, col: 1 }),
    rangeRect: async () => ({ x: 30, y: 15, w: 48, h: 15 }),
    contentSize: async () => [2000, 3000],
    cell: async (_s: number, row: number, col: number) => {
      const v = cells.get(`${row},${col}`) ?? '';
      return { address: `${String.fromCharCode(65 + col)}${row + 1}`, input: v, display: v };
    },
    setInputs: vi.fn(async (_s: number, list: [number, number, string][]) => {
      calls.push('setInputs');
      for (const [r, c, v] of list) cells.set(`${r},${c}`, v);
    }),
    structural: async () => {},
    undo: vi.fn(async () => true),
    redo: async () => false,
    save: vi.fn(async () => {
      calls.push('save');
      files.push(Object.fromEntries(cells));
      return new Uint8Array([80, 75]);
    }),
    exportPdf: vi.fn(async () => {
      files.push(Object.fromEntries(cells));
      return new Uint8Array([37]);
    }),
    getGlyphOutlines: async () => [],
    exec: vi.fn(async (cmd: SheetCommand) => {
      const r = over.exec?.(cmd);
      if (r !== undefined) return r;
      switch (cmd.cmd) {
        case 'presets':
          return { numberFormats: [], cellStyles: ['Normal'] };
        case 'validation':
          return { list: null };
        case 'spellText':
          return { issues: [] };
        case 'region':
          return { r0: 0, c0: 0, r1: 2, c1: 1 };
        case 'columnEntries':
        case 'names':
        case 'charts':
        case 'pivots':
          return [];
        default:
          return { ok: true };
      }
    }),
  } as unknown as SheetHost;
  const leave = new LeaveGuard();
  const names: string[] = [];
  const replaced: string[] = [];
  const p = {
    kind: 'web',
    files: {
      openFile: async () => picked,
      saveFile: async (_b: Uint8Array, n: string) => {
        names.push(n);
        return n;
      },
      replaceFile: async (path: string) => {
        replaced.push(path);
        return 'saved';
      },
    },
    clipboard: { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} },
    print: { printPdf: async () => {} },
    window: { setTitle: vi.fn(), openNew: async () => {}, leave },
    shell: {
      recentFiles: async () => [],
      addRecentFile: async () => {},
      onOpenRequest: () => () => {},
    },
    sheet: host,
  } as unknown as Platform;
  render(<BlueSheetEditor platform={p} language="en-US" />);
  await screen.findByRole('tab', { name: 'Sheet1' });
  const input = screen.getByLabelText('Cell editor') as HTMLTextAreaElement;
  await waitFor(() =>
    expect(document.querySelector('[data-app="sheet"]')!.getAttribute('aria-busy')).toBe('false'),
  );
  return {
    host,
    leave,
    calls,
    files,
    names,
    replaced,
    over,
    input,
    pick: (f: OpenedFile) => (picked = f),
    type: (text: string) => fireEvent.input(input, { target: { value: text } }),
  };
}

const press = (el: Element, key: string) => fireEvent.keyDown(el, { key, ctrlKey: true });

describe('BlueSheet: what is typed in a cell goes into the file', () => {
  it('Ctrl+S while typing enters the cell first', async () => {
    const s = await setup();
    s.type('typed');
    press(s.input, 's');
    await waitFor(() => expect(s.names).toHaveLength(1));
    expect(s.files.at(-1)).toEqual({ '0,0': 'typed' });
    expect(s.calls).toEqual(['setInputs', 'save']);
    expect(s.leave.atRisk).toBe(false);
  });

  it('Save on the title bar while typing enters the cell first', async () => {
    const s = await setup();
    s.type('typed');
    fireEvent.click(document.querySelector('[data-command="qat:file.save"]')!);
    await waitFor(() => expect(s.names).toHaveLength(1));
    expect(s.files.at(-1)).toEqual({ '0,0': 'typed' });
  });

  it('writes nothing when the entry is refused; the text stays in the cell', async () => {
    const s = await setup();
    (s.host.setInputs as ReturnType<typeof vi.fn>).mockRejectedValue(new Error(ARRAY_PART));
    s.type('typed');
    press(s.input, 's');
    await waitFor(() => expect(s.host.setInputs).toHaveBeenCalled());
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(s.names).toEqual([]);
    expect(s.input.value).toBe('typed');
    expect(s.leave.atRisk).toBe(true);
  });
});

describe('BlueSheet: unsaved changes', () => {
  it('are none in a new workbook, some after an entry, none after saving', async () => {
    const s = await setup();
    expect(s.leave.atRisk).toBe(false);
    s.type('1');
    expect(s.leave.atRisk).toBe(true);
    fireEvent.keyDown(s.input, { key: 'Enter' });
    await waitFor(() => expect(s.host.setInputs).toHaveBeenCalled());
    expect(s.leave.atRisk).toBe(true);
    await waitFor(() => expect(s.input.value).toBe(''));
    press(s.input, 's');
    await waitFor(() => expect(s.names).toHaveLength(1));
    await waitFor(() => expect(s.leave.atRisk).toBe(false));
  });

  it('closing asks and Save writes the entry still being typed', async () => {
    const s = await setup();
    s.type('last words');
    let left: Promise<boolean>;
    act(() => {
      left = s.leave.mayLeave();
    });
    fireEvent.click(await screen.findByTestId('unsaved-save'));
    await act(async () => expect(await left).toBe(true));
    expect(s.files.at(-1)).toEqual({ '0,0': 'last words' });
  });

  it('a file that does not open leaves Save writing to the file it had', async () => {
    const s = await setup();
    s.pick({ bytes: new Uint8Array([80, 75]), name: 'First.xlsx', path: '/data/First.xlsx' });
    press(s.input, 'o');
    await waitFor(() => expect(s.host.open).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(document.querySelector('[data-app="sheet"]')!.getAttribute('aria-busy')).toBe('false'),
    );
    s.over.open = async () => {
      throw new Error('damaged');
    };
    s.pick({ bytes: new Uint8Array([1]), name: 'Broken.xlsx', path: '/data/Broken.xlsx' });
    press(s.input, 'o');
    await waitFor(() => expect(s.host.open).toHaveBeenCalledTimes(2));
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    press(s.input, 's');
    await waitFor(() => expect(s.replaced).toEqual(['/data/First.xlsx']));
    expect(s.names).toEqual([]);
  });
});

it('Create Table without headers stops when the cells cannot be moved down', async () => {
  const s = await setup();
  s.over.exec = (cmd) => {
    if (cmd.cmd === 'shiftCells') throw new Error('sheet.shiftBlocked');
    return undefined;
  };
  press(s.input, 't');
  const box = (await screen.findByRole('dialog')).querySelector<HTMLInputElement>(
    'input[type="checkbox"]',
  )!;
  if (box.checked) fireEvent.click(box);
  fireEvent.click(screen.getByRole('button', { name: 'OK' }));
  await waitFor(() =>
    expect(s.host.exec).toHaveBeenCalledWith(expect.objectContaining({ cmd: 'shiftCells' })),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
  // The first row of the data was not overwritten, and no table was made.
  expect(s.host.setInputs).not.toHaveBeenCalled();
  expect(s.host.exec).not.toHaveBeenCalledWith(expect.objectContaining({ cmd: 'createTable' }));
});
