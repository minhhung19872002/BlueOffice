import type { useTranslation } from '@blueoffice/i18n';
import type {
  ChartTemplate,
  EditCommand,
  SlideChartKind,
  SlideCommand,
  SlideComboSeries,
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

/** The preset combinations of the dialog. */
export const COMBO_KINDS: readonly SlideChartKind[] = [
  'combo',
  'comboSecondary',
  'comboAreaColumn',
  'comboCustom',
];

/** Types of the `n` series of a preset combination (`chart_kinds::preset`): the first half in one. */
export function comboPreset(kind: SlideChartKind, n: number): SlideComboSeries[] {
  const area = kind === 'comboAreaColumn';
  const half = Math.ceil(n / 2);
  return Array.from({ length: n }, (_, i) =>
    i < half
      ? { kind: area ? 'stackedArea' : 'column', secondary: false }
      : { kind: area ? 'column' : 'line', secondary: kind === 'comboSecondary' },
  );
}

/** The kind and, for a combination of one's own, the types of its series. */
export const kindFields = (d: ChartDraft): { kind: SlideChartKind; combo?: SlideComboSeries[] } =>
  d.kind === 'comboCustom' && d.combo ? { kind: d.kind, combo: d.combo } : { kind: d.kind };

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
  // Points have numbers across as well; bubbles take their sizes from a second column.
  if (kind.startsWith('scatter') || kind === 'bubble') {
    const name = t('slideEditor.chartYValues');
    const series = [{ name, values: [2.7, 3.2, 0.8] }];
    if (kind === 'bubble') series.push({ name: t('slideEditor.chartSize'), values: [10, 4, 8] });
    return { kind, title: name, legend: 'b', data: { categories: ['0.7', '1.8', '2.6'], series } };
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
    ...kindFields(d),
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

const plain = ({ kind, combo, title, legend, data }: ChartDraft) => [
  kind,
  combo ?? null,
  title,
  legend,
  data,
];

/** What of its data window `d` changes of the chart `was`; `null` = nothing. */
export function changedFields(
  d: ChartDraft,
  was: ChartDraft,
): Partial<Pick<ChartDraft, 'title' | 'legend' | 'data'>> | null {
  const out: Partial<Pick<ChartDraft, 'title' | 'legend' | 'data'>> = {};
  if (d.title !== was.title) out.title = d.title;
  if (d.legend !== was.legend) out.legend = d.legend;
  if (JSON.stringify(d.data) !== JSON.stringify(was.data)) out.data = d.data;
  return Object.keys(out).length > 0 ? out : null;
}
