import { isEntry, type MenuLine } from '@blueoffice/ui';
import { describe, expect, it, vi } from 'vitest';
import { fieldAround } from '../src/pivotCommands';
import { dressMenu, pasteWays } from '../src/sheetMenuKeys';

const entry = (id: string, label: string, submenu?: MenuLine[]): MenuLine => ({
  id,
  label,
  onSelect: vi.fn(),
  ...(submenu ? { submenu } : {}),
});
const letters = (lines: readonly MenuLine[]) =>
  Object.fromEntries(lines.flatMap((l) => (isEntry(l) ? [[l.id, l.accessKey]] : [])));
const dress = (lines: MenuLine[], ways: readonly string[]) =>
  dressMenu(lines, {
    heading: 'Paste Options:',
    icon: null,
    ways: ways.map((id) => ({ id, label: id, icon: null, onSelect: () => undefined })),
  });

describe('the shortcut menus of cells', () => {
  const cell = [
    entry('edit.cut', 'Cut'),
    entry('edit.copy', 'Copy'),
    entry('edit.paste', 'Paste'),
    entry('menu.filter', 'Filter', [entry('data.reapply', 'Reapply')]),
    entry('format.cells', 'Format Cells…'),
  ];

  it('gives copied cells every way to paste, other data one', () => {
    expect(pasteWays('cell', true)).toHaveLength(6);
    expect(pasteWays('cell', false)).toEqual(['edit.paste']);
    expect(pasteWays('shape', true)).toEqual(['edit.paste']);
  });

  it('shows the ways as pictures where Paste stood, without letters in use', () => {
    const lines = dress(cell, pasteWays('cell', true));
    expect(lines[2]).toMatchObject({ heading: 'Paste Options:' });
    expect(letters(lines)).toMatchObject({
      'edit.cut': 't',
      'edit.copy': 'c',
      'edit.paste': 'p',
      'edit.pasteValues': 'v',
      'edit.pasteTranspose': undefined,
      'edit.pasteFormulas': undefined,
      'format.cells': 'f',
      'menu.filter': 'e',
    });
  });

  it('gives side menus letters of their own', () => {
    const filter = dress(cell, []).find((l) => isEntry(l) && l.id === 'menu.filter');
    expect(filter && isEntry(filter) && letters(filter.submenu ?? [])).toEqual({
      'data.reapply': 'r',
    });
  });
});

describe('Collapse Field', () => {
  const pivot = { rows: [2, 0, -2], cols: [1] } as unknown as Parameters<typeof fieldAround>[0];
  it('takes the field around the innermost one', () => {
    expect(fieldAround(pivot, 0)).toBe(2);
    expect(fieldAround(pivot, 2)).toBeNull();
    expect(fieldAround(pivot, 1)).toBeNull();
    expect(fieldAround(pivot, 5)).toBeNull();
  });
});
