import { describe, expect, it, vi } from 'vitest';
import { CLIP_MIME, type ClipboardAccess, type SheetHost } from '@blueoffice/platform';
import { readObjects, takeCells, writeCells, writeObjects } from '../src/cellClipboard';

const hostOf = (exec: (c: { cmd: string }) => unknown) =>
  ({ exec: async (c: { cmd: string }) => exec(c) }) as unknown as SheetHost;

function clipboardOf(content?: object) {
  return {
    readText: async () => '',
    writeText: vi.fn(async () => {}),
    writeHtml: async () => {},
    writeItems: vi.fn(async () => {}),
    read: async () => {
      if (!content) throw new Error('not allowed');
      return content;
    },
  } satisfies ClipboardAccess;
}

describe('cells on the system clipboard', () => {
  it('writes text, a table and the cells', async () => {
    const clipboard = clipboardOf();
    const host = hostOf(() => ({ data: '{}', html: '<table>', left: false }));
    expect(await writeCells(host, clipboard, 'a', 'x.xlsx')).toBe(true);
    expect(clipboard.writeItems).toHaveBeenCalledWith({
      text: 'a',
      html: '<table>',
      own: [{ mime: CLIP_MIME.sheet, data: '{}' }],
    });
  });

  it('writes the text alone when the rest fails or is too much', async () => {
    const clipboard = clipboardOf();
    const broken = hostOf(() => {
      throw new Error('no');
    });
    expect(await writeCells(broken, clipboard, 'a', '')).toBe(true);
    expect(
      await writeCells(
        hostOf(() => ({ left: true })),
        clipboard,
        'b',
        '',
      ),
    ).toBe(false);
    expect(clipboard.writeText.mock.calls).toEqual([['a'], ['b']]);
  });

  it('takes cells first, a table when they are damaged, never plain pages', async () => {
    const seen: object[] = [];
    const host = hostOf((c) => {
      seen.push(c);
      if ('data' in c) throw new Error('damaged');
      return { taken: true };
    });
    const both = clipboardOf({
      own: [{ mime: CLIP_MIME.sheet, data: 'x' }],
      html: '<TABLE><tr><td>1</table>',
    });
    expect(await takeCells(host, both)).toEqual({ cut: null, stay: false });
    expect(seen).toEqual([
      { cmd: 'takeClip', data: 'x' },
      { cmd: 'takeClip', html: '<TABLE><tr><td>1</table>' },
    ]);
    expect(await takeCells(host, clipboardOf({ html: '<p>table</p>' }))).toBeNull();
    expect(await takeCells(host, clipboardOf())).toBeNull();
    expect(seen).toHaveLength(2);
    const book = clipboardOf({ xml: new TextEncoder().encode('<Workbook/>'), html: '<table>' });
    expect(await takeCells(host, book)).toEqual({ cut: null, stay: false });
    expect(seen[2]).toEqual({ cmd: 'takeClip', xml: '<Workbook/>' });
  });

  it('takes cut cells as moved only when their window lets them go', async () => {
    const seen: object[] = [];
    const host = hostOf((c) => {
      seen.push(c);
      return { taken: true, cut: 'copy' in c ? null : 'n1' };
    });
    const cells = clipboardOf({ own: [{ mime: CLIP_MIME.sheet, data: 'x' }] });
    expect(await takeCells(host, cells, async (n) => n === 'n1')).toEqual({
      cut: 'n1',
      stay: false,
    });
    expect(await takeCells(host, cells, async () => false)).toEqual({ cut: null, stay: true });
    expect(seen).toEqual([
      { cmd: 'takeClip', data: 'x' },
      { cmd: 'takeClip', data: 'x' },
      { cmd: 'takeClip', data: 'x', copy: true },
    ]);
  });

  it('keeps objects apart from cells', async () => {
    const clipboard = clipboardOf();
    const data = '{"shapes":[]}';
    await writeObjects(clipboard, { data, text: 'Sales' });
    const own = [{ mime: CLIP_MIME.sheet, data }];
    expect(clipboard.writeItems).toHaveBeenCalledWith({ text: 'Sales', own });
    const host = hostOf(() => {
      throw new Error('not cells');
    });
    const there = clipboardOf({ own, html: '<table>' });
    expect(await takeCells(host, there)).toEqual({ cut: null, stay: false, objects: data });
    expect(await readObjects(there)).toBe(data);
    expect(await readObjects(clipboardOf())).toBeNull();
    const cells = clipboardOf({ own: [{ mime: CLIP_MIME.sheet, data: '{"v":1}' }] });
    expect(await readObjects(cells)).toBeNull();
  });
});
