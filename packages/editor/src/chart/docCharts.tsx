/**
 * Charts in BlueDoc (CORE-CHART-007 / CORE-CHART-004): Insert › Chart, the chart's data / type /
 * title / legend through the shared chart dialog, the shared Chart Design groups, quick type
 * changes and text wrapping (inline, square, tight, top and bottom, behind, in front). Every
 * action is a registry command; edits are `insertChart` / `setChart` engine commands through the
 * document controller (one undo step each, synced to collaborators like any edit).
 */
import type { useTranslation } from '@blueoffice/i18n';
import type {
  ChartDesignSpec,
  ChartElementsInfo,
  ChartElementsPatch,
  ChartGallery,
  DocChartInfo,
  DocChartWrap,
  EditCommand,
  EditResult,
  SlideChartKind,
} from '@blueoffice/platform';
import type { RibbonGroup, RibbonItem, RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import type { CommandRegistry } from '../commands';
import type { ChartDialogMode, ChartDraft } from './ChartDialog';
import { kindFields, newChartDraft } from './chartDraft';
import { chartDesignGroups, layoutTexts } from './chartDesign';
import { chartElementsGroup, registerChartElementCommands } from './chartElements';

type T = ReturnType<typeof useTranslation>['t'];

/** Quick chart type buttons of the Chart Design tab. */
export const DOC_CHART_TYPES: SlideChartKind[] = ['column', 'bar', 'line', 'area', 'pie'];

/** Text wrapping choices (mirrors `bo_engine::doc_chart::WRAPS`). */
export const DOC_CHART_WRAPS: DocChartWrap[] = [
  'inline',
  'square',
  'tight',
  'topAndBottom',
  'behind',
  'inFront',
];

/** The editor state the chart commands read. */
export interface ChartState {
  doc?: unknown;
  edit?: Pick<EditResult, 'format' | 'chart'> | null;
}

/** Dialog fields of an existing chart. */
export function chartDraftOf(c: DocChartInfo): ChartDraft {
  return {
    kind: c.kind === 'other' ? 'column' : c.kind,
    combo: c.combo,
    title: c.title ?? '',
    legend: c.legend ?? 'none',
    data: c.data,
    locked: c.locked,
  };
}

/** The engine command a dialog result applies (`insertChart` or `setChart`). */
export function chartCommand(mode: ChartDialogMode, d: ChartDraft, t: T): EditCommand {
  // A chosen chart template brings its type and formatting.
  const tpl = d.template ? { template: d.template, texts: layoutTexts(t) } : {};
  if (mode === 'type') return { cmd: 'setChart', ...kindFields(d), ...tpl };
  const data = d.locked ? {} : { data: d.data };
  const fields = { ...kindFields(d), title: d.title, ...data, ...tpl };
  // The engine places the legend of a new chart.
  if (mode === 'insert') return { cmd: 'insertChart', ...fields };
  return { cmd: 'setChart', legend: d.legend, ...fields };
}

export interface DocChartDeps {
  t: T;
  /** Runs an engine command through the document controller. */
  run: (c: EditCommand) => Promise<EditResult | null | undefined>;
  /** Opens the chart dialog. */
  open: (mode: ChartDialogMode, initial: ChartDraft) => void;
  /** The Format chart pane (CORE-CHART-005): shows or hides it. */
  pane?: { toggle: () => void };
}

/** Registers `insert.chart`, `chart.edit`, `chart.type.*` and `chart.wrap.*`. */
export function registerDocChartCommands<S extends ChartState>(
  r: CommandRegistry<S>,
  { t, run, open, pane }: DocChartDeps,
): void {
  const hasDoc = (s: S) => !!s.doc;
  const chart = (s: S) => hasDoc(s) && !!s.edit?.format.chart;
  // Add chart element choices (`chart.el.*`) and the Format chart pane (`chart.format`): each
  // choice is one `setChart` command with an `elements` patch.
  registerChartElementCommands<S>(
    (c) => r.register({ ...c, isEnabled: (s) => chart(s) && c.isEnabled(s) }),
    {
      t,
      info: (s) => s.edit?.chart?.elements,
      apply: (patch: ChartElementsPatch) => void run({ cmd: 'setChart', elements: patch }),
      openPane: () => pane?.toggle(),
    },
  );
  r.register({
    id: 'insert.chart',
    isEnabled: hasDoc,
    run: () => open('insert', newChartDraft(t)),
  });
  for (const [id, mode] of [
    ['chart.edit', 'edit'],
    ['chart.changeType', 'type'],
  ] as const) {
    r.register({
      id,
      isEnabled: chart,
      run: async () => {
        const c = (await run({ cmd: 'chartInfo' }))?.chart;
        if (c) open(mode, chartDraftOf(c));
      },
    });
  }
  for (const kind of DOC_CHART_TYPES) {
    r.register({
      id: `chart.type.${kind}`,
      isEnabled: chart,
      isChecked: (s) => s.edit?.chart?.kind === kind,
      run: () => void run({ cmd: 'setChart', kind }),
    });
  }
  for (const wrap of DOC_CHART_WRAPS) {
    r.register({
      id: `chart.wrap.${wrap}`,
      isEnabled: chart,
      isChecked: (s) => s.edit?.chart?.wrap === wrap,
      run: () => void run({ cmd: 'setChart', wrap }),
    });
  }
}

/** Gallery of the selected chart through the document command channel. */
export function docGalleryLoader(
  run: (c: EditCommand) => Promise<EditResult | null | undefined>,
): () => Promise<ChartGallery | null> {
  return async () =>
    (await run({ cmd: 'chartGallery', width: 100, height: 68 }))?.chartGallery ?? null;
}

/** A registry command as a ribbon item (the host's `item`). */
type ItemFn = (
  id: string,
  labelKey: string,
  icon: ReactNode,
  size?: 'large' | 'small',
) => RibbonItem;

/** The Chart Design contextual tab of the chart at the selection. */
export function docChartTabs({
  t,
  item,
  icons,
  shown,
  load,
  apply,
  onSaveTemplate,
  elements,
}: {
  t: T;
  item: ItemFn;
  icons: {
    edit: ReactNode;
    changeType: ReactNode;
    types: Record<string, ReactNode>;
    wrap: ReactNode;
  };
  shown: boolean;
  load: () => Promise<ChartGallery | null>;
  apply: (spec: ChartDesignSpec) => void;
  onSaveTemplate: () => void;
  /** The Add chart element menu and the Format chart pane button (CORE-CHART-005). */
  elements?: {
    info: ChartElementsInfo | null | undefined;
    /** Runs a registry command. */
    run: (id: string) => void;
    paneOpen: boolean;
  };
}): RibbonTab[] {
  if (!shown) return [];
  const groups: RibbonGroup[] = [
    {
      id: 'chartData',
      label: t('slideEditor.groupChartData'),
      items: [item('chart.edit', 'slideEditor.editChart', icons.edit)],
    },
    ...(elements ? [chartElementsGroup({ t, enabled: shown, ...elements })] : []),
    {
      id: 'chartType',
      label: t('slideEditor.chartType'),
      items: [
        item('chart.changeType', 'slideObject.changeType', icons.changeType),
        ...DOC_CHART_TYPES.map((k) =>
          item(`chart.type.${k}`, `slideEditor.chartKinds.${k}`, icons.types[k], 'small'),
        ),
      ],
    },
    ...chartDesignGroups({ t, load, apply, enabled: shown, onSaveTemplate }),
    {
      id: 'chartWrap',
      label: t('docChart.wrapGroup'),
      items: DOC_CHART_WRAPS.map((w) =>
        item(`chart.wrap.${w}`, `docChart.wrap.${w}`, icons.wrap, 'small'),
      ),
    },
  ];
  return [{ id: 'chart', context: 'chart', label: t('slideEditor.chartTab'), groups }];
}
