import { expect, it } from 'vitest';
import type { SlideChartInfo, SlideEditResult } from '@blueoffice/platform';
import { ChartWindows, type ChartWindow } from '../src/chartWindow';

const chart = {
  id: 7,
  kind: 'column',
  title: '',
  legend: 'none',
  data: { categories: ['A'], series: [{ name: 'S', values: [1] }] },
} as unknown as SlideChartInfo;

it('cells typed in the data window count as unsaved text until they are sent', async () => {
  let shown: ChartWindow | null = null;
  const last = { chart, slide: 0 } as unknown as SlideEditResult;
  const windows = new ChartWindows({ last, idle: () => Promise.resolve() }, (next) => {
    shown = next(shown);
    windows.shown(shown);
  });
  await windows.open();
  const draft = structuredClone(shown!.initial);
  windows.onDraft(() => draft);
  expect(windows.pending()).toBe(false);
  draft.data.series[0]!.values[0] = 5;
  // Asking takes nothing away; sending does.
  expect(windows.pending()).toBe(true);
  expect(windows.pending()).toBe(true);
  expect(windows.typed()).toMatchObject({ cmd: 'setChart', id: 7 });
  expect(windows.pending()).toBe(false);
});

it('results of formulas show in the open window, and what is being typed stays', async () => {
  let shown: ChartWindow | null = null;
  const last = { chart, slide: 0 } as unknown as SlideEditResult;
  const windows = new ChartWindows({ last, idle: () => Promise.resolve() }, (next) => {
    shown = next(shown);
    windows.shown(shown);
  });
  await windows.open();
  const draft = structuredClone(shown!.initial);
  windows.onDraft(() => draft);
  draft.data.series[0]!.values[0] = 5;
  windows.settle({ ...chart, data: { categories: ['A'], series: [{ name: 'S', values: [2] }] } });
  expect(shown!.initial.data.series[0]!.values).toEqual([2]);
  expect(windows.typed()).toMatchObject({
    data: { series: [{ values: [5] }] },
    from: { rows: [0], cols: [0], was: { series: [{ values: [2] }] } },
  });
});

it('a row put between others is told from one that changed', async () => {
  let shown: ChartWindow | null = null;
  const two = {
    ...chart,
    data: { categories: ['A', 'B'], series: [{ name: 'S', values: [1, 2] }] },
  } as unknown as SlideChartInfo;
  const last = { chart: two, slide: 0 } as unknown as SlideEditResult;
  const windows = new ChartWindows({ last, idle: () => Promise.resolve() }, (next) => {
    shown = next(shown);
    windows.shown(shown);
  });
  await windows.open();
  windows.onDraft(() => ({
    ...shown!.initial,
    data: { categories: ['A', '', 'B'], series: [{ name: 'S', values: [1, null, 2] }] },
    ids: { rows: [0, 77, 1], cols: [0] },
  }));
  expect(windows.typed()).toMatchObject({ from: { rows: [0, null, 1], cols: [0] } });
});
