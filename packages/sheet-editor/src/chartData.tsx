/**
 * Chart Design › Data and Location: Select Data (chart data range, series, category labels)
 * and Move Chart, over the engine commands `chartData`, `setChartData` and `moveChartTo`.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './SheetEditor.module.css';
import cstyles from './chartData.module.css';

/** One series as `chartData` lists it. */
export interface ChartSeriesInfo {
  name: string | null;
  nameRef: string | null;
  valRef: string | null;
  catRef: string | null;
}

export interface ChartDataInfo {
  /** The one range the chart plots (`null`: its series come from several places). */
  range: string | null;
  byRow: boolean;
  series: ChartSeriesInfo[];
  categories: string | null;
}

/** A series being edited: its name is a reference (`=Sheet1!$B$1`) or a text. */
export interface SeriesDraft {
  name: string;
  values: string;
  /** Category labels of its own, kept unless the shared ones change. */
  catRef: string | null;
}

export interface ChartDataDraft {
  range: string;
  byRow: boolean;
  series: SeriesDraft[];
  categories: string;
  /** The series or the labels were edited one by one: they are written, not the range. */
  custom: boolean;
}

const asRef = (ref: string | null) => (ref ? `=${ref}` : '');

export function draftOf(d: ChartDataInfo): ChartDataDraft {
  return {
    range: asRef(d.range),
    byRow: d.byRow,
    series: d.series.map((s) => ({
      name: s.nameRef ? asRef(s.nameRef) : (s.name ?? ''),
      values: asRef(s.valRef),
      catRef: s.catRef,
    })),
    categories: asRef(d.categories),
    custom: false,
  };
}

/** The command that gives chart `index` the data of the draft. */
export function chartDataCommand(
  sheet: number,
  index: number,
  d: ChartDataDraft,
  /** Category labels when the dialog opened. */
  labels: string,
): SheetCommand {
  if (!d.custom && d.range.trim())
    return { cmd: 'setChartData', sheet, index, range: d.range.trim(), byRow: d.byRow };
  return {
    cmd: 'setChartData',
    sheet,
    index,
    series: d.series.map((s) => ({
      ...(s.name.startsWith('=') ? { nameRef: s.name.slice(1) } : { name: s.name }),
      valRef: s.values.replace(/^=/, ''),
      ...(s.catRef ? { catRef: s.catRef } : {}),
    })),
    ...(d.categories !== labels ? { categories: d.categories } : {}),
  };
}

function Buttons({
  onCancel,
  onOk,
  testId,
}: {
  onCancel: () => void;
  onOk: () => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.btn} onClick={onCancel}>
        {t('sheetEditor.dlg.cancel')}
      </button>
      <button type="button" className={styles.btnPrimary} data-testid={testId} onClick={onOk}>
        {t('sheetEditor.dlg.ok')}
      </button>
    </>
  );
}

