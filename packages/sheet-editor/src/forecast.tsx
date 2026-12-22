/**
 * Data ▸ Forecast Sheet: a timeline and its values become a new sheet with the forecast, its
 * confidence bounds and a chart (`forecastInfo`, `forecastSheet`; FORECAST.ETS family).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { ForecastInfo, ForecastOptions } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './SheetEditor.module.css';

const DAY = 86_400_000;
/** Day 0 of the two date systems (ECMA-376 Part 1, §18.17.4.1). */
const epoch = (date1904: boolean) => (date1904 ? Date.UTC(1904, 0, 1) : Date.UTC(1899, 11, 30));

/** A time of the timeline as the text of its box (`yyyy-mm-dd` for dates). */
export function timeText(v: number, dates: boolean, date1904: boolean): string {
  if (!dates) return String(v);
  return new Date(epoch(date1904) + Math.floor(v) * DAY).toISOString().slice(0, 10);
}

export function timeValue(text: string, dates: boolean, date1904: boolean): number | null {
  if (text.trim() === '') return null;
  const n = dates
    ? (Date.parse(`${text}T00:00:00Z`) - epoch(date1904)) / DAY
    : Number(text.replace(',', '.'));
  return Number.isFinite(n) ? n : null;
}

/** AGGREGATE numbers of the duplicate handling, in menu order. */
const AGGREGATIONS = [1, 2, 3, 4, 5, 6, 7];

export function ForecastDialog({
  info,
  onApply,
  onClose,
}: {
  info: ForecastInfo;
  onApply: (o: ForecastOptions) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { dates, date1904 } = info;
  const text = (v: number) => timeText(v, dates, date1904);
  const [columns, setColumns] = useState(false);
  const [end, setEnd] = useState(text(info.end));
  const [start, setStart] = useState(text(info.last));
  const [bounds, setBounds] = useState(true);
  const [level, setLevel] = useState('95');
  const [season, setSeason] = useState('');
  const [zeros, setZeros] = useState(false);
  const [aggregation, setAggregation] = useState(1);
  const [statistics, setStatistics] = useState(false);

  const endAt = timeValue(end, dates, date1904);
  const startAt = timeValue(start, dates, date1904);
  const confidence = Number(level);
  const seasonality = season === '' ? undefined : Number(season);
  const problem =
    startAt === null || startAt > info.last || startAt < info.first
      ? 'start'
      : endAt === null || endAt <= startAt
        ? 'end'
        : bounds && !(confidence > 0 && confidence < 100)
          ? 'level'
          : seasonality !== undefined && !(Number.isInteger(seasonality) && seasonality >= 1)
            ? 'season'
            : null;
  const apply = () => {
    if (problem || endAt === null || startAt === null) return;
    onApply({
      end: endAt,
      // Dates with a time of day: the untouched box stands for the exact last time.
      start: start === text(info.last) ? info.last : startAt,
      ...(bounds ? { confidence } : {}),
      ...(seasonality !== undefined ? { seasonality } : {}),
      zeros,
      aggregation,
      statistics,
      columns,
    });
  };
  const time = (id: string, value: string, set: (v: string) => void) => (
    <label>
      {t(`sheetForecast.${id}`)}
      <input
        data-testid={`forecast-${id}`}
        type={dates ? 'date' : 'text'}
        value={value}
        onChange={(e) => set(e.target.value)}
      />
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetForecast.title')}
      width={420}
      testId="forecast"
      footer={
        <>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="forecast-ok"
            disabled={problem !== null}
            onClick={apply}
          >
            {t('sheetForecast.create')}
          </button>
        </>
      }
    >
      <form
        className={styles.form}
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <p className={styles.hint}>
          {t('sheetForecast.source', {
            values: info.values ?? t('sheetForecast.values'),
            timeline: info.timeline ?? t('sheetForecast.timeline'),
            count: info.points,
          })}
        </p>
        <label>
          {t('sheetForecast.chart')}
          <select
            data-testid="forecast-chart"
            value={columns ? 'columns' : 'line'}
            onChange={(e) => setColumns(e.target.value === 'columns')}
          >
            <option value="line">{t('sheetForecast.line')}</option>
            <option value="columns">{t('sheetForecast.columns')}</option>
          </select>
        </label>
        {time('end', end, setEnd)}
        {time('start', start, setStart)}
        <label className={styles.check}>
          <input
            type="checkbox"
            data-testid="forecast-bounds"
            checked={bounds}
            onChange={(e) => setBounds(e.target.checked)}
          />
          {t('sheetForecast.bounds')}
        </label>
        <label>
          {t('sheetForecast.level')}
          <input
            data-testid="forecast-level"
            type="number"
            min={1}
            max={99.99}
            step="any"
            disabled={!bounds}
            value={level}
            onChange={(e) => setLevel(e.target.value)}
          />
        </label>
        <label>
          {t('sheetForecast.season')}
          <input
            data-testid="forecast-season"
            type="number"
            min={1}
            placeholder={t('sheetForecast.detected')}
            value={season}
            onChange={(e) => setSeason(e.target.value)}
          />
        </label>
        <label>
          {t('sheetForecast.missing')}
          <select
            data-testid="forecast-missing"
            value={zeros ? 'zeros' : 'interpolate'}
            onChange={(e) => setZeros(e.target.value === 'zeros')}
          >
            <option value="interpolate">{t('sheetForecast.interpolate')}</option>
            <option value="zeros">{t('sheetForecast.zeros')}</option>
          </select>
        </label>
        <label>
          {t('sheetForecast.duplicates')}
          <select
            data-testid="forecast-duplicates"
            value={aggregation}
            onChange={(e) => setAggregation(Number(e.target.value))}
          >
            {AGGREGATIONS.map((n) => (
              <option key={n} value={n}>
                {t(`sheetForecast.aggregation.${n}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.check}>
          <input
            type="checkbox"
            data-testid="forecast-statistics"
            checked={statistics}
            onChange={(e) => setStatistics(e.target.checked)}
          />
          {t('sheetForecast.statistics')}
        </label>
        {problem && (
          <p className={styles.error} role="alert">
            {t(`sheetForecast.problem.${problem}`)}
          </p>
        )}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
