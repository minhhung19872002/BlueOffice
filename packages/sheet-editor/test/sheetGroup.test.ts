import { describe, expect, it, vi } from 'vitest';

import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { clickTab, forOneSheet, groupable, groupedSheetHost, SheetGroup } from '../src/sheetGroup';

function host() {
  const seen: SheetCommand[] = [];
  const structural = vi.fn(async () => {});
  const setInputs = vi.fn(async () => {});
  const h = {
    name: 'own',
    exec: async (cmd: SheetCommand) => {
      seen.push(cmd);
      if (cmd.cmd === 'batch') return cmd.cmds.map((_, i) => i);
      return cmd.cmd === 'historyLen' ? { history: 4 } : 'one';
    },
    structural,
    setInputs,
    info() {
      return this.name;
    },
  };
  return { host: h as unknown as SheetHost, seen, structural, setInputs };
}
const range = { r0: 0, c0: 0, r1: 1, c1: 1 };

describe('sheets selected together', () => {
  it('formats every sheet in one step and answers for the sheet shown', async () => {
    const { host: h, seen } = host();
    const g = groupedSheetHost(h, () => [0, 1, 3]);
    expect(await g.exec({ cmd: 'format', sheet: 1, range, patch: { bold: true } })).toBe(0);
    expect(seen).toEqual([
      {
        cmd: 'batch',
        cmds: [1, 0, 3].map((sheet) => ({ cmd: 'format', sheet, range, patch: { bold: true } })),
      },
    ]);
  });

  it('keeps the answers of a batch in their order', async () => {
    const { host: h } = host();
    const g = groupedSheetHost(h, () => [0, 1]);
    const cmds: SheetCommand[] = [
      { cmd: 'format', sheet: 0, range, patch: {} },
      { cmd: 'names' },
      { cmd: 'unmerge', sheet: 0, range },
    ];
    expect(await g.exec({ cmd: 'batch', cmds })).toEqual([0, 2, 3]);
  });

  it('leaves queries, single sheets, other sheets and moved cells alone', async () => {
    const { host: h, seen, setInputs } = host();
    let group = [0, 1];
    const g = groupedSheetHost(h, () => group);
    await g.exec({ cmd: 'rangeStats', sheet: 0, ranges: [range] });
    await g.exec({ cmd: 'format', sheet: 2, range, patch: {} });
    await g.exec({ cmd: 'defaultWidth', sheet: 0 });
    await g.exec({ cmd: 'copy', sheet: 0, range, cut: true });
    await g.exec({ cmd: 'paste', sheet: 0, row: 0, col: 0 });
    group = [0];
    await g.setInputs(0, [[0, 0, 'a']]);
    expect(seen.map((c) => c.cmd)).not.toContain('batch');
    expect(setInputs).toHaveBeenCalledOnce();
  });

  it('inserts rows on every sheet as one step', async () => {
    const { host: h, seen, structural } = host();
    const g = groupedSheetHost(h, () => [0, 2]);
    await g.structural(2, true, 1, 1, false);
    expect(structural.mock.calls.map((c) => (c as unknown[])[0])).toEqual([2, 0]);
    expect(seen).toEqual([{ cmd: 'historyLen' }, { cmd: 'mergeHistory', since: 4 }]);
  });

  it('passes everything else to the host itself', () => {
    const g = groupedSheetHost(host().host, () => [0, 1]);
    expect(g.info()).toBe('own');
    expect(g.info).toBe(g.info);
    expect(g.collabStart).toBeUndefined();
  });
});

describe('clicks on the tabs', () => {
  const tabs = groupable([{}, {}, { hidden: true }, {}]);
  const plain = { toggle: false, extend: false };

  it('takes the sheets with a tab', () => expect(tabs).toEqual([0, 1, 3]));

  it('adds and takes away with Ctrl', () => {
    const add = { toggle: true, extend: false };
    expect(clickTab([], 0, 3, add, tabs)).toEqual({ group: [0, 3], show: 3 });
    expect(clickTab([0, 3], 3, 3, add, tabs)).toEqual({ group: [0], show: 0 });
    expect(clickTab([0, 3], 3, 0, add, tabs)).toEqual({ group: [3], show: 3 });
    expect(clickTab([0], 0, 0, add, tabs)).toEqual({ group: [0], show: 0 });
  });

  it('reaches to a tab with Shift', () =>
    expect(clickTab([], 3, 0, { toggle: false, extend: true }, tabs)).toEqual({
      group: [0, 1, 3],
      show: 3,
    }));

  it('ends the group with a click outside, or on any tab when all are in it', () => {
    expect(clickTab([0, 1], 0, 1, plain, tabs)).toEqual({ group: [0, 1], show: 1 });
    expect(clickTab([0, 1], 0, 3, plain, tabs)).toEqual({ group: [3], show: 3 });
    expect(clickTab([0, 1, 3], 0, 1, plain, tabs)).toEqual({ group: [1], show: 1 });
  });
});

it('leaves out the commands of one sheet', () => {
  for (const id of ['insert.table', 'insert.icon', 'data.sortAsc', 'data.group', 'draw.pen'])
    expect(forOneSheet(id), id).toBe(true);
  for (const id of [
    'insert.headerFooter',
    'format.bold',
    'page.setup',
    'data.getData',
    'edit.find',
  ])
    expect(forOneSheet(id), id).toBe(false);
});

it('starts with the sheets the file was left with', () => {
  const g = new SheetGroup();
  g.set([0, 1]);
  g.open([1, 2]);
  g.restart();
  expect(g.get()).toEqual([1, 2]);
  g.restart();
  expect(g.get()).toEqual([]);
});
