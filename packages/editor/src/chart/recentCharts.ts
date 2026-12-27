import type { SlideChartKind } from '@blueoffice/platform';

/** Where the chart types used last are kept (per browser or desktop profile). */
export const RECENT_CHARTS_KEY = 'blueoffice.recentCharts';
const MAX = 12;

/** The chart types used last, the latest first; `known` = the types the dialog offers. */
export function recentCharts(known: readonly SlideChartKind[]): SlideChartKind[] {
  try {
    const list: unknown = JSON.parse(globalThis.localStorage?.getItem(RECENT_CHARTS_KEY) ?? '[]');
    return Array.isArray(list)
      ? known.filter((k) => list.includes(k)).sort((a, b) => list.indexOf(a) - list.indexOf(b))
      : [];
  } catch {
    return [];
  }
}

/** Notes that a chart of type `kind` was inserted or chosen. */
export function rememberChart(kind: SlideChartKind, known: readonly SlideChartKind[]): void {
  try {
    const list = [kind, ...recentCharts(known).filter((k) => k !== kind)].slice(0, MAX);
    globalThis.localStorage?.setItem(RECENT_CHARTS_KEY, JSON.stringify(list));
  } catch {
    // Without storage there is nothing to remember.
  }
}