export function SelectDataDialog({
  host,
  sheet,
  index,
  exec,
  onClose,
}: {
  host: SheetHost;
  sheet: number;
  index: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<ChartDataDraft | null>(null);
  const [labels, setLabels] = useState('');
  const [at, setAt] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    host
      .exec<ChartDataInfo>({ cmd: 'chartData', sheet, index })
      .then((d) => {
        if (!live || !d) return;
        const first = draftOf(d);
        setDraft(first);
        setLabels(first.categories);
      })
      .catch(() => live && setError(t('chartSource.invalid')));
    return () => {
      live = false;
    };
  }, [host, sheet, index, t]);

  /** Series and labels of a range, by row or by column. */
  const plot = async (range: string, byRow?: boolean) => {
    if (!range.trim()) return;
    try {
      const d = await host.exec<ChartDataInfo>({
        cmd: 'chartData',
        sheet,
        index,
        range: range.trim(),
        ...(byRow === undefined ? {} : { byRow }),
      });
      if (!d) return;
      setDraft(draftOf(d));
      setLabels(asRef(d.categories));
      setAt(0);
      setError(null);
    } catch {
      setError(t('chartSource.invalid'));
    }
  };
  const change = (patch: Partial<ChartDataDraft>) =>
    setDraft((d) => d && { ...d, ...patch, custom: true });
  const changeSeries = (patch: Partial<SeriesDraft>) =>
    draft && change({ series: draft.series.map((s, i) => (i === at ? { ...s, ...patch } : s)) });
  const move = (by: number) => {
    if (!draft) return;
    const series = [...draft.series];
    const [s] = series.splice(at, 1);
    if (!s) return;
    series.splice(at + by, 0, s);
    change({ series });
    setAt(at + by);
  };
  const ok = async () => {
    if (!draft) return;
    if (draft.custom && draft.series.some((s) => !s.values.replace(/^=/, '').trim())) {
      setError(t('chartSource.noValues'));
      return;
    }
    const done = await exec(chartDataCommand(sheet, index, draft, labels));
    if (done === null) setError(t('chartSource.invalid'));
    else onClose();
  };
  const current = draft?.series[at];
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('chartSource.selectTitle')}
      testId="chart-select-data"
      width={520}
      footer={<Buttons onCancel={onClose} onOk={() => void ok()} testId="chart-data-ok" />}
    >
      {draft && (
        <div className={styles.form}>
          <label>
            {t('chartSource.range')}
            <input
              data-testid="chart-data-range"
              value={draft.range}
              onChange={(e) => setDraft({ ...draft, range: e.target.value, custom: false })}
              onBlur={() => !draft.custom && void plot(draft.range, draft.byRow)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void plot(draft.range, draft.byRow);
              }}
            />
          </label>
          {!draft.range && <p className={styles.hint}>{t('chartSource.manyRanges')}</p>}
          <div>
            <button
              type="button"
              className={styles.btn}
              data-testid="chart-data-switch"
              disabled={!draft.range.trim()}
              onClick={() => void plot(draft.range, !draft.byRow)}
            >
              {t('sheetRibbon.cmd.chart.switchRowColumn')}
            </button>
          </div>
          <fieldset className={cstyles.series}>
            <legend>{t('chartSource.series')}</legend>
            <select
              size={5}
              aria-label={t('chartSource.series')}
              data-testid="chart-data-series"
              value={String(at)}
              onChange={(e) => setAt(Number(e.target.value))}
            >
              {draft.series.map((s, i) => (
                <option key={i} value={String(i)}>
                  {s.name || t('chartSource.unnamed', { n: i + 1 })}
                </option>
              ))}
            </select>
            <div className={cstyles.tools}>
              <button
                type="button"
                className={styles.btn}
                data-testid="chart-data-add"
                onClick={() => {
                  change({
                    series: [
                      ...draft.series,
                      { name: '', values: '', catRef: draft.series[0]?.catRef ?? null },
                    ],
                  });
                  setAt(draft.series.length);
                }}
              >
                {t('chartSource.add')}
              </button>
              <button
                type="button"
                className={styles.btn}
                data-testid="chart-data-remove"
                disabled={!current || draft.series.length < 2}
                onClick={() => {
                  change({ series: draft.series.filter((_, i) => i !== at) });
                  setAt(Math.max(0, at - 1));
                }}
              >
                {t('chartSource.remove')}
              </button>
              <button
                type="button"
                className={styles.btn}
                data-testid="chart-data-up"
                disabled={at === 0}
                onClick={() => move(-1)}
              >
                {t('chartSource.up')}
              </button>
              <button
                type="button"
                className={styles.btn}
                data-testid="chart-data-down"
                disabled={at >= draft.series.length - 1}
                onClick={() => move(1)}
              >
                {t('chartSource.down')}
              </button>
            </div>
            {current && (
              <>
                <label>
                  {t('chartSource.seriesName')}
                  <input
                    data-testid="chart-data-name"
                    value={current.name}
                    onChange={(e) => changeSeries({ name: e.target.value })}
                  />
                </label>
                <label>
                  {t('chartSource.seriesValues')}
                  <input
                    data-testid="chart-data-values"
                    value={current.values}
                    onChange={(e) => changeSeries({ values: e.target.value })}
                  />
                </label>
              </>
            )}
          </fieldset>
          <label>
            {t('chartSource.categories')}
            <input
              data-testid="chart-data-categories"
              value={draft.categories}
              onChange={(e) => change({ categories: e.target.value })}
            />
          </label>
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </Dialog>
  );
}

/** The first free name `<base>1`, `<base>2`, … among the sheets. */
export function freeSheetName(base: string, names: readonly string[]): string {
  const taken = new Set(names.map((n) => n.toLowerCase()));
  let n = 1;
  while (taken.has(`${base}${n}`.toLowerCase())) n += 1;
  return `${base}${n}`;
}

export function MoveChartDialog({
  sheets,
  sheet,
  index,
  exec,
  onMoved,
  onClose,
}: {
  /** The sheets of the workbook a chart can go to. */
  sheets: { index: number; name: string }[];
  sheet: number;
  index: number;
  exec: (cmd: SheetCommand) => Promise<{ sheet: number; index: number } | null>;
  onMoved: (to: { sheet: number; index: number }) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [own, setOwn] = useState(false);
  const [name, setName] = useState(() =>
    freeSheetName(
      t('chartSource.sheetName'),
      sheets.map((s) => s.name),
    ),
  );
  const [to, setTo] = useState(sheet);
  const [error, setError] = useState<string | null>(null);
  const ok = async () => {
    const done = await exec({
      cmd: 'moveChartTo',
      sheet,
      index,
      ...(own ? { newSheet: name.trim() } : { to }),
    });
    if (!done) {
      setError(t(own ? 'chartSource.badName' : 'chartSource.notMoved'));
      return;
    }
    onClose();
    onMoved(done);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('chartSource.moveTitle')}
      testId="chart-move"
      width={400}
      footer={<Buttons onCancel={onClose} onOk={() => void ok()} testId="chart-move-ok" />}
    >
      <fieldset className={cstyles.where}>
        <legend>{t('chartSource.where')}</legend>
        <label>
          <input
            type="radio"
            name="chart-move"
            data-testid="chart-move-new"
            checked={own}
            onChange={() => setOwn(true)}
          />
          {t('chartSource.newSheet')}
        </label>
        <input
          aria-label={t('chartSource.newSheet')}
          data-testid="chart-move-name"
          value={name}
          onFocus={() => setOwn(true)}
          onChange={(e) => setName(e.target.value)}
        />
        <label>
          <input
            type="radio"
            name="chart-move"
            data-testid="chart-move-in"
            checked={!own}
            onChange={() => setOwn(false)}
          />
          {t('chartSource.objectIn')}
        </label>
        <select
          aria-label={t('chartSource.objectIn')}
          data-testid="chart-move-sheet"
          value={String(to)}
          onFocus={() => setOwn(false)}
          onChange={(e) => setTo(Number(e.target.value))}
        >
          {sheets.map((s) => (
            <option key={s.index} value={String(s.index)}>
              {s.name}
            </option>
          ))}
        </select>
      </fieldset>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </Dialog>
  );
}
