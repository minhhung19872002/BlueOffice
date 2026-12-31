// @vitest-environment happy-dom
import {
  act,
  cleanup,
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react';
import { StrictMode } from 'react';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import type { DocInfo, EditCommand, EditResult, Platform } from '@blueoffice/platform';
import { BlueEditor } from '../src/BlueEditor';
import { CommandRegistry } from '../src/commands';
import { WORD_KEYS } from '../src/wordKeys';

// The whole editor is drawn here: on a machine busy with builds the default waits (1 s for a
// condition, 5 s for a test) end before a slow render does.
configure({ asyncUtilTimeout: 15_000 });
vi.setConfig({ testTimeout: 60_000 });

afterEach(cleanup);

const info = (name: string): DocInfo => ({
  name,
  pageCount: 1,
  pages: [{ width: 595, height: 842 }],
  wordCount: 0,
});

function result(name: string, bold: boolean, modified: boolean, doc?: DocInfo): EditResult {
  return {
    info: doc ?? info(name),
    selection: { anchor: { p: 0, o: 0 }, focus: { p: 0, o: 0 } },
    caret: { page: 0, x: 85, y: 56, h: 15 },
    rects: [],
    dirty: [0],
    format: {
      bold,
      italic: false,
      underline: false,
      strike: false,
      superscript: false,
      subscript: false,
      font: null,
      sizeHalfPoints: 26,
      color: null,
      highlight: null,
      align: 'Left',
      style: null,
      bullets: false,
      numbering: false,
      canUndo: modified,
      canRedo: false,
    },
    modified,
  };
}

function fakePlatform(): Platform & { opened: string[]; commands: EditCommand[]; saved: string[] } {
  const opened: string[] = [];
  const commands: EditCommand[] = [];
  const saved: string[] = [];
  let bold = false;
  let modified = false;
  let current = '';
  let openedInfo: DocInfo | undefined;
  return {
    opened,
    commands,
    saved,
    kind: 'web',
    files: { openFile: async () => null, saveFile: async (_b, n) => n },
    storage: {
      id: 'local',
      open: async () => ({
        ref: { provider: 'local', id: 'a.docx', name: 'a.docx' },
        bytes: new Uint8Array([1]),
        permissions: { edit: true, download: true, share: false },
      }),
      save: async (d) => d,
      saveAs: async (name, bytes) => {
        saved.push(name);
        return {
          ref: { provider: 'local', id: name, name },
          bytes,
          permissions: { edit: true, download: true, share: false },
        };
      },
    },
    clipboard: { readText: async () => '', writeText: async () => {}, writeHtml: async () => {} },
    fonts: { list: async () => [], load: async () => new Uint8Array() },
    print: { printPdf: async () => {} },
    engine: {
      backend: 'wasm',
      init: async () => {},
      open: async (_b, name) => {
        opened.push(name);
        current = name;
        // Edits of an opened file report its layout (3 pages), as the engine does.
        return (openedInfo = {
          name,
          pageCount: 3,
          pages: [
            { width: 595, height: 842 },
            { width: 595, height: 842 },
            { width: 595, height: 842 },
          ],
          wordCount: 42,
        });
      },
      getPage: async () => ({ width: 595, height: 842, commands: [] }),
      getGlyphOutlines: async () => [],
      exportPdf: async () => new Uint8Array([37]),
      newDocument: async (name) => {
        modified = false;
        current = name;
        openedInfo = undefined;
        return info(name);
      },
      command: async ({ now: _now, ...cmd }) => {
        commands.push(cmd);
        if (cmd.cmd === 'insertText') modified = true;
        if (cmd.cmd === 'formatText') bold = !bold;
        return result(current, bold, modified, openedInfo);
      },
      insertImage: async () => result('x', bold, modified),
      getMedia: async () => new Uint8Array(),
      saveDocx: async () => new Uint8Array([80, 75]),
      getSlideNotes: async () => '',
      savePptx: async () => new Uint8Array([80, 75]),
      slideCommand: async () => {
        throw new Error('not a presentation');
      },
      slideInsertPicture: async () => {
        throw new Error('not a presentation');
      },
      beginSave: async () => 1,
      markSaved: async () => {
        modified = false;
      },
      dispose: () => {},
    },
    auth: {
      user: null,
      getAccessToken: async () => null,
      signIn: async () => {},
      signOut: async () => {},
    },
    window: { setTitle: vi.fn(), openNew: async () => {} },
    offline: { get: async () => null, put: async () => {}, delete: async () => {} },
    shell: {
      recentFiles: async () => [],
      addRecentFile: async () => {},
      onOpenRequest: () => () => {},
    },
  };
}

describe('BlueEditor', () => {
  it('shows the Vietnamese shell and opens a document via the storage provider', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" />);
    expect(screen.getByRole('tab', { name: 'Trang đầu' })).toBeTruthy();
    expect(screen.getByText('Chào mừng đến với BlueDoc')).toBeTruthy();
    expect(screen.getByTestId('status-engine').textContent).toBe('Lõi: WASM');
    fireEvent.click(screen.getByText('Mở tệp từ máy'));
    await waitFor(() => expect(screen.getByTestId('status-page').textContent).toBe('Trang 1/3'));
    expect(p.opened).toEqual(['a.docx']);
    expect(screen.getByTestId('doc-name').textContent).toBe('a.docx');
    expect(p.window.setTitle).toHaveBeenCalledWith('a.docx — BlueDoc');
  });

  it('tells about TCVN3/VNI text converted on open; the notice undoes it', async () => {
    const p = fakePlatform();
    const open = p.engine.open;
    p.engine.open = async (b, name) => ({ ...(await open(b, name)), legacyConverted: 2 });
    const command = p.engine.command;
    // The conversion is the first undo step.
    p.engine.command = async (c) => {
      const r = await command(c);
      return { ...r, format: { ...r.format, canUndo: true } };
    };
    render(<BlueEditor platform={p} language="vi-VN" />);
    fireEvent.click(screen.getByText('Mở tệp từ máy'));
    const bar = await screen.findByTestId('legacy-notice');
    expect(bar.textContent).toContain('Đã chuyển 2 đoạn chữ');
    fireEvent.click(screen.getByText('Hoàn tác chuyển đổi'));
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'undo' }));
    expect(screen.queryByTestId('legacy-notice')).toBeNull();
  });

  it('switches language and theme through commands', async () => {
    render(<BlueEditor platform={fakePlatform()} language="vi-VN" />);
    // File › Options.
    const press = (id: string) => {
      if (!screen.queryByTestId('backstage')) fireEvent.click(screen.getByTestId('file-tab'));
      fireEvent.click(document.querySelector('[data-section="options"]')!);
      fireEvent.click(document.querySelector(`[data-testid="backstage"] [data-command="${id}"]`)!);
    };
    press('view.toggleLanguage');
    await waitFor(() =>
      expect(screen.getByText('View', { selector: '[role="tab"]' })).toBeTruthy(),
    );
    const root = document.querySelector('.bo-root')!;
    expect(root.getAttribute('data-theme')).toBe('light');
    for (const theme of ['dark', 'hc', 'light']) {
      press('view.toggleTheme');
      await waitFor(() => expect(root.getAttribute('data-theme')).toBe(theme));
    }
    const density = (value: string) => {
      if (!screen.queryByTestId('backstage')) fireEvent.click(screen.getByTestId('file-tab'));
      fireEvent.click(document.querySelector('[data-section="options"]')!);
      fireEvent.change(screen.getByTestId('backstage-density'), { target: { value } });
    };
    density('compact');
    await waitFor(() =>
      expect(document.documentElement.getAttribute('data-density')).toBe('compact'),
    );
    density('normal');
    await waitFor(() => expect(document.documentElement.hasAttribute('data-density')).toBe(false));
  });

  it('honours host configuration', () => {
    const onClose = vi.fn();
    render(
      <BlueEditor
        platform={fakePlatform()}
        language="vi-VN"
        host={{ brandName: 'BlueDrive', showShare: true, showClose: true, onClose }}
      />,
    );
    expect(screen.getByText(/BlueDrive · BlueDoc/)).toBeTruthy();
    expect(screen.getByText('Chia sẻ')).toBeTruthy();
    fireEvent.click(screen.getByLabelText('Đóng'));
    expect(onClose).toHaveBeenCalled();
  });

  it('starts with a new document when the Start screen asks for a blank one', async () => {
    const plain = fakePlatform();
    render(<BlueEditor platform={plain} language="en-US" autosaveMs={0} />);
    expect(screen.getByTestId('new-document')).toBeTruthy();
    cleanup();
    const blank = fakePlatform();
    const made = vi.spyOn(blank.engine, 'newDocument');
    render(
      <StrictMode>
        <BlueEditor platform={blank} language="en-US" autosaveMs={0} startBlank />
      </StrictMode>,
    );
    await waitFor(() => expect(screen.queryByTestId('new-document')).toBeNull());
    expect(made).toHaveBeenCalledTimes(1);
  });

  it('creates a blank document, types, formats via the ribbon and saves', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    const ime = document.querySelector('textarea')!;
    ime.value = 'Việt';
    fireEvent.input(ime);
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'insertText', text: 'Việt' }));
    await waitFor(() => expect(screen.getByTestId('status-modified')).toBeTruthy());
    fireEvent.keyDown(ime, { key: 'Backspace' });
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'deleteBackward' }));
    const bold = document.querySelector('[data-command="format.bold"]')!;
    fireEvent.click(bold);
    await waitFor(() => expect(bold.getAttribute('aria-pressed')).toBe('true'));
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(p.saved).toEqual(['Tài liệu mới.docx']));
    await waitFor(() => expect(screen.queryByTestId('status-modified')).toBeNull());
  });

  it('offers paste options after a paste and opens the clipboard history', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    const ime = document.querySelector('textarea')!;
    const data: Record<string, string> = { 'text/html': '<b>đậm</b>', 'text/plain': 'đậm' };
    const e = new Event('paste', { bubbles: true, cancelable: true }) as Event & {
      clipboardData: unknown;
    };
    e.clipboardData = { getData: (t: string) => data[t] ?? '', items: [] };
    act(() => {
      ime.dispatchEvent(e);
    });
    await waitFor(() =>
      expect(p.commands).toContainEqual(expect.objectContaining({ cmd: 'paste', mode: 'keep' })),
    );
    fireEvent.click(await screen.findByTestId('paste-options'));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /Chỉ văn bản thuần/ }));
    await waitFor(() =>
      expect(p.commands).toContainEqual(expect.objectContaining({ cmd: 'paste', mode: 'text' })),
    );
    // The edits in order (the screen-reader mirror's read-only `speech*` queries left out).
    const edits = p.commands.filter((c) => !c.cmd.startsWith('speech'));
    const at = edits.findIndex((c) => c.cmd === 'paste' && c.mode === 'text');
    expect(edits[at - 1]?.cmd).toBe('undo');
    // Home › Clipboard launcher: the history panel with the default paste settings.
    fireEvent.click(document.querySelector('[data-command="edit.clipboardPanel"]')!);
    expect(await screen.findByTestId('clipboard-panel')).toBeTruthy();
    expect(screen.getByTestId('paste-defaults')).toBeTruthy();
  });

  it('inserts a symbol found by its Vietnamese keyword from the Insert tab', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click((await screen.findAllByTestId('insert.symbolMenu-menu'))[0]!);
    fireEvent.click(
      await waitFor(() => {
        const more = document.querySelector('[data-command="insert.symbol"]');
        expect(more).not.toBeNull();
        return more!;
      }),
    );
    const search = await screen.findByTestId('symbol-search');
    fireEvent.change(search, { target: { value: 'đồng' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'insertText', text: '₫' }));
    fireEvent.keyDown(screen.getByTestId('symbol-panel'), { key: 'Escape' });
    expect(screen.queryByTestId('symbol-panel')).toBeNull();
  });

  it(
    'opens the icon library from the Insert tab and searches it without accents',
    { timeout: 40_000 },
    async () => {
      const p = fakePlatform();
      render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
      fireEvent.click(screen.getByTestId('new-document'));
      await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
      fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
      fireEvent.click(await waitFor(() => document.querySelector('[data-command="insert.icon"]')!));
      const panel = await screen.findByRole('dialog', { name: 'Chèn biểu tượng' });
      fireEvent.change(await screen.findByTestId('icon-search'), { target: { value: 'con dau' } });
      expect(
        await screen.findByRole('gridcell', { name: 'Con dấu tròn' }, { timeout: 20_000 }),
      ).toBeTruthy();
      fireEvent.keyDown(panel, { key: 'Escape' });
      expect(screen.queryByTestId('icon-panel')).toBeNull();
    },
  );

  it('opens the find panel', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByText('Mở tệp từ máy'));
    await waitFor(() => expect(p.opened).toEqual(['a.docx']));
    fireEvent.keyDown(window, { key: 'h', ctrlKey: true });
    const q = await screen.findByTestId('find-query');
    fireEvent.change(q, { target: { value: 'abc' } });
    fireEvent.click(screen.getByTestId('find-replace-all'));
    await waitFor(() =>
      expect(p.commands).toContainEqual({ cmd: 'replaceAll', query: 'abc', options: {}, with: '' }),
    );
  });

  describe('Document Recovery', () => {
    const OLD = new Uint8Array([1]);
    const TYPED = 'đang gõ';

    /** A platform with one copy of an earlier session. */
    const withCopy = () => {
      const p = fakePlatform();
      const kept = new Map<string, Uint8Array>([
        ['bluedoc.autosave.docx', OLD],
        ['bluedoc.autosave.name', new TextEncoder().encode('cũ.docx')],
      ]);
      p.offline.get = async (k) => kept.get(k) ?? null;
      p.offline.put = async (k, v) => void kept.set(k, v);
      p.offline.delete = async (k) => void kept.delete(k);
      const openNew = vi.fn(async () => {});
      p.window.openNew = openNew;
      const texts = () => [...kept].filter(([k]) => k.endsWith('.docx')).map(([, v]) => v);
      return { p, kept, openNew, texts };
    };
    /** A new document with typed text, saved automatically (the engine's bytes: 80 75). */
    const typeSomething = async (h: ReturnType<typeof withCopy>) => {
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      await waitFor(() => expect(screen.getByTestId('doc-name').textContent).not.toBe(''));
      const input = document.querySelector('textarea')!;
      fireEvent.input(input, { target: { value: TYPED }, data: TYPED, inputType: 'insertText' });
      await waitFor(() => expect(h.texts()).toHaveLength(2));
    };

    it('opens the copy in place of an empty new document', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={0} startBlank />);
      expect((await screen.findByTestId('recovery')).textContent).toContain('cũ.docx');
      fireEvent.click(screen.getByText('Khôi phục'));
      await waitFor(() => expect(h.p.opened).toEqual(['cũ.docx']));
      await waitFor(() => expect(screen.queryByTestId('recovery')).toBeNull());
      expect(h.openNew).not.toHaveBeenCalled();
      // It is now the copy of this window, and the only one.
      expect(h.texts()).toEqual([OLD]);
      expect(h.kept.has('bluedoc.autosave.docx')).toBe(false);
    });

    it('opens the copy in a window of its own when the open document is changed', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={20} />);
      await screen.findByTestId('recovery');
      await typeSomething(h);
      fireEvent.click(screen.getByText('Khôi phục'));
      await waitFor(() =>
        expect(h.openNew).toHaveBeenCalledWith(
          expect.stringContaining('?recover=bluedoc.autosave'),
        ),
      );
      expect(h.p.opened).toEqual([]);
      expect(h.kept.get('bluedoc.autosave.docx')).toBe(OLD);
      expect(h.texts()).toHaveLength(2);
    });

    it('opens the copy and a new document in windows of their own on the desktop', async () => {
      const h = withCopy();
      Object.assign(h.p, { kind: 'desktop' });
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={20} />);
      await screen.findByTestId('recovery');
      await typeSomething(h);
      expect(h.openNew).not.toHaveBeenCalled();
      fireEvent.click(screen.getByText('Khôi phục'));
      await waitFor(() =>
        expect(h.openNew).toHaveBeenLastCalledWith('?app=doc&start=1&recover=bluedoc.autosave'),
      );
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      await waitFor(() => expect(h.openNew).toHaveBeenLastCalledWith('?app=doc&start=1&new=1'));
      expect(screen.queryByTestId('recovery-ask')).toBeNull();
      expect(h.p.opened).toEqual([]);
      expect(h.texts()).toHaveLength(2);
    });

    it('asks before a new document replaces typed text', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={0} />);
      await screen.findByTestId('recovery');
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      await waitFor(() => expect(screen.getByTestId('doc-name').textContent).not.toBe(''));
      const input = document.querySelector('textarea')!;
      fireEvent.input(input, { target: { value: TYPED }, data: TYPED, inputType: 'insertText' });
      await waitFor(() => expect(h.p.commands.some((c) => c.cmd === 'insertText')).toBe(true));
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      fireEvent.click(await screen.findByTestId('unsaved-cancel'));
      await waitFor(() => expect(screen.queryByTestId('unsaved-dialog')).toBeNull());
      expect(screen.getByTestId('save-state').textContent).toBe('Chưa lưu');
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      fireEvent.click(await screen.findByTestId('unsaved-discard'));
      await waitFor(() =>
        expect(screen.getByTestId('save-state').textContent).not.toBe('Chưa lưu'),
      );
      // Given up: only the copy of the earlier session is left.
      expect(h.texts()).toEqual([OLD]);
    });

    it('asks before an opened file replaces typed text', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={0} startBlank />);
      await screen.findByTestId('recovery');
      const input = document.querySelector('textarea')!;
      fireEvent.input(input, { target: { value: TYPED }, data: TYPED, inputType: 'insertText' });
      await waitFor(() => expect(h.p.commands.some((c) => c.cmd === 'insertText')).toBe(true));
      fireEvent.keyDown(window, { key: 'o', ctrlKey: true });
      fireEvent.click(await screen.findByTestId('unsaved-cancel'));
      await waitFor(() => expect(screen.queryByTestId('unsaved-dialog')).toBeNull());
      expect(h.p.opened).toEqual([]);
      fireEvent.keyDown(window, { key: 'o', ctrlKey: true });
      fireEvent.click(await screen.findByTestId('unsaved-discard'));
      await waitFor(() => expect(h.p.opened).toEqual(['a.docx']));
      expect(h.texts()).toEqual([OLD]);
    });

    it('asks where to save a restored copy, whatever file was open before', async () => {
      const h = withCopy();
      const over = vi.fn(h.p.storage.save);
      h.p.storage.save = over;
      // As the desktop's files: one with a path is saved in its place.
      h.p.storage.adopt = (f) =>
        f.path
          ? {
              ref: { provider: 'local', id: f.path, name: f.name },
              bytes: f.bytes,
              permissions: { edit: true, download: true, share: false },
            }
          : null;
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={0} />);
      await screen.findByTestId('recovery');
      fireEvent.click(screen.getByText('Khôi phục'));
      await waitFor(() => expect(h.p.opened).toEqual(['cũ.docx']));
      await waitFor(() => expect(screen.queryByTestId('recovery')).toBeNull());
      fireEvent.keyDown(window, { key: 's', ctrlKey: true });
      await waitFor(() => expect(h.p.saved).toEqual(['cũ.docx']));
      expect(over).not.toHaveBeenCalled();
    });

    it('asks about the changes first where there is no window of its own', async () => {
      const h = withCopy();
      // Embedded in a host's page.
      const parent = vi.spyOn(window, 'parent', 'get').mockReturnValue({} as Window);
      onTestFinished(() => parent.mockRestore());
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={20} />);
      await screen.findByTestId('recovery');
      await typeSomething(h);
      fireEvent.click(screen.getByText('Khôi phục'));
      const ask = await screen.findByTestId('recovery-ask');
      fireEvent.click(within(ask).getByText('Hủy'));
      await waitFor(() => expect(screen.queryByTestId('recovery-ask')).toBeNull());
      expect(h.p.opened).toEqual([]);
      expect(h.texts()).toHaveLength(2);

      // A save that is cancelled replaces nothing either.
      const saveAs = h.p.storage.saveAs;
      h.p.storage.saveAs = async () => null;
      fireEvent.click(screen.getByText('Khôi phục'));
      fireEvent.click(within(await screen.findByTestId('recovery-ask')).getByText('Lưu'));
      await waitFor(() => expect(screen.queryByTestId('recovery-ask')).toBeNull());
      expect(h.p.opened).toEqual([]);
      expect(h.texts()).toHaveLength(2);

      h.p.storage.saveAs = saveAs;
      fireEvent.click(screen.getByText('Khôi phục'));
      fireEvent.click(within(await screen.findByTestId('recovery-ask')).getByText('Lưu'));
      await waitFor(() => expect(h.p.opened).toEqual(['cũ.docx']));
      expect(h.p.saved).toHaveLength(1);
    });

    it('discards only the copy, not the text of the open document', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={20} />);
      await screen.findByTestId('recovery');
      await typeSomething(h);
      fireEvent.click(screen.getByText('Bỏ qua'));
      await waitFor(() => expect(screen.queryByTestId('recovery')).toBeNull());
      expect(h.kept.has('bluedoc.autosave.docx')).toBe(false);
      expect(h.texts()).toEqual([new Uint8Array([80, 75])]);
      expect(h.p.opened).toEqual([]);
    });

    it('drops the copy of a document whose changes are given up, not that of an earlier session', async () => {
      const h = withCopy();
      render(<BlueEditor platform={h.p} language="vi-VN" autosaveMs={20} />);
      await screen.findByTestId('recovery');
      await typeSomething(h);
      fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
      fireEvent.click(await screen.findByTestId('unsaved-discard'));
      await waitFor(() => expect(h.texts()).toEqual([OLD]));
      expect(h.kept.get('bluedoc.autosave.docx')).toBe(OLD);
    });
  });

  it('shows placeholders for sheet and slide apps', () => {
    render(<BlueEditor platform={fakePlatform()} language="vi-VN" app="sheet" />);
    expect(screen.getByText(/Phase 3/)).toBeTruthy();
  });
});

