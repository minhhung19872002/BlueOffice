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
