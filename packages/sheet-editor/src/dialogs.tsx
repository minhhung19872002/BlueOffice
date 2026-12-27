/**
 * BlueSheet dialogs and popovers: AutoFilter menu, charts, find/replace, go to, paste special,
 * messages and a generic anchored menu. Every action goes through
 * the engine command bridge (`SheetHost.exec`).
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  ChartInfo,
  ChartMapOptions,
  ChartTemplate,
  SheetCommand,
  SheetHost,
  SheetRange,
} from '@blueoffice/platform';
import { ChartTemplateList, Dialog, deleteChartTemplate, loadChartTemplates } from '@blueoffice/ui';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useCellPreview } from './cellPreview';
import { layoutTexts } from './chartStyles';
import { MapChartOptions, mapOptionsOf } from './mapChart';
import styles from './SheetEditor.module.css';

interface Common {
  host: SheetHost;
  sheet: number;
  onClose: () => void;
  /** Called after the workbook changed. */
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
}

function Buttons({
  onCancel,
  onOk,
  okLabel,
  okId,
}: {
  onCancel: () => void;
  onOk: () => void;
  okLabel?: string;
  okId?: string;
}) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.btn} onClick={onCancel}>
        {t('sheetEditor.dlg.cancel')}
      </button>
      <button type="button" className={styles.btnPrimary} data-testid={okId} onClick={onOk}>
        {okLabel ?? t('sheetEditor.dlg.ok')}
      </button>
    </>
  );
}

// ----------------------------------------------------------------- menu popover

export interface MenuItem {
  id: string;
  label: string;
  /** Swatch / preview drawn before the label. */
  preview?: ReactNode;
  /** What the grid shows while the entry is pointed at. */
  live?: SheetCommand;
}

/** A small menu anchored at a screen point; closes on outside click / Escape. */
export function Popover({
  x,
  y,
  onClose,
  children,
  testId,
  dialog,
}: {
  x: number;
  y: number;
  onClose: () => void;
  children: ReactNode;
  testId?: string;
  /** Name of a panel with fields; without it the popover is a menu. */
  dialog?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const down = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', down);
    window.addEventListener('keydown', key);
    return () => {
      window.removeEventListener('mousedown', down);
      window.removeEventListener('keydown', key);
    };
  }, [onClose]);
  return (
    <div
      ref={ref}
      className={styles.popover}
      style={{ left: Math.max(4, x), top: Math.max(4, y) }}
      data-testid={testId}
      role={dialog ? 'dialog' : 'menu'}
      aria-label={dialog}
    >
      {children}
    </div>
  );
}

export function Menu({
  x,
  y,
  items,
  onPick,
  onClose,
  testId,
}: {
  x: number;
  y: number;
  items: MenuItem[];
  onPick: (id: string) => void;
  onClose: () => void;
  testId?: string;
}) {
  const live = useCellPreview();
  return (
    <Popover x={x} y={y} onClose={onClose} testId={testId}>
      {items.map((i) => (
        <button
          key={i.id}
          type="button"
          role="menuitem"
          className={styles.menuItem}
          data-menu={i.id}
          {...live(i.live)}
          onClick={() => {
            onPick(i.id);
            onClose();
          }}
        >
          {i.preview}
          <span>{i.label}</span>
        </button>
      ))}
    </Popover>
  );
}

// ----------------------------------------------------------------- charts

export const CHART_TYPES = [
  'column',
  'stackedColumn',
  'percentColumn',
  'bar',
  'stackedBar',
  'percentBar',
  'line',
  'stackedLine',
  'percentLine',
  'area',
  'stackedArea',
  'percentArea',
  'pie',
  'explodedPie',
  'doughnut',
  'pieOfPie',
  'barOfPie',
  'scatter',
  'bubble',
  'radar',
  'radarMarker',
  'radarFilled',
  'stock',
  'stockUpDown',
  'stockVolume',
  'stockVolumeUpDown',
  'surface',
  'surfaceWireframe',
  'waterfall',
  'treemap',
  'sunburst',
  'histogram',
  'pareto',
  'boxWhisker',
  'funnel',
  'regionMap',
  'column3D',
  'clusteredColumn3D',
  'stackedColumn3D',
  'percentColumn3D',
  'cylinder3D',
  'cone3D',
  'pyramid3D',
  'bar3D',
  'stackedBar3D',
  'percentBar3D',
  'line3D',
  'area3D',
  'stackedArea3D',
  'percentArea3D',
  'pie3D',
  'explodedPie3D',
  'surface3D',
  'surfaceWireframe3D',
  'combo',
];