describe('BlueEditor digital signatures', () => {
  it('signs a copy through the file.sign command and shows the status of a signed file', async () => {
    const p = fakePlatform();
    const sign = vi.fn(async () => new Uint8Array([9, 9]));
    const savedFiles: string[] = [];
    const signedFile = new TextEncoder().encode('PK\x03\x04 _xmlsignatures/sig1.xml');
    const platform: Platform = {
      ...p,
      files: {
        openFile: async () => null,
        saveFile: async (_b, n) => {
          savedFiles.push(n);
          return n;
        },
      },
      storage: {
        ...p.storage,
        open: async () => ({
          ref: { provider: 'local', id: 'a.docx', name: 'a.docx' },
          bytes: signedFile,
          permissions: { edit: true, download: true, share: false },
        }),
      },
      signing: {
        kinds: ['remote'],
        defaults: async () => ({ remoteUrl: 'https://sign.example.vn' }),
        sign,
        verify: async () => ({
          kind: 'ooxml',
          error: null,
          signatures: [
            {
              signer: 'CN=A',
              signingTime: null,
              coversWholeDocument: true,
              timestamp: null,
              chain: { trusted: false, path: [], anchor: null, problems: [] },
              validatedAt: '',
            },
          ],
        }),
      },
    };
    render(<BlueEditor platform={platform} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByText('Mở tệp từ máy'));
    await waitFor(() =>
      expect(screen.getByTestId('signature-bar').dataset.state).toBe('untrusted'),
    );
    expect(screen.getByTestId('signature-bar').textContent).toContain('gỡ các chữ ký');
    // The opened document is shown (engine results render just after).
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('a.docx'));
    fireEvent.click(screen.getByTestId('file-tab'));
    fireEvent.click(screen.getByTestId('info-protect'));
    fireEvent.click(document.querySelector('[data-command="file.sign"]')!);
    await waitFor(() => expect(screen.getByTestId('sign-dialog')).toBeTruthy());
    fireEvent.click(screen.getByTestId('sign-submit'));
    await waitFor(() => expect(savedFiles).toEqual(['a-signed.docx']));
    expect(sign).toHaveBeenCalledTimes(1);
    const [bytes, request] = sign.mock.calls[0] as unknown as [Uint8Array, unknown];
    expect(bytes).toEqual(new Uint8Array([80, 75]));
    expect(request).toMatchObject({
      signer: { kind: 'remote', url: 'https://sign.example.vn' },
      documentName: 'a-signed.docx',
    });
  });

  it("saves a new document in the organization's default format (ODF, BlueAdmin policy)", async () => {
    const p = fakePlatform();
    p.policy = {
      addins: 'ALL',
      vbaMacros: 'KEEP',
      blueScript: 'ALLOWED',
      digitalSignatures: 'ALLOWED',
      signatureTimestampUrl: null,
      externalSharing: 'ANYONE',
      linkMaxDays: 0,
      defaultFormats: { doc: 'odt', sheet: 'ods', slide: 'odp' },
    };
    const updated: string[] = [];
    p.storage.save = async (d, bytes) => {
      updated.push(d.ref.name);
      return { ...d, bytes };
    };
    const command = p.engine.command;
    p.engine.command = async (c) => {
      const r = await command(c);
      return c.cmd === 'exportFile' ? { ...r, file: 'UEs=' } : r;
    };
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    // The first save: the type first, OpenDocument selected, with what it keeps.
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    const odt = (await screen.findByTestId('file-type-odt')) as HTMLInputElement;
    expect(odt.checked).toBe(true);
    expect(screen.getByTestId('file-type-warning').textContent).toMatch(/bảng, ảnh/);
    expect(p.saved).toEqual([]);
    fireEvent.click(screen.getByTestId('file-type-ok'));
    await waitFor(() => expect(p.saved).toEqual(['Tài liệu mới.odt']));
    expect(p.commands).toContainEqual({ cmd: 'exportFile', format: 'odt' });
    // The package type is not changed for an ODF copy.
    expect(p.commands.some((c) => c.cmd === 'saveFormat')).toBe(false);
    // Save again: the same file and type, no question.
    const exports = () => p.commands.filter((c) => c.cmd === 'exportFile').length;
    const before = exports();
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(updated).toEqual(['Tài liệu mới.odt']));
    expect(exports()).toBe(before + 1);
    expect(screen.queryByTestId('file-type-odt')).toBeNull();
  }, 30_000);

  it('without an ODF policy, a new document is saved as .docx at once', async () => {
    const p = fakePlatform();
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(p.saved).toEqual(['Tài liệu mới.docx']));
    expect(screen.queryByTestId('file-type-odt')).toBeNull();
  });

  it('exports the document as an EPUB from File › Lưu thành (CORE-FMT-004)', async () => {
    const p = fakePlatform();
    const files: [string, string, number][] = [];
    p.files.saveFile = async (bytes, name, mime) => {
      files.push([name, mime ?? '', bytes.length]);
      return name;
    };
    const command = p.engine.command;
    p.engine.command = async (c) => {
      const r = await command(c);
      // The engine answers `exportFile` with the file as base64 ("PK").
      return c.cmd === 'exportFile' ? { ...r, file: 'UEs=' } : r;
    };
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    fireEvent.click(screen.getByTestId('file-tab'));
    fireEvent.click(await screen.findByRole('button', { name: 'Lưu thành' }));
    await waitFor(() => expect(document.querySelector('[data-format=".epub"]')).not.toBeNull());
    fireEvent.click(document.querySelector('[data-format=".epub"]')!);
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'exportFile', format: 'epub' }));
    await waitFor(() => expect(files).toEqual([['Tài liệu mới.epub', 'application/epub+zip', 2]]));
    // A copy in another format: the open document keeps its name and type.
    expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới');
  }, 30_000);

  it('shows the table / picture / header-footer contextual tabs with the selection (CORE-UI-001)', async () => {
    const p = fakePlatform();
    let at: 'text' | 'table' | 'picture' | 'header' = 'text';
    const command = p.engine.command;
    p.engine.command = async (c) => {
      const r = await command(c);
      const format = {
        ...r.format,
        table:
          at === 'table'
            ? {
                rows: 2,
                cols: 2,
                row: 0,
                col: 0,
                headerRow: false,
                shading: null,
                align: 'Left' as const,
                widthPct: null,
                width: 0,
                multiCell: false,
                merged: false,
                direction: null,
                wrap: false,
                fixedLayout: false,
                cellHAlign: 'Left' as const,
                rowHeight: 0,
                colWidth: 0,
                cellMargin: [108, 108] as [number, number],
              }
            : null,
        pictureTools: at === 'picture',
      };
      const story =
        at === 'header'
          ? {
              kind: 'header' as const,
              section: 0,
              variant: 'default' as const,
              page: 0,
              titlePage: false,
              evenAndOdd: false,
              linked: false,
              canLink: false,
            }
          : undefined;
      return { ...r, format, story };
    };
    render(<BlueEditor platform={p} language="vi-VN" autosaveMs={0} />);
    fireEvent.click(screen.getByTestId('new-document'));
    await waitFor(() => expect(screen.getByTestId('doc-name').textContent).toBe('Tài liệu mới'));
    const ime = document.querySelector('textarea')!;
    const type = (text: string) => {
      ime.value = text;
      fireEvent.input(ime);
    };
    const active = () =>
      screen.getAllByRole('tab').find((t) => t.getAttribute('aria-selected') === 'true')
        ?.textContent;
    expect(screen.queryByRole('tab', { name: 'Bố cục bảng' })).toBeNull();

    at = 'table';
    type('a');
    // The table tab appears under "Công cụ bảng"; typing in a cell keeps the Home tab.
    await waitFor(() => expect(screen.getByRole('tab', { name: 'Bố cục bảng' })).toBeTruthy());
    const band = document.querySelector('[data-context-group="table"]')!;
    expect(band.textContent).toContain('Công cụ bảng');
    expect(active()).toBe('Trang đầu');
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Bố cục bảng' }));
    expect(document.querySelector('[data-command="table.insertRowAbove"]')).not.toBeNull();

    at = 'picture';
    type('b');
    await waitFor(() => expect(active()).toBe('Định dạng ảnh'));
    expect(screen.queryByRole('tab', { name: 'Bố cục bảng' })).toBeNull();

    at = 'header';
    type('c');
    await waitFor(() => expect(active()).toBe('Đầu & chân trang'));
    expect(document.querySelector('[data-command="hf.close"]')).not.toBeNull();
    // The galleries are large buttons here, and the distances and the alignment tab have names.
    for (const id of ['insert.headerGallery', 'insert.pageNumberGallery', 'hf.quickParts']) {
      expect(screen.getByTestId(`${id}-menu`).closest('[class*="small"]')).toBeNull();
    }
    const from = (id: string) => screen.getByTestId(`layout-${id}`).closest('label')?.textContent;
    expect(from('headerTop')).toMatch(/:/);
    expect(from('footerBottom')).toMatch(/:/);
    expect(document.querySelector('[data-command="insert.alignTab"]')?.textContent).not.toBe('');
    fireEvent.click(screen.getByTestId('insert.headerGallery-menu'));
    expect(document.querySelector('[data-command="insert.removeHeader"]')).not.toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });

    at = 'text';
    type('d');
    await waitFor(() => expect(active()).toBe('Trang đầu'));
    expect(document.querySelector('[data-context-group]')).toBeNull();
  });
});

