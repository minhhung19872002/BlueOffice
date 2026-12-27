/**
 * Conditional formatting dialogs: the quick ones (a value or two and a format) and the one that
 * makes or changes a rule of any kind (ECMA-376 Part 1, §18.3.1.10 `cfRule`).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { CfRuleSpec, CfStyle, SheetHost, SheetRange, TextValue } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogCheck, DialogField } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import css from './cfDialogs.module.css';
import { CfFormatDialog, FormatPreview } from './cfFormat';
import { PERIODS, QUICK_FORMATS, QUICK_RULES, scaleRule, type QuickRule } from './cfPresets';
import {
  CfvoField,
  ColorField,
  DataBarEditor,
  defaultBarOptions,
  defaultIconOptions,
  iconCount,
  IconSetEditor,
} from './cfRules';
import { Notice } from './messageBox';
import { PickButton, useRangePick, type PickRange } from './rangePick';
import { rangeName } from './cfText';
import { hexOf } from './themeColor';

type Styled = Extract<CfRuleSpec, { style: CfStyle }>;

/** A box that takes a value, a formula or a cell. */
function ValueBox({
  value,
  onChange,
  name,
  testId,
  pick,
  autoFocus,
}: {
  value: string;
  onChange: (v: string) => void;
  name: string;
  testId: string;
  pick: (name: string, text: string, done: (text: string) => void) => void;
  autoFocus?: boolean;
}) {
  return (
    <>
      <input
        type="text"
        aria-label={name}
        data-testid={testId}
        data-autofocus={autoFocus || undefined}
        spellCheck={false}
        autoComplete="off"
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <PickButton name={name} onClick={() => pick(name, value, onChange)} />
    </>
  );
}

const isRank = (n: number, percent?: boolean) =>
  Number.isInteger(n) && n >= 1 && n <= (percent ? 100 : 1000);

/** What is missing in a rule, as a key of `sheetDlg.cf.problems`; `null`: it is complete. */
export function ruleProblem(s: CfRuleSpec): string | null {
  const blank = (v: string | null | undefined) => !v?.trim();
  switch (s.kind) {
    case 'cellIs':
      return blank(s.formula1) ||
        (s.operator.toLowerCase().includes('between') && blank(s.formula2))
        ? 'value'
        : null;
    case 'containsText':
      return blank(s.text) ? 'text' : null;
    case 'expression':
      return blank(s.formula) ? 'formula' : null;
    case 'top10':
      return isRank(s.rank, s.percent) ? null : s.percent ? 'percent' : 'rank';
    default:
      return null;
  }
}

