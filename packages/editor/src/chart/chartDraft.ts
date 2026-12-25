import type { useTranslation } from '@blueoffice/i18n';
import type {
  ChartTemplate,
  EditCommand,
  SlideChartKind,
  SlideCommand,
} from '@blueoffice/platform';
import { layoutTexts } from './chartDesign';
import type { ChartDraft } from './ChartDialog';

type T = ReturnType<typeof useTranslation>['t'];

/** Kinds showing the shares of one series. */
const SHARES = new Set<SlideChartKind>([
  'pie',
  'pie3D',
  'pieOfPie',
  'barOfPie',
  'doughnut',
  'explodedPie',
  'explodedPie3D',
]);

/** A new chart of type `kind` with localized sample data: a pie shows one series by quarter. */
export function newChartDraft(t: T, kind: SlideChartKind = 'column'): ChartDraft {
  if (SHARES.has(kind)) {
    const name = t('slideEditor.chartSales');
    return {
      kind,
      title: name,
      legend: 'b',
      data: {
        categories: [1, 2, 3, 4].map((n) => t(`slideEditor.chartQuarters.${n}`)),
        series: [{ name, values: [8.2, 3.2, 1.4, 1.2] }],
      },
    };
  }
  return {
    kind,
    title: t('sheetChart.chartTitle'),
    legend: 'b',
    data: {
      categories: [1, 2, 3, 4].map((n) => t('slideEditor.chartDefaultCategory', { n })),
      series: [
        [4.3, 2.5, 3.5, 4.5],
        [2.4, 4.4, 1.8, 2.8],
        [2, 2, 3, 5],
      ].map((values, j) => ({ name: t('slideEditor.chartSeries', { n: j + 1 }), values })),
    },
  };
}

/** The engine command drawing the chart `d` describes. */
export function chartPreviewCommand(
  d: ChartDraft,
  t: T,
): Extract<EditCommand, { cmd: 'chartPreview' }> & Extract<SlideCommand, { cmd: 'chartPreview' }> {
  const tpl: { template?: ChartTemplate; texts?: ReturnType<typeof layoutTexts> } = d.template
    ? { template: d.template, texts: layoutTexts(t) }
    : {};
  return {
    cmd: 'chartPreview',
    kind: d.kind,
    title: d.title,
    data: d.data,
    width: 405,
    height: 240,
    ...tpl,
  };
}

/** Whether `a` and `b` say the same (nothing to write). */
export const sameDraft = (a: ChartDraft, b: ChartDraft): boolean =>
  !a.template && !b.template && JSON.stringify(plain(a)) === JSON.stringify(plain(b));

const plain = ({ kind, title, legend, data }: ChartDraft) => [kind, title, legend, data];