describe('BlueDoc status bar, word count and split view (CORE-UI-007)', { timeout: 30_000 }, () => {
  async function open() {
    const p = fakePlatform();
    const command = p.engine.command;
    p.engine.command = async (cmd) => {
      const r = await command(cmd);
      return cmd.cmd === 'wordCount'
        ? {
            ...r,
            wordCount: {
              pages: 3,
              notes: cmd.notes ?? false,
              document: {
                words: cmd.notes ? 50 : 42,
                chars: 200,
                charsWithSpaces: 241,
                paragraphs: 7,
              },
            },
          }
        : r;
    };
    localStorage.clear();
    render(<BlueEditor platform={p} language="en-US" />);
    fireEvent.click(screen.getByText('Open a file'));
    await waitFor(() => expect(screen.getByTestId('status-page').textContent).toBe('Page 1 of 3'));
    return p;
  }

  it('shows the items of the app and lets the user pick them', async () => {
    await open();
    expect(screen.getByTestId('status-words').textContent).toMatch(/^\d+ words$/);
    expect(screen.getByTestId('status-track-changes').textContent).toBe('Track changes: Off');
    expect(screen.getByRole('radiogroup', { name: 'Views' })).toBeTruthy();
    expect(screen.getByRole('slider', { name: 'Zoom' })).toBeTruthy();
    // Overtype is off by default; the checklist turns it on, and words off.
    expect(screen.queryByTestId('status-overtype')).toBeNull();
    fireEvent.contextMenu(screen.getByTestId('status-bar'));
    expect(screen.getByRole('menu', { name: 'Customize status bar' })).toBeTruthy();
    expect(screen.getByTestId('status-item-page').textContent).toContain('Page 1 of');
    fireEvent.click(screen.getByTestId('status-item-overtype'));
    fireEvent.click(screen.getByTestId('status-item-words'));
    expect(screen.queryByTestId('status-words')).toBeNull();
    const overtype = screen.getByTestId('status-overtype');
    expect(overtype.textContent).toBe('Insert');
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem('blueoffice.statusbar.doc') ?? '{}')).toEqual({
        shown: ['overtype'],
        hidden: ['words'],
      }),
    );
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    // The Insert key switches overtype mode; typing then replaces what follows the caret.
    const ime = document.querySelector('textarea')!;
    fireEvent.keyDown(ime, { key: 'Insert' });
    await waitFor(() => expect(screen.getByTestId('status-overtype').textContent).toBe('Overtype'));
  });

  it('overtype types over the next character', async () => {
    const p = await open();
    const ime = document.querySelector('textarea')!;
    fireEvent.keyDown(ime, { key: 'Insert' });
    ime.value = 'x';
    fireEvent.input(ime);
    await waitFor(() => expect(p.commands).toContainEqual({ cmd: 'insertText', text: 'x' }));
    const sent = p.commands.map((c) => c.cmd);
    expect(sent.indexOf('move')).toBeGreaterThan(-1);
    expect(sent.indexOf('move')).toBeLessThan(sent.lastIndexOf('insertText'));
    expect(p.commands).toContainEqual({ cmd: 'move', motion: 'right', extend: true });
  });

  it('a click on the word count opens the Word Count dialog', async () => {
    const p = await open();
    fireEvent.click(screen.getByTestId('status-words'));
    const dialog = await screen.findByTestId('word-count-dialog');
    await waitFor(() => expect(screen.getByTestId('word-count-words').textContent).toBe('50'));
    expect(screen.getByTestId('word-count-pages').textContent).toBe('3');
    expect(screen.getByTestId('word-count-charsWithSpaces').textContent).toBe('241');
    expect(dialog.textContent).toContain('Paragraphs');
    // Text boxes, footnotes and endnotes until it is turned off.
    expect(p.commands).toContainEqual({ cmd: 'wordCount', notes: true });
    fireEvent.click(screen.getByTestId('word-count-notes'));
    await waitFor(() => expect(screen.getByTestId('word-count-words').textContent).toBe('42'));
    fireEvent.click(screen.getByTestId('word-count-close'));
    await waitFor(() => expect(screen.queryByTestId('word-count-dialog')).toBeNull());
  });

  it('View › Window: Split shows a second pane of the same document', async () => {
    await open();
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'View' }));
    expect(document.querySelector('[data-command="window.new"]')).toBeTruthy();
    expect(document.querySelector('[data-command="window.arrangeAll"]')).toBeTruthy();
    const sync = document.querySelector('[data-command="window.syncScroll"]')!;
    expect(sync.hasAttribute('disabled') || sync.getAttribute('aria-disabled') === 'true').toBe(
      true,
    );
    const split = document.querySelector('[data-command="window.split"]')!;
    fireEvent.click(split);
    const pane = await screen.findByTestId('document-view-split');
    await waitFor(() => expect(pane.querySelector('[data-testid="split-scroller"]')).toBeTruthy());
    const bar = screen.getByRole('separator');
    expect(bar.getAttribute('aria-valuenow')).toBe('50');
    fireEvent.keyDown(bar, { key: 'ArrowDown' });
    await waitFor(() => expect(bar.getAttribute('aria-valuenow')).toBe('55'));
    // Both panes are views of one engine document: one textarea each for typing.
    expect(document.querySelectorAll('.bo-doc-scroller')).toHaveLength(2);
    fireEvent.click(document.querySelector('[data-command="window.split"]')!);
    await waitFor(() => expect(screen.queryByTestId('document-view-split')).toBeNull());
    expect(document.querySelectorAll('.bo-doc-scroller')).toHaveLength(1);
  });

  it('Arrange All explains what to do in a browser', async () => {
    await open();
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'View' }));
    fireEvent.click(document.querySelector('[data-command="window.arrangeAll"]')!);
    await waitFor(() =>
      expect(screen.getByTestId('status-info').textContent).toContain('drag the browser tab'),
    );
    // No other window: side by side says so.
    fireEvent.click(document.querySelector('[data-command="window.sideBySide"]')!);
    await waitFor(() =>
      expect(screen.getByTestId('status-info').textContent).toContain('no other window'),
    );
  });
});

describe('the table of keys', () => {
  it.each(['web', 'desktop'] as const)('no two commands share a key (%s)', async (kind) => {
    const made = vi.spyOn(CommandRegistry.prototype, 'setMoreKeys');
    onTestFinished(() => made.mockRestore());
    const fake = fakePlatform();
    const window = { ...fake.window, closeDocument: async () => {} };
    render(<BlueEditor platform={{ ...fake, kind, window }} language="en-US" />);
    await waitFor(() => expect(made).toHaveBeenCalled());
    const registry = made.mock.contexts.at(-1) as CommandRegistry<unknown>;
    await waitFor(() => expect(registry.has('review.readAloud')).toBe(true));
    expect(registry.clashes()).toEqual([]);
    // Every further key belongs to a command that exists.
    expect(Object.keys(WORD_KEYS).filter((id) => !registry.has(id))).toEqual([]);
  });
});