/** Highlight Cells Rules and Top/Bottom Rules: the value and one of a few formats. */
export function CfQuickDialog({
  rule: id,
  host,
  sheet,
  ranges,
  active,
  pick,
  onClose,
  onRule,
}: {
  rule: QuickRule;
  host: SheetHost;
  sheet: number;
  ranges: SheetRange[];
  active: { row: number; col: number };
  pick?: PickRange;
  onClose: () => void;
  onRule: (rule: CfRuleSpec) => void;
}) {
  const { t } = useTranslation();
  const [spec, setSpec] = useState<CfRuleSpec>({ ...QUICK_RULES[id], style: {} } as CfRuleSpec);
  const [format, setFormat] = useState('redFillText');
  const [custom, setCustom] = useState<CfStyle>({});
  const [asking, setAsking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { picking, start } = useRangePick(pick);

  // A value to begin with: the middle of the numbers, or what the active cell shows.
  useEffect(() => {
    if (spec.kind !== 'cellIs' && spec.kind !== 'containsText') return;
    let live = true;
    const text = async () => {
      if (spec.kind === 'containsText' || spec.operator === 'equal')
        return (await host.cell(sheet, active.row, active.col)).display;
      const area = ranges.map(rangeName).join(',');
      const at = (formula: string) =>
        host.exec<TextValue | null>({ cmd: 'evaluateText', sheet, ...active, formula });
      const count = await at(`=COUNT(${area})`);
      if (!count?.ok || Number(count.value) < 1) return '';
      const mid = await at(`=(MIN(${area})+MAX(${area}))/2`);
      return mid?.ok && !mid.error ? (mid.value ?? '') : '';
    };
    text()
      .then((v) => {
        if (!live || !v) return;
        setSpec((s) =>
          s.kind === 'cellIs' && !s.formula1
            ? { ...s, formula1: v }
            : s.kind === 'containsText' && !s.text
              ? { ...s, text: v }
              : s,
        );
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
    // Once, for the cells it was opened with.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const pickInto = (name: string, text: string, done: (v: string) => void) =>
    void start(name, text, done);
  const style = format === 'custom' ? custom : (QUICK_FORMATS[format] ?? {});
  const ok = () => {
    const bad = ruleProblem(spec);
    if (bad) {
      setProblem(bad);
      return;
    }
    onRule({ ...spec, style } as CfRuleSpec);
  };
  const title = t(`sheetDlg.cf.quick.${id}`).replace(/…$/, '');
  if (picking) return null;
  return (
    <>
      <Dialog
        open
        dense
        width={460}
        title={title}
        testId="cf-quick"
        onOpenChange={(o) => !o && onClose()}
        footer={
          <DialogButtons
            testId="cf-quick-ok"
            onOk={ok}
            onCancel={onClose}
            ok={t('sheetDlg.ok')}
            cancel={t('sheetDlg.cancel')}
          />
        }
      >
        <div className={css.form}>
          <strong>{t(`sheetDlg.cf.ask.${id}`)}</strong>
          <div className={css.line}>
            {spec.kind === 'cellIs' && (
              <ValueBox
                autoFocus
                name={t('sheetEditor.cf.value')}
                testId="cf-quick-value"
                value={spec.formula1}
                onChange={(formula1) => setSpec({ ...spec, formula1 })}
                pick={pickInto}
              />
            )}
            {spec.kind === 'cellIs' && id === 'between' && (
              <>
                <span>{t('sheetDlg.cf.and')}</span>
                <ValueBox
                  name={t('sheetEditor.cf.value2')}
                  testId="cf-quick-value2"
                  value={spec.formula2 ?? ''}
                  onChange={(formula2) => setSpec({ ...spec, formula2 })}
                  pick={pickInto}
                />
              </>
            )}
            {spec.kind === 'containsText' && (
              <ValueBox
                autoFocus
                name={t('sheetEditor.cf.text')}
                testId="cf-quick-value"
                value={spec.text}
                onChange={(text) => setSpec({ ...spec, text })}
                pick={pickInto}
              />
            )}
            {spec.kind === 'timePeriod' && (
              <PeriodSelect
                value={spec.period}
                onChange={(period) => setSpec({ ...spec, period })}
              />
            )}
            {spec.kind === 'duplicateValues' && (
              <UniqueSelect
                value={spec.unique ?? false}
                onChange={(unique) => setSpec({ ...spec, unique })}
              />
            )}
            {spec.kind === 'top10' && (
              <>
                <input
                  type="number"
                  min={1}
                  max={spec.percent ? 100 : 1000}
                  aria-label={t('sheetEditor.cf.rank')}
                  data-testid="cf-quick-value"
                  data-autofocus
                  value={Number.isNaN(spec.rank) ? '' : spec.rank}
                  onChange={(e) => setSpec({ ...spec, rank: e.target.valueAsNumber })}
                />
                {spec.percent && <span>%</span>}
              </>
            )}
            <label className={css.line}>
              <span>{t('sheetDlg.cf.with')}</span>
              <select
                data-testid="cf-quick-format"
                value={format}
                onChange={(e) => {
                  setFormat(e.target.value);
                  if (e.target.value === 'custom') setAsking(true);
                }}
              >
                {[...Object.keys(QUICK_FORMATS), 'custom'].map((f) => (
                  <option key={f} value={f}>
                    {t(`sheetDlg.cf.formats.${f}`)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <FormatPreview style={style} />
        </div>
      </Dialog>
      {asking && (
        <CfFormatDialog
          value={custom}
          onClose={() => setAsking(false)}
          onOk={(s) => {
            setCustom(s);
            setAsking(false);
          }}
        />
      )}
      {problem && (
        <Notice
          title={title}
          testId="cf-problem"
          text={t(`sheetDlg.cf.problems.${problem}`)}
          onClose={() => setProblem(null)}
        />
      )}
    </>
  );
}

function PeriodSelect({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { t } = useTranslation();
  return (
    <select
      aria-label={t('sheetDlg.cf.period')}
      data-testid="cf-period"
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      {PERIODS.map((p) => (
        <option key={p} value={p}>
          {t(`sheetDlg.cf.periods.${p}`)}
        </option>
      ))}
    </select>
  );
}

function UniqueSelect({ value, onChange }: { value: boolean; onChange: (v: boolean) => void }) {
  const { t } = useTranslation();
  return (
    <select
      aria-label={t('sheetDlg.cf.which')}
      data-testid="cf-unique"
      value={value ? 'unique' : 'duplicate'}
      onChange={(e) => onChange(e.target.value === 'unique')}
    >
      {(['duplicate', 'unique'] as const).map((k) => (
        <option key={k} value={k}>
          {t(`sheetDlg.cf.${k}Values`)}
        </option>
      ))}
    </select>
  );
}

const TYPES = ['all', 'contains', 'rank', 'average', 'unique', 'formula'] as const;
type RuleType = (typeof TYPES)[number];

function typeOf(s: CfRuleSpec): RuleType {
  switch (s.kind) {
    case 'colorScale':
    case 'dataBar':
    case 'iconSet':
      return 'all';
    case 'top10':
      return 'rank';
    case 'aboveAverage':
      return 'average';
    case 'duplicateValues':
      return 'unique';
    case 'expression':
      return 'formula';
    default:
      return 'contains';
  }
}

const FIRST: Readonly<Record<RuleType, CfRuleSpec>> = {
  all: scaleRule('gyr'),
  contains: { kind: 'cellIs', operator: 'between', formula1: '', formula2: '', style: {} },
  rank: { kind: 'top10', rank: 10, style: {} },
  average: { kind: 'aboveAverage', style: {} },
  unique: { kind: 'duplicateValues', style: {} },
  formula: { kind: 'expression', formula: '', style: {} },
};

const OPERATORS = [
  'between',
  'notBetween',
  'equal',
  'notEqual',
  'greaterThan',
  'lessThan',
  'greaterThanOrEqual',
  'lessThanOrEqual',
];
const MATCHES = ['containsText', 'notContainsText', 'beginsWith', 'endsWith'] as const;
const CONTENTS = [
  'containsBlanks',
  'notContainsBlanks',
  'containsErrors',
  'notContainsErrors',
] as const;

/** Averages of the list: above / below, equal too, standard deviations away. */
const AVERAGES = [
  [false, false, 0],
  [true, false, 0],
  [false, true, 0],
  [true, true, 0],
  [false, false, 1],
  [true, false, 1],
  [false, false, 2],
  [true, false, 2],
  [false, false, 3],
  [true, false, 3],
] as const;

/** Makes a rule or, with `rule`, changes one. */
export function CfRuleDialog({
  rule,
  start: startWith,
  inPivot = false,
  pick,
  onClose,
  onRule,
}: {
  /** The rule to change. */
  rule?: CfRuleSpec;
  /** What a new rule starts with. */
  start?: CfRuleSpec;
  /** The active cell is in a PivotTable: the rule can follow its values. */
  inPivot?: boolean;
  pick?: PickRange;
  onClose: () => void;
  onRule: (rule: CfRuleSpec, pivot: boolean) => void | Promise<void>;
}) {
  const { t } = useTranslation();
  const first = rule ?? startWith ?? FIRST.all;
  const [spec, setSpec] = useState<CfRuleSpec>(first);
  /** Rules of the other types as they were left. */
  const [others, setOthers] = useState<Partial<Record<RuleType, CfRuleSpec>>>({});
  const [style, setStyle] = useState<CfStyle>('style' in first ? first.style : {});
  const [pivot, setPivot] = useState(false);
  const [asking, setAsking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { picking, start } = useRangePick(pick);
  const type = typeOf(spec);
  const pickInto = (name: string, text: string, done: (v: string) => void) =>
    void start(name, text, done);
  const choose = (next: RuleType) => {
    if (next === type) return;
    setOthers((o) => ({ ...o, [type]: spec }));
    setSpec(others[next] ?? FIRST[next]);
  };
  const ok = () => {
    const bad = ruleProblem(spec);
    if (bad) {
      setProblem(bad);
      return;
    }
    void onRule('style' in spec ? { ...spec, style } : spec, pivot);
  };
  const title = t(rule ? 'sheetDlg.cf.editTitle' : 'sheetDlg.cf.newTitle');
  if (picking) return null;
  return (
    <>
      <Dialog
        open
        dense
        width={500}
        title={title}
        testId="cf-dialog"
        onOpenChange={(o) => !o && onClose()}
        footer={
          <DialogButtons
            testId="cf-ok"
            onOk={ok}
            onCancel={onClose}
            ok={t('sheetDlg.ok')}
            cancel={t('sheetDlg.cancel')}
          />
        }
      >
        <div className={css.form}>
          <span id="cf-type-label">{t('sheetDlg.cf.ruleType')}</span>
          <ul className={css.types} role="radiogroup" aria-labelledby="cf-type-label">
            {TYPES.map((x, i) => (
              <li key={x} role="presentation">
                <button
                  type="button"
                  role="radio"
                  aria-checked={x === type}
                  tabIndex={x === type ? 0 : -1}
                  data-testid={`cf-type-${x}`}
                  onClick={() => choose(x)}
                  onKeyDown={(e) => {
                    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
                    const next = TYPES[i + step];
                    if (!step || !next) return;
                    e.preventDefault();
                    choose(next);
                    const all = e.currentTarget
                      .closest('ul')
                      ?.querySelectorAll<HTMLElement>('button');
                    all?.[i + step]?.focus();
                  }}
                >
                  {t(`sheetDlg.cf.types.${x}`)}
                </button>
              </li>
            ))}
          </ul>
          <span>{t('sheetDlg.cf.ruleText')}</span>
          <div className={css.body}>
            <div className={css.form}>
              <RuleBody spec={spec} onChange={setSpec} pick={pickInto} />
              {'style' in spec && (
                <div className={css.line}>
                  <FormatPreview style={style} />
                  <DialogButton
                    text={t('sheetDlg.cf.format')}
                    testId="cf-format-open"
                    onClick={() => setAsking(true)}
                  />
                </div>
              )}
            </div>
          </div>
          {inPivot && !rule && (
            <DialogCheck
              text={t('sheetEditor.cfm.pivotValues')}
              testId="cf-pivot"
              checked={pivot}
              onChange={setPivot}
            />
          )}
        </div>
      </Dialog>
      {asking && (
        <CfFormatDialog
          value={style}
          onClose={() => setAsking(false)}
          onOk={(s) => {
            setStyle(s);
            setAsking(false);
          }}
        />
      )}
      {problem && (
        <Notice
          title={title}
          testId="cf-problem"
          text={t(`sheetDlg.cf.problems.${problem}`)}
          onClose={() => setProblem(null)}
        />
      )}
    </>
  );
}

function RuleBody({
  spec,
  onChange,
  pick,
}: {
  spec: CfRuleSpec;
  onChange: (s: CfRuleSpec) => void;
  pick: (name: string, text: string, done: (text: string) => void) => void;
}) {
  const { t } = useTranslation();
  switch (typeOf(spec)) {
    case 'all':
      return <ValuesBody spec={spec} onChange={onChange} />;
    case 'contains':
      return <ContainsBody spec={spec as Styled} onChange={onChange} pick={pick} />;
    case 'rank': {
      if (spec.kind !== 'top10') return null;
      return (
        <div className={css.line}>
          <select
            aria-label={t('sheetEditor.cf.direction')}
            data-testid="cf-direction"
            value={spec.bottom ? 'bottom' : 'top'}
            onChange={(e) => onChange({ ...spec, bottom: e.target.value === 'bottom' })}
          >
            <option value="top">{t('sheetDlg.cf.top')}</option>
            <option value="bottom">{t('sheetDlg.cf.bottom')}</option>
          </select>
          <input
            type="number"
            min={1}
            max={spec.percent ? 100 : 1000}
            aria-label={t('sheetEditor.cf.rank')}
            data-testid="cf-value"
            value={Number.isNaN(spec.rank) ? '' : spec.rank}
            onChange={(e) => onChange({ ...spec, rank: e.target.valueAsNumber })}
          />
          <DialogCheck
            text={t('sheetDlg.cf.percentOf')}
            testId="cf-percent"
            checked={spec.percent ?? false}
            onChange={(percent) => onChange({ ...spec, percent })}
          />
        </div>
      );
    }
    case 'average': {
      if (spec.kind !== 'aboveAverage') return null;
      const at = AVERAGES.findIndex(
        ([below, equal, dev]) =>
          below === (spec.below ?? false) &&
          equal === (spec.equal ?? false) &&
          dev === (spec.stdDev ?? 0),
      );
      return (
        <div className={css.line}>
          <select
            aria-label={t('sheetDlg.cf.which')}
            data-testid="cf-average"
            value={at < 0 ? '' : at}
            onChange={(e) => {
              const [below, equal, stdDev] = AVERAGES[Number(e.target.value)] ?? AVERAGES[0];
              onChange({ ...spec, below, equal, stdDev });
            }}
          >
            {at < 0 && <option value="" />}
            {AVERAGES.map(([below, equal, dev], i) => (
              <option key={i} value={i}>
                {t(
                  `sheetDlg.cf.${dev ? 'dev' : 'avg'}${below ? 'Below' : 'Above'}${equal ? 'Equal' : ''}`,
                  { n: dev },
                )}
              </option>
            ))}
          </select>
          <span>{t('sheetDlg.cf.ofRange')}</span>
        </div>
      );
    }
    case 'unique':
      return spec.kind === 'duplicateValues' ? (
        <div className={css.line}>
          <UniqueSelect
            value={spec.unique ?? false}
            onChange={(unique) => onChange({ ...spec, unique })}
          />
          <span>{t('sheetDlg.cf.ofRange')}</span>
        </div>
      ) : null;
    default:
      return spec.kind === 'expression' ? (
        <>
          <span>{t('sheetDlg.cf.formulaAsk')}</span>
          <div className={css.line}>
            <ValueBox
              name={t('sheetEditor.cf.formula')}
              testId="cf-value"
              value={spec.formula}
              onChange={(formula) => onChange({ ...spec, formula })}
              pick={pick}
            />
          </div>
        </>
      ) : null;
  }
}

/** Format only cells with: a value, a text, dates, blanks or errors. */
function ContainsBody({
  spec,
  onChange,
  pick,
}: {
  spec: Styled;
  onChange: (s: CfRuleSpec) => void;
  pick: (name: string, text: string, done: (text: string) => void) => void;
}) {
  const { t } = useTranslation();
  const style = spec.style;
  const what =
    spec.kind === 'content'
      ? spec.content
      : spec.kind === 'containsText'
        ? 'text'
        : spec.kind === 'timePeriod'
          ? 'date'
          : 'value';
  const choose = (next: string) => {
    if (next === what) return;
    if (next === 'value') onChange(FIRST.contains);
    else if (next === 'text')
      onChange({ kind: 'containsText', text: '', match: 'containsText', style });
    else if (next === 'date') onChange({ kind: 'timePeriod', period: 'yesterday', style });
    else {
      const content = CONTENTS.find((c) => c === next);
      if (content) onChange({ kind: 'content', content, style });
    }
  };
  return (
    <div className={css.line}>
      <select
        aria-label={t('sheetDlg.cf.which')}
        data-testid="cf-what"
        value={what}
        onChange={(e) => choose(e.target.value)}
      >
        {['value', 'text', 'date', ...CONTENTS].map((k) => (
          <option key={k} value={k}>
            {t(`sheetDlg.cf.what.${k}`)}
          </option>
        ))}
      </select>
      {spec.kind === 'cellIs' && (
        <>
          <select
            aria-label={t('sheetEditor.cf.operator')}
            data-testid="cf-operator"
            value={spec.operator}
            onChange={(e) => {
              const two = e.target.value.toLowerCase().includes('between');
              onChange({
                ...spec,
                operator: e.target.value,
                formula2: two ? (spec.formula2 ?? '') : undefined,
              });
            }}
          >
            {OPERATORS.map((o) => (
              <option key={o} value={o}>
                {t(`sheetEditor.op.${o}`)}
              </option>
            ))}
          </select>
          <ValueBox
            name={t('sheetEditor.cf.value')}
            testId="cf-value"
            value={spec.formula1}
            onChange={(formula1) => onChange({ ...spec, formula1 })}
            pick={pick}
          />
          {spec.operator.toLowerCase().includes('between') && (
            <>
              <span>{t('sheetDlg.cf.and')}</span>
              <ValueBox
                name={t('sheetEditor.cf.value2')}
                testId="cf-value2"
                value={spec.formula2 ?? ''}
                onChange={(formula2) => onChange({ ...spec, formula2 })}
                pick={pick}
              />
            </>
          )}
        </>
      )}
      {spec.kind === 'containsText' && (
        <>
          <select
            aria-label={t('sheetEditor.cf.operator')}
            data-testid="cf-operator"
            value={spec.match ?? 'containsText'}
            onChange={(e) =>
              onChange({ ...spec, match: MATCHES.find((m) => m === e.target.value) })
            }
          >
            {MATCHES.map((m) => (
              <option key={m} value={m}>
                {t(`sheetDlg.cf.match.${m}`)}
              </option>
            ))}
          </select>
          <ValueBox
            name={t('sheetEditor.cf.text')}
            testId="cf-value"
            value={spec.text}
            onChange={(text) => onChange({ ...spec, text })}
            pick={pick}
          />
        </>
      )}
      {spec.kind === 'timePeriod' && (
        <PeriodSelect value={spec.period} onChange={(period) => onChange({ ...spec, period })} />
      )}
    </div>
  );
}

/** Format all cells from their values: colour scales, data bars, icon sets. */
function ValuesBody({ spec, onChange }: { spec: CfRuleSpec; onChange: (s: CfRuleSpec) => void }) {
  const { t } = useTranslation();
  const form = spec.kind === 'colorScale' ? (spec.midColor ? 'scale3' : 'scale2') : spec.kind;
  const choose = (next: string) => {
    if (next === form) return;
    if (next === 'dataBar')
      onChange({ kind: 'dataBar', color: '4A7BB7', options: defaultBarOptions() });
    else if (next === 'iconSet')
      onChange({ kind: 'iconSet', set: '3TrafficLights1', options: defaultIconOptions(3) });
    else if (spec.kind === 'colorScale')
      onChange({ ...spec, midColor: next === 'scale3' ? 'FCE38A' : null, mid: null });
    else onChange(scaleRule(next === 'scale3' ? 'gyr' : 'gy'));
  };
  return (
    <>
      <DialogField text={t('sheetDlg.cf.formatStyle')}>
        <select data-testid="cf-form" value={form} onChange={(e) => choose(e.target.value)}>
          {['scale2', 'scale3', 'dataBar', 'iconSet'].map((k) => (
            <option key={k} value={k}>
              {t(`sheetDlg.cf.forms.${k}`)}
            </option>
          ))}
        </select>
      </DialogField>
      {spec.kind === 'colorScale' && (
        <>
          <div className={css.points}>
            {(
              [
                ['min', 'minColor', ['min', 'num', 'percent', 'percentile', 'formula'], 'min'],
                ['mid', 'midColor', ['num', 'percent', 'percentile', 'formula'], 'percentile'],
                ['max', 'maxColor', ['max', 'num', 'percent', 'percentile', 'formula'], 'max'],
              ] as const
            )
              .filter(([, color]) => spec[color])
              .map(([at, color, kinds, usual]) => (
                <div key={at} className={css.point}>
                  <CfvoField
                    label={t(`sheetDlg.cf.${at}Point`)}
                    kinds={[...kinds]}
                    value={spec[at] ?? { kind: usual, value: at === 'mid' ? '50' : null }}
                    onChange={(v) => onChange({ ...spec, [at]: v })}
                    testId={`cf-scale-${at}`}
                  />
                  <ColorField
                    label={t(`sheetEditor.cf.${color}`)}
                    value={spec[color] ?? 'FFFFFF'}
                    onChange={(c) => onChange({ ...spec, [color]: c })}
                    testId={`cf-scale-${at}-color`}
                  />
                </div>
              ))}
          </div>
          <div
            className={css.scale}
            aria-hidden="true"
            style={{
              background: `linear-gradient(to right, ${[spec.minColor, spec.midColor, spec.maxColor]
                .filter(Boolean)
                .map((c) => `#${hexOf(c ?? '')}`)
                .join(', ')})`,
            }}
          />
        </>
      )}
      {spec.kind === 'dataBar' && (
        <DataBarEditor
          color={spec.color}
          options={spec.options ?? defaultBarOptions()}
          onChange={(color, options) => onChange({ kind: 'dataBar', color, options })}
        />
      )}
      {spec.kind === 'iconSet' && (
        <IconSetEditor
          set={spec.set}
          reverse={spec.reverse ?? false}
          options={spec.options ?? defaultIconOptions(iconCount(spec.set))}
          onChange={(set, reverse, options) => onChange({ kind: 'iconSet', set, reverse, options })}
        />
      )}
    </>
  );
}
