import { useTranslation } from '@blueoffice/i18n';
import type {
  ChartTemplate,
  SlideChartData,
  SlideChartKind,
  SlideComboKind,
  SlideComboSeries,
  SlideLegend,
} from '@blueoffice/platform';
import {
  ChartTemplateList,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogField,
  deleteChartTemplate,
  loadChartTemplates,
} from '@blueoffice/ui';
import { useEffect, useMemo, useState, type ClipboardEvent, type KeyboardEvent } from 'react';
import styles from './ChartDialog.module.css';
import { ChartKindIcon, RecentIcon, TemplatesIcon } from './ChartKindIcon';
import { COMBO_KINDS, comboPreset, newChartDraft } from './chartDraft';
import { recentCharts, rememberChart } from './recentCharts';

/** The kinds as the dialog lists them: a category and its kinds, its first one the default. */
export const CHART_GROUPS = [
  [
    'column',
    [
      'column',
      'stackedColumn',
      'percentColumn',
      'clusteredColumn3D',
      'stackedColumn3D',
      'percentColumn3D',
      'column3D',
    ],
  ],
  [
    'line',
    [
      'line',
      'stackedLine',
      'percentLine',
      'lineMarker',
      'stackedLineMarker',
      'percentLineMarker',
      'line3D',
    ],
  ],
  ['pie', ['pie', 'pie3D', 'pieOfPie', 'barOfPie', 'doughnut']],
  ['bar', ['bar', 'stackedBar', 'percentBar', 'bar3D', 'stackedBar3D', 'percentBar3D']],
  ['area', ['area', 'stackedArea', 'percentArea', 'area3D', 'stackedArea3D', 'percentArea3D']],
  [
    'scatter',
    [
      'scatter',
      'scatterSmoothMarker',
      'scatterSmooth',
      'scatterLinesMarker',
      'scatterLines',
      'bubble',
    ],
  ],
  ['stock', ['stock', 'stockUpDown', 'stockVolume', 'stockVolumeUpDown']],
  ['surface', ['surface3D', 'surfaceWireframe3D', 'surface']],
  ['radar', ['radar', 'radarMarker', 'radarFilled']],
  ['treemap', ['treemap']],
  ['sunburst', ['sunburst']],
  ['histogram', ['histogram', 'pareto']],
  ['boxWhisker', ['boxWhisker']],
  ['waterfall', ['waterfall']],
  ['funnel', ['funnel']],
  ['combo', ['combo', 'comboSecondary', 'comboAreaColumn', 'comboCustom']],
] as const satisfies readonly (readonly [string, readonly SlideChartKind[]])[];

type Group = (typeof CHART_GROUPS)[number][0];

/** Kinds of a group in a row of their own: other solids, slices pulled out. */
const MORE_KINDS: Partial<Record<Group, readonly SlideChartKind[]>> = {
  column: ['cylinder3D', 'cone3D', 'pyramid3D'],
  pie: ['explodedPie', 'explodedPie3D'],
};

export const CHART_KINDS: SlideChartKind[] = CHART_GROUPS.flatMap(([g, kinds]) => [
  ...kinds,
  ...(MORE_KINDS[g] ?? []),
]);

const groupOf = (kind: SlideChartKind) =>
  CHART_GROUPS.find(
    ([g, kinds]) =>
      (kinds as readonly SlideChartKind[]).includes(kind) || MORE_KINDS[g]?.includes(kind),
  ) ?? CHART_GROUPS[0];
/** What a series of a combination can be. */
const SERIES_KINDS: readonly SlideComboKind[] = [
  'column',
  'stackedColumn',
  'line',
  'lineMarker',
  'area',
  'stackedArea',
];
const LEGENDS: SlideLegend[] = ['none', 'r', 'b', 't', 'l'];
/** Largest grid cells can be pasted into. */
const MAX_ROWS = 1000;
const MAX_SERIES = 100;

/** What the chart windows start from and give back. */
export interface ChartDraft {
  kind: SlideChartKind;
  /** Types and axes of the series of a combination. */
  combo?: SlideComboSeries[] | null;
  title: string;
  legend: SlideLegend;
  data: SlideChartData;
  /** Saved chart template to format the chart with (CORE-CHART-007). */
  template?: ChartTemplate | null;
}

/** Grid cells as text (numbers in the UI locale are parsed back by {@link parseValue}). */
interface Grid {
  categories: string[];
  names: string[];
  /** `[row][series]`. */
  cells: string[][];
}

