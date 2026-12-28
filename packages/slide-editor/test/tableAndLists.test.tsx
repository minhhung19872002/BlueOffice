// @vitest-environment happy-dom
import { CommandRegistry } from '@blueoffice/editor';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideCommand, SlideEditResult, SlideTableGrid } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BulletMenu, BulletsDialog } from '../src/bullets';
import { TableLines, edgeAt, edgesOf } from '../src/tableLines';
import {
  onTable,
  registerTableTools,
  TableDialogs,
  type TableState,
  type TableTools,
} from '../src/tableTabs';

afterEach(cleanup);
const i18n = createI18n('en-US');
const show = (el: ReactElement) => render(<I18nextProvider i18n={i18n}>{el}</I18nextProvider>);

const tools = (over: Partial<TableTools> = {}): TableTools => ({
  pen: { color: { rgb: '112233', transparency: 0 }, width: 2 },
  setPen: vi.fn(),
  tool: null,
  setTool: vi.fn(),
  gridlines: true,
  setGridlines: vi.fn(),
  dialog: null,
  setDialog: vi.fn(),
  ...over,
});
const table = {
  id: 7,
  size: [2, 2],
  firstRow: true,
  lastRow: false,
  firstCol: false,
  lastCol: false,
  bandRow: true,
  bandCol: false,
  height: 60,
  width: 200,
  lockAspect: false,
  canMerge: false,
  picked: [1, 1],
  effects: [],
} as NonNullable<TableState['table']>;
const grid: SlideTableGrid = {
  id: 7,
  at: [100, 50],
  cols: [100, 100],
  rows: [30, 30],
  plain: [[0, 0, 100, 0]],
};

describe('table commands', () => {
  it('turn options over, use the pen and need a table', async () => {
    const run = vi.fn<(c: SlideCommand) => void>();
    const reg = new CommandRegistry<TableState>();
    const tt = tools();
    const off = registerTableTools(reg, run, tt);
    const s: TableState = { hasTable: true, table };
    expect(reg.isEnabled('table.headerRow', { hasTable: false })).toBe(false);
    expect(reg.isEnabled('table.merge', s)).toBe(false);
    // One cell has no lines inside; a row of cells has them between its columns.
    const inside = ['inside', 'insideH', 'insideV', 'all'].map((w) => `table.border.${w}`);
    expect(inside.map((id) => reg.isEnabled(id, s))).toEqual([false, false, false, true]);
    const row: TableState = { hasTable: true, table: { ...table, picked: [1, 2] } };
    expect(inside.map((id) => reg.isEnabled(id, row))).toEqual([true, false, true, true]);
    await reg.execute('table.headerRow', s);
    await reg.execute('table.totalRow', s);
    await reg.execute('table.border.outside', s);
    await reg.execute('table.border.none', s);
    await reg.execute('table.select.row', s);
    expect(run.mock.calls.map((c) => c[0])).toEqual([
      { cmd: 'tableOptions', firstRow: false },
      { cmd: 'tableOptions', lastRow: true },
      { cmd: 'tableBorders', which: 'outside', pen: tt.pen },
      { cmd: 'tableBorders', which: 'none' },
      { cmd: 'tableSelectPart', what: 'row' },
    ]);
    await reg.execute('table.draw', s);
    expect(tt.setTool).toHaveBeenCalledWith('draw');
    off();
    expect(reg.has('table.draw')).toBe(false);
  });

  it('text commands of a selected table go to its cells', () => {
    const edit = { tableFormat: table } as unknown as SlideEditResult;
    const cmd: SlideCommand = { cmd: 'setTextPaint', fill: { kind: 'none' } };
    expect(onTable(cmd, edit)).toEqual({ cmd: 'tableTextPaint', fill: { kind: 'none' } });
    expect(onTable(cmd, null)).toBe(cmd);
  });

  it('Split Cells sends rows and columns', () => {
    const run = vi.fn();
    show(<TableDialogs tools={tools({ dialog: 'split' })} table={table} run={run} />);
    fireEvent.click(screen.getByTestId('table-dialog-ok'));
    expect(run).toHaveBeenCalledWith({ cmd: 'tableSplitCells', rows: 1, cols: 2 });
  });
});

