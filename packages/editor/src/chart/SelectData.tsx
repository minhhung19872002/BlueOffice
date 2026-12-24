/**
 * Select Data: the range a chart plots, its series one by one and its category labels. Shared by
 * BlueSheet (cells of the workbook) and BlueSlide (cells of the chart's own workbook); the host
 * reads a range (`load`) and writes the choice (`apply`).
 */
import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './SelectData.module.css';

/** One series as `chartData` lists it. */
export interface ChartSeriesInfo {
  name: string | null;
  nameRef: string | null;
  valRef: string | null;
  catRef: string | null;
  /** The labels themselves. */
  categories?: string[];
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
  /** What the name's cell says, for the list; unknown once the name is edited. */
  label?: string;
  values: string;
  /** Category labels of its own, kept unless the shared ones change. */
  catRef: string | null;
}

export interface ChartDataDraft {
  range: string;
  byRow: boolean;
  series: SeriesDraft[];
  categories: string;
  /** The labels as the chart shows them. */
  labels: string[];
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
      ...(s.nameRef && s.name ? { label: s.name } : {}),
      values: asRef(s.valRef),
      catRef: s.catRef,
    })),
    categories: asRef(d.categories),
    labels: d.series[0]?.categories ?? [],
    custom: false,
  };
}

/** What to plot: one range, or the series and (when they were changed) the labels. */
export type ChartSourceChoice =
  | { range: string; byRow: boolean }
  | {
      series: { nameRef?: string; name?: string; valRef: string; catRef?: string }[];
      categories?: string;
    };

export function chartSourceOf(
  d: ChartDataDraft,
  /** Category labels when the dialog opened. */
  labels: string,
): ChartSourceChoice {
  if (!d.custom && d.range.trim()) return { range: d.range.trim(), byRow: d.byRow };
  return {
    series: d.series.map((s) => ({
      ...(s.name.startsWith('=') ? { nameRef: s.name.slice(1) } : { name: s.name }),
      valRef: s.values.replace(/^=/, ''),
      ...(s.catRef ? { catRef: s.catRef } : {}),
    })),
    ...(d.categories !== labels ? { categories: d.categories } : {}),
  };
}

export function SelectDataDialog({
  load,
  apply,
  onClose,
}: {
  /** The chart's data, or what it would plot over `range`; keep the function stable. */
  load: (range?: string, byRow?: boolean) => Promise<ChartDataInfo | null>;
  /** `false` = the host refused it. */
  apply: (choice: ChartSourceChoice) => Promise<boolean>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<ChartDataDraft | null>(null);
  const [labels, setLabels] = useState('');
  const [at, setAt] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    load()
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
  }, [load, t]);

  /** Series and labels of a range, by row or by column. */
  const plot = async (range: string, byRow?: boolean) => {
    if (!range.trim()) return;
    try {
      const d = await load(range.trim(), byRow);
      if (!d) {
        setError(t('chartSource.invalid'));
        return;
      }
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
    if (await apply(chartSourceOf(draft, labels))) onClose();
    else setError(t('chartSource.invalid'));
  };
  const current = draft?.series[at];
  // The labels the chart has; those of a range typed since are known with OK.
  const shown = draft && draft.categories === labels ? draft.labels : [];
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('chartSource.selectTitle')}
      testId="chart-select-data"
      width={680}
      footer={
        <>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
          <button type="button" data-testid="chart-data-ok" onClick={() => void ok()}>
            {t('slideEditor.ok')}
          </button>
        </>
      }
    >
      {draft && (
        <div className={styles.form}>
          <label className={styles.field}>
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
          <div className={styles.switch}>
            <button
              type="button"
              data-testid="chart-data-switch"
              disabled={!draft.range.trim()}
              onClick={() => void plot(draft.range, !draft.byRow)}
            >
              {t('sheetRibbon.cmd.chart.switchRowColumn')}
            </button>
          </div>
          <div className={styles.lists}>
            <fieldset className={styles.series}>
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
                    {s.label || s.name || t('chartSource.unnamed', { n: i + 1 })}
                  </option>
                ))}
              </select>
              <div className={styles.tools}>
                <button
                  type="button"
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
                  data-testid="chart-data-up"
                  disabled={at === 0}
                  onClick={() => move(-1)}
                >
                  {t('chartSource.up')}
                </button>
                <button
                  type="button"
                  data-testid="chart-data-down"
                  disabled={at >= draft.series.length - 1}
                  onClick={() => move(1)}
                >
                  {t('chartSource.down')}
                </button>
              </div>
              {current && (
                <>
                  <label className={styles.field}>
                    {t('chartSource.seriesName')}
                    <input
                      data-testid="chart-data-name"
                      value={current.name}
                      onChange={(e) => changeSeries({ name: e.target.value, label: '' })}
                    />
                  </label>
                  <label className={styles.field}>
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
            <fieldset className={styles.series}>
              <legend>{t('chartSource.categories')}</legend>
              <ol className={styles.labels} data-testid="chart-data-labels">
                {shown.map((c, i) => (
                  <li key={i}>{c}</li>
                ))}
              </ol>
              <label className={styles.field}>
                {t('chartSource.labelRange')}
                <input
                  data-testid="chart-data-categories"
                  value={draft.categories}
                  onChange={(e) => change({ categories: e.target.value })}
                />
              </label>
            </fieldset>
          </div>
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
