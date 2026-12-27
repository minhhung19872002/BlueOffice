import { describe, expect, it, vi } from 'vitest';
import { CLIP_MIME, type ClipboardAccess, type SheetHost } from '@blueoffice/platform';
import { takeCells, writeCells } from '../src/cellClipboard';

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
    expect(await takeCells(host, both)).toBe(true);
    expect(seen).toEqual([
      { cmd: 'takeClip', data: 'x' },
      { cmd: 'takeClip', html: '<TABLE><tr><td>1</table>' },
    ]);
    expect(await takeCells(host, clipboardOf({ html: '<p>table</p>' }))).toBe(false);
    expect(await takeCells(host, clipboardOf())).toBe(false);
    expect(seen).toHaveLength(2);
    const book = clipboardOf({ xml: new TextEncoder().encode('<Workbook/>'), html: '<table>' });
    expect(await takeCells(host, book)).toBe(true);
    expect(seen[2]).toEqual({ cmd: 'takeClip', xml: '<Workbook/>' });
  });
});