describe('table lines', () => {
  it('finds the edge under a point', () => {
    expect(edgesOf([10, 20])).toEqual([0, 10, 30]);
    expect(edgeAt(grid, [201, 60], 3)).toEqual({ column: true, index: 0, at: 0 });
    expect(edgeAt(grid, [250, 81], 3)).toEqual({ column: false, index: 0, at: 1 });
    expect(edgeAt(grid, [150, 65], 3)).toBeNull();
    // The outer border is not an edge between cells.
    expect(edgeAt(grid, [101, 65], 3)).toBeNull();
  });

  const lines = (tt: TableTools) => {
    const run = vi.fn();
    show(
      <TableLines
        slide={{ width: 960, height: 540 }}
        width={960}
        edit={{ tableFormat: table, tableGrids: [grid] } as unknown as SlideEditResult}
        tools={tt}
        run={run}
        labels={{ draw: 'Draw', erase: 'Erase' }}
      />,
    );
    const svg = screen.getByTestId('table-lines');
    svg.getBoundingClientRect = () => ({ left: 0, top: 0, width: 960, height: 540 }) as DOMRect;
    return { run, svg };
  };
  const at = (x: number, y: number) => ({ clientX: x, clientY: y, button: 0, pointerId: 1 });

  it('drags a line between columns; a double-click fits the column', () => {
    const { run } = lines(tools());
    const line = screen.getByTestId('table-line-col-0');
    fireEvent.pointerDown(line, at(200, 60));
    fireEvent.pointerMove(line, at(220, 60));
    fireEvent.pointerUp(line, at(220, 60));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'tableMoveLine',
      id: 7,
      column: true,
      index: 0,
      by: 20,
    });
    // The right and the lower border size the last column and row.
    const right = screen.getByTestId('table-line-col-1');
    fireEvent.pointerDown(right, at(300, 60));
    fireEvent.pointerUp(right, at(330, 60));
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({ column: true, index: 1, by: 30 }),
    );
    const bottom = screen.getByTestId('table-line-row-1');
    fireEvent.pointerDown(bottom, at(150, 110));
    fireEvent.pointerUp(bottom, at(150, 125));
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({ column: false, index: 1, by: 15 }),
    );
    const left = screen.getByTestId('table-line-col-start');
    fireEvent.pointerDown(left, at(100, 60));
    fireEvent.pointerUp(left, at(90, 60));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'tableMoveLine',
      id: 7,
      column: true,
      index: 0,
      by: -10,
      outer: true,
    });
    fireEvent.doubleClick(line);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'tableFitColumn', id: 7, index: 0 });
    expect(screen.getByTestId('table-gridlines').getAttribute('d')).toBe('M0 0L100 0');
  });

  it('the pen draws in the table, beside it a new one; Escape puts it away', () => {
    const tt = tools({ tool: 'draw' });
    const { run, svg } = lines(tt);
    const drag = (a: [number, number], b: [number, number]) => {
      fireEvent.pointerDown(svg, at(...a));
      fireEvent.pointerMove(svg, at(...b));
      fireEvent.pointerUp(svg, at(...b));
    };
    drag([150, 50], [150, 110]);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'tableDraw',
      id: 7,
      from: [150, 50],
      to: [150, 110],
      pen: tt.pen,
    });
    drag([500, 300], [600, 350]);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'insertTable',
      rows: 1,
      cols: 1,
      rect: { x: expect.closeTo(500), y: 300, w: expect.closeTo(100), h: 50 },
    });
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(tt.setTool).toHaveBeenCalledWith(null);
  });

  it('the eraser takes one edge', () => {
    const { run, svg } = lines(tools({ tool: 'erase' }));
    fireEvent.pointerDown(svg, at(200, 60));
    fireEvent.pointerUp(svg, at(200, 60));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'tableEraseLine',
      id: 7,
      column: true,
      index: 0,
      at: 0,
    });
  });
});

describe('bullets and numbering', () => {
  it('the library shows the current one and picks another', () => {
    const [onPick, onMore, close] = [vi.fn(), vi.fn(), vi.fn()];
    show(
      <BulletMenu
        kind="number"
        now={{ kind: 'number', scheme: 'arabicPeriod' }}
        close={close}
        onPick={onPick}
        onMore={onMore}
      />,
    );
    const on = document.querySelector('[data-bullet="arabicPeriod"]')!;
    expect(on.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(document.querySelector('[data-bullet="romanUcPeriod"]')!);
    expect(onPick).toHaveBeenCalledWith({ kind: 'number', scheme: 'romanUcPeriod' });
    fireEvent.click(screen.getByTestId('number-more'));
    expect(onMore).toHaveBeenCalled();
    expect(close).toHaveBeenCalledTimes(2);
  });

  it('the dialog keeps what was not changed', () => {
    const onApply = vi.fn();
    show(
      <BulletsDialog
        tab="number"
        bullet={{ kind: 'number', scheme: 'arabicPeriod', startAt: 4, size: 80 }}
        palette={async () => null}
        pickPicture={async () => null}
        onApply={onApply}
        onClose={vi.fn()}
      />,
    );
    fireEvent.click(document.querySelector('[data-bullet="alphaLcPeriod"]')!);
    fireEvent.click(screen.getByTestId('slide-bullets-ok'));
    // Size and start stay as they are in the paragraphs: they are not sent.
    expect(onApply.mock.calls[0]![0]).toEqual({ kind: 'number', scheme: 'alphaLcPeriod' });
  });
});
