import { describe, expect, it } from 'vitest';
import { CLIP_MIME } from '@blueoffice/platform';
import type {
  ClipboardAccess,
  ClipboardItems,
  ClipPayload,
  EditCommand,
  EditResult,
  EngineHost,
} from '@blueoffice/platform';
import { DocController, type EditView } from '../src/controller';
import { CopyInFlight } from '../src/clipboard/copyInFlight';
import { ClipboardHistory } from '../src/clipboard/history';
import { clipMark, withClipMark } from '../src/clipboard/mark';

function result(over: Partial<EditResult> = {}): EditResult {
  return {
    info: { name: 'a.docx', pageCount: 1, pages: [{ width: 595, height: 842 }], wordCount: 0 },
    selection: { anchor: { p: 0, o: 0 }, focus: { p: 0, o: 0 } },
    caret: { page: 0, x: 85, y: 56, h: 15 },
    rects: [],
    dirty: [],
    format: {} as EditResult['format'],
    modified: true,
    ...over,
  };
}

function memoryStorage(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    clear: () => m.clear(),
    getItem: (k) => m.get(k) ?? null,
    key: (i) => [...m.keys()][i] ?? null,
    removeItem: (k) => void m.delete(k),
    setItem: (k, v) => void m.set(k, v),
  };
}

/** A controller whose system clipboard write only finishes when `finishWrite` is called,
 * as a slow clipboard (permission prompt, desktop IPC) would. */