/** Number typed in the grid (`1.234,5` and `1234.5` both work); empty = no point. */
export function parseValue(s: string): number | null {
  const t = s.trim().replace(/\s/g, '');
  if (!t) return null;
  const normalized = /,\d*$/.test(t) ? t.replace(/\./g, '').replace(',', '.') : t.replace(/,/g, '');
  const n = Number(normalized);
  return Number.isFinite(n) ? n : null;
}

function toGrid(d: SlideChartData): Grid {
  return {
    categories: [...d.categories],
    names: d.series.map((s) => s.name),
    cells: d.categories.map((_, r) =>
      d.series.map((s) => {
        const v = s.values[r];
        return v === null || v === undefined ? '' : String(v);
      }),
    ),
  };
}

export function fromGrid(g: Grid): SlideChartData {
  return {
    categories: g.categories,
    series: g.names.map((name, j) => ({
      name,
      values: g.categories.map((_, r) => parseValue(g.cells[r]?.[j] ?? '')),
    })),
  };
}

export type ChartDialogMode = 'insert' | 'type' | 'edit';

export interface ChartDialogProps {
  open: boolean;
  /** Insert a new chart, change the type of the selected one, or edit its data. */
  mode: ChartDialogMode;
  initial: ChartDraft;
  onClose: () => void;
  onApply: (draft: ChartDraft) => void;
  /** Draws the chart a draft describes, as an SVG (engine `chartPreview`). */
  preview?: (draft: ChartDraft) => Promise<string | null>;
  /** The data window stays open beside the document, whose commands go on working. */
  modeless?: boolean;
  /** Gets how to read what the data window holds at the moment; `null` once it is gone. */
  onDraft?: (read: (() => ChartDraft) | null) => void;
}