export function ChartDialog({
  host,
  sheet,
  index,
  onClose,
  onDone,
  fail,
}: Common & { index: number | null }) {
  const { t } = useTranslation();
  const [charts, setCharts] = useState<ChartInfo[]>([]);
  const [sel, setSel] = useState(index ?? 0);
  const [kind, setKind] = useState('column');
  const [title, setTitle] = useState('');
  const [legend, setLegend] = useState('r');
  const [xTitle, setXTitle] = useState('');
  const [yTitle, setYTitle] = useState('');
  // Region map options (CORE-CHART-006).
  const [mapOpts, setMapOpts] = useState<ChartMapOptions>(() => mapOptionsOf(null));
  // Saved chart templates (CORE-CHART-007): one may replace the type and formatting.
  const [templates, setTemplates] = useState(() => loadChartTemplates<ChartTemplate>());
  const [template, setTemplate] = useState<string | null>(null);

  const show = (c: ChartInfo | undefined) => {
    if (!c) return;
    setKind(c.kind);
    setTitle(c.title ?? '');
    setLegend(c.legend ?? 'none');
    setXTitle(c.xTitle ?? '');
    setYTitle(c.yTitle ?? '');
    setMapOpts(mapOptionsOf(c.map));
  };
  useEffect(() => {
    void host
      .exec<ChartInfo[]>({ cmd: 'charts', sheet })
      .then((list) => {
        setCharts(list);
        show(list[index ?? 0]);
      })
      .catch(fail);
    // Loaded once per dialog.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host, sheet, fail]);

  const ok = async () => {
    try {
      await host.exec({ cmd: 'editChart', sheet, index: sel, kind, title, legend, xTitle, yTitle });
      if (kind === 'regionMap')
        await host.exec({ cmd: 'setChartMap', sheet, index: sel, ...mapOpts });
      const chosen = templates.find((x) => x.name === template);
      if (chosen) {
        await host.exec({
          cmd: 'chartDesign',
          sheet,
          index: sel,
          template: chosen,
          texts: layoutTexts(t),
        });
      }
      await onDone();
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetEditor.chart.editTitle')}
      testId="chart-dialog"
      footer={<Buttons onCancel={onClose} onOk={() => void ok()} okId="chart-ok" />}
    >
      {charts.length === 0 ? (
        <p className={styles.hint}>{t('sheetEditor.chart.none')}</p>
      ) : (
        <div className={styles.form}>
          <label>
            {t('sheetEditor.chart.which')}
            <select
              value={sel}
              onChange={(e) => {
                setSel(Number(e.target.value));
                show(charts[Number(e.target.value)]);
              }}
            >
              {charts.map((c) => (
                <option key={c.index} value={c.index}>
                  {c.title || t('sheetEditor.chart.untitled', { n: c.index + 1 })}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t('sheetEditor.chart.type')}
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              {CHART_TYPES.map((k) => (
                <option key={k} value={k}>
                  {t(`sheetEditor.chart.types.${k}`)}
                </option>
              ))}
            </select>
          </label>
          <ChartTemplateList
            templates={templates}
            value={template}
            onChange={setTemplate}
            onDelete={(name) => {
              setTemplates(deleteChartTemplate<ChartTemplate>(name));
              if (template === name) setTemplate(null);
            }}
            labels={{
              title: t('chartDesign.templates'),
              none: t('chartDesign.noTemplates'),
              noTemplate: t('chartDesign.noTemplate'),
              remove: t('chartDesign.removeTemplate'),
            }}
          />
          <label>
            {t('sheetEditor.chart.chartTitle')}
            <input
              data-testid="chart-title"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
          </label>
          <label>
            {t('sheetEditor.chart.legend')}
            <select
              data-testid="chart-legend"
              value={legend}
              onChange={(e) => setLegend(e.target.value)}
            >
              {['none', 'r', 'b', 't', 'l'].map((l) => (
                <option key={l} value={l}>
                  {t(`sheetEditor.chart.legendPos.${l}`)}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t('sheetEditor.chart.xTitle')}
            <input value={xTitle} onChange={(e) => setXTitle(e.target.value)} />
          </label>
          <label>
            {t('sheetEditor.chart.yTitle')}
            <input value={yTitle} onChange={(e) => setYTitle(e.target.value)} />
          </label>
          {kind === 'regionMap' && (
            <MapChartOptions
              value={mapOpts}
              info={charts.find((c) => c.index === sel)?.map}
              onChange={setMapOpts}
            />
          )}
        </div>
      )}
    </Dialog>
  );
}

// ----------------------------------------------------------------- go to

export function GoToDialog({
  host,
  sheet,
  onClose,
  fail,
  onGo,
  onSpecial,
}: Omit<Common, 'onDone'> & {
  onGo: (sheet: number, r: SheetRange) => void;
  onSpecial: () => void;
}) {
  const { t } = useTranslation();
  const [names, setNames] = useState<{ name: string; ref: string }[]>([]);
  const [text, setText] = useState('');
  const [error, setError] = useState('');
  useEffect(() => {
    void host.exec<{ name: string; ref: string }[]>({ cmd: 'names' }).then(setNames).catch(fail);
  }, [host, fail]);
  const go = async (ref: string) => {
    try {
      const r = await host.exec<{ sheet: number; range: SheetRange } | null>({
        cmd: 'resolve',
        sheet,
        text: ref,
      });
      if (!r) {
        setError(t('sheetEditor.goto.invalid'));
        return;
      }
      onGo(r.sheet, r.range);
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetEditor.goto.title')}
      testId="goto-dialog"
      footer={
        <>
          <button
            type="button"
            className={styles.btn}
            data-testid="goto-special-open"
            onClick={onSpecial}
          >
            {t('sheetDlg.special.open')}
          </button>
          <Buttons onCancel={onClose} onOk={() => void go(text)} okId="goto-ok" />
        </>
      }
    >
      <div className={styles.valueList}>
        {names.map((n) => (
          <button
            key={n.name}
            type="button"
            className={styles.menuItem}
            onDoubleClick={() => void go(n.name)}
            onClick={() => setText(n.name)}
          >
            <span>{n.name}</span>
            <span className={styles.hint}>{n.ref}</span>
          </button>
        ))}
      </div>
      <label className={styles.form}>
        {t('sheetEditor.goto.reference')}
        <input
          autoFocus
          data-testid="goto-ref"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setError('');
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void go(text);
          }}
        />
      </label>
      {error && <p className={styles.error}>{error}</p>}
    </Dialog>
  );
}

// ----------------------------------------------------------------- message

export function MessageDialog({
  title,
  message,
  onClose,
}: {
  title: string;
  message: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      testId="message-dialog"
      footer={
        <button type="button" className={styles.btnPrimary} onClick={onClose}>
          {t('sheetEditor.dlg.ok')}
        </button>
      }
    >
      <p>{message}</p>
    </Dialog>
  );
}

// ----------------------------------------------------------------- goal seek

interface GoalSeekResult {
  found: boolean;
  input: number;
  result: number;
  iterations: number;
}

/** What-if analysis: find the input that makes a formula reach a value. */
export function GoalSeekDialog({
  host,
  sheet,
  onClose,
  onDone,
  target: initial,
}: Omit<Common, 'fail'> & { target: string }) {
  const { t } = useTranslation();
  const [target, setTarget] = useState(initial);
  const [goal, setGoal] = useState('');
  const [changing, setChanging] = useState('');
  const [result, setResult] = useState<GoalSeekResult | null>(null);
  const [error, setError] = useState('');
  const run = async (apply: boolean) => {
    const value = Number(goal.replace(',', '.'));
    if (goal.trim() === '' || !Number.isFinite(value)) {
      setError(t('sheetEditor.goalSeek.badGoal'));
      return;
    }
    try {
      const r = await host.exec<GoalSeekResult>({
        cmd: 'goalSeek',
        sheet,
        target,
        goal: value,
        changing,
        apply,
      });
      setError('');
      if (apply) {
        await onDone();
        onClose();
      } else {
        setResult(r);
      }
    } catch {
      setError(t('sheetEditor.goalSeek.invalid'));
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetEditor.goalSeek.title')}
      testId="goalseek-dialog"
      footer={
        result?.found ? (
          <Buttons
            onCancel={onClose}
            onOk={() => void run(true)}
            okLabel={t('sheetEditor.goalSeek.apply')}
            okId="goalseek-apply"
          />
        ) : (
          <Buttons
            onCancel={onClose}
            onOk={() => void run(false)}
            okLabel={t('sheetEditor.goalSeek.find')}
            okId="goalseek-find"
          />
        )
      }
    >
      <div className={styles.form}>
        <label>
          {t('sheetEditor.goalSeek.target')}
          <input
            data-testid="goalseek-target"
            value={target}
            onChange={(e) => {
              setTarget(e.target.value);
              setResult(null);
            }}
          />
        </label>
        <label>
          {t('sheetEditor.goalSeek.goal')}
          <input
            data-testid="goalseek-goal"
            inputMode="decimal"
            value={goal}
            onChange={(e) => {
              setGoal(e.target.value);
              setResult(null);
            }}
          />
        </label>
        <label>
          {t('sheetEditor.goalSeek.changing')}
          <input
            data-testid="goalseek-changing"
            value={changing}
            onChange={(e) => {
              setChanging(e.target.value);
              setResult(null);
            }}
          />
        </label>
        {error && <p role="alert">{error}</p>}
        {result && (
          <p data-testid="goalseek-result" role="status">
            {result.found
              ? t('sheetEditor.goalSeek.found', {
                  input: Number(result.input.toPrecision(10)),
                  result: Number(result.result.toPrecision(10)),
                })
              : t('sheetEditor.goalSeek.notFound', {
                  result: Number(result.result.toPrecision(10)),
                })}
          </p>
        )}
      </div>
    </Dialog>
  );
}

// ----------------------------------------------------------------- data table

/** What-if data table over the selection: input cells for the top row and/or left column. */
export function DataTableDialog({
  host,
  sheet,
  onClose,
  onDone,
  range,
}: Omit<Common, 'fail'> & { range: SheetRange }) {
  const { t } = useTranslation();
  const [rowInput, setRowInput] = useState('');
  const [colInput, setColInput] = useState('');
  const [error, setError] = useState('');
  const ok = async () => {
    try {
      await host.exec({
        cmd: 'dataTable',
        sheet,
        range,
        rowInput: rowInput.trim() || null,
        colInput: colInput.trim() || null,
      });
      await onDone();
      onClose();
    } catch {
      setError(t('sheetEditor.dataTable.invalid'));
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetEditor.dataTable.title')}
      testId="datatable-dialog"
      footer={<Buttons onCancel={onClose} onOk={() => void ok()} okId="datatable-ok" />}
    >
      <div className={styles.form}>
        <label>
          {t('sheetEditor.dataTable.rowInput')}
          <input
            data-testid="datatable-row"
            value={rowInput}
            onChange={(e) => setRowInput(e.target.value)}
          />
        </label>
        <label>
          {t('sheetEditor.dataTable.colInput')}
          <input
            data-testid="datatable-col"
            value={colInput}
            onChange={(e) => setColInput(e.target.value)}
          />
        </label>
        {error && <p role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

// ----------------------------------------------------------------- solver

export { SolverDialog } from './solver';
