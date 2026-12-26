/**
 * Get & Transform data (SHEET-PQ-001): the settings of the steps described by a list of
 * fields (fill, pivot, text and date parts, merged columns, …), so a new step needs only its
 * entry in {@link MORE_STEPS} and its texts.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { QueryStep, QueryStepOp } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './SheetEditor.module.css';
import q from './queries.module.css';

type Values = Record<string, unknown>;

interface Field {
  key: string;
  /** What the control picks: columns, one column, text, a number, one of `options`, yes/no. */
  kind: 'columns' | 'column' | 'text' | 'number' | 'choice' | 'flag';
  /** Texts `sheetQuery.more.<label>` (default: the key). */
  label?: string;
  options?: readonly string[];
  /** First value of a new step. */
  start?: string | number;
  min?: number;
  /** The step needs a value here. */
  required?: boolean;
  /** Shown (and stored) only when this holds. */
  when?: (v: Values) => boolean;
}

const how =
  (...names: string[]) =>
  (v: Values) =>
    names.includes(String(v.how));

/** The steps this form edits; an empty list: no settings. */
export const MORE_STEPS: Partial<Record<QueryStepOp, readonly Field[]>> = {
  fill: [
    { key: 'columns', kind: 'columns', required: true },
    { key: 'up', kind: 'flag' },
  ],
  pivot: [
    { key: 'column', kind: 'column', label: 'pivotNames' },
    { key: 'value', kind: 'column', label: 'pivotValues' },
    {
      key: 'aggregate',
      kind: 'choice',
      options: ['sum', 'count', 'countDistinct', 'average', 'median', 'min', 'max'],
      start: 'sum',
    },
  ],
  transformText: [
    { key: 'columns', kind: 'columns', required: true },
    {
      key: 'how',
      kind: 'choice',
      label: 'textChange',
      options: ['trim', 'clean', 'upper', 'lower', 'proper'],
      start: 'trim',
    },
  ],
  extractText: [
    { key: 'column', kind: 'column' },
    {
      key: 'how',
      kind: 'choice',
      label: 'textPart',
      options: ['first', 'last', 'range', 'before', 'after', 'afterLast', 'length'],
      start: 'first',
    },
    { key: 'start', kind: 'number', start: 1, min: 1, when: how('range') },
    { key: 'count', kind: 'number', start: 1, min: 1, when: how('first', 'last', 'range') },
    {
      key: 'delimiter',
      kind: 'text',
      start: ',',
      required: true,
      when: how('before', 'after', 'afterLast'),
    },
    { key: 'name', kind: 'text', label: 'optionalName' },
  ],
  mergeColumns: [
    { key: 'columns', kind: 'columns', required: true },
    { key: 'separator', kind: 'text', start: ' ' },
    { key: 'name', kind: 'text', required: true },
  ],
  duplicateColumn: [
    { key: 'column', kind: 'column' },
    { key: 'name', kind: 'text', required: true },
  ],
  indexColumn: [
    { key: 'name', kind: 'text', required: true },
    { key: 'start', kind: 'number', label: 'firstNumber', start: 1 },
    { key: 'step', kind: 'number', start: 1 },
  ],
  round: [
    { key: 'columns', kind: 'columns', required: true },
    { key: 'digits', kind: 'number', start: 0, min: -15 },
  ],
  datePart: [
    { key: 'column', kind: 'column' },
    {
      key: 'part',
      kind: 'choice',
      label: 'datePart',
      options: ['year', 'quarter', 'month', 'day', 'weekday', 'date', 'monthStart', 'time'],
      start: 'year',
    },
    { key: 'name', kind: 'text', label: 'optionalName' },
  ],
  removeErrors: [{ key: 'columns', kind: 'columns' }],
  replaceErrors: [
    { key: 'columns', kind: 'columns' },
    { key: 'value', kind: 'text' },
  ],
  keepBottom: [{ key: 'count', kind: 'number', start: 10, min: 0 }],
  removeBottom: [{ key: 'count', kind: 'number', start: 1, min: 0 }],
  reverseRows: [],
  transpose: [],
};

/** Texts of the options of a choice. */
const optionKey = (f: Field, o: string) =>
  f.key === 'aggregate' ? `sheetQuery.aggregates.${o}` : `sheetQuery.more.${f.label}s.${o}`;

/** Parameters of `sheetQuery.stepText.<op>`: every setting as text. */
export function moreStepParams(
  step: QueryStep,
  t: (key: string) => string,
): Record<string, string | number> {
  const v = step as unknown as Values;
  const out: Record<string, string | number> = {};
  for (const f of MORE_STEPS[step.op] ?? []) {
    const x = v[f.key];
    if (f.kind === 'columns') {
      out[f.key] = Array.isArray(x) && x.length > 0 ? x.join(', ') : t('sheetQuery.allColumns');
    } else if (f.kind === 'choice') {
      out[f.key] = t(optionKey(f, String(x ?? f.start ?? '')));
    } else if (f.kind === 'flag') {
      out[f.key] = t(`sheetQuery.more.${f.key}.${x ? 'yes' : 'no'}`);
    } else {
      out[f.key] = typeof x === 'number' ? x : String(x ?? '');
    }
  }
  return out;
}