/** The type and the axis of each series of a combination. */
function ComboSeriesTable({
  names,
  combo,
  onChange,
}: {
  names: string[];
  combo: SlideComboSeries[];
  onChange: (combo: SlideComboSeries[]) => void;
}) {
  const { t } = useTranslation();
  const set = (i: number, patch: Partial<SlideComboSeries>) =>
    onChange(combo.map((c, j) => (i === j ? { ...c, ...patch } : c)));
  const primary = combo.filter((c) => !c.secondary).length;
  return (
    <div className={styles.comboWrap}>
      <table className={styles.combo} data-testid="chart-combo">
        <caption>{t('slideEditor.comboHint')}</caption>
        <thead>
          <tr>
            <th scope="col">{t('slideEditor.comboSeriesName')}</th>
            <th scope="col">{t('slideEditor.comboType')}</th>
            <th scope="col">{t('slideEditor.comboSecondaryAxis')}</th>
          </tr>
        </thead>
        <tbody>
          {combo.map((c, i) => {
            const name = names[i] ?? '';
            return (
              <tr key={i}>
                <th scope="row">{name}</th>
                <td>
                  <select
                    aria-label={t('slideEditor.comboTypeOf', { name })}
                    data-testid={`chart-combo-kind-${i}`}
                    value={c.kind}
                    onChange={(e) => set(i, { kind: e.target.value as SlideComboKind })}
                  >
                    {SERIES_KINDS.map((k) => (
                      <option key={k} value={k}>
                        {t(`slideEditor.chartKinds.${k}`)}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  {/* One series at least stays on the primary axis. */}
                  <input
                    type="checkbox"
                    aria-label={t('slideEditor.comboSecondaryOf', { name })}
                    data-testid={`chart-combo-axis-${i}`}
                    checked={c.secondary}
                    disabled={!c.secondary && primary < 2}
                    onChange={(e) => set(i, { secondary: e.target.checked })}
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/** Which chart to insert: the kinds on the left, their variants on top, the chart itself below. */
function ChartTypeDialog({
  mode,
  initial,
  onClose,
  onApply,
  preview,
}: Omit<ChartDialogProps, 'open'>) {
  const { t } = useTranslation();
  const [kind, setKind] = useState(initial.kind);
  const [group, groupKinds] = groupOf(kind);
  const more = MORE_KINDS[group];
  const [templates, setTemplates] = useState(() => loadChartTemplates<ChartTemplate>());
  const [recent] = useState(() => recentCharts(CHART_KINDS));
  // The page: the kinds of a group, the ones used last or the templates (and the one picked there).
  const [page, setPage] = useState<'kinds' | 'recent' | 'templates'>('kinds');
  const [name, setName] = useState<string | null>(null);
  const template = (page === 'templates' && templates.find((x) => x.name === name)) || null;
  // The types of the series of a combination of one's own.
  const [own, setOwn] = useState<SlideComboSeries[] | null>(initial.combo ?? null);
  const draft = useMemo<ChartDraft>(() => {
    const shown = (template?.kind as SlideChartKind | undefined) ?? kind;
    const base = mode === 'insert' ? newChartDraft(t, shown) : { ...initial, kind: shown };
    const n = base.data.series.length;
    const combo =
      shown !== 'comboCustom'
        ? COMBO_KINDS.includes(shown)
          ? comboPreset(shown, n)
          : null
        : own?.length === n
          ? own
          : comboPreset(shown, n);
    return { ...base, combo, template };
  }, [initial, kind, mode, own, t, template]);
  const pick = (k: SlideChartKind) => {
    // A combination of one's own starts from the one shown.
    if (k === 'comboCustom' && draft.combo) setOwn(draft.combo);
    setKind(k);
  };

  const [svg, setSvg] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    preview?.(draft).then(
      (s) => live && setSvg(s),
      () => live && setSvg(null),
    );
    return () => {
      live = false;
    };
  }, [draft, preview]);

  // Nothing is chosen on an empty page of recent charts.
  const nothing = page === 'recent' && !recent.includes(kind);
  const apply = () => {
    if (nothing) return;
    if (!template) rememberChart(draft.kind, CHART_KINDS);
    onApply(draft);
  };
  const kindName = t(`slideEditor.chartKinds.${draft.kind}`);
  const title = mode === 'insert' ? t('slideEditor.insertChart') : t('slideObject.changeType');
  const tiles = (kinds: readonly SlideChartKind[], label: string, testId?: string) => (
    <div
      className={styles.kinds}
      role="radiogroup"
      aria-label={label}
      data-testid={testId}
      data-value={testId && kind}
    >
      {kinds.map((k) => (
        <label
          key={k}
          data-on={k === kind || undefined}
          title={t(`slideEditor.chartKinds.${k}`)}
          onDoubleClick={apply}
        >
          <input
            type="radio"
            name="chart-kind"
            data-testid={`chart-kind-${k}`}
            aria-label={t(`slideEditor.chartKinds.${k}`)}
            checked={k === kind}
            onChange={() => pick(k)}
          />
          <ChartKindIcon kind={k} />
        </label>
      ))}
    </div>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      width={760}
      testId="chart-dialog"
      footer={
        <DialogButtons
          onOk={apply}
          onCancel={onClose}
          testId="chart-ok"
          okDisabled={nothing}
          ok={t('slideEditor.ok')}
          cancel={t('slideEditor.cancel')}
        />
      }
    >
      <div className={styles.types}>
        <div className={styles.groups} role="radiogroup" aria-label={t('slideEditor.chartType')}>
          <label data-on={page === 'recent' || undefined}>
            <input
              type="radio"
              name="chart-group"
              data-testid="chart-group-recent"
              checked={page === 'recent'}
              onChange={() => {
                setPage('recent');
                if (recent[0]) setKind(recent[0]);
              }}
            />
            <RecentIcon />
            {t('slideEditor.chartGroups.recent')}
          </label>
          <label data-on={page === 'templates' || undefined}>
            <input
              type="radio"
              name="chart-group"
              data-testid="chart-group-templates"
              checked={page === 'templates'}
              onChange={() => setPage('templates')}
            />
            <TemplatesIcon />
            {t('chartDesign.templatesPage')}
          </label>
          {CHART_GROUPS.map(([g, kinds]) => {
            const on = page === 'kinds' && g === group;
            return (
              <label key={g} data-on={on || undefined}>
                <input
                  type="radio"
                  name="chart-group"
                  data-testid={`chart-group-${g}`}
                  data-autofocus={on || undefined}
                  checked={on}
                  onChange={() => {
                    setPage('kinds');
                    setKind(kinds[0]);
                  }}
                />
                <ChartKindIcon kind={kinds[0]} width={24} />
                {t(`slideEditor.chartGroups.${g}`)}
              </label>
            );
          })}
        </div>
        <div className={styles.kindSide}>
          {page === 'templates' ? (
            <div className={styles.templates}>
              <ChartTemplateList
                templates={templates}
                value={name}
                onChange={setName}
                onDelete={(x) => {
                  setTemplates(deleteChartTemplate<ChartTemplate>(x));
                  if (name === x) setName(null);
                }}
                labels={{
                  title: t('chartDesign.templates'),
                  none: t('chartDesign.noTemplates'),
                  noTemplate: t('chartDesign.noTemplate'),
                  remove: t('chartDesign.removeTemplate'),
                }}
              />
            </div>
          ) : page === 'recent' ? (
            <>
              <p className={styles.hint}>
                {t(recent.length ? 'slideEditor.chartRecentHint' : 'slideEditor.chartRecentEmpty')}
              </p>
              {tiles(recent, t('slideEditor.chartGroups.recent'), 'chart-kind')}
            </>
          ) : (
            <>
              {tiles(groupKinds, t(`slideEditor.chartGroups.${group}`), 'chart-kind')}
              {more && (
                <details className={styles.more} open={more.includes(kind) || undefined}>
                  <summary data-testid="chart-more-kinds">
                    {t('slideEditor.chartMoreKinds')}
                  </summary>
                  {tiles(more, t('slideEditor.chartMoreKinds'))}
                </details>
              )}
            </>
          )}
          <h3 className={styles.kindName}>{!nothing && kindName}</h3>
          <div className={styles.preview} data-testid="chart-preview" onDoubleClick={apply}>
            {svg && !nothing && (
              <img
                src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`}
                alt={t('slideEditor.chartPreview', { kind: kindName })}
                draggable={false}
              />
            )}
          </div>
          {draft.combo && !template && !nothing && (
            <ComboSeriesTable
              names={draft.data.series.map((x) => x.name)}
              combo={draft.combo}
              onChange={(c) => {
                setOwn(c);
                setKind('comboCustom');
              }}
            />
          )}
        </div>
      </div>
    </Dialog>
  );
}

/** Column letters of a sheet: 0 → A. */
const letter = (i: number): string =>
  i < 26 ? String.fromCharCode(65 + i) : letter(Math.floor(i / 26) - 1) + letter(i % 26);

/** The data of a chart as cells of a sheet, with its title and the place of its legend. */
function ChartDataDialog({
  initial,
  onClose,
  onApply,
  modeless,
  onDraft,
}: Omit<ChartDialogProps, 'open'>) {
  const { t } = useTranslation();
  const [title, setTitle] = useState(initial.title);
  const [legend, setLegend] = useState(initial.legend);
  const [grid, setGrid] = useState<Grid>(() => toGrid(initial.data));
  const draft = (): ChartDraft => ({ ...initial, title, legend, data: fromGrid(grid) });
  useEffect(() => {
    onDraft?.(draft);
    return () => onDraft?.(null);
  });

  const update = (f: (g: Grid) => void) =>
    setGrid((g) => {
      const n: Grid = {
        categories: [...g.categories],
        names: [...g.names],
        cells: g.cells.map((r) => [...r]),
      };
      f(n);
      return n;
    });
  const pushRow = (g: Grid) => {
    g.categories.push(`${g.categories.length + 1}`);
    g.cells.push(g.names.map(() => ''));
  };
  const pushSeries = (g: Grid) => {
    g.names.push(t('slideEditor.chartSeries', { n: g.names.length + 1 }));
    for (const r of g.cells) r.push('');
  };
  const removeRow = (g: Grid) => {
    if (g.categories.length <= 1) return;
    g.categories.pop();
    g.cells.pop();
  };
  const removeSeries = (g: Grid) => {
    if (g.names.length <= 1) return;
    g.names.pop();
    for (const r of g.cells) r.pop();
  };
  /** Write the cell at sheet row `r`, column `c` (row 0: names, column 0: categories). */
  const write = (g: Grid, r: number, c: number, text: string) => {
    if (r === 0 && c === 0) return;
    if (r === 0) g.names[c - 1] = text;
    else if (c === 0) g.categories[r - 1] = text;
    else g.cells[r - 1]![c - 1] = text;
  };
  /** Cells copied from a sheet go in from the cell they are pasted on, the grid growing. */
  const paste = (e: ClipboardEvent, r: number, c: number) => {
    const text = e.clipboardData.getData('text/plain').replace(/\r?\n$/, '');
    if (!/[\t\n]/.test(text)) return;
    e.preventDefault();
    const rows = text.split(/\r?\n/).map((l) => l.split('\t'));
    const [height, width] = [r + rows.length, c + Math.max(...rows.map((x) => x.length))];
    if (height > MAX_ROWS || width > MAX_SERIES) return;
    update((g) => {
      while (g.categories.length < height - 1) pushRow(g);
      while (g.names.length < width - 1) pushSeries(g);
      rows.forEach((row, i) => row.forEach((v, j) => write(g, r + i, c + j, v)));
    });
  };
  /** Enter and the arrows go up and down the column, as in a sheet. */
  const move = (e: KeyboardEvent<HTMLInputElement>, r: number, c: number) => {
    if (e.nativeEvent.isComposing || e.ctrlKey || e.altKey) return;
    const up = e.key === 'ArrowUp' || (e.key === 'Enter' && e.shiftKey);
    if (!up && e.key !== 'ArrowDown' && e.key !== 'Enter') return;
    e.preventDefault();
    e.stopPropagation();
    const to = e.currentTarget
      .closest('table')
      ?.querySelector<HTMLInputElement>(`[data-cell="${up ? r - 1 : r + 1}-${c}"]`);
    to?.focus();
    to?.select();
  };
  const cell = (r: number, c: number, value: string, label: string, testId: string) => (
    <input
      aria-label={label}
      data-testid={testId}
      data-cell={`${r}-${c}`}
      data-autofocus={(r === 1 && c === 1) || undefined}
      type="text"
      inputMode={r > 0 && c > 0 ? 'decimal' : undefined}
      value={value}
      onChange={(e) => update((g) => write(g, r, c, e.target.value))}
      onKeyDown={(e) => move(e, r, c)}
      onPaste={(e) => paste(e, r, c)}
    />
  );

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideEditor.chartDataTitle')}
      width={640}
      testId="chart-data-dialog"
      modeless={modeless}
      footer={
        <DialogButtons
          onOk={() => onApply(draft())}
          onCancel={onClose}
          testId="chart-data-ok"
          ok={t('slideEditor.ok')}
          cancel={t('slideEditor.cancel')}
        />
      }
    >
      <div className={styles.chartForm}>
        <DialogField text={t('slideEditor.chartTitle')}>
          <input
            type="text"
            data-testid="chart-title"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
        </DialogField>
        <DialogField text={t('slideEditor.legend')}>
          <select
            data-testid="chart-legend"
            value={legend}
            onChange={(e) => setLegend(e.target.value as SlideLegend)}
          >
            {LEGENDS.map((l) => (
              <option key={l} value={l}>
                {t(`slideEditor.legends.${l}`)}
              </option>
            ))}
          </select>
        </DialogField>
      </div>
      <div className={styles.chartGridWrap}>
        <table className={styles.chartGrid} data-testid="chart-grid">
          <thead>
            <tr aria-hidden="true">
              <th />
              {['', ...grid.names].map((_, j) => (
                <th key={j}>{letter(j)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            <tr>
              <th aria-hidden="true">1</th>
              <td />
              {grid.names.map((n, j) => (
                <td key={j}>
                  {cell(
                    0,
                    j + 1,
                    n,
                    t('slideEditor.chartSeriesName', { n: j + 1 }),
                    `chart-name-${j}`,
                  )}
                </td>
              ))}
            </tr>
            {grid.categories.map((c, r) => (
              <tr key={r}>
                <th aria-hidden="true">{r + 2}</th>
                <td>
                  {cell(
                    r + 1,
                    0,
                    c,
                    t('slideEditor.chartCategoryN', { n: r + 1 }),
                    `chart-cat-${r}`,
                  )}
                </td>
                {grid.names.map((_, j) => (
                  <td key={j} data-number>
                    {cell(
                      r + 1,
                      j + 1,
                      grid.cells[r]?.[j] ?? '',
                      t('slideEditor.chartValue', { row: r + 1, col: j + 1 }),
                      `chart-cell-${r}-${j}`,
                    )}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className={styles.chartGridButtons}>
        <DialogButton
          text={t('slideEditor.chartAddRow')}
          testId="chart-add-row"
          onClick={() => update(pushRow)}
        />
        <DialogButton
          text={t('slideEditor.chartRemoveRow')}
          disabled={grid.categories.length <= 1}
          onClick={() => update(removeRow)}
        />
        <DialogButton
          text={t('slideEditor.chartAddSeries')}
          testId="chart-add-series"
          onClick={() => update(pushSeries)}
        />
        <DialogButton
          text={t('slideEditor.chartRemoveSeries')}
          disabled={grid.names.length <= 1}
          onClick={() => update(removeSeries)}
        />
      </div>
    </Dialog>
  );
}

/**
 * The chart windows: which chart to insert or change to (its data is edited once it is there), and
 * the data of a chart. Mounted for each use (fields start from `initial`).
 */
export function ChartDialog({ open, ...rest }: ChartDialogProps) {
  if (!open) return null;
  return rest.mode === 'edit' ? <ChartDataDialog {...rest} /> : <ChartTypeDialog {...rest} />;
}
