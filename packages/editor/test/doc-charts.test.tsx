// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DocChartInfo, EditCommand, EditResult, FormatState } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CommandRegistry } from '../src/commands';
import { ChartDialog, type ChartDraft } from '../src/chart/ChartDialog';
import {
  chartCommand,
  chartDraftOf,
  DOC_CHART_WRAPS,
  docChartTabs,
  docGalleryLoader,
  registerDocChartCommands,
  type ChartState,
} from '../src/chart/docCharts';
import { changedFields, newChartDraft } from '../src/chart/chartDraft';

// CORE-CHART-007 in BlueDoc: the chart commands go through the document command bridge.

afterEach(cleanup);

const i18n = createI18n('en-US');
const t = i18n.t.bind(i18n);

const info: DocChartInfo = {
  kind: 'column',
  title: 'Sales',
  legend: 'b',
  data: { categories: ['Q1', 'Q2'], series: [{ name: 'North', values: [1, 2] }] },
  embedded: true,
  width: 425.2,
  height: 255.1,
  wrap: 'inline',
  part: '/word/charts/chart1.xml',
};

function setup() {
  const sent: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    sent.push(c);
    return { chart: info } as unknown as EditResult;
  });
  const open = vi.fn();
  const r = new CommandRegistry<ChartState>();
  registerDocChartCommands(r, { t, run, open });
  return { r, sent, open };
}

const selected: ChartState = {
  doc: {},
  edit: { format: { chart: true } as FormatState, chart: { ...info, wrap: 'square' } },
};

describe('BlueDoc chart commands', () => {
  it('opens the insert dialog with a localized column chart', async () => {
    const { r, open, sent } = setup();
    expect(r.isEnabled('insert.chart', { doc: null })).toBe(false);
    await r.execute('insert.chart', { doc: {} });
    const [mode, draft] = open.mock.calls[0] as [string, ChartDraft];
    expect(mode).toBe('insert');
    expect(draft.kind).toBe('column');
    expect(draft.data.categories).toEqual(['Category 1', 'Category 2', 'Category 3', 'Category 4']);
    expect(draft.data.series.map((s) => s.name)).toEqual(['Series 1', 'Series 2', 'Series 3']);
    expect(sent).toEqual([]);
  });

  it('edits the selected chart: dialog from chartInfo, type and wrapping as setChart', async () => {
    const { r, open, sent } = setup();
    const none: ChartState = { doc: {}, edit: { format: {} as FormatState } };
    expect(r.isEnabled('chart.edit', none)).toBe(false);
    expect(r.isEnabled('chart.type.line', none)).toBe(false);
    await r.execute('chart.edit', selected);
    expect(sent[0]).toEqual({ cmd: 'chartInfo' });
    expect(open).toHaveBeenCalledWith('edit', chartDraftOf(info));
    await r.execute('chart.type.line', selected);
    await r.execute('chart.wrap.tight', selected);
    expect(sent.slice(1)).toEqual([
      { cmd: 'setChart', kind: 'line' },
      { cmd: 'setChart', wrap: 'tight' },
    ]);
    expect(r.isChecked('chart.wrap.square', selected)).toBe(true);
    expect(r.isChecked('chart.type.column', selected)).toBe(true);
    for (const w of DOC_CHART_WRAPS) expect(r.has(`chart.wrap.${w}`)).toBe(true);
  });

  it('builds insertChart / setChart from the dialog, a template adding its titles', () => {
    const d = newChartDraft(t);
    expect(chartCommand('insert', d, t)).toEqual({
      cmd: 'insertChart',
      kind: 'column',
      title: 'Chart Title',
      data: d.data,
    });
    const tpl = { name: 'Mine', kind: 'line' };
    expect(chartCommand('edit', { ...d, template: tpl }, t)).toMatchObject({
      cmd: 'setChart',
      template: tpl,
      texts: { title: expect.any(String) as string },
    });
  });

  it('loads the Chart Design gallery through the document command channel', async () => {
    const gallery = { styles: [], colors: [], layouts: [], template: { name: '', kind: 'column' } };
    const run = vi.fn(async () => ({ chartGallery: gallery }) as unknown as EditResult);
    expect(await docGalleryLoader(run)()).toEqual(gallery);
    expect(run).toHaveBeenCalledWith({ cmd: 'chartGallery', width: 100, height: 68 });
  });

  it('shows the Chart Design tab only for a selected chart', () => {
    const item = (id: string, label: string): RibbonItem => ({ id, label, onSelect: () => {} });
    const args = {
      t,
      item,
      icons: { edit: null, changeType: null, types: {}, wrap: null },
      load: async () => null,
      apply: () => {},
      onSaveTemplate: () => {},
    };
    expect(docChartTabs({ ...args, shown: false })).toEqual([]);
    const [tab] = docChartTabs({ ...args, shown: true });
    expect(tab?.context).toBe('chart');
    const ids = tab?.groups.flatMap((g) => g.items.map((i) => i.id)) ?? [];
    expect(ids).toEqual(
      expect.arrayContaining([
        'chart.edit',
        'chart.changeType',
        'chart.type.line',
        'chart.quickLayout',
        'chart.colors',
        'chart.styles',
        'chart.saveTemplate',
        'chart.wrap.inline',
        'chart.wrap.inFront',
      ]),
    );
  });
});