function racing() {
  const commands: EditCommand[] = [];
  let system = { text: 'old text', html: '' };
  let finishWrite: () => void = () => {};
  const engine = {
    command: async (c: EditCommand) => {
      commands.push(c);
      if (c.cmd === 'copy') {
        return result({
          clip: { text: 'new text', html: '<b>new</b> text', internal: '[{"n":1}]' },
        });
      }
      return result();
    },
  } as unknown as EngineHost;
  const view: EditView = { refresh: () => {}, setSelection: () => {} };
  const clipboard = {
    readText: async () => system.text,
    read: async () => ({ text: system.text, html: system.html }),
    writeText: async () => {},
    writeHtml: (html: string, text: string) =>
      new Promise<void>((resolve) => {
        finishWrite = () => {
          system = { text, html };
          resolve();
        };
      }),
  };
  const c = new DocController(
    engine,
    view,
    clipboard,
    () => {},
    (e) => {
      throw e;
    },
  );
  c.history = new ClipboardHistory(memoryStorage());
  const pastes = () => commands.filter((x) => x.cmd === 'paste');
  return { c, pastes, finish: () => finishWrite() };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('copy in flight (CORE-MISC-003)', () => {
  it('a paste event fired before the copy reached the clipboard pastes the copy', async () => {
    const { c, pastes, finish } = racing();
    const copying = c.copy();
    await tick();
    expect(c.copies.busy).toBe(true);
    // Ctrl+V right after Ctrl+C: the event still carries the old clipboard content.
    const pasting = c.pasteEvent('old text', '');
    await tick();
    // The paste waits for the copy instead of pasting the stale content.
    expect(pastes()).toHaveLength(0);
    finish();
    await copying;
    await pasting;
    expect(pastes()).toHaveLength(1);
    expect(pastes()[0]).toMatchObject({ text: 'new text', internal: '[{"n":1}]' });
    expect(c.copies.busy).toBe(false);
  });

  it('the paste button reads the clipboard only after the copy is done', async () => {
    const { c, pastes, finish } = racing();
    const copying = c.copy();
    const pasting = c.pasteFromClipboard();
    await tick();
    expect(pastes()).toHaveLength(0);
    finish();
    await Promise.all([copying, pasting]);
    expect(pastes()[0]).toMatchObject({ text: 'new text', internal: '[{"n":1}]' });
  });

  it('without a copy in flight the event content is pasted as is', async () => {
    const { c, pastes } = racing();
    await c.pasteEvent('from elsewhere', '<i>from elsewhere</i>');
    expect(pastes()[0]).toMatchObject({ text: 'from elsewhere', html: '<i>from elsewhere</i>' });
    expect(pastes()[0]).toMatchObject({ internal: '' });
  });
});

describe('the mark of a copy', () => {
  it('is on the first element that browsers keep', () => {
    const page = '<body><!--StartFragment--><p><!--[if x]><span>a</span><![endif]--><span>b</span>';
    const marked = withClipMark(page);
    expect(clipMark(marked)).not.toBe('');
    expect(marked).toMatch(/<!\[endif\]--><span data-bo-clip="[a-z0-9]+">b/);
    expect(marked.match(/data-bo-clip/g)).toHaveLength(1);
  });
});

describe('a copy of another window', () => {
  const HTML = '<div data-bo-clip="abc123"><p>a</p></div>';

  /** A controller whose clipboard holds `own` content of another window beside the HTML. */
  function other(over: Partial<ClipboardAccess>, answer: Partial<EditResult> = {}) {
    const commands: EditCommand[] = [];
    const errors: unknown[] = [];
    const engine = {
      command: async (cmd: EditCommand) => {
        commands.push(cmd);
        return result({ pastedOther: cmd.cmd === 'paste', ...answer });
      },
    } as unknown as EngineHost;
    const c = new DocController(
      engine,
      { refresh: () => {}, setSelection: () => {} },
      { readText: async () => '', writeText: async () => {}, writeHtml: async () => {}, ...over },
      () => {},
      (e) => errors.push(e),
    );
    c.history = new ClipboardHistory(memoryStorage());
    return { c, commands, errors };
  }
  const own = [{ mime: CLIP_MIME.doc, data: '{"blocks":[]}' }];

  it('is pasted whole, with the styles of this document', async () => {
    const { c, commands } = other({ read: async () => ({ text: 'a', html: HTML, own }) });
    await c.pasteEvent('a', HTML);
    expect(commands.at(-1)).toMatchObject({ internal: '{"blocks":[]}', mode: 'styles' });
    expect(c.lastPaste).toMatchObject({ source: 'other', mode: 'styles' });
    await c.switchPaste('keep');
    expect(commands.at(-1)).toMatchObject({ internal: '{"blocks":[]}', mode: 'keep' });
  });

  it('tells when an object could not come along', async () => {
    const { c, errors } = other(
      { read: async () => ({ text: 'a', html: HTML, own }) },
      { leftOut: 1 },
    );
    await c.pasteEvent('a', HTML);
    expect(errors).toEqual([new Error('pasteIncomplete')]);
  });

  it('is pasted from its HTML when the clipboard may not be read', async () => {
    const { c, commands } = other({ read: () => Promise.reject(new Error('NotAllowed')) });
    await c.pasteEvent('a', HTML);
    expect(commands.at(-1)).toMatchObject({ internal: '', html: HTML, mode: 'keep' });
  });

  it('the clipboard of other programs is read only where it asks nobody', async () => {
    let reads = 0;
    const read = async () => {
      reads++;
      return { text: 'a', html: '<html><p>a</p></html>' };
    };
    await other({ read }).c.pasteEvent('a', '<p>a</p>');
    expect(reads).toBe(0);
    const desktop = other({ read, direct: true });
    await desktop.c.pasteEvent('a', '<p>a</p>');
    expect(reads).toBe(1);
    expect(desktop.commands.at(-1)).toMatchObject({ html: '<html><p>a</p></html>' });
  });

  it('an embedded object alone leaves without a page, which has only its picture', async () => {
    for (const object of [true, false]) {
      const written: ClipboardItems[] = [];
      const engine = {
        command: async (c: EditCommand) => {
          const clip = { text: '', html: '<img>', internal: '[{"o":1}]', png: 'cG5n' };
          if (c.cmd === 'copy') return result({ clip });
          return result({
            clip: { text: '', html: '', internal: '', rtf: 'e1xydGYxfQ==', object },
          });
        },
      } as unknown as EngineHost;
      const clipboard = {
        direct: true,
        readText: async () => '',
        writeText: async () => {},
        writeHtml: async () => {},
        writeItems: async (i: ClipboardItems) => void written.push(i),
      } as unknown as ClipboardAccess;
      const c = new DocController(
        engine,
        { refresh: () => {}, setSelection: () => {} },
        clipboard,
        () => {},
        (e) => {
          throw e;
        },
      );
      c.history = new ClipboardHistory(memoryStorage());
      await c.copy();
      expect(written).toHaveLength(1);
      expect(!!written[0]?.html).toBe(!object);
      expect(written[0]?.png).toBeDefined();
      expect(written[0]?.rtf).toBeDefined();
      expect(written[0]?.own?.[0]?.data).toBe('[{"o":1}]');
    }
  });

  it('RTF is read when there is no page, and for the pictures a page only names', async () => {
    const rtf = new TextEncoder().encode('{\\rtf1 a}');
    const page = '<p>a<img src="file:///C:/T/1.png"></p>';
    for (const html of ['', page, '<p>a</p>']) {
      const { c, commands } = other({ read: async () => ({ text: 'a', html, rtf }), direct: true });
      await c.pasteFromClipboard();
      expect(commands.map((x) => x.cmd)).toEqual(
        html === '<p>a</p>' ? ['paste'] : ['clipForms', 'paste'],
      );
      if (commands.length > 1) expect(commands[0]).toMatchObject({ rtf: 'e1xydGYxIGF9', html });
    }
  });

  it('the document of a copy of a word processor is all of it', async () => {
    const document = new TextEncoder().encode('doc');
    const html = '<p>a</p>';
    const { c, commands } = other({
      read: async () => ({ text: 'a', html, document }),
      direct: true,
    });
    await c.pasteFromClipboard();
    // None in it: the page is used.
    expect(commands.map((x) => x.cmd)).toEqual(['clipForms', 'paste']);
    expect(commands[0]).toMatchObject({ document: 'ZG9j', html });
    expect(commands[1]).toMatchObject({ html });
  });

  it('reading the clipboard for the Paste menu never changes the document', async () => {
    // A copy with a chart: the page is poor, the document of the copy has all of it.
    const commands: EditCommand[] = [];
    let drawn = 0;
    const engine = {
      command: async (c: EditCommand) => {
        commands.push(c);
        const clip = { text: '', html: '', internal: '[{"chart":1}]' };
        return result(c.cmd === 'clipForms' ? { clip } : { dirty: [0] });
      },
    } as unknown as EngineHost;
    const c = new DocController(
      engine,
      { refresh: () => void drawn++, setSelection: () => void drawn++ },
      {
        direct: true,
        readText: async () => 'a',
        writeText: async () => {},
        writeHtml: async () => {},
        read: async () => ({
          text: 'a',
          html: '<p>a</p>',
          document: new TextEncoder().encode('doc'),
        }),
      },
      () => {},
      () => {},
    );
    const rec = await c.clipboardRecord();
    expect(rec?.internal).toBe('[{"chart":1}]');
    expect(commands.map((x) => x.cmd)).toEqual(['clipForms']);
    expect(drawn).toBe(0);
    expect(c.lastPaste).toBeNull();
    // Picked from the menu it goes in once.
    await c.pasteChoice(rec!, 'keep');
    expect(commands.filter((x) => x.cmd === 'paste')).toHaveLength(1);
  });

  it('a copy is written as RTF where programs can take it, a cut too', async () => {
    const written: ClipboardItems[] = [];
    const engine = {
      command: async (cmd: EditCommand) => {
        if (cmd.cmd === 'clipForms') {
          return result({ clip: { text: '', html: '', internal: '', rtf: 'e1xydGYxIGF9' } });
        }
        return result({ clip: { text: 'a', html: '<p>a</p>', internal: '{}' } });
      },
    } as unknown as EngineHost;
    const c = new DocController(
      engine,
      { refresh: () => {}, setSelection: () => {} },
      {
        direct: true,
        readText: async () => '',
        writeText: async () => {},
        writeHtml: async () => {},
        writeItems: async (i) => void written.push(i),
      },
      () => {},
      () => {},
    );
    c.history = new ClipboardHistory(memoryStorage());
    await c.copy();
    await c.copy(true);
    expect(written.map((w) => new TextDecoder().decode(w.rtf))).toEqual([
      '{\\rtf1 a}',
      '{\\rtf1 a}',
    ]);
  });
});

describe('content without text, and cuts', () => {
  const html = '<meta charset="utf-8"><div><p></p></div>';

  function objects(clip: Partial<ClipPayload>, write: () => Promise<void> = async () => {}) {
    const commands: EditCommand[] = [];
    const errors: unknown[] = [];
    const written: ClipboardItems[] = [];
    const engine = {
      command: async (c: EditCommand) => {
        commands.push(c);
        const made = c.cmd === 'copy' || c.cmd === 'cut';
        return result(made ? { clip: { text: '', html: '', internal: '', ...clip } } : {});
      },
    } as unknown as EngineHost;
    const clipboard = {
      readText: async () => '',
      writeText: write,
      writeHtml: write,
      writeItems: async (i: ClipboardItems) => {
        await write();
        written.push(i);
      },
    };
    const c = new DocController(
      engine,
      { refresh: () => {}, setSelection: () => {} },
      clipboard,
      () => {},
      (e) => errors.push(e),
    );
    c.history = new ClipboardHistory(memoryStorage());
    const sent = (cmd: string) => commands.filter((x) => x.cmd === cmd);
    return { c, sent, errors, written };
  }

  it('a picture alone reaches the clipboard and is pasted whole', async () => {
    const { c, sent, written } = objects({ html, internal: '[1]', png: 'iVA=' });
    await c.copy();
    expect(written[0]?.png).toEqual(new Uint8Array([137, 80]));
    expect(written[0]?.own).toEqual([{ mime: CLIP_MIME.doc, data: '[1]' }]);
    await c.pasteEvent('', written[0]!.html!, '', new Blob(['png']));
    expect(sent('paste')[0]).toMatchObject({ internal: '[1]' });
  });

  it("another program's content is not taken for the last copy", async () => {
    const { c, sent } = objects({ html, internal: '[1]', png: 'iVA=' });
    await c.copy();
    await c.paste('', '<div data-bo-clip="other"><p>b</p></div>');
    await c.paste('', '<img src="x">');
    expect(sent('paste').map((p) => (p as { internal: string }).internal)).toEqual(['', '']);
    expect(c.ownClip('', '')).toBeNull();
  });

  it('a cut deletes only what was copied', async () => {
    const ok = objects({ html, internal: '[1]' });
    await ok.c.copy(true);
    expect(ok.sent('cut')).toHaveLength(1);

    const nothing = objects({});
    await nothing.c.copy(true);
    expect(nothing.sent('cut')).toHaveLength(0);
    expect(nothing.errors).toEqual([]);

    const refused = objects({ text: 'a', html, internal: '[1]' }, () =>
      Promise.reject(new Error('NotAllowed')),
    );
    await refused.c.copy(true);
    expect(refused.sent('cut')).toHaveLength(0);
    expect(refused.errors).toEqual([new Error('cutNotCopied')]);
    // It can still be pasted here.
    expect(refused.c.lastClip?.internal).toBe('[1]');
  });
});

describe('CopyInFlight', () => {
  it('waits for the latest copy and forgets failed ones', async () => {
    const f = new CopyInFlight<string>();
    expect(await f.settle()).toEqual({ waited: false, result: null });
    let a: (v: string) => void = () => {};
    const first = f.track(new Promise<string>((r) => (a = r)));
    const settling = f.settle();
    // A second copy starts while a paste is waiting: the paste waits for it too.
    let b: (v: string) => void = () => {};
    const second = f.track(new Promise<string>((r) => (b = r)));
    a('one');
    await first;
    b('two');
    await second;
    expect(await settling).toEqual({ waited: true, result: 'two' });
    expect(f.busy).toBe(false);
    await f.track(Promise.reject(new Error('denied'))).catch(() => {});
    expect(f.busy).toBe(false);
    expect(await f.settle()).toEqual({ waited: false, result: null });
  });
});