/** Settings of one of {@link MORE_STEPS} (new or edited). */
export function MoreStepForm({
  op,
  initial,
  column,
  columns,
  onClose,
  onOk,
}: {
  op: QueryStepOp;
  initial?: QueryStep | undefined;
  column?: string | undefined;
  columns: string[];
  onClose: () => void;
  onOk: (step: QueryStep) => void;
}) {
  const { t } = useTranslation();
  const fields = MORE_STEPS[op] ?? [];
  const [values, setValues] = useState<Values>(() => {
    const was = (initial ?? {}) as unknown as Values;
    const out: Values = {};
    for (const f of fields) {
      const first =
        f.kind === 'columns'
          ? column
            ? [column]
            : []
          : f.kind === 'column'
            ? f.key === 'value'
              ? (columns.find((c) => c !== (column ?? columns[0])) ?? '')
              : (column ?? columns[0] ?? '')
            : f.kind === 'flag'
              ? false
              : (f.start ?? '');
      out[f.key] = was[f.key] ?? (initial && f.kind === 'text' ? '' : first);
    }
    return out;
  });
  const [error, setError] = useState('');
  const set = (key: string, v: unknown) => setValues((old) => ({ ...old, [key]: v }));
  const label = (f: Field) =>
    f.kind === 'columns' || f.kind === 'column'
      ? t(f.label ? `sheetQuery.more.${f.label}` : 'sheetQuery.form.column')
      : f.kind === 'flag'
        ? t(`sheetQuery.more.${f.key}.label`)
        : t(`sheetQuery.more.${f.label ?? f.key}`);

  const ok = () => {
    const step: Values = { op };
    for (const f of fields) {
      if (f.when && !f.when(values)) continue;
      const v = values[f.key];
      if (f.kind === 'columns') {
        const chosen = columns.filter((c) => (v as string[]).includes(c));
        if (f.required && chosen.length === 0) {
          setError(t('sheetQuery.form.pickColumns'));
          return;
        }
        step[f.key] = chosen;
      } else if (f.kind === 'number') {
        const n = Number(v);
        if (!Number.isInteger(n) || (f.min !== undefined && n < f.min)) {
          setError(t('sheetQuery.more.wholeNumber'));
          return;
        }
        step[f.key] = n;
      } else {
        // Spaces count in a separator, not in a name.
        const text = typeof v === 'string' && f.key === 'name' ? v.trim() : v;
        if (f.required && text === '') {
          setError(
            t(
              f.key === 'name'
                ? 'sheetQuery.form.nameRequired'
                : 'sheetQuery.form.delimiterRequired',
            ),
          );
          return;
        }
        step[f.key] = text;
      }
    }
    onOk(step as unknown as QueryStep);
  };

  const control = (f: Field) => {
    const id = `query-more-${f.key}`;
    switch (f.kind) {
      case 'columns': {
        const picked = values[f.key] as string[];
        return (
          <div key={f.key} role="group" aria-label={label(f)}>
            {!f.required && <span>{t('sheetQuery.more.noneIsAll')}</span>}
            <div className={q.checks} data-testid={id}>
              {columns.map((c) => (
                <label key={c} className={styles.check}>
                  <input
                    type="checkbox"
                    checked={picked.includes(c)}
                    onChange={(e) =>
                      set(f.key, e.target.checked ? [...picked, c] : picked.filter((x) => x !== c))
                    }
                  />
                  {c}
                </label>
              ))}
            </div>
          </div>
        );
      }
      case 'flag':
        return (
          <label key={f.key} className={styles.check}>
            <input
              type="checkbox"
              data-testid={id}
              checked={values[f.key] === true}
              onChange={(e) => set(f.key, e.target.checked)}
            />
            {label(f)}
          </label>
        );
      case 'column':
      case 'choice':
        return (
          <label key={f.key}>
            {label(f)}
            <select
              data-testid={id}
              value={String(values[f.key])}
              onChange={(e) => set(f.key, e.target.value)}
            >
              {(f.kind === 'column' ? columns : (f.options ?? [])).map((o) => (
                <option key={o} value={o}>
                  {f.kind === 'column' ? o : t(optionKey(f, o))}
                </option>
              ))}
            </select>
          </label>
        );
      default:
        return (
          <label key={f.key}>
            {label(f)}
            <input
              type={f.kind === 'number' ? 'number' : 'text'}
              min={f.min}
              data-testid={id}
              value={String(values[f.key])}
              onChange={(e) => set(f.key, e.target.value)}
            />
          </label>
        );
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(v) => !v && onClose()}
      title={t(`sheetQuery.steps.${op}`)}
      width={440}
      testId="query-form"
      footer={
        <>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="query-form-ok"
            onClick={ok}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        {fields.filter((f) => !f.when || f.when(values)).map(control)}
        {error && (
          <p className={q.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}