describe('shared ChartDialog', () => {
  const show = (props: Partial<Parameters<typeof ChartDialog>[0]>) => {
    const onApply = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <ChartDialog
          open
          mode="edit"
          initial={chartDraftOf(info)}
          onClose={() => {}}
          onApply={onApply}
          {...props}
        />
      </I18nextProvider>,
    );
    return onApply;
  };

  it('edits values in the data grid; Enter goes down, copied cells grow the grid', () => {
    const onApply = show({});
    const first = screen.getByTestId('chart-cell-0-0');
    fireEvent.change(first, { target: { value: '7,5' } });
    first.focus();
    fireEvent.keyDown(first, { key: 'Enter' });
    expect(document.activeElement).toBe(screen.getByTestId('chart-cell-1-0'));
    fireEvent.paste(screen.getByTestId('chart-cell-1-0'), {
      clipboardData: { getData: () => '9\t1\r\n10\t2\r\n' },
    });
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    expect(onApply).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: 'column',
        data: {
          categories: ['Q1', 'Q2', '3'],
          series: [
            { name: 'North', values: [7.5, 9, 10] },
            { name: 'Series 2', values: [null, 1, 2] },
          ],
        },
      }),
    );
  });

  it('the menu of a cell puts rows and series between others and takes them out', () => {
    const onApply = show({});
    const command = (cell: string, id: string) => {
      fireEvent.contextMenu(screen.getByTestId(cell));
      const item = document.querySelector(`[data-menu-command="${id}"]`);
      fireEvent.click(item!);
    };
    command('chart-cell-1-0', 'chart.insertRowAbove');
    expect(screen.queryByTestId('chart-grid-menu')).toBeNull();
    fireEvent.change(screen.getByTestId('chart-cat-1'), { target: { value: 'new' } });
    command('chart-cell-0-0', 'chart.insertColLeft');
    fireEvent.change(screen.getByTestId('chart-cell-2-0'), { target: { value: '4' } });
    command('chart-cell-0-0', 'chart.deleteRow');
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    const draft = onApply.mock.calls[0]![0] as ChartDraft;
    expect(draft.data.categories).toEqual(['new', 'Q2']);
    expect(draft.data.series.map((x) => x.values)).toEqual([
      [null, 4],
      [null, info.data.series[0]!.values[1]],
    ]);
    expect(changedFields(draft, chartDraftOf(info))?.from).toMatchObject({
      rows: [null, 1],
      cols: [null, 0],
    });
  });

  it('a new chart is chosen by its kind with a large preview, a pie with its own sample', async () => {
    const preview = vi.fn(async (d: ChartDraft) => `<svg data-kind="${d.kind}"/>`);
    const onApply = show({ mode: 'insert', initial: newChartDraft(t), preview });
    expect(screen.queryByTestId('chart-grid')).toBeNull();
    fireEvent.click(screen.getByTestId('chart-group-pie'));
    fireEvent.click(screen.getByTestId('chart-kind-doughnut'));
    const img = await screen.findByRole('img', { name: /Doughnut/ });
    await waitFor(() => expect(decodeURIComponent(img.getAttribute('src')!)).toContain('doughnut'));
    fireEvent.click(screen.getByTestId('chart-ok'));
    expect(onApply.mock.calls[0]![0]).toMatchObject({
      kind: 'doughnut',
      title: 'Sales',
      data: { series: [{ name: 'Sales', values: [8.2, 3.2, 1.4, 1.2] }] },
    });
  });

  it('a combination has a type and an axis for each series', () => {
    const onApply = show({ mode: 'insert', initial: newChartDraft(t) });
    fireEvent.click(screen.getByTestId('chart-group-combo'));
    const kind = (i: number) => screen.getByTestId<HTMLSelectElement>(`chart-combo-kind-${i}`);
    const axis = (i: number) => screen.getByTestId<HTMLInputElement>(`chart-combo-axis-${i}`);
    // Two of three series are columns.
    expect([0, 1, 2].map((i) => kind(i).value)).toEqual(['column', 'column', 'line']);
    fireEvent.click(screen.getByTestId('chart-kind-comboSecondary'));
    expect([0, 1, 2].map((i) => axis(i).checked)).toEqual([false, false, true]);
    // A change makes it a combination of one's own; one series stays on the primary axis.
    fireEvent.change(kind(1), { target: { value: 'area' } });
    expect(screen.getByTestId('chart-kind').dataset.value).toBe('comboCustom');
    fireEvent.click(axis(1));
    expect(axis(0).disabled).toBe(true);
    fireEvent.click(screen.getByTestId('chart-ok'));
    const d = onApply.mock.calls[0]![0] as ChartDraft;
    expect(chartCommand('insert', d, t)).toMatchObject({
      cmd: 'insertChart',
      kind: 'comboCustom',
      combo: [
        { kind: 'column', secondary: false },
        { kind: 'area', secondary: true },
        { kind: 'line', secondary: true },
      ],
    });
  });

  it('lists the charts used last; without one there is nothing to insert', () => {
    window.localStorage.removeItem('blueoffice.recentCharts');
    const first = show({ mode: 'insert', initial: newChartDraft(t) });
    fireEvent.click(screen.getByTestId('chart-group-recent'));
    expect(screen.getByTestId<HTMLButtonElement>('chart-ok').disabled).toBe(true);
    fireEvent.click(screen.getByTestId('chart-group-scatter'));
    fireEvent.click(screen.getByTestId('chart-kind-scatterSmooth'));
    fireEvent.click(screen.getByTestId('chart-ok'));
    expect(first.mock.calls[0]![0]).toMatchObject({
      kind: 'scatterSmooth',
      data: { categories: ['0.7', '1.8', '2.6'], series: [{ values: [2.7, 3.2, 0.8] }] },
    });
    cleanup();
    show({ mode: 'insert', initial: newChartDraft(t) });
    fireEvent.click(screen.getByTestId('chart-group-recent'));
    expect(screen.getByTestId('chart-kind').dataset.value).toBe('scatterSmooth');
    expect(screen.getByTestId<HTMLButtonElement>('chart-ok').disabled).toBe(false);
  });

  it('keeps cylinders, cones and pyramids apart from the first row', () => {
    show({ mode: 'insert', initial: newChartDraft(t) });
    const row = screen.getByTestId('chart-kind');
    expect(row.querySelectorAll('input')).toHaveLength(7);
    expect(row.contains(screen.getByTestId('chart-kind-cone3D'))).toBe(false);
  });

  it('changing the type keeps the data', () => {
    const onApply = show({ mode: 'type' });
    fireEvent.click(screen.getByTestId('chart-group-line'));
    fireEvent.click(screen.getByTestId('chart-ok'));
    const d = onApply.mock.calls[0]![0] as ChartDraft;
    expect(d.data).toEqual(chartDraftOf(info).data);
    expect(chartCommand('type', d, t)).toEqual({ cmd: 'setChart', kind: 'line' });
  });
});

describe('a chart whose workbook cannot be changed', () => {
  it('shows its data read only and sends no data', () => {
    const initial = chartDraftOf({ ...info, locked: true });
    const onApply = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <ChartDialog open mode="edit" initial={initial} onClose={vi.fn()} onApply={onApply} />
      </I18nextProvider>,
    );
    expect(screen.getByTestId('chart-data-locked').textContent).toContain('password');
    const cell = screen.getByTestId<HTMLInputElement>('chart-cell-0-0');
    expect(cell.readOnly).toBe(true);
    fireEvent.change(cell, { target: { value: '9' } });
    fireEvent.change(screen.getByTestId('chart-title'), { target: { value: 'New' } });
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    const draft = onApply.mock.calls[0]![0] as ChartDraft;
    expect(draft.data).toEqual(info.data);
    expect(chartCommand('edit', draft, t)).toEqual({
      cmd: 'setChart',
      kind: 'column',
      title: 'New',
      legend: 'b',
    });
  });
});
