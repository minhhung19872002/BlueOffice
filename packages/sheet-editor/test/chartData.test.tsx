// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  chartDataCommand,
  draftOf,
  freeSheetName,
  MoveChartDialog,
  SelectDataDialog,
  type ChartDataInfo,
} from '../src/chartData';
import { ZoomDialog } from '../src/viewTools';

afterEach(cleanup);
const show = (ui: ReactElement) =>
  render(<I18nextProvider i18n={createI18n('en-US')}>{ui}</I18nextProvider>);
const type = (id: string, value: string) =>
  fireEvent.change(screen.getByTestId(id), { target: { value } });

const data: ChartDataInfo = {
  range: 'Sheet1!$A$1:$C$4',
  byRow: false,
  categories: 'Sheet1!$A$2:$A$4',
  series: [
    {
      name: '2025',
      nameRef: 'Sheet1!$B$1',
      valRef: 'Sheet1!$B$2:$B$4',
      catRef: 'Sheet1!$A$2:$A$4',
    },
    { name: 'Plan', nameRef: null, valRef: 'Sheet1!$C$2:$C$4', catRef: 'Sheet1!$A$2:$A$4' },
  ],
};

describe('Select Data', () => {
  it('writes the range, or the series once they were edited', () => {
    const d = draftOf(data);
    expect(chartDataCommand(0, 1, d, d.categories)).toEqual({
      cmd: 'setChartData',
      sheet: 0,
      index: 1,
      range: '=Sheet1!$A$1:$C$4',
      byRow: false,
    });
    const labels = d.categories;
    expect(
      chartDataCommand(0, 1, { ...d, custom: true, categories: '=Sheet1!$E$1:$E$3' }, labels),
    ).toEqual({
      cmd: 'setChartData',
      sheet: 0,
      index: 1,
      series: [
        { nameRef: 'Sheet1!$B$1', valRef: 'Sheet1!$B$2:$B$4', catRef: 'Sheet1!$A$2:$A$4' },
        { name: 'Plan', valRef: 'Sheet1!$C$2:$C$4', catRef: 'Sheet1!$A$2:$A$4' },
      ],
      categories: '=Sheet1!$E$1:$E$3',
    });
  });

  it('previews a switch in the engine and changes the chart only with OK', async () => {
    const asked: SheetCommand[] = [];
    const host = {
      exec: async (cmd: SheetCommand) => {
        asked.push(cmd);
        return 'range' in cmd ? { ...data, byRow: true, series: data.series.slice(0, 1) } : data;
      },
    } as unknown as SheetHost;
    const exec = vi.fn(async (_c: SheetCommand) => ({ ok: true }));
    const close = vi.fn();
    show(<SelectDataDialog host={host} sheet={0} index={2} exec={exec} onClose={close} />);
    const list = await screen.findByTestId('chart-data-series');
    expect(list.querySelectorAll('option')).toHaveLength(2);
    fireEvent.click(screen.getByTestId('chart-data-switch'));
    await waitFor(() => expect(list.querySelectorAll('option')).toHaveLength(1));
    expect(asked[1]).toMatchObject({ cmd: 'chartData', range: '=Sheet1!$A$1:$C$4', byRow: true });
    expect(exec).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    await waitFor(() => expect(close).toHaveBeenCalled());
    expect(exec.mock.calls[0]![0]).toMatchObject({ cmd: 'setChartData', index: 2, byRow: true });
  });

  it('adds, orders and removes series; one without values is refused', async () => {
    const host = { exec: async () => data } as unknown as SheetHost;
    const exec = vi.fn(async (_c: SheetCommand) => ({ ok: true }));
    show(<SelectDataDialog host={host} sheet={0} index={0} exec={exec} onClose={vi.fn()} />);
    await screen.findByTestId('chart-data-series');
    fireEvent.click(screen.getByTestId('chart-data-add'));
    type('chart-data-name', 'New');
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(exec).not.toHaveBeenCalled();
    type('chart-data-values', '=Sheet1!$D$2:$D$4');
    fireEvent.click(screen.getByTestId('chart-data-up'));
    fireEvent.click(screen.getByTestId('chart-data-up'));
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    await waitFor(() => expect(exec).toHaveBeenCalled());
    const cmd = exec.mock.calls[0]![0];
    expect('series' in cmd && cmd.series).toMatchObject([
      { name: 'New', valRef: 'Sheet1!$D$2:$D$4' },
      { nameRef: 'Sheet1!$B$1' },
      { name: 'Plan' },
    ]);
  });
});

describe('Move Chart', () => {
  const sheets = [
    { index: 0, name: 'Sheet1' },
    { index: 1, name: 'chart1' },
  ];
  it('offers a free name', () => {
    expect(freeSheetName('Chart', ['Sheet1', 'chart1', 'Chart2'])).toBe('Chart3');
  });
  it('moves to a new sheet or to another one and follows the chart', async () => {
    const exec = vi.fn(async (_c: SheetCommand) => ({ sheet: 0, index: 0 }));
    const moved = vi.fn();
    const ui = (
      <MoveChartDialog
        sheets={sheets}
        sheet={0}
        index={3}
        exec={exec}
        onMoved={moved}
        onClose={vi.fn()}
      />
    );
    show(ui);
    expect(screen.getByTestId<HTMLInputElement>('chart-move-name').value).toBe('Chart2');
    fireEvent.click(screen.getByTestId('chart-move-new'));
    fireEvent.click(screen.getByTestId('chart-move-ok'));
    await waitFor(() => expect(moved).toHaveBeenCalledWith({ sheet: 0, index: 0 }));
    expect(exec).toHaveBeenLastCalledWith({
      cmd: 'moveChartTo',
      sheet: 0,
      index: 3,
      newSheet: 'Chart2',
    });
    cleanup();
    show(ui);
    type('chart-move-sheet', '1');
    fireEvent.click(screen.getByTestId('chart-move-ok'));
    await waitFor(() => expect(moved).toHaveBeenCalledTimes(2));
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'moveChartTo', sheet: 0, index: 3, to: 1 });
  });
});

describe('Zoom', () => {
  it('sets a preset or a typed percentage within the limits', () => {
    const zoom = vi.fn();
    const fit = vi.fn();
    const ui = <ZoomDialog zoom={1} onZoom={zoom} onFit={fit} onClose={vi.fn()} />;
    show(ui);
    fireEvent.click(screen.getByTestId('zoom-75'));
    fireEvent.click(screen.getByTestId('zoom-ok'));
    expect(zoom).toHaveBeenLastCalledWith(0.75);
    cleanup();
    show(ui);
    fireEvent.focus(screen.getByTestId('zoom-percent'));
    type('zoom-percent', '900');
    fireEvent.click(screen.getByTestId('zoom-ok'));
    expect(screen.getByRole('alert').textContent).toContain('400');
    type('zoom-percent', '130%');
    fireEvent.click(screen.getByTestId('zoom-ok'));
    expect(zoom).toHaveBeenLastCalledWith(1.3);
    fireEvent.click(screen.getByTestId('zoom-fit'));
    fireEvent.click(screen.getByTestId('zoom-ok'));
    expect(fit).toHaveBeenCalled();
  });
});
